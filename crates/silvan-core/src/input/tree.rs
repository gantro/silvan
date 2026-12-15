use super::*;

impl InputView<'_> {
    pub(super) fn tree_item(&self, id: NodeId) -> Option<(NodeId, u64)> {
        let key = self.attr(id, "data-tree-key")?.parse().ok()?;
        let root = std::iter::successors(self.document.node(id)?.parent(), |&p| {
            self.document.node(p)?.parent()
        })
        .find(|p| self.document.trees.contains_key(p))?;
        Some((root, key))
    }

    fn tree_row(&self, root: NodeId, key: u64) -> Option<NodeId> {
        self.document
            .subtree(root)
            .into_iter()
            .find(|&id| self.tree_item(id) == Some((root, key)))
    }

    pub(super) fn reveal_tree_items(&mut self) -> bool {
        let mut changed = false;
        for (&root, tree) in &self.document.trees {
            if let Some(key) = tree.take_reveal()
                && tree.is_visible(key)
                && let Some(row) = self.tree_row(root, key)
            {
                changed |= self.layout.reveal_target(row, None);
            }
        }
        changed
    }

    // A retained cursor can change while the focused row is hidden or even
    // unmounted. Only repair DOM focus if this tree actually held it.
    pub(super) fn recover_tree_focus(&mut self) {
        let Some(root) = self.focused_tree else {
            return;
        };
        let Some(tree) = self.document.trees.get(&root) else {
            return;
        };
        let next = tree.focused();
        if let Some(id) = self.focused()
            && match next {
                Some(key) => self.tree_item(id) == Some((root, key)),
                None => id == root,
            }
        {
            return;
        }
        let id = next
            .and_then(|key| self.tree_row(root, key))
            .unwrap_or(root);
        self.focus(Some(id));
    }
}
