use super::viewport::view;
use MouseButton::{Middle, Primary, Secondary};
use PointerAction::{Cancel, Down, Move, Up, Wheel};
use silvan::{canvas::*, prelude::*, *};
use std::{cell::RefCell, rc::Rc};

const SCALES: [f64; 3] = [1., 1.5, 2.];
const INK: Color = Color([18, 79, 120, 255]);

fn xy(m: Affine, p: [f32; 2]) -> [f32; 2] {
    let v = m * Point::new(p[0].into(), p[1].into());
    [v.x as f32, v.y as f32]
}

fn physical(p: [f32; 2], scale: f64) -> [f64; 2] {
    p.map(|x| x as f64 * scale)
}

fn logical(p: [f64; 2], scale: f64) -> [f32; 2] {
    p.map(|x| (x / scale) as f32)
}

fn close(a: [f32; 2], b: [f32; 2]) {
    assert!((a[0] - b[0]).hypot(a[1] - b[1]) <= 0.5, "{a:?} != {b:?}");
}

fn sample(action: PointerAction, position: [f32; 2]) -> PointerInput {
    PointerInput {
        pointer: Pointer::Mouse,
        action,
        position,
        modifiers: Modifiers::default(),
    }
}

fn key(v: &mut InputView<'_>, name: &str, modifiers: Modifiers) {
    v.handle(InputEvent::Key {
        key: name.into(),
        pressed: true,
        modifiers,
        repeat: false,
        text: None,
    })
    .unwrap();
}

fn setup() -> silvan::Result<(view::Viewport, InputView<'static>, NodeId)> {
    let model = view::Viewport::new();
    let mut v = view::app()?.mount(|| model.root())?;
    model.bind(&mut v)?;
    v.try_refresh()?;
    let id = v.document.find_id(v.root, "parts").unwrap();
    Ok((model, v, id))
}

#[test]
fn rotated_camera_uses_the_exact_scrolled_fit_and_css_mapping() -> silvan::Result<()> {
    let mut v = view::app()?.mount(|| html! {
        <main><div style="height:72px"/>
            <canvas id="c" width="200" height="120"
                style="width:320px;height:150px;object-fit:contain;object-position:75% 50%;padding:5px;transform-origin:0 0;transform:translateX(22px) rotate(8deg)"/>
            <div style="height:400px"/>
        </main>
    })?;
    let id = v.document.find_id(v.root, "c").unwrap();
    assert!(v.layout.scroll_to(v.root, [0., 48.]));
    let fit = v.layout.canvas_to_window(id).unwrap();
    let base = Affine::translate((86., 53.)) * Affine::rotate(0.72);
    for scale in SCALES {
        let p = [21., -8.];
        let mut camera = Camera::from_transform(base).unwrap();
        let screen = xy(fit * camera.transform(), p);
        let cursor = logical(physical(screen, scale).map(f64::round), scale);
        let anchor = v.layout.canvas_point(id, cursor).unwrap();
        let under = camera.drawing_to_model(anchor).unwrap();
        assert!(camera.zoom_at(anchor, 2.7));
        close(xy(fit, camera.model_to_drawing(under).unwrap()), cursor);
        assert!(camera.pan([7., -9.]));
        close(
            camera
                .drawing_to_model(camera.model_to_drawing(p).unwrap())
                .unwrap(),
            p,
        );
        let old = camera;
        assert!(!camera.zoom_at(anchor, 0.));
        assert!(!camera.pan([f32::NAN, 0.]));
        assert!(!camera.fit(Rect::default(), [20., 20.]));
        assert_eq!(old, camera);
        assert!(camera.fit(Rect::new(10., 20., 80., 60.), [200., 120.]));
        close(camera.model_to_drawing([50., 50.]).unwrap(), [100., 60.]);
        camera.reset();
        assert_eq!(camera, Camera::default());
        assert_eq!(camera.model_to_drawing(p), Some(p));
    }
    assert!(Camera::from_transform(Affine::scale(0.)).is_none());
    assert!(Camera::from_transform(Affine::scale(f64::INFINITY)).is_none());
    Ok(())
}

