//! Synthetic logical drag samples enter the real scheduler. Submission ends
//! at the pre-present callback. Neither time is a physical display timestamp.
use super::*;
use silvan_schema::{
    PaintCommand, Rect,
    canvas::{Affine, CanvasGroup, ClipShape},
    profile::{Counter, RenderMetric as M},
};
use winit::dpi::PhysicalPosition;

const STEPS: u32 = 60;
const SETTLE: Duration = Duration::from_millis(250);

fn drawing(x: f32, layer: &Arc<[PaintCommand]>) -> DisplayList {
    let mut list = scene(Color([235, 240, 245, 255]));
    let mut commands = vec![];
    for offset in [0., 300.] {
        commands.push(PaintCommand::Group(
            CanvasGroup::Instance {
                transform: Affine::translate((offset, 0.)),
                bounds: Some(Rect::new(0., 0., 100., 100.)),
            },
            layer.clone(),
        ));
    }
    commands.push(PaintCommand::FillRect(
        Rect::new(x, 30., 10., 10.),
        Color([15, 100, 110, 255]),
    ));
    list.commands.push(PaintCommand::Group(
        CanvasGroup::Clip(ClipShape::Rect(Rect::new(0., 0., 180., 110.))),
        commands.into(),
    ));
    list
}

struct Trace {
    backend: String,
    layer: Arc<[PaintCommand]>,
    panes: Vec<Pane>,
    start: Instant,
    settled: Option<Instant>,
    sibling: u32,
    step: u32,
    queued: Option<(Instant, usize)>,
    destination: Option<winit::monitor::MonitorHandle>,
    moved: bool,
    rebuilt: bool,
    idle: Option<(Instant, [u32; 2])>,
}

