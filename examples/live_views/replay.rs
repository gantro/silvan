//! Native B5 driver. Every move waits for the destination's actual presentation.
//! The two viewport windows stay open. The third window never samples either ID.
use super::*;
use silvan::WindowHandle;
use silvan::dock::{
    Dock as Workspace, DockLayout, DockNode, DockOwner, DockWindowId, Panel, PanelId, WorkArea,
};
use std::{
    thread,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    Closing,
    First,
    Thumbnail,
    Reject,
    Restored,
    Create,
    Share,
    Detach,
    Clip,
    Reveal,
    Dock,
    Clear,
    Last,
    Remove,
    Survive,
}
use Step::*;

const SIZES: [[u32; 2]; 4] = [[640, 480], [960, 540], [1280, 720], [1920, 1080]];

struct Run {
    workspace: Workspace,
    returned: usize,
    registry: ExternalTextures,
    scene: Rc<RefCell<Scene>>,
    first: Viewport,
    second: Option<Viewport>,
    bad: Option<ExternalTextureId>,
    stale: Option<GpuSurface>,
    trace: Vec<[u32; 4]>,
    export: OffscreenRenderer,
    windows: Vec<WindowHandle<Step>>,
    start: Instant,
    warmup: usize,
    cycles: usize,
    index: usize,
    idle: u64,
    first_size: [u32; 2],
    ready_ns: Vec<u128>,
    composition_ns: Vec<Option<u128>>,
    rejected: usize,
    recoveries: usize,
    recovering: bool,
    reference: Vec<u8>,
    retired: usize,
    finished: bool,
}

fn check_pixels(pixels: &[u8], shifted: bool) {
    let pixel = |x: usize, y: usize| &pixels[(y * 640 + x) * 4..(y * 640 + x + 1) * 4];
    // Near plate, half-alpha base over paper, exact clip edge and UI crosshair.
    for center in [160, if shifted { 560 } else { 480 }] {
        assert_eq!(pixel(center, 120), [255; 4]);
        assert_eq!(pixel(center, 122), [255; 4]);
        assert_eq!(pixel(center + 2, 122)[0], 255);
        assert!(pixel(center + 2, 122)[1] < 170);
    }
    for x in [3, 316, 323, 636] {
        assert_eq!(pixel(x, 120), PAPER.0);
    }
    for x in [4, 315, 324, 635] {
        let c = pixel(x, 120);
        assert!(
            c[0] < 42 && (78..=88).contains(&c[1]) && (124..=132).contains(&c[2]) && c[3] == 255,
            "{c:?}"
        );
    }
    if shifted {
        assert_eq!(pixel(480, 120), pixel(324, 120));
    }
}

impl Run {
    fn second(&self) -> &Viewport {
        self.second.as_ref().unwrap()
    }
    fn next(&self, step: Step) {
        // Thumbnails are secondary consumers. Only the workspace owns the
        // detail camera and determines the destination of its live updates.
        let detached = match step {
            Clip | Reveal | Dock => match self.workspace.owner(PanelId(2)).unwrap() {
                DockOwner::Floating(DockWindowId(1)) => true,
                DockOwner::Group(_) => false,
                _ => panic!("detail camera has no live owner"),
            },
            _ => matches!(step, Thumbnail | Share | Clear),
        };
        assert!(self.windows[usize::from(detached)].send(step));
    }

