use super::*;
use Marquee::*;

const INK: Color = Color([35, 150, 210, 255]);
const ID: Affine = Affine::IDENTITY;
fn query(h: &HitRegions, r: Rect, mode: Marquee) -> Vec<u64> {
    h.query_rect(ID, r, mode)
}

#[test]
fn ordered_occurrences_follow_instances_clipping_and_reordering() {
    let mut c = Canvas::new();
    let outline = fill_path(
        &BezPath::from_svg("M0 0H40V40H0Z M10 10H30V30H10Z").unwrap(),
        FillRule::EvenOdd,
    )
    .unwrap();
    for k in 0..160 {
        c.fill_region(k, &outline, INK);
    }
    let layer = c.retain();
    assert!(layer.hits().prepare_index() > 0);
    for front in [true, false] {
        let mut draw = Canvas::new();
        let band = |c: &mut Canvas| c.fill_rect_region(999, Rect::new(0., 0., 4., 8.), INK);
        if !front {
            band(&mut draw);
        }
        draw.draw_layer(ID, &layer);
        draw.clipped(ClipShape::Rect(Rect::new(0., 0., 2., 20.)), |c| {
            c.draw_layer(Affine::scale(2.), &layer)
        });
        if front {
            band(&mut draw);
        }
        let (_, h) = draw.finish_with_hits();
        let mut keys: Vec<_> = (0..160).rev().cycle().take(320).collect();
        keys.insert(if front { 0 } else { 320 }, 999);
        for dx in [0., -45., 500.] {
            let m = Affine::translate((dx, 3.));
            let p = [dx as f32 + 1., 4.];
            assert_eq!(h.pick_all(m, p, 3.), keys);
            assert_eq!(h.pick(m, p, 3.), keys.first().copied());
            assert_eq!(h.pick_all(m, [dx as f32 + 4., 5.], 6.).len(), 160);
        }
        let hole = Rect::new(12., 12., 1., 1.);
        assert!(query(&h, hole, Crossing).is_empty());
        assert_eq!(query(&h, hole, Bounds).len(), 160);
        assert_eq!(h.pick_candidates(ID, [15., 15.], 0.).len(), 160);
        assert!(h.pick_all(ID, [15., 15.], 0.).is_empty());
        assert_eq!(
            query(&h, Rect::new(0., 0., 2., 20.), Enclosed),
            (0..160).rev().collect::<Vec<_>>()
        );
        assert_eq!(query(&h, Rect::new(0., 0., 40., 80.), Enclosed), keys);
    }
}
#[test]
fn marquee_uses_visible_contours_instead_of_their_boxes() {
    let mut c = Canvas::new();
    // Four cubic arcs meet at the axis extrema. A seven-arc approximation
    // can extend beyond the ideal circle and is a separate boundary case.
    let circle = Circle::new((10., 10.), 10.);
    let disk = fill_path(&circle.to_path(0.01), FillRule::NonZero).unwrap();
    let seven = circle.to_path(0.0001);
    let bounds = seven.bounding_box();
    assert!(
        bounds.y0 < 0. || bounds.y1 > 20. || bounds.x0 < 0.,
        "{bounds:?}"
    );
    let mut extra = Canvas::new();
    extra.fill_region(1, &fill_path(&seven, FillRule::NonZero).unwrap(), INK);
    assert!(
        query(
            &extra.finish_with_hits().1,
            Rect::new(0., 0., 20., 20.),
            Enclosed
        )
        .is_empty()
    );
    let hole = fill_path(
        &BezPath::from_svg("M0 0H20V20H0Z M4 4H16V16H4Z").unwrap(),
        FillRule::EvenOdd,
    )
    .unwrap();
    c.fill_region(1, &disk, INK);
    c.clipped(ClipShape::Path(hole), |c| {
        c.fill_rect_region(2, Rect::new(-1., -1., 22., 22.), INK)
    });
    c.clipped(ClipShape::Rounded(Rect::new(0., 0., 20., 20.), 10.), |c| {
        c.fill_rect_region(3, Rect::new(0., 0., 20., 20.), INK)
    });
    let (_, h) = c.finish_with_hits();
    assert_eq!(query(&h, Rect::new(0., 0., 2., 2.), Crossing), [2]);
    assert_eq!(query(&h, Rect::new(9., 9., 2., 2.), Crossing), [3, 1]);
    assert!(query(&h, Rect::new(20., 9., 1., 2.), Crossing).is_empty());
    assert_eq!(
        query(&h, Rect::new(19.999, 9., 1., 2.), Crossing),
        [3, 2, 1]
    );
    assert_eq!(query(&h, Rect::new(0., 0., 20., 20.), Enclosed), [3, 2, 1]);
    assert!(query(&h, Rect::new(0., 0., 19.999, 20.), Enclosed).is_empty());
    assert_eq!(Marquee::from_drag(-1., 2.), Enclosed);
    assert_eq!(Marquee::from_drag(1., -2.), Crossing);
}

