use super::*;
use silvan::{OpenResult, WindowOpener};
use std::{cell::Cell, time::Instant};

#[derive(Clone, Copy)]
pub enum Action {
    Split,
    Hide,
    Reopen,
    Reset,
    SaveLayout,
    Load,
    Float(PanelId),
    Return,
    Discard,
    Cancel,
    Save,
}
pub enum Message {
    Refresh,
    Action(Action),
    Created(OpenResult<Message>),
    Returned(DockWindowId),
    Close,
    Saved(SaveTicket),
}
struct Host {
    studio: Studio,
    opener: WindowOpener<'static, Message>,
    child: Option<(PanelId, DockWindowId, WindowHandle<Message>)>,
    returning: Rc<RefCell<Option<EditorTransfer>>>,
    opening: Option<(PanelId, DockWindowId)>,
    serial: u64,
    deferred: Option<Action>,
    closing: bool,
    saved: String,
    path: Option<String>,
    prompt: Option<[u64; 2]>,
    cycles: usize,
    initial_failure: bool,
    advance: bool,
    monitor_smoke: bool,
    await_move_from: Option<u64>,
    times: Rc<RefCell<Vec<u128>>>,
    finished: Rc<Cell<bool>>,
}
fn workspace_error(error: DockError) -> silvan::Error {
    error.to_string().into()
}
fn area(handle: &WindowHandle<Message>) -> WorkArea {
    handle
        .placement()
        .and_then(|w| w.monitor)
        .unwrap_or(WorkArea {
            monitor: 0,
            bounds: Rect::new(0., 0., W as f32, H as f32),
            scale: 1.,
        })
}
fn check(v: &InputView<'_>, p: PanelId, studio: &Studio) {
    let id = field(v, p);
    let edit = v.editor(id).unwrap();
    assert_eq!(edit.value(), studio.value(p));
    assert_eq!(
        (edit.anchor(), edit.caret()),
        (edit.value().len(), edit.value().len() - 1)
    );
    assert!(!edit.composing());
    assert!(v.captured().is_none());
    let docs = studio.docs.borrow();
    let camera = docs
        .view(camera(if p == A { PanelId(1) } else { PanelId(2) }))
        .unwrap();
    assert_eq!(camera.tool, if p == A { "Sketch" } else { "Measure" });
    assert_eq!(camera.zoom, if p == A { 1.1 } else { 1.2 });
}