    fn prepare(&mut self, step: Step) -> silvan::Result<DisplayList> {
        let mut canvas = Canvas::new();
        match step {
            Closing => {
                let window = self.windows[3].clone();
                let owner = self.registry.clone();
                let current = Rc::new(std::cell::Cell::new(None));
                let id = current.clone();
                let closing = self.registry.register(TextureAlpha::Straight, move |_, _| {
                    assert!(window.close());
                    assert!(owner.unregister(id.get().unwrap()));
                    Err("window closed during registration".into())
                });
                current.set(Some(closing));
                self.bad = Some(closing);
                canvas.texture(Rect::new(0., 0., 32., 32.), closing);
            }
            First | Restored | Detach | Remove => return Ok(drawing(&self.first, None)),
            Thumbnail => {
                canvas.texture(Rect::new(0., 0., 160., 120.), self.first.handle.id());
            }
            Reject => {
                let bad = self
                    .registry
                    .register(TextureAlpha::Straight, |_, _| Err("bad factory".into()));
                self.bad = Some(bad);
                canvas.texture(Rect::new(0., 0., 32., 32.), bad);
                let list = canvas.display_list(PAPER);
                self.export.sync_textures(&self.registry)?;
                assert_eq!(
                    self.export.texture_status(bad),
                    TextureStatus::Rejected("bad factory".into())
                );
                assert!(self.export.set_scene(&list).is_err());
                assert_eq!(self.export.render(320, 240, 1.)?, self.reference);
                return Ok(list);
            }
            Create | Survive => {
                self.start = Instant::now();
                self.workspace.reopen(PanelId(2)).unwrap();
                let view = Viewport::new(&mut self.registry, self.scene.clone(), 4);
                view.handle.resize([320, 240])?;
                assert_eq!(
                    self.export.texture_status(view.handle.id()),
                    TextureStatus::Pending
                );
                if let Some(old) = self.stale.take() {
                    assert_ne!(view.handle.id(), old.id());
                    assert!(old.try_invalidate().is_err());
                    assert!(!self.registry.unregister(old.id()));
                }
                self.second = Some(view);
                return Ok(drawing(&self.first, self.second.as_ref()));
            }
            Share | Reveal => panel(&mut canvas, self.second().handle.id(), 0., step == Reveal),
            Clip => {
                canvas.clipped(ClipShape::Rect(Rect::new(0., 0., 1., 1.)), |c| {
                    c.texture(Rect::new(4., 0., 320., 240.), self.second().handle.id());
                });
            }
            Dock => return Ok(drawing(&self.first, self.second.as_ref())),
            Last => unreachable!("worker wake only"),
            Clear => {}
        }
        Ok(canvas.display_list(PAPER))
    }

    fn export_both(&mut self, revision: u32, size: [u32; 2]) -> silvan::Result<Vec<u8>> {
        self.export.sync_textures(&self.registry)?;
        assert_eq!(
            self.export.texture_status(self.second().handle.id()),
            TextureStatus::Ready
        );
        self.export
            .set_scene(&drawing(&self.first, self.second.as_ref()))?;
        let pixels = self.export.render(640, 240, 1.)?;
        check_pixels(&pixels, revision != 0);
        let frame = self.second().take();
        assert_eq!((frame.size, frame.revision), (size, revision));
        frame.check()?;
        Ok(pixels)
    }

