use crate::{InputWindowEvent, InputWindows, WindowAction};
use silvan_core::{Color, InputEvent, InputView, Modifiers, Pointer, PointerAction, PointerInput};
use silvan_core::{Error, KeyInput, KeyModifiers};
use std::time::{Duration, Instant};
use winit::{
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key, KeyCode, ModifiersState, NamedKey, PhysicalKey},
    window::{CursorIcon, ImePurpose, Window},
};

pub fn run_input_window(
    title: &str,
    size: [u32; 2],
    view: InputView<'_>,
    clear: Color,
) -> Result<(), Error> {
    run_input_window_with(title, size, view, clear, |_| Ok(WindowAction::Keep))
}
/// As above, with a callback after each successful presentation (e.g. a smoke test).
pub fn run_input_window_with<'a>(
    title: &str,
    size: [u32; 2],
    view: InputView<'a>,
    clear: Color,
    presented: impl FnMut(&mut InputView<'a>) -> Result<WindowAction, Error> + 'a,
) -> Result<(), Error> {
    run_input_window_with_textures(title, size, view, clear, Default::default(), presented)
}
/// Run a retained input window with device-local texture producers and a presentation callback.
pub fn run_input_window_with_textures<'a>(
    title: &str,
    size: [u32; 2],
    view: InputView<'a>,
    clear: Color,
    textures: silvan_wgpu::ExternalTextures,
    presented: impl FnMut(&mut InputView<'a>) -> Result<WindowAction, Error> + 'a,
) -> Result<(), Error> {
    let mut presented = presented;
    let mut windows = InputWindows::<()>::new()?;
    windows.set_external_textures(textures);
    windows.add(
        title,
        size,
        view,
        Some(clear),
        move |event, view, _| match event {
            InputWindowEvent::Presented => presented(view),
            _ => Ok(WindowAction::Keep),
        },
    );
    windows.run()
}
fn mouse_button(button: MouseButton) -> Option<silvan_core::MouseButton> {
    use silvan_core::MouseButton as Button;
    match button {
        MouseButton::Left => Some(Button::Primary),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Right => Some(Button::Secondary),
        _ => None,
    }
}

fn wheel_input(cursor: [f64; 2], delta: MouseScrollDelta, scale: f64) -> ([f32; 2], [f32; 2]) {
    let logical = |p: [f64; 2]| p.map(|n| (n / scale) as f32);
    let delta = match delta {
        MouseScrollDelta::LineDelta(x, y) => [-x * 36., -y * 36.],
        MouseScrollDelta::PixelDelta(d) => logical([-d.x, -d.y]),
    };
    (logical(cursor), delta)
}

/// Physical-to-logical pointer adapter used by the desktop host. Keep one
/// per window when replaying native input. Non-pointer events return None.
#[derive(Default)]
pub struct DesktopPointer {
    cursor: Option<[f64; 2]>,
}

impl DesktopPointer {
    fn motion(&mut self, position: [f64; 2], scale: f64, modifiers: Modifiers) -> PointerInput {
        self.cursor = Some(position);
        PointerInput {
            pointer: Pointer::Mouse,
            position: position.map(|v| (v / scale) as f32),
            modifiers,
            action: PointerAction::Move,
        }
    }

    /// CursorLeft and focus loss clear the last position. Forward Leave and
    /// WindowBlur separately to the view. A release without coordinates cancels.
    pub fn translate(
        &mut self,
        event: &WindowEvent,
        scale: f64,
        modifiers: Modifiers,
    ) -> Option<PointerInput> {
        if !scale.is_finite() || scale <= 0. {
            return None;
        }
        let logical = |p: [f64; 2]| p.map(|v| (v / scale) as f32);
        let (position, action) = match event {
            WindowEvent::CursorMoved { position, .. } => {
                return Some(self.motion([position.x, position.y], scale, modifiers));
            }
            WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false) => {
                self.cursor = None;
                return None;
            }
            WindowEvent::MouseInput { button, state, .. } => {
                let button = mouse_button(*button)?;
                match (self.cursor, state) {
                    (Some(p), ElementState::Pressed) => (logical(p), PointerAction::Down(button)),
                    (Some(p), ElementState::Released) => (logical(p), PointerAction::Up(button)),
                    (None, ElementState::Released) => ([0.; 2], PointerAction::Cancel),
                    _ => return None,
                }
            }
            WindowEvent::MouseWheel { delta, .. } => {
                let (p, d) = wheel_input(self.cursor?, *delta, scale);
                (p, PointerAction::Wheel(d))
            }
            WindowEvent::Touch(t) => {
                let primary = silvan_core::MouseButton::Primary;
                return Some(PointerInput {
                    pointer: Pointer::Touch(t.id),
                    position: logical([t.location.x, t.location.y]),
                    modifiers,
                    action: match t.phase {
                        TouchPhase::Started => PointerAction::Down(primary),
                        TouchPhase::Moved => PointerAction::Move,
                        TouchPhase::Ended => PointerAction::Up(primary),
                        TouchPhase::Cancelled => PointerAction::Cancel,
                    },
                });
            }
            _ => return None,
        };
        Some(PointerInput {
            pointer: Pointer::Mouse,
            position,
            modifiers,
            action,
        })
    }
}

