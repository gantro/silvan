use silvan::{
    Color, DisplayList, Font, OffscreenRenderer, PaintCommand, Rect, TextRenderMode, svg_icon,
};
use std::sync::Arc;

#[test]
fn both_providers_preserve_baselines_counters_and_paint_order()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let run = Arc::new(font.shape("O AV café gj", 24.)?);
    let draw = |mode, y| PaintCommand::DrawGlyphRun {
        run: run.clone(),
        baseline: [4.25, y],
        mode,
        color: Color([0, 0, 0, 255]),
    };
    let scene = DisplayList {
        clear: Color([255; 4]),
        commands: vec![
            draw(TextRenderMode::Raster, 28.),
            draw(TextRenderMode::Slug, 68.),
        ],
    };
    let mut gpu = OffscreenRenderer::new(&scene)?;
    for scale in [1u32, 2] {
        let (w, h) = (150 * scale, 80 * scale);
        let pixels = gpu.render(w, h, scale as f32)?;
        let half = (w * h * 2) as usize;
        let (top, bottom) = pixels.split_at(half);
        let mut union = 0;
        let mut differences = 0;
        let mut solid = 0;
        for (a, b) in top.as_chunks::<4>().0.iter().zip(bottom.as_chunks::<4>().0) {
            if a[0] < 250 || b[0] < 250 {
                union += 1;
                differences += u32::from(a[0].abs_diff(b[0]));
            }
            if a[0] < 30 && b[0] < 30 {
                solid += 1;
            }
        }
        assert!(
            solid > 140 * scale * scale,
            "expected shared ink at {scale}x, got {solid}"
        );
        assert!(
            differences < union * 25,
            "provider mean edge difference {} at {scale}x",
            differences / union
        );
    }
    let icon = |rule| {
        svg_icon(&format!(
            r#"<svg viewBox="0 0 20 20"><path fill-rule="{rule}" d="M0 0H20V20H0Z M5 5H15V15H5Z"/></svg>"#
        ))
    };
    gpu.set_scene(&DisplayList {
        clear: Color([255; 4]),
        commands: vec![
            PaintCommand::FillPath(
                Rect::new(0., 0., 20., 20.),
                icon("evenodd")?,
                Color([0, 0, 0, 255]),
            ),
            PaintCommand::FillPath(
                Rect::new(20., 0., 20., 20.),
                icon("nonzero")?,
                Color([0, 0, 0, 255]),
            ),
        ],
    })?;
    let pixels = gpu.render(40, 20, 1.)?;
    let red = |x, y| pixels[4 * (40 * y + x)];
    assert_eq!((red(2usize, 2usize), red(10, 10), red(30, 10)), (0, 255, 0));
    Ok(())
}

#[test]
fn cache_keys_distinguish_faces_variations_size_and_phase()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let data = include_bytes!("../assets/fonts/InterVariable.ttf");
    let mut face = Font::from_bytes(data.to_vec(), 0)?;
    let mut other = Font::from_bytes(data.to_vec(), 0)?;
    let mut bold = face.with_variations(&[(*b"wght", 850.)]);
    let scene = |font: &mut Font, size, x, color| -> Result<DisplayList, String> {
        let run = Arc::new(font.shape("A", size)?);
        Ok(DisplayList {
            clear: Color([255; 4]),
            commands: [(TextRenderMode::Raster, 25.), (TextRenderMode::Slug, 55.)]
                .map(|(mode, y)| PaintCommand::DrawGlyphRun {
                    run: run.clone(),
                    baseline: [x, y],
                    color,
                    mode,
                })
                .to_vec(),
        })
    };
    let black = Color([0, 0, 0, 255]);
    let red = Color([255, 0, 0, 255]);
    let mut gpu = OffscreenRenderer::new(&scene(&mut face, 20., 1., black)?)?;
    let uploads = |gpu: &OffscreenRenderer| {
        let c = gpu.glyph_cache_stats();
        (c.raster_uploads, c.slug_uploads)
    };
    assert_eq!(uploads(&gpu), (1, 1));
    gpu.set_scene(&scene(&mut face, 20., 9.01, red)?)?;
    assert_eq!(uploads(&gpu), (1, 1));
    let c = gpu.glyph_cache_stats();
    assert_eq!((c.raster_hits, c.slug_hits), (1, 1));
    gpu.set_scene(&scene(&mut face, 20., 9.25, black)?)?;
    assert_eq!(uploads(&gpu), (2, 1));
    gpu.set_scene(&scene(&mut face, 21., 9.25, black)?)?;
    assert_eq!(uploads(&gpu), (3, 1));
    gpu.render(80, 130, 2.)?;
    assert_eq!(uploads(&gpu), (4, 1));
    gpu.render(40, 65, 1.)?;
    assert_eq!(uploads(&gpu), (4, 1));
    let regular = gpu.render(40, 65, 1.)?;
    gpu.set_scene(&scene(&mut bold, 21., 9.25, black)?)?;
    assert_eq!(uploads(&gpu), (5, 2));
    let heavier = gpu.render(40, 65, 1.)?;
    let ink = |img: &[u8]| {
        img.as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] < 96)
            .count()
    };
    assert!(ink(&heavier) > ink(&regular));
    gpu.set_scene(&scene(&mut other, 21., 9.25, black)?)?;
    assert_eq!(uploads(&gpu), (6, 3));
    assert_eq!(gpu.render(40, 65, 1.)?, regular);
    Ok(())
}

