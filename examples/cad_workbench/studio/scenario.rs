use super::*;
use panels::width;
use silvan::{
    Pointer,
    PointerPhase::{self, *},
    accesskit::Role,
    canvas::{Point, TextureAlpha, TextureStatus},
};
use snapshot::Snapshot;
use std::{path::PathBuf, sync::atomic::Ordering};
const A: DocumentId = DocumentId(1);
const PLAN: ViewId = ViewId(1);

pub(super) fn edit_before_rejection(
    g: &PropertyGrid,
    v: &mut InputView<'_>,
    value: f64,
) -> silvan::Result<()> {
    assert!(g.apply(WIDTH, value)?);
    v.refresh()?;
    v.focus_node(width(v))?;
    replace(v, "17 mm")?;
    check_after_rejection(g, v, value);
    Ok(())
}

pub(super) fn check_after_rejection(g: &PropertyGrid, v: &InputView<'_>, value: f64) {
    assert_eq!(g.selected(), [1000]);
    assert_eq!(g.value(1000, WIDTH), Some(value));
    assert_eq!(g.history_depth(), (1, 0));
    assert_eq!(g.revision(), 1);
    assert!(g.has_drafts());
    assert_eq!(v.editor(width(v)).unwrap().value(), "17 mm");
}

fn position(v: &InputView<'_>, id: NodeId, x: f64, y: f64) -> [f32; 2] {
    let p = v.layout.canvas_to_window(id).unwrap() * Point::new(x, y);
    [p.x as f32, p.y as f32]
}
fn pointer(v: &mut InputView<'_>, phase: PointerPhase, position: [f32; 2]) -> silvan::Result<()> {
    v.handle(InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position,
    })?;
    Ok(())
}
/// Exercise a whole physical pixel at the new scale through the current
/// canvas transform. Clear any previous hit so a missed event fails the check.
pub(super) fn resized_hit(s: &Studio, v: &mut InputView<'_>, scale: f64) -> silvan::Result<()> {
    let plan = find(v, "id", "plan");
    let point = position(v, plan, 4., 1.);
    let quantized = point.map(|x| ((f64::from(x) * scale).round() / scale) as f32);
    s.hover.set(None);
    pointer(v, Move, quantized)?;
    assert_eq!(s.hover.get(), Some(1000));
    Ok(())
}
fn activate(v: &mut InputView<'_>, command: &str, keyboard: bool) -> silvan::Result<()> {
    let id = find(v, "data-command", command);
    if keyboard {
        v.focus_node(id)?;
        press(v, "Enter", false)?;
    } else {
        let r = v.layout.visible_bounds(id).unwrap();
        let p = [r.x + r.width / 2., r.y + r.height / 2.];
        pointer(v, Down, p)?;
        pointer(v, Up, p)?;
    }
    Ok(())
}
fn selection(s: &Studio, keys: &[u64]) {
    assert_eq!(s.sheet.grid.selected(), keys);
    assert_eq!(*s.highlight.borrow(), keys);
}

#[test]
fn middle_drag_keeps_the_grabbed_plate_under_the_pointer() -> silvan::Result<()> {
    use silvan::{MouseButton::Middle, PointerAction, PointerInput};
    let mut registry = ExternalTextures::new();
    let s = Studio::new(Sheet::new(false, &[1000]), &mut registry);
    let commands = s.commands();
    let mut v = desktop()?.mount(|| s.root(&commands))?;
    s.bind(&mut v, commands)?;
    v.refresh()?;
    let id = find(&v, "id", "plan");
    for size in [[1920., 1080.], [1360., 800.]] {
        v.handle(InputEvent::Resize(size))?;
        s.action("Home");
        v.refresh()?;
        let [x, y] = position(&v, id, 4., 1.);
        assert_eq!(v.canvas_hit(id, [x, y]), Some(1000));
        for (action, dx, dy) in [
            (PointerAction::Down(Middle), 0., 0.),
            (PointerAction::Move, 33., 19.),
            (PointerAction::Up(Middle), 17., 24.),
        ] {
            let at = [x + dx, y + dy];
            v.handle_pointer(PointerInput {
                pointer: Pointer::Mouse,
                action,
                position: at,
                modifiers: Default::default(),
            })?;
            assert_eq!(v.canvas_hit(id, at), Some(1000));
        }
        selection(&s, &[1000]);
        assert!(v.captured().is_none());
    }
    Ok(())
}

