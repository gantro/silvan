//! Drive the mounted view with real pointer events, on a retained headless device.
#[path = "../../benchmarks/suite/readback.rs"]
mod readback;
use super::{Dashboard, PAPER, SIZE, chart, model};
use silvan::{InputEvent, OffscreenRenderer, Pointer, PointerPhase, Result};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

pub static SURFACE_PASSES: AtomicUsize = AtomicUsize::new(0);

pub fn snapshot(d: Dashboard, path: &str) -> Result<()> {
    let [w, h] = SIZE;
    let mut gpu = OffscreenRenderer::with_textures(&d.view.scene(PAPER), &d.textures)?;
    let pixels = gpu.render(w, h, 1.)?;
    let mut encoder = png::Encoder::new(std::fs::File::create(path)?, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().map_err(silvan::Error::application)?;
    writer
        .write_image_data(&pixels)
        .map_err(silvan::Error::application)?;
    writer.finish().map_err(silvan::Error::application)?;
    Ok(())
}

fn ms(start: Instant) -> f64 {
    start.elapsed().as_secs_f64() * 1000.
}
fn metric(name: &str, value: f64) {
    println!("metric\tdashboard.{name}\t{value:.6}");
}
fn p95(name: &str, mut values: Vec<f64>) {
    values.sort_by(f64::total_cmp);
    metric(name, values[(values.len() * 95).div_ceil(100) - 1]);
}

#[derive(Default)]
struct Samples {
    readbacks: readback::Readbacks,
    input: Vec<f64>,
    paint: Vec<f64>,
    prepare: Vec<f64>,
    encode: Vec<f64>,
    gpu: Vec<f64>,
    frame: Vec<f64>,
}

fn replay(d: &mut Dashboard, gpu: &mut OffscreenRenderer) -> Result<Samples> {
    let mut samples = Samples::default();
    for (id, width, height) in [(d.timeline, 604., 244.), (d.field, 420., 266.)] {
        for i in 0..32 {
            let r = d.view.layout.bounds(id).ok_or("missing panel")?;
            let [x, y] = if id == d.timeline {
                [chart::x_at(3 * i + 1), 120.]
            } else {
                model::center(i)
            };
            let position = [r.x + x * r.width / width, r.y + y * r.height / height];
            let event = |phase| InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase,
                position,
            };
            let start = Instant::now();
            d.view.handle(event(if i == 0 {
                PointerPhase::Down
            } else {
                PointerPhase::Move
            }))?;
            samples.input.push(ms(start));
            let paint = Instant::now();
            let scene = d.view.scene(PAPER);
            samples.paint.push(ms(paint));
            let prepare = Instant::now();
            gpu.set_scene(&scene)?;
            samples.prepare.push(ms(prepare));
            std::hint::black_box(gpu.render(SIZE[0], SIZE[1], 1.)?);
            samples.frame.push(ms(start));
            samples.readbacks.record(gpu);
            samples
                .encode
                .push(gpu.last_frame.encode_time.as_secs_f64() * 1000.);
            if let Some(t) = gpu.last_frame.gpu_time {
                samples.gpu.push(t.as_secs_f64() * 1000.);
            }
            let s = d.state.get();
            if d.view.captured() != Some(id)
                || (if id == d.timeline {
                    s.tick != 3 * i + 1
                } else {
                    s.unit != i
                })
            {
                return Err(format!("dashboard pointer replay failed at sample {i}: {s:?}").into());
            }
            if i == 31 {
                d.view.handle(event(PointerPhase::Up))?;
                if d.view.captured().is_some() {
                    return Err("capture did not end".into());
                }
            }
        }
    }
    Ok(samples)
}

pub fn run(mut d: Dashboard) -> Result<()> {
    let start = Instant::now();
    let mut gpu = OffscreenRenderer::profiled_with_textures(&d.view.scene(PAPER), &d.textures)?;
    gpu.render(SIZE[0], SIZE[1], 1.)?;
    metric("cold_scene_readback_ms", ms(start));
    let info = gpu.adapter_info();
    println!("meta\tdashboard_backend\t{:?}", info.backend);
    println!("meta\tdashboard_adapter\t{}", info.name);
    println!(
        "meta\tdashboard_driver\t{} {}",
        info.driver, info.driver_info
    );
    replay(&mut d, &mut gpu)?;
    // Start both drags with the same turbine and telemetry labels as the warm-up.
    d.state.set(model::INITIAL);
    d.view.refresh()?;
    let before = gpu.glyph_cache_stats();
    let passes = SURFACE_PASSES.load(Ordering::Relaxed);
    #[cfg(feature = "devtools")]
    let counts = {
        use silvan::Counter::*;
        [
            ("warm_instance_allocations", InstanceAllocations),
            ("warm_instance_bytes", InstanceBytes),
            ("warm_restyles", NodesRestyled),
            ("warm_layout_passes", LayoutPasses),
            ("warm_paragraphs_shaped", ParagraphsShaped),
        ]
        .map(|(name, counter)| (name, counter, counter.read()))
    };
    let samples = replay(&mut d, &mut gpu)?;
    #[cfg(feature = "devtools")]
    for (name, counter, start) in counts {
        metric(name, (counter.read() - start) as f64);
    }
    metric(
        "warm_surface_passes",
        (SURFACE_PASSES.load(Ordering::Relaxed) - passes) as f64,
    );
    metric("warm_frames", samples.frame.len() as f64);
    metric(
        "warm_glyph_and_path_bytes",
        (gpu.glyph_cache_stats().upload_bytes - before.upload_bytes) as f64,
    );
    metric("draw_calls", gpu.last_frame.draw_calls.into());
    samples.readbacks.report(metric);
    p95("input_p95_ms", samples.input);
    p95("paint_p95_ms", samples.paint);
    p95("prepare_p95_ms", samples.prepare);
    p95("encode_p95_ms", samples.encode);
    p95("readback_frame_p95_ms", samples.frame);
    if !samples.gpu.is_empty() {
        p95("composite_gpu_p95_ms", samples.gpu);
    }
    Ok(())
}
