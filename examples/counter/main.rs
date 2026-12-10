mod component;
mod screen;

use screen::{SIZE, Screen};
use silvan::{
    SceneEvent, WindowAction,
    event::{ElementState, MouseButton, WindowEvent},
    run_window_with_scale,
};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut args = std::env::args_os().skip(1);
    let arg = args.next();
    let smoke = arg.as_deref() == Some(std::ffi::OsStr::new("--smoke"));
    let once = arg.as_deref() == Some(std::ffi::OsStr::new("--once"));
    if (arg.is_some() && !smoke && !once) || args.next().is_some() {
        return Err("usage: counter [--once | --smoke]".into());
    }
    let mut screen = Screen::new()?;
    let mut clicked = false;
    let mut error = None;
    let mut cursor = None::<[f64; 2]>;
    run_window_with_scale(
        "Silvan · Counter",
        SIZE,
        screen.scene.clone(),
        |event, scale| {
            let changed = match event {
                SceneEvent::Window(WindowEvent::CursorMoved { position, .. }) => {
                    cursor = Some([position.x, position.y]);
                    Ok(false)
                }
                SceneEvent::Window(
                    WindowEvent::CursorLeft { .. } | WindowEvent::Focused(false),
                ) => {
                    cursor = None;
                    screen.cancel_press();
                    Ok(false)
                }
                SceneEvent::Window(WindowEvent::MouseInput {
                    state,
                    button: MouseButton::Left,
                    ..
                }) => screen.pointer_button(
                    *state == ElementState::Pressed,
                    cursor.map(|[x, y]| [x / scale, y / scale]),
                ),
                SceneEvent::Presented if smoke && !clicked => {
                    assert_eq!(screen.displayed(), "0");
                    let point = Some([100., 200.]);
                    screen.pointer_button(true, point).expect("press");
                    let changed = screen.pointer_button(false, point);
                    assert_eq!(changed, Ok(true));
                    clicked = true;
                    changed
                }
                SceneEvent::Presented if smoke => {
                    assert_eq!(screen.displayed(), "1");
                    return WindowAction::Close;
                }
                SceneEvent::Presented if once => return WindowAction::Close,
                _ => Ok(false),
            };
            match changed {
                Ok(true) => WindowAction::Replace(screen.scene.clone()),
                Ok(false) => WindowAction::Keep,
                Err(message) => {
                    error = Some(message);
                    WindowAction::Close
                }
            }
        },
    )?;
    error.map_or(Ok(()), |message| Err(message.into()))
}
