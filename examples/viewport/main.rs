//! Run with --smoke to exercise a native redraw and verify it goes idle.
mod view;

use silvan::{InputWindowEvent, WindowAction};
mod smoke;
use std::{sync::mpsc, time::Duration};

fn main() -> silvan::Result<()> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let model = view::Viewport::new();
    let root = model.root();
    let mut windows = view::app()?.windows::<smoke::Check>()?;
    let (tx, rx) = mpsc::channel();
    let mut completed = None;
    let handle = windows.open(
        |app| app,
        || root,
        move |event, v, _| {
            match event {
                InputWindowEvent::Opened => {
                    model.bind(v)?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(check) => {
                    smoke::replay(check, v, &model)?;
                    completed = Some(check);
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Presented if smoke => {
                    let _ = tx.send(completed);
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    if !smoke {
        return windows.run();
    }
    let monitor = std::thread::spawn(move || {
        let verify = || -> silvan::Result<()> {
            let timeout = Duration::from_secs(10);
            rx.recv_timeout(timeout)
                .map_err(silvan::Error::application)?;
            for check in [smoke::Check::Stroke, smoke::Check::Drag] {
                handle.send(check);
                while rx
                    .recv_timeout(timeout)
                    .map_err(silvan::Error::application)?
                    != Some(check)
                {}
                if !matches!(
                    rx.recv_timeout(Duration::from_millis(300)),
                    Err(mpsc::RecvTimeoutError::Timeout)
                ) {
                    return Err("unexpected presentation or closed window during idle check".into());
                }
                println!("{check:?} released, presented and idle for 300 ms.");
            }
            Ok(())
        };
        let result = verify();
        handle.close();
        result
    });
    windows.run()?;
    monitor.join().map_err(|_| "viewport monitor panicked")?
}