fn exercise(s: &Studio, v: &mut InputView<'_>, keyboard: bool) -> silvan::Result<()> {
    let g = &s.sheet.grid;
    assert_eq!(g.len(), COUNT);
    let menu = find(v, "commandfor", "actions");
    v.focus_node(menu)?;
    press(v, "Enter", false)?;
    assert_eq!(v.active_popup(), v.document.find_id(v.root, "actions"));
    press(v, "Escape", false)?;
    assert!(v.active_popup().is_none());
    assert!(!v.commands().is_enabled(silvan::CommandId(10)));
    assert_eq!(s.layer.get().commands().len(), 10_000);
    let tree = find(v, "role", "tree");
    let r = v.layout.visible_bounds(tree).unwrap();
    let pos = [r.x + 60., r.y + 50.];
    for dy in [133.75, -133.75] {
        v.handle(InputEvent::Scroll {
            position: pos,
            delta: [0., dy],
        })?;
    }
    for key in ["2", "3", "4"] {
        activate(v, key, keyboard)?;
        selection(s, &[1000]);
    }
    let p = s.sheet.nav.pose.get();
    assert!(p.pan[0] > 0. && p.log_zoom > 0. && p.rotation[2] > 0.);
    activate(v, "1", keyboard)?;
    assert_eq!(s.sheet.nav.pose.get(), Default::default());
    let plan = find(v, "id", "plan");
    let edge = position(v, plan, 4., 0.5);
    pointer(v, Move, edge)?;
    assert_eq!(s.hover.get(), Some(1000));
    let (a, b) = (position(v, plan, 26., 1.), position(v, plan, 6., 6.));
    pointer(v, Down, a)?;
    pointer(v, Move, b)?;
    pointer(v, Up, b)?;
    selection(s, &[1000, 1001, 1002]);
    let part = position(v, plan, 44., 4.);
    pointer(v, Down, part)?;
    pointer(v, Up, part)?;
    selection(s, &[1004]);
    assert!(v.document.subtree(v.root).iter().any(|&node| {
        v.document
            .node(node)
            .unwrap()
            .attribute("data-explorer-key")
            == Some("1004")
    }));
    let filter = find(v, "id", "filter");
    v.focus_node(filter)?;
    replace(v, "Plate 100")?;
    assert_eq!(s.sheet.parts.filter(), "Plate 100");
    select(&s.sheet.parts, &THREE);
    v.refresh()?;
    selection(s, &THREE);
    let tree = v.accessibility_tree(1.);
    let names: Vec<_> = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::TreeItem && n.is_selected() == Some(true))
        .map(|(_, n)| n.label().unwrap())
        .collect();
    assert_eq!(names, ["Plate 1000", "Plate 1002", "Plate 1004"]);
    assert_eq!(g.state(WIDTH), PropertyValue::Mixed);
    let values = || THREE.map(|key| g.value(key, WIDTH).unwrap());
    let original = values();
    assert_eq!(original, [10., 10.2, 10.4]);
    let id = width(v);
    v.focus_node(id)?;
    replace(v, "1 mm + 2 deg")?;
    press(v, "Enter", false)?;
    assert!(g.field(WIDTH).unwrap().error().is_some());
    assert_eq!(values(), original);
    assert_eq!(g.history_depth(), (0, 0));
    replace(v, "1/2 in + 2 mm")?;
    press(v, "Enter", false)?;
    assert_eq!(values(), [14.7; 3]);
    press(v, "z", true)?;
    assert_eq!(values(), original);
    assert!(g.overrides().is_empty());
    press(v, "y", true)?;
    assert_eq!(values(), [14.7; 3]);
    assert_eq!(g.revision(), 3);
    assert!(v.commands().is_enabled(silvan::CommandId(10)));
    assert!(!v.commands().is_enabled(silvan::CommandId(11)));
    assert_eq!(g.history_depth(), (1, 0));
    assert_eq!(v.focused(), Some(id));
    let solid = find(v, "id", "solid");
    let (a, b) = (
        position(v, solid, 60., 360.),
        position(v, solid, 520., 360.),
    );
    pointer(v, Down, a)?;
    pointer(v, Move, b)?;
    assert!((s.handle.get() - 520.).abs() < 0.01);
    press(v, "Escape", false)?;
    assert_eq!(s.handle.get(), 60.);
    assert!(v.captured().is_none());
    selection(s, &THREE);
    v.focus_node(id)?;
    replace(v, "17 mm")?;
    g.set_page(2);
    v.refresh()?;
    assert!(v.document.node(id).is_none());
    g.set_page(1);
    v.refresh()?;
    v.focus_node(width(v))?;
    assert_eq!(v.editor(width(v)).unwrap().value(), "17 mm");
    activate(v, "7", keyboard)
}