fn key_modifiers(state: ModifiersState, alt_graph: bool, text: Option<&str>) -> KeyModifiers {
    // Some layouts expose AltGraph as Ctrl+Alt plus printable text.
    // Never turn text entry into a platform accelerator.
    let control = state.control_key();
    let alt = state.alt_key();
    KeyModifiers {
        control,
        alt,
        shift: state.shift_key(),
        meta: state.super_key(),
        alt_graph: alt_graph
            || control && alt && text.is_some_and(|s| s.chars().any(|c| !c.is_control())),
    }
}

fn input_modifiers(state: ModifiersState) -> Modifiers {
    Modifiers {
        shortcut: if cfg!(target_os = "macos") {
            state.super_key()
        } else {
            state.control_key() && !state.alt_key()
        },
        shift: state.shift_key(),
        alt: state.alt_key(),
    }
}

// A line wheel sends discrete notches. Follow their cumulative destination
// using the frame clock. Pixel devices already supply their own motion curve.
struct WheelMotion {
    target: f32,
    sampled: Instant,
    end: Instant,
}

impl WheelMotion {
    fn new(offset: f32, now: Instant) -> Self {
        Self {
            target: offset,
            sampled: now,
            end: now,
        }
    }

    fn push(&mut self, dy: f32, limit: f32, smooth: bool, now: Instant) {
        // Clamp each event separately. A reversal at the end of the list
        // must respond immediately, even within a single frame.
        let target = (self.target + dy).clamp(0., limit);
        if target != self.target {
            self.target = target;
            self.end = if smooth {
                now + Duration::from_millis(100)
            } else {
                now
            };
        }
    }

    fn sample(&mut self, current: f32, now: Instant) -> f32 {
        if now >= self.end || self.end <= self.sampled {
            return self.target;
        }
        let remaining = (self.end - now).as_secs_f32() / (self.end - self.sampled).as_secs_f32();
        self.sampled = now;
        self.target + (current - self.target) * remaining * remaining
    }
}

pub(super) struct DesktopInput<'a> {
    pub replay_scale: Option<f64>,
    pub view: InputView<'a>,
    clear: Option<Color>,
    pointer: DesktopPointer,
    devices: crate::devices::NativeDevices,
    wheel: Option<(silvan_core::NodeId, WheelMotion)>,
    cursor_icon: Option<CursorIcon>,
    modifiers: ModifiersState,
    alt_graph: bool,
    clipboard: Option<arboard::Clipboard>,
    ime_focus: Option<(silvan_core::NodeId, ImePurpose)>,
}
impl<'a> DesktopInput<'a> {
    pub fn new(view: InputView<'a>, clear: Option<Color>) -> Self {
        Self {
            replay_scale: None,
            view,
            clear,
            pointer: DesktopPointer::default(),
            devices: Default::default(),
            wheel: None,
            cursor_icon: Some(CursorIcon::Default),
            modifiers: ModifiersState::empty(),
            alt_graph: false,
            clipboard: None,
            ime_focus: None,
        }
    }
    pub fn scene(&self) -> silvan_wgpu::DisplayList {
        self.view
            .scene(self.clear.unwrap_or(match self.view.layout.theme() {
                silvan_core::ColorScheme::Light => Color([255; 4]),
                silvan_core::ColorScheme::Dark => Color([27, 32, 35, 255]),
            }))
    }
    fn clipboard(&mut self) -> Option<&mut arboard::Clipboard> {
        if self.clipboard.is_none() {
            self.clipboard = arboard::Clipboard::new().ok();
        }
        self.clipboard.as_mut()
    }
    pub fn synchronize(&mut self, window: &Window) {
        if let Some(point) = self.pointer.cursor {
            let scale = self.scale(window);
            let cursor = self.view.cursor_at(point.map(|n| (n / scale) as f32));
            let icon = (cursor != "none").then(|| cursor.parse().unwrap_or(CursorIcon::Default));
            if self.cursor_icon != icon {
                if self.cursor_icon.is_some() != icon.is_some() {
                    window.set_cursor_visible(icon.is_some());
                }
                if let Some(icon) = icon {
                    window.set_cursor(icon);
                }
                self.cursor_icon = icon;
            }
        }
        let area = self.view.ime_area();
        let focus = self
            .view
            .focused()
            .filter(|_| self.view.accepts_ime())
            .map(|id| {
                let purpose = if self.view.editor(id).is_some_and(|e| e.is_password()) {
                    ImePurpose::Password
                } else {
                    ImePurpose::Normal
                };
                (id, purpose)
            });
        if self.ime_focus != focus {
            if self.ime_focus.is_some() {
                window.set_ime_allowed(false);
            }
            if let Some((_, purpose)) = focus {
                window.set_ime_purpose(purpose);
                window.set_ime_allowed(true);
            }
            self.ime_focus = focus;
        }
        if let Some(r) = area {
            let ratio = self.scale(window) / window.scale_factor();
            window.set_ime_cursor_area(
                LogicalPosition::new(f64::from(r.x) * ratio, f64::from(r.y) * ratio),
                LogicalSize::new(f64::from(r.width) * ratio, f64::from(r.height) * ratio),
            );
        }
    }
    pub fn created(&mut self, window: &Window) {
        let (width, overlay) = crate::scrollbar::metrics();
        self.view
            .layout
            .set_reduced_motion(crate::motion_preference::reduced());
        self.view.layout.set_scrollbar_metrics(width, overlay);
        self.modifiers = ModifiersState::empty();
        self.alt_graph = false;
        self.pointer.cursor = None;
        self.ime_focus = None;
        self.synchronize(window);
    }