#[test]
fn recorded_picks_follow_paint_clips_holes_and_window_space_stroke_tolerance() {
    let ring = fill_path(
        &BezPath::from_svg("M0 0H80V80H0Z M20 20H60V60H20Z").unwrap(),
        FillRule::EvenOdd,
    )
    .unwrap();
    let line = stroke_path(
        &BezPath::from_svg("M0 90H80").unwrap(),
        &Stroke::new(0.5),
        0.01,
    )
    .unwrap();
    let mut c = Canvas::new();
    c.fill_rect_region(1, Rect::new(0., 0., 140., 130.), INK);
    let offset = Affine::translate((20., 10.));
    c.transformed(offset, |c| {
        c.clipped(ClipShape::Rect(Rect::new(5., 5., 70., 100.)), |c| {
            c.clipped(ClipShape::Rounded(Rect::new(5., 5., 70., 70.), 10.), |c| {
                c.transformed(Affine::scale(1.), |c| c.fill_region(2, &ring, INK));
                c.clipped(ClipShape::Path(ring.clone()), |c| {
                    c.fill_rect_region(3, Rect::new(0., 0., 48., 56.), INK);
                });
            });
            c.fill_region(4, &line, INK);
        });
    });
    let cover = Rect::new(0., 0., 140., 130.);
    c.layer(0., |c| c.fill_rect_region(5, cover, INK));
    c.transformed(Affine::scale(0.), |c| c.fill_rect_region(6, cover, INK));
    c.fill_rect_region(7, cover, Color([255, 255, 255, 0]));
    c.fill_rect(cover, Color([255, 255, 255, 50]));
    let (_, hits) = c.finish_with_hits();
    let world =
        Affine::translate((110., 30.)) * Affine::rotate(0.4) * Affine::scale_non_uniform(3., 0.5);
    for scale in SCALES {
        let pick = |p, t| {
            hits.pick(
                world,
                logical(physical(xy(world * offset, p), scale), scale),
                t,
            )
        };
        assert_eq!(pick([12., 30.], 0.), Some(3));
        assert_eq!(pick([65., 30.], 0.), Some(2));
        assert_eq!(pick([35., 30.], 0.), Some(1));
        assert_eq!(pick([6., 6.], 0.), Some(1));
        assert_eq!(pick([3., 30.], 0.), Some(1));
        assert_eq!(pick([30., 94.], 1.), Some(1));
        assert_eq!(pick([30., 94.], 2.), Some(4));
        assert_eq!(pick([4., 90.], 5.), Some(1));
        assert_eq!(hits.pick(Affine::scale(0.), [0., 0.], 5.), None);
    }
}

#[test]
fn hidden_clipped_and_rebound_regions_do_not_survive() -> silvan::Result<()> {
    let hidden = signal(false);
    let read = hidden.clone();
    let mut v = view::app()?.mount(|| html! {
        <main><div style={move || if read.get() {"height:55px;overflow:hidden;opacity:0"} else {"height:55px;overflow:hidden"}}>
            <canvas id="c" width="480" height="220"/>
        </div></main>
    })?;
    let id = v.document.find_id(v.root, "c").unwrap();
    let region = signal(42);
    let read = region.clone();
    v.document.bind_interactive_canvas(id, 0., move || {
        let mut c = Canvas::new();
        c.fill_rect_region(read.get(), Rect::new(0., 0., 480., 220.), INK);
        c
    })?;
    v.try_refresh()?;
    assert_eq!(v.canvas_hit(id, [15., 15.]), Some(42));
    assert_eq!(v.canvas_hit(id, [15., 65.]), None);
    hidden.set(true);
    v.try_refresh()?;
    assert_eq!(v.canvas_hit(id, [15., 15.]), None);
    hidden.set(false);
    region.set(43);
    v.try_refresh()?;
    assert_eq!(v.canvas_hit(id, [15., 15.]), Some(43));
    v.document.bind_canvas(id, || Canvas::new().finish())?;
    assert_eq!(v.canvas_hit(id, [15., 15.]), None);
    Ok(())
}

