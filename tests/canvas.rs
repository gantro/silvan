#[cfg(any(feature = "macros", feature = "headless"))]
use silvan::Rect;
use silvan::{Color, Easing, FillRule, Transition, canvas::*};
#[cfg(feature = "headless")]
#[path = "canvas/pixels.rs"]
mod pixels;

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
