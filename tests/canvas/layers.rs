use super::*;
use std::sync::Arc;

#[test]
fn retained_instances_cull_before_upload_and_preserve_hit_and_paint_order() -> Result {
    let mut geometry = Canvas::new();
    let outline = fill_path(&BezPath::from_svg("M1 1 H12 V12 H1 Z")?, FillRule::NonZero)?;
    geometry.fill_region(17, &outline, RED);
    let layer = geometry.retain();
    assert_eq!(layer.bounds(), Some(Rect::new(1., 1., 11., 11.)));
    let scene = |pan: f64, guide: f32| {
        let mut c = Canvas::new();
        c.clipped(ClipShape::Rect(Rect::new(0., 0., 24., 16.)), |c| {
            for x in [pan, pan + 8.] {
                c.draw_layer(Affine::translate((x, 0.)), &layer);
            }
            c.fill_rect_region(18, Rect::new(10., 2., 8., 8.), Color([0, 0, 255, 128]));
            c.hairline([guide, 0.], [guide, 16.], WHITE);
        });
        let (paint, hits) = c.finish_with_hits();
        let PaintCommand::Group(_, children) = &paint[0] else {
            panic!()
        };
        for cmd in &children[..2] {
            let PaintCommand::Group(_, commands) = cmd else {
                panic!()
            };
            assert!(Arc::ptr_eq(commands, layer.commands()));
        }
        (
            DisplayList {
                clear: CLEAR,
                commands: paint.to_vec(),
            },
            hits,
        )
    };
    let (hidden, _) = scene(100., 22.);
    let mut gpu = OffscreenRenderer::new(&hidden)?;
    gpu.render(32, 16, 1.)?;
    assert_eq!(gpu.glyph_cache_stats().slug_uploads, 0);
    let (visible, hits) = scene(0., 22.);
    assert_eq!(hits.pick(Affine::IDENTITY, [4., 6.], 0.), Some(17));
    assert_eq!(hits.pick(Affine::IDENTITY, [11., 6.], 0.), Some(18));
    gpu.set_scene(&visible)?;
    let px = gpu.render(32, 16, 1.)?;
    near(pixel(&px, 32, 4, 6), RED.0);
    near(pixel(&px, 32, 11, 6), [187, 0, 188, 255]);
    let warm = gpu.glyph_cache_stats();
    assert_eq!(warm.slug_uploads, 1);
    for (pan, guide) in [(0., 23.), (3., 20.), (-4., 19.)] {
        gpu.set_scene(&scene(pan, guide).0)?;
        gpu.render(32, 16, 1.)?;
        assert_eq!(gpu.glyph_cache_stats().upload_bytes, warm.upload_bytes);
    }
    // A shadow outside its caster can still reach the viewport.
    let mut shadow = Canvas::new();
    shadow.draw(
        Affine::IDENTITY,
        vec![PaintCommand::BoxShadow {
            rect: Rect::new(40., 0., 10., 10.),
            offset: [-38., 0.],
            blur: 0.,
            radius: 0.,
            color: BLUE,
        }]
        .into(),
    );
    let shadow = shadow.retain();
    assert!(shadow.bounds().is_none());
    let mut c = Canvas::new();
    c.clipped(ClipShape::Rect(Rect::new(0., 0., 16., 12.)), |c| {
        c.layer(0.5, |c| c.draw_layer(Affine::IDENTITY, &shadow));
    });
    gpu.set_scene(&c.display_list(CLEAR))?;
    near(pixel(&gpu.render(16, 12, 1.)?, 16, 6, 6), [0, 0, 188, 128]);
    Ok(())
}

