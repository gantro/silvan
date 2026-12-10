mod scene;

use silvan::{
    SceneEvent, WindowAction,
    event::{ElementState, MouseButton, WindowEvent},
    run_window,
};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let once = std::env::args().skip(1).any(|arg| arg == "--once");
    let image = scene::landscape();
    let mut shifted = false;
    run_window(
        "Silvan · Click to shift the landscape",
        scene::SIZE,
        scene::compose(&image, shifted),
        move |event| match event {
            SceneEvent::Window(WindowEvent::MouseInput {
                state: ElementState::Pressed,
                button: MouseButton::Left,
                ..
            }) => {
                shifted = !shifted;
                WindowAction::Replace(scene::compose(&image, shifted))
            }
            SceneEvent::Presented if once => WindowAction::Close,
            _ => WindowAction::Keep,
        },
    )
}