    pub fn mouse_move(
        &mut self,
        position: [f64; 2],
        scale: f64,
        left: bool,
    ) -> Result<bool, String> {
        let modifiers = input_modifiers(self.modifiers);
        let input = self.pointer.motion(position, scale, modifiers);
        let mut changed = self.view.handle_pointer(input)?;
        if left {
            self.pointer.cursor = None;
            changed |= self
                .view
                .handle_with_modifiers(InputEvent::Leave, modifiers)?;
        }
        self.after_input(changed)
    }

    pub fn resize(&mut self, size: [f32; 2]) -> Result<bool, String> {
        self.view
            .handle_with_modifiers(InputEvent::Resize(size), input_modifiers(self.modifiers))
    }

    pub fn scrolling(&self) -> bool {
        self.wheel.is_some()
    }

    pub fn queue_wheel(&mut self, delta: MouseScrollDelta, scale: f64) -> bool {
        let Some(cursor) = self.pointer.cursor else {
            return false;
        };
        let (position, [dx, dy]) = wheel_input(cursor, delta, scale);
        if dx != 0. || dy == 0. || !dy.is_finite() || !self.modifiers.is_empty() {
            return false;
        }
        let Some(body) = self.view.table_wheel_target(position) else {
            return false;
        };
        if self.wheel.as_ref().is_some_and(|(id, _)| *id != body) {
            return false;
        }
        let now = Instant::now();
        let current = self.view.layout.scroll_offset(body).unwrap()[1];
        let limit = self.view.layout.scroll_limit(body).unwrap()[1];
        let smooth =
            matches!(delta, MouseScrollDelta::LineDelta(..)) && !self.view.layout.reduced_motion();
        let (_, motion) = self
            .wheel
            .get_or_insert_with(|| (body, WheelMotion::new(current, now)));
        motion.push(dy, limit, smooth, now);
        if motion.target == current {
            self.wheel = None;
        }
        true
    }

    // Ordered input settles pending movement before hit testing. During a
    // redraw advance at most once, even after a long burst of wheel events.
    pub fn advance_wheel(&mut self, frame: Option<Instant>) -> Result<bool, String> {
        let Some((body, mut motion)) = self.wheel.take() else {
            return Ok(false);
        };
        let Some(offset) = self.view.layout.scroll_offset(body) else {
            return Ok(false);
        };
        let next = frame.map_or(motion.target, |now| motion.sample(offset[1], now));
        let changed = self.view.scroll_table_to(body, next)?;
        if next != motion.target {
            self.wheel = Some((body, motion));
        }
        Ok(changed)
    }

