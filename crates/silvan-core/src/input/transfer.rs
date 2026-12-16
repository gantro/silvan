use super::*;

/// UI-thread state including directed selection and undo history. Never
/// serialize this as layout data.
pub struct EditorTransfer {
    kind: Widget,
    editor: Editor,
    focused: bool,
}
impl EditorTransfer {
    pub fn value(&self) -> &str {
        self.editor.value()
    }
    pub fn selection(&self) -> (usize, usize) {
        (self.editor.anchor(), self.editor.caret())
    }
    pub fn focused(&self) -> bool {
        self.focused
    }
}
impl InputView<'_> {
    /// End transient gestures once, keeping committed text, history and focus
    /// in place on a failed open. Cancel uncommitted IME before remounting.
    pub fn prepare_transfer(&mut self) {
        self.cancel_capture();
        self.cancel_chord();
        if let Some(id) = self.focused() {
            self.cancel_composition(id);
            self.end_typing(id);
        }
    }
    pub fn editor_transfer(&mut self, id: NodeId) -> Option<EditorTransfer> {
        self.prepare_transfer();
        let editor = self.editors.get(&id)?.clone();
        Some(EditorTransfer {
            kind: self.widget(id),
            editor,
            focused: self.focused() == Some(id) || self.restore_focus == Some(id),
        })
    }
    /// Install only into a compatible live editor. A rejected transfer leaves
    /// the original owner intact. Remounting emits no spurious input event.
    pub fn restore_editor(&mut self, id: NodeId, state: &EditorTransfer) -> Result<(), String> {
        if !self.editors.contains_key(&id)
            || self.widget(id) != state.kind
            || !self.focusable(id)
            || self.field_text(id, state.value()) != state.value()
            || self
                .attr(id, "maxlength")
                .and_then(|s| s.parse::<usize>().ok())
                .is_some_and(|n| state.value().encode_utf16().count() > n)
        {
            return Err("incompatible destination editor".into());
        }
        let value = state.value().to_owned();
        if let Some(field) = self.document.validation.get(&id) {
            field.edit(value.clone());
        }
        self.document.set_attr(id, "value", Some(value));
        self.shaped_editors.remove(&id);
        self.editors.insert(id, state.editor.clone());
        if state.focused {
            self.focus(Some(id));
            self.reveal_caret = true;
        }
        self.refresh()
    }
}