    fn presented(&mut self, step: Step) -> silvan::Result<()> {
        match step {
            Closing => panic!("closed window presented"),
            First => {
                assert!(!self.windows[3].is_open());
                assert!(!self.windows[3].send(First));
                let info = self.windows[0].last_presentation().unwrap();
                let gpu = self.export.adapter_info();
                assert_eq!(
                    (gpu.backend, &gpu.name),
                    (info.adapter.backend, &info.adapter.name)
                );
                println!(
                    "adapter\t{:?}\t{} {} {}",
                    gpu.backend, gpu.name, gpu.driver, gpu.driver_info
                );
                println!(
                    "window\t[{}, {}, {}]",
                    info.physical_size[0], info.physical_size[1], info.scale
                );
                let frame = self.first.take();
                self.first_size = frame.size;
                frame.check()?;
                self.next(Thumbnail);
            }
            Thumbnail => {
                let small = self.first.take();
                assert_ne!(small.size, self.first_size);
                small.check()?;
                self.next(Reject);
            }
            Reject => panic!("failed factory was presented"),
            Restored => {
                // Returning to the first size must reuse the still-visible original.
                assert!(self.first.draws.lock().unwrap().is_empty());
                self.idle = self.windows[2].last_presentation().unwrap().frames;
                self.next(Create);
            }
            Create | Survive => {
                let at = self.windows[0].last_presentation().unwrap().at;
                if step == Create && self.index >= self.warmup {
                    self.ready_ns.push(at.duration_since(self.start).as_nanos());
                }
                let frame = self.second().take();
                assert_eq!((frame.size, frame.revision), ([320, 240], 0));
                frame.check()?;
                let pixels = self.export_both(0, [320, 240])?;
                assert_eq!(*self.first.factories.borrow(), [0, 1]);
                assert_eq!(*self.second().factories.borrow(), [1, 0]);
                assert_eq!(self.scene.borrow().build_ns.len(), 2);
                if step == Survive {
                    // Device recovery deliberately schedules all surfaces.
                    let frames = self.windows[2].last_presentation().unwrap().frames;
                    println!("idle_frames\t{}", frames - self.idle);
                    assert_eq!(frames, self.idle);
                    self.reference = pixels;
                    self.recovering = true;
                    assert!(self.windows[0].recreate_device());
                } else {
                    self.next(Share);
                }
            }
            Share => {
                assert!(self.second().draws.lock().unwrap().is_empty());
                let destination = self.windows[1].placement().unwrap();
                let area = destination.monitor.unwrap_or(WorkArea {
                    monitor: 0,
                    bounds: Rect::new(0., 0., 320., 240.),
                    scale: destination.scale,
                });
                let ticket = self
                    .workspace
                    .prepare_detach(
                        PanelId(2),
                        DockWindowId(1),
                        area.monitor,
                        Rect::new(
                            area.bounds.x,
                            area.bounds.y,
                            destination.size[0],
                            destination.size[1],
                        ),
                        &[area],
                    )
                    .unwrap();
                self.workspace.commit_detach(ticket).unwrap();
                let saved = self.workspace.snapshot();
                assert!(!self.workspace.restore(&saved, &[area]).unwrap());
                assert_eq!(self.workspace.snapshot(), saved);
                self.next(Detach);
            }
            Detach => self.next(Clip),
            Clip => {
                let s = self.second();
                let (camera, handle) = (s.camera.clone(), s.handle.clone());
                // Joining here deliberately queues the entire burst before a draw.
                thread::spawn(move || {
                    for n in 1..=480 {
                        camera.store(n, Ordering::Release);
                        handle.try_invalidate().unwrap();
                    }
                })
                .join()
                .unwrap();
                let hidden = self.prepare(Clip)?;
                self.export.set_scene(&hidden)?;
                self.export.render(320, 240, 1.)?;
                assert!(self.second().draws.lock().unwrap().is_empty());
                self.second().handle.resize([u32::MAX, 240])?;
                self.next(Reveal);
            }
            Reveal => {
                let size = SIZES[self.index % SIZES.len()];
                let frame = self.second().take();
                assert_eq!((frame.size, frame.revision), (size, 480));
                self.trace.push([
                    self.index as u32,
                    frame.size[0],
                    frame.size[1],
                    frame.revision,
                ]);
                frame.check()?;
                self.export_both(480, size)?;
                if self.index >= self.warmup {
                    self.composition_ns
                        .push(self.export.last_frame.gpu_time.map(|t| t.as_nanos()));
                }
                assert_eq!(self.workspace.redock(DockWindowId(1)).unwrap(), PanelId(2));
                self.returned += 1;
                self.next(Dock);
            }
            Dock => {
                assert!(self.second().draws.lock().unwrap().is_empty());
                self.next(Clear);
            }
            Clear => {
                // Retire immediately after another submission, before waiting on it.
                self.next(Last);
            }
            Last => {
                let handle = self.second().handle.clone();
                self.export.set_scene(&drawing(&self.first, None))?;
                assert!(self.registry.unregister(handle.id()));
                assert!(!self.registry.unregister(handle.id()));
                assert!(handle.try_invalidate().is_err());
                self.export.collect_retired_textures();
                assert_eq!(
                    self.export.texture_status(handle.id()),
                    TextureStatus::Retired
                );
                self.second().take().check()?;
                self.stale = Some(handle);
                self.next(Remove);
            }
            Remove => {
                self.workspace.close(PanelId(2)).unwrap();
                let view = self.second.take().unwrap();
                assert!(view.draws.lock().unwrap().is_empty());
                assert!(view.resources.upgrade().is_none());
                assert_eq!(*view.factories.borrow(), [1, 0]);
                assert_eq!(*self.first.factories.borrow(), [0, 1]);
                assert!(self.first.draws.lock().unwrap().is_empty());
                assert_eq!(
                    self.idle,
                    self.windows[2].last_presentation().unwrap().frames
                );
                self.retired += 1;
                self.index += 1;
                self.next(if self.index == self.warmup + self.cycles {
                    Survive
                } else {
                    Create
                });
            }
        }
        Ok(())
    }

