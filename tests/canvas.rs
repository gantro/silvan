use silvan::Rect;
use silvan::{Color, Easing, FillRule, Transition, canvas::*};
#[cfg(feature = "macros")]
#[path = "canvas/damage.rs"]
mod damage;
#[cfg(feature = "macros")]
#[path = "canvas/interaction.rs"]
mod interaction;
#[path = "canvas/picking.rs"]
mod picking;
#[cfg(feature = "headless")]
#[path = "canvas/pixels.rs"]
mod pixels;
#[cfg(feature = "macros")]
#[path = "canvas/viewport.rs"]
mod viewport;

use std::time::Duration;
#[test]
fn reusable_fill_stroke_and_transformed_hit_tests() {
    let path = BezPath::from_svg("M 1 1 H 11 V 11 H 1 Z M 4 4 H 8 V 8 H 4").unwrap();
    let transform =
        Affine::translate((18., -3.)) * Affine::rotate(0.8) * Affine::scale_non_uniform(1.8, 0.7);
    let ring = fill_path(&path, FillRule::EvenOdd).unwrap();
    let solid = fill_path(&path, FillRule::NonZero).unwrap();
    assert!(hit_test(&solid, transform, transform * Point::new(6., 6.)));
    assert!(!hit_test(&ring, transform, transform * Point::new(6., 6.)));
    assert!(hit_test(&ring, transform, transform * Point::new(2., 2.)));
    assert!(!hit_test(&ring, Affine::scale(0.), Point::ORIGIN));
    let line = BezPath::from_svg("M 1 3 H 11").unwrap();
    let stroke = stroke_path(&line, &Stroke::new(2.), 0.05).unwrap();
    assert!(hit_test(&stroke, Affine::IDENTITY, Point::new(4., 3.5)));
    assert!(!hit_test(&stroke, Affine::IDENTITY, Point::new(4., 4.5)));
    assert!(stroke_path(&line, &Stroke::new(0.), 0.1).is_err());
}
#[test]
fn gradients_validate_their_axis_and_ordered_stops() {
    let stop = |offset| ColorStop {
        offset,
        color: Color([255; 4]),
    };
    for stops in [
        vec![],
        vec![stop(0.)],
        vec![stop(1.), stop(0.)],
        vec![stop(0.), stop(f32::NAN)],
    ] {
        assert!(LinearGradient::new([0., 0.], [1., 0.], stops).is_err());
    }
    assert!(LinearGradient::new([0., 0.], [0., 0.], vec![stop(0.), stop(1.)]).is_err());
}
#[cfg(feature = "macros")]
#[test]
fn mounted_canvas_has_intrinsic_size_clips_to_content_and_releases_stale_ids() {
    use silvan::{
        Cascade, Document, Font, Interaction, LayoutTree, PaintCommand, TextRenderMode, html,
    };
    let mut doc = Document::new();
    let root = doc.mount(
        html! {<main><canvas width="80" height="40" style="width: 40px; padding: 2px"/></main>},
    );
    let id = doc.node(root).unwrap().children()[0];
    let mut c = Canvas::new();
    c.fill_rect(Rect::new(-8., -8., 100., 100.), Color([255; 4]));
    let drawing = c.finish();
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )
    .unwrap();
    let mut tree = LayoutTree::new(Cascade::new(&[], &[]), font);
    tree.set_canvas(&doc, id, drawing.clone()).unwrap();
    tree.update(&doc, root, [160., 100.], Interaction::default())
        .unwrap();
    let list = tree.display_list(Color([0; 4]), TextRenderMode::Slug);
    let (group, clip) = list
        .commands
        .windows(2)
        .find_map(|pair| match pair {
            [
                PaintCommand::PushClip(r),
                PaintCommand::Group(CanvasGroup::Transform(t), cmds),
            ] if std::sync::Arc::ptr_eq(cmds, &drawing) => Some((t, r)),
            _ => None,
        })
        .unwrap();
    assert!(clip.width > 0.);
    assert!((clip.width / clip.height - 2.).abs() < 0.01);
    assert_eq!(
        *group * Point::ORIGIN,
        Point::new(clip.x.into(), clip.y.into())
    );
    doc.unmount(id);
    tree.update(&doc, root, [160., 100.], Interaction::default())
        .unwrap();
    assert!(tree.set_canvas(&doc, id, drawing).is_err());
}

#[test]
fn interrupted_transition_starts_at_the_presented_value_and_finishes_idle() {
    let ms = Duration::from_millis;
    let mut t = Transition::new(0.);
    t.retarget(1., ms(0), ms(100), Easing::Linear);
    assert_eq!(t.value_at(ms(40)), 0.4);
    t.retarget(0., ms(40), ms(200), Easing::EaseInOut);
    assert_eq!(t.value_at(ms(40)), 0.4);
    assert!((t.value_at(ms(140)) - 0.2).abs() < 1e-6);
    assert!(!t.active_at(ms(240)));
    assert_eq!(t.value_at(ms(240)), 0.);
    t.retarget(12., ms(300), Duration::ZERO, Easing::Linear);
    assert_eq!(t.value_at(ms(300)), 12.);
    assert!(!t.active_at(ms(300)));
}

