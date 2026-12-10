mod gallery;
use gallery::Gallery;
use silvan::{
    SceneEvent, WindowAction,
    event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
    run_window_with_scale,
};
const SIZE: [u32; 2] = [780, 600];
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut args = std::env::args().skip(1);
    let arg = args.next();
    if !matches!(arg.as_deref(), None | Some("--smoke" | "--once")) || args.next().is_some() {
        return Err("usage: gallery [--once | --smoke]".into());
    }
    let mut gallery = Gallery::new(SIZE.map(|n| n as f32))?;
    let mut cursor = None::<[f64; 2]>;
    let mut physical = None::<[u32; 2]>;
    let mut scrolled = false;
    let mut error = None;
    run_window_with_scale(
        "Silvan · CSS gallery",
        SIZE,
        gallery.scene(),
        |event, scale| {
            let point = |p: [f64; 2]| p.map(|n| (n / scale) as f32);
            match event {
                SceneEvent::Presented if arg.as_deref() == Some("--once") => {
                    return WindowAction::Close;
                }
                SceneEvent::Presented if arg.as_deref() == Some("--smoke") => {
                    if scrolled {
                        return WindowAction::Close;
                    }
                    scrolled = gallery.layout.scroll_at([40., 100.], [0., 100.]);
                    if !scrolled {
                        error = Some("gallery failed to scroll".into());
                        return WindowAction::Close;
                    }
                    return WindowAction::Replace(gallery.scene());
                }
                SceneEvent::Window(WindowEvent::Resized(s)) => {
                    physical = Some([s.width, s.height]);
                    gallery.viewport = [s.width, s.height].map(|n| (n as f64 / scale) as f32);
                }
                SceneEvent::Window(WindowEvent::ScaleFactorChanged { .. }) => {
                    if let Some(size) = physical {
                        gallery.viewport = size.map(|n| (n as f64 / scale) as f32);
                    }
                }
                SceneEvent::Window(WindowEvent::CursorMoved { position, .. }) => {
                    cursor = Some([position.x, position.y]);
                    let hovered = gallery.layout.hit_test(point([position.x, position.y]));
                    if gallery.interaction.hovered == hovered {
                        return WindowAction::Keep;
                    }
                    gallery.interaction.hovered = hovered;
                }
                SceneEvent::Window(
                    WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false),
                ) => {
                    cursor = None;
                    gallery.interaction.hovered = None;
                    gallery.interaction.active = None;
                }
                SceneEvent::Window(WindowEvent::MouseInput {
                    button: MouseButton::Left,
                    state,
                    ..
                }) => {
                    let target =
                        gallery.button(cursor.and_then(|p| gallery.layout.hit_test(point(p))));
                    if *state == ElementState::Pressed {
                        gallery.interaction.active = target;
                        gallery.interaction.focused = target;
                    } else if gallery.interaction.active.take() == target
                        && let Some(button) = target
                    {
                        gallery.doc.click(button);
                    }
                }
                SceneEvent::Window(WindowEvent::MouseWheel { delta, .. }) => {
                    let Some(p) = cursor.map(point) else {
                        return WindowAction::Keep;
                    };
                    let delta = match delta {
                        MouseScrollDelta::LineDelta(x, y) => [-x * 36., -y * 36.],
                        MouseScrollDelta::PixelDelta(d) => point([-d.x, -d.y]),
                    };
                    if !gallery.layout.scroll_at(p, delta) {
                        return WindowAction::Keep;
                    }
                    let hovered = gallery.layout.hit_test(p);
                    if gallery.interaction.hovered == hovered {
                        return WindowAction::Replace(gallery.scene());
                    }
                    gallery.interaction.hovered = hovered;
                }
                _ => return WindowAction::Keep,
            }
            match gallery.update() {
                Ok(()) => WindowAction::Replace(gallery.scene()),
                Err(e) => {
                    error = Some(e);
                    WindowAction::Close
                }
            }
        },
    )?;
    error.map_or(Ok(()), |e| Err(e.into()))
}
