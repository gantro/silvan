use super::*;
use silvan::{FillRule, OffscreenRenderer, PaintCommand, Rect, canvas::*, svg_icon};
use std::sync::Arc;

pub fn static_scene() -> Result<OffscreenRenderer> {
    let start = Instant::now();
    let mut doc = Document::new();
    let root = doc.mount(html! { <main>for _i in 0..998 { html!{<b/>} }</main> });
    let mount = ms(start);
    assert_eq!(doc.subtree(root).len(), 1000);
    let mut layout = LayoutTree::new(
        Cascade::new(
            &[],
            &[css!(
                "main {display:flex;flex-wrap:wrap} b{width:12px;height:12px;background:blue}"
            )],
        ),
        font()?,
    );
    layout.update(&doc, root, [640., 400.], Interaction::default())?;
    let mut scene = layout.display_list(CLEAR, TextRenderMode::Slug);
    for i in 0..100 {
        let icon = svg_icon(&format!(
            r#"<svg viewBox="0 0 128 128"><path d="M1 1 L{} 10 L120 120 Z"/></svg>"#,
            i + 12
        ))?;
        scene.commands.push(PaintCommand::FillPath(
            Rect::new((i % 20 * 30) as f32, (i / 20 * 30) as f32, 28., 28.),
            icon,
            Color([55, 122, 112, 255]),
        ));
    }
    let init = Instant::now();
    let mut gpu = OffscreenRenderer::profiled(&scene)?;
    let init_ms = ms(init);
    black_box(gpu.render(640, 400, 1.)?);
    metric("static.first_paint_ms", ms(start));
    metric("static.draw_calls", gpu.last_frame.draw_calls.into());
    metric("static.mount_ms", mount);
    metric("static.renderer_init_prepare_ms", init_ms);
    metric(
        "static.slug_uploads",
        gpu.glyph_cache_stats().slug_uploads as f64,
    );
    metric(
        "static.geometry_upload_bytes",
        gpu.glyph_cache_stats().upload_bytes as f64,
    );
    Ok(gpu)
}
pub fn canvas() -> Result {
    let mut gpu = OffscreenRenderer::profiled(&empty())?;
    let (mut encoding, mut submitted, mut times) = (vec![], vec![], vec![]);
    let mut covered = 0;
    let mut readbacks = readback::Readbacks::default();
    for frame in 0..16 {
        let mut c = Canvas::new();
        let start = Instant::now();
        for i in 0..32 {
            let mut path = BezPath::new();
            path.move_to((0., 15.));
            path.curve_to((6., -10.), (24., ((i + frame) % 16) as f64), (28., 16.));
            path.quad_to((12., 36.), (0., 15.));
            path.close_path();
            let ink = fill_path(&path, FillRule::NonZero)?;
            c.transformed(
                Affine::translate(((i % 8 * 32) as f64, (i / 8 * 32) as f64)),
                |c| c.fill(&ink, Color([152, 82, 124, 255])),
            );
        }
        gpu.set_scene(&c.display_list(CLEAR))?;
        encoding.push(ms(start));
        let start = Instant::now();
        let p = gpu.render(256, 128, 1.)?;
        submitted.push(ms(start));
        readbacks.record(&gpu);
        covered = p.as_chunks::<4>().0.iter().filter(|p| p[3] > 0).count();
        if let Some(t) = gpu.last_frame.gpu_time {
            times.push(t.as_secs_f64() * 1000.);
        }
    }
    metric("canvas.prepare_p95_ms", p95(encoding));
    readbacks.report(|key, value| metric(&format!("canvas.{key}"), value));
    metric("canvas.readback_frame_p95_ms", p95(submitted));
    metric("canvas.draw_calls", gpu.last_frame.draw_calls.into());
    metric("canvas.covered_pixels", covered as f64);
    if !times.is_empty() {
        metric("canvas.gpu_p95_ms", p95(times));
    }
    Ok(())
}
pub(super) fn zoom_run() -> Result<Arc<silvan::GlyphRun>> {
    let run = Arc::new(font()?.shape(&"SilvanText".repeat(10), 5.)?);
    assert_eq!(run.glyphs.len(), 100);
    Ok(run)
}
pub(super) fn zoom_scene(
    run: &Arc<silvan::GlyphRun>,
    mode: TextRenderMode,
    rows: u32,
) -> DisplayList {
    let mut scene = empty();
    for row in 0..rows {
        scene.commands.push(PaintCommand::DrawGlyphRun {
            run: run.clone(),
            baseline: [1., (row * 7 + 6) as f32],
            color: Color([255; 4]),
            mode,
        });
    }
    scene
}
pub fn text() -> Result {
    let run = zoom_run()?;
    for (zoom, tag) in [(0.5, "05"), (1., "1"), (2., "2"), (4., "4"), (8., "8")] {
        let w = ((run.advance[0] + 4.) * zoom).ceil() as u32;
        let h = (702. * zoom) as u32;
        let mut raster = None;
        for (mode, provider) in [
            (TextRenderMode::Raster, "raster"),
            (TextRenderMode::Slug, "slug"),
        ] {
            let mut gpu = OffscreenRenderer::profiled(&empty())?;
            let scene = zoom_scene(&run, mode, 100);
            let key = format!("text.{provider}.{tag}x");
            let cold = Instant::now();
            gpu.set_scene_at_scale(&scene, zoom)?;
            metric(&format!("{key}.cold_prepare_ms"), ms(cold));
            black_box(gpu.render(w, h, zoom)?);
            if let Some(t) = gpu.last_frame.gpu_time {
                metric(&format!("{key}.cold_gpu_ms"), t.as_secs_f64() * 1000.);
            }
            let stats = gpu.glyph_cache_stats();
            let (mut prepare, mut gpu_times, mut cpu_encode) = (vec![], vec![], vec![]);
            for n in 0..5 {
                let start = Instant::now();
                gpu.set_scene_at_scale(&scene, zoom)?;
                prepare.push(ms(start));
                let pixels = gpu.render(w, h, zoom)?;
                cpu_encode.push(gpu.last_frame.encode_time.as_secs_f64() * 1000.);
                if let Some(t) = gpu.last_frame.gpu_time {
                    gpu_times.push(t.as_secs_f64() * 1000.);
                }
                if n == 4 {
                    let alpha = pixels.as_chunks::<4>().0.iter().map(|p| p[3]);
                    if let Some(reference) = raster.take() {
                        let (mut sum, mut ink) = (0u64, 0u64);
                        for (a, b) in alpha.zip(Vec::<u8>::into_iter(reference)) {
                            sum += u64::from(a.abs_diff(b));
                            ink += u64::from(a.max(b) > 0);
                        }
                        assert!(ink > 0);
                        metric(
                            &format!("text.{tag}x.mean_ink_delta"),
                            sum as f64 / ink as f64,
                        );
                    } else {
                        raster = Some(alpha.collect());
                    }
                }
            }
            metric(&format!("{key}.warm_prepare_p95_ms"), p95(prepare));
            metric(&format!("{key}.warm_encode_p95_ms"), p95(cpu_encode));
            if !gpu_times.is_empty() {
                metric(&format!("{key}.warm_gpu_p95_ms"), p95(gpu_times));
            }
            let after = gpu.glyph_cache_stats();
            metric(
                &format!("{key}.warm_upload_bytes"),
                (after.upload_bytes - stats.upload_bytes) as f64,
            );
            metric(
                &format!("{key}.resident_bytes"),
                (after.slug_bytes + after.raster_bytes) as f64,
            );
        }
    }
    Ok(())
}