#[test]
fn screen_space_handles_and_hairlines_follow_anchors_at_each_scale() -> Result {
    let mut c = Canvas::new();
    c.clipped(ClipShape::Rect(Rect::new(0., 0., 30., 28.)), |c| {
        c.transformed(
            Affine::translate((4., 4.)) * Affine::scale_non_uniform(3., 2.),
            |c| {
                c.screen_space([4., 4.], |c| {
                    c.fill_rect_region(4, Rect::new(-4., -4., 8., 8.), RED)
                });
                c.hairline([0., 9.], [12., 9.], BLUE);
                c.hairline([1., 0.], [1., 6.], WHITE);
            },
        );
    });
    let (cmds, hits) = c.finish_with_hits();
    assert_eq!(hits.pick(Affine::IDENTITY, [19., 12.], 0.), Some(4));
    assert_eq!(hits.pick(Affine::IDENTITY, [21., 12.], 0.), None);
    let mut gpu = OffscreenRenderer::new(&DisplayList {
        clear: CLEAR,
        commands: cmds.to_vec(),
    })?;
    for scale in [1., 1.5, 2., 1.] {
        let n = |x: f32| (x * scale) as usize;
        let w = n(36.);
        let px = gpu.render(w as u32, n(32.) as u32, scale)?;
        assert_eq!(
            (0..w)
                .filter(|&x| pixel(&px, w, x, n(12.)) == RED.0)
                .count(),
            n(8.)
        );
        assert_eq!(
            (0..w)
                .filter(|&x| pixel(&px, w, x, n(6.)) == WHITE.0)
                .count(),
            1
        );
        for y in 0..n(32.) {
            near(
                pixel(&px, w, n(24.), y),
                if y == n(22.) { BLUE.0 } else { CLEAR.0 },
            );
        }
        near(pixel(&px, w, n(30.) - 1, n(22.)), BLUE.0);
        near(pixel(&px, w, n(30.), n(22.)), CLEAR.0);
    }
    Ok(())
}

#[test]
fn crops_patterns_and_radial_stops_survive_clipped_export_and_reuse() -> Result {
    let image = Arc::new(silvan::Image::from_rgba8(2, 1, [RED.0, BLUE.0].concat())?);
    let stops = vec![
        ColorStop {
            offset: 0.,
            color: RED,
        },
        ColorStop {
            offset: 1.,
            color: BLUE,
        },
    ];
    assert!(RadialGradient::new([0., 0.], 0., stops.clone()).is_err());
    let glow = RadialGradient::new([12.5, 8.5], 8., stops)?;
    let mut c = Canvas::new();
    let area = Rect::new(4., 0., 24., 16.);
    let path = fill_path(&BezPath::from_svg("M4 0 H28 V16 H4 Z")?, FillRule::NonZero)?;
    c.fill(&path, glow.clone());
    c.fill_rect(Rect::new(4., 16., 24., 4.), glow);
    c.image_pattern(
        Rect::new(4., 20., 24., 4.),
        Rect::new(4., 20., 4., 4.),
        image.clone(),
    );
    assert!(
        c.image_region(area, image.clone(), Rect::new(1., 0., 2., 1.))
            .is_err()
    );
    c.image_region(
        Rect::new(4., 24., 24., 4.),
        image,
        Rect::new(1., 0., 1., 1.),
    )?;
    let layer = c.retain();
    assert!(layer.clipped_scene(Rect::default(), CLEAR).is_err());
    let export = layer.clipped_scene(Rect::new(4., 0., 20., 28.), CLEAR)?;
    let mut gpu = OffscreenRenderer::new(&export)?;
    let warm = gpu.glyph_cache_stats();
    for _ in 0..2 {
        gpu.set_scene(&export)?;
        let px = gpu.render(24, 32, 1.)?;
        for (x, y, color) in [
            (8, 8, RED.0),
            (12, 8, [188, 0, 188, 255]),
            (18, 8, BLUE.0),
            (19, 17, BLUE.0),
            (0, 21, RED.0),
            (2, 21, BLUE.0),
            (4, 21, RED.0),
            (0, 25, BLUE.0),
            (19, 25, BLUE.0),
            (20, 25, CLEAR.0),
            (20, 8, CLEAR.0),
            (0, 28, CLEAR.0),
        ] {
            near(pixel(&px, 24, x, y), color);
        }
        assert_eq!(gpu.glyph_cache_stats().upload_bytes, warm.upload_bytes);
    }
    Ok(())
}

#[path = "../../examples/drafting/scene.rs"]
mod drafting;

