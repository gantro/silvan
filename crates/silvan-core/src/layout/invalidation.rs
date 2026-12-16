//! Invalidate changed branches while the global style environment is stable.
use super::*;

impl LayoutTree<'_> {
    pub(super) fn update_styles(
        &mut self,
        doc: &Document,
        inputs: &StyleInputs,
    ) -> Result<bool, String> {
        // Leave the cache empty on errors. Shared font metrics and option
        // fallback text can change independently of selector inputs.
        if let Some(old) = self.style_inputs.take()
            && let Some((roots, structural)) = self.dirty_roots(doc, old, inputs)
        {
            if roots.is_empty() {
                return Ok(true);
            }
            if self.fixed_keys.is_empty() && !roots.contains(&inputs.root) {
                let mut pass = StylePass::default();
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
                    if structural
                        && old.env == inputs.env
                        && !self.cascade.adjacent
                        && doc.tables.contains_key(&parent)
                        && doc.node(id).unwrap().tag() == Some("tbody")
                    {
                        self.reuse_rows(doc, old.revision, id, &mut pass);
                    }
                    self.sync(doc, id, Some(parent), &style, env, &mut pass)?;
                    // A new fixed box or a change in out-of-flow descendants
                    // can alter containing blocks above our chosen root.
                    if !self.fixed_keys.is_empty() || escapes != self.nodes[&id].escapes {
                        reproject = true;
                        break;
                    }
                }
                if !reproject {
                    if structural {
                        self.retain_nodes(|id| doc.node(id).is_some());
                    } else if doc.tables.is_empty() && !self.project_fixed {
                        // Rebuild changed descendants and the paragraph / item
                        // lists that join them to the retained projection.
                        let mut dirty = pass.visited.clone();
                        for &id in &pass.visited {
                            let mut parent = self.nodes[&id].parent;
                            while let Some(p) = parent {
                                if !dirty.insert(p) {
                                    break;
                                }
                                parent = self.nodes[&p].parent;
                            }
                        }
                        self.projection = Some(dirty);
                    }
                    return Ok(pass.visited.iter().all(|id| {
                        !self.nodes[id].style.depends_on_font_metrics
                            && doc.node(*id).and_then(crate::Node::tag) != Some("select")
                    }));
                }
            }
        }
        self.refresh_styles(doc, inputs.root, inputs.env)?;
        Ok(self.nodes.iter().all(|(&id, n)| {
            !n.style.depends_on_font_metrics
                && doc.node(id).and_then(crate::Node::tag) != Some("select")
        }))
    }

    // A keyed fragment changed the body's child list. Keep inherited styles on
    // surviving rows unless that row (or a descendant) changed in the same batch.
    // Ancestor edits, adjacent selectors and interaction changes take the full path.
    fn reuse_rows(&self, doc: &Document, revision: u64, body: NodeId, pass: &mut StylePass) {
        let Some(edits) = doc.edits_since(revision) else {
            return;
        };
        let mut changed = HashSet::new();
        for edit in edits {
            if edit == body {
                return;
            }
            let mut up = Some(edit);
            while let Some(id) = up {
                if id == body || !changed.insert(id) {
                    break;
                }
                up = doc.node(id).and_then(crate::Node::parent);
            }
        }
        for &child in &self.nodes[&body].children {
            if !changed.contains(&child) && doc.node(child).and_then(crate::Node::tag) == Some("tr")
            {
                pass.retained_rows.insert(child);
            }
        }
    }

    // None requests full reconciliation, including stale node removal.
    fn dirty_roots(
        &self,
        doc: &Document,
        mut old: StyleInputs,
        new: &StyleInputs,
    ) -> Option<(HashSet<NodeId>, bool)> {
        if old == *new {
            return Some((HashSet::new(), false));
        }
        let revision = old.revision;
        let structural = old.structure_revision != new.structure_revision;
        let env = old.env;
        old.revision = new.revision;
        old.structure_revision = new.structure_revision;
        old.env.keyboard_focus = new.env.keyboard_focus;
        old.env.interaction = new.env.interaction;
        old.env.hovered_control = new.env.hovered_control;
        old.env.active_control = new.env.active_control;
        if old != *new {
            return None;
        }
        let mut edits = HashSet::new();
        for mut id in doc.edits_since(revision)? {
            // New nodes and transparent keyed slots have no previous box.
            // Reconcile their nearest retained parent, including sibling order.
            while !self.nodes.contains_key(&id) {
                id = doc.node(id)?.parent()?;
            }
            doc.node(id)?;
            edits.insert(id);
        }
        if structural
            && [
                env.interaction.hovered,
                env.interaction.active,
                env.interaction.focused,
            ]
            .into_iter()
            .flatten()
            .any(|id| doc.node(id).is_none())
        {
            return None;
        }
        if env != new.env {
            let mut examined = HashSet::new();
            for input in [env, new.env] {
                let state = input.interaction;
                for target in [
                    state.active,
                    state.hovered,
                    state.focused,
                    input.hovered_control,
                    input.active_control,
                ] {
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
            return Some((edits, structural));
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
        Some((minimal, structural))
    }
}