    pub fn scale(&self, window: &Window) -> f64 {
        self.replay_scale.unwrap_or_else(|| window.scale_factor())
    }
    pub fn dispatch(&mut self, window: &Window, event: &WindowEvent) -> Result<bool, String> {
        let scale = self.scale(window);
        let logical = |p: [f64; 2]| p.map(|n| (n / scale) as f32);
        let modifiers = input_modifiers(self.modifiers);
        if let Some(sample) = self.devices.translate(event, self.pointer.cursor, scale)
            && let Some(changed) = self.view.handle_device(sample, modifiers)?
        {
            return self.after_input(changed);
        }
        if self.pointer.cursor.is_none()
            && self.view.device_uses_cursor()
            && matches!(
                event,
                WindowEvent::MouseInput {
                    state: ElementState::Released,
                    button: MouseButton::Back | MouseButton::Forward | MouseButton::Other(_),
                    ..
                } | WindowEvent::PinchGesture { .. }
                    | WindowEvent::PanGesture { .. }
            )
        {
            return self.view.cancel_device_input();
        }
        let event = match event {
            WindowEvent::Moved(_) => return self.view.cancel_device_input(),
            WindowEvent::CursorLeft { .. } if self.view.device_uses_cursor() => {
                self.pointer.cursor = None;
                self.view.handle(InputEvent::Leave)?;
                return self.view.cancel_device_input();
            }
            WindowEvent::Focused(true) => {
                let (width, overlay) = crate::scrollbar::metrics();
                let motion_changed = self
                    .view
                    .layout
                    .set_reduced_motion(crate::motion_preference::reduced());
                if self.view.layout.set_scrollbar_metrics(width, overlay) || motion_changed {
                    self.view.handle(InputEvent::WindowFocus)?;
                    self.view.refresh()?;
                    return Ok(true);
                }
                InputEvent::WindowFocus
            }
            WindowEvent::Focused(false) => {
                self.devices = Default::default();
                self.modifiers = ModifiersState::empty();
                self.alt_graph = false;
                self.pointer.cursor = None;
                InputEvent::WindowBlur
            }
            WindowEvent::Resized(size) => return self.resize(size.to_logical::<f32>(scale).into()),
            WindowEvent::ScaleFactorChanged { .. } => {
                self.view.cancel_input()?;
                let s = window.inner_size();
                InputEvent::Resize(logical([s.width.into(), s.height.into()]))
            }
            WindowEvent::CursorMoved { position, .. } => {
                return self.mouse_move([position.x, position.y], scale, false);
            }
            WindowEvent::CursorLeft { .. } => {
                self.pointer.cursor = None;
                InputEvent::Leave
            }
            WindowEvent::MouseInput { .. }
            | WindowEvent::Touch(_)
            | WindowEvent::MouseWheel { .. } => {
                let Some(sample) = self.pointer.translate(event, scale, modifiers) else {
                    return Ok(false);
                };
                if sample.action == PointerAction::Cancel
                    && sample.pointer == Pointer::Mouse
                    && let WindowEvent::MouseInput { button, .. } = event
                    && !mouse_button(*button).is_some_and(|b| self.view.mouse_button_held(b))
                {
                    return Ok(false);
                }
                let changed = self.view.handle_pointer(sample)?;
                return self.after_input(changed);
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
                return Ok(false);
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let pressed = event.state == ElementState::Pressed;
                if event.logical_key == Key::Named(NamedKey::AltGraph)
                    || cfg!(target_os = "windows")
                        && event.physical_key == PhysicalKey::Code(KeyCode::AltRight)
                        && (!pressed || self.modifiers.control_key())
                {
                    self.alt_graph = pressed;
                }
                let physical = match event.physical_key {
                    PhysicalKey::Code(code) => Some(format!("{code:?}")),
                    _ => None,
                };
                let key = match &event.logical_key {
                    Key::Named(NamedKey::Space) => " ".into(),
                    Key::Named(n) => format!("{n:?}"),
                    Key::Character(c) => c.to_string(),
                    Key::Dead(_) => return Ok(false),
                    _ => "Unidentified".into(),
                };
                let modifiers =
                    key_modifiers(self.modifiers, self.alt_graph, event.text.as_deref());
                let text = if pressed
                    && modifiers.legacy().shortcut
                    && key.eq_ignore_ascii_case("v")
                    && self.view.accepts_ime()
                {
                    self.clipboard().and_then(|c| c.get_text().ok())
                } else {
                    event.text.as_ref().map(ToString::to_string)
                };
                InputEvent::Keyboard(KeyInput {
                    key,
                    pressed,
                    physical,
                    repeat: event.repeat,
                    modifiers,
                    text,
                })
            }
            WindowEvent::Ime(Ime::Commit(text)) => InputEvent::Commit(text.clone()),
            WindowEvent::Ime(Ime::Preedit(text, cursor)) => {
                InputEvent::Preedit(text.clone(), *cursor)
            }
            WindowEvent::Ime(Ime::Disabled) => InputEvent::CancelIme,
            _ => return Ok(false),
        };
        let changed = self.view.handle_with_modifiers(event, modifiers)?;
        self.after_input(changed)
    }