#[test]
fn drafting_scene_reuses_static_geometry_across_guide_pan_edit_and_print() -> Result {
    use std::sync::atomic::Ordering;
    let mut registry = ExternalTextures::new();
    let model = drafting::Drawing::new(&mut registry, silvan::TextRenderMode::Slug)?;
    let make = |guide, pan, x| -> Result<_> {
        let mut camera = Camera::default();
        assert!(camera.pan([pan, 0.]));
        let (commands, hits) = model.record(camera, x, guide).finish_with_hits();
        let PaintCommand::Group(_, children) = &commands[0] else {
            panic!("paper clip")
        };
        for (i, layer) in [(1, &model.plate), (2, &model.carriage)] {
            let PaintCommand::Group(_, cmds) = &children[i] else {
                panic!("expected a retained instance")
            };
            assert!(Arc::ptr_eq(cmds, layer.commands()));
        }
        assert_eq!(hits.pick(Affine::IDENTITY, [x + pan, 120.], 0.), Some(2));
        Ok(DisplayList {
            clear: CLEAR,
            commands: commands.to_vec(),
        })
    };
    let mut gpu = OffscreenRenderer::with_textures(&make(Some(100.), 0., 200.)?, &registry)?;
    let pixels = gpu.render(400, 240, 1.)?;
    near(pixel(&pixels, 400, 100, 26), [110, 248, 209, 255]);
    near(pixel(&pixels, 400, 180, 120), [251, 176, 96, 255]);
    let warm = gpu.glyph_cache_stats();
    for (pan, x) in [(0., 200.), (10., 200.), (10., 240.)] {
        gpu.set_scene(&make(Some(140.), pan, x)?)?;
        let next = gpu.render(400, 240, 1.)?;
        near(
            pixel(&next, 400, (140. + pan) as usize, 26),
            [110, 248, 209, 255],
        );
        near(
            pixel(&next, 400, (x + pan - 20.) as usize, 120),
            [251, 176, 96, 255],
        );
        assert_eq!(gpu.glyph_cache_stats().upload_bytes, warm.upload_bytes);
    }
    assert_eq!(model.passes.load(Ordering::Relaxed), 1);
    let print = model
        .record(Camera::default(), 200., None)
        .retain()
        .clipped_scene(Rect::new(20., 20., 360., 200.), CLEAR)?;
    gpu.set_scene(&print)?;
    let image = gpu.render(720, 400, 2.)?;
    near(pixel(&image, 720, 320, 200), [251, 176, 96, 255]);
    assert_ne!(pixel(&image, 720, 160, 12), [110, 248, 209, 255]);
    assert_eq!(model.passes.load(Ordering::Relaxed), 2);
    assert!(image.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    Ok(())
}

#[cfg(feature = "raster-text")]
#[test]
fn dimension_label_reuses_one_shaped_run_across_providers_and_guide_updates() -> Result {
    use silvan::TextRenderMode::{Raster, Slug};
    let run = Arc::new(drafting::font()?.shape("320 mm", 24.)?);
    let mut labels = Canvas::new();
    for (mode, y) in [(Raster, 28.), (Slug, 68.)] {
        labels.text(run.clone(), [4., y], WHITE, mode);
    }
    let labels = labels.retain();
    let scene = |guide| {
        let mut c = Canvas::new();
        c.draw_layer(Affine::IDENTITY, &labels);
        c.hairline([guide, 0.], [guide, 80.], RED);
        c.display_list(CLEAR)
    };
    let mut gpu = OffscreenRenderer::new(&scene(120.))?;
    for scale in [1., 1.5, 2.] {
        let (w, h) = ((140. * scale) as u32, (80. * scale) as u32);
        let pixels = gpu.render(w, h, scale)?;
        let (a, b) = pixels.split_at((w * h * 2) as usize);
        let mut shared = 0;
        let mut union = 0;
        let mut diff = 0;
        for (a, b) in a.as_chunks::<4>().0.iter().zip(b.as_chunks::<4>().0.iter()) {
            if a[0] != a[1] || b[0] != b[1] {
                continue;
            }
            shared += u32::from(a[3] > 192 && b[3] > 192);
            union += u32::from(a[3] > 0 || b[3] > 0);
            diff += u32::from(a[3].abs_diff(b[3]));
        }
        assert!(
            shared > 100 && diff < union * 36,
            "scale {scale}: {shared} shared, {diff} / {union}"
        );
        let warm = gpu.glyph_cache_stats();
        assert!(warm.raster_uploads > 0 && warm.slug_uploads > 0);
        gpu.set_scene(&scene(132.))?;
        gpu.render(w, h, scale)?;
        assert_eq!(gpu.glyph_cache_stats().upload_bytes, warm.upload_bytes);
    }
    Ok(())
}
