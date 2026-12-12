//! Invalidate subtrees only when topology and the global style environment are stable.
use super::*;

impl LayoutTree<'_> {
    pub(super) fn update_styles(
        &mut self,
        doc: &Document,
        inputs: &StyleInputs,
    ) -> Result<bool, String> {
        // Leave the cache empty on errors. Custom revisions, shared font metrics
        // and option fallback text can change independently of selector inputs.
        if let Some(old) = self.style_inputs.take()
            && doc.custom.is_empty()
            && let Some(roots) = self.dirty_roots(doc, old, inputs)
        {
            if roots.is_empty() {
                return Ok(true);
            }
            if self.fixed_keys.is_empty() && !roots.contains(&inputs.root) {
                let mut visited = HashSet::new();
                let mut reproject = false;
                for id in roots {
                    let node = &self.nodes[&id];
                    let parent = node.parent.expect("non-root layout node");
                    let escapes = node.escapes;
                    let style = self.nodes[&parent].style.clone();
                    let mut env = inputs.env;
                    // A fragment root is transparent. The first element on
                    // each branch determines the rem basis for descendants.
                    let mut up = Some(parent);
                    while let Some(p) = up {
                        if doc.node(p).unwrap().tag().is_some() {
                            env.root = false;
                            env.rem = self.nodes[&p].style.font_size();
                        }
                        up = self.nodes[&p].parent;
                    }
                    #[cfg(any(feature = "animations", feature = "canvas"))]
                    {
                        env.rendered = self.nodes[&parent].rendered;
                    }
                    self.sync(doc, id, Some(parent), &style, env, &mut visited)?;
                    // A new fixed box or a change in out-of-flow descendants
                    // can alter containing blocks above our chosen root.
                    if !self.fixed_keys.is_empty() || escapes != self.nodes[&id].escapes {
                        reproject = true;
                        break;
                    }
                }
                if !reproject {
                    return Ok(visited
                        .iter()
                        .all(|id| !self.nodes[id].style.depends_on_font_metrics));
                }
            }
        }
        self.refresh_styles(doc, inputs.root, inputs.env)?;
        Ok(doc.custom.is_empty()
            && self.nodes.iter().all(|(&id, n)| {
                !n.style.depends_on_font_metrics
                    && doc.node(id).and_then(crate::Node::tag) != Some("select")
            }))
    }

    // None requests full reconciliation, including stale node removal.
    fn dirty_roots(
        &self,
        doc: &Document,
        mut old: StyleInputs,
        new: &StyleInputs,
    ) -> Option<HashSet<NodeId>> {
        if old == *new {
            return Some(HashSet::new());
        }
        let revision = old.revision;
        let env = old.env;
        old.revision = new.revision;
        old.env.keyboard_focus = new.env.keyboard_focus;
        old.env.interaction = new.env.interaction;
        if old != *new {
            return None;
        }
        let mut edits: HashSet<_> = doc.edits_since(revision)?.collect();
        if env != new.env {
            let mut examined = HashSet::new();
            for state in [env.interaction, new.env.interaction] {
                for target in [state.active, state.hovered, state.focused] {
                    let mut next = target;
                    while let Some(id) = next {
                        if !examined.insert(id) {
                            break;
                        }
                        let n = doc.node(id)?;
                        if n.tag().is_some()
                            && self.cascade.interaction_changed(doc, id, env, new.env)
                        {
                            edits.insert(id);
                        }
                        next = n.parent();
                    }
                }
            }
        }
        // A selector can affect descendants and, through +, following
        // siblings. Layout parents already skip transparent keyed fragments.
        if self.cascade.adjacent {
            edits = edits
                .into_iter()
                .map(|id| self.nodes.get(&id)?.parent)
                .collect::<Option<_>>()?;
        }
        if edits.len() <= 1 && edits.iter().all(|id| self.nodes.contains_key(id)) {
            return Some(edits);
        }
        // Process overlapping edits once with the updated inherited style.
        let mut minimal = HashSet::new();
        for &id in &edits {
            let mut up = self.nodes.get(&id)?.parent;
            while let Some(p) = up {
                if edits.contains(&p) {
                    break;
                }
                up = self.nodes[&p].parent;
            }
            if up.is_none() {
                minimal.insert(id);
            }
        }
        Some(minimal)
    }
}