    fn after_input(&mut self, changed: bool) -> Result<bool, String> {
        if changed && let Some(text) = self.view.pending_clipboard_text().map(str::to_owned) {
            let written = self.clipboard().is_some_and(|c| c.set_text(text).is_ok());
            self.view.finish_clipboard_write(written)?;
        }
        Ok(changed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_identity_preserves_control_meta_and_alt_graph_text() {
        let both = ModifiersState::SUPER | ModifiersState::CONTROL;
        let keys = key_modifiers(both, false, None);
        assert!(keys.control && keys.meta && keys.primary());
        assert_eq!(
            key_modifiers(ModifiersState::SUPER, false, None).primary(),
            cfg!(target_os = "macos")
        );
        let alt = ModifiersState::CONTROL | ModifiersState::ALT;
        assert!(key_modifiers(alt, false, Some("€")).alt_graph);
        assert!(key_modifiers(alt, true, None).alt_graph);
        assert!(!key_modifiers(alt, false, None).alt_graph);
    }

    #[test]
    fn native_mouse_maps_only_the_supported_buttons() {
        use silvan_core::MouseButton as Button;
        assert_eq!(mouse_button(MouseButton::Left), Some(Button::Primary));
        assert_eq!(mouse_button(MouseButton::Middle), Some(Button::Middle));
        assert_eq!(mouse_button(MouseButton::Right), Some(Button::Secondary));
        assert_eq!(mouse_button(MouseButton::Back), None);
    }

    #[test]
    fn wheel_motion_is_time_based_and_settles_exactly() {
        let now = Instant::now();
        let at = |ms| now + Duration::from_millis(ms);
        let mut motion = WheelMotion::new(10., now);
        motion.push(36., 500., true, now);
        let first = motion.sample(10., at(25));
        assert!(10. < first && first < 46.);
        let middle = motion.sample(first, at(50));
        assert!((middle - 37.).abs() < 0.001);
        assert_eq!(motion.sample(middle, at(100)), 46.);
        let mut delayed = WheelMotion::new(10., now);
        delayed.push(36., 500., true, now);
        assert_eq!(delayed.sample(10., at(50)), middle);
        assert_eq!(delayed.sample(middle, at(600)), 46.);
    }

    #[test]
    fn wheel_bursts_keep_fractional_distance_and_reverse_at_the_limit() {
        let now = Instant::now();
        let mut motion = WheelMotion::new(10., now);
        for i in 0..40 {
            motion.push(0.25, 60., true, now + Duration::from_millis(i));
        }
        let partial = motion.sample(10., now + Duration::from_millis(40));
        assert!(10. < partial && partial < 20.);
        assert_eq!(motion.target, 20.);
        motion.push(90., 60., true, now + Duration::from_millis(41));
        motion.push(-4., 60., true, now + Duration::from_millis(42));
        assert_eq!(motion.target, 56.);
        // Pixel deltas and reduced motion settle on the first redraw.
        let next = now + Duration::from_millis(43);
        motion.push(-5.5, 60., false, next);
        assert_eq!(motion.sample(partial, next), 50.5);
    }

    #[test]
    fn wheel_units_direction_and_modifiers_match_the_logical_host() {
        for scale in [1., 2.] {
            let cursor = [12.5 * scale, 31. * scale];
            for (raw, expected) in [
                (MouseScrollDelta::LineDelta(0.5, -1.), [-18., 36.]),
                (
                    MouseScrollDelta::PixelDelta(winit::dpi::PhysicalPosition::new(
                        3. * scale,
                        -7.5 * scale,
                    )),
                    [-3., 7.5],
                ),
            ] {
                let (position, delta) = wheel_input(cursor, raw, scale);
                assert_eq!(position, [12.5, 31.]);
                assert_eq!(delta, expected);
            }
        }
        let shortcut = if cfg!(target_os = "macos") {
            ModifiersState::SUPER
        } else {
            ModifiersState::CONTROL
        };
        let m = input_modifiers(shortcut | ModifiersState::SHIFT);
        assert!(m.shortcut && m.shift && !m.alt);
        let m = input_modifiers(ModifiersState::CONTROL | ModifiersState::ALT);
        assert!(m.alt && !m.shortcut);
    }
}