#[cfg(feature = "macros")]
#[test]
fn pointer_capture_uses_intrinsic_canvas_space_after_fit_scroll_and_transform() -> silvan::Result<()>
{
    use silvan::{
        Cascade, Document, EventData, Font, InputEvent, InputView, LayoutTree, Pointer,
        PointerPhase, TextRenderMode, css, html,
    };
    use std::{cell::RefCell, rc::Rc};
    let mut doc = Document::new();
    let root =
        doc.mount(html! {<main><div/><canvas width="200" height="100" tabindex="0"/></main>});
    let id = doc.node(root).unwrap().children()[1];
    let events = Rc::new(RefCell::new(vec![]));
    for kind in ["pointerdown", "pointermove", "pointerup", "pointercancel"] {
        let seen = events.clone();
        doc.listen(root, kind, true, move |event| {
            let EventData::Pointer { position, .. } = event.data else {
                panic!()
            };
            seen.borrow_mut()
                .push((kind, position, event.canvas_position().unwrap()));
            if kind == "pointermove" {
                event.prevent_default();
            }
        });
    }
    let sheet = css!(
        "main { height: 170px; overflow: auto } div { height: 100px }
        canvas { width: 100px; height: 100px; padding: 10px; object-fit: contain;
        object-position: 50% 100%; transform-origin: 0 0; transform: translateX(24px) scaleX(2); }"
    );
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let layout = LayoutTree::new(Cascade::new(&[], &[sheet]), font);
    let mut view = InputView::new(doc, root, layout, [340., 180.], TextRenderMode::Slug)?;
    assert!(view.layout.scroll_to(root, [0., 50.]));
    assert_eq!(view.layout.canvas_point(root, [144., 135.]), None);
    assert_eq!(view.layout.hit_test([144., 171.]), None);
    assert_eq!(
        view.layout.canvas_point(id, [144., 135.]),
        Some([100., 50.])
    );
    let event = |phase, position| InputEvent::Pointer {
        pointer: Pointer::Touch(2),
        phase,
        position,
    };
    view.handle(event(PointerPhase::Down, [144., 135.]))?;
    assert_eq!(view.focused(), Some(id));
    assert_eq!(view.captured(), Some(id));
    view.handle(event(PointerPhase::Move, [304., 185.]))?;
    view.handle(InputEvent::WindowBlur)?;
    assert_eq!(view.captured(), None);
    assert_eq!(
        &*events.borrow(),
        &[
            ("pointerdown", [144., 135.], [100., 50.]),
            ("pointermove", [304., 185.], [260., 150.]),
            ("pointercancel", [304., 185.], [260., 150.]),
        ]
    );
    Ok(())
}

#[cfg(feature = "macros")]
#[test]
fn canvas_bindings_batch_repaint_and_disconnect_on_rebind_and_unmount() -> silvan::Result<()> {
    use silvan::{
        Cascade, Document, Font, Interaction, LayoutTree, PaintCommand, TextRenderMode, html,
        signal,
    };
    use std::{cell::Cell, rc::Rc};
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><canvas/></main>});
    let id = doc.node(root).unwrap().children()[0];
    let tint = signal(0u8);
    let count = Rc::new(Cell::new(0));
    let calls = count.clone();
    let read = tint.clone();
    doc.bind_canvas(id, move || {
        calls.set(calls.get() + 1);
        let mut c = Canvas::new();
        c.fill_rect(Rect::new(0., 0., 10., 10.), Color([read.get(), 0, 0, 255]));
        c.finish()
    })?;
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut layout = LayoutTree::new(Cascade::default(), font);
    let update = |tree: &mut LayoutTree<'_>, doc: &Document| {
        tree.update(doc, root, [400., 200.], Interaction::default())
    };
    assert!(update(&mut layout, &doc)?);
    tint.set(1);
    tint.set(32);
    assert_eq!(doc.flush(), [id]);
    assert!(!update(&mut layout, &doc)?);
    assert_eq!(count.get(), 2);
    let list = layout.display_list(Color([0; 4]), TextRenderMode::Slug);
    assert!(list.commands.iter().any(|cmd| matches!(cmd, PaintCommand::Group(_, cmds)
        if matches!(cmds.first(), Some(PaintCommand::PaintRect(_, Paint::Solid(Color([32,0,0,255]))))))));
    tint.set(64);
    let owner = Rc::new(());
    let held = owner.clone();
    doc.bind_canvas(id, move || {
        let _keep = &held;
        Canvas::new().finish()
    })?;
    assert!(doc.flush().is_empty());
    assert_eq!(count.get(), 2);
    assert_eq!(Rc::strong_count(&owner), 2);
    doc.unmount(id);
    assert_eq!(Rc::strong_count(&owner), 1);
    assert!(doc.bind_canvas(id, || Canvas::new().finish()).is_err());
    assert!(doc.bind_canvas(root, || Canvas::new().finish()).is_err());
    Ok(())
}

#[test]
fn retained_geometry_and_screen_keys_survive_the_source_layer() {
    let mut c = Canvas::new();
    {
        let mut part = Canvas::new();
        part.fill_rect_region(42, Rect::new(0., 0., 10., 10.), Color([255; 4]));
        let layer = part.retain();
        c.draw_layer(Affine::scale(3.), &layer);
        c.draw_layer(Affine::translate((40., 0.)), &layer);
        c.screen_space([10., 10.], |c| {
            c.fill_rect_region(43, Rect::new(-3., -3., 6., 6.), Color([255; 4]))
        });
    }
    let (_, hits) = c.finish_with_hits();
    let pick = |x, y| hits.pick(Affine::scale(2.), [x, y], 0.);
    assert_eq!(pick(18., 18.), Some(43));
    assert_eq!(pick(24., 18.), Some(42));
    assert_eq!(pick(90., 10.), Some(42));
    assert_eq!(pick(70., 10.), None);
}
