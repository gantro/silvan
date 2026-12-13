use super::*;
use silvan::MouseButton::{Middle, Primary, Secondary};

#[test]
fn orbit_uses_captured_moves_and_releases_outside_or_cancels_on_blur() {
    let orbit = signal(None::<f32>);
    let yaw = signal(0.);
    let [start, movement, finish, cancel] = std::array::from_fn(|_| orbit.clone());
    let [read, write] = std::array::from_fn(|_| yaw.clone());
    let mut v = view(html! {
        <main data-yaw={move || read.get()}>
            <canvas id="viewport" width="100" height="80" style="display:block;width:100px;height:80px"
                on:pointerdown={|_| panic!("primary down")}
                on:pointermove={|_| panic!("primary move")}
                on:pointerup={|_| panic!("primary up")}
                on:pointercancel={|_| panic!("primary cancel")}
                on:click={|_| panic!("primary click")}
                on:auxdown={move |e| {
                    assert_eq!(e.button(), Some(Middle));
                    assert!(e.button_held(Middle) && e.modifiers().alt);
                    start.set(Some(e.position().unwrap()[0]));
                }}
                on:auxmove={move |e| {
                    assert_eq!(e.button(), None);
                    assert!(e.button_held(Middle) && e.modifiers().shift);
                    #[cfg(feature = "canvas")]
                    assert_eq!(e.canvas_position(), Some([150., 20.]));
                    write.set(e.position().unwrap()[0] - movement.get().unwrap());
                }}
                on:auxup={move |e| {
                    assert_eq!(e.button(), Some(Middle));
                    assert!(!e.button_held(Middle));
                    assert_eq!(e.position(), Some([200.,20.]));
                    finish.set(None);
                }}
                on:auxcancel={move |e| {
                    assert_eq!(e.button(), None);
                    assert!(!e.button_held(Middle));
                    cancel.set(None);
                }}/>
        </main>
    });
    let canvas = id(&v, "viewport");
    let start = |v: &mut InputView<'_>| {
        v.handle_mouse_button(
            Middle,
            true,
            [40., 20.],
            Modifiers {
                alt: true,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(v.captured(), Some(canvas));
        assert_eq!(orbit.get(), Some(40.));
    };
    start(&mut v);
    assert!(
        v.handle_with_modifiers(
            InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase: PointerPhase::Move,
                position: [150., 20.]
            },
            Modifiers {
                shift: true,
                ..Default::default()
            }
        )
        .unwrap()
    );
    assert_eq!(attr(&v, v.root, "data-yaw"), Some("110"));
    v.handle_mouse_button(Middle, false, [200., 20.], Modifiers::default())
        .unwrap();
    assert_eq!(orbit.get(), None);
    assert_eq!(v.captured(), None);
    start(&mut v);
    v.handle(InputEvent::WindowBlur).unwrap();
    assert_eq!(orbit.get(), None);
    assert_eq!(v.captured(), None);
    assert!(
        !v.handle_mouse_button(Middle, false, [40., 20.], Modifiers::default())
            .unwrap()
    );
}

#[test]
fn disabling_an_auxiliary_target_flushes_cancel_writes_in_the_same_refresh() {
    let disabled = signal(false);
    let locked = disabled.clone();
    let status = signal("ready");
    let [label, begin, end] = std::array::from_fn(|_| status.clone());
    let mut v = view(html! {
        <main data-status={label.get()}>
            <button id="part" disabled={locked.get()}
                on:auxdown={move |_| begin.set("dragging")}
                on:auxcancel={move |_| end.set("canceled")}>"Base"</button>
        </main>
    });
    let part = id(&v, "part");
    let p = center(&v, part);
    assert!(
        v.handle_mouse_button(Middle, true, p, Modifiers::default())
            .unwrap()
    );
    assert_eq!(v.captured(), Some(part));
    assert_eq!(attr(&v, v.root, "data-status"), Some("dragging"));
    disabled.set(true);
    v.refresh().unwrap();
    assert_eq!(v.captured(), None);
    assert!(!v.mouse_button_held(Middle));
    assert_eq!(attr(&v, v.root, "data-status"), Some("canceled"));
}

#[test]
fn secondary_menu_and_held_buttons_are_separate_from_primary_and_touch() {
    let request = signal(false);
    let menu = request.clone();
    let clicks = signal(0);
    let count = clicks.clone();
    let mut v = view(html! {
        <main>
            <button id="part" on:click={move |_| count.update(|n| *n += 1)}
                on:auxdown={|e| {
                    assert!(e.button_held(Secondary));
                    assert_eq!(e.button_held(Middle), e.button() == Some(Middle));
                }}
                on:auxup={move |e| {
                    if e.button() == Some(Secondary) {
                        assert!(!e.button_held(Secondary));
                        menu.set(true);
                    }
                }}
                on:pointerdown={|e| {
                    assert!(!e.button_held(Middle) && !e.button_held(Secondary));
                    assert_eq!(e.button_held(Primary), e.button() == Some(Primary));
                }}>"Inspect"</button>
            <menu id="options" popover=""><button role="menuitem" id="edit">"Edit"</button></menu>
            <button id="plain" on:click={|_| panic!("unexpected click")}>"Ordinary button"</button>
        </main>
    });
    let [part, panel, edit, plain] = ["part", "options", "edit", "plain"].map(|name| id(&v, name));
    let p = center(&v, part);
    for (button, down) in [
        (Secondary, true),
        (Middle, true),
        (Middle, false),
        (Secondary, false),
    ] {
        v.handle_mouse_button(button, down, p, Modifiers::default())
            .unwrap();
        assert_eq!(clicks.get(), 0);
    }
    assert!(request.get());
    assert_eq!(v.captured(), None);
    assert!(v.show_popup(part, panel).unwrap());
    assert_eq!(v.focused(), Some(edit));
    key(&mut v, "Escape");
    assert_eq!(v.active_popup(), None);
    let q = center(&v, plain);
    for down in [true, false] {
        assert!(
            !v.handle_mouse_button(Secondary, down, q, Modifiers::default())
                .unwrap()
        );
        assert_eq!(v.captured(), None);
    }
    for down in [true, false] {
        v.handle_mouse_button(Primary, down, p, Modifiers::default())
            .unwrap();
    }
    assert_eq!(clicks.get(), 1);
    pointer(&mut v, Pointer::Touch(7), PointerPhase::Down, p);
    for down in [true, false] {
        assert!(
            !v.handle_mouse_button(Middle, down, p, Modifiers::default())
                .unwrap()
        );
        assert_eq!(v.captured(), Some(part));
    }
    pointer(&mut v, Pointer::Touch(7), PointerPhase::Up, p);
    assert_eq!(clicks.get(), 2);
}
