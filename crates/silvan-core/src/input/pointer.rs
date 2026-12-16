use super::*;
use crate::{
    PointerSampling,
    events::{CaptureRequest, Gesture},
};

impl InputView<'_> {
    pub(super) fn retarget_hover(&mut self) -> bool {
        let target = self.mouse_position.and_then(|p| self.hit(p));
        let changed = target != self.state.hovered;
        self.state.hovered = target;
        changed
    }

    pub(super) fn hit(&self, point: [f32; 2]) -> Option<NodeId> {
        self.hit_with_bar(point).map(|(id, _)| id)
    }
    fn hit_with_bar(&self, point: [f32; 2]) -> Option<(NodeId, Option<crate::layout::Bar>)> {
        if let Some((id, _, _)) = self.options.iter().find(|(_, r, _)| contains(*r, point)) {
            return Some((*id, None));
        }
        let (id, bar) = self.layout.hit_target(point)?;
        if self.modal().is_some_and(|m| !self.inside(m, id)) {
            return None;
        }
        let node = self.document.node(id)?;
        if node.text().is_some() {
            Some((node.parent().unwrap_or(id), bar))
        } else {
            Some((id, bar))
        }
    }
    fn control_target(&self, initial: NodeId) -> Option<NodeId> {
        if self.tag(initial) == Some("option") {
            return Some(initial);
        }
        let mut id = initial;
        loop {
            if self.tag(id) == Some("label")
                && let Some(control) = self.document.labeled_control(self.root, id)
            {
                return Some(control);
            }
            if self.widget(id) != Widget::Other
                || self.attr(id, "tabindex").is_some()
                || self.is_cell(id)
                || self.document.custom.contains_key(&id)
            {
                return Some(id);
            }
            let Some(parent) = self.document.node(id)?.parent() else {
                return Some(initial);
            };
            id = parent;
        }
    }
    fn custom_pointer(
        &self,
        id: NodeId,
        pointer: Pointer,
        phase: PointerPhase,
        p: [f32; 2],
    ) -> bool {
        if let Some(element) = self.document.custom.get(&id)
            && let Some(point) = self.layout.content_point(id, p)
        {
            element.pointer(pointer, phase, point);
            return true;
        }
        false
    }
    fn dispatch_pointer(
        &mut self,
        id: NodeId,
        kind: &'static str,
        pointer: Pointer,
        position: [f32; 2],
    ) -> bool {
        let mut context = self.event_context(id, position);
        if pointer == Pointer::Mouse && matches!(kind, "pointerdown" | "pointerup") {
            context.button = Some(MouseButton::Primary);
        } else if pointer != Pointer::Mouse {
            context.buttons = [false; 3];
        }
        self.route_pointer(id, kind, pointer, position, context)
    }

    fn route_pointer(
        &mut self,
        id: NodeId,
        kind: &'static str,
        pointer: Pointer,
        position: [f32; 2],
        context: EventContext,
    ) -> bool {
        let Some((outcome, request)) = self.document.deliver(
            id,
            kind,
            EventData::Pointer { pointer, position },
            context,
            None,
        ) else {
            return false;
        };
        match request {
            Some(CaptureRequest::Claim(sampling)) => {
                self.document.gesture = Some(Gesture {
                    target: id,
                    pointer,
                    position,
                    sampling,
                    auxiliary: kind == "auxdown",
                    context,
                });
                return true;
            }
            Some(CaptureRequest::Release) => {
                self.clear_pointer();
                return false;
            }
            None => {}
        }
        if let Some(gesture) = &mut self.document.gesture {
            gesture.position = position;
            gesture.context = context;
            if matches!(kind, "pointerup" | "pointercancel" | "auxcancel")
                || kind == "auxup" && self.auxiliary.is_none()
            {
                self.document.gesture = None;
            }
            return false;
        }
        !outcome.default_prevented
    }

    fn clear_pointer(&mut self) {
        self.document.gesture = None;
        self.buttons = [false; 3];
        self.auxiliary = None;
        self.capture = None;
        self.scrollbar_drag = None;
        self.state.active = None;
    }

    /// Whether a host can combine consecutive captured mouse moves. A
    /// pointermove listener receives every event unless the gesture explicitly
    /// requests [PointerSampling::LatestPerFrame].
    /// Direct calls to [Self::handle] always deliver the supplied events.
    pub fn can_coalesce_mouse_moves(&self) -> bool {
        if self.document.device.is_some() {
            return false;
        }
        if let Some(gesture) = self.document.gesture {
            return gesture.pointer == Pointer::Mouse
                && gesture.sampling == PointerSampling::LatestPerFrame;
        }
        // Thumb movement uses the original grab offset and never dispatches
        // pointermove to the content underneath the scrollbar.
        if let Some((pointer, ..)) = self.scrollbar_drag {
            return pointer == Pointer::Mouse;
        }
        let Some(c) = self.capture else { return false };
        if c.pointer != Pointer::Mouse || self.document.listens_on_path(c.target, "pointermove") {
            return false;
        }
        if let Some(element) = self.document.custom.get(&c.target) {
            return element.coalesce_mouse_moves();
        }
        // A range's change event is committed on release. Live input listeners
        // must still see every intermediate value.
        self.widget(c.target) == Widget::Range && !self.document.listens_on_path(c.target, "input")
    }

    /// True for a button whose press the view accepted and has yet to release or cancel.
    pub fn mouse_button_held(&self, button: MouseButton) -> bool {
        self.buttons[button as usize]
    }

    /// Supply a mouse press or release in logical window pixels. Primary input
    /// follows the ordinary pointer path. An `auxdown` listener on the hit path
    /// opts into middle and secondary gestures with separate capture.
    /// Send motion and cancellation through [Self::handle_with_modifiers].
    pub fn handle_mouse_button(
        &mut self,
        button: MouseButton,
        pressed: bool,
        position: [f32; 2],
        modifiers: Modifiers,
    ) -> Result<bool, String> {
        if button == MouseButton::Primary {
            let phase = if pressed {
                PointerPhase::Down
            } else {
                PointerPhase::Up
            };
            return self.handle_with_modifiers(
                InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase,
                    position,
                },
                modifiers,
            );
        }
        if self.capture.is_some()
            || self.document.device.is_some()
            || self.scrollbar_drag.is_some()
            || self.mouse_button_held(MouseButton::Primary)
            || self.mouse_button_held(button) == pressed
        {
            return Ok(false);
        }
        let id = if let Some((target, _)) = self.auxiliary {
            target
        } else {
            let Some((id, None)) = self.hit_with_bar(position) else {
                return Ok(false);
            };
            if !self.eligible(id)
                || !(self.document.listens_on_path(id, "auxdown")
                    || button == MouseButton::Secondary && self.context_menu(id).is_some())
            {
                return Ok(false);
            }
            id
        };
        self.modifiers = modifiers;
        self.mouse_position = Some(position);
        let hover_changed = self.retarget_hover();
        self.buttons[button as usize] = pressed;
        self.auxiliary = (self.mouse_button_held(MouseButton::Middle)
            || self.mouse_button_held(MouseButton::Secondary))
        .then_some((id, position));
        let kind = if pressed { "auxdown" } else { "auxup" };
        let mut context = self.event_context(id, position);
        context.button = Some(button);
        if self.route_pointer(id, kind, Pointer::Mouse, position, context)
            && !pressed
            && button == MouseButton::Secondary
            && let Some((anchor, panel)) = self.context_menu(id)
        {
            return self.show_popup_at(anchor, panel, position);
        }
        if self.document.flush().is_empty() && !hover_changed {
            return Ok(false);
        }
        self.refresh()?;
        Ok(true)
    }

    pub(super) fn cancel_capture(&mut self) {
        self.document.cancel_device();
        self.buttons = [false; 3];
        if let Some((id, last)) = self.auxiliary.take() {
            self.dispatch_pointer(id, "auxcancel", Pointer::Mouse, last);
        }
        self.scrollbar_drag = None;
        if let Some(c) = self.capture.take() {
            if self.document.gesture.is_none() {
                self.custom_pointer(c.target, c.pointer, PointerPhase::Cancel, c.last);
            }
            self.dispatch_pointer(c.target, "pointercancel", c.pointer, c.last);
        }
        self.clear_pointer();
    }
    pub(super) fn pointer(
        &mut self,
        pointer: Pointer,
        phase: PointerPhase,
        p: [f32; 2],
    ) -> Result<bool, String> {
        if let Some(session) = &self.document.device {
            if phase == PointerPhase::Cancel {
                self.document.cancel_device();
                return Ok(true);
            }
            if !session.controller() || phase != PointerPhase::Down {
                return Ok(false);
            }
            self.document.cancel_device();
        }
        if let Some((id, _)) = self.auxiliary {
            match (pointer, phase) {
                (Pointer::Mouse, PointerPhase::Move) => {
                    self.mouse_position = Some(p);
                    self.auxiliary = Some((id, p));
                    self.dispatch_pointer(id, "auxmove", pointer, p);
                }
                (Pointer::Mouse, PointerPhase::Cancel) => {
                    self.mouse_position = None;
                    self.cancel_capture();
                }
                _ => return Ok(false),
            }
            return Ok(self.retarget_hover() || !self.document.flush().is_empty());
        }
        if self.capture.is_some_and(|c| c.pointer != pointer)
            || self
                .scrollbar_drag
                .is_some_and(|(owner, ..)| owner != pointer)
            || (phase == PointerPhase::Down && self.capture.is_some())
        {
            return Ok(false);
        }
        if phase == PointerPhase::Down {
            self.layout.keyboard_focus = false;
        }
        if pointer == Pointer::Mouse && phase != PointerPhase::Move {
            self.buttons[MouseButton::Primary as usize] = phase == PointerPhase::Down;
        }
        if let Some((_, id, axis, grab)) = self.scrollbar_drag {
            if phase == PointerPhase::Move {
                self.layout.drag_scrollbar(id, axis, p, grab);
            }
            if matches!(phase, PointerPhase::Up | PointerPhase::Cancel) {
                self.scrollbar_drag = None;
            }
            if pointer == Pointer::Mouse {
                self.mouse_position = (phase != PointerPhase::Cancel).then_some(p);
                self.retarget_hover();
            }
            return Ok(true);
        }
        let target = self.hit_with_bar(p);
        let actual = target.map(|(id, _)| id);
        // Down and up carry their own coordinates. Touch contact activates
        // the target but does not provide a hovering pointer.
        let old_hover = self.state.hovered;
        if pointer == Pointer::Mouse {
            self.mouse_position = (phase != PointerPhase::Cancel).then_some(p);
            self.state.hovered = if phase == PointerPhase::Cancel {
                None
            } else {
                actual
            };
        }
        if phase == PointerPhase::Down
            && let Some((_, Some(bar))) = target
            && actual == Some(bar.id)
            && let Some(local) = self.layout.local_point(bar.id, p)
        {
            let (start, size) = if bar.axis == 0 {
                (bar.thumb.x, bar.thumb.width)
            } else {
                (bar.thumb.y, bar.thumb.height)
            };
            let within = local[bar.axis] - start;
            let grab = if (0. ..=size).contains(&within) {
                within
            } else {
                size * 0.5
            };
            self.scrollbar_drag = Some((pointer, bar.id, bar.axis, grab));
            self.layout.drag_scrollbar(bar.id, bar.axis, p, grab);
            return Ok(true);
        }
        let hit = actual.and_then(|id| self.control_target(id));
        match phase {
            PointerPhase::Down => {
                while let Some(popup) = self.layout.popups.last().copied()
                    && !actual.is_some_and(|id| self.inside(popup.panel, id))
                {
                    self.pop_panel();
                    if hit == Some(popup.anchor) {
                        return Ok(true);
                    }
                }
                if let Some(opt) = hit
                    && let Some(select) = self.popup
                    && self.options_for(select).contains(&opt)
                {
                    self.capture = Some(Capture {
                        pointer,
                        target: select,
                        option: Some(opt),
                        initial_range: None,
                        explorer_cursor: None,
                        origin: p,
                        last: p,
                        panning: false,
                    });
                    return Ok(true);
                }
                if hit != self.popup {
                    self.popup = None;
                }
                let Some(id) = hit.filter(|&id| self.eligible(id)) else {
                    return Ok(true);
                };
                if !self.dispatch_pointer(actual.unwrap_or(id), "pointerdown", pointer, p) {
                    return Ok(true);
                }
                let claimed = self.document.gesture.is_some();
                let id = self.document.gesture.map_or(id, |g| g.target);
                if !claimed {
                    self.custom_pointer(id, pointer, phase, p);
                }
                // Focus follows the press, while Shift selection on release
                // needs the old cursor if there is no surviving anchor.
                let explorer_cursor = self
                    .explorer_item(id)
                    .and_then(|(root, _)| self.document.explorers[&root].cursor());
                self.focus(Some(id));
                self.capture = Some(Capture {
                    pointer,
                    target: id,
                    explorer_cursor,
                    option: None,
                    initial_range: (self.widget(id) == Widget::Range).then(|| self.range(id).3),
                    origin: p,
                    last: p,
                    panning: false,
                });
                // Capture routes events to the control. Styling starts at
                // the pressed descendant and includes its ancestors.
                self.state.active = actual;
                if claimed {
                    return Ok(true);
                }
                if pointer == Pointer::Mouse && self.widget(id) == Widget::Other {
                    self.layout
                        .select_point(&self.document, self.root, p, false);
                } else {
                    self.layout.clear_selection();
                }
                self.drag_control(id, p, false);
            }
            PointerPhase::Move => {
                let Some(c) = self.capture else {
                    let handled = actual.is_some_and(|id| {
                        self.dispatch_pointer(id, "pointermove", pointer, p)
                            && self.eligible(id)
                            && self.custom_pointer(id, pointer, phase, p)
                    });
                    return Ok(handled
                        || old_hover != self.state.hovered
                        || !self.document.flush().is_empty());
                };
                if !self.dispatch_pointer(c.target, "pointermove", pointer, p) {
                    if let Some(capture) = &mut self.capture {
                        capture.last = p;
                    }
                    return Ok(true);
                }
                self.custom_pointer(c.target, pointer, phase, p);
                let pan = c.panning
                    || (matches!(pointer, Pointer::Touch(_))
                        && self.widget(c.target) != Widget::Range
                        && (p[0] - c.origin[0]).hypot(p[1] - c.origin[1]) > 6.);
                let mut origin = c.origin;
                if pan && c.option.is_some() && self.popup == Some(c.target) {
                    let row = (self.layout.style(c.target).unwrap().font_size() * 1.8).max(24.);
                    let steps = ((origin[1] - p[1]) / row) as isize;
                    if steps != 0 {
                        self.scroll_options(c.target, steps);
                        origin[1] -= steps as f32 * row;
                    }
                } else if pan {
                    self.layout
                        .scroll_from(c.target, [c.last[0] - p[0], c.last[1] - p[1]]);
                    self.state.active = None;
                } else {
                    if pointer == Pointer::Mouse && self.widget(c.target) == Widget::Other {
                        self.layout.select_point(&self.document, self.root, p, true);
                    }
                    self.drag_control(c.target, p, true);
                }
                self.capture = Some(Capture {
                    last: p,
                    panning: pan,
                    origin,
                    ..c
                });
            }
            PointerPhase::Up => {
                let Some(c) = self.capture.take() else {
                    return Ok(old_hover != self.state.hovered);
                };
                self.state.active = None;
                if self.dispatch_pointer(c.target, "pointerup", pointer, p) {
                    self.custom_pointer(c.target, pointer, phase, p);
                    if c.panning {
                        return Ok(true);
                    }
                    if let Some(opt) = hit
                        && c.option == Some(opt)
                        && self.popup == Some(c.target)
                        && self.options_for(c.target).contains(&opt)
                    {
                        self.select(c.target, opt);
                    } else if hit == Some(c.target) {
                        self.activate_from(
                            c.target,
                            actual.unwrap_or(c.target),
                            Some(p),
                            c.explorer_cursor,
                        )?;
                    } else if pointer == Pointer::Mouse
                        && let Some(to) = hit
                        && (p[0] - c.origin[0]).hypot(p[1] - c.origin[1]) >= 6.
                    {
                        self.explorer_drop(c.target, to);
                    }
                    if let Some(initial) = c.initial_range
                        && self.range(c.target).3 != initial
                    {
                        let v = self.range(c.target).3.to_string();
                        self.document
                            .dispatch(c.target, "change", EventData::Value(v));
                    }
                }
            }
            PointerPhase::Cancel => self.cancel_capture(),
        }
        Ok(true)
    }
    fn drag_control(&mut self, id: NodeId, point: [f32; 2], extend: bool) {
        let Some(point) = self.layout.local_point(id, point) else {
            return;
        };
        // Mutable text controls always contain their own selection (CSS UI 4).
        let selection_mode = if self.attr(id, "readonly").is_some() {
            self.layout.style(id).map(|s| s.user_select)
        } else {
            None
        };
        if self.widget(id) == Widget::Range
            && let Some(r) = self.layout.local_bounds(id)
        {
            let (min, max, _, _) = self.range(id);
            let ratio = ((point[0] - r.x - 8.) / (r.width - 16.).max(1.)).clamp(0., 1.);
            self.set_range(id, min + (max - min) * f64::from(ratio), false);
        } else if let (Some(e), Some(v)) = (self.editors.get_mut(&id), self.visuals.get(&id))
            && let Some((slot, (i, _))) =
                v.stops()
                    .iter()
                    .enumerate()
                    .min_by(|(_, (_, a)), (_, (_, b))| {
                        let score = |r: &Rect| {
                            let r = v.scrolled(*r);
                            let dy = (point[1] - r.y).clamp(0., r.height) + r.y - point[1];
                            (dy.abs(), (r.x - point[0]).abs())
                        };
                        score(a)
                            .partial_cmp(&score(b))
                            .unwrap_or(std::cmp::Ordering::Equal)
                    })
        {
            self.caret_hint = Some((id, *i, slot));
            let byte = e.source_offset(*i);
            match selection_mode {
                Some(crate::cascade::SelectionMode::All) => e.select(0, usize::MAX),
                Some(crate::cascade::SelectionMode::None) => {}
                _ => e.select(if extend { e.anchor() } else { byte }, byte),
            }
        }
    }
}
