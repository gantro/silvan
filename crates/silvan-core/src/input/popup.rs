use super::*;
use crate::layout::AnchoredPopup;

impl InputView<'_> {
    pub fn active_popup(&self) -> Option<NodeId> {
        self.layout.popup.map(|p| p.panel)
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

    /// Show a retained popover beside its opener and focus its first enabled control.
    pub fn show_popup(&mut self, anchor: NodeId, panel: NodeId) -> Result<bool, String> {
        if !self.focusable(anchor)
            || !self.inside(self.modal().unwrap_or(self.root), panel)
            || self.inside(panel, anchor)
            || self.attr(panel, "popover").is_none()
        {
            return Ok(false);
        }
        self.cancel_capture();
        self.popup = None;
        self.layout.popup = Some(AnchoredPopup { anchor, panel });
        self.refresh()?;
        if self.active_popup() != Some(panel) {
            return Ok(false);
        }
        let target = self
            .tabs()
            .into_iter()
            .find(|&id| id != panel && self.inside(panel, id))
            .unwrap_or(panel);
        self.focus(Some(target));
        self.refresh()?;
        Ok(true)
    }

    pub(super) fn dismiss_popup(&mut self) -> bool {
        let Some(popup) = self.layout.popup.take() else {
            return false;
        };
        self.focus(Some(popup.anchor));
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
    ) -> Result<bool, String> {
        if let Some(menu) = self.popup_target(target)
            && self.tag(menu) == Some("menu")
            && matches!(key, "ArrowDown" | "ArrowUp")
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

    fn move_menu_focus(&mut self, menu: NodeId, key: &str) {
        let items: Vec<_> = self
            .document
            .subtree(menu)
            .into_iter()
            .filter(|&id| self.attr(id, "role") == Some("menuitem") && self.focusable(id))
            .collect();
        if let Some(next) = keyboard::next_item(&items, self.focused(), key, true) {
            self.focus(Some(next));
        }
    }
}