#[test]
fn two_synthetic_contacts_zoom_and_pan_without_stealing_a_single_drag() -> silvan::Result<()> {
    use PointerPhase as Phase;
    let mut camera = Camera::default();
    let mut touches = TwoContact::default();
    assert!(!touches.update(14, Phase::Down, [10., 10.], &mut camera));
    assert!(!touches.update(14, Phase::Move, [20., 10.], &mut camera));
    assert!(touches.update(2, Phase::Down, [40., 10.], &mut camera));
    assert!(!touches.update(6, Phase::Down, [80., 60.], &mut camera));
    assert!(touches.update(2, Phase::Move, [60., 20.], &mut camera));
    assert!(touches.update(14, Phase::Move, [20., 20.], &mut camera));
    close(camera.model_to_drawing([30., 10.]).unwrap(), [40., 20.]);
    close(camera.model_to_drawing([20., 10.]).unwrap(), [20., 20.]);
    assert!(touches.update(2, Phase::Cancel, [0., 0.], &mut camera));
    assert!(!touches.update(14, Phase::Move, [0., 0.], &mut camera));
    let (model, mut v, _) = setup()?;
    for (action, p) in [
        (Down(Primary), [120., 100.]),
        (Move, [120., 65.]),
        (Up(Primary), [120., 65.]),
    ] {
        v.handle_pointer(PointerInput {
            pointer: Pointer::Touch(77),
            ..sample(action, p)
        })?;
    }
    assert_eq!(model.parts.get()[0].y, 30.);
    assert_eq!(v.layout.scroll_offset(v.root), Some([0., 0.]));
    Ok(())
}

fn active(v: &InputView<'_>, id: NodeId) -> bool {
    v.layout
        .style(id)
        .and_then(|s| s.get(&Property::BorderTopColor))
        .and_then(Value::color)
        == Some(Color([255, 0, 0, 255]))
}

#[test]
fn outside_release_and_each_cancel_boundary_end_one_transaction() -> silvan::Result<()> {
    for scale in SCALES {
        for end in ["release", "escape", "blur", "lost", "modal", "unmount"] {
            let model = view::Viewport::new();
            let mut v = view::app()?.stylesheet(css!("canvas:active {border-top-color:red}"))
                .mount(|| html! {<div style="height:100%">child {model.root()}<dialog id="modal"><button>"Close"</button></dialog></div>})?;
            model.bind(&mut v)?;
            v.try_refresh()?;
            let id = v.document.find_id(v.root, "parts").unwrap();
            let before = model.parts.get();
            let at = |a, p| sample(a, logical(physical(p, scale), scale));
            v.handle_pointer(at(Down(Primary), [120., 110.]))?;
            assert_eq!(v.captured(), Some(id));
            assert!(active(&v, id));
            assert!(v.can_coalesce_mouse_moves());
            v.handle_pointer(at(Move, [499., 241.]))?;
            assert_ne!(model.parts.get(), before);
            assert!(model.history.get().is_empty());
            match end {
                "release" => {
                    v.handle_pointer(at(Up(Primary), [505., 250.]))?;
                }
                "escape" => key(&mut v, "Escape", Modifiers::default()),
                "blur" => {
                    v.handle(InputEvent::WindowBlur)?;
                }
                "lost" => {
                    v.handle_pointer(at(Cancel, [499., 241.]))?;
                }
                "modal" => {
                    let modal = v.document.find_id(v.root, "modal").unwrap();
                    assert!(v.show_modal(modal)?);
                }
                "unmount" => {
                    assert!(v.document.unmount(id));
                    v.try_refresh()?;
                }
                _ => unreachable!(),
            }
            assert_eq!(v.captured(), None, "{end}");
            assert!(!v.mouse_button_held(Primary) && !active(&v, id), "{end}");
            assert!(!v.can_coalesce_mouse_moves());
            if end == "release" {
                assert_eq!(model.parts.get()[0], Rect::new(485., 205., 100., 90.));
                assert_eq!(model.history.get(), [before]);
                key(
                    &mut v,
                    "z",
                    Modifiers {
                        shortcut: true,
                        ..Default::default()
                    },
                );
            }
            assert_eq!(model.parts.get(), before, "{end}");
            if end != "release" {
                assert_eq!(model.selection.get(), [1]);
            }
            assert!(model.history.get().is_empty());
            assert!(v.document.try_flush()?.is_empty());
        }
    }
    Ok(())
}