#[derive(PartialEq)]
enum Stage {
    Ready,
    Settling(Instant),
    Floating,
    Reject,
    Repair,
    Recovery,
    Writing,
    Done,
}
pub struct Scenario {
    stage: Stage,
    pub cycle: usize,
    pub base: Snapshot,
    pub peer: WindowHandle<Message>,
    pub owner: WindowHandle<Message>,
    pub path: PathBuf,
    docs: Documents<Snapshot>,
    peer_start: u64,
    generation: usize,
    recovery: Option<Instant>,
    recovery_ns: u128,
    rejected: Option<silvan::canvas::ExternalTextureId>,
}
impl Scenario {
    pub fn new(
        cycle: usize,
        base: Snapshot,
        owner: WindowHandle<Message>,
        peer: WindowHandle<Message>,
        path: PathBuf,
    ) -> Self {
        let mut docs = Documents::default();
        assert!(docs.open(A, base.clone()) && docs.attach(PLAN, ViewState::new(A)));
        Self {
            cycle,
            base,
            owner,
            peer,
            path,
            docs,
            stage: Stage::Ready,
            peer_start: 0,
            generation: 0,
            recovery: None,
            recovery_ns: 0,
            rejected: None,
        }
    }
    fn draft(&self, s: &Studio, v: &InputView<'_>) {
        let id = width(v);
        assert_eq!(v.focused(), Some(id));
        assert_eq!(v.editor(id).unwrap().value(), "17 mm");
        assert_eq!(s.sheet.grid.revision(), 3);
        assert_eq!(s.sheet.grid.history_depth(), (1, 0));
        assert!(s.sheet.grid.has_drafts());
        selection(s, &THREE);
    }