impl Host {
    fn detach(
        &mut self,
        v: &mut InputView<'_>,
        owner: &WindowHandle<Message>,
        p: PanelId,
        restored: Option<DockWindowId>,
    ) -> silvan::Result<()> {
        if self.child.is_some() || self.opening.is_some() {
            self.studio
                .status
                .set("Dock the current inspector first.".into());
            return Ok(());
        }
        let dock = self.studio.dock.clone();
        v.prepare_transfer();
        let display = area(owner);
        let ticket = if let Some(window) = restored {
            dock.stage_floating(window)
        } else {
            self.serial += 1;
            let panel = dock.placement(p).ok_or("Missing inspector panel")?;
            let bounds = owner
                .placement()
                .ok_or("Missing workspace placement")?
                .floating_bounds(panel.content.unwrap_or(panel.tab), [320., 245.]);
            dock.prepare_detach(
                p,
                DockWindowId(self.serial),
                display.monitor,
                bounds,
                &[display],
            )
        }
        .map_err(workspace_error)?;
        let window = ticket.destination.window;
        v.refresh()?;
        let source = field(v, p);
        let auto = self.cycles > 0;
        let verify_position = self.monitor_smoke;
        if auto {
            v.focus_node(source)?;
            v.handle(InputEvent::Key {
                key: "End".into(),
                pressed: true,
                repeat: false,
                text: None,
                modifiers: Default::default(),
            })?;
            if !self.studio.docs.borrow().dirty(document(p)) {
                v.handle(InputEvent::Commit("*".into()))?;
            }
            v.handle(InputEvent::Key {
                key: "ArrowLeft".into(),
                pressed: true,
                repeat: false,
                text: None,
                modifiers: Modifiers {
                    shift: true,
                    ..Default::default()
                },
            })?;
            v.handle(InputEvent::Preedit("試".into(), None))?;
        }
        v.prepare_transfer();
        let bounds = ticket.destination.bounds;
        let ticket = RefCell::new(Some(ticket));
        let reject = self.initial_failure;
        let start = Instant::now();
        let opener = self
            .opener
            .clone()
            .with_floating_panel()
            .with_close_handler(|| Message::Action(Action::Return))
            .with_handoff(move |from, to| {
                let state = from
                    .editor_transfer(source)
                    .ok_or("source editor was retired")?;
                let target = field(to, p);
                to.restore_editor(target, &state)?;
                to.focus_node(target)?;
                if reject {
                    return Err("injected destination initialization failure".into());
                }
                dock.commit_detach(ticket.take().ok_or("ticket already consumed")?)
                    .map_err(workspace_error)?;
                Ok(())
            });
        let child = Studio {
            host: Default::default(),
            peer: Some(owner.clone()),
            ..self.studio.clone()
        };
        let panel = child.clone();
        let parent = owner.clone();
        let transfer = self.returning.clone();
        let times = self.times.clone();
        let last = auto && times.borrow().len() + 1 == self.cycles;
        let mut presented = false;
        opener.request_open(
            owner,
            move |a| {
                a.title("Silvan floating inspector")
                    .size(bounds.width.round() as u32, bounds.height.round() as u32)
                    .position(bounds.x, bounds.y)
            },
            move || panel.inspector(p, true),
            move |event, v, handle| {
                match event {
                    InputWindowEvent::Opened => *child.host.borrow_mut() = Some(handle.clone()),
                    InputWindowEvent::Presented if !presented => {
                        presented = true;
                        if verify_position {
                            let actual = handle.placement().unwrap();
                            let monitor = actual.monitor.unwrap();
                            let [x, y] = actual.origin.ok_or("Window origins unavailable")?;
                            println!("inspector\t{bounds:?}\t{actual:?}");
                            assert_eq!(monitor.monitor, display.monitor);
                            assert_eq!(actual.scale, display.scale);
                            assert!((actual.size[0] - bounds.width).abs() <= 1.);
                            assert!((actual.size[1] - bounds.height).abs() <= 1.);
                            // The decorated window can be shifted inward at a display edge.
                            assert!((x - bounds.x).abs() < 48. && (y - bounds.y).abs() < 80.);
                        }
                        if auto {
                            times.borrow_mut().push(start.elapsed().as_nanos());
                            check(v, p, &child);
                            assert_eq!(child.dock.owner(p), Some(DockOwner::Floating(window)));
                            if last {
                                parent.request_close()?;
                            } else {
                                handle.request_close()?;
                            }
                        }
                    }
                    InputWindowEvent::Message(Message::Action(Action::Return)) => {
                        let editor = v
                            .editor_transfer(field(v, p))
                            .ok_or("missing floating draft")?;
                        if child.dock.owner(p) != Some(DockOwner::Floating(window)) {
                            return Ok(WindowAction::Close);
                        }
                        *transfer.borrow_mut() = Some(editor);
                        // The parent processes the return only after this address retires.
                        parent
                            .try_send(Message::Returned(window))
                            .map_err(|_| "parent retired")?;
                        return Ok(WindowAction::Close);
                    }
                    _ => {}
                }
                Ok(WindowAction::Keep)
            },
            Message::Created,
        )?;
        self.opening = Some((p, window));
        Ok(())
    }
    fn revisions(&self) -> [u64; 2] {
        let docs = self.studio.docs.borrow();
        [A, B].map(|p| docs.revision(document(p)).unwrap())
    }
    fn quit(&mut self, v: &mut InputView<'_>) -> silvan::Result<WindowAction> {
        if self.opening.is_some() || self.child.is_some() {
            self.closing = true;
            if let Some((_, _, child)) = &self.child
                && child.is_open()
            {
                child.request_close()?;
            }
            return Ok(WindowAction::Keep);
        }
        if self.cycles > 0 {
            assert_eq!(self.times.borrow().len(), self.cycles);
            assert!(self.studio.dock.layout().floating.is_empty());
            self.finished.set(true);
            return Ok(WindowAction::Close);
        }
        self.closing = false;
        let docs = self.studio.docs.borrow();
        if [A, B].iter().any(|&p| docs.pending(document(p)).is_some()) {
            return Ok(WindowAction::Keep);
        }
        if [A, B].iter().any(|&p| docs.dirty(document(p))) {
            self.prompt = Some(self.revisions());
            v.show_modal(v.document.find_id(v.root, "close").unwrap())?;
            return Ok(WindowAction::Refresh);
        }
        Ok(WindowAction::Close)
    }