#[test]
fn inspector_hover_handles_marquee_keyboard_pan_and_context_menu() -> silvan::Result<()> {
    let (model, mut v, id) = setup()?;
    v.handle_pointer(sample(Move, [115., 110.]))?;
    assert_eq!(model.hover.get(), Some(0));
    assert_eq!(v.canvas_hit(id, [115., 80.]), None);
    v.handle_pointer(sample(Move, [450., 110.]))?;
    assert_eq!(model.hover.get(), None);
    for (a, p) in [
        (Down(Primary), [65., 45.]),
        (Move, [425., 175.]),
        (Up(Primary), [425., 175.]),
    ] {
        v.handle_pointer(sample(a, p))?;
    }
    assert_eq!(model.selection.get(), [0, 1]);
    assert_eq!(v.canvas_hit(id, [200., 155.]), Some(101));
    let before = model.parts.get();
    for (a, p) in [
        (Down(Primary), [200., 155.]),
        (Move, [221., 166.]),
        (Up(Primary), [221., 166.]),
    ] {
        v.handle_pointer(sample(a, p))?;
    }
    assert_eq!(model.parts.get()[0], Rect::new(100., 65., 120., 100.));
    assert_eq!(model.parts.get()[1], before[1]);
    assert_eq!(model.history.get().len(), 1);
    model.undo();
    v.try_refresh()?;
    key(&mut v, "ArrowRight", Modifiers::default());
    assert_eq!(model.selection.get(), [0]);
    for (a, p) in [
        (Down(Middle), [320., 110.]),
        (Move, [335., 120.]),
        (Up(Middle), [335., 120.]),
    ] {
        v.handle_pointer(sample(a, p))?;
    }
    assert_eq!(
        model.camera.get().model_to_drawing([0., 0.]),
        Some([15., 10.])
    );
    assert_eq!(model.selection.get(), [0]);
    assert_eq!(v.captured(), None);
    assert!(model.history.get().is_empty());
    v.handle_pointer(sample(Down(Middle), [30., 10.]))?;
    v.handle_pointer(sample(Move, [90., 45.]))?;
    key(&mut v, "Escape", Modifiers::default());
    assert_eq!(
        model.camera.get().model_to_drawing([0., 0.]),
        Some([15., 10.])
    );
    for action in [Down(Secondary), Up(Secondary)] {
        v.handle_pointer(sample(action, [350., 105.]))?;
    }
    assert_eq!(model.selection.get(), [1]);
    assert_eq!(v.captured(), None);
    let command = v.document.find_id(v.root, "nudge").unwrap();
    v.document.try_click(command)?;
    v.try_refresh()?;
    assert_eq!(model.parts.get()[1].x, 305.);
    assert!(v.document.find_id(v.root, "menu").is_none());
    key(
        &mut v,
        "F10",
        Modifiers {
            shift: true,
            ..Default::default()
        },
    );
    assert!(v.document.find_id(v.root, "menu").is_some());
    key(&mut v, "Escape", Modifiers::default());
    assert!(v.document.find_id(v.root, "menu").is_none());
    Ok(())
}