    fn recovered(&mut self) -> silvan::Result<()> {
        self.recoveries += 1;
        let a = self.first.take();
        assert_eq!(a.size, self.first_size);
        a.check()?;
        let b = self.second().take();
        assert_eq!(b.size, [320, 240]);
        b.check()?;
        self.export = OffscreenRenderer::profiled_with_textures(
            &drawing(&self.first, self.second.as_ref()),
            &self.registry,
        )?;
        let pixels = self.export_both(0, [320, 240])?;
        self.first.take().check()?;
        assert_eq!(pixels, self.reference);
        let count = 2 + 2 * self.recoveries;
        assert_eq!(self.scene.borrow().build_ns.len(), count);
        for v in [&self.first, self.second()] {
            let mut generations = v.factories.borrow().clone();
            generations.sort_unstable();
            assert_eq!(generations, (0..count).collect::<Vec<_>>());
            assert_eq!(v.resources.strong_count(), 3);
        }
        if self.recoveries < 5 {
            assert!(self.windows[0].recreate_device());
        } else {
            self.recovering = false;
            self.finished = true;
            assert_eq!(self.returned, self.warmup + self.cycles);
            println!(
                "docking\t[{}, {}]",
                self.returned,
                self.workspace.layout().floating.len()
            );
            assert_eq!(self.retired, self.cycles + self.warmup);
            assert_eq!(self.rejected, self.retired);
            println!("trace\t{:?}", self.trace);
            println!("ready_ns\t{:?}", self.ready_ns);
            println!("pipeline_ns\t{:?}", self.scene.borrow().build_ns);
            println!(
                "composition_ns\t{:?}",
                self.composition_ns
                    .iter()
                    .map(|v| v.unwrap_or_default())
                    .collect::<Vec<_>>()
            );
            println!(
                "checks\t[{}, {}, {}, {}, {}]",
                self.retired,
                self.rejected,
                self.recoveries,
                self.first.factories.borrow().len(),
                self.second().factories.borrow().len(),
            );
            for window in &self.windows {
                window.close();
            }
        }
        Ok(())
    }
}

