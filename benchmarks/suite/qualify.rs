use super::*;
use silvan::{
    Counter, OffscreenRenderer, PaintCommand,
    canvas::{Affine, CanvasGroup},
};
use std::sync::Arc;

const ZOOMS: [f32; 9] = [0.5, 1., 2., 4., 8., 4., 2., 1., 0.5];

fn scene(
    run: &Arc<silvan::GlyphRun>,
    mode: TextRenderMode,
    rows: u32,
    angle: f64,
) -> (DisplayList, [f32; 2]) {
    let mut scene = rendering::zoom_scene(run, mode, rows);
    let (width, height) = (f64::from(run.advance[0]) + 4., f64::from(rows * 7 + 2));
    let (sin, cos) = angle.sin_cos();
    if angle != 0. {
        scene.commands = vec![PaintCommand::Group(
            CanvasGroup::Transform(Affine::translate((height * sin, 0.)) * Affine::rotate(angle)),
            scene.commands.into(),
        )];
    }
    (
        scene,
        [
            (width * cos + height * sin) as f32,
            (height * cos + width * sin) as f32,
        ],
    )
}
fn quality(
    run: &Arc<silvan::GlyphRun>,
    mode: TextRenderMode,
    zoom: f32,
    angle: f64,
) -> Result<f64> {
    // A fourfold supersampled, area-averaged raster image supplies an independent
    // coverage reference for analytical Slug and native-resolution raster alike.
    let mut gpu = OffscreenRenderer::new(&empty())?;
    let (reference, size) = scene(run, TextRenderMode::Raster, 1, angle);
    let [w, h] = size.map(|v| (v * zoom).ceil() as u32);
    gpu.set_scene_at_scale(&reference, zoom * 4.)?;
    let high = gpu.render(w * 4, h * 4, zoom * 4.)?;
    gpu.set_scene_at_scale(&scene(run, mode, 1, angle).0, zoom)?;
    let pixels = gpu.render(w, h, zoom)?;
    let (mut error, mut ink) = (0u64, 0u64);
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0;
            for dy in 0..4 {
                for dx in 0..4 {
                    sum += u32::from(high[(((y * 4 + dy) * w * 4 + x * 4 + dx) * 4 + 3) as usize]);
                }
            }
            let reference = ((sum + 8) / 16) as u8;
            let actual = pixels[((y * w + x) * 4 + 3) as usize];
            error += u64::from(reference.abs_diff(actual));
            ink += u64::from(actual.max(reference) > 0);
        }
    }
    assert!(ink > 0);
    Ok(error as f64 / ink as f64)
}

pub fn run() -> Result {
    let run = rendering::zoom_run()?;
    let gpu = OffscreenRenderer::profiled(&empty())?;
    let info = gpu.adapter_info();
    println!("meta\tadapter\t{}", info.name);
    println!("meta\tbackend\t{:?}", info.backend);
    println!("meta\tdriver\t{} {}", info.driver, info.driver_info);
    drop(gpu);
    for (pose, angle) in [("axis", 0.), ("rotate15", 15f64.to_radians())] {
        for (provider, mode) in [
            ("raster", TextRenderMode::Raster),
            ("slug", TextRenderMode::Slug),
            ("auto", TextRenderMode::Auto),
        ] {
            let (scene, size) = scene(&run, mode, 100, angle);
            let mut retained = OffscreenRenderer::profiled(&empty())?;
            for (i, zoom) in ZOOMS.into_iter().enumerate() {
                let key = format!("{pose}.{provider}.{i}");
                let [w, h] = size.map(|v| (v * zoom).ceil() as u32);
                if i < 5 {
                    let mut cold = OffscreenRenderer::profiled(&empty())?;
                    sample(&mut cold, &scene, [w, h], zoom, &format!("{key}.cold"), 1)?;
                    metric(
                        &format!("{key}.coverage_mae"),
                        quality(&run, mode, zoom, angle)?,
                    );
                }
                sample(
                    &mut retained,
                    &scene,
                    [w, h],
                    zoom,
                    &format!("{key}.step"),
                    1,
                )?;
                sample(
                    &mut retained,
                    &scene,
                    [w, h],
                    zoom,
                    &format!("{key}.warm"),
                    5,
                )?;
            }
        }
    }
    for angle in [0.25f64, 0.5, 1., 2., 4., 8., 22.5, 45.] {
        for zoom in [0.5, 2., 8.] {
            for (name, mode) in [
                ("raster", TextRenderMode::Raster),
                ("slug", TextRenderMode::Slug),
            ] {
                metric(
                    &format!("angle.{angle}.{zoom}.{name}.coverage_mae"),
                    quality(&run, mode, zoom, angle.to_radians())?,
                );
            }
        }
    }
    Ok(())
}

fn sample(
    gpu: &mut OffscreenRenderer,
    scene: &DisplayList,
    [w, h]: [u32; 2],
    zoom: f32,
    key: &str,
    count: usize,
) -> Result {
    use Counter::*;
    let counters = [
        (NodesRestyled, "restyles"),
        (ParagraphsShaped, "shapes"),
        (LayoutPasses, "layouts"),
        (InstanceAllocations, "instance_allocations"),
        (InstanceBytes, "instance_bytes"),
        (RasterBytes, "raster_bytes"),
        (SlugBytes, "slug_bytes"),
        (ImageBytes, "image_bytes"),
        (GradientBytes, "gradient_bytes"),
        (UniformBytes, "uniform_bytes"),
    ];
    let glyphs = gpu.glyph_cache_stats();
    let before = counters.map(|(c, _)| c.read());
    let (mut prep, mut draw) = (vec![], vec![]);
    for _ in 0..count {
        let start = Instant::now();
        gpu.set_scene_at_scale(scene, zoom)?;
        prep.push(ms(start));
        black_box(gpu.render(w, h, zoom)?);
        if let Some(t) = gpu.last_frame.gpu_time {
            draw.push(t.as_secs_f64() * 1000.);
        }
    }
    metric(&format!("{key}.prepare_p95_ms"), p95(prep));
    if !draw.is_empty() {
        metric(&format!("{key}.gpu_p95_ms"), p95(draw));
    }
    let after = gpu.glyph_cache_stats();
    metric(
        &format!("{key}.raster_glyphs"),
        ((after.raster_uploads + after.raster_hits) - (glyphs.raster_uploads + glyphs.raster_hits))
            as f64
            / count as f64,
    );
    metric(
        &format!("{key}.slug_glyphs"),
        ((after.slug_uploads + after.slug_hits) - (glyphs.slug_uploads + glyphs.slug_hits)) as f64
            / count as f64,
    );
    for ((counter, name), initial) in counters.into_iter().zip(before) {
        metric(
            &format!("{key}.{name}"),
            ((counter.read() - initial) as f64) / count as f64,
        );
    }
    Ok(())
}
