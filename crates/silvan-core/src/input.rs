//! Window-independent interaction with the mounted, styled document.
use crate::{
    Document, EventData, Interaction, LayoutTree, Modifiers, MouseButton, NodeId, Pointer,
    PointerAction, PointerInput, PointerPhase, events::EventContext,
};
use silvan_schema::profile::Counter;
use silvan_schema::{Color, DisplayList, PaintCommand, Rect, TextRenderMode};
use silvan_text::editor::{Edit, Editor};
use std::collections::HashMap;
#[cfg(feature = "accessibility")]
mod accessibility;
mod commands;
mod device;
mod transfer;
pub use transfer::EditorTransfer;
mod explorer;
mod keyboard;
mod paint;
mod pointer;
mod popup;
mod table;
mod text_layout;
mod tree;

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum InputEvent {
    Pointer {
        pointer: Pointer,
        phase: PointerPhase,
        position: [f32; 2],
    },
    Leave,
    /// A wheel request in logical window pixels, positive right and down.
    Scroll {
        position: [f32; 2],
        delta: [f32; 2],
    },
    /// Logical key name and optional platform-produced text. For shortcut+V, text is the clipboard.
    Key {
        key: String,
        pressed: bool,
        repeat: bool,
        modifiers: Modifiers,
        text: Option<String>,
    },
    /// Keyboard input with native key identity and distinct modifiers.
    Keyboard(crate::KeyInput),
    Commit(String),
    Preedit(String, Option<(usize, usize)>),
    CancelIme,
    WindowFocus,
    WindowBlur,
    Resize([f32; 2]),
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Widget {
    Button,
    Text,
    Password,
    Multiline,
    Check,
    Radio,
    Range,
    Select,
    Other,
}

#[derive(Clone, Copy)]
struct Capture {
    pointer: Pointer,
    target: NodeId,
    option: Option<NodeId>,
    initial_range: Option<f64>,
    explorer_cursor: Option<u64>,
    origin: [f32; 2],
    last: [f32; 2],
    panning: bool,
}
struct ClipboardWrite {
    source: NodeId,
    text: String,
    cut: Option<std::ops::Range<usize>>,
}
#[derive(Default)]
struct Visual {
    #[cfg(feature = "accessibility")]
    text_clip: Rect,
    commands: Vec<PaintCommand>,
    geometry: Option<std::rc::Rc<text_layout::Geometry>>,
    scroll: [f32; 2],
    caret: Option<Rect>,
    local_caret: Option<Rect>,
}

/// One window's controls, focus, editor state and logical layout.
pub struct InputView<'a> {
    pub document: Document,
    pub root: NodeId,
    pub layout: LayoutTree<'a>,
    lists: HashMap<NodeId, crate::VirtualList>,
    viewport: [f32; 2],
    mode: TextRenderMode,
    state: Interaction,
    mouse_position: Option<[f32; 2]>,
    modifiers: Modifiers,
    buttons: [bool; 3],
    devices: crate::devices::State,
    auxiliary: Option<(NodeId, [f32; 2])>,
    capture: Option<Capture>,
    scrollbar_drag: Option<(Pointer, NodeId, usize, f32)>,
    space_down: Option<NodeId>,
    router: crate::commands::Router,
    popup_return: Option<NodeId>,
    dialogs: Vec<(NodeId, Option<NodeId>)>,
    popup: Option<NodeId>,
    highlight: Option<NodeId>,
    editors: HashMap<NodeId, Editor>,
    controls: Vec<NodeId>,
    membership: Option<(NodeId, u64)>,
    #[cfg(feature = "devtools")]
    force_full: bool,
    focus_value: Option<String>,
    restore_focus: Option<NodeId>,
    focused_tree: Option<NodeId>,
    focused_explorer: Option<NodeId>,
    clipboard: Option<ClipboardWrite>,
    #[cfg(feature = "accessibility")]
    semantics: accessibility::SemanticIds,
    visuals: HashMap<NodeId, Visual>,
    labels: paint::Labels,
    shaped_editors: HashMap<NodeId, text_layout::EditorParagraphs>,
    reveal_caret: bool,
    caret_hint: Option<(NodeId, usize, usize)>,
    options: Vec<(NodeId, Rect, Vec<PaintCommand>)>,
}
impl<'a> InputView<'a> {
    pub fn new(
        document: Document,
        root: NodeId,
        layout: LayoutTree<'a>,
        viewport: [f32; 2],
        mode: TextRenderMode,
    ) -> Result<Self, String> {
        let mut view = Self {
            document,
            lists: HashMap::new(),
            root,
            layout,
            viewport,
            mode,
            state: Interaction::default(),
            mouse_position: None,
            modifiers: Modifiers::default(),
            buttons: [false; 3],
            devices: Default::default(),
            auxiliary: None,
            capture: None,
            scrollbar_drag: None,
            space_down: None,
            router: Default::default(),
            popup_return: None,
            dialogs: vec![],
            popup: None,
            highlight: None,
            editors: HashMap::new(),
            controls: vec![],
            membership: None,
            #[cfg(feature = "devtools")]
            force_full: false,
            focus_value: None,
            restore_focus: None,
            focused_tree: None,
            focused_explorer: None,
            clipboard: None,
            #[cfg(feature = "accessibility")]
            semantics: Default::default(),
            visuals: HashMap::new(),
            labels: Default::default(),
            shaped_editors: HashMap::new(),
            reveal_caret: false,
            caret_hint: None,
            options: vec![],
        };
        view.refresh()?;
        Ok(view)
    }
    /// Connect a mounted fixed-height list to wheel, touch and resize events.
    pub fn bind_virtual_list(
        &mut self,
        id: NodeId,
        list: crate::VirtualList,
    ) -> Result<(), String> {
        if !self.inside(self.root, id) || self.lists.contains_key(&id) {
            return Err("virtual list requires its own mounted scroll container".into());
        }
        self.lists.insert(id, list);
        self.refresh()
    }
    pub fn set_virtual_list_count(&mut self, id: NodeId, count: usize) -> Result<(), crate::Error> {
        self.lists
            .get_mut(&id)
            .ok_or(crate::CollectionError::UnknownList)?
            .set_count(count)?;
        self.try_refresh()
    }
    pub fn focused(&self) -> Option<NodeId> {
        self.state.focused
    }
    pub fn captured(&self) -> Option<NodeId> {
        self.capture
            .map(|c| c.target)
            .or_else(|| self.auxiliary.map(|(id, _)| id))
            .or_else(|| self.scrollbar_drag.map(|(_, id, _, _)| id))
            .or_else(|| self.document.device.as_ref().map(|session| session.target))
    }
    pub fn modal(&self) -> Option<NodeId> {
        self.dialogs.last().map(|p| p.0)
    }
    pub fn editor(&self, id: NodeId) -> Option<&Editor> {
        self.editors.get(&id)
    }
    /// Start a new undo group without dropping any edits.
    pub fn end_typing(&mut self, id: NodeId) {
        if let Some(editor) = self.editors.get_mut(&id) {
            editor.end_typing();
        }
    }
    /// Discard both history directions, even when a newly loaded document
    /// has the same text as the previous one.
    pub fn clear_history(&mut self, id: NodeId) {
        if let Some(editor) = self.editors.get_mut(&id) {
            editor.clear_history();
        }
    }
    pub fn undo(&mut self, id: NodeId) -> Result<bool, String> {
        self.history_command(id, Edit::Undo)
    }
    pub fn redo(&mut self, id: NodeId) -> Result<bool, String> {
        self.history_command(id, Edit::Redo)
    }
    fn history_command(&mut self, id: NodeId, edit: Edit<'_>) -> Result<bool, String> {
        if !self.editors.contains_key(&id) || !self.focusable(id) || !self.edit(id, edit) {
            return Ok(false);
        }
        self.refresh()?;
        Ok(true)
    }
    pub fn accepts_ime(&self) -> bool {
        self.focused()
            .is_some_and(|id| self.editors.contains_key(&id) && self.attr(id, "readonly").is_none())
    }
    pub fn ime_area(&self) -> Option<Rect> {
        let id = self.focused()?;
        if self.attr(id, "readonly").is_some() {
            return None;
        }
        self.visuals.get(&id)?.caret
    }
    /// Text to write to the platform clipboard after a copy or cut key event.
    pub fn pending_clipboard_text(&self) -> Option<&str> {
        let request = self.clipboard.as_ref()?;
        (self.widget(request.source) != Widget::Password).then_some(&request.text)
    }
    /// Finish a clipboard transfer. A failed write leaves the selection intact.
    pub fn finish_clipboard_write(&mut self, written: bool) -> Result<(), String> {
        if let Some(request) = self.clipboard.take()
            && written
            && let Some(selection) = request.cut
            && let id = request.source
            && self.widget(id) != Widget::Password
            && self.focused() == Some(id)
            && let Some(editor) = self.editors.get(&id)
            && editor.selection() == selection
            && editor.selected_text() == request.text
        {
            self.edit(id, Edit::Replace(""));
            self.refresh()?;
        }
        Ok(())
    }
    fn attr(&self, id: NodeId, name: &str) -> Option<&str> {
        self.document.node(id)?.attribute(name)
    }
    fn tag(&self, id: NodeId) -> Option<&'static str> {
        self.document.node(id)?.tag()
    }
    fn widget(&self, id: NodeId) -> Widget {
        match self.tag(id) {
            Some("input") => match self.document.node(id).and_then(crate::Node::input_type) {
                Some("checkbox") => Widget::Check,
                Some("radio") => Widget::Radio,
                Some("range") => Widget::Range,
                Some("button") => Widget::Button,
                Some("hidden") => Widget::Other,
                Some("password") => Widget::Password,
                _ => Widget::Text,
            },
            Some("textarea") => Widget::Multiline,
            Some("button") => Widget::Button,
            Some("select") => Widget::Select,
            _ => Widget::Other,
        }
    }
    fn text_content(&self, id: NodeId) -> String {
        self.document
            .subtree(id)
            .iter()
            .filter_map(|&n| self.document.node(n)?.text())
            .collect::<Vec<_>>()
            .join("")
    }
    fn inside(&self, root: NodeId, id: NodeId) -> bool {
        std::iter::successors(Some(id), |&n| self.document.node(n)?.parent()).any(|n| n == root)
    }
    /// CSS cursor at a logical window point, including the text-editing default.
    pub fn cursor_at(&self, point: [f32; 2]) -> &str {
        let Some(id) = self.hit(point) else {
            return "default";
        };
        match self
            .layout
            .style(id)
            .and_then(|s| s.word(silvan_schema::css::Property::Cursor))
        {
            None | Some("auto") if self.editors.contains_key(&id) => "text",
            None | Some("auto") => "default",
            Some(cursor) => cursor,
        }
    }
    fn eligible(&self, id: NodeId) -> bool {
        self.document.node(id).is_some()
            && self.layout.visible(id)
            && self.layout.bounds(id).is_some()
            && !self.disabled(id)
            && self.modal().is_none_or(|m| self.inside(m, id))
    }
    fn disabled(&self, id: NodeId) -> bool {
        self.command_id(id)
            .is_some_and(|key| !self.router.commands.available(key, self.modal()))
            || self.attr(id, "disabled").is_some()
            || crate::cascade::disabled_control(&self.document, id)
            || self.attr(id, "aria-disabled") == Some("true")
    }
    fn is_cell(&self, id: NodeId) -> bool {
        matches!(self.tag(id), Some("td" | "th")) && self.table_cell(id).is_some()
    }
    fn custom_action(&self, id: NodeId) -> bool {
        self.document
            .custom
            .get(&id)
            .is_some_and(|e| e.interactive())
    }
    fn focusable(&self, id: NodeId) -> bool {
        self.eligible(id)
            && (self.widget(id) != Widget::Other
                || self.attr(id, "tabindex").is_some()
                || self.is_cell(id)
                || self.custom_action(id)
                || self.active_popup() == Some(id)
                || self.modal() == Some(id))
    }
    fn radio_group(&self, id: NodeId) -> Vec<NodeId> {
        self.document
            .radio_group(id)
            .into_iter()
            .filter(|&o| self.eligible(o))
            .collect()
    }
    fn radio_stop(&self, id: NodeId) -> bool {
        if self.widget(id) != Widget::Radio {
            return true;
        }
        let group = self.radio_group(id);
        let active = group
            .iter()
            .find(|&&r| self.document.is_checked(r))
            .or(group.first());
        active == Some(&id)
    }
    fn tabs(&self) -> Vec<NodeId> {
        let mut list: Vec<_> = self
            .document
            .subtree(self.modal().unwrap_or(self.root))
            .into_iter()
            .filter(|&id| {
                self.focusable(id)
                    && Some(id) != self.modal()
                    && self.tabindex(id) >= 0
                    && !self.is_cell(id)
                    && self.radio_stop(id)
            })
            .collect();
        list.sort_by_key(|&id| {
            let t = self.tabindex(id);
            if t > 0 { t as u32 } else { u32::MAX }
        });
        list
    }
    fn tabindex(&self, id: NodeId) -> i32 {
        self.attr(id, "tabindex")
            .and_then(|s| s.parse().ok())
            .unwrap_or(0)
    }
    fn focus(&mut self, target: Option<NodeId>) {
        let target = target.filter(|&id| self.focusable(id)).map(|id| {
            if matches!(self.tag(id), Some("td" | "th"))
                && let Some((root, pos)) = self.table_cell(id)
            {
                self.document.tables[&root].select(pos);
                root
            } else {
                if let Some(table) = self.document.tables.get(&id) {
                    table.request_reveal();
                }
                id
            }
        });
        // An explicit focus request (including assistive technology) supersedes
        // the control saved before this window lost native focus.
        if target.is_some() {
            self.restore_focus = None;
        }
        if target == self.focused() {
            return;
        }
        self.document.cancel_device();
        self.router.cancel();
        if let Some(panel) = self.active_popup()
            && self.focused().is_some_and(|id| self.inside(panel, id))
            && !target.is_some_and(|id| self.inside(panel, id))
        {
            self.layout.popups.clear();
        }
        if let Some(old) = self.state.focused.take() {
            self.end_typing(old);
            self.cancel_composition(old);
            if let Some(field) = self.document.validation.get(&old) {
                if !field.explicit_commit() {
                    self.commit_field(old);
                }
            } else if let Some(e) = self.editors.get(&old) {
                let value = e.value().to_owned();
                if self.focus_value.as_ref() != Some(&value) {
                    self.document
                        .dispatch(old, "change", EventData::Value(value));
                }
            }
            self.document.dispatch(old, "blur", EventData::None);
        }
        self.space_down = None;
        self.popup = None;
        self.focused_explorer = target.and_then(|id| {
            if self.document.explorers.contains_key(&id) {
                return Some(id);
            }
            let (root, key) = self.explorer_item(id)?;
            self.document.explorers[&root].set_cursor(key);
            Some(root)
        });
        self.focused_tree = target.and_then(|id| {
            if self.document.trees.contains_key(&id) {
                return Some(id);
            }
            let (root, key) = self.tree_item(id)?;
            self.document.trees[&root].focus(key);
            Some(root)
        });
        self.state.focused = target;
        self.focus_value = target
            .and_then(|id| self.editors.get(&id))
            .map(|e| e.value().to_owned());
        if let Some(id) = target {
            self.reveal_caret = true;
            self.layout.reveal(id);
            self.document.dispatch(id, "focus", EventData::None);
        }
    }
    fn traverse(&mut self, backwards: bool) {
        let tabs = self.tabs();
        let n = tabs.len();
        if n == 0 {
            self.focus(self.modal());
            return;
        }
        let current = tabs
            .iter()
            .position(|&id| Some(id) == self.focused_explorer.or(self.focused()));
        let next = if backwards {
            current.map_or(n - 1, |i| (i + n - 1) % n)
        } else {
            current.map_or(0, |i| (i + 1) % n)
        };
        self.focus(Some(tabs[next]));
    }
    /// Refresh and surface rejected keyed updates without discarding the live view.
    pub fn try_refresh(&mut self) -> Result<(), crate::Error> {
        self.refresh().map_err(|e| crate::Error::Input(e.into()))?;
        self.check_updates()
    }

    fn check_updates(&mut self) -> Result<(), crate::Error> {
        self.document
            .take_key_conflict()
            .map_or(Ok(()), |e| Err(e.into()))
    }

    /// Flush bindings, reconcile control state and rebuild the current scene geometry.
    pub fn refresh(&mut self) -> Result<(), String> {
        self.refresh_input(true)
    }

    /// Compare retained updates with full cascade, projection and control discovery.
    /// The logical document, input state and animation clock remain live.
    #[cfg(feature = "devtools")]
    pub fn force_full_refresh(&mut self, enabled: bool) {
        self.force_full = enabled;
    }

    fn refresh_input(&mut self, drawing_only: bool) -> Result<(), String> {
        Counter::InputRefreshNs.measure(self.root, || self.refresh_inner(drawing_only))
    }

    fn refresh_inner(&mut self, _drawing_only: bool) -> Result<(), String> {
        let mut checked_hover = false;
        #[cfg(feature = "canvas")]
        let mut first = true;
        loop {
            Counter::SignalFlushNs.measure(self.root, || self.document.flush_into(|_| {}));
            #[cfg(feature = "devtools")]
            if self.force_full {
                self.layout.invalidate_projection();
                self.membership = None;
                #[cfg(feature = "accessibility")]
                self.semantics.reset_membership();
            }
            let before = self.state;
            let restore = self.dialogs.last().and_then(|p| p.1);
            let old_modal = self.modal();
            self.dialogs.retain(|(id, _)| {
                self.document
                    .node(*id)
                    .and_then(|n| n.attribute("open"))
                    .is_some()
            });
            self.layout.modal = self.modal();
            // A pointer release must not end a held Space activation, or
            // vice versa. Keep the two lifetimes separate until styling.
            let interaction = Interaction {
                active: self.state.active.or(self.space_down),
                ..self.state
            };
            #[cfg(feature = "canvas")]
            if std::mem::take(&mut first)
                && _drawing_only
                && !self.reveal_caret
                && self.popup.is_none()
                && old_modal == self.modal()
                && self.lists.is_empty()
                && !self.document.explorers.values().any(|m| m.pending())
                && self.document.tables.is_empty()
                && !self
                    .document
                    .trees
                    .values()
                    .any(crate::Tree::reveal_pending)
            {
                if self.layout.refresh_drawings(
                    &self.document,
                    self.root,
                    self.viewport,
                    interaction,
                ) {
                    return Ok(());
                }
                if let Some(id) = self.document.last_value_edit
                    && self.editors.contains_key(&id)
                    && self.tag(id) == Some("input")
                    && !self.disabled(id)
                    && self.layout.refresh_field(
                        &self.document,
                        id,
                        self.root,
                        self.viewport,
                        interaction,
                    )?
                {
                    self.sync_editor(id, self.widget(id));
                    let r = self.layout.local_bounds(id).unwrap();
                    let visual = self.editor_visual(id, r, false, self.layout.paint_color(id))?;
                    self.layout.patch_field(id, &visual.commands);
                    self.visuals.insert(id, visual);
                    #[cfg(feature = "accessibility")]
                    self.semantics.sync(
                        &self.document,
                        self.root,
                        &[id],
                        &self.editors,
                        &self.visuals,
                    );
                    if self.layout.refresh_drawings(
                        &self.document,
                        self.root,
                        self.viewport,
                        interaction,
                    ) {
                        return Ok(());
                    }
                }
            }
            let laid_out = Counter::LayoutUpdateNs.measure(self.root, || {
                self.layout
                    .update(&self.document, self.root, self.viewport, interaction)
            })?;
            let mut rows_changed = false;
            for (root, dock) in &self.document.docks {
                if let Some(bounds) = self.layout.bounds(*root) {
                    rows_changed |= dock.set_bounds(bounds);
                }
            }
            self.lists.retain(|id, list| {
                if self.document.node(*id).is_none() {
                    return false;
                }
                let offset = self.layout.scroll_offset(*id).unwrap_or_default()[1];
                let height = self.layout.local_bounds(*id).map_or(0., |r| r.height);
                rows_changed |= list.place(offset, height);
                true
            });
            rows_changed |= self.refresh_tables();
            rows_changed |= self.refresh_explorers();
            rows_changed |= self.reveal_tree_items();
            if rows_changed {
                continue;
            }
            if self
                .layout
                .popups
                .iter()
                .any(|p| !self.focusable(p.anchor) || self.layout.bounds(p.panel).is_none())
            {
                self.dismiss_popup();
                continue;
            }
            if let Some(modal) = self.modal()
                && self.layout.bounds(modal).is_none()
            {
                self.dialogs.pop();
                self.document.set_attr(modal, "open", None);
                self.focus(restore);
                continue;
            }
            if old_modal != self.modal() {
                self.focus(restore);
            }
            self.recover_tree_focus();
            self.recover_explorer_focus();
            let tab = self.document.docks.iter().find_map(|(&root, dock)| {
                let key = dock.take_focus()?.0.to_string();
                self.document
                    .subtree(root)
                    .into_iter()
                    .find(|&id| self.attr(id, "data-dock-tab") == Some(&key))
            });
            if let Some(tab) = tab {
                self.focus(Some(tab));
            }
            if self.focused().is_some_and(|id| !self.focusable(id)) {
                if let Some(panel) = self.active_popup() {
                    self.focus_panel(panel);
                } else if self.focused() == self.popup_return {
                    // A command may remove its opener during this same dispatch.
                    let fallback = self.tabs().first().copied().or(self.modal());
                    self.focus(fallback);
                } else {
                    self.focus(None);
                }
            }
            if let Some(id) = self.focused()
                && self.attr(id, "readonly").is_some()
                && self.editors.get(&id).is_some_and(Editor::composing)
            {
                self.cancel_composition(id);
                continue;
            }
            if self.captured().is_some_and(|id| !self.eligible(id)) {
                self.cancel_capture();
                // Cancellation handlers can write signals even when there
                // was no active primary control to change interaction state.
                continue;
            }
            // Reflow can move a different box under a stationary pointer.
            // Limit the recheck since :hover itself can affect geometry.
            if laid_out && !checked_hover {
                self.retarget_hover();
                checked_hover = true;
            } else if self.state.hovered.is_some_and(|id| {
                !self.layout.visible(id)
                    || self.layout.bounds(id).is_none()
                    || self.modal().is_some_and(|m| !self.inside(m, id))
            }) {
                self.state.hovered = None;
            }
            if self.state == before && !self.publish_table_viewports() {
                break;
            }
        }
        self.popup_return = None;
        if let Some(select) = self.popup {
            if self.widget(select) != Widget::Select || !self.focusable(select) {
                self.popup = None;
            } else if let Some(o) = self.highlight
                && (self.disabled(o) || !self.options_for(select).contains(&o))
            {
                self.highlight = None;
            }
        }
        let membership = (self.root, self.document.structure_revision);
        if self.membership != Some(membership) {
            self.controls = self
                .document
                .subtree(self.root)
                .into_iter()
                .filter(|&id| {
                    matches!(
                        self.tag(id),
                        Some("input" | "textarea" | "select" | "button")
                    )
                })
                .collect();
            let controls: std::collections::HashSet<_> = self.controls.iter().copied().collect();
            self.editors.retain(|id, _| controls.contains(id));
            self.membership = Some(membership);
        }
        for index in 0..self.controls.len() {
            let id = self.controls[index];
            let kind = self.widget(id);
            if matches!(kind, Widget::Text | Widget::Password | Widget::Multiline) {
                self.sync_editor(id, kind);
            } else {
                self.editors.remove(&id);
            }
        }
        if self.clipboard.as_ref().is_some_and(|write| {
            self.document.node(write.source).is_none()
                || self.widget(write.source) == Widget::Password
        }) {
            self.clipboard = None;
        }
        self.shaped_editors
            .retain(|id, _| self.editors.contains_key(id));
        self.refresh_visual_state()
    }
    fn sync_editor(&mut self, id: NodeId, kind: Widget) {
        Counter::EditorScans.at(id, 1);
        let password = kind == Widget::Password;
        // An editor edit already stored its normalized value. Skip copying
        // and normalizing the entire document again on a matching refresh.
        if let Some(e) = self.editors.get(&id)
            && e.is_password() == password
            && self.attr(id, "value") == Some(e.value())
        {
            return;
        }
        let value = self
            .attr(id, "value")
            .map(str::to_owned)
            .unwrap_or_else(|| self.text_content(id));
        let value = self.field_text(id, &value);
        let previous = self.editors.remove(&id).filter(|e| e.value() == value);
        let editor = match previous {
            Some(e) if e.is_password() == password => e,
            other => {
                // Carry only the selection across a change of protection.
                // Preedit and edit history belong to the old mode.
                let mut e = if password {
                    Editor::password(value)
                } else {
                    Editor::new(value)
                };
                if let Some(old) = other {
                    e.select(old.anchor(), old.caret());
                }
                e
            }
        };
        self.editors.insert(id, editor);
    }
    fn refresh_visual_state(&mut self) -> Result<(), String> {
        self.rebuild_visuals()?;
        if std::mem::take(&mut self.reveal_caret)
            && let Some(id) = self.focused()
            && let Some(caret) = self.visuals.get(&id).and_then(|v| v.local_caret)
            && self.layout.reveal_target(id, Some(caret))
        {
            self.rebuild_visuals()?;
        }
        #[cfg(feature = "accessibility")]
        self.semantics.sync(
            &self.document,
            self.root,
            &self.controls,
            &self.editors,
            &self.visuals,
        );
        Ok(())
    }
    /// Advance the retained scene and the geometry used for IME and AccessKit together.
    pub fn advance_animations(&mut self) -> Result<bool, String> {
        let changed = self.layout.advance_animations();
        if changed {
            self.refresh_visual_state()?;
        }
        Ok(changed)
    }
    #[cfg(any(feature = "animations", feature = "canvas"))]
    pub fn advance_animations_at(&mut self, now: std::time::Duration) -> Result<bool, String> {
        let changed = self.layout.advance_animations_at(now);
        if changed {
            self.refresh_visual_state()?;
        }
        Ok(changed)
    }
    pub fn scene(&self, clear: Color) -> DisplayList {
        Counter::PaintNs.measure(self.root, || self.paint_scene(clear))
    }
    fn paint_scene(&self, clear: Color) -> DisplayList {
        let active = self
            .focused()
            .and_then(|root| self.active_cell(root, self.document.tables.get(&root)?.active()));
        let mut scene = self
            .layout
            .paint_controls(clear, self.mode, true, |id, rect, out| {
                if active == Some(id) {
                    out.push(PaintCommand::FillRect(
                        Rect::new(rect.x, rect.y + rect.height - 2., rect.width, 2.),
                        Color([50, 130, 225, 255]),
                    ));
                }
                if let Some(v) = self.visuals.get(&id) {
                    out.extend(v.commands.iter().cloned());
                }
            });
        for (_, _, commands) in &self.options {
            scene.commands.extend(commands.iter().cloned());
        }
        scene
    }
    pub fn focus_node(&mut self, id: NodeId) -> Result<bool, String> {
        if !self.focusable(id) {
            return Ok(false);
        }
        // A programmatic focus transfer preserves the previous indicator,
        // including one shown for a pointer-focused text field.
        if let Some(old) = self.focused()
            && old != id
            && self
                .document
                .node(old)
                .is_some_and(crate::Node::supports_keyboard_entry)
        {
            self.layout.keyboard_focus = true;
        }
        self.focus(Some(id));
        self.refresh()?;
        Ok(true)
    }
    pub fn show_modal(&mut self, id: NodeId) -> Result<bool, String> {
        if !self.inside(self.root, id)
            || self.tag(id) != Some("dialog")
            || self.dialogs.iter().any(|(d, _)| *d == id)
        {
            return Ok(false);
        }
        self.cancel_capture();
        self.dismiss_popup();
        self.dialogs.push((id, self.focused()));
        self.document.set_attr(id, "open", Some(String::new()));
        self.refresh()?;
        if self.modal() != Some(id) {
            return Ok(false);
        }
        let first = self.tabs().first().copied().unwrap_or(id);
        // Make automatic dialog focus discoverable even for a mouse opener.
        self.layout.keyboard_focus = true;
        self.focus(Some(first));
        self.refresh()?;
        Ok(true)
    }
    pub fn close_modal(&mut self) -> Result<bool, String> {
        let Some((id, restore)) = self.dialogs.pop() else {
            return Ok(false);
        };
        self.document.set_attr(id, "open", None);
        self.layout.modal = self.modal();
        self.document.dispatch(id, "close", EventData::None);
        self.focus(restore.filter(|&n| self.eligible(n)));
        self.refresh()?;
        Ok(true)
    }
    fn options_for(&self, id: NodeId) -> Vec<NodeId> {
        self.document
            .subtree(id)
            .into_iter()
            .filter(|&n| self.tag(n) == Some("option"))
            .collect()
    }
    fn selected(&self, id: NodeId) -> Option<NodeId> {
        self.document.selected_option(id)
    }
    // Until the user navigates the popup, follow the live choice even when
    // the application changes it while the popup is open.
    fn highlighted(&self, select: NodeId) -> Option<NodeId> {
        self.highlight.or_else(|| self.selected(select))
    }
    fn open_select(&mut self, id: NodeId) {
        self.highlight = None;
        self.popup = Some(id);
    }
    fn scroll_options(&mut self, select: NodeId, steps: isize) {
        let options: Vec<_> = self
            .options_for(select)
            .into_iter()
            .filter(|&o| !self.disabled(o))
            .collect();
        if !options.is_empty() {
            let current = self.highlighted(select);
            let index = options
                .iter()
                .position(|&o| Some(o) == current)
                .unwrap_or(0);
            self.highlight =
                Some(options[index.saturating_add_signed(steps).min(options.len() - 1)]);
        }
    }
    fn select(&mut self, id: NodeId, opt: NodeId) {
        if self.disabled(opt) {
            return;
        }
        self.popup = None;
        if let Some(value) = self.document.choose_option(id, opt) {
            self.notify_value(id, value, true);
        }
    }
    fn set_value(&mut self, id: NodeId, value: String, change: bool) {
        if self.attr(id, "value") == Some(&value) {
            return;
        }
        self.document.set_attr(id, "value", Some(value.clone()));
        if let Some((root, key)) = self.explorer_item(id) {
            self.document.explorers[&root].set_draft(key, value.clone());
        }
        self.notify_value(id, value, change);
    }
    fn notify_value(&mut self, id: NodeId, value: String, change: bool) {
        self.document
            .dispatch(id, "input", EventData::Value(value.clone()));
        if change {
            self.document
                .dispatch(id, "change", EventData::Value(value));
        }
    }
    fn range(&self, id: NodeId) -> (f64, f64, f64, f64) {
        let num = |name: &str, default: f64| {
            self.attr(id, name)
                .and_then(|v| v.parse::<f64>().ok())
                .filter(|v| v.is_finite())
                .unwrap_or(default)
        };
        let min = num("min", 0.);
        let max = num("max", 100.).max(min);
        let step = num("step", 1.);
        let step = if step > 0. { step } else { 1. };
        (
            min,
            max,
            step,
            num("value", min + (max - min) / 2.).clamp(min, max),
        )
    }
    fn set_range(&mut self, id: NodeId, n: f64, change: bool) {
        let (min, max, step, _) = self.range(id);
        let value = (min + ((n - min) / step).round() * step).clamp(min, max);
        if value.is_finite() {
            self.set_value(id, value.to_string(), change);
        }
    }
    fn activate(&mut self, id: NodeId) -> Result<(), String> {
        self.activate_from(id, id, None, None)
    }
    fn activate_from(
        &mut self,
        id: NodeId,
        source: NodeId,
        point: Option<[f32; 2]>,
        prior_cursor: Option<u64>,
    ) -> Result<(), String> {
        if !self.eligible(id) || !self.document.dispatch(source, "click", EventData::None) {
            return Ok(());
        }
        if !self.inside(id, source) && !self.document.dispatch(id, "click", EventData::None) {
            return Ok(());
        }
        if let Some(command) = self.command_id(id) {
            self.invoke_command(command);
            return Ok(());
        }
        if self.activate_explorer(id, point, prior_cursor) {
            return Ok(());
        }
        if let Some((root, key)) = self.tree_item(id) {
            let tree = &self.document.trees[&root];
            let disclosure =
                std::iter::successors(Some(source), |&node| self.document.node(node)?.parent())
                    .take_while(|&node| node != id)
                    .any(|node| self.attr(node, "data-tree-toggle").is_some());
            if disclosure && tree.is_branch(key) {
                tree.set_expanded(key, !tree.is_expanded(key));
            } else {
                tree.select(Some(key));
            }
            return Ok(());
        }
        if matches!(self.attr(id, "role"), Some("menuitem" | "menuitemcheckbox"))
            && self.popup_target(id).is_none()
            && self
                .active_popup()
                .is_some_and(|panel| self.inside(panel, id))
        {
            self.dismiss_popup();
        }
        if let Some((root, pos)) = self.table_cell(id) {
            let table = &self.document.tables[&root];
            table.select(pos);
            if pos.record.is_none() {
                table
                    .sort_by_column(pos.column)
                    .map_err(|e| e.to_string())?;
            }
        }
        if let Some(custom) = self.document.custom.get(&id)
            && custom.interactive()
        {
            custom.activate();
            return Ok(());
        }
        match self.widget(id) {
            Widget::Check | Widget::Radio => {
                if let Some(checked) = self.document.toggle(id) {
                    self.notify_value(id, checked.to_string(), true);
                }
            }
            Widget::Select => {
                if self.popup == Some(id) {
                    if let Some(opt) = self.highlighted(id) {
                        self.select(id, opt);
                    }
                    self.popup = None;
                } else {
                    self.open_select(id);
                }
            }
            Widget::Button => match self.attr(id, "command") {
                Some("show-popover") => {
                    if let Some(panel) = self.popup_target(id) {
                        self.show_popup(id, panel)?;
                    }
                }
                Some("hide-popover") => {
                    self.dismiss_popup();
                }
                Some("show-modal") => {
                    if let Some(d) = self
                        .attr(id, "commandfor")
                        .and_then(|v| self.document.find_id(self.root, v))
                    {
                        self.show_modal(d)?;
                    }
                }
                Some("close") => {
                    self.close_modal()?;
                }
                _ => {}
            },
            _ => {}
        }
        Ok(())
    }
    fn cancel_composition(&mut self, id: NodeId) {
        if let Some(e) = self.editors.get_mut(&id)
            && e.composing()
        {
            e.cancel_preedit();
            self.document
                .dispatch(id, "compositionend", EventData::Value(String::new()));
        }
    }
    fn commit_field(&mut self, id: NodeId) {
        if self.disabled(id)
            || self.attr(id, "readonly").is_some()
            || self.editors.get(&id).is_some_and(Editor::composing)
        {
            return;
        }
        let field = &self.document.validation[&id];
        let previous = field.value();
        let edited = field.is_custom() && field.is_dirty();
        if let Ok(value) = field.commit()
            && (previous != value || edited)
        {
            if edited {
                self.editors.get_mut(&id).unwrap().clear_history();
            }
            self.end_typing(id);
            self.document
                .dispatch(id, "change", EventData::Value(value));
        }
    }

    fn step_field(&mut self, id: NodeId, up: bool) {
        if self.attr(id, "readonly").is_some() || self.editors[&id].composing() {
            return;
        }
        let field = self.document.validation[&id].clone();
        if let Some(result) = field.custom_step(up) {
            match result {
                Ok(n) => {
                    let text = field.step_text(n);
                    if self
                        .document
                        .dispatch(id, "beforeinput", EventData::Value(text))
                        && let Ok(display) = field.apply_number(n)
                    {
                        self.editors.get_mut(&id).unwrap().clear_history();
                        self.notify_value(id, display, true);
                    }
                }
                Err(message) => {
                    let _ = field.reject::<()>(message);
                }
            }
            return;
        }
        if let Some(next) = field.step(up)
            && self.edit(id, Edit::SetValue(&next))
        {
            self.commit_field(id);
        }
    }

    fn edit(&mut self, id: NodeId, edit: Edit<'_>) -> bool {
        if self.attr(id, "readonly").is_some() {
            return false;
        }
        // Worker and button commits can leave the displayed text unchanged.
        if self
            .document
            .validation
            .get(&id)
            .is_some_and(|f| f.take_history_reset())
        {
            self.editors.get_mut(&id).unwrap().clear_history();
        }
        if matches!(edit, Edit::Undo | Edit::Redo)
            && !self.editors[&id].composing()
            && let Some(field) = self.document.validation.get(&id)
            && !(if matches!(edit, Edit::Undo) {
                self.editors[&id].can_undo()
            } else {
                self.editors[&id].can_redo()
            })
            && field.history(matches!(edit, Edit::Redo))
        {
            return true;
        }
        // History and a validated field's saved value can predate a stricter
        // limit. Restoring them still goes through beforeinput.
        let max = match edit {
            Edit::Undo | Edit::Redo => None,
            Edit::SetValue(text)
                if self
                    .document
                    .validation
                    .get(&id)
                    .is_some_and(|field| field.value() == text) =>
            {
                None
            }
            _ => self
                .attr(id, "maxlength")
                .and_then(|s| s.parse::<usize>().ok()),
        };
        let editor = self.editors.get_mut(&id).unwrap();
        let previous = max.map(|limit| (limit, editor.value().encode_utf16().count()));
        if !editor.apply(edit, |value| {
            if let Some((limit, old)) = previous {
                let len = value.encode_utf16().count();
                if len > limit && len >= old {
                    return false;
                }
            }
            self.document
                .dispatch(id, "beforeinput", EventData::Value(value.to_owned()))
        }) {
            return false;
        }
        let value = editor.value().to_owned();
        if let Some(field) = self.document.validation.get(&id) {
            field.edit(value.clone());
        }
        self.caret_hint = None;
        self.reveal_caret |= self.focused() == Some(id);
        self.set_value(id, value, false);
        true
    }
    fn field_text(&self, id: NodeId, text: &str) -> String {
        let mut text = text.replace("\r\n", "\n").replace('\r', "\n");
        if matches!(self.widget(id), Widget::Text | Widget::Password) {
            text.retain(|c| c != '\n');
        }
        text
    }
    fn insert(&mut self, id: NodeId, text: &str) {
        let text = self.field_text(id, text);
        self.edit(id, Edit::Replace(&text));
    }
    /// Pick a keyed canvas region at a logical window position. Honor the
    /// current modal, popups, CSS masks and topmost painted target.
    #[cfg(feature = "canvas")]
    pub fn canvas_hit(&self, id: NodeId, position: [f32; 2]) -> Option<u64> {
        let (binding, m) = self.canvas_target(id, position)?;
        binding.hits.pick(m, position, binding.tolerance)
    }
    /// All keyed occurrences at this position with the same eligibility
    /// checks and logical-pixel tolerance as canvas_hit, front to back.
    #[cfg(feature = "canvas")]
    pub fn canvas_hits(&self, id: NodeId, position: [f32; 2]) -> Vec<u64> {
        self.canvas_target(id, position)
            .map_or_else(Vec::new, |(binding, m)| {
                binding.hits.pick_all(m, position, binding.tolerance)
            })
    }
    #[cfg(feature = "canvas")]
    fn canvas_target(
        &self,
        id: NodeId,
        position: [f32; 2],
    ) -> Option<(&crate::document::CanvasBinding, kurbo::Affine)> {
        let binding = self.document.canvases.get(&id)?;
        if !self.eligible(id)
            || !self.layout.canvas_contains(id, position)
            || self.hit(position) != Some(id)
            || std::iter::successors(Some(id), |&n| self.document.node(n)?.parent())
                .any(|n| self.layout.style(n).is_some() && self.layout.opacity(n) <= 0.)
        {
            return None;
        }
        Some((binding, self.layout.canvas_to_window(id)?))
    }
    fn event_context(&self, id: NodeId, position: [f32; 2]) -> EventContext {
        #[cfg(not(feature = "canvas"))]
        let _ = (id, position);
        EventContext {
            #[cfg(feature = "canvas")]
            canvas_position: self.layout.canvas_point(id, position),
            #[cfg(feature = "canvas")]
            canvas_hit: self.canvas_hit(id, position),
            modifiers: self.modifiers,
            buttons: self.buttons,
            ..Default::default()
        }
    }

    /// Deliver a logical pointer sample. The view owns the held-button set.
    /// Synthetic calls preserve every sample even when a native drag opts into batching.
    pub fn handle_pointer(&mut self, input: PointerInput) -> Result<bool, String> {
        let PointerInput {
            pointer,
            action,
            modifiers,
            position,
        } = input;
        if !position.iter().all(|v| v.is_finite()) && action != PointerAction::Cancel {
            return Err("nonfinite pointer position".into());
        }
        let phase = match action {
            PointerAction::Down(button) | PointerAction::Up(button) => {
                let pressed = matches!(action, PointerAction::Down(_));
                if pointer == Pointer::Mouse {
                    return self.handle_mouse_button(button, pressed, position, modifiers);
                }
                if button != MouseButton::Primary {
                    return Ok(false);
                }
                if pressed {
                    PointerPhase::Down
                } else {
                    PointerPhase::Up
                }
            }
            PointerAction::Move => PointerPhase::Move,
            PointerAction::Cancel => PointerPhase::Cancel,
            PointerAction::Wheel(delta) => {
                if !delta.iter().all(|v| v.is_finite()) {
                    return Err("nonfinite wheel distance".into());
                }
                return self
                    .handle_with_modifiers(InputEvent::Scroll { position, delta }, modifiers);
            }
        };
        self.handle_with_modifiers(
            InputEvent::Pointer {
                pointer,
                phase,
                position,
            },
            modifiers,
        )
    }

    /// Apply input and report whether a new frame is needed. This is independent of
    /// default prevention, event propagation and the current pointer capture.
    pub fn handle_outcome(&mut self, event: InputEvent) -> Result<crate::Redraw, crate::Error> {
        let changed = self
            .handle(event)
            .map_err(|e| crate::Error::Input(e.into()))?;
        self.check_updates()?;
        Ok(if changed {
            crate::Redraw::Requested
        } else {
            crate::Redraw::Unchanged
        })
    }

    /// Apply a logical input event and flush its signal writes. True requests a new frame.
    pub fn handle(&mut self, event: InputEvent) -> Result<bool, String> {
        self.handle_with_modifiers(event, Modifiers::default())
    }

    /// Like [Self::handle], supplying modifiers for pointer and wheel dispatch.
    /// Key events always carry their own modifiers.
    pub fn handle_with_modifiers(
        &mut self,
        event: InputEvent,
        modifiers: Modifiers,
    ) -> Result<bool, String> {
        self.modifiers = modifiers;
        let drawing_only = matches!(
            event,
            InputEvent::Scroll { .. }
                | InputEvent::Pointer {
                    phase: PointerPhase::Move,
                    ..
                }
        ) && self
            .captured()
            .is_none_or(|id| self.tag(id) == Some("canvas"));
        let editing = matches!(
            &event,
            InputEvent::Key { pressed: true, .. }
                | InputEvent::Keyboard(crate::KeyInput { pressed: true, .. })
                | InputEvent::Commit(_)
                | InputEvent::Preedit(..)
        );
        match event {
            InputEvent::Pointer {
                pointer,
                phase,
                position,
            } => {
                if !self.pointer(pointer, phase, position)? {
                    return Ok(false);
                }
            }
            InputEvent::Scroll { position, delta } => {
                self.mouse_position = Some(position);
                if delta[0] == 0.
                    && let Some(body) = self.table_wheel_target(position)
                {
                    return self.scroll_table_to(
                        body,
                        self.layout.scroll_offset(body).unwrap()[1] + delta[1],
                    );
                }
                if let Some(select) = self.popup
                    && delta[1] != 0.
                    && self
                        .options
                        .iter()
                        .any(|(_, rect, _)| contains(*rect, position))
                {
                    self.scroll_options(select, delta[1].signum() as isize);
                    self.refresh_visual_state()?;
                    return Ok(true);
                }
                let Some(target) = self.hit(position) else {
                    return Ok(false);
                };
                let mut context = self.event_context(target, position);
                context.wheel = Some((position, delta));
                let allowed = self
                    .document
                    .dispatch_at(target, "wheel", EventData::None, context);
                if allowed && self.layout.scroll_at(position, delta) {
                    self.popup = None;
                    self.retarget_hover();
                } else if self.document.flush().is_empty() {
                    // Cancellation and scroll limits can still leave a dirty drawing.
                    return Ok(false);
                }
            }
            InputEvent::Leave => {
                self.mouse_position = None;
                if self.state.hovered.take().is_none() {
                    return Ok(false);
                }
            }
            InputEvent::WindowBlur => {
                self.devices.blurred = true;
                self.router.cancel();
                self.dismiss_popup();
                if self.focused().is_some() {
                    self.restore_focus = self.focused();
                }
                self.cancel_capture();
                self.focus(None);
                self.mouse_position = None;
                self.state.hovered = None;
            }
            InputEvent::WindowFocus => {
                self.devices.blurred = false;
                if let Some(id) = self.restore_focus.take() {
                    self.focus(Some(id));
                } else {
                    return Ok(false);
                }
            }
            InputEvent::Resize(size) => self.viewport = size,
            InputEvent::Key {
                key,
                pressed,
                repeat,
                modifiers,
                text,
            } => {
                self.key(
                    &crate::KeyInput {
                        key,
                        pressed,
                        repeat,
                        modifiers: modifiers.into(),
                        physical: None,
                        text,
                    },
                    modifiers,
                )?;
            }
            InputEvent::Keyboard(input) => self.key(&input, input.modifiers.legacy())?,
            InputEvent::Commit(s) => {
                if let Some(id) = self.focused().filter(|id| self.editors.contains_key(id)) {
                    if self.editors[&id].composing() {
                        self.document
                            .dispatch(id, "compositionend", EventData::Value(s.clone()));
                    }
                    self.insert(id, &s);
                    self.editors.get_mut(&id).unwrap().cancel_preedit();
                }
            }
            InputEvent::Preedit(s, c) => {
                self.router.cancel();
                if let Some(id) = self.focused().filter(|_| self.accepts_ime()) {
                    let cursor = c.map(|(a, b)| {
                        let offset = |n: usize| {
                            self.field_text(id, &s[..s.floor_char_boundary(n.min(s.len()))])
                                .len()
                        };
                        (offset(a), offset(b))
                    });
                    let s = self.field_text(id, &s);
                    let e = self.editors.get_mut(&id).unwrap();
                    let started = !e.composing() && !s.is_empty();
                    let ended = e.composing() && s.is_empty();
                    e.preedit(s.clone(), cursor);
                    if started {
                        if let Some(field) = self.document.validation.get(&id) {
                            field.supersede();
                        }
                        self.document
                            .dispatch(id, "compositionstart", EventData::None);
                    }
                    self.document.dispatch(
                        id,
                        if ended {
                            "compositionend"
                        } else {
                            "compositionupdate"
                        },
                        EventData::Value(s),
                    );
                }
            }
            InputEvent::CancelIme => {
                if let Some(id) = self.focused() {
                    self.cancel_composition(id);
                }
            }
        }
        self.reveal_caret |= editing;
        self.refresh_input(drawing_only)?;
        Ok(true)
    }
}
fn contains(r: Rect, p: [f32; 2]) -> bool {
    (r.x..r.x + r.width).contains(&p[0]) && (r.y..r.y + r.height).contains(&p[1])
}