impl Trace {
    fn ns(&self) -> u128 {
        self.start.elapsed().as_nanos()
    }
    fn counts(&self) -> [u32; 2] {
        [self.panes[0].presents, self.panes[1].presents]
    }
    fn rate(window: &Window) -> u32 {
        window
            .current_monitor()
            .and_then(|m| m.refresh_rate_millihertz())
            .unwrap_or(0)
    }
}
impl ApplicationHandler for Trace {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        if !self.panes.is_empty() {
            return;
        }
        let list = drawing(0., &self.layer);
        for i in 0..2 {
            let window = Arc::new(
                e.create_window(
                    Window::default_attributes()
                        .with_title("Silvan timing probe")
                        .with_inner_size(LogicalSize::new(180, 110))
                        .with_position(LogicalPosition::new(100 + i * 220, 90)),
                )
                .unwrap(),
            );
            let t = Instant::now();
            let gpu = if let Some(p) = self.panes.first() {
                p.gpu.shared_surface(window.clone(), &list).unwrap()
            } else {
                let gpu = SurfaceRenderer::new(window.clone(), &list).unwrap();
                assert_eq!(
                    format!("{:?}", gpu.adapter_info().backend).to_lowercase(),
                    self.backend
                );
                self.destination = window
                    .available_monitors()
                    .find(|m| Some(m) != window.current_monitor().as_ref());
                println!(
                    "setup {} {} {} {} {} {}",
                    t.elapsed().as_nanos(),
                    M::AdapterNs.read(),
                    M::DeviceNs.read(),
                    M::PipelineNs.read(),
                    window.scale_factor(),
                    Self::rate(&window)
                );
                gpu
            };
            let mut frames = FrameScheduler::default();
            frames.invalidate_for("open");
            self.panes.push(Pane {
                window,
                gpu,
                frames,
                presents: 0,
            });
        }
    }
    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        let Some(i) = self.panes.iter().position(|p| p.window.id() == id) else {
            return;
        };
        let dispatch = self.ns();
        let p = &mut self.panes[i];
        match event {
            WindowEvent::Moved(_) | WindowEvent::ScaleFactorChanged { .. } => {
                p.frames.monitor_changed();
                if i == 0
                    && self.step == STEPS
                    && !self.moved
                    && self.destination.is_some()
                    && p.window.current_monitor() == self.destination
                {
                    self.moved = true;
                    self.settled = None;
                    p.frames.invalidate_for("move");
                }
            }
            WindowEvent::Resized(_) => p.frames.invalidate_for("resize"),
            WindowEvent::RedrawRequested => {
                let now = Instant::now();
                p.frames.begin_frame(&p.window, now);
                let sample = p.frames.take_input();
                let visits = M::Commands.read();
                let compared = M::ComparedBytes.read();
                let written = Counter::InstanceBytes.read();
                if let Some(Sample::Move {
                    position, scale, ..
                }) = sample
                {
                    let x = (position[0] / scale) as f32;
                    assert_eq!(x, position_at(self.step));
                    p.gpu.set_scene(&drawing(x, &self.layer)).unwrap();
                }
                let prepared = self.start.elapsed().as_nanos();
                let mut submit = 0;
                let scale = p.window.scale_factor();
                let status = p
                    .gpu
                    .draw(p.window.inner_size().into(), scale as f32, || {
                        submit = self.start.elapsed().as_nanos();
                        p.window.pre_present_notify()
                    })
                    .unwrap();
                if !matches!(status, FrameStatus::Presented) {
                    assert!(matches!(status, FrameStatus::Retry | FrameStatus::Occluded));
                    if let Some(s) = sample {
                        assert!(p.frames.try_queue(s));
                    }
                    p.frames.retry(Instant::now());
                    return;
                }
                let presented = self.start.elapsed().as_nanos();
                p.presents += 1;
                if p.presents == 1 {
                    println!("first {i} {presented}");
                }
                if sample.is_some() {
                    let (arrival, allocations) = self.queued.take().unwrap();
                    println!(
                        "frame {} {} {dispatch} {prepared} {submit} {presented} {} {} {} {} {} {}",
                        self.step,
                        arrival.duration_since(self.start).as_nanos(),
                        heap::allocated() - allocations,
                        heap::live(),
                        heap::peak(),
                        M::Commands.read() - visits,
                        M::ComparedBytes.read() - compared,
                        Counter::InstanceBytes.read() - written
                    );
                    self.step += 1;
                } else {
                    self.settled = Some(Instant::now());
                    if self.rebuilt && i == 0 {
                        println!("recovered {presented}");
                    }
                }
            }
            _ => {}
        }
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        if e.exiting() {
            return;
        }
        let now = Instant::now();
        assert!(
            now.duration_since(self.start) < Duration::from_secs(20),
            "trace stalled at {}",
            self.step
        );
        let mut deadline = self.start + Duration::from_secs(20);
        if self.panes.len() == 2 && self.counts().iter().all(|&n| n > 0) {
            if let Some((start, counts)) = self.idle {
                assert_eq!(counts, self.counts(), "idle redraw");
                let end = start + Duration::from_millis(350);
                if now >= end {
                    assert_eq!(self.sibling, self.panes[1].presents);
                    println!(
                        "idle {} {} {}",
                        start.elapsed().as_nanos(),
                        heap::live(),
                        heap::peak()
                    );
                    e.exit();
                    return;
                }
                deadline = end;
            } else if let Some(t) = self.settled {
                if now < t + SETTLE {
                    deadline = t + SETTLE
                } else if self.step < STEPS && self.queued.is_none() {
                    if self.step == 0 {
                        self.sibling = self.panes[1].presents;
                    }
                    let p = &mut self.panes[0];
                    let scale = p.window.scale_factor();
                    let x = f64::from(position_at(self.step));
                    let n = if (20..40).contains(&self.step) {
                        480
                    } else {
                        1
                    };
                    self.queued = Some((Instant::now(), heap::allocated()));
                    for k in 1..=n {
                        let pos = x - 2. + 2. * f64::from(k) / f64::from(n);
                        assert!(
                            p.frames
                                .try_queue(Sample::movement([pos * scale, 30. * scale], scale))
                        );
                    }
                } else if self.step == STEPS {
                    let p = &mut self.panes[0];
                    if !self.moved {
                        if let Some(m) = &self.destination {
                            let pos = m.position();
                            self.settled = None;
                            println!("move {}", self.start.elapsed().as_nanos());
                            p.window
                                .set_outer_position(PhysicalPosition::new(pos.x + 80, pos.y + 80));
                        } else {
                            println!("single");
                            self.moved = true;
                            deadline = now;
                        }
                    } else if !self.rebuilt {
                        if let Some(target) = &self.destination {
                            assert_eq!(p.window.current_monitor().as_ref(), Some(target));
                        }
                        let t = Instant::now();
                        p.gpu = SurfaceRenderer::new(
                            p.window.clone(),
                            &drawing(position_at(STEPS - 1), &self.layer),
                        )
                        .unwrap();
                        println!(
                            "rebuild {} {} {} {}",
                            t.duration_since(self.start).as_nanos(),
                            t.elapsed().as_nanos(),
                            p.window.scale_factor(),
                            Self::rate(&p.window)
                        );
                        self.rebuilt = true;
                        self.settled = None;
                        p.frames.invalidate_for("device-recovery");
                    } else {
                        self.idle = Some((now, self.counts()));
                        deadline = now + Duration::from_millis(350);
                    }
                }
            }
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

fn position_at(step: u32) -> f32 {
    10. + 3. * (if step < 40 { step } else { 78 - step }) as f32
}
pub(super) fn run(backend: String) -> Result<(), RenderError> {
    let mut trace = Trace {
        backend,
        layer: (0..100)
            .map(|i| {
                PaintCommand::FillRect(
                    Rect::new((i % 10) as f32 * 10., (i / 10) as f32 * 10., 8., 8.),
                    Color([120, 160, 190, 255]),
                )
            })
            .collect(),
        panes: vec![],
        start: Instant::now(),
        settled: None,
        sibling: 0,
        step: 0,
        queued: None,
        destination: None,
        moved: false,
        rebuilt: false,
        idle: None,
    };
    EventLoop::new()?.run_app(&mut trace)?;
    assert!(trace.idle.is_some());
    Ok(())
}