#[test]
fn eviction_keeps_live_batches_valid_and_rebuilds_identical_pixels()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let icon_source = r#"<svg viewBox="0 0 8 8"><path d="M0 0 Q8 0 8 8 L0 8Z"/></svg>"#;
    let glyph = |run, x, y| PaintCommand::DrawGlyphRun {
        run: Arc::new(run),
        baseline: [x, y],
        mode: TextRenderMode::Raster,
        color: Color([0, 0, 0, 255]),
    };
    let base = DisplayList {
        clear: Color([255; 4]),
        commands: vec![
            glyph(font.shape("A", 24.)?, 2., 25.),
            PaintCommand::FillPath(
                Rect::new(24., 4., 8., 8.),
                svg_icon(icon_source)?,
                Color([0, 0, 0, 255]),
            ),
        ],
    };
    let mut gpu = OffscreenRenderer::new(&base)?;
    let reference = gpu.render(36, 32, 1.)?;
    let mut crowded = base.clone();
    for i in 0..6 {
        crowded
            .commands
            .push(glyph(font.shape("M", 710. + i as f32)?, 70., 700.));
    }
    for i in 0..512 {
        crowded.commands.push(PaintCommand::FillPath(
            Rect::new(40. + i as f32, 0., 8., 8.),
            svg_icon(icon_source)?,
            Color([0, 0, 0, 255]),
        ));
    }
    gpu.set_scene(&crowded)?;
    let evicted = gpu.glyph_cache_stats();
    assert!(evicted.atlas_evictions > 0 && evicted.slug_evictions > 0);
    assert!((1..=4 * 1024 * 1024).contains(&evicted.raster_bytes));
    assert!((1..=8 * 1024 * 1024).contains(&evicted.slug_bytes));
    assert!(evicted.upload_bytes > evicted.slug_bytes as u64);
    assert_eq!(gpu.render(36, 32, 1.)?, reference);
    gpu.set_scene(&base)?;
    let rebuilt = gpu.glyph_cache_stats();
    assert_eq!(rebuilt.raster_uploads, evicted.raster_uploads + 1);
    assert_eq!(rebuilt.slug_uploads, evicted.slug_uploads + 1);
    assert_eq!(gpu.render(36, 32, 1.)?, reference);
    Ok(())
}

#[test]
fn two_large_raster_pages_evict_on_bytes_before_the_page_count_limit()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut face = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut scene = DisplayList {
        clear: Color([0; 4]),
        commands: vec![],
    };
    let mut gpu = OffscreenRenderer::new(&scene)?;
    for size in [2100., 2250.] {
        scene.commands = vec![PaintCommand::DrawGlyphRun {
            run: Arc::new(face.shape("I", size)?),
            baseline: [0., size],
            mode: TextRenderMode::Raster,
            color: Color([255; 4]),
        }];
        gpu.set_scene(&scene)?;
        assert!(gpu.glyph_cache_stats().raster_bytes <= 4 * 1024 * 1024);
    }
    assert_eq!(gpu.glyph_cache_stats().atlas_evictions, 1);
    Ok(())
}