#[test]
fn claimed_touch_ignores_other_ids_and_explicit_release_ends_routing() -> silvan::Result<()> {
    let events = Rc::new(RefCell::new(Vec::new()));
    let log = events.clone();
    let mut v = view::app()?.mount(|| {
        html! {
            <main><canvas id="contact" on:pointerdown={move |e| {
                e.prevent_default();
                e.claim_pointer(PointerSampling::EveryMove);
            }} on:pointermove={move |e| {
                log.borrow_mut().push(e.position().unwrap());
                e.release_pointer();
            }} on:pointerup={|_| panic!("released capture received up")}
                on:click={|_| panic!("implicit click")}/></main>
        }
    })?;
    let touch = |id, action| PointerInput {
        pointer: Pointer::Touch(id),
        ..sample(action, [30., 30.])
    };
    v.handle_pointer(touch(3, Down(Primary)))?;
    assert!(v.captured().is_some());
    v.handle_pointer(touch(4, Cancel))?;
    assert!(v.captured().is_some());
    v.handle_pointer(touch(3, Move))?;
    assert_eq!(v.captured(), None);
    v.handle_pointer(touch(3, Up(Primary)))?;
    assert_eq!(events.borrow().as_slice(), [[30., 30.]]);
    Ok(())
}

#[test]
fn unclaimed_wheel_scrolls_siblings_and_modal_and_select_take_priority() -> silvan::Result<()> {
    for scale in SCALES {
        let (model, mut v, _) = setup()?;
        let wheel = |p| sample(Wheel([0., 36.]), logical(physical(p, scale), scale));
        v.handle_pointer(wheel([120., 110.]))?;
        assert_eq!(model.zoom_level(), 0.5);
        assert_eq!(v.layout.scroll_offset(v.root), Some([0., 0.]));
        v.handle_pointer(wheel([30., 245.]))?;
        assert_eq!(v.layout.scroll_offset(v.root), Some([0., 36.]));
        let mut v = view::app()?.mount(|| {
            html! {
                <main><select id="list"><option>"Base"</option><option>"Cap"</option></select>
                    <canvas id="behind" on:wheel={|_| panic!("covered drawing received wheel")}/>
                    <dialog id="dialog"><button>"Done"</button></dialog>
                </main>
            }
        })?;
        let list = v.document.find_id(v.root, "list").unwrap();
        v.focus_node(list)?;
        key(&mut v, "Enter", Modifiers::default());
        let r = v.layout.bounds(list).unwrap();
        let p = [r.x + 6., r.y + r.height + 5.];
        assert_eq!(v.layout.hit_test(p), v.document.find_id(v.root, "behind"));
        v.handle_pointer(wheel(p))?;
        key(&mut v, "Enter", Modifiers::default());
        assert_eq!(v.document.selected_value(list).as_deref(), Some("Cap"));
        v.show_modal(v.document.find_id(v.root, "dialog").unwrap())?;
        v.handle_pointer(wheel(p))?;
        assert_eq!(v.layout.scroll_offset(v.root), Some([0.; 2]));
    }
    Ok(())
}

// A deterministic trace in logical pixels. Native button events carry no
// coordinates, so both paths must preserve the last cursor sample.
const START: [f32; 2] = [120., 110.];
fn stroke() -> impl Iterator<Item = [f32; 2]> {
    (1..=480).map(|i| [120. + i as f32 * 0.5, 110. + (i % 17) as f32])
}

#[cfg(feature = "desktop")]
fn native_samples(scale: f64) -> Vec<PointerInput> {
    use silvan::event::{DeviceId, ElementState, MouseButton as NativeButton, WindowEvent};
    let mut adapter = DesktopPointer::default();
    let device_id = DeviceId::dummy();
    let position = |p| WindowEvent::CursorMoved {
        device_id,
        position: physical(p, scale).into(),
    };
    let button = |state| WindowEvent::MouseInput {
        device_id,
        button: NativeButton::Left,
        state,
    };
    [position(START), button(ElementState::Pressed)]
        .into_iter()
        .chain(stroke().map(position))
        .chain([button(ElementState::Released)])
        .map(|e| adapter.translate(&e, scale, Modifiers::default()).unwrap())
        .collect()
}

fn trace(scale: f64) -> Vec<PointerInput> {
    let at = |a, p| sample(a, logical(physical(p, scale), scale));
    [at(Move, START), at(Down(Primary), START)]
        .into_iter()
        .chain(stroke().map(|p| at(Move, p)))
        .chain([at(Up(Primary), stroke().last().unwrap())])
        .collect()
}

