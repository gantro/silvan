//! Keep this exhaustive 0.4.0 consumer on the original desktop defaults.
use silvan::prelude::*;

fn main() -> silvan::Result<()> {
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut windows = App::new().font(font).windows::<()>()?;
    windows.open(
        |app| app,
        || html! { <main/> },
        |event, _, _| match event {
            InputWindowEvent::Opened
            | InputWindowEvent::Presented
            | InputWindowEvent::Message(())
            | InputWindowEvent::File(_)
            | InputWindowEvent::ThemeChanged => Ok(WindowAction::Keep),
        },
    )?;
    windows.run()
}