#[test]
fn cubic_svg_coverage_tracks_area_across_scales()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    // Four cubic segments approximate a radius-40 circle with a nonzero viewBox origin.
    let circle = svg_icon(
        r#"<svg viewBox="10 10 100 100"><path d="M100 60 C100 82.09 82.09 100 60 100 S20 82.09 20 60 S37.91 20 60 20 S100 37.91 100 60Z"/></svg>"#,
    )?;
    let scene = DisplayList {
        clear: Color([0; 4]),
        commands: vec![PaintCommand::FillPath(
            Rect::new(0., 0., 32., 32.),
            circle,
            Color([255; 4]),
        )],
    };
    let mut gpu = OffscreenRenderer::new(&scene)?;
    for scale in [1u32, 4] {
        let size = 32 * scale;
        let pixels = gpu.render(size, size, scale as f32)?;
        let measured: f64 = pixels
            .as_chunks::<4>()
            .0
            .iter()
            .map(|px| f64::from(px[3]) / 255.)
            .sum();
        let expected = std::f64::consts::PI * (0.4 * f64::from(size)).powi(2);
        assert!(
            (measured / expected - 1.).abs() < 0.01,
            "expected {expected} covered pixels, got {measured}"
        );
    }
    assert_eq!(gpu.glyph_cache_stats().slug_uploads, 1);
    Ok(())
}

#[test]
fn embedded_color_survives_eviction_and_device_recreation_in_all_modes() -> silvan::Result<()> {
    let mut font = Font::from_bytes(
        include_bytes!("../assets/fonts/SilvanColorTile.ttf").to_vec(),
        0,
    )?;
    let run = Arc::new(font.shape("A\u{e042}A", 16.)?);
    let scene = |mode| DisplayList {
        clear: Color([0; 4]),
        commands: vec![PaintCommand::DrawGlyphRun {
            run: run.clone(),
            baseline: [2., 18.],
            mode,
            color: Color([0, 200, 0, 255]),
        }],
    };
    let pixel = |p: &[u8], x: usize, y: usize| -> [u8; 4] {
        p[(y * 64 + x) * 4..(y * 64 + x + 1) * 4]
            .try_into()
            .unwrap()
    };
    for mode in [
        TextRenderMode::Raster,
        TextRenderMode::Slug,
        TextRenderMode::Auto,
    ] {
        let initial = scene(mode);
        let mut gpu = OffscreenRenderer::new(&initial)?;
        let first = gpu.render(64, 24, 1.)?;
        assert_eq!(pixel(&first, 16, 10), [255, 64, 32, 255]);
        assert_eq!(pixel(&first, 24, 10), [32, 128, 255, 255]);
        assert_eq!(pixel(&first, 7, 14), [0, 200, 0, 255]);
        let mut crowded = initial.clone();
        // Draw large masks after the retained color tile, forcing its RGBA page out.
        for n in 0..8 {
            crowded.commands.push(PaintCommand::DrawGlyphRun {
                run: Arc::new(font.shape("A", 1100. + n as f32)?),
                baseline: [100., 1100.],
                color: Color([255; 4]),
                mode: TextRenderMode::Raster,
            });
        }
        gpu.set_scene(&crowded)?;
        let before = gpu.glyph_cache_stats();
        assert!(before.atlas_evictions > 0);
        assert_eq!(gpu.render(64, 24, 1.)?, first);
        gpu.set_scene(&initial)?;
        assert!(gpu.glyph_cache_stats().raster_uploads > before.raster_uploads);
        assert_eq!(gpu.render(64, 24, 1.)?, first);
        drop(gpu);
        assert_eq!(OffscreenRenderer::new(&initial)?.render(64, 24, 1.)?, first);
    }
    Ok(())
}
