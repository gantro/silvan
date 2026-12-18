//! M8 deterministic keyboard, IME, viewport and virtual controller traces.
use super::*;
use silvan::{
    MouseButton, Pointer,
    PointerPhase::*,
    Property,
    accesskit::{Invalid, Live, Role},
    devices::*,
};

fn tab_to(v: &mut InputView<'_>, attr: &str, label: &str) -> silvan::Result<NodeId> {
    for _ in 0..64 {
        press(v, "Tab", false)?;
        if let Some(id) = v.focused()
            && v.document.node(id).unwrap().attribute(attr) == Some(label)
        {
            assert!(v.layout.visible_bounds(id).is_some_and(|b| !b.is_empty()));
            return Ok(id);
        }
    }
    panic!("Tab cannot reach {attr}={label}");
}
fn type_text(v: &mut InputView<'_>, s: &str) -> silvan::Result<()> {
    for c in s.chars() {
        for pressed in [true, false] {
            v.handle(InputEvent::Key {
                key: c.to_string(),
                pressed,
                repeat: false,
                modifiers: Modifiers::default(),
                text: pressed.then(|| c.to_string()),
            })?;
        }
    }
    Ok(())
}
fn ime(v: &mut InputView<'_>, name: &str, text: &str) -> silvan::Result<()> {
    let field = v.focused().unwrap();
    assert!(v.accepts_ime());
    let before = v.editor(field).unwrap().value().to_owned();
    press(v, "a", true)?;
    v.handle(InputEvent::Preedit("幅".into(), Some((0, 3))))?;
    assert!(v.editor(field).unwrap().composing());
    press(v, "Enter", false)?;
    assert_eq!(v.focused(), Some(field));
    assert!(v.editor(field).unwrap().composing());
    let caret = v.ime_area().unwrap();
    let bounds = v.layout.visible_bounds(field).unwrap();
    assert!(
        caret.height > 0.
            && caret.x >= bounds.x - 1.
            && caret.x <= bounds.x + bounds.width + 1.
            && caret.y + caret.height >= bounds.y
            && caret.y <= bounds.y + bounds.height,
        "{name} {caret:?} {bounds:?}"
    );
    v.handle(InputEvent::CancelIme)?;
    assert_eq!(v.editor(field).unwrap().value(), before);
    assert!(!v.editor(field).unwrap().composing());
    press(v, "a", true)?;
    v.handle(InputEvent::Preedit(text.into(), Some((0, text.len()))))?;
    v.handle(InputEvent::Commit(text.into()))?;
    assert_eq!(v.editor(field).unwrap().value(), text);
    press(v, "z", true)?;
    assert_eq!(v.editor(field).unwrap().value(), before);
    assert_eq!(v.focused(), Some(field));
    println!(
        "ime {name} {} {} {} {}",
        caret.x, caret.y, caret.width, caret.height
    );
    Ok(())
}

fn semantics(v: &InputView<'_>, a: &Sheet, error: bool) {
    let tree = v.publish_accessibility(1.5);
    let selected: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, node)| node.role() == Role::TreeItem && node.is_selected() == Some(true))
        .map(|(_, node)| node.label().unwrap())
        .collect();
    assert_eq!(selected, ["Plate 1000", "Plate 1002", "Plate 1004"]);
    let width = &tree
        .nodes
        .iter()
        .find(|(_, n)| n.label() == Some("Width (mm)"))
        .unwrap()
        .1;
    assert_eq!(width.invalid() == Some(Invalid::True), error);
    if error {
        assert!(width.description().unwrap().contains("Incompatible"));
    }
    let summary = a.summary();
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Status
                && node.label() == Some(&summary)
                && node.live() == Some(Live::Polite)),
        "{summary}"
    );
}