    fn action(
        &mut self,
        a: Action,
        v: &mut InputView<'_>,
        h: &WindowHandle<Message>,
    ) -> silvan::Result<WindowAction> {
        use Action::*;
        let d = self.studio.dock.clone();
        let status = self.studio.status.clone();
        let screen = area(h);
        if matches!(a, Load | Reset) && (self.child.is_some() || self.opening.is_some()) {
            self.deferred = Some(a);
            if let Some((_, _, child)) = &self.child
                && child.is_open()
            {
                child.request_close()?;
            }
            return Ok(WindowAction::Keep);
        }
        match a {
            Float(p) => self.detach(v, h, p, None)?,
            Return => {}
            Hide => {
                if d.owner(PanelId(10)) != Some(DockOwner::Closed) {
                    d.close(PanelId(10)).map_err(workspace_error)?;
                }
            }
            Reopen => {
                if d.owner(PanelId(10)) == Some(DockOwner::Closed) {
                    d.reopen(PanelId(10)).map_err(workspace_error)?;
                }
            }
            Split => {
                let layout = d.layout();
                if let Some(target) = layout.slot(PanelId(1))
                    && layout
                        .slot(PanelId(2))
                        .is_some_and(|s| s.group == target.group)
                {
                    d.split(PanelId(2), target.group, Axis::Vertical, 0.5)
                        .map_err(workspace_error)?;
                }
            }
            Reset => {
                d.reset();
                status.set("Default layout restored".into());
            }
            SaveLayout => {
                if let Some((_, id, child)) = &self.child
                    && let Some(place) = child.placement()
                {
                    let display = area(child);
                    let [x, y] = place.origin.unwrap_or([display.bounds.x, display.bounds.y]);
                    d.reposition(
                        *id,
                        display.monitor,
                        Rect::new(x, y, place.size[0], place.size[1]),
                        &[display],
                    )
                    .map_err(workspace_error)?;
                }
                self.saved = d.snapshot();
                if let Some(path) = &self.path
                    && let Err(err) = std::fs::write(path, &self.saved)
                {
                    status.set(format!("Cannot save layout. {err}"));
                    return Ok(WindowAction::Refresh);
                }
                status.set("Layout saved".into());
            }
            Load => {
                let source = if let Some(path) = &self.path {
                    match std::fs::read_to_string(path) {
                        Ok(text) => text,
                        Err(err) => {
                            d.reset();
                            status.set(format!("Using defaults. {err}"));
                            return Ok(WindowAction::Refresh);
                        }
                    }
                } else {
                    self.saved.clone()
                };
                let result = d.restore(&source, &[screen]);
                let layout = d.layout();
                let floats = layout.floating;
                if floats.len() > 1
                    || floats.iter().any(|f| !matches!(f.home.panel, A | B))
                    || layout.closed.iter().any(|s| s.panel != PanelId(10))
                {
                    d.reset();
                    status.set(
                        "Only layers can close and one inspector can float. Using defaults.".into(),
                    );
                } else {
                    status.set(match result {
                        Err(err) => format!("Using defaults. {err}"),
                        Ok(true) => "Repaired display bounds".into(),
                        Ok(false) => "Layout restored".into(),
                    });
                    if let Some(f) = floats.first() {
                        self.detach(v, h, f.home.panel, Some(f.window))?;
                    }
                }
            }
            Cancel => {
                self.prompt = None;
                v.close_modal()?;
            }
            Discard | Save => {
                v.close_modal()?;
                if self.prompt.take() != Some(self.revisions()) {
                    return self.quit(v);
                }
                if matches!(a, Discard) {
                    return Ok(WindowAction::Close);
                }
                let mut docs = self.studio.docs.borrow_mut();
                for p in [A, B] {
                    if docs.dirty(document(p))
                        && let Some((ticket, _value)) = docs.save(document(p))
                    {
                        let handle = h.clone();
                        std::thread::spawn(move || handle.send(Message::Saved(ticket)));
                    }
                }
            }
        }
        Ok(WindowAction::Refresh)
    }