    fn save(
        &mut self,
        s: &Studio,
        v: &mut InputView<'_>,
        h: &WindowHandle<Message>,
    ) -> silvan::Result<()> {
        let g = &s.sheet.grid;
        let old = self.base.capture(g);
        assert_eq!(old.revision, 3);
        assert_eq!(old.values.len(), 3);
        self.base.save(&self.path).map_err(|e| e.to_string())?;
        assert!(self.docs.edit(A, old.clone()));
        let (bad, write) = self.docs.save(A).unwrap();
        // A file cannot be used as a directory, even with admin privileges.
        assert!(write.save(&self.path.join("impossible")).is_err());
        assert_eq!(self.docs.finish_save(bad, false), SaveOutcome::Failed);
        assert!(self.docs.dirty(A));
        self.base.verify(&self.path)?;
        self.draft(s, v);
        let validation = g.request_validation(WIDTH)?;
        let (ticket, retry) = self.docs.save(A).unwrap();
        let sender = h.clone();
        let path = self.path.clone();
        let pause = if self.cycle == 1 { 500 } else { 5 };
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(pause));
            let success = retry.save(&path).is_ok();
            sender.send(Message::Written(ticket, success, validation));
        });
        press(v, "Escape", false)?;
        assert!(g.apply(2, 9.)?);
        assert!(self.docs.edit(A, self.base.capture(g)));
        assert_eq!(self.docs.close(PLAN), CloseDecision::Pending);
        v.refresh()?;
        self.stage = Stage::Writing;
        Ok(())
    }
    fn complete(
        &mut self,
        s: &Studio,
        v: &mut InputView<'_>,
        ticket: SaveTicket,
        success: bool,
        validation: ValidationRequest,
    ) -> silvan::Result<()> {
        assert!(success);
        let g = &s.sheet.grid;
        assert_eq!(
            g.finish_validation(validation, Ok(())),
            ValidationOutcome::Stale
        );
        assert_eq!(self.docs.finish_save(ticket, true), SaveOutcome::Stale);
        assert!(self.docs.dirty(A));
        let written = Snapshot::load(&self.path)?;
        assert_eq!(written.revision, 3);
        assert_eq!(written.values.len(), 3);
        assert!(written.values.values().all(|&n| n == 14.7));
        let CloseDecision::Prompt { revision, .. } = self.docs.close(PLAN) else {
            panic!("missing close prompt")
        };
        // Cancel the prompt and continue editing the same live view.
        assert!(self.docs.view(PLAN).is_some() && self.docs.dirty(A));
        assert_eq!(self.docs.revision(A), Some(revision));
        let (latest, value) = self.docs.save(A).unwrap();
        value.save(&self.path).map_err(|e| e.to_string())?;
        assert_eq!(self.docs.finish_save(latest, true), SaveOutcome::Saved);
        assert!(!self.docs.dirty(A));
        assert_eq!(self.docs.close(PLAN), CloseDecision::Closed);
        assert_eq!(self.docs.finish_save(ticket, true), SaveOutcome::Stale);
        assert_eq!(value.revision, 4);
        assert_eq!(value.values.len(), 6);
        assert_eq!(g.history_depth(), (2, 0));
        assert!(!g.has_drafts());
        value.verify(&self.path)?;
        assert_eq!(v.focused(), Some(width(v)));
        selection(s, &THREE);
        if self.cycle == 1 {
            snapshot::export(
                &Snapshot::load(&self.path)?,
                &self.path.with_extension("ppm"),
            )?;
        }
        self.stage = Stage::Done;
        println!(
            "cycle\t{}\t{}\t{:016x}\t4\twidth\t[2,0]\t{}\t{}",
            self.cycle,
            self.base.groups * 100,
            value.hash(),
            self.recovery_ns,
            if self.cycle.is_multiple_of(2) {
                "BA"
            } else {
                "AB"
            }
        );
        Ok(())
    }
    pub fn event(
        &mut self,
        e: InputWindowEvent<Message>,
        s: &Studio,
        v: &mut InputView<'_>,
        h: &WindowHandle<Message>,
        registry: &mut ExternalTextures,
        inspector: &Inspector,
    ) -> silvan::Result<WindowAction> {
        let keyboard = self.cycle.is_multiple_of(2);
        match e {
            InputWindowEvent::Presented
                if self.stage == Stage::Ready && cfg!(target_os = "macos") =>
            {
                // AppKit can deliver the previous key window's blur and paint
                // after the new window first presents. Let the event loop drain
                // before starting any edits or measuring peer isolation.
                self.stage = Stage::Settling(Instant::now());
                delay(h, Message::Settled, 200);
            }
            InputWindowEvent::Presented if self.stage == Stage::Ready => {
                return self.begin(s, v, keyboard);
            }
            InputWindowEvent::Message(Message::Settled) => {
                let Stage::Settling(start) = self.stage else {
                    panic!("unexpected workbench startup probe")
                };
                let peer = self.peer.last_presentation().unwrap();
                assert!(
                    start.elapsed() < Duration::from_secs(5),
                    "peer did not settle before editing: {:?}",
                    peer.redraw
                );
                if peer.at.elapsed() < Duration::from_millis(200) {
                    delay(h, Message::Settled, 200);
                } else {
                    return self.begin(s, v, keyboard);
                }
            }
            InputWindowEvent::Message(Message::Split) => {
                assert!(matches!(
                    s.dock.owner(ui::INSPECTOR),
                    Some(DockOwner::Floating(_))
                ));
                activate(v, "6", keyboard)?;
                assert_ne!(
                    s.dock.layout().slot(PanelId(3)).unwrap().group,
                    s.dock.layout().slot(PanelId(5)).unwrap().group
                );
                inspector.window.as_ref().unwrap().request_close()?;
                return Ok(WindowAction::Refresh);
            }
            InputWindowEvent::Message(Message::Redock) => {
                self.draft(s, v);
                let peer = self.peer.last_presentation().unwrap();
                assert_eq!(
                    self.peer_start, peer.frames,
                    "peer redrew during editing or docking: {:?}",
                    peer.redraw
                );
                let id =
                    registry.register(TextureAlpha::Straight, |_, _| Err("bad producer".into()));
                self.rejected = Some(id);
                s.image.set(Some(id));
                self.stage = Stage::Reject;
                return Ok(WindowAction::Refresh);
            }
            InputWindowEvent::TextureRejected(e) => {
                assert!(self.stage == Stage::Reject);
                assert_eq!(self.rejected.take(), Some(e.id));
                assert_eq!(e.status, TextureStatus::Rejected("bad producer".into()));
                repair_view(s, registry, e.id);
                assert_eq!(s.image.get(), Some(s.boxes.surface.id()));
                self.draft(s, v);
                self.stage = Stage::Repair;
                return Ok(WindowAction::Refresh);
            }
            InputWindowEvent::Presented if self.stage == Stage::Repair => {
                self.draft(s, v);
                if self.cycle == 1 || self.cycle.is_multiple_of(20) {
                    self.generation = s.boxes.builds.load(Ordering::Relaxed);
                    self.recovery = Some(Instant::now());
                    self.stage = Stage::Recovery;
                    assert!(h.recreate_device());
                } else {
                    self.save(s, v, h)?;
                    return Ok(WindowAction::Refresh);
                }
            }
            InputWindowEvent::Presented
                if self.stage == Stage::Recovery
                    && s.boxes.builds.load(Ordering::Relaxed) > self.generation =>
            {
                self.recovery_ns = self.recovery.take().unwrap().elapsed().as_nanos();
                self.draft(s, v);
                self.save(s, v, h)?;
                return Ok(WindowAction::Refresh);
            }
            InputWindowEvent::Message(Message::Written(ticket, ok, validation)) => {
                self.complete(s, v, ticket, ok, validation)?;
                if keyboard {
                    assert!(self.peer.send(Message::UsePeer(h.clone())));
                } else {
                    assert!(h.send(Message::Finish));
                }
            }
            InputWindowEvent::Message(Message::Finish) => {
                assert!(self.stage == Stage::Done);
                assert!(registry.unregister(s.boxes.surface.id()));
                assert!(s.boxes.surface.try_invalidate().is_err());
                if keyboard {
                    assert!(!self.peer.is_open());
                    assert!(self.owner.send(Message::Draining));
                } else {
                    assert!(self.peer.send(Message::UsePeer(self.owner.clone())));
                }
                return Ok(WindowAction::Close);
            }
            _ => {}
        }
        Ok(WindowAction::Keep)
    }

    fn begin(
        &mut self,
        s: &Studio,
        v: &mut InputView<'_>,
        keyboard: bool,
    ) -> silvan::Result<WindowAction> {
        self.peer_start = self.peer.last_presentation().unwrap().frames;
        assert!(s.dock.restore("bad workspace", &[]).is_err());
        assert!(
            s.layer
                .get()
                .clipped_scene(Rect::new(0., 0., f32::NAN, 10.), ui::PAPER)
                .is_err()
        );
        assert!(s.sheet.grid.apply(WIDTH, f64::NAN).is_err());
        exercise(s, v, keyboard)?;
        self.stage = Stage::Floating;
        Ok(WindowAction::Refresh)
    }
}