#[test]
fn crossing_detects_thin_clipped_slivers_and_disconnected_fills() {
    let mut c = Canvas::new();
    let outline = |s| fill_path(&BezPath::from_svg(s).unwrap(), FillRule::EvenOdd).unwrap();
    let islands = outline("M0 0H1V1H0Z M6 0H7V1H6Z");
    c.fill_region(1, &islands, INK);
    c.clipped(ClipShape::Rect(Rect::new(0., 0., 1., 1.)), |c| {
        c.fill_region(2, &islands, INK)
    });
    c.clipped(ClipShape::Path(outline("M0 0L10 10H0Z")), |c| {
        c.clipped(ClipShape::Rect(Rect::new(2.99, 3., 1., 0.0001)), |c| {
            c.fill_region(3, &outline("M0 6L6 0V6Z"), INK);
        });
    });
    c.fill_region(4, &outline("M0 0H10V10H0Z M0 0H10V10H0Z"), INK);
    let (_, h) = c.finish_with_hits();
    assert_eq!(query(&h, Rect::new(0., 0., 1., 1.), Enclosed), [2]);
    assert_eq!(query(&h, Rect::new(0., 0., 1., 1.), Crossing), [2, 1]);
    assert_eq!(query(&h, Rect::new(2., 2., 2., 2.), Enclosed), [3]);
    assert_eq!(query(&h, Rect::new(3., 3., 0.001, 0.001), Crossing), [3]);
    assert!(query(&h, Rect::new(3.001, 3., 0.1, 0.01), Crossing).is_empty());
}

