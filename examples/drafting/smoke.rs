use silvan::GpuSurface;
use std::{
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
        mpsc::{Receiver, RecvTimeoutError},
    },
    time::Duration,
};

#[derive(PartialEq)]
pub enum Notice {
    Peer,
    Active,
    Rejected,
}

pub fn check(
    rx: Receiver<Notice>,
    active: &silvan::WindowHandle<()>,
    paper: GpuSurface,
    passes: Arc<AtomicUsize>,
) -> silvan::Result<()> {
    let read = || {
        rx.recv_timeout(Duration::from_secs(10))
            .map_err(silvan::Error::application)
    };
    let quiet = || {
        matches!(
            rx.recv_timeout(Duration::from_millis(300)),
            Err(RecvTimeoutError::Timeout)
        )
    };
    let (mut a, mut b) = (false, false);
    while !a || !b {
        match read()? {
            Notice::Active => a = true,
            Notice::Peer => b = true,
            Notice::Rejected => return Err("unexpected rejection".into()),
        }
    }
    if !(0..16).any(|_| quiet()) {
        return Err("windows failed to settle".into());
    }
    let before = passes.load(Ordering::Relaxed);
    if !active.send(())
        || read()? != Notice::Active
        || !quiet()
        || passes.load(Ordering::Relaxed) != before + 1
    {
        return Err("splitter should resize the drawing target once".into());
    }
    let before = before + 1;
    for _ in 0..480 {
        paper.try_invalidate()?;
    }
    if read()? != Notice::Active || !quiet() || passes.load(Ordering::Relaxed) != before + 1 {
        return Err("worker burst must update only the affected target once".into());
    }
    paper.resize([u32::MAX, 8])?;
    if read()? != Notice::Rejected
        || read()? != Notice::Active
        || !quiet()
        || passes.load(Ordering::Relaxed) != before + 2
    {
        return Err("expected one smaller retry and an idle peer".into());
    }
    println!(
        "Splitter resized, carriage pick matched. 480 worker invalidations, one draw. Oversize rejected, smaller retry presented. Peer stayed idle."
    );
    Ok(())
}

pub fn move_splitter(view: &mut silvan::InputView<'_>) -> silvan::Result<()> {
    use silvan::{MouseButton::Primary, Pointer, PointerAction::*, PointerInput, canvas::Point};
    let drawing = view
        .document
        .find_id(view.root, "drawing")
        .ok_or("missing drawing")?;
    let splitter = view
        .document
        .find_id(view.root, "split")
        .ok_or("missing divider")?;
    let start = view
        .layout
        .bounds(splitter)
        .ok_or("missing divider layout")?;
    let sample = |action, x| PointerInput {
        pointer: Pointer::Mouse,
        action,
        position: [x, start.y + 20.],
        modifiers: Default::default(),
    };
    view.handle_pointer(sample(Down(Primary), start.x + start.width / 2.))?;
    if view.captured() != Some(splitter) {
        return Err("divider did not capture".into());
    }
    view.handle_pointer(sample(Move, 466.))?;
    view.handle_pointer(sample(Up(Primary), 466.))?;
    let width = view
        .layout
        .bounds(drawing)
        .ok_or("missing canvas layout")?
        .width;
    let mid = view
        .layout
        .canvas_to_window(drawing)
        .ok_or("missing canvas transform")?
        * Point::new(200., 120.);
    if (width - 460.).abs() > 0.5
        || view.canvas_hit(drawing, [mid.x as f32, mid.y as f32]) != Some(2)
        || view.captured().is_some()
    {
        return Err("resized drawing lost the carriage or retained capture".into());
    }
    Ok(())
}
