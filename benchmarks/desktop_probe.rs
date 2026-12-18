//! Exercise two real Winit surfaces, the production frame scheduler and one producer device.
#[cfg(not(feature = "devtools"))]
#[path = "suite/heap.rs"]
mod heap;
#[cfg(feature = "devtools")]
#[path = "desktop/heap.rs"]
mod heap;
#[path = "../crates/silvan-winit/src/scheduler.rs"]
mod scheduler;
#[cfg(feature = "devtools")]
#[path = "desktop/trace.rs"]
mod trace;
use scheduler::{FrameScheduler, Sample, Wake};
use silvan_core::Color;
use silvan_wgpu::{
    DisplayList, ExternalTextures, FrameLatency, FrameStatus, RenderError, SurfaceRenderer,
    TextureAlpha, wgpu,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

struct Pane {
    window: Arc<Window>,
    gpu: SurfaceRenderer,
    frames: FrameScheduler,
    presents: u32,
}
struct Probe {
    backend: String,
    latency: Option<FrameLatency>,
    samples: Vec<(Instant, Duration)>,
    panes: Vec<Pane>,
    started: Instant,
    invalidated: bool,
    settled: Option<([u32; 2], Instant)>,
    quiet: Option<(Option<Instant>, [u32; 2])>,
    finished: bool,
    device: Rc<RefCell<Option<wgpu::Device>>>,
    error: Option<RenderError>,
}
fn scene(color: Color) -> DisplayList {
    DisplayList {
        clear: color,
        commands: vec![],
    }
}
impl Probe {
    fn open(&mut self, events: &ActiveEventLoop) -> Result<(), RenderError> {
        let initialized = Rc::new(Cell::new(0));
        let mut textures = ExternalTextures::new();
        let count = initialized.clone();
        let device_handle = self.device.clone();
        let id = textures.register(TextureAlpha::Straight, move |device, queue| {
            count.set(count.get() + 1);
            *device_handle.borrow_mut() = Some(device.clone());
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("shared sample"),
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8UnormSrgb,
                usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            queue.write_texture(
                texture.as_image_copy(),
                &[48, 112, 96, 255],
                Default::default(),
                texture.size(),
            );
            Ok(texture.create_view(&Default::default()))
        });
        let mut drawing = scene(Color([240, 240, 236, 255]));
        drawing
            .commands
            .push(silvan_schema::PaintCommand::DrawTexture(
                silvan_schema::Rect::new(12., 12., 64., 64.),
                id,
            ));
        for i in 0..2 {
            let window = Arc::new(
                events.create_window(
                    Window::default_attributes()
                        .with_title(format!("Silvan backend check {}", i + 1))
                        .with_inner_size(LogicalSize::new(180, 110))
                        .with_position(LogicalPosition::new(80 + 220 * i, 100)),
                )?,
            );
            let mut gpu = match self.panes.first() {
                None => SurfaceRenderer::with_textures(window.clone(), &drawing, &textures)?,
                Some(first) => first.gpu.shared_surface(window.clone(), &drawing)?,
            };
            if let Some(latency) = self.latency {
                gpu.set_frame_latency(latency);
            }
            let info = gpu.adapter_info();
            if format!("{:?}", info.backend).to_lowercase() != self.backend {
                return Err(
                    format!("expected {}, selected {:?}", self.backend, info.backend).into(),
                );
            }
            println!(
                "surface={} backend={:?} adapter={} scale={} refresh_mhz={:?}",
                i + 1,
                info.backend,
                info.name,
                window.scale_factor(),
                window
                    .current_monitor()
                    .and_then(|m| m.refresh_rate_millihertz())
            );
            let mut frames = FrameScheduler::default();
            frames.invalidate_for("open");
            self.panes.push(Pane {
                window,
                gpu,
                frames,
                presents: 0,
            });
        }
        if initialized.get() != 1 {
            return Err("the two surfaces did not share the producer device".into());
        }
        Ok(())
    }
    fn counts(&self) -> [u32; 2] {
        [self.panes[0].presents, self.panes[1].presents]
    }
}
impl ApplicationHandler for Probe {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if self.panes.is_empty()
            && let Err(err) = self.open(e)
        {
            self.error = Some(err);
            e.exit();
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some((index, p)) = self
            .panes
            .iter_mut()
            .enumerate()
            .find(|(_, p)| p.window.id() == id)
        else {
            return;
        };
        match event {
            WindowEvent::RedrawRequested => {
                let start = Instant::now();
                if let Some(Sample::Move { position, .. }) = p.frames.take_input() {
                    assert_eq!(position, [480., 30.]);
                    if let Err(err) = p.gpu.set_scene(&scene(Color([45, 65, 85, 255]))) {
                        self.error = Some(err);
                        e.exit();
                        return;
                    }
                }
                p.frames.begin_frame(&p.window, start);
                let size = p.window.inner_size();
                let before_draw = Instant::now();
                match p.gpu.draw(size.into(), p.window.scale_factor() as f32, || {
                    p.window.pre_present_notify()
                }) {
                    Ok(FrameStatus::Presented) => {
                        p.presents += 1;
                        if self.invalidated && index == 0 && self.latency.is_some() {
                            self.samples.push((start, before_draw.elapsed()));
                            if self.samples.len() < SAMPLE_FRAMES {
                                p.frames.invalidate_for("sample");
                            }
                        }
                    }
                    Ok(FrameStatus::Retry | FrameStatus::Occluded) => {
                        p.frames.retry(Instant::now())
                    }
                    Ok(FrameStatus::SurfaceLost | FrameStatus::DeviceLost) => {
                        self.error = Some("surface lost during probe".into());
                        e.exit();
                    }
                    Err(err) => {
                        self.error = Some(err);
                        e.exit();
                    }
                }
            }
            WindowEvent::Moved(_) => p.frames.monitor_changed(),
            WindowEvent::CursorLeft { .. } | WindowEvent::CursorEntered { .. } => {
                p.frames
                    .cursor_boundary(matches!(event, WindowEvent::CursorLeft { .. }));
            }
            WindowEvent::Resized(size) => {
                #[cfg(feature = "devtools")]
                {
                    p.frames.trace.native_event = Some("resize");
                    p.frames.trace.native_at = Some(Instant::now());
                }
                p.frames.try_queue(Sample::Resize(
                    size.to_logical::<f32>(p.window.scale_factor()).into(),
                ));
            }
            WindowEvent::ScaleFactorChanged { .. } => {
                p.frames.monitor_changed();
                p.frames.invalidate_for("scale")
            }
            WindowEvent::CloseRequested => {
                self.error = Some("probe was closed before completion".into());
                e.exit();
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        if self.panes.len() != 2 || self.finished || self.error.is_some() {
            return;
        }
        let now = Instant::now();
        let mut deadline = self.started + Duration::from_secs(20);
        if now >= deadline {
            self.error = Some("two-window presentation timed out".into());
            e.exit();
            return;
        }
        let counts = self.counts();
        // Native composers can issue expose/configure events for both windows after mapping.
        // Start the isolated invalidation only after the presentation counts have settled.
        let settled = if !self.invalidated && counts.iter().all(|n| *n > 0) {
            let since = match self.settled {
                Some((old, since)) if old == counts => since,
                _ => now,
            };
            self.settled = Some((counts, since));
            let end = since + Duration::from_millis(250);
            if now < end {
                deadline = deadline.min(end);
            }
            now >= end
        } else {
            false
        };
        if settled {
            // One burst must produce one presentation on the first window only.
            let p = &mut self.panes[0];
            let scale = p.window.scale_factor();
            for x in 1..=480 {
                assert!(
                    p.frames
                        .try_queue(Sample::movement([f64::from(x), 30.], scale))
                );
            }
            self.invalidated = true;
            let frames = if self.latency.is_some() {
                SAMPLE_FRAMES as u32
            } else {
                1
            };
            self.quiet = Some((None, [counts[0] + frames, counts[1]]));
        } else if let Some((since, expected)) = self.quiet
            && counts[0] >= expected[0]
        {
            if counts != expected {
                self.error = Some(
                    format!("unexpected idle presentation: expected {expected:?}, saw {counts:?}")
                        .into(),
                );
                e.exit();
                return;
            }
            let since = since.unwrap_or(now);
            self.quiet = Some((Some(since), expected));
            let end = since + Duration::from_millis(350);
            if now >= end {
                self.finished = true;
                if let Some(latency) = self.latency {
                    let intervals = self.samples.windows(2).map(|pair| pair[1].0 - pair[0].0);
                    let draws = self.samples.iter().skip(1).map(|s| s.1);
                    println!(
                        "latency={} samples={} interval_ms(p50,p95)={:.3?} draw_ms(p50,p95)={:.3?}",
                        latency as u32,
                        SAMPLE_FRAMES - 1,
                        percentiles(intervals),
                        percentiles(draws)
                    );
                }
                println!("metric\tidle.submissions\t0\nmetric\twindows.producer_devices\t1");
                println!("metric\twindows.rust_heap_bytes\t{}", heap::live());
                if let Some(memory) = self
                    .device
                    .borrow()
                    .as_ref()
                    .and_then(|d| d.generate_allocator_report())
                {
                    println!(
                        "metric\twindows.gpu_allocated_bytes\t{}",
                        memory.total_allocated_bytes
                    );
                }
                println!(
                    "windows=2 producer_devices=1 idle_submissions=0 presentations={counts:?}"
                );
                e.exit();
                return;
            }
            deadline = deadline.min(end);
        }
        for p in &mut self.panes {
            match p.frames.next(true, now) {
                Wake::Request => p.window.request_redraw(),
                Wake::At(at) => deadline = deadline.min(at),
                Wake::Wait => {}
            }
        }
        e.set_control_flow(ControlFlow::WaitUntil(deadline));
    }
}
const SAMPLE_FRAMES: usize = 121;

fn percentiles(samples: impl Iterator<Item = Duration>) -> [f64; 2] {
    let mut samples: Vec<_> = samples.collect();
    samples.sort_unstable();
    [50, 95].map(|p| samples[(samples.len() * p).div_ceil(100) - 1].as_secs_f64() * 1000.)
}

fn main() -> Result<(), RenderError> {
    let backend = std::env::args()
        .nth(1)
        .ok_or("pass the expected WGPU backend")?;
    #[cfg(feature = "devtools")]
    if std::env::args().nth(2).as_deref() == Some("--trace") {
        return trace::run(backend);
    }
    let mut probe = Probe {
        backend,
        latency: match std::env::args().nth(2).as_deref() {
            None => None,
            Some("1") => Some(FrameLatency::One),
            Some("2") => Some(FrameLatency::Two),
            _ => return Err("optional frame latency must be 1 or 2".into()),
        },
        samples: vec![],
        panes: vec![],
        started: Instant::now(),
        invalidated: false,
        settled: None,
        quiet: None,
        error: None,
        finished: false,
        device: Default::default(),
    };
    EventLoop::new()?.run_app(&mut probe)?;
    probe.error.map_or(Ok(()), Err)
}