pub fn run(warmup: usize, cycles: usize) -> silvan::Result<()> {
    let mut registry = ExternalTextures::new();
    let scene = Rc::new(RefCell::new(Scene::default()));
    let first = Viewport::new(&mut registry, scene.clone(), 4);
    let mut export = OffscreenRenderer::profiled_with_textures(&drawing(&first, None), &registry)?;
    let reference = export.render(320, 240, 1.)?;
    first.take().check()?;
    let mut windows = app()?.windows::<Step>()?;
    windows.set_external_textures(registry.clone());
    let workspace = Workspace::new(
        vec![
            Panel::new(PanelId(1), "Assembly", [100., 80.]),
            Panel::new(PanelId(2), "Detail", [100., 80.]),
        ],
        DockLayout::new(vec![DockNode::tabs([PanelId(1), PanelId(2)])]),
    )
    .unwrap();
    workspace.close(PanelId(2)).unwrap();
    let state = Rc::new(RefCell::new(Run {
        workspace,
        returned: 0,
        registry,
        scene,
        first,
        export,
        second: None,
        bad: None,
        stale: None,
        trace: vec![],
        windows: vec![],
        start: Instant::now(),
        warmup,
        cycles,
        index: 0,
        idle: 0,
        first_size: [0; 2],
        ready_ns: vec![],
        composition_ns: vec![],
        rejected: 0,
        recoveries: 0,
        recovering: false,
        reference,
        retired: 0,
        finished: false,
    }));
    let windows_to_open = [
        ("Assembly", 640),
        ("Detail", 320),
        ("Idle", 160),
        ("Closing", 160),
    ];
    for (i, (title, width)) in windows_to_open.into_iter().enumerate() {
        let shared = state.clone();
        let mut pending = None;
        let handle = windows.open(
            |a| a.title(title).size(width, 240),
            || html! {<main/>},
            move |event, _, _| {
                let mut r = shared.borrow_mut();
                match event {
                    InputWindowEvent::Message(step) => {
                        assert!(pending.replace(step).is_none());
                        if step == Last {
                            let handle = r.second().handle.clone();
                            thread::spawn(move || handle.try_invalidate().unwrap())
                                .join()
                                .unwrap();
                            return Ok(WindowAction::Keep);
                        }
                        return Ok(WindowAction::Replace(r.prepare(step)?));
                    }
                    InputWindowEvent::Presented => {
                        if let Some(step) = pending.take() {
                            r.presented(step)?;
                        } else if i == 0
                            && r.recovering
                            && !r.first.draws.lock().unwrap().is_empty()
                        {
                            r.recovered()?;
                        }
                    }
                    InputWindowEvent::TextureRejected(error) => {
                        if pending == Some(Closing) {
                            assert_eq!(r.bad.take(), Some(error.id));
                            assert_eq!(error.status, TextureStatus::Retired);
                            r.next(First);
                            return Ok(WindowAction::Keep);
                        }
                        assert_eq!(pending.take(), Some(Reject));
                        assert_eq!(r.bad.take(), Some(error.id));
                        assert_eq!(error.status, TextureStatus::Rejected("bad factory".into()));
                        assert!(r.registry.unregister(error.id));
                        r.next(Restored);
                    }
                    InputWindowEvent::SurfaceRejected(error) => {
                        assert_eq!(pending, Some(Reveal));
                        assert_eq!(error.id, r.second().handle.id());
                        assert_eq!(error.size, [u32::MAX, 240]);
                        assert!(r.second().draws.lock().unwrap().is_empty());
                        r.rejected += 1;
                        r.second().handle.resize(SIZES[r.index % SIZES.len()])?;
                    }
                    _ => {}
                }
                Ok(WindowAction::Keep)
            },
        )?;
        state.borrow_mut().windows.push(handle);
    }
    let handles = state.borrow().windows.clone();
    thread::spawn(move || {
        let deadline = Instant::now() + Duration::from_secs(30);
        while let Some(i) = handles.iter().position(|h| h.last_presentation().is_none()) {
            if handles.iter().any(|h| !h.is_open()) {
                return;
            }
            if Instant::now() >= deadline {
                eprintln!(
                    "Timed out waiting for the first presentation of '{}'. Check for overlapping or occluded windows.",
                    windows_to_open[i].0
                );
                for window in &handles {
                    window.close();
                }
                return;
            }
            thread::sleep(Duration::from_millis(5));
        }
        thread::sleep(Duration::from_millis(200));
        handles[3].send(Closing);
    });
    windows.run()?;
    assert!(state.borrow().finished);
    Ok(())
}