    fn event(
        &mut self,
        event: InputWindowEvent<Message>,
        v: &mut InputView<'_>,
        h: &WindowHandle<Message>,
    ) -> silvan::Result<WindowAction> {
        use InputWindowEvent::*;
        match event {
            Opened => {
                *self.studio.host.borrow_mut() = Some(h.clone());
                if self.cycles > 0 {
                    println!("native_scale\t{}", h.placement().unwrap().scale);
                    if self.monitor_smoke {
                        self.await_move_from = Some(area(h).monitor);
                        println!("Move the workspace to the other monitor.");
                    }
                }
                if self.path.is_some() && self.cycles == 0 {
                    h.send(native::Message::Action(Action::Load));
                }
            }
            Presented if self.advance => {
                if let Some(first) = self.await_move_from {
                    if area(h).monitor == first {
                        return Ok(WindowAction::Keep);
                    }
                    self.await_move_from = None;
                    println!("workspace\t{:?}", h.placement().unwrap());
                }
                self.advance = false;
                let index = self.times.borrow().len();
                let panel = if index.is_multiple_of(2) { A } else { B };
                return self.action(Action::Float(panel), v, h);
            }
            Message(native::Message::Created(result)) => {
                let (p, w) = self.opening.take().unwrap();
                match result {
                    Ok(Some(child)) => {
                        self.child = Some((p, w, child.clone()));
                        v.refresh()?;
                        assert!(
                            v.document
                                .find_id(v.root, &format!("draft{}", p.0))
                                .is_none()
                        );
                        if self.closing || self.deferred.is_some() {
                            child.request_close()?;
                        }
                    }
                    failure => {
                        if self.initial_failure {
                            assert!(failure.is_err());
                            check(v, p, &self.studio);
                            assert_eq!(v.focused(), Some(field(v, p)));
                            assert!(self.studio.dock.layout().floating.is_empty());
                            self.initial_failure = false;
                            self.advance = true;
                        } else if self.cycles > 0 {
                            return Err("unexpected detach failure".into());
                        }
                        self.studio
                            .status
                            .set("Inspector stayed docked. Destination unavailable.".into());
                        if self.closing {
                            return self.quit(v);
                        }
                        if let Some(a) = self.deferred.take() {
                            return self.action(a, v, h);
                        }
                    }
                }
                return Ok(WindowAction::Refresh);
            }
            Message(native::Message::Returned(window)) => {
                let Some((p, id, child)) = &self.child else {
                    return Ok(WindowAction::Keep);
                };
                if *id != window {
                    return Ok(WindowAction::Keep);
                }
                assert!(!child.is_open());
                let p = *p;
                self.child = None;
                self.studio.dock.redock(window).map_err(workspace_error)?;
                v.refresh()?;
                let draft = self
                    .returning
                    .borrow_mut()
                    .take()
                    .ok_or("missing returned draft")?;
                v.restore_editor(field(v, p), &draft)?;
                v.focus_node(field(v, p))?;
                if self.cycles > 0 {
                    check(v, p, &self.studio);
                    assert!(self.studio.dock.layout().floating.is_empty());
                    self.advance = true;
                }
                if self.closing {
                    return self.quit(v);
                }
                if let Some(a) = self.deferred.take() {
                    return self.action(a, v, h);
                }
                return Ok(WindowAction::Refresh);
            }
            Message(native::Message::Close) => return self.quit(v),
            Message(native::Message::Refresh) => return Ok(WindowAction::Refresh),
            Message(native::Message::Saved(ticket)) => {
                let result = self.studio.docs.borrow_mut().finish_save(ticket, true);
                self.studio.changed();
                if result == SaveOutcome::Saved {
                    return self.quit(v);
                }
                return Ok(WindowAction::Refresh);
            }
            Message(native::Message::Action(a)) => return self.action(a, v, h),
            _ => {}
        }
        Ok(WindowAction::Keep)
    }
}
pub fn run(cycles: usize, path: Option<String>) -> silvan::Result<()> {
    let mut windows = app()?.windows::<Message>()?;
    let studio = Studio::new();
    let root = studio.root();
    let times = Rc::new(RefCell::new(Vec::new()));
    let done = Rc::new(Cell::new(false));
    let mut host = Host {
        saved: studio.dock.snapshot(),
        studio,
        child: None,
        opener: windows.opener(),
        returning: Default::default(),
        opening: None,
        serial: 0,
        deferred: None,
        closing: false,
        prompt: None,
        path,
        cycles,
        initial_failure: cycles != 0,
        advance: cycles != 0,
        monitor_smoke: std::env::args().any(|a| a == "--monitor-smoke"),
        await_move_from: None,
        times: times.clone(),
        finished: done.clone(),
    };
    let handle = windows.open(|a| a, || root, move |event, v, h| host.event(event, v, h))?;
    windows.on_close_requested(&handle, || Message::Close)?;
    windows.run()?;
    if cycles > 0 {
        assert!(done.get());
        assert!(!handle.is_open());
        println!("native_ns\t{:?}", times.borrow());
        println!("native_checks\t[{},1,0]", times.borrow().len());
    }
    Ok(())
}
