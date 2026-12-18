//! A persistent host opens and retires two documents per cycle. Taking
//! measurements on the host keeps the warmed device and window set constant.
use super::*;
use silvan::WindowOpener;
use snapshot::Snapshot;
use std::{path::PathBuf, sync::Weak};

// AppKit centers new windows by default. Keep part of each measured window
// visible so closing a document need not expose a fully covered surface.
fn place(app: App<'_>, x: f32, y: f32) -> App<'_> {
    if cfg!(target_os = "macos") {
        app.position(x, y)
    } else {
        app
    }
}

// AppKit can transfer key-window status after the first presentation or
// after the last document has closed. A clean GPU queue doesn't guarantee
// delivery of those events. Keep the UI loop running until the observed
// window has been quiet, before touching the model or starting idle checks.
pub(super) fn activation_settled(
    receiver: &WindowHandle<Message>,
    observed: &WindowHandle<Message>,
    start: Instant,
    retry: Message,
) -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    const QUIET_MS: u64 = 200;
    let frame = observed.last_presentation().unwrap();
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "window did not settle after activation: {:?}",
        frame.redraw
    );
    if start.max(frame.at).elapsed() < Duration::from_millis(QUIET_MS) {
        delay(receiver, retry, QUIET_MS);
        return false;
    }
    true
}

struct Session {
    opener: WindowOpener<'static, Message>,
    registry: ExternalTextures,
    peer: Option<WindowHandle<Message>>,
    active: Option<WindowHandle<Message>>,
    live: Weak<()>,
    cycle: usize,
    cycles: usize,
    start: Instant,
    duration: Duration,
    path: PathBuf,
    counts: Option<Vec<usize>>,
    first: bool,
    closing: Option<Instant>,
    waiting_for_frame: bool,
    idle: bool,
    finished: Rc<Cell<bool>>,
}

impl Session {
    fn trace(&self, phase: &str, h: &WindowHandle<Message>) {
        let p = h.last_presentation().unwrap();
        let frame = matches!(phase, "present" | "idle-present");
        let state = if frame { p.redraw } else { h.redraw_state() };
        let us = |at: Instant| at.saturating_duration_since(self.start).as_micros();
        println!(
            "redraw\t{}\t{phase}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            self.cycle,
            us(Instant::now()),
            p.frames,
            us(p.draw_started),
            us(p.at),
            state
                .first_cause
                .unwrap_or(if frame { "native-paint" } else { "-" }),
            state.last_cause.unwrap_or("-"),
            state.invalidated_at.map_or(0, us),
            state.requested_at.map_or(0, us),
            state.native_event.unwrap_or("-"),
            state.native_at.map_or(0, us),
        );
    }
    fn open_peer(&mut self, owner: &WindowHandle<Message>) -> silvan::Result<()> {
        self.closing = None;
        self.cycle += 1;
        let peer = Sheet::new(false, &[1000]);
        let view = peer_view(&peer);
        let parent = owner.clone();
        let mut ready = false;
        self.opener.request_open(
            owner,
            |a| {
                place(a, 12., 300.)
                    .title("Silvan   /   Assembly B")
                    .size(1080, 660)
            },
            || view,
            move |event, v, _| {
                match event {
                    InputWindowEvent::Presented if !ready => {
                        ready = true;
                        assert!(parent.send(Message::OpenA));
                    }
                    InputWindowEvent::Message(Message::UsePeer(next)) => {
                        let g = &peer.grid;
                        assert_eq!(g.history_depth(), (0, 0));
                        assert_eq!(g.revision(), 0);
                        assert!(g.apply(WIDTH, 12.)?);
                        assert!(g.undo());
                        v.refresh()?;
                        assert_eq!(g.value(1000, WIDTH), Some(10.));
                        assert!(next.send(Message::Finish));
                        return Ok(WindowAction::Close);
                    }
                    _ => {}
                }
                Ok(WindowAction::Keep)
            },
            Message::Peer,
        )?;
        Ok(())
    }

