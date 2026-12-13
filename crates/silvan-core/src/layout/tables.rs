//! Pin a fixed grid track without duplicating cells or changing their DOM order.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct PinnedRow {
    pub table: NodeId,
    pub first: NodeId,
    pub width: f32,
}

impl LayoutTree<'_> {
    pub(super) fn update_pinned_rows(&mut self, doc: &Document) {
        self.pinned_rows.clear();
        for (&table, model) in &doc.tables {
            if !model.first_column_pinned() {
                continue;
            }
            let Some(root) = self.nodes.get(&table) else {
                continue;
            };
            // The virtual table projects a header and body. The builder uses
            // identical, fixed pixel tracks in the header and every data row.
            let &[header, body] = root.children.as_slice() else {
                continue;
            };
            let Some(Value::List(tracks)) = self.nodes[&header].style.get(&P::GridTemplateColumns)
            else {
                continue;
            };
            let Some(track) = tracks.first() else {
                continue;
            };
            let width = track.resolve_length(0.);
            for &row in std::iter::once(&header).chain(&self.nodes[&body].children) {
                // The two spacer elements have no cells.
                if let Some(&first) = self.nodes[&row].children.first() {
                    self.pinned_rows.insert(
                        row,
                        PinnedRow {
                            table,
                            first,
                            width,
                        },
                    );
                }
            }
        }
    }

    // Use the same row-local boundary for painting, inverse hit tests and
    // visible AccessKit bounds, even under an ancestor transform.
    pub(super) fn column_clip(&self, row: &Placed, first: bool) -> Region {
        let pin = &self.pinned_rows[&row.id];
        let mut area = row.overflow.map_or(row.rect, |port| port.rect);
        let start = area.x + self.nodes[&pin.table].offset[0];
        if first {
            area.x = start;
            area.width = pin.width;
        } else {
            let end = area.x + area.width;
            area.x = start + pin.width;
            area.width = (end - area.x).max(0.);
        }
        Region::new(area, 0.)
    }
}
