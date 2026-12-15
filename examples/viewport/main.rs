//! Run with --smoke to exercise a native redraw and verify it goes idle.
mod view;

use silvan::{InputEvent, InputWindowEvent, Pointer, PointerPhase, WindowAction};
use std::{sync::mpsc, time::Duration};

fn main() -> silvan::Result<()> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let model = view::Viewport::new();
    let root = model.root();
    let mut windows = view::app()?.windows::<()>()?;
    let (tx, rx) = mpsc::channel();
    let handle = windows.open(
        |app| app,
        || root,
        move |event, v, _| {
            match event {
                InputWindowEvent::Opened => {
                    model.bind(v)?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(()) => {
                    let position = [120., 110.];
                    for phase in [PointerPhase::Down, PointerPhase::Up] {
                        v.handle(InputEvent::Pointer {
                            pointer: Pointer::Mouse,
                            phase,
                            position,
                        })?;
                    }
                    v.handle(InputEvent::Scroll {
                        position,
                        delta: [0., -36.],
                    })?;
                    if model.selected.get() != 0 || model.camera.get().as_coeffs()[0] != 2. {
                        return Err("wheel zoom or selection failed".into());
                    }
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Presented if smoke => {
                    let _ = tx.send(model.camera.get().as_coeffs()[0]);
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
            handle.send(());
            while rx
                .recv_timeout(timeout)
                .map_err(silvan::Error::application)?
                != 2.
            {}
            if !matches!(
                rx.recv_timeout(Duration::from_millis(300)),
                Err(mpsc::RecvTimeoutError::Timeout)
            ) {
                return Err("unexpected presentation or closed window during idle check".into());
            }
            println!("Picked Base at 200% zoom. No further frames in 300 ms.");
            Ok(())
        };
        let result = verify();
        handle.close();
        result
    });
    windows.run()?;
    monitor.join().map_err(|_| "viewport monitor panicked")?
}