fn keyboard(v: &mut InputView<'_>, a: &Sheet, b: &Sheet) -> silvan::Result<()> {
    assert_eq!(a.grid.selected(), [1000]);
    v.layout.set_reduced_motion(true);
    let open = tab_to(v, "data-open", "commands")?;
    press(v, "Enter", false)?;
    assert!(v.active_popup().is_some());
    ime(v, "search", "Fit")?;
    press(v, "Escape", false)?;
    assert_eq!(v.focused(), Some(open));
    let inspect = tab_to(v, "data-command", "72")?;
    press(v, "Enter", false)?;
    assert_eq!(v.focused(), Some(inspect));
    assert!(a.status.get().contains("absent"));
    let contrast = tab_to(v, "data-contrast", "")?;
    press(v, "Enter", false)?;
    let style = v.layout.style(contrast).unwrap();
    assert_eq!(style.color(), Color([255; 4]));
    assert_eq!(
        style
            .get(&Property::BackgroundColor)
            .and_then(silvan::Value::color),
        Some(Color([0, 0, 0, 255]))
    );
    assert_eq!(
        style
            .get(&Property::OutlineColor)
            .and_then(silvan::Value::color),
        Some(Color([255, 255, 0, 255]))
    );
    press(v, "Tab", false)?;
    press(v, "Home", false)?;
    press(v, "ArrowDown", false)?;
    assert_eq!(a.parts.cursor(), Some(1000));
    press(v, "F2", false)?;
    ime(v, "rename", "板")?;
    press(v, "Escape", false)?;
    assert_eq!(a.parts.row(1000).unwrap().label, "Plate 1000");
    for _ in 0..2 {
        press(v, "ArrowDown", false)?;
        press(v, "ArrowDown", false)?;
        press(v, " ", true)?;
    }
    assert_eq!(a.grid.selected(), THREE);
    press(v, "Tab", false)?;
    let canvas = find(v, "class", "plan");
    assert_eq!(v.focused(), Some(canvas));
    for key in ["ArrowRight", "+", "]"] {
        press(v, key, false)?;
    }
    let pose = a.nav.pose.get();
    assert_eq!(pose.pan, [8., 0.]);
    assert!(pose.log_zoom > 0. && pose.rotation[2] > 0.);
    assert!(v.layout.reduced_motion());
    press(v, "Home", false)?;
    assert_eq!(a.nav.pose.get(), Default::default());
    let field = tab_to(v, "data-property-input", "1")?;
    ime(v, "width", "12 mm")?;
    type_text(v, "1 mm + 2 deg")?;
    press(v, "Enter", false)?;
    semantics(v, a, true);
    assert_eq!(a.grid.history_depth(), (0, 0));
    press(v, "a", true)?;
    type_text(v, "1/2 in + 2 mm")?;
    press(v, "Enter", false)?;
    let values = || THREE.map(|key| a.grid.value(key, WIDTH).unwrap());
    assert_eq!(values(), [14.7; 3]);
    assert_eq!(a.grid.history_depth(), (1, 0));
    press(v, "z", true)?;
    assert_eq!(values(), [10., 10.2, 10.4]);
    press(v, "y", true)?;
    assert_eq!(values(), [14.7; 3]);
    assert_eq!(a.grid.revision(), 3);
    assert_eq!(v.focused(), Some(field));
    assert_eq!(b.grid.revision(), 0);
    semantics(v, a, false);
    println!("keyboard 1000 1002 1004 14.7 3 1 0");
    Ok(())
}

fn clear(v: &InputView<'_>, a: &Sheet, b: &Sheet) {
    assert_eq!(v.captured(), None);
    assert!(!a.nav.active() && !b.nav.active());
    assert_eq!(a.grid.history_depth(), (1, 0));
    assert_eq!((a.grid.revision(), b.grid.revision()), (3, 0));
    for button in [
        MouseButton::Primary,
        MouseButton::Middle,
        MouseButton::Secondary,
    ] {
        assert!(!v.mouse_button_held(button));
    }
}
pub fn run(v: &mut InputView<'_>, a: &Sheet, b: &Sheet) -> silvan::Result<()> {
    keyboard(v, a, b)?;
    clear(v, a, b);
    let canvas = find(v, "class", "plan");
    let r = v.layout.visible_bounds(canvas).unwrap();
    let p = [r.x + r.width * 0.5, r.y + r.height * 0.5];
    let pointer = |phase, position| InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position,
    };
    v.handle(pointer(Down, p))?;
    assert!(v.can_coalesce_mouse_moves());
    v.handle(pointer(Move, [p[0] + 20., p[1]]))?;
    press(v, "Escape", false)?;
    assert_eq!(a.nav.pose.get(), Default::default());
    clear(v, a, b);
    let send = |v: &mut InputView<'_>, s| -> silvan::Result<()> {
        v.handle_device(s, Modifiers::default())?;
        Ok(())
    };
    let pen = |phase, n| {
        DeviceInput::Pen(PenSample {
            id: 33,
            phase,
            position: [p[0] + n, p[1]],
            pressure: Some(n / 480.),
            tilt: [Some(0.), None],
        })
    };
    let samples = a.nav.samples.get();
    send(v, pen(Down, 0.))?;
    assert!(!v.can_coalesce_mouse_moves());
    let live = |v: &InputView<'_>| {
        v.accessibility_tree(1.5)
            .nodes
            .into_iter()
            .filter(|(_, n)| n.live().is_some())
            .map(|(id, n)| (id, n.label().map(str::to_owned)))
            .collect::<Vec<_>>()
    };
    let messages = live(v);
    for n in 1..=480 {
        send(v, pen(Move, n as f32))?;
    }
    assert_eq!(live(v), messages);
    assert!((a.nav.window_pan(v, canvas)[0] - 480.).abs() < 1e-3);
    assert_eq!(a.nav.samples.get() - samples, 481);
    v.handle(InputEvent::WindowBlur)?;
    v.handle(InputEvent::WindowFocus)?;
    send(v, pen(Up, 480.))?;
    clear(v, a, b);
    assert_eq!(a.nav.pose.get(), Default::default());
    for pressed in [true, true, false, false] {
        send(
            v,
            DeviceInput::Button {
                button: ExtraButton::Forward,
                pressed,
                position: p,
            },
        )?;
    }
    assert_eq!(a.nav.buttons.get(), 1);
    clear(v, a, b);
    press(v, "Home", false)?;
    for (id, phase, offset) in [
        (5, Down, 0.),
        (6, Down, 8.),
        (6, Move, 16.),
        (6, Up, 16.),
        (5, Up, 0.),
    ] {
        send(
            v,
            DeviceInput::Touch {
                id,
                phase,
                position: [p[0] + offset, p[1]],
                pressure: None,
            },
        )?;
    }
    assert!((a.nav.window_pan(v, canvas)[0] - 4.).abs() < 1e-4);
    assert!((a.nav.pose.get().log_zoom - 2f32.ln()).abs() < 1e-5);
    clear(v, a, b);
    for (phase, dx, z) in [(Down, 0., 1.), (Move, -4., 0.5), (Up, 0., 1.)] {
        send(
            v,
            DeviceInput::Trackpad {
                position: p,
                phase,
                pan: [dx, 0.],
                zoom: z,
            },
        )?;
    }
    assert_eq!(a.nav.pose.get(), Default::default());
    clear(v, a, b);
    check_controller(v, a, b, recording(), 4., true)?;
    let c = v.device_capabilities();
    assert!(c.pen && c.extra_buttons && c.trackpad_pan && c.trackpad_zoom && c.two_contacts);
    semantics(v, a, false);
    println!("devices 480 1 0 0 0");
    Ok(())
}

