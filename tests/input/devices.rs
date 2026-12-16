use super::*;
use PointerPhase::*;
use silvan::{EventData, MouseButton, devices::*};

type Log = Rc<RefCell<Vec<DeviceEvent>>>;
fn surface() -> (InputView<'static>, Log) {
    let events = Log::default();
    let log = events.clone();
    let v = view(html! {<main>
        <div tabindex="0" id="drawing" style="width:140px;height:100px" on:device={move |e| {
            let EventData::Device(sample)=e.data else {panic!()};
            log.borrow_mut().push(sample);
        }}><span>"Plate"</span></div>
        <button id="switch">"Switch tool"</button>
        <dialog id="dialog"><button>"Dismiss"</button></dialog>
    </main>});
    (v, events)
}
fn send(v: &mut InputView<'_>, sample: DeviceInput) -> Option<bool> {
    v.handle_device(sample, Modifiers::default()).unwrap()
}
fn pen(phase: PointerPhase, n: f32) -> DeviceInput {
    DeviceInput::Pen(PenSample {
        id: 3,
        position: [n, 20.],
        phase,
        pressure: Some(0.),
        tilt: [None, Some(0.)],
    })
}
fn clear(v: &InputView<'_>) {
    assert_eq!(v.captured(), None);
    for button in [
        MouseButton::Primary,
        MouseButton::Middle,
        MouseButton::Secondary,
    ] {
        assert!(!v.mouse_button_held(button));
    }
}
#[test]
fn ordered_pen_samples_and_synthesized_mouse_have_only_one_owner() {
    let (mut v, log) = surface();
    let drawing = id(&v, "drawing");
    assert_eq!(send(&mut v, pen(Down, 20.)), Some(true));
    assert_eq!(v.captured(), Some(drawing));
    assert_eq!(v.focused(), Some(drawing));
    assert!(!v.can_coalesce_mouse_moves());
    for phase in [Down, Move, Up] {
        pointer(&mut v, Pointer::Mouse, phase, [20., 20.]);
    }
    for i in 1..=480 {
        send(&mut v, pen(Move, i as f32));
    }
    send(&mut v, pen(Up, 490.));
    let packets = log.borrow();
    assert_eq!(packets.len(), 482);
    for (i, &event) in packets.iter().enumerate().take(481).skip(1) {
        assert_eq!(event, DeviceEvent::Sample(pen(Move, i as f32)));
    }
    let c = v.device_capabilities();
    assert!(c.pen && c.pressure && c.tilt == [false, true]);
    clear(&v);
}
#[test]
fn contact_promotion_cancels_the_single_tool_and_pairs_stable_ids() {
    let (mut v, log) = surface();
    let touch = |id, phase, x| DeviceInput::Touch {
        id,
        phase,
        position: [x, 20.],
        pressure: None,
    };
    for e in [
        touch(9, Down, 10.),
        touch(7, Down, 30.),
        touch(17, Down, 15.),
        touch(17, Up, 15.),
        touch(7, Move, 50.),
        touch(9, Up, 10.),
    ] {
        send(&mut v, e);
    }
    assert_eq!(send(&mut v, touch(7, Up, 50.)), None);
    assert_eq!(
        *log.borrow(),
        [
            DeviceEvent::Sample(touch(9, Down, 10.)),
            DeviceEvent::Cancel,
            DeviceEvent::Transform {
                phase: Down,
                center: [20., 20.],
                pan: [0.; 2],
                zoom: 1.
            },
            DeviceEvent::Transform {
                phase: Move,
                center: [30., 20.],
                pan: [10., 0.],
                zoom: 2.
            },
            DeviceEvent::Transform {
                phase: Up,
                center: [30., 20.],
                pan: [0.; 2],
                zoom: 1.
            }
        ]
    );
    assert!(v.device_capabilities().two_contacts);
    clear(&v);
    let pad = |phase| DeviceInput::Trackpad {
        position: [20., 30.],
        phase,
        pan: [-1., 5.],
        zoom: 1.05,
    };
    for p in [Down, Move, Cancel] {
        send(&mut v, pad(p));
    }
    assert_eq!(log.borrow().last(), Some(&DeviceEvent::Cancel));
    assert!(v.device_capabilities().trackpad_pan && v.device_capabilities().trackpad_zoom);
    clear(&v);
}
#[test]
fn capture_is_retired_before_interruptions_and_late_releases() {
    for i in 0..7 {
        let (mut v, log) = surface();
        let button = |pressed| DeviceInput::Button {
            button: ExtraButton::Back,
            pressed,
            position: [40., 30.],
        };
        send(&mut v, button(true));
        assert_eq!(send(&mut v, button(true)), Some(false));
        match i {
            0 => {
                v.handle(InputEvent::WindowBlur).unwrap();
                v.handle(InputEvent::WindowFocus).unwrap();
            }
            1 => {
                v.show_modal(id(&v, "dialog")).unwrap();
            }
            2 => {
                v.focus_node(id(&v, "switch")).unwrap();
            }
            3 => {
                v.cancel_input().unwrap();
                v.handle(InputEvent::Resize([640., 480.])).unwrap();
            }
            4 => key(&mut v, "Escape"),
            5 => {
                let root = id(&v, "drawing");
                v.document.unmount(root);
                v.refresh().unwrap();
            }
            _ => {
                v.cancel_input().unwrap();
            }
        }
        assert!(!v.cancel_input().unwrap());
        send(&mut v, button(false));
        assert_eq!(
            *log.borrow(),
            [DeviceEvent::Sample(button(true)), DeviceEvent::Cancel]
        );
        clear(&v);
    }
}
#[test]
fn controller_never_moves_the_wrong_view_or_resumes_on_unplug() {
    let (mut v, log) = surface();
    let motion = SixAxis::Motion([0.125, -0.25, 0., 0.625, -1., 1.]);
    v.focus_node(id(&v, "drawing")).unwrap();
    assert!(!v.handle_six_axis(motion).unwrap());
    v.set_dead_zones([0.25; 6]).unwrap();
    assert!(v.set_dead_zones([1.; 6]).is_err());
    v.handle_six_axis(SixAxis::Connected).unwrap();
    assert!(!v.handle_six_axis(SixAxis::Motion([0.1; 6])).unwrap());
    v.handle_six_axis(motion).unwrap();
    assert_eq!(
        *log.borrow(),
        [DeviceEvent::Motion([0., 0., 0., 0.5, -1., 1.])]
    );
    v.focus_node(id(&v, "switch")).unwrap();
    assert!(!v.handle_six_axis(motion).unwrap());
    v.focus_node(id(&v, "drawing")).unwrap();
    v.handle_six_axis(motion).unwrap();
    v.handle_six_axis(SixAxis::Disconnected).unwrap();
    assert!(!v.device_capabilities().controller_connected);
    assert!(!v.handle_six_axis(motion).unwrap());
    assert_eq!(
        log.borrow()
            .iter()
            .filter(|e| **e == DeviceEvent::Cancel)
            .count(),
        2
    );
    clear(&v);
}
#[test]
fn invalid_measurements_cancel_and_unbound_targets_use_legacy_input() {
    let (mut v, log) = surface();
    assert_eq!(send(&mut v, pen(Down, 230.)), None);
    send(&mut v, pen(Down, 22.));
    send(&mut v, pen(Move, f32::NAN));
    clear(&v);
    assert_eq!(log.borrow().last(), Some(&DeviceEvent::Cancel));
}
