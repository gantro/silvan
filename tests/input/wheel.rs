use super::*;

fn wheel(position: [f32; 2]) -> InputEvent {
    InputEvent::Scroll {
        position,
        delta: [0., 36.],
    }
}

#[test]
fn inline_and_file_wheel_bindings_mount_listeners() {
    let seen = signal(0);
    let [inline, file] = std::array::from_fn(|_| seen.clone());
    for body in [
        html! { <canvas style="display:block;width:100px;height:100px" on:wheel={move |_| inline.update(|n| *n += 1)}/> },
        silvan::html_file!("wheel.html", zoom = move |_| file.update(|n| *n += 1)),
    ] {
        let mut v = view(body);
        v.handle(wheel([10., 10.])).unwrap();
    }
    assert_eq!(seen.get(), 2);
}

#[test]
fn wheel_phases_share_the_target_and_cancellation_flushes_at_a_limit() {
    let value = signal(0);
    let read = value.clone();
    let mut v = view(html! {
        <main data-value={move || read.get()}>
            <div style="height:100px"/>
            <canvas id="target" width="200" height="100" style="display:block;box-sizing:content-box;width:100px;height:100px;padding:10px;object-fit:contain;object-position:50% 100%;transform-origin:0 0;transform:translateX(24px) scaleX(2)"/>
            <div style="height:70px"/>
        </main>
    });
    let root = v.root;
    let target = id(&v, "target");
    let limit = v.layout.scroll_limit(root).unwrap();
    assert!(v.layout.scroll_to(root, limit));
    let p = [144., 185. - limit[1]];
    let log = Rc::new(RefCell::new(Vec::new()));
    for (node, capture) in [(root, true), (target, false), (root, false)] {
        let log = log.clone();
        let write = value.clone();
        v.document.listen(node, "wheel", capture, move |e| {
            assert_eq!(e.target, target);
            assert_eq!(e.current_target, node);
            assert_eq!(e.position(), Some(p));
            assert_eq!(e.wheel_delta(), Some([0., 36.]));
            #[cfg(feature = "canvas")]
            assert_eq!(e.canvas_position(), Some([100., 50.]));
            #[cfg(not(feature = "canvas"))]
            assert_eq!(e.canvas_position(), None);
            log.borrow_mut().push((e.phase, e.modifiers()));
            if e.phase == Phase::Target {
                e.prevent_default();
                write.update(|n| *n += 1);
            }
        });
    }
    let modifiers = Modifiers {
        shift: true,
        shortcut: true,
        alt: false,
    };
    assert!(v.handle_with_modifiers(wheel(p), modifiers).unwrap());
    assert_eq!(attr(&v, root, "data-value"), Some("1"));
    assert!(v.handle(wheel(p)).unwrap());
    assert_eq!(attr(&v, root, "data-value"), Some("2"));
    assert_eq!(v.layout.scroll_offset(root), Some(limit));
    let expected = [modifiers, Modifiers::default()]
        .into_iter()
        .flat_map(|m| [Phase::Capture, Phase::Target, Phase::Bubble].map(|phase| (phase, m)))
        .collect::<Vec<_>>();
    assert_eq!(*log.borrow(), expected);
}

#[test]
fn wheel_respects_clipping_modal_boundaries_and_the_option_popup() {
    let mut v = view(html! {
        <main>
            <select id="menu"><option>"Oak"</option><option>"Elm"</option></select>
            <section style="overflow:hidden;height:80px">
                <canvas id="behind" style="display:block;width:300px;height:180px"/>
            </section>
            <div style="height:500px"/>
            <dialog id="modal"><div style="height:50px"/></dialog>
        </main>
    });
    let [menu, behind, modal] = ["menu", "behind", "modal"].map(|name| id(&v, name));
    v.document
        .listen(behind, "wheel", false, |_| panic!("covered canvas"));
    v.focus_node(menu).unwrap();
    key(&mut v, "Enter");
    let r = v.layout.bounds(menu).unwrap();
    let p = [r.x + 8., r.y + r.height + 6.];
    assert_eq!(v.layout.hit_test(p), Some(behind));
    assert!(v.handle(wheel(p)).unwrap());
    key(&mut v, "Enter");
    assert_eq!(v.document.selected_value(menu).as_deref(), Some("Elm"));
    assert_eq!(v.layout.scroll_offset(v.root), Some([0.; 2]));
    assert!(v.show_modal(modal).unwrap());
    assert!(!v.handle(wheel([270., p[1]])).unwrap());
    let in_dialog = center(&v, modal);
    assert!(!v.handle(wheel(in_dialog)).unwrap());
    assert_eq!(v.layout.scroll_offset(v.root), Some([0.; 2]));
    v.close_modal().unwrap();
    assert!(v.handle(wheel([25., p[1] + 100.])).unwrap());
    assert_eq!(v.layout.scroll_offset(v.root), Some([0., 36.]));
}

#[test]
fn wheel_passes_only_residual_movement_and_siblings_scroll_normally() {
    let mut v = view(html! {
        <main>
            <section id="inner" style="overflow:auto;height:100px">
                <canvas style="display:block;width:100px;height:160px" on:wheel={move |e| e.stop_propagation()}/>
            </section>
            <div style="height:500px"/>
        </main>
    });
    let inner = id(&v, "inner");
    let limit = v.layout.scroll_limit(inner).unwrap();
    v.layout.scroll_to(inner, [0., limit[1] - 12.]);
    let seen = signal(0);
    let count = seen.clone();
    v.document.listen(v.root, "wheel", false, move |e| {
        assert_eq!(e.canvas_position(), None);
        count.update(|n| *n += 1);
    });
    assert!(v.handle(wheel([30., 20.])).unwrap());
    assert_eq!(seen.get(), 0);
    assert_eq!(v.layout.scroll_offset(inner), Some(limit));
    assert_eq!(v.layout.scroll_offset(v.root), Some([0., 24.]));
    assert!(v.handle(wheel([30., 150.])).unwrap());
    assert_eq!(seen.get(), 1);
    assert_eq!(v.layout.scroll_offset(v.root), Some([0., 60.]));
}
