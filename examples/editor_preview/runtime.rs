//! Native regression driver. The ordinary editor owns the menus, save jobs,
//! close decisions, drawing, watches and command handlers throughout.
use super::*;
use silvan::{ColorScheme, InputEvent, Pointer, PointerPhase, PointerSampling, WindowResources};
use std::{
    sync::{
        Arc, Weak,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

type Handle = WindowHandle<Message>;
const TIMEOUT: Duration = Duration::from_secs(15);
const CYCLES: usize = 100;
enum Opened {
    Ready(Handle),
    Cancelled,
    Invalid,
    Failed(String),
}
#[derive(Clone)]
pub struct Trace {
    tx: Sender<Opened>,
    reloads: usize,
}
impl Trace {
    pub fn observe(&mut self, event: &InputWindowEvent<Message>) {
        if matches!(event, InputWindowEvent::StylesheetReloaded) {
            self.reloads += 1;
        }
        if let InputWindowEvent::Message(Message::Created(result)) = event {
            let outcome = match result {
                Ok(Some(h)) => Opened::Ready(h.clone()),
                Ok(None) => Opened::Cancelled,
                Err(silvan::Error::Setup(silvan::SetupError::InvalidSize)) => Opened::Invalid,
                Err(e) => Opened::Failed(e.to_string()),
            };
            let _ = self.tx.send(outcome);
        }
    }
}

pub struct Snapshot {
    resources: WindowResources,
    subscriptions: usize,
    text: String,
    busy: bool,
    confirmation: bool,
    draft_focused: bool,
    dark: bool,
    reloads: usize,
}
pub struct Retired {
    listener: Weak<()>,
    binding: Weak<()>,
    cancelled: Arc<AtomicBool>,
}
pub enum Step {
    Reject,
    New,
    Edit,
    ArmSave,
    Inspect(Sender<Snapshot>),
    Retire(Sender<Retired>),
    Repaint,
}
pub fn step(
    step: Step,
    editor: &mut Editor,
    v: &mut InputView<'_>,
    handle: &Handle,
) -> silvan::Result<WindowAction> {
    match step {
        Step::Reject => {
            let opener = &editor.opener;
            let request = opener.request_open(
                handle,
                |a| a,
                || panic!("cancelled factory ran"),
                |_, _, _| Ok(WindowAction::Keep),
                Message::Created,
            )?;
            assert!(request.cancel() && !request.cancel());
            opener.request_open(
                handle,
                |a| a.size(0, 100),
                || html! {<p>"invalid"</p>},
                |_, _, _| Ok(WindowAction::Keep),
                Message::Created,
            )?;
            // Fail after native creation and watch registration.
            opener.request_open(
                handle,
                |a| a,
                || html! {<p>"partial"</p>},
                |_, _, _| Err("injected setup failure".into()),
                Message::Created,
            )?;
        }
        Step::New => {
            smoke::click(v, "file")?;
            smoke::click(v, "new")?;
            return Ok(WindowAction::Refresh);
        }
        Step::Edit => {
            v.focus_node(smoke::node(v, "draft")?)?;
            v.handle(InputEvent::Commit(" child edit ".into()))?;
            return Ok(WindowAction::Refresh);
        }
        Step::ArmSave => editor.save_probe = Some(smoke::SaveProbe::new()?),
        Step::Inspect(tx) => {
            let confirmation = v.modal() == Some(smoke::node(v, "unsaved")?);
            if confirmation {
                assert!(v.focused().is_some());
            }
            #[cfg(feature = "accessibility")]
            assert_eq!(
                v.accessibility_tree(1.)
                    .nodes
                    .iter()
                    .any(|(_, n)| n.role() == silvan::accesskit::Role::Dialog),
                confirmation
            );
            let _ = tx.send(Snapshot {
                resources: editor.opener.resources(),
                subscriptions: editor.opener.stylesheet_subscriptions(),
                text: editor.note.draft.text.get().to_string(),
                busy: editor.note.pending.get().busy(),
                confirmation,
                draft_focused: v.focused() == Some(smoke::node(v, "draft")?),
                dark: v.layout.theme() == ColorScheme::Dark,
                reloads: editor.trace.as_ref().unwrap().reloads,
            });
        }
        Step::Retire(tx) => {
            let id = smoke::node(v, "print")?;
            let target = v.layout.bounds(id).ok_or("no print layout")?;
            let pos = [target.x + 4., target.y + 4.];
            let listener = Arc::new(());
            let binding = Arc::new(());
            let cancelled = Arc::new(AtomicBool::new(false));
            let evidence = Retired {
                listener: Arc::downgrade(&listener),
                binding: Arc::downgrade(&binding),
                cancelled: cancelled.clone(),
            };
            v.document.listen(id, "pointerdown", false, move |e| {
                let _ = &listener;
                e.claim_pointer(PointerSampling::EveryMove);
            });
            v.document.listen(id, "pointercancel", false, move |_| {
                cancelled.store(true, Ordering::Release);
            });
            let text = editor.note.draft.text.clone();
            v.document.bind_canvas(id, move || {
                let _ = &binding;
                let _ = text.get();
                Canvas::new().finish()
            })?;
            v.handle(InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase: PointerPhase::Down,
                position: pos,
            })?;
            assert_eq!(v.captured(), Some(id));
            // Both messages enter the native queue before control returns to Winit.
            handle.complete_close()?;
            assert!(handle.send(Message::Check(Check::Late)));
            editor.opener.request_open(
                handle,
                |a| a,
                || panic!("retired owner created an orphan"),
                |_, _, _| Ok(WindowAction::Keep),
                |_| panic!("retired owner received a reply"),
            )?;
            let _ = tx.send(evidence);
        }
        Step::Repaint => return Ok(WindowAction::Refresh),
    }
    Ok(WindowAction::Keep)
}

fn send(h: &Handle, step: Step) {
    assert!(h.send(Message::Trace(step)), "unexpected retired window");
}
fn receive<T>(rx: &Receiver<T>) -> T {
    rx.recv_timeout(TIMEOUT).expect("missing window reply")
}
fn inspect(h: &Handle) -> Snapshot {
    let (tx, rx) = mpsc::channel();
    send(h, Step::Inspect(tx));
    receive(&rx)
}
fn until(mut ready: impl FnMut() -> bool) {
    let started = Instant::now();
    while !ready() {
        assert!(started.elapsed() < TIMEOUT, "window check timed out");
        std::thread::sleep(Duration::from_millis(4));
    }
}
fn first_frame(h: &Handle) {
    until(|| h.last_presentation().is_some());
}
fn retire(h: &Handle) {
    let (tx, rx) = mpsc::channel();
    send(h, Step::Retire(tx));
    let evidence = receive(&rx);
    until(|| {
        !h.is_open()
            && evidence.listener.upgrade().is_none()
            && evidence.binding.upgrade().is_none()
    });
    assert!(evidence.cancelled.load(Ordering::Acquire));
}
fn new_draft(owner: &Handle, rx: &Receiver<Opened>, menu: bool) -> Handle {
    if menu {
        send(owner, Step::New);
    } else {
        assert!(owner.send(Message::NewDraft));
    }
    match receive(rx) {
        Opened::Ready(h) => h,
        Opened::Failed(error) => panic!("runtime creation failed: {error}"),
        _ => panic!("unexpected cancellation or setup error"),
    }
}
fn verify_saves(owner: &Handle, child: &Handle) {
    let original = inspect(owner);
    send(child, Step::Edit);
    child.request_close().unwrap();
    child.request_close().unwrap();
    let dirty = inspect(child);
    assert!(dirty.confirmation && dirty.text.contains("child edit"));
    assert!(!inspect(owner).confirmation);
    assert_eq!(inspect(owner).draft_focused, original.draft_focused);
    assert!(child.send(Message::Decision(files::Choice::Cancel)));
    assert!(!inspect(child).busy);
    send(child, Step::ArmSave);
    for retry in [false, true] {
        child.request_close().unwrap();
        assert!(inspect(child).confirmation);
        assert!(child.send(Message::Decision(files::Choice::Save)));
        until(|| !inspect(child).busy);
        // SaveProbe also checks the actual failed path, disk snapshot and saved revision.
        let after = inspect(child);
        assert!(after.text.contains("child edit"));
        assert_eq!(after.text.contains(" newer "), retry);
        assert!(after.draft_focused);
        assert_eq!(inspect(owner).text, original.text);
    }
    child.set_theme_override(Some(ColorScheme::Dark));
    assert!(inspect(child).dark && !inspect(owner).dark);
    for h in [owner, child] {
        let before = h.last_presentation().unwrap().frames;
        send(h, Step::Repaint);
        until(|| h.last_presentation().unwrap().frames > before);
    }
}
// A failed assertion on the monitor thread must also stop the native loop.
struct Cleanup(Vec<Handle>);
impl Drop for Cleanup {
    fn drop(&mut self) {
        for window in &self.0 {
            window.close();
        }
    }
}
fn monitor(
    mut owner: Handle,
    peer: Handle,
    rx: Receiver<Opened>,
    owner_first: bool,
    sheet: std::path::PathBuf,
) {
    let mut cleanup = Cleanup(vec![owner.clone(), peer.clone()]);
    first_frame(&owner);
    first_frame(&peer);
    let frame = owner.last_presentation().unwrap();
    println!(
        "runtime adapter={:?} backend={:?} scale={} pixels={:?}",
        frame.adapter.name, frame.adapter.backend, frame.scale, frame.physical_size
    );
    let baseline = inspect(&owner);
    assert_eq!(
        (
            baseline.resources.documents,
            baseline.resources.native_windows,
            baseline.resources.render_targets,
            baseline.subscriptions
        ),
        (2, 2, 2, 2)
    );
    #[cfg(feature = "accessibility")]
    assert_eq!(baseline.resources.accessibility_adapters, 2);
    send(&owner, Step::Reject);
    assert!(matches!(receive(&rx), Opened::Cancelled));
    assert!(matches!(receive(&rx), Opened::Invalid));
    assert!(
        matches!(receive(&rx), Opened::Failed(error) if error.contains("injected setup failure"))
    );
    assert_eq!(inspect(&owner).subscriptions, baseline.subscriptions);
    assert_eq!(inspect(&owner).resources, baseline.resources);
    let mut retired: Option<Handle> = None;
    std::thread::sleep(Duration::from_millis(350));
    let idle = peer.last_presentation().unwrap().frames;
    for cycle in 0..CYCLES {
        let child = new_draft(&owner, &rx, cycle == 0);
        cleanup.0.retain(Handle::is_open);
        cleanup.0.push(child.clone());
        first_frame(&child);
        if let Some(old) = retired.take() {
            assert!(matches!(
                old.try_send(Message::Check(Check::Late)),
                Err(silvan::SendError::Closed(_))
            ));
            assert!(matches!(
                old.request_close(),
                Err(silvan::RequestError::Closed)
            ));
        }
        let fresh = inspect(&child);
        assert!(fresh.text.is_empty() && !fresh.dark);
        #[cfg(feature = "accessibility")]
        assert_eq!(fresh.resources.accessibility_adapters, 3);
        assert_eq!(
            (
                fresh.resources.documents,
                fresh.resources.render_targets,
                fresh.subscriptions
            ),
            (3, 3, 3)
        );
        if cycle == 0 {
            verify_saves(&owner, &child);
            for _ in 0..4 {
                let before = child.last_presentation().unwrap().frames;
                send(&child, Step::Repaint);
                until(|| child.last_presentation().unwrap().frames > before);
            }
            std::thread::sleep(Duration::from_millis(250));
            assert_eq!(peer.last_presentation().unwrap().frames, idle);
            if !owner_first {
                child.request_close().unwrap();
                assert!(inspect(&child).confirmation);
                assert!(child.send(Message::Decision(files::Choice::Discard)));
                until(|| !child.is_open());
            }
        }
        let old = if owner_first {
            std::mem::replace(&mut owner, child)
        } else {
            child
        };
        if old.is_open() {
            retire(&old);
        }
        retired = Some(old);
        let settled = inspect(&owner);
        assert_eq!(settled.resources, baseline.resources, "cycle {cycle}");
        assert_eq!(settled.subscriptions, baseline.subscriptions);
        assert_eq!(
            peer.last_presentation().unwrap().frames,
            idle,
            "idle peer redrew on cycle {cycle}"
        );
        if cycle == CYCLES - 1 {
            // Trigger a real watcher update after the last retirement. The
            // survivor must still be subscribed to the same shared sheet.
            std::fs::write(&sheet, "#draft {color: green}").unwrap();
            until(|| inspect(&owner).reloads > settled.reloads);
        }
    }
    retire(&owner);
    assert!(peer.is_open());
    peer.complete_close().unwrap();
    until(|| !peer.is_open());
    println!(
        "runtime cycles={CYCLES} owner_first={owner_first} idle_peer_frames=0 failures=1 stale_saves=1 survivor_reload=ok baseline={:?} subscriptions={}",
        baseline.resources, baseline.subscriptions
    );
}

fn recovery_failure(app: App<'static>) -> silvan::Result<()> {
    let live = smoke::LiveFile::new()?;
    let mut windows = app.watch_stylesheet(&live.0).windows::<Message>()?;
    let opener = windows.opener();
    let mut textures = ExternalTextures::new();
    let created = Cell::new(false);
    let id = textures.register(TextureAlpha::Straight, move |device, queue| {
        if created.replace(true) {
            return Err("injected rebuild failure".into());
        }
        texture::contours(device, queue)
    });
    windows.set_external_textures(textures);
    let print = Print {
        texture: id,
        generations: Rc::default(),
    };
    let mut sent = false;
    let handle = windows.open(
        |a| a,
        || html! {<canvas id="print"></canvas>},
        move |event, v, h| {
            match event {
                InputWindowEvent::Opened => print.install(v)?,
                InputWindowEvent::Presented if !sent => {
                    sent = true;
                    assert!(h.recreate_device());
                }
                // This print is mandatory for this document. Exercise the
                // application's explicit escalation of a local producer error.
                InputWindowEvent::TextureRejected(error) => {
                    assert_eq!(error.id, id);
                    return Err(silvan::Error::Render(Box::new(error)));
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    let error = windows
        .run()
        .expect_err("the print handler should escalate the failure");
    assert!(
        matches!(&error, silvan::Error::Fatal(e) if e.to_string().contains("injected rebuild failure")),
        "{error}"
    );
    assert!(!handle.is_open());
    assert_eq!(opener.resources(), WindowResources::default());
    assert_eq!(opener.stylesheet_subscriptions(), 0);
    println!("runtime recovery_failure=fatal final=0");
    Ok(())
}

pub fn run(app: App<'static>, order: &str) -> silvan::Result<()> {
    let owner_first = match order {
        "recovery-failure" => return recovery_failure(app),
        "owner-first" => true,
        "child-first" => false,
        _ => return Err("expected owner-first, child-first or recovery-failure".into()),
    };
    let live = smoke::LiveFile::new()?;
    let mut windows = app
        .watch_stylesheet(&live.0)
        .theme_override(Some(ColorScheme::Light))
        .windows::<Message>()?;
    let mut textures = ExternalTextures::new();
    let texture = textures.register(TextureAlpha::Straight, texture::contours);
    windows.set_external_textures(textures);
    let peer = windows.open(
        |app| app.title("Idle reading copy").size(240, 140),
        || html! {<p>"Reading copy"</p>},
        |_, _, _| Ok(WindowAction::Keep),
    )?;
    let (tx, rx) = mpsc::channel();
    let opener = windows
        .opener()
        .with_close_handler(|| Message::CloseRequested);
    let mut editor = Editor {
        note: files::Note::new("A"),
        preview: peer.clone(),
        print: Rc::new(Print {
            texture,
            generations: Rc::default(),
        }),
        observer: None,
        save_probe: None,
        bound: false,
        trace: Some(Trace { tx, reloads: 0 }),
        opener: opener.clone(),
    };
    let root = editor.root();
    let owner = windows.open(
        |app| app.title("Field notes A"),
        || root,
        move |event, v, h| editor.event(event, v, h),
    )?;
    windows.on_close_requested(&owner, || Message::CloseRequested)?;
    let sheet = live.0.clone();
    let worker = std::thread::spawn(move || monitor(owner, peer, rx, owner_first, sheet));
    windows.run()?;
    worker.join().map_err(|_| "runtime monitor panicked")?;
    assert_eq!(opener.resources(), WindowResources::default());
    assert_eq!(opener.stylesheet_subscriptions(), 0);
    println!("runtime final=0");
    Ok(())
}
