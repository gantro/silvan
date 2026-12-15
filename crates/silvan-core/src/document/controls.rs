//! Declared attributes and live control state have different lifetimes.
use super::{Document, Node, NodeId, Update};
use std::collections::{HashMap, HashSet};

impl Node {
    // Preserve the declared spelling for attribute reads. All control
    // consumers share the same interpretation, including bound type changes.
    pub(crate) fn input_type(&self) -> Option<&'static str> {
        silvan_schema::template::input_type_keyword(self.attribute("type")?)
    }

    pub(crate) fn supports_keyboard_entry(&self) -> bool {
        self.tag() == Some("textarea")
            || (self.tag() == Some("input")
                && matches!(
                    self.input_type(),
                    None | Some(
                        "text"
                            | "email"
                            | "search"
                            | "password"
                            | "url"
                            | "tel"
                            | "number"
                            | "date"
                            | "datetime-local"
                            | "time"
                            | "month"
                            | "week"
                    )
                ))
    }
}

pub(super) fn attribute(name: &'static str, read: impl Fn() -> Option<String> + 'static) -> Update {
    let mut initial = true;
    Box::new(move |doc, id| {
        let mounting = std::mem::take(&mut initial);
        let value = read();
        let present = value.is_some();
        let same_type = name == "type"
            && doc
                .node(id)
                .and_then(|n| n.attribute("type"))
                .zip(value.as_deref())
                .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b));
        if !doc.set_attr(id, name, value) {
            // Re-evaluating an unchanged declaration preserves a user's edit.
            return Ok(false);
        }
        if !mounting {
            let node = doc.node(id).unwrap();
            match (node.tag(), name) {
                (Some("input"), "checked") => doc.update_checked(id, present),
                (Some("input"), "type") if !same_type => {
                    doc.update_checked(id, node.attribute("checked").is_some())
                }
                (Some("input"), "name") if node.checked => doc.update_checked(id, true),
                (Some("select"), "value") => {
                    doc.selections.remove(&id);
                }
                (Some("option"), "selected") => {
                    if let Some(select) = doc.ancestor_tag(id, "select") {
                        if present {
                            doc.selections.insert(select, id);
                        } else if doc.selections.get(&select) == Some(&id) {
                            doc.selections.remove(&select);
                        }
                        doc.invalidate_state(select);
                    }
                }
                _ => {}
            }
        }
        Ok(true)
    })
}

impl Document {
    // A label can designate a control outside its own branch. Resolve it
    // the same way for activation and the :hover and :active selectors.
    pub(crate) fn labeled_control(&self, root: NodeId, label: NodeId) -> Option<NodeId> {
        let labelable = |&id: &NodeId| {
            self.node(id).is_some_and(|node| match node.tag() {
                Some("input") => node.input_type() != Some("hidden"),
                Some("button" | "select" | "textarea" | "meter" | "output" | "progress") => true,
                _ => false,
            })
        };
        if let Some(name) = self.node(label)?.attribute("for") {
            self.find_id(root, name).filter(labelable)
        } else {
            self.subtree(label).into_iter().find(labelable)
        }
    }

    fn ancestor_tag(&self, id: NodeId, tag: &str) -> Option<NodeId> {
        std::iter::successors(self.node(id)?.parent(), |&n| self.node(n)?.parent())
            .find(|&n| self.node(n).and_then(Node::tag) == Some(tag))
    }