fn replay(v: &mut InputView<'_>, samples: &[PointerInput], batch: bool) -> silvan::Result<usize> {
    let mut moves = 0;
    let mut pending = None;
    for &input in samples {
        if batch && input.action == Move && v.can_coalesce_mouse_moves() {
            pending = Some(input);
            continue;
        }
        if let Some(last) = pending.take() {
            v.handle_pointer(last)?;
            moves += 1;
        }
        if input.action == Move && v.captured().is_some() {
            moves += 1;
        }
        v.handle_pointer(input)?;
    }
    assert!(pending.is_none());
    assert!(v.captured().is_none() && !v.mouse_button_held(Primary));
    assert!(!v.can_coalesce_mouse_moves());
    assert!(v.document.try_flush()?.is_empty());
    assert!(!v.advance_animations()?);
    Ok(moves)
}

#[test]
fn stroke_keeps_all_480_samples_and_absolute_drag_matches_the_unbatched_trace() -> silvan::Result<()>
{
    for scale in SCALES {
        let direct = trace(scale);
        #[cfg(feature = "desktop")]
        let adapted = native_samples(scale);
        #[cfg(not(feature = "desktop"))]
        let adapted = direct.clone();
        assert_eq!(adapted, direct);
        let lines = Rc::new(RefCell::new(Vec::new()));
        let [start, draw, end] = std::array::from_fn(|_| lines.clone());
        let mut ink = view::app()?.mount(|| {
            html! {
                <main><canvas width="480" height="220"
                    on:pointerdown={move |e| {
                        assert_eq!(e.button(),Some(Primary));
                        assert!(e.button_held(Primary));
                        e.claim_pointer(PointerSampling::EveryMove);
                        start.borrow_mut().push((e.kind,e.canvas_position().unwrap()));
                    }}
                    on:pointermove={move |e| if e.button_held(Primary) {
                        draw.borrow_mut().push((e.kind,e.canvas_position().unwrap()));
                    }}
                    on:pointerup={move |e| {
                        assert_eq!(e.button(),Some(Primary));
                        assert!(!e.button_held(Primary));
                        end.borrow_mut().push((e.kind,e.canvas_position().unwrap()));
                    }}
                    on:click={|_| panic!("a stroke must not click")}/>
                </main>
            }
        })?;
        assert_eq!(replay(&mut ink, &adapted, true)?, 480);
        let expected: Vec<_> = [("pointerdown", START)]
            .into_iter()
            .chain(stroke().map(|p| ("pointermove", p)))
            .chain([("pointerup", stroke().last().unwrap())])
            .collect();
        assert_eq!(*lines.borrow(), expected);

        let (full, mut a, _) = setup()?;
        let (latest, mut b, _) = setup()?;
        assert_eq!(replay(&mut a, &direct, false)?, 480);
        assert_eq!(replay(&mut b, &adapted, true)?, 1);
        assert_eq!(latest.selection.get(), [0]);
        assert_eq!(full.selection.get(), latest.selection.get());
        assert_eq!(latest.parts.get()[0], Rect::new(340., 70., 100., 90.));
        assert_eq!(full.parts.get(), latest.parts.get());
        assert_eq!(latest.history.get().len(), 1);
        assert_eq!(full.history.get(), latest.history.get());
    }
    Ok(())
}

