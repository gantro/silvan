//! Exercise both sampling policies in a live window. The monitor in main
//! checks actual presentation and the subsequent quiet interval.
use super::view::Viewport;
use silvan::{
    EventName, InputView, ListenerPhase, Modifiers,
    MouseButton::Primary,
    Pointer,
    PointerAction::{Down, Move, Up, Wheel},
    PointerInput, PointerSampling,
};
use std::{cell::RefCell, rc::Rc};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    Stroke,
    Drag,
}

pub fn replay(check: Check, v: &mut InputView<'_>, model: &Viewport) -> silvan::Result<()> {
    let id = v
        .document
        .find_id(v.root, "parts")
        .ok_or("missing canvas")?;
    let points = Rc::new(RefCell::new(Vec::new()));
    let mut listeners = Vec::new();
    if check == Check::Stroke {
        listeners.push(
            v.document
                .add_listener(id, EventName::POINTER_DOWN, ListenerPhase::Bubble, |e| {
                    e.claim_pointer(PointerSampling::EveryMove)
                })
                .unwrap(),
        );
        let log = points.clone();
        listeners.push(
            v.document
                .add_listener(
                    id,
                    EventName::POINTER_MOVE,
                    ListenerPhase::Bubble,
                    move |e| log.borrow_mut().push(e.canvas_position().unwrap()),
                )
                .unwrap(),
        );
    }
    let sample = |action, position| PointerInput {
        pointer: Pointer::Mouse,
        position,
        action,
        modifiers: Modifiers::default(),
    };
    let p = |i: usize| match check {
        Check::Stroke => [10. + i as f32 * 0.75, 24. + (i % 11) as f32],
        Check::Drag => [120. + i as f32 * 0.25, 110.],
    };
    v.handle_pointer(sample(Down(Primary), p(0)))?;
    if v.can_coalesce_mouse_moves() != (check == Check::Drag) {
        return Err("unexpected sampling policy".into());
    }
    for i in 1..=480 {
        v.handle_pointer(sample(Move, p(i)))?;
    }
    v.handle_pointer(sample(Up(Primary), p(480)))?;
    for token in listeners {
        v.document.remove_listener(token);
    }
    if v.captured().is_some() || v.mouse_button_held(Primary) {
        return Err("stuck capture".into());
    }
    match check {
        Check::Stroke if !points.borrow().iter().copied().eq((1..=480).map(p)) => {
            return Err("lost or reordered stroke sample".into());
        }
        Check::Drag => {
            v.handle_pointer(sample(Wheel([0., -36.]), p(480)))?;
            if model.selection.get() != [0]
                || model.parts.get()[0].x != 220.
                || model.history.get().len() != 1
                || model.zoom_level() != 2.
            {
                return Err("drag, undo grouping or zoom failed".into());
            }
        }
        _ => {}
    }
    Ok(())
}
