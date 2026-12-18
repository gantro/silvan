//! Integrated desktop example and acceptance runner. Uses only the public facade.
mod boxes;
mod endurance;
mod frames;
#[path = "../../../benchmarks/desktop/heap.rs"]
mod heap;
mod panels;
mod resize;
mod scenario;
mod snapshot;
mod ui;
use super::*;
use panels::Inspector;
use silvan::{
    Rect,
    canvas::{ExternalTextureId, ExternalTextures, TextureAlpha},
};
use snapshot::Snapshot;
use std::path::PathBuf;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};
use ui::Studio;

pub enum Message {
    Created(silvan::OpenResult<Message>),
    Peer(silvan::OpenResult<Message>),
    Active(silvan::OpenResult<Message>),
    OpenA,
    Return,
    Redock,
    Split,
    Sync,
    Close,
    Written(SaveTicket, bool, ValidationRequest),
    UsePeer(WindowHandle<Message>),
    VerifyPeer(WindowHandle<Message>),
    PeerVerified,
    Draining,
    Check,
    Continue(u64),
    Float,
    Save,
    Motion,
    CheckResize(Instant),
    Settled,
    Finish,
}
fn delay(h: &WindowHandle<Message>, msg: Message, ms: u64) {
    let sender = h.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(ms));
        sender.send(msg);
    });
}
const BACKGROUND: Color = Color([237, 242, 245, 255]);
fn peer_view(sheet: &Sheet) -> View {
    let (undo, redo, summary) = (sheet.grid.clone(), sheet.grid.clone(), sheet.clone());
    let parts = explorer("Assembly B", &sheet.parts);
    let grid = silvan::property_grid(&sheet.grid);
    html! {<main class="sheet">
        <header><button on:click={move |_|{undo.undo();}}>"Undo"</button>
        <button on:click={move |_|{redo.redo();}}>"Redo"</button>
        <span role="status">{move ||summary.summary()}</span></header>
        <div class="body"><div style="width:35%">child{parts}</div>
        <div style="flex:1">child{grid}</div></div>
    </main>}
}
fn desktop() -> silvan::Result<App<'static>> {
    Ok(app()?.clear_color(BACKGROUND).size(1920,1080).title("Silvan   /   Assembly A").stylesheet(css!("
        main {background:transparent}
        #plan, #solid {display:block;width:720px;height:720px;max-width:100%;max-height:100%;object-fit:contain}
        .command-menu {background:white;padding:6px;width:220px}
        .command-menu button {display:block;width:100%}
        [role=tabpanel] {background:#edf2f5}
        .property-row {padding:2px}
    ")))
}

fn repair_view(s: &Studio, registry: &mut ExternalTextures, rejected: ExternalTextureId) {
    if s.image.get() != Some(rejected) {
        return;
    }
    if rejected == s.boxes.surface.id() {
        // This device caches the factory failure. Keep the document usable
        // with a local background until the user requests a new device.
        s.image.set(None);
        s.sheet
            .status
            .set("Depth view unavailable. Use Recreate device to retry.".into());
    } else {
        registry.unregister(rejected);
        s.image.set(Some(s.boxes.surface.id()));
        s.sheet
            .status
            .set("Viewport rejected. Restored the depth view.".into());
    }
}

#[test]
fn rejected_primary_producer_is_removed_from_the_scene_until_retry() {
    let mut registry = ExternalTextures::new();
    let s = Studio::new(Sheet::new(false, &[1000]), &mut registry);
    let primary = s.boxes.surface.id();
    repair_view(&s, &mut registry, primary);
    assert!(s.image.get().is_none());
    assert!(s.sheet.status.get().contains("Recreate device"));
    let newer = registry.register(TextureAlpha::Straight, |_, _| Err("unused".into()));
    s.image.set(Some(newer));
    repair_view(&s, &mut registry, primary);
    assert_eq!(s.image.get(), Some(newer));
}

pub fn run(args: &[String]) -> silvan::Result<()> {
    let started = Instant::now();
    let path = args.get(1).map(PathBuf::from);
    let required = || path.as_deref().ok_or("Specify the assembly path");
    match args[0].as_str() {
        "--fatal" => return snapshot::fatal(required()?),
        "--recover" => return snapshot::recover(required()?),
        "--export" => {
            return snapshot::export(
                &Snapshot::load(required()?)?,
                args.get(2).ok_or("Specify the PPM output path")?.as_ref(),
            );
        }
        "--scenario" | "--endurance" => return endurance::run(args),
        _ => {}
    }
    let launch = args[0] == "--launch";
    let recovery_smoke = args[0] == "--recovery-smoke";
    let mut injected = None;
    let mut repaired = false;
    let mut resizing = resize::Trace::new(args);
    let resize = resizing.is_some();
    let mut trace = (args[0] == "--frames")
        .then(|| frames::Trace::new(args))
        .transpose()?;
    let mut windows = desktop()?.windows::<Message>()?;
    let mut registry = ExternalTextures::new();
    windows.set_external_textures(registry.clone());
    let peer = Sheet::new(false, &[1000]);
    let peer_grid = peer.grid.clone();
    let opener = windows.opener();
    let b = windows.open(
        |a| a.size(1040, 670).title("Silvan   /   Assembly B"),
        || peer_view(&peer),
        move |event, v, _| {
            match event {
                InputWindowEvent::Opened if recovery_smoke => {
                    scenario::edit_before_rejection(&peer_grid, v, 21.)?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(Message::VerifyPeer(owner)) => {
                    scenario::check_after_rejection(&peer_grid, v, 21.);
                    // Exercise new input in the other native window after recovery.
                    v.focus_node(panels::width(v))?;
                    replace(v, "27 mm")?;
                    assert_eq!(peer_grid.field(WIDTH).unwrap().draft(), "27 mm");
                    assert!(owner.send(Message::PeerVerified));
                    return Ok(WindowAction::Refresh);
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    let path = path.unwrap_or_else(|| "assembly.svnmodel".into());
    let base = if args[0] == "--studio" && path.exists() {
        Snapshot::load(&path)?
    } else {
        Snapshot::new(100)
    };
    let mut saved = base.clone();
    let s = Studio::new(base.sheet(&[1000]), &mut registry);
    let mut inspector = Inspector::default();
    let cmd = s.commands();
    let root = s.root(&cmd);
    let scale = trace.as_ref().map(frames::Trace::scale);
    let handle = windows.open(
        |a| {
            if let Some(k) = scale {
                a.profile_replay(k).position(0., 0.)
            } else if resize {
                a.size(1080, 700)
            } else {
                a
            }
        },
        || root,
        move |event, v, h| {
            if matches!(event, InputWindowEvent::Opened) {
                s.host.replace(Some(h.clone()));
                s.bind(v, cmd.clone())?;
                return Ok(WindowAction::Refresh);
            }
            if let Some(t) = &mut trace {
                return t.event(event, &s, v, h, &b);
            }
            if let Some(t) = &mut resizing {
                return t.event(event, &s, v, h, &b);
            }
            if launch && matches!(event, InputWindowEvent::Presented) {
                assert_ne!(*s.boxes.size.lock().unwrap(), [0; 2]);
                println!("launch_ns\t{}", started.elapsed().as_nanos());
                b.close();
                return Ok(WindowAction::Close);
            }
            match event {
                InputWindowEvent::Presented if recovery_smoke && injected.is_none() => {
                    scenario::edit_before_rejection(&s.sheet.grid, v, 18.)?;
                    let id = registry.register(TextureAlpha::Straight, |_, _| Err("bad producer".into()));
                    injected = Some(id);
                    s.image.set(Some(id));
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Presented if repaired => {
                    repaired = false;
                    assert_eq!(s.image.get(), Some(s.boxes.surface.id()));
                    assert!(s.boxes.painted.lock().unwrap().is_some());
                    scenario::check_after_rejection(&s.sheet.grid, v, 18.);
                    assert!(b.send(Message::VerifyPeer(h.clone())));
                }
                InputWindowEvent::Message(Message::PeerVerified) => {
                    scenario::check_after_rejection(&s.sheet.grid, v, 18.);
                    println!("Verified viewport repair, two unsaved documents, selections, drafts, history and peer input.");
                    b.close();
                    return Ok(WindowAction::Close);
                }
                InputWindowEvent::Presented if let Some(child) = &inspector.window => {
                    child.send(Message::Sync);
                }
                InputWindowEvent::Message(Message::Sync) => return Ok(WindowAction::Refresh),
                InputWindowEvent::Message(Message::Float) => {
                    inspector.detach(&opener, &s, v, h, false)?
                }
                InputWindowEvent::Message(Message::Created(result)) => {
                    if let Err(e) = inspector.created(result) {
                        s.sheet.status.set(e.to_string());
                    }
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(Message::Redock) => {
                    inspector.redock(&s, v, false)?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(Message::Save) => {
                    let next = base.capture(&s.sheet.grid);
                    match next.save(&path) {
                        Ok(()) => {
                            saved = next;
                            s.sheet.status.set(format!(
                                "Saved revision {} to {}",
                                saved.revision,
                                path.display()
                            ));
                        }
                        Err(e) => s.sheet.status.set(format!("Save failed. {e}")),
                    }
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(Message::Close) => {
                    if let Some(child) = &inspector.window {
                        child.request_close()?;
                        return Ok(WindowAction::Keep);
                    }
                    if s.sheet.grid.has_drafts() {
                        s.dock.activate(ui::INSPECTOR).map_err(|e| e.to_string())?;
                        s.sheet.focus_draft(v)?;
                        return Ok(WindowAction::Refresh);
                    }
                    if saved != base.capture(&s.sheet.grid) {
                        s.sheet
                            .status
                            .set("Close cancelled. Save before closing.".into());
                        return Ok(WindowAction::Refresh);
                    }
                    registry.unregister(s.boxes.surface.id());
                    return Ok(WindowAction::Close);
                }
                InputWindowEvent::TextureRejected(e) => {
                    if recovery_smoke {
                        assert_eq!(injected, Some(e.id));
                        *s.boxes.painted.lock().unwrap() = None;
                        s.boxes.surface.invalidate();
                        repaired = true;
                    }
                    repair_view(&s, &mut registry, e.id);
                    return Ok(WindowAction::Refresh);
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    windows.on_close_requested(&handle, || Message::Close)?;
    windows.run()
}