#[test]
#[cfg(feature = "desktop")]
fn native_wheel_modifiers_auxiliary_and_lost_position_use_the_same_samples() -> silvan::Result<()> {
    use silvan::event::{
        DeviceId, ElementState, MouseButton as NativeButton, MouseScrollDelta, TouchPhase,
        WindowEvent,
    };
    for scale in SCALES {
        let mut adapter = DesktopPointer::default();
        let device_id = DeviceId::dummy();
        let modifiers = Modifiers {
            alt: true,
            ..Default::default()
        };
        let (model, mut v, _) = setup()?;
        let mut translate = |e| adapter.translate(&e, scale, modifiers);
        let cursor = |p| WindowEvent::CursorMoved {
            device_id,
            position: physical(p, scale).into(),
        };
        let middle = |state| WindowEvent::MouseInput {
            device_id,
            button: NativeButton::Middle,
            state,
        };
        let at = |action, p| PointerInput {
            modifiers,
            ..sample(action, p)
        };
        assert_eq!(translate(cursor(START)), Some(at(Move, START)));
        let event = WindowEvent::MouseWheel {
            device_id,
            delta: MouseScrollDelta::PixelDelta(physical([0., 36.], scale).into()),
            phase: TouchPhase::Moved,
        };
        assert_eq!(translate(event), Some(at(Wheel([0., -36.]), START)));
        let down = translate(middle(ElementState::Pressed)).unwrap();
        assert_eq!(down, at(Down(Middle), START));
        v.handle_pointer(down)?;
        assert!(v.mouse_button_held(Middle));
        v.handle_pointer(translate(cursor([161., 123.])).unwrap())?;
        assert_eq!(
            model.camera.get().model_to_drawing([0., 0.]),
            Some([41., 13.])
        );
        assert!(translate(WindowEvent::CursorLeft { device_id }).is_none());
        v.handle(InputEvent::Leave)?;
        let cancel = translate(middle(ElementState::Released)).unwrap();
        assert_eq!(cancel.action, Cancel);
        v.handle_pointer(cancel)?;
        assert_eq!(model.camera.get(), Camera::default());
        assert_eq!(v.captured(), None);
        assert!(model.history.get().is_empty());
    }
    Ok(())
}

#[test]
fn tree_and_drawing_have_one_selection_and_one_inspector_update() -> silvan::Result<()> {
    for route in ["pointer", "Enter", " ", "accessibility"] {
        let (model, mut v, canvas) = setup()?;
        let tree = &model.selection.0;
        let base = v
            .document
            .subtree(v.root)
            .into_iter()
            .find(|&id| v.document.node(id).unwrap().attribute("data-tree-key") == Some("1"))
            .unwrap();
        let before = model.inspector_updates.get();
        match route {
            "pointer" => {
                let rect = v.layout.bounds(base).unwrap();
                for a in [Down(Primary), Up(Primary)] {
                    v.handle_pointer(sample(
                        a,
                        [rect.x + rect.width / 2., rect.y + rect.height / 2.],
                    ))?;
                }
            }
            "accessibility" => {
                #[cfg(not(feature = "accessibility"))]
                continue;
                #[cfg(feature = "accessibility")]
                {
                    use silvan::accesskit::{Action, ActionRequest, Role, TreeId};
                    let nodes = v.accessibility_tree(1.5).nodes;
                    let target_node = nodes
                        .iter()
                        .find(|(_, n)| n.role() == Role::TreeItem && n.label() == Some("Base"))
                        .unwrap()
                        .0;
                    assert!(v.accessibility_action(&ActionRequest {
                        target_tree: TreeId::ROOT,
                        target_node,
                        action: Action::Click,
                        data: None
                    })?);
                }
            }
            name => {
                v.focus_node(base)?;
                assert_eq!(model.inspector_updates.get(), before);
                key(&mut v, name, Modifiers::default());
                if name == " " {
                    v.handle(InputEvent::Key {
                        key: " ".into(),
                        pressed: false,
                        repeat: false,
                        modifiers: Modifiers::default(),
                        text: None,
                    })?;
                }
            }
        }
        assert_eq!(tree.selected(), Some(1), "{route}");
        assert_eq!(v.focused(), Some(base));
        assert_eq!(model.inspector_updates.get(), before + 1);
        assert_eq!(v.canvas_hit(canvas, [200., 155.]), Some(101));
        assert_eq!(v.canvas_hit(canvas, [399., 154.]), Some(2));
        key(&mut v, "Enter", Modifiers::default());
        assert_eq!(model.inspector_updates.get(), before + 1);
        tree.set_expanded(0, false);
        v.try_refresh()?;
        assert_eq!(tree.focused(), Some(0));
        for a in [Down(Primary), Up(Primary)] {
            v.handle_pointer(sample(a, [345., 110.]))?;
        }
        assert_eq!(tree.selected(), Some(2));
        assert!(tree.is_visible(2));
        assert_eq!(v.focused(), Some(canvas));
        assert_eq!(model.inspector_updates.get(), before + 2);
        let width = v.document.find_id(v.root, "dimension-1-0").unwrap();
        v.focus_node(width)?;
        key(&mut v, "ArrowUp", Modifiers::default());
        assert_eq!(model.parts.get()[1].width, 105.);
        assert_eq!(model.history.get().len(), 1);
        assert_eq!(v.canvas_hit(canvas, [405., 155.]), Some(102));
        model.undo();
        v.try_refresh()?;
        assert_eq!(v.editor(width).unwrap().value(), "100");
    }
    Ok(())
}