    fn open_active(&mut self, owner: &WindowHandle<Message>) -> silvan::Result<()> {
        let groups = if self.cycle.is_multiple_of(10) {
            1000
        } else {
            100
        };
        let base = Snapshot::new(groups);
        let s = Studio::new(base.sheet(&[1000]), &mut self.registry);
        self.live = s.boxes.live.clone();
        let commands = s.commands();
        let root = s.root(&commands);
        let mut trial = scenario::Scenario::new(
            self.cycle,
            base,
            owner.clone(),
            self.peer.clone().unwrap(),
            self.path.clone(),
        );
        let opener = self.opener.clone();
        let mut inspector = Inspector::default();
        let mut registry = self.registry.clone();
        self.opener.request_open(
            owner,
            |a| place(a, 140., 40.).size(1500, 920),
            || root,
            move |event, v, h| {
                match event {
                    InputWindowEvent::Opened => {
                        s.host.replace(Some(h.clone()));
                        s.bind(v, commands.clone())?;
                        return Ok(WindowAction::Refresh);
                    }
                    InputWindowEvent::Message(Message::Float) => {
                        inspector.detach(&opener, &s, v, h, true)?
                    }
                    InputWindowEvent::Message(Message::Created(result)) => {
                        inspector.created(result)?;
                        return Ok(WindowAction::Refresh);
                    }
                    InputWindowEvent::Message(Message::Redock) => inspector.redock(&s, v, true)?,
                    _ => {}
                }
                trial.event(event, &s, v, h, &mut registry, &inspector)
            },
            Message::Active,
        )?;
        Ok(())
    }