#[test]
fn transformed_strokes_and_handles_keep_logical_pixel_units() {
    let m = Affine::new([-2., 0., 4., 0.25, 40., 50.]);
    let mut c = Canvas::new();
    let line = stroke_path(
        &BezPath::from_svg("M-10 0H10").unwrap(),
        &Stroke::new(0.1),
        0.01,
    )
    .unwrap();
    c.transformed(m, |c| {
        for k in 0..150 {
            c.fill_region(k, &line, INK);
        }
        c.screen_space([0., 0.], |c| {
            c.fill_rect_region(151, Rect::new(-1., -1., 2., 2.), INK)
        });
    });
    let (_, h) = c.finish_with_hits();
    assert_eq!(h.pick(ID, [40., 53.], 3.), Some(149));
    assert_eq!(h.pick(ID, [40., 53.1], 3.), None);
    assert_eq!(h.pick_all(ID, [40., 50.], 0.).len(), 151);
    assert_eq!(h.pick(ID, [41., 50.], 6.), Some(149));
    assert_eq!(query(&h, Rect::new(39., 49., 2., 2.), Enclosed), [151]);
    assert_eq!(query(&h, Rect::new(39., 49., 2., 2.), Crossing).len(), 151);
    assert!(
        h.query_rect(Affine::scale(0.), Rect::new(-1., -1., 2., 2.), Bounds)
            .is_empty()
    );
    assert!(query(&h, Rect::default(), Crossing).is_empty());
    assert!(h.pick_all(ID, [0., 0.], f32::NAN).is_empty());
}
#[test]
fn double_precision_rebasing_rejects_invalid_replacements() {
    let mut c = Camera::from_transform(
        Affine::new([-1000., 30., 0., 500., 17., 4.]) * Affine::translate((-1e9, 1e9)),
    )
    .unwrap();
    let p = [1e9 + 0.001, -1e9 + 0.002];
    let d = c.model_to_drawing_f64(p).unwrap();
    let back = c.drawing_to_model_f64(d).unwrap();
    assert!((back[0] - p[0]).hypot(back[1] - p[1]) < 0.000001);
    let before = c;
    for m in [
        Affine::scale(0.),
        Affine::scale(1e-300),
        Affine::scale(f64::INFINITY),
        Affine::new([1., 2., 2., 4., 0., 0.]),
    ] {
        assert!(!c.set_transform(m));
    }
    assert!(!c.pan_f64([f64::NAN, 1.]));
    assert!(!c.zoom_at_f64([1., 1.], -1.));
    assert!(c.model_to_drawing_f64([f64::MAX, 0.]).is_none());
    assert!(c.rebased_transform([0., f64::INFINITY]).is_none());
    assert_eq!(before, c);
}
#[test]
fn reflected_camera_tracks_a_local_feature_across_zoom_and_scale_changes() {
    let origin = [1e9, -1e9];
    let feature = [origin[0] + 0.001, origin[1] - 0.002];
    let relative = Point::new(feature[0] - origin[0], feature[1] - origin[1]);
    let mut camera = Camera::from_transform(
        Affine::new([-1000., 125., 250., 750., 96., 48.])
            * Affine::translate((-origin[0], -origin[1])),
    )
    .unwrap();
    let mut drawing = Canvas::new();
    drawing.fill_rect_region(1, Rect::new(0.0005, -0.0025, 0.001, 0.001), INK);
    drawing.fill_rect_region(2, Rect::new(0.0035, -0.0025, 0.001, 0.001), INK);
    let layer = drawing.retain();
    let anchor = camera.model_to_drawing_f64(feature).unwrap();
    for i in 0..1000 {
        let scale = [1., 1.5, 2.][i % 3];
        for factor in [1.1, 1. / 1.1] {
            assert!(camera.zoom_at_f64(anchor, factor));
            let m = camera.rebased_transform(origin).unwrap();
            let p = m * relative;
            assert!((p.x - anchor[0]).hypot(p.y - anchor[1]) * scale <= 0.25);
            assert_eq!(layer.hits().pick(m, anchor.map(|v| v as f32), 0.), Some(1));
            let back = camera.drawing_to_model_f64(anchor).unwrap();
            let q = camera.model_to_drawing_f64(back).unwrap();
            assert!((q[0] - anchor[0]).hypot(q[1] - anchor[1]) <= 0.01);
        }
    }
}

#[cfg(feature = "macros")]
#[test]
fn mounted_cycle_tracks_visibility_and_rebinding() -> silvan::Result<()> {
    use silvan::{App, Font, html};
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut v = App::new().font(font).mount(|| {
        html! {<main><canvas width="100" height="60" id="c" style="width:200px;height:120px"/></main>}
    })?;
    let id = v.document.find_id(v.root, "c").unwrap();
    for keys in [[2, 3], [3, 2]] {
        v.document.bind_interactive_canvas(id, 3., move || {
            let mut c = Canvas::new();
            for k in keys {
                c.fill_rect_region(k, Rect::new(0., 0., 100., 60.), INK);
            }
            c
        })?;
        v.try_refresh()?;
        assert_eq!(v.canvas_hits(id, [50., 50.]), [keys[1], keys[0]]);
        assert!(v.canvas_hits(id, [250., 10.]).is_empty());
        assert_eq!(
            v.layout.canvas_point_f64(id, [30.125, 40.25]),
            Some([15.0625, 20.125])
        );
    }
    Ok(())
}