#[cfg(feature = "accessibility")]
#[test]
fn selected_part_has_an_accessible_text_alternative_and_editable_dimensions() -> silvan::Result<()>
{
    use silvan::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
    let (model, mut v, _) = setup()?;
    let nodes = v.accessibility_tree(2.).nodes;
    let drawings: Vec<_> = nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Canvas)
        .collect();
    assert_eq!(drawings.len(), 1);
    assert!(drawings[0].1.children().is_empty());
    assert_eq!(
        drawings[0].1.label(),
        Some("Parts drawing. Cap at 300, 65. 100 by 90 mm")
    );
    for (n, dimension) in ["width", "height"].into_iter().enumerate() {
        let label = format!("Cap {dimension} (mm)");
        let (target_node, field) = nodes
            .iter()
            .find(|(_, node)| {
                node.label() == Some(label.as_str()) && node.role() == Role::SpinButton
            })
            .unwrap();
        assert!(field.supports_action(Action::SetValue));
        // The large multiple of five rounds off the grid in f32 geometry.
        for value in [1., 16_777_225., 115.] {
            assert!(v.accessibility_action(&ActionRequest {
                target_tree: TreeId::ROOT,
                target_node: *target_node,
                action: Action::SetValue,
                data: Some(ActionData::NumericValue(value))
            })?);
            assert_eq!(model.history.get().len(), n + usize::from(value == 115.));
        }
    }
    assert_eq!(model.parts.get()[1], Rect::new(300., 65., 115., 115.));
    assert!(
        v.accessibility_tree(2.)
            .nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Parts drawing. Cap at 300, 65. 115 by 115 mm"))
    );
    Ok(())
}

#[test]
fn standalone_canvas_reuses_placement_only_until_the_size_or_style_changes() -> silvan::Result<()> {
    let hidden = signal(false);
    let style = hidden.clone();
    let mut v = view::app()?.size(480, 220).mount(|| {
        html! {
            <canvas width="480" height="220" style={move || if style.get() {
                "display:none"
            } else {
                "display:block;width:100%;height:100%"
            }}/>
        }
    })?;
    let key = signal(1);
    let id = v.root;
    let read = key.clone();
    v.document.bind_interactive_canvas(id, 0., move || {
        let mut c = Canvas::new();
        c.fill_rect_region(read.get(), Rect::new(0., 0., 480., 220.), INK);
        c
    })?;
    for k in 1..5 {
        key.set(k);
        v.try_refresh()?;
        assert_eq!(v.canvas_hit(id, [360., 110.]), Some(k));
    }
    v.handle(InputEvent::Resize([240., 110.]))?;
    assert_eq!(v.layout.bounds(id).unwrap().width, 240.);
    assert_eq!(v.canvas_hit(id, [360., 110.]), None);
    assert_eq!(v.canvas_hit(id, [120., 55.]), Some(4));
    hidden.set(true);
    v.try_refresh()?;
    assert_eq!(v.canvas_hit(id, [120., 55.]), None);
    hidden.set(false);
    key.set(5);
    v.try_refresh()?;
    assert_eq!(v.canvas_hit(id, [120., 55.]), Some(5));
    Ok(())
}