    /// Current checkedness of a mounted checkbox or radio. Other nodes return false.
    /// Use `Node::attribute("checked")` for the declared default.
    pub fn is_checked(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|node| {
            node.checked
                && node.tag() == Some("input")
                && matches!(node.input_type(), Some("checkbox" | "radio"))
        })
    }

    // A group belongs to the nearest form or, outside forms, to one mounted tree.
    fn radio_key(&self, id: NodeId) -> Option<(NodeId, &str)> {
        let node = self.node(id)?;
        if node.tag() != Some("input") || node.input_type() != Some("radio") {
            return None;
        }
        let name = node.attribute("name").filter(|s| !s.is_empty())?;
        let mut owner = id;
        while let Some(parent) = self.node(owner)?.parent() {
            owner = parent;
            if self.node(owner)?.tag() == Some("form") {
                break;
            }
        }
        Some((owner, name))
    }

    pub(crate) fn radio_group(&self, id: NodeId) -> Vec<NodeId> {
        let Some(key) = self.radio_key(id) else {
            return vec![id];
        };
        let mut group = self.subtree(key.0);
        group.retain(|&other| self.radio_key(other) == Some(key));
        group
    }

    pub(super) fn update_checked(&mut self, id: NodeId, checked: bool) {
        let node = &mut self.nodes[id.key_for(self.id).unwrap()];
        node.checked = checked;
        if checked && node.input_type() == Some("radio") {
            self.pending_radios.insert(id);
        }
    }

    // Visit each affected form once after the batch has attached keyed children.
    // The last newly checked peer in document order wins, including disabled peers.
    pub(super) fn resolve_radios(&mut self) {
        if self.pending_radios.is_empty() {
            return;
        }
        let owners: HashSet<_> = self
            .pending_radios
            .iter()
            .filter_map(|&id| self.radio_key(id).map(|key| key.0))
            .collect();
        for owner in owners {
            let mut active = HashMap::new();
            let mut clear = Vec::new();
            for id in self.subtree(owner) {
                if self.is_checked(id)
                    && let Some((scope, name)) = self.radio_key(id)
                    && scope == owner
                {
                    let current = active.entry(name).or_insert(id);
                    if *current != id {
                        clear.push(if self.pending_radios.contains(&id) {
                            std::mem::replace(current, id)
                        } else {
                            id
                        });
                    }
                }
            }
            for id in clear {
                self.update_checked(id, false);
                self.invalidate_state(id);
            }
        }
        self.pending_radios.clear();
    }

    pub(crate) fn toggle(&mut self, id: NodeId) -> Option<bool> {
        let checked = self.is_checked(id);
        if checked && self.node(id)?.input_type() == Some("radio") {
            return None;
        }
        self.update_checked(id, !checked);
        self.invalidate_state(id);
        self.resolve_radios();
        Some(!checked)
    }

    /// Current option in a single select, including the implicit default.
    /// An explicit user choice follows the option's identity, even for duplicate values.
    pub fn selected_option(&self, select: NodeId) -> Option<NodeId> {
        let node = self.node(select)?;
        if node.tag() != Some("select") {
            return None;
        }
        if let Some(&id) = self.selections.get(&select)
            && self.node(id).is_some()
        {
            return Some(id);
        }
        let value = node.attribute("value");
        let mut first = None;
        let mut selected = None;
        for o in self.subtree(select) {
            let node = self.node(o)?;
            if node.tag() != Some("option") {
                continue;
            }
            if first.is_none() && !crate::cascade::disabled_control(self, o) {
                first = Some(o);
            }
            if node.attribute("selected").is_some() {
                selected.get_or_insert(o);
            }
            if let Some(value) = value
                && self.option_value(o) == value
            {
                return Some(o);
            }
        }
        selected.or(first)
    }

    /// Whether this option is currently selected. Use `Node::attribute("selected")`
    /// for the declared default.
    pub fn is_selected(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|node| {
            node.tag() == Some("option")
                && self.ancestor_tag(id, "select").map_or_else(
                    || node.attribute("selected").is_some(),
                    |select| self.selected_option(select) == Some(id),
                )
        })
    }

    /// Current stored value of a single select, falling back to the option's text.
    pub fn selected_value(&self, select: NodeId) -> Option<String> {
        Some(
            self.option_value(self.selected_option(select)?)
                .into_owned(),
        )
    }

    fn option_value(&self, id: NodeId) -> std::borrow::Cow<'_, str> {
        self.node(id)
            .unwrap()
            .attribute("value")
            .map(std::borrow::Cow::Borrowed)
            .unwrap_or_else(|| {
                self.subtree(id)
                    .iter()
                    .filter_map(|&n| self.node(n)?.text())
                    .collect::<String>()
                    .into()
            })
    }

    pub(crate) fn choose_option(&mut self, select: NodeId, option: NodeId) -> Option<String> {
        if self.selected_option(select) == Some(option) {
            return None;
        }
        self.selections.insert(select, option);
        self.invalidate_state(select);
        Some(self.option_value(option).into_owned())
    }
}