    fn check(
        &mut self,
        v: &InputView<'_>,
        h: &WindowHandle<Message>,
    ) -> silvan::Result<WindowAction> {
        assert!(!self.peer.take().unwrap().send(Message::Save));
        assert!(!self.active.take().unwrap().send(Message::Save));
        assert!(self.live.upgrade().is_none());
        let r = self.opener.resources();
        let gpu = h
            .drained_device()
            .ok_or("Lost host surface during GPU drain")?;
        let (effects, handlers) = v.document.binding_counts();
        let rows = v
            .document
            .subtree(v.root)
            .iter()
            .filter(|&&id| {
                v.document
                    .node(id)
                    .unwrap()
                    .attribute("data-explorer-key")
                    .is_some()
            })
            .count();
        let counts = vec![
            r.native_windows,
            r.documents,
            r.render_targets,
            r.accessibility_adapters,
            r.captures,
            r.pickers,
            rows,
            effects,
            handlers,
            v.document.subscription_count(),
            gpu.producer_bindings,
            gpu.producer_targets,
        ];
        assert_eq!(&counts[..6], &[1, 1, 1, 1, 0, 0]);
        assert_eq!(&counts[10..], &[0, 0]);
        assert_eq!(self.counts.get_or_insert_with(|| counts.clone()), &counts);
        let checkpoint = self.cycle.is_multiple_of(50) || self.cycle == self.cycles;
        if checkpoint {
            println!(
                "checkpoint\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}",
                self.cycle,
                counts,
                heap::live(),
                heap::peak(),
                heap::allocated(),
                gpu.allocated_bytes.map_or(-1, |n| n as i64),
                gpu.glyph_bytes,
                self.start.elapsed().as_millis()
            );
        }
        let next = self
            .duration
            .mul_f64(self.cycle as f64 / self.cycles as f64);
        let wait = next.saturating_sub(self.start.elapsed());
        let frames = h.last_presentation().unwrap().frames;
        self.trace("idle-begin", h);
        self.idle = true;
        // Give the parent time to take a native snapshot before the next
        // open or process teardown. This time is included in the idle check.
        let minimum = if checkpoint { 50 } else { 1 };
        delay(
            h,
            Message::Continue(frames),
            (wait.as_millis() as u64 + 1).max(minimum),
        );
        Ok(WindowAction::Keep)
    }
    fn event(
        &mut self,
        e: InputWindowEvent<Message>,
        v: &mut InputView<'_>,
        h: &WindowHandle<Message>,
    ) -> silvan::Result<WindowAction> {
        if !self.first && matches!(e, InputWindowEvent::Presented) {
            self.trace(if self.idle { "idle-present" } else { "present" }, h);
        }
        if matches!(
            e,
            InputWindowEvent::Message(Message::Draining | Message::Finish)
        ) {
            let start = *self.closing.get_or_insert_with(Instant::now);
            if !activation_settled(h, h, start, Message::Draining) {
                return Ok(WindowAction::Keep);
            }
        }
        match e {
            InputWindowEvent::Presented if self.first => {
                self.first = false;
                let p = h.last_presentation().unwrap();
                println!(
                    "host\t{}\t{}\t{:?}\t{}",
                    p.adapter.name, p.adapter.driver, p.adapter.backend, p.scale
                );
                self.trace("present", h);
                self.open_peer(h)?;
            }
            InputWindowEvent::Message(Message::Peer(result)) => {
                self.peer = Some(result?.ok_or("Missing peer")?)
            }
            InputWindowEvent::Message(Message::Active(result)) => {
                self.active = Some(result?.ok_or("Missing workbench")?)
            }
            InputWindowEvent::Message(Message::OpenA) => self.open_active(h)?,
            InputWindowEvent::Message(Message::Draining | Message::Finish | Message::Check)
                if self.opener.resources().render_targets == 0
                    || h.redraw_state().first_cause.is_some() =>
            {
                // A GPU drain doesn't consume a native paint request. The host
                // may still owe a focus or exposure frame after a document
                // closes. Present it, then drain again before sampling idle.
                let state = h.redraw_state();
                let recovery = self.opener.resources().render_targets == 0 || state.device_recovery;
                self.trace(
                    if recovery {
                        "recovery-wait"
                    } else {
                        "redraw-wait"
                    },
                    h,
                );
                self.waiting_for_frame = true;
                return Ok(if state.first_cause.is_some() {
                    WindowAction::Keep
                } else {
                    WindowAction::Refresh
                });
            }
            InputWindowEvent::Presented if self.waiting_for_frame => {
                self.waiting_for_frame = false;
                assert!(h.send(Message::Draining));
            }
            InputWindowEvent::Message(Message::Draining | Message::Finish) => {
                assert!(h.drain_gpu() && h.send(Message::Check));
            }
            InputWindowEvent::Message(Message::Check) => return self.check(v, h),
            InputWindowEvent::Message(Message::Continue(frames)) => {
                self.trace("idle-end", h);
                self.idle = false;
                assert_eq!(
                    frames,
                    h.last_presentation().unwrap().frames,
                    "idle submission"
                );
                if self.cycle == self.cycles {
                    println!(
                        "completed\t{}\t{}",
                        self.cycle,
                        self.start.elapsed().as_millis()
                    );
                    self.finished.set(true);
                    return Ok(WindowAction::Close);
                }
                self.open_peer(h)?;
            }
            _ => {}
        }
        Ok(WindowAction::Keep)
    }
}
pub fn run(args: &[String]) -> silvan::Result<()> {
    let cycles = if args[0] == "--scenario" {
        2
    } else {
        args.get(2)
            .ok_or("Specify cycles")?
            .parse()
            .map_err(|_| "Invalid cycles")?
    };
    let seconds = args
        .get(3)
        .map_or("0", String::as_str)
        .parse()
        .map_err(|_| "Invalid duration")?;
    if !(1..=100_000).contains(&cycles) || seconds > 604800 {
        return Err("Invalid endurance parameters".into());
    }
    let dir = PathBuf::from(args.get(1).ok_or("Specify a fresh session directory")?);
    std::fs::create_dir(&dir).map_err(|e| e.to_string())?;
    let mut windows = desktop()?.windows::<Message>()?;
    let registry = ExternalTextures::new();
    windows.set_external_textures(registry.clone());
    let opener = windows.opener();
    let finished = Rc::new(Cell::new(false));
    let mut session = Session {
        opener: opener.clone(),
        registry,
        peer: None,
        active: None,
        live: Weak::new(),
        cycle: 0,
        cycles,
        start: Instant::now(),
        duration: Duration::from_secs(seconds),
        path: dir.join("assembly.svnmodel"),
        counts: None,
        first: true,
        closing: None,
        waiting_for_frame: false,
        idle: false,
        finished: finished.clone(),
    };
    let recent = Explorer::new(vec![
        TreeItem::new(1, "Assembly A"),
        TreeItem::new(2, "Assembly B"),
    ])?;
    let list = explorer("Recent assemblies", &recent);
    windows.open(
        |a| place(a, 12., 40.).title("Silvan   /   Session").size(320, 200),
        || html! {<main><h2>"Assembly endurance replay"</h2><div style="height:120px">child{list}</div></main>},
        move |e, v, h| session.event(e, v, h),
    )?;
    windows.run()?;
    assert!(finished.get());
    assert_eq!(opener.resources(), Default::default());
    Ok(())
}
