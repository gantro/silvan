use super::*;
use crate::layout::AnchoredPopup;

impl InputView<'_> {
    pub fn active_popup(&self) -> Option<NodeId> {
        self.layout.popups.last().map(|p| p.panel)
    }

    pub(super) fn popup_target(&self, opener: NodeId) -> Option<NodeId> {
        if self.attr(opener, "command") != Some("show-popover") {
            return None;
        }
        let id = self
            .document
            .find_id(self.root, self.attr(opener, "commandfor")?)?;
        self.attr(id, "popover").map(|_| id)
    }

    pub(super) fn context_menu(&self, target: NodeId) -> Option<(NodeId, NodeId)> {
        let opener = std::iter::successors(Some(target), |&n| self.document.node(n)?.parent())
            .find(|&n| self.attr(n, "data-context-menu").is_some() && self.focusable(n))?;
        let panel = self
            .document
            .find_id(self.root, self.attr(opener, "data-context-menu")?)?;
        (self.tag(panel) == Some("menu")).then_some((opener, panel))
    }

    /// Open a popup beside its opener, or a submenu beside its parent item.
    pub fn show_popup(&mut self, anchor: NodeId, panel: NodeId) -> Result<bool, String> {
        self.open_panel(anchor, panel, None)
    }

    /// Show a context popup at a logical window coordinate.
    pub fn show_popup_at(
        &mut self,
        anchor: NodeId,
        panel: NodeId,
        point: [f32; 2],
    ) -> Result<bool, String> {
        if !point.iter().all(|n| n.is_finite()) {
            return Ok(false);
        }
        self.open_panel(anchor, panel, Some(point))
    }

    fn open_panel(
        &mut self,
        anchor: NodeId,
        panel: NodeId,
        position: Option<[f32; 2]>,
    ) -> Result<bool, String> {
        if !self.focusable(anchor)
            || !self.inside(self.modal().unwrap_or(self.root), panel)
            || self.inside(panel, anchor)
            || self.attr(panel, "popover").is_none()
        {
            return Ok(false);
        }
        let depth = self
            .layout
            .popups
            .iter()
            .rposition(|p| self.inside(p.panel, anchor))
            .map_or(0, |i| i + 1);
        if self.layout.popups[..depth].iter().any(|p| p.panel == panel) {
            return Ok(false);
        }
        self.cancel_capture();
        self.router.cancel();
        self.popup = None;
        self.layout.popups.truncate(depth);
        self.layout.popups.push(AnchoredPopup {
            anchor,
            panel,
            position,
        });
        self.refresh()?;
        if self.active_popup() != Some(panel) {
            return Ok(false);
        }
        self.focus_panel(panel);
        self.refresh()?;
        Ok(true)
    }

    pub(super) fn focus_panel(&mut self, panel: NodeId) {
        let target = self
            .tabs()
            .into_iter()
            .find(|&id| id != panel && self.inside(panel, id))
            .unwrap_or(panel);
        self.focus(Some(target));
    }

    /// Return to the live opener or the first tabbable control outside
    /// the closing popups. With no control, use the modal or clear focus.
    pub(super) fn dismiss_popup(&mut self) -> bool {
        let Some(root) = self.layout.popups.first().copied() else {
            return false;
        };
        let restore = if self.focusable(root.anchor) {
            Some(root.anchor)
        } else {
            self.tabs()
                .into_iter()
                .find(|&id| !self.layout.popups.iter().any(|p| self.inside(p.panel, id)))
                .or(self.modal())
        };
        self.layout.popups.clear();
        self.focus(restore);
        self.popup_return = restore;
        true
    }

    pub(super) fn pop_panel(&mut self) -> bool {
        if self.layout.popups.len() < 2 {
            return self.dismiss_popup();
        }
        let popup = self.layout.popups.pop().unwrap();
        if self.focusable(popup.anchor) {
            self.focus(Some(popup.anchor));
        } else if let Some(parent) = self.active_popup() {
            self.focus_panel(parent);
        }
        true
    }

    /// Dismiss the anchored popup and restore its opener if it is still focusable.
    pub fn close_popup(&mut self) -> Result<bool, String> {
        let closed = self.dismiss_popup();
        if closed {
            self.refresh()?;
        }
        Ok(closed)
    }

    pub(super) fn popup_key(
        &mut self,
        target: NodeId,
        key: &str,
        backwards: bool,
        repeat: bool,
    ) -> Result<bool, String> {
        if let Some(menu) = self.popup_target(target)
            && self.tag(menu) == Some("menu")
            && (self.active_popup().is_none() && matches!(key, "ArrowDown" | "ArrowUp")
                || self.active_popup().is_some() && key == "ArrowRight")
        {
            self.show_popup(target, menu)?;
            if key == "ArrowUp" {
                self.move_menu_focus(menu, "End");
            }
            return Ok(true);
        }
        let Some(panel) = self.active_popup() else {
            return Ok(false);
        };
        if self.attr(panel, "data-command-palette").is_some() {
            let editor = self.editors.contains_key(&target);
            if matches!(key, "ArrowDown" | "ArrowUp") {
                self.move_menu_focus(
                    panel,
                    if editor {
                        if key == "ArrowDown" { "Home" } else { "End" }
                    } else {
                        key
                    },
                );
                return Ok(true);
            }
            if editor && key == "Enter" {
                if !repeat && let Some(first) = self.menu_items(panel).first() {
                    self.activate(*first)?;
                }
                return Ok(true);
            }
        }
        if self.tag(panel) == Some("menu") && key == "ArrowLeft" && self.layout.popups.len() > 1 {
            if !repeat {
                self.pop_panel();
            }
            return Ok(true);
        }
        if self.tag(panel) == Some("menu")
            && matches!(key, "ArrowDown" | "ArrowUp" | "Home" | "End")
        {
            self.move_menu_focus(panel, key);
            return Ok(true);
        }
        if key == "Tab" {
            let controls: Vec<_> = self
                .tabs()
                .into_iter()
                .filter(|&id| id != panel && self.inside(panel, id))
                .collect();
            if self.tag(panel) != Some("menu")
                && let Some(i) = controls.iter().position(|id| *id == target)
            {
                let next = if backwards {
                    i.checked_sub(1)
                } else {
                    Some(i + 1)
                };
                if let Some(id) = next.and_then(|n| controls.get(n)) {
                    self.focus(Some(*id));
                    return Ok(true);
                }
            }
            self.close_popup()?;
            self.traverse(backwards);
            return Ok(true);
        }
        Ok(false)
    }

    fn menu_items(&self, menu: NodeId) -> Vec<NodeId> {
        self.document
            .subtree(menu)
            .into_iter()
            .filter(|&id| {
                matches!(self.attr(id, "role"), Some("menuitem" | "menuitemcheckbox"))
                    && self.focusable(id)
            })
            .collect()
    }
    fn move_menu_focus(&mut self, menu: NodeId, key: &str) {
        let items = self.menu_items(menu);
        if let Some(next) = keyboard::next_item(&items, self.focused(), key, true) {
            self.focus(Some(next));
        }
    }
}
