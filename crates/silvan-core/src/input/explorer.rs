use super::*;

impl InputView<'_> {
    pub(super) fn explorer_item(&self, id: NodeId) -> Option<(NodeId, u64)> {
        if self.document.explorers.is_empty() {
            return None;
        }
        let key = self.attr(id, "data-explorer-key")?.parse().ok()?;
        let fragment = self.document.node(id)?.parent()?;
        let root = self.document.node(fragment)?.parent()?;
        self.document
            .explorers
            .contains_key(&root)
            .then_some((root, key))
    }

    /// A mounted row handle expires when it leaves the overscan window.
    pub fn explorer_row(&self, root: NodeId, key: u64) -> Option<NodeId> {
        self.document.explorers.get(&root)?;
        let fragment = *self.document.node(root)?.children().get(1)?;
        self.document
            .node(fragment)?
            .children()
            .iter()
            .copied()
            .find(|&id| self.explorer_item(id) == Some((root, key)))
    }

    /// Open ancestors, materialize the row and only then transfer focus.
    pub fn focus_explorer(&mut self, root: NodeId, key: u64) -> Result<bool, String> {
        let Some(model) = self.document.explorers.get(&root) else {
            return Ok(false);
        };
        if !self.eligible(root) || !model.reveal(key) {
            return Ok(false);
        }
        model.set_cursor(key);
        self.focused_explorer = Some(root);
        self.refresh_input(false)?;
        Ok(self
            .focused()
            .is_some_and(|id| self.explorer_item(id) == Some((root, key))))
    }

    pub(super) fn refresh_explorers(&mut self) -> bool {
        let mut changed = false;
        for (&id, model) in &self.document.explorers {
            let offset = self.layout.scroll_offset(id).unwrap_or_default()[1];
            let height = self.layout.local_bounds(id).map_or(0., |r| r.height);
            let (next, rows) = model.place(offset, height);
            changed |= rows;
            if next != offset {
                changed |= self.layout.scroll_to(id, [0., next]);
            }
        }
        changed
    }

    pub(super) fn recover_explorer_focus(&mut self) {
        let Some(root) = self.focused_explorer else {
            return;
        };
        let Some(model) = self.document.explorers.get(&root) else {
            self.focused_explorer = None;
            return;
        };
        let row = model
            .cursor()
            .and_then(|k| self.explorer_row(root, k))
            .filter(|&id| {
                self.layout
                    .visible_bounds(id)
                    .is_some_and(|r| !r.is_empty())
            });
        let target = row.unwrap_or(root);
        if self.focused() != Some(target) {
            self.focus(Some(target));
        }
    }

    pub(super) fn explorer_key(
        &mut self,
        target: NodeId,
        key: &str,
        m: Modifiers,
        repeat: bool,
    ) -> bool {
        let Some(root) = self.focused_explorer else {
            return false;
        };
        let Some(model) = self.document.explorers.get(&root) else {
            return false;
        };
        if self.widget(target) == Widget::Text {
            if self.editors.get(&target).is_some_and(Editor::composing) {
                return false;
            }
            if matches!(key, "Escape" | "Enter") {
                model.finish_rename(key == "Enter");
                return true;
            }
            return false;
        }
        model.navigate(key, m, repeat)
    }
    pub(super) fn activate_explorer(
        &self,
        id: NodeId,
        point: Option<[f32; 2]>,
        prior_cursor: Option<u64>,
    ) -> bool {
        let Some((root, key)) = self.explorer_item(id) else {
            return false;
        };
        let model = &self.document.explorers[&root];
        if self.widget(id) == Widget::Text {
            return true;
        }
        let Some(row) = model.row(key) else {
            return true;
        };
        let x = point
            .and_then(|p| self.layout.content_point(id, p))
            .map(|p| p[0] - indent(&row));
        if row.branch && x.is_some_and(|x| (0.0..18.).contains(&x)) {
            model.set_expanded(key, !row.expanded);
        } else if x.is_some_and(|x| (18.0..36.).contains(&x)) {
            model.toggle_visibility(key);
        } else {
            model.select_from(
                key,
                if point.is_some() {
                    self.modifiers
                } else {
                    Modifiers::default()
                },
                prior_cursor,
            );
        }
        true
    }
    pub(super) fn explorer_drop(&self, from: NodeId, to: NodeId) {
        if let Some((root, key)) = self.explorer_item(from)
            && self.widget(from) == Widget::Button
            && let Some((dest, parent)) = self.explorer_item(to)
            && root == dest
        {
            self.document.explorers[&root].drop_on(key, parent);
        }
    }
}

fn indent(row: &crate::ExplorerRow) -> f32 {
    (row.level - 1) as f32 * 14.
}

/// Keep the two 18px hit zones and the corresponding painted affordances
/// in the same local coordinate system, including under transformed clips.
pub(super) fn decorate(
    row: &crate::ExplorerRow,
    area: &mut Rect,
    ink: Color,
    out: &mut Vec<PaintCommand>,
) {
    let offset = indent(row);
    let x = area.x + offset;
    let y = area.y + area.height * 0.5;
    let mut bar = |dx: f32, dy: f32, w: f32, h: f32| {
        out.push(PaintCommand::FillRect(Rect::new(x + dx, y + dy, w, h), ink))
    };
    if row.branch {
        bar(3., -1., 10., 2.);
        if !row.expanded {
            bar(7., -5., 2., 10.);
        }
    }
    if row.hidden {
        bar(22., -5., 10., 1.);
        bar(22., 4., 10., 1.);
        bar(22., -4., 1., 8.);
        bar(31., -4., 1., 8.);
    } else {
        bar(22., -5., 10., 10.);
    }
    area.x += offset + 36.;
    area.width = (area.width - offset - 36.).max(0.);
}
