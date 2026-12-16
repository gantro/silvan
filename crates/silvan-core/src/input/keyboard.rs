use super::*;
use silvan_text::editor::Motion;

/// Resolve an arrow, Home or End within the enabled options of a select or menu.
pub(super) fn next_item(
    items: &[NodeId],
    current: Option<NodeId>,
    key: &str,
    wrap: bool,
) -> Option<NodeId> {
    let last = items.len().checked_sub(1)?;
    let i = items
        .iter()
        .position(|&id| Some(id) == current)
        .unwrap_or(0);
    let next = match key {
        "Home" => 0,
        "End" => last,
        "ArrowUp" if wrap && i == 0 => last,
        "ArrowDown" if wrap && i == last => 0,
        "ArrowUp" => i.saturating_sub(1),
        "ArrowDown" => (i + 1).min(last),
        _ => return None,
    };
    Some(items[next])
}

impl InputView<'_> {
    pub(super) fn key(
        &mut self,
        key: &str,
        pressed: bool,
        repeat: bool,
        m: Modifiers,
        text: Option<&str>,
    ) -> Result<(), String> {
        let target = self.focused().unwrap_or(self.root);
        if !self.document.dispatch(
            target,
            if pressed { "keydown" } else { "keyup" },
            EventData::Key {
                key: key.into(),
                modifiers: m,
                repeat,
            },
        ) {
            if !pressed && key == " " {
                self.space_down = None;
            }
            return Ok(());
        }
        if !pressed {
            if key == " " && self.space_down.take() == Some(target) {
                self.activate(target)?;
            }
            return Ok(());
        }
        if let Some(field) = self.document.validation.get(&target)
            && self.focused() == Some(target)
        {
            if self.editors[&target].composing()
                && matches!(key, "Enter" | "Escape" | "ArrowUp" | "ArrowDown")
            {
                if key == "Escape" {
                    self.cancel_composition(target);
                }
                return Ok(());
            }
            if self.attr(target, "readonly").is_none() {
                match key {
                    "Escape" if field.draft() != field.value() => {
                        let value = field.value();
                        self.edit(target, Edit::SetValue(&value));
                        return Ok(());
                    }
                    "Enter" => {
                        self.commit_field(target);
                        return Ok(());
                    }
                    "ArrowUp" | "ArrowDown"
                        if field.numeric().is_some() && !m.shortcut && !m.alt && !m.shift =>
                    {
                        self.step_field(target, key == "ArrowUp");
                        return Ok(());
                    }
                    _ => {}
                }
            }
        }
        if self.popup.is_none() && self.popup_key(target, key, m.shift)? {
            return Ok(());
        }
        if self.explorer_key(target, key, m, repeat) {
            return Ok(());
        }
        if !m.shortcut
            && !m.alt
            && !m.shift
            && let Some((root, key_id)) = self.tree_item(target)
            && self.document.trees[&root].navigate(key_id, key)
        {
            return Ok(());
        }
        if self.focused() == Some(target) && self.table_key(target, key, m, repeat)? {
            return Ok(());
        }
        if key == "Tab" {
            self.traverse(m.shift);
            return Ok(());
        }
        if key == "Escape" {
            if self.editors.get(&target).is_some_and(Editor::composing) {
                self.cancel_composition(target);
            } else if self.popup.take().is_none()
                && !self.dismiss_popup()
                && let Some(d) = self.modal()
                && self.document.dispatch(d, "cancel", EventData::None)
            {
                self.close_modal()?;
            }
            return Ok(());
        }
        if m.shortcut && key.eq_ignore_ascii_case("c") && !self.editors.contains_key(&target) {
            let text = self
                .layout
                .selected_document_text(&self.document, self.root);
            if !text.is_empty() {
                self.clipboard = Some(ClipboardWrite {
                    source: target,
                    text,
                    cut: None,
                });
                return Ok(());
            }
        }
        if self.focused() != Some(target) || !self.focusable(target) {
            return Ok(());
        }
        let widget = self.widget(target);
        if matches!(widget, Widget::Text | Widget::Password | Widget::Multiline) {
            if self.editors[&target].composing() {
                return Ok(());
            }
            if m.shortcut {
                match key.to_ascii_lowercase().as_str() {
                    "a" => self.editors.get_mut(&target).unwrap().select(0, usize::MAX),
                    "z" if !m.alt => {
                        self.edit(target, if m.shift { Edit::Redo } else { Edit::Undo });
                    }
                    "y" if !m.alt && !m.shift => {
                        self.edit(target, Edit::Redo);
                    }
                    "c" | "x" if widget != Widget::Password => {
                        let selection = self.editors[&target].selected_text().to_owned();
                        if !selection.is_empty() {
                            self.clipboard = Some(ClipboardWrite {
                                source: target,
                                text: selection,
                                cut: key
                                    .eq_ignore_ascii_case("x")
                                    .then(|| self.editors[&target].selection()),
                            });
                        }
                    }
                    "v" => {
                        if let Some(s) = text {
                            self.insert(target, s)
                        }
                    }
                    _ => {}
                }
            } else {
                let motion = match key {
                    "ArrowLeft" => Some(Motion::Left),
                    "ArrowRight" => Some(Motion::Right),
                    "Home" => Some(Motion::Home),
                    "End" => Some(Motion::End),
                    "ArrowUp" => Some(Motion::Up),
                    "ArrowDown" => Some(Motion::Down),
                    _ => None,
                };
                if let Some(motion) = motion {
                    self.visual_motion(target, motion, m.shift);
                } else {
                    match key {
                        "Backspace" | "Delete" => {
                            self.edit(
                                target,
                                Edit::Delete {
                                    backwards: key == "Backspace",
                                },
                            );
                        }
                        "Enter" if widget == Widget::Multiline => self.insert(target, "\n"),
                        "Enter" => {}
                        _ => {
                            if let Some(s) = text
                                && !s.is_empty()
                                && !s.chars().any(char::is_control)
                            {
                                self.edit(target, Edit::Type(s));
                            }
                        }
                    }
                }
            }
        } else if widget == Widget::Range {
            let (min, max, step, v) = self.range(target);
            let n = match key {
                "Home" => min,
                "End" => max,
                "ArrowLeft" | "ArrowDown" => v - step,
                "ArrowRight" | "ArrowUp" => v + step,
                _ => return Ok(()),
            };
            self.set_range(target, n, true);
        } else if widget == Widget::Select
            && matches!(key, "ArrowUp" | "ArrowDown" | "Home" | "End")
        {
            let options: Vec<_> = self
                .options_for(target)
                .into_iter()
                .filter(|&o| !self.disabled(o))
                .collect();
            let current = if self.popup == Some(target) {
                self.highlighted(target)
            } else {
                self.selected(target)
            };
            if let Some(next) = next_item(&options, current, key, false) {
                if self.popup.is_some() {
                    self.highlight = Some(next);
                } else {
                    self.select(target, next);
                }
            }
        } else if widget == Widget::Radio
            && matches!(key, "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight")
        {
            let group = self.radio_group(target);
            if let Some(i) = group.iter().position(|&n| n == target) {
                let n = group.len();
                let j = if matches!(key, "ArrowUp" | "ArrowLeft") {
                    (i + n - 1) % n
                } else {
                    (i + 1) % n
                };
                self.focus(Some(group[j]));
                self.activate(group[j])?;
            }
        } else if !repeat
            && (self.custom_action(target)
                || matches!(
                    widget,
                    Widget::Button | Widget::Select | Widget::Check | Widget::Radio
                ))
        {
            if key == " " {
                self.space_down = Some(target);
            } else if key == "Enter" {
                self.activate(target)?;
            }
        }
        Ok(())
    }
}
