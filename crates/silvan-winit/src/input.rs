use crate::{InputWindowEvent, InputWindows, WindowAction};
use silvan_core::{Color, InputEvent, InputView, Modifiers, Pointer, PointerPhase};
use silvan_wgpu::RenderError;
use winit::{
    dpi::{LogicalPosition, LogicalSize},
    event::{ElementState, Ime, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent},
    keyboard::{Key, ModifiersState, NamedKey},
    window::{CursorIcon, ImePurpose, Window},
};

pub fn run_input_window(
    title: &str,
    size: [u32; 2],
    view: InputView<'_>,
    clear: Color,
) -> Result<(), RenderError> {
    run_input_window_with(title, size, view, clear, |_| Ok(WindowAction::Keep))
}
/// As above, with a callback after each successful presentation (e.g. a smoke test).
pub fn run_input_window_with<'a>(
    title: &str,
    size: [u32; 2],
    view: InputView<'a>,
    clear: Color,
    presented: impl FnMut(&mut InputView<'a>) -> Result<WindowAction, String> + 'a,
) -> Result<(), RenderError> {
    run_input_window_with_textures(title, size, view, clear, Default::default(), presented)
}
/// Run a retained input window with device-local texture producers and a presentation callback.
pub fn run_input_window_with_textures<'a>(
    title: &str,
    size: [u32; 2],
    view: InputView<'a>,
    clear: Color,
    textures: silvan_wgpu::ExternalTextures,
    presented: impl FnMut(&mut InputView<'a>) -> Result<WindowAction, String> + 'a,
) -> Result<(), RenderError> {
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
pub(super) struct DesktopInput<'a> {
    pub view: InputView<'a>,
    clear: Option<Color>,
    cursor: Option<[f64; 2]>,
    cursor_icon: Option<CursorIcon>,
    modifiers: ModifiersState,
    clipboard: Option<arboard::Clipboard>,
    ime_focus: Option<(silvan_core::NodeId, ImePurpose)>,
}
impl<'a> DesktopInput<'a> {
    pub fn new(view: InputView<'a>, clear: Option<Color>) -> Self {
        Self {
            view,
            clear,
            cursor: None,
            cursor_icon: Some(CursorIcon::Default),
            modifiers: ModifiersState::empty(),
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
        if let Some(point) = self.cursor {
            let scale = window.scale_factor();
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
            window.set_ime_cursor_area(
                LogicalPosition::new(f64::from(r.x), f64::from(r.y)),
                LogicalSize::new(f64::from(r.width), f64::from(r.height)),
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
        self.cursor = None;
        self.ime_focus = None;
        self.synchronize(window);
    }
    pub fn dispatch(
        &mut self,
        window: &Window,
        event: &WindowEvent,
    ) -> Result<WindowAction, String> {
        let scale = window.scale_factor();
        let logical = |p: [f64; 2]| p.map(|n| (n / scale) as f32);
        let event = match event {
            WindowEvent::Focused(true) => {
                let (width, overlay) = crate::scrollbar::metrics();
                let motion_changed = self
                    .view
                    .layout
                    .set_reduced_motion(crate::motion_preference::reduced());
                if self.view.layout.set_scrollbar_metrics(width, overlay) || motion_changed {
                    self.view.handle(InputEvent::WindowFocus)?;
                    return Ok(WindowAction::Refresh);
                }
                InputEvent::WindowFocus
            }
            WindowEvent::Focused(false) => {
                self.modifiers = ModifiersState::empty();
                self.cursor = None;
                InputEvent::WindowBlur
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                let s = window.inner_size();
                InputEvent::Resize(logical([s.width.into(), s.height.into()]))
            }
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some([position.x, position.y]);
                InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase: PointerPhase::Move,
                    position: logical([position.x, position.y]),
                }
            }
            WindowEvent::CursorLeft { .. } => {
                self.cursor = None;
                InputEvent::Leave
            }
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state: ElementState::Released,
                ..
            } if self.cursor.is_none() => InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase: PointerPhase::Cancel,
                position: [0.; 2],
            },
            WindowEvent::MouseInput {
                button: MouseButton::Left,
                state,
                ..
            } => {
                let Some(p) = self.cursor else {
                    return Ok(WindowAction::Keep);
                };
                InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase: if *state == ElementState::Pressed {
                        PointerPhase::Down
                    } else {
                        PointerPhase::Up
                    },
                    position: logical(p),
                }
            }
            WindowEvent::Touch(t) => InputEvent::Pointer {
                pointer: Pointer::Touch(t.id),
                position: logical([t.location.x, t.location.y]),
                phase: match t.phase {
                    TouchPhase::Started => PointerPhase::Down,
                    TouchPhase::Moved => PointerPhase::Move,
                    TouchPhase::Ended => PointerPhase::Up,
                    TouchPhase::Cancelled => PointerPhase::Cancel,
                },
            },
            WindowEvent::MouseWheel { delta, .. } => {
                let Some(p) = self.cursor else {
                    return Ok(WindowAction::Keep);
                };
                InputEvent::Scroll {
                    position: logical(p),
                    delta: match delta {
                        MouseScrollDelta::LineDelta(x, y) => [-x * 36., -y * 36.],
                        MouseScrollDelta::PixelDelta(d) => logical([-d.x, -d.y]),
                    },
                }
            }
            WindowEvent::ModifiersChanged(m) => {
                self.modifiers = m.state();
                return Ok(WindowAction::Keep);
            }
            WindowEvent::KeyboardInput {
                event,
                is_synthetic: false,
                ..
            } => {
                let key = match &event.logical_key {
                    Key::Named(NamedKey::Space) => " ".into(),
                    Key::Named(n) => format!("{n:?}"),
                    Key::Character(c) => c.to_string(),
                    _ => return Ok(WindowAction::Keep),
                };
                let shortcut = if cfg!(target_os = "macos") {
                    self.modifiers.super_key()
                } else {
                    self.modifiers.control_key() && !self.modifiers.alt_key()
                };
                let modifiers = Modifiers {
                    shortcut,
                    shift: self.modifiers.shift_key(),
                    alt: self.modifiers.alt_key(),
                };
                let pressed = event.state == ElementState::Pressed;
                let text = if pressed
                    && shortcut
                    && key.eq_ignore_ascii_case("v")
                    && self.view.accepts_ime()
                {
                    self.clipboard().and_then(|c| c.get_text().ok())
                } else {
                    event.text.as_ref().map(ToString::to_string)
                };
                InputEvent::Key {
                    key,
                    pressed,
                    repeat: event.repeat,
                    modifiers,
                    text,
                }
            }
            WindowEvent::Ime(Ime::Commit(text)) => InputEvent::Commit(text.clone()),
            WindowEvent::Ime(Ime::Preedit(text, cursor)) => {
                InputEvent::Preedit(text.clone(), *cursor)
            }
            WindowEvent::Ime(Ime::Disabled) => InputEvent::CancelIme,
            _ => return Ok(WindowAction::Keep),
        };
        if self.view.handle(event)? {
            if let Some(text) = self.view.pending_clipboard_text().map(str::to_owned) {
                let written = self.clipboard().is_some_and(|c| c.set_text(text).is_ok());
                self.view.finish_clipboard_write(written)?;
            }
            Ok(WindowAction::Replace(self.scene()))
        } else {
            Ok(WindowAction::Keep)
        }
    }
}