fn recording() -> impl Iterator<Item = SixAxis> {
    controller::RECORDING
        .lines()
        .map(|line| controller::parse(line).unwrap())
}

// Native activation can interleave with queued packets at startup. Check the
// actual worker deliveries, then replay this finite recording in one focused
// UI turn. Live controller input still resolves focus on every packet.
pub fn worker(
    v: &mut InputView<'_>,
    a: &Sheet,
    b: &Sheet,
    packets: &[SixAxis],
) -> silvan::Result<()> {
    assert!(
        packets.iter().copied().eq(recording()),
        "worker packet order"
    );
    v.handle(InputEvent::WindowFocus)?;
    assert_eq!(v.focused(), Some(find(v, "class", "plan")));
    check_controller(v, a, b, packets.iter().copied(), 8., a.nav.trace)
}

fn check_controller(
    v: &mut InputView<'_>,
    a: &Sheet,
    b: &Sheet,
    packets: impl Iterator<Item = SixAxis>,
    expected_pan: f32,
    trace: bool,
) -> silvan::Result<()> {
    for (i, sample) in packets.enumerate() {
        let changed = v.handle_six_axis(sample)?;
        if i == 1 || i == 7 {
            assert!(!changed);
        }
        if i == 5 {
            assert!(a.nav.active() && a.nav.pose.get().rotation[2] > 0.);
        }
        if trace {
            println!("axis {sample:?}");
        }
    }
    let pose = a.nav.pose.get();
    assert_eq!(pose.rotation, [0.; 3]);
    assert!((pose.pan[0] - expected_pan).abs() < 1e-5 && pose.log_zoom > 0.);
    assert!(!v.device_capabilities().controller_connected);
    assert_eq!(b.nav.pose.get(), Default::default());
    clear(v, a, b);
    Ok(())
}

#[test]
fn worker_replay_restores_viewport_focus_after_native_blur() -> silvan::Result<()> {
    let (a, b) = (Sheet::new(false, &[1000]), Sheet::new(false, &[1000]));
    let (ui, _, commands) = root(&a, &b);
    let mut v = app()?.mount(|| ui)?;
    navigation::setup(&mut v, &a, &b, commands)?;
    run(&mut v, &a, &b)?;
    v.handle(InputEvent::WindowBlur)?;
    assert!(v.focused().is_none());
    let packets = recording().collect::<Vec<_>>();
    for &packet in &packets {
        v.handle_six_axis(packet)?;
        assert!(!a.nav.active());
    }
    assert!((a.nav.pose.get().pan[0] - 4.).abs() < 1e-5);
    worker(&mut v, &a, &b, &packets)
}
