//! Replay an input event inside a live window and repair it from the host notification.
#[path = "tests/counter/recovery.rs"]
mod recovery;
use recovery::{Before, Rows, key};
use silvan::prelude::*;
use std::cell::Cell;

fn main() -> silvan::Result<()> {
    let font = Font::from_bytes(include_bytes!("assets/fonts/InterVariable.ttf").to_vec(), 0)?;
    let app = App::new()
        .font(font)
        .title(format!("Recoverable updates {}", std::process::id()))
        .size(340, 170);
    let rows = Rows::new();
    let mut before = None;
    let repaired = Cell::new(false);
    let done = Cell::new(false);
    let view = rows.clone();
    let mut windows = app.windows::<()>()?;
    windows.open(
        |a| a,
        move || view.view(),
        |event, v, window| {
            match event {
                InputWindowEvent::Presented if before.is_none() => {
                    before = Some(Before::edit(v)?);
                    if std::env::args().any(|arg| arg == "--native-key") {
                        std::fs::write("editor-ready", [])?;
                    } else {
                        assert!(window.send(()));
                    }
                }
                InputWindowEvent::Message(()) => {
                    v.handle(key("F6"))?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::UpdateRejected(error) => {
                    assert!(!repaired.replace(true));
                    before.as_ref().unwrap().verify_rejection(v, error);
                    rows.keys.set(vec![2, 1, 3]);
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Presented if repaired.get() => {
                    rows.verify_retry(v, before.as_ref().unwrap())?;
                    done.set(true);
                    return Ok(WindowAction::Close);
                }
                InputWindowEvent::Presented if rows.keys.get() == [2, 1, 2] => {
                    panic!("no rejection")
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    windows.run()?;
    assert!(done.get());
    println!("Verified hosted key conflict, live editor, scroll, retry and handlers.");
    Ok(())
}
