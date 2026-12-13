use super::*;
use crate::TablePosition;
#[cfg(feature = "accessibility")]
use crate::VirtualTable;

impl InputView<'_> {
    /// Walk the mounted ancestry. Keys belong to the model; sibling order gives
    /// the column without depending on a document-global HTML id.
    pub(super) fn table_cell(&self, id: NodeId) -> Option<(NodeId, TablePosition)> {
        if self.document.tables.is_empty() {
            return None;
        }
        let mut column = None;
        let mut record = None;
        for n in std::iter::successors(Some(id), |&n| self.document.node(n)?.parent()) {
            let node = self.document.node(n)?;
            match node.tag() {
                Some("th" | "td") if column.is_none() => {
                    column = self
                        .document
                        .node(node.parent()?)?
                        .children()
                        .iter()
                        .position(|&child| child == n);
                }
                Some("tr") => record = node.attribute("data-record").and_then(|k| k.parse().ok()),
                Some("table") => {
                    return self.document.tables.contains_key(&n).then_some((
                        n,
                        TablePosition {
                            column: column?,
                            record,
                        },
                    ));
                }
                _ => {}
            }
        }
        None
    }
    pub(super) fn active_cell(&self, root: NodeId, position: TablePosition) -> Option<NodeId> {
        self.document.subtree(root).into_iter().find(|&id| {
            matches!(self.tag(id), Some("td" | "th"))
                && self.table_cell(id) == Some((root, position))
        })
    }
    fn table_body(&self, root: NodeId) -> Option<NodeId> {
        self.document
            .node(root)?
            .children()
            .iter()
            .copied()
            .find(|&n| self.tag(n) == Some("tbody"))
    }
    fn body_content(&self, body: NodeId) -> Option<Rect> {
        self.layout
            .local_bounds(body)
            .map(|r| self.layout.content_box(body, r))
    }
    pub(super) fn refresh_tables(&mut self) -> bool {
        let mut changed = false;
        for (&root, model) in &self.document.tables {
            let Some(body) = self.table_body(root) else {
                continue;
            };
            let height = self.body_content(body).map_or(0., |r| r.height);
            let mut offset = self.layout.scroll_offset(body).unwrap_or_default()[1];
            let reveal = model.take_reveal();
            if reveal && let Some(y) = model.reveal_offset(offset, height) {
                self.layout.set_scroll_y(body, y);
                offset = self.layout.scroll_offset(body).unwrap()[1];
            }
            if model.place(offset, height) {
                if reveal {
                    model.request_reveal();
                }
                changed = true;
            } else if reveal && let Some(id) = self.active_cell(root, model.active()) {
                changed |= self.layout.reveal_target(id, None);
            }
        }
        changed
    }
    // A reveal or a spacer change can move the body on the next pass. Only
    // notify overlays after every table's row window has settled.
    pub(super) fn publish_table_viewports(&mut self) -> bool {
        let mut published = false;
        for (&root, model) in &self.document.tables {
            let Some(body) = self.table_body(root) else {
                continue;
            };
            let bounds = self
                .body_content(body)
                .map_or_else(Rect::default, |r| self.layout.visible_rect(body, r));
            let offset = [
                self.layout.scroll_offset(root).unwrap_or_default()[0],
                self.layout.scroll_offset(body).unwrap_or_default()[1],
            ];
            published |= model.publish_viewport(bounds, offset);
        }
        published && !self.document.flush().is_empty()
    }
    pub(super) fn table_key(
        &mut self,
        root: NodeId,
        key: &str,
        modifiers: Modifiers,
        repeat: bool,
    ) -> Result<bool, String> {
        let Some(table) = self.document.tables.get(&root).cloned() else {
            return Ok(false);
        };
        let height = self
            .table_body(root)
            .and_then(|body| self.body_content(body))
            .map_or(0., |r| r.height);
        if table.navigate(key, modifiers.shortcut, height) {
            return Ok(true);
        }
        if matches!(key, "Enter" | " ") {
            if !repeat {
                table.request_reveal();
                self.refresh()?;
                if let Some(cell) = self.active_cell(root, table.active()) {
                    self.activate(cell)?;
                }
            }
            return Ok(true);
        }
        Ok(false)
    }
    #[cfg(feature = "accessibility")]
    pub(super) fn table_for_row(&self, row: NodeId) -> Option<&VirtualTable> {
        std::iter::successors(self.document.node(row)?.parent(), |&n| {
            self.document.node(n)?.parent()
        })
        .find(|&n| self.tag(n) == Some("table"))
        .and_then(|root| self.document.tables.get(&root))
    }
}
