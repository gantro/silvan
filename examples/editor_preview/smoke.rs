use super::{Message, files, passage};
use silvan::{InputEvent, InputView, NodeId, Pointer, PointerPhase, prelude::*};
use std::{
    sync::mpsc::{Receiver, RecvTimeoutError, Sender},
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Editor,
    Preview,
}
impl Role {
    pub fn parse(order: &str) -> Result<Self, String> {
        match order {
            "editor-first" => Ok(Self::Editor),
            "preview-first" => Ok(Self::Preview),
            _ => Err(format!("unknown close order {order}")),
        }
    }
}
pub enum Check {
    Modal,
    Operate,
    Publish,
    Edit,
    Republish,
    Retire,
    Late,
    Survivor,
}
#[derive(Debug)]
pub enum Notice {
    Frame(Role, u32),
    Published(usize),
    SaveFinished,
    Theme(Role, ColorScheme),
    #[cfg(feature = "hot-reload")]
    Reloaded(Role),
    #[cfg(feature = "hot-reload")]
    CssError(Role, silvan::StylesheetError),
}

pub fn notify(tx: &Option<Sender<Notice>>, notice: Notice) {
    if let Some(tx) = tx {
        let _ = tx.send(notice);
    }
}

pub(super) fn node(view: &InputView<'_>, name: &str) -> Result<NodeId, String> {
    view.document
        .find_id(view.root, name)
        .ok_or_else(|| format!("missing {name}"))
}

pub(super) fn click(view: &mut InputView<'_>, name: &str) -> Result<(), String> {
    let r = view
        .layout
        .bounds(node(view, name)?)
        .ok_or("control has no bounds")?;
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        view.handle(InputEvent::Pointer {
            pointer: Pointer::Mouse,
            phase,
            position: [r.x + r.width / 2., r.y + r.height / 2.],
        })?;
    }
    Ok(())
}

pub fn check(
    check: Check,
    role: Role,
    view: &mut InputView<'_>,
    handle: &WindowHandle<Message>,
) -> silvan::Result<WindowAction> {
    match (role, check) {
        (Role::Editor, Check::Modal) => {
            let dialog = node(view, "about")?;
            if !view.show_modal(dialog)? || view.focused() != Some(node(view, "dismiss")?) {
                return Err("editor dialog did not take focus".into());
            }
            #[cfg(feature = "accessibility")]
            if !view
                .accessibility_tree(1.)
                .nodes
                .iter()
                .any(|(_, n)| n.role() == silvan::accesskit::Role::Dialog)
            {
                return Err("editor accessibility tree missing its dialog".into());
            }
        }
        (Role::Preview, Check::Operate) => {
            if view.modal().is_some() {
                return Err("editor dialog leaked into preview".into());
            }
            click(view, "type")?;
            let copy = view
                .document
                .node(node(view, "copy")?)
                .and_then(|n| n.attribute("class"));
            if copy != Some("large") || view.focused() != Some(node(view, "type")?) {
                return Err("preview did not respond to its own control".into());
            }
            #[cfg(feature = "accessibility")]
            if view
                .accessibility_tree(1.)
                .nodes
                .iter()
                .any(|(_, n)| n.role() == silvan::accesskit::Role::Dialog)
            {
                return Err("preview exposed editor dialog to accessibility".into());
            }
        }
        (Role::Editor, Check::Publish) => {
            if view.modal() != Some(node(view, "about")?) || !view.close_modal()? {
                return Err("preview input dismissed editor dialog".into());
            }
            click(view, "publish")?;
        }
        (Role::Editor, Check::Edit) => {
            view.focus_node(node(view, "draft")?)?;
            view.handle(InputEvent::Commit(" first ".into()))?;
        }
        (Role::Editor, Check::Republish) => click(view, "publish")?,
        (_, Check::Retire) => {
            // Both commands enter the same proxy queue before this callback returns.
            if !handle.close() || !handle.send(Message::Check(Check::Late)) {
                return Err("could not queue retirement check".into());
            }
            return Ok(WindowAction::Keep);
        }
        (_, Check::Late) => return Err("closed address received a queued message".into()),
        (_, Check::Survivor) => {
            let id = node(
                view,
                if role == Role::Editor {
                    "draft"
                } else {
                    "type"
                },
            )?;
            if !view.focus_node(id)? || view.focused() != Some(id) {
                return Err("surviving window could not take input".into());
            }
        }
        _ => return Err("check reached wrong window".into()),
    }
    Ok(WindowAction::Refresh)
}

/// Supply deterministic picker results during smoke runs. Both writes still
/// use the editor's worker, completion message and deferred close handler.
pub struct SaveProbe {
    dir: tempfile::TempDir,
    retry: bool,
    original: String,
}

impl SaveProbe {
    pub fn new() -> std::io::Result<Self> {
        Ok(Self {
            dir: tempfile::tempdir()?,
            retry: false,
            original: String::new(),
        })
    }

    pub fn observe(
        &mut self,
        task: files::FileTask,
        note: &mut files::Note,
        view: &mut InputView<'_>,
        observer: &Option<Sender<Notice>>,
    ) -> Result<files::FileTask, String> {
        let path = self.dir.path().join("retry.txt");
        match task {
            files::FileTask::Pick(dialog, _) => {
                // A directory is an invalid file destination on every backend.
                let destination = if self.retry {
                    path
                } else {
                    self.dir.path().to_owned()
                };
                let work = note
                    .selected(FileSelection {
                        dialog,
                        path: Some(destination),
                    })
                    .ok_or("save picker did not start work")?;
                if self.retry {
                    // The job already owns its snapshot. Edit before dispatching
                    // it so even a fast disk cannot race the second revision.
                    view.focus_node(node(view, "draft")?)?;
                    view.handle(InputEvent::Commit(" newer ".into()))?;
                } else {
                    self.original = note.draft.text.get().to_string();
                }
                Ok(work)
            }
            files::FileTask::Focus => {
                let current = note.draft.text.get();
                let status = note.draft.status_label();
                if !status.starts_with("Unsaved")
                    || !status.contains(&*self.dir.path().to_string_lossy())
                {
                    return Err(format!("expected an unsaved draft with path, got {status}"));
                }
                if self.retry {
                    let written = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
                    if written != self.original
                        || !current.contains(" newer ")
                        || note.draft.saved.get().as_deref() != Some(&self.original)
                    {
                        return Err("retry lost the newer draft or saved the wrong revision".into());
                    }
                } else if *current != self.original || note.draft.saved.get().is_some() {
                    return Err("failed save changed the draft or saved revision".into());
                }
                self.retry = true;
                notify(observer, Notice::SaveFinished);
                Ok(task)
            }
            _ => Ok(task),
        }
    }
}

#[cfg(feature = "hot-reload")]
pub struct LiveFile(pub std::path::PathBuf);
#[cfg(feature = "hot-reload")]
impl LiveFile {
    pub fn new() -> std::io::Result<Self> {
        let path = std::env::temp_dir().join(format!(
            "silvan-editor-{}-{}.css",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::File::create_new(&path)?;
        Ok(Self(path))
    }
}
#[cfg(feature = "hot-reload")]
impl Drop for LiveFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.0);
    }
}

struct Monitor {
    rx: Receiver<Notice>,
    frames: [u32; 2],
    generations: [u32; 2],
}
impl Monitor {
    fn receive(&mut self, time: Duration) -> Result<Option<Notice>, String> {
        match self.rx.recv_timeout(time) {
            Ok(n) => {
                if let Notice::Frame(role, generation) = n {
                    self.frames[role as usize] += 1;
                    self.generations[role as usize] = generation;
                }
                Ok(Some(n))
            }
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                Err("native windows exited during verification".into())
            }
        }
    }
    fn until(
        &mut self,
        description: &str,
        mut matched: impl FnMut(&Self, &Notice) -> bool,
    ) -> Result<(), String> {
        let deadline = Instant::now() + Duration::from_secs(30);
        while let Some(n) = self.receive(deadline.saturating_duration_since(Instant::now()))? {
            if matched(self, &n) {
                return Ok(());
            }
            if Instant::now() >= deadline {
                break;
            }
        }
        Err(format!(
            "timed out waiting for {description}, presented frames {:?}, generations {:?}",
            self.frames, self.generations
        ))
    }
    fn quiet(&mut self) -> Result<(), String> {
        let start = Instant::now();
        while self.receive(Duration::from_millis(350))?.is_some() {
            if start.elapsed() > Duration::from_secs(5) {
                return Err("idle windows kept submitting".into());
            }
        }
        Ok(())
    }
    fn frame(&mut self, role: Role) -> Result<(), String> {
        self.until(
            "addressed frame",
            |_, n| matches!(n,Notice::Frame(r,_) if *r==role),
        )
    }
}

pub fn verify(
    editor: &WindowHandle<Message>,
    preview: &WindowHandle<Message>,
    rx: Receiver<Notice>,
    first: Role,
    #[cfg(feature = "hot-reload")] live: Option<&LiveFile>,
) -> silvan::Result<()> {
    let mut m = Monitor {
        rx,
        frames: [0; 2],
        generations: [0; 2],
    };
    m.until("both windows on the original device", |m, _| {
        m.generations == [1, 1]
    })?;
    m.quiet()?;
    let preview_frames = m.frames[Role::Preview as usize];
    editor.send(Message::Check(Check::Modal));
    m.frame(Role::Editor)?;
    m.quiet()?;
    if m.frames[Role::Preview as usize] != preview_frames {
        return Err("editor change redrew preview".into());
    }
    preview.send(Message::Check(Check::Operate));
    m.frame(Role::Preview)?;
    editor.send(Message::Check(Check::Publish));
    m.until("preview worker result",|_,n|matches!(n,Notice::Published(words) if *words==passage::TEXT.split_whitespace().count()))?;
    editor.send(Message::Check(Check::Edit));
    for stage in ["failed save", "retry with a newer draft"] {
        editor.send(Message::CloseRequested);
        editor.send(Message::Decision(files::Choice::Save));
        m.until(stage, |_, n| matches!(n, Notice::SaveFinished))?;
    }
    editor.send(Message::Check(Check::Republish));
    m.until("preview of unsaved edits", |_, n| {
        matches!(n, Notice::Published(words) if *words == passage::TEXT.split_whitespace().count() + 2)
    })?;
    editor.set_theme_override(Some(ColorScheme::Dark));
    m.until("editor theme override", |_, n| {
        matches!(n, Notice::Theme(Role::Editor, ColorScheme::Dark))
    })?;
    #[cfg(feature = "hot-reload")]
    if let Some(file) = live {
        std::fs::write(&file.0, "#draft {color: green}")?;
        m.until("editor stylesheet", |_, n| {
            matches!(n, Notice::Reloaded(Role::Editor))
        })?;
        std::fs::write(&file.0, "/* bad save */\n#draft {unknown: initial}")?;
        m.until(
            "editor CSS diagnostic",
            |_, n| matches!(n,Notice::CssError(Role::Editor,silvan::StylesheetError::Compile {path,source}) if path == &file.0 && source.line == 2),
        )?;
        std::fs::write(&file.0, "#draft {color: blue}")?;
        m.until("editor stylesheet recovery", |_, n| {
            matches!(n, Notice::Reloaded(Role::Editor))
        })?;
    }
    editor.recreate_device();
    m.until("both windows after device recreation", |m, _| {
        m.generations == [2, 2]
    })?;
    let (closed, survivor, remaining) = if first == Role::Editor {
        (editor, preview, Role::Preview)
    } else {
        (preview, editor, Role::Editor)
    };
    closed.send(Message::Check(Check::Retire));
    let start = Instant::now();
    while closed.is_open() {
        if start.elapsed() > Duration::from_secs(5) {
            return Err("window address stayed open".into());
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    if closed.send(Message::Check(Check::Late)) {
        return Err("late worker message accepted".into());
    }
    m.quiet()?;
    survivor.send(Message::Check(Check::Survivor));
    m.frame(remaining)?;
    println!(
        "closed {first:?} first; surviving {remaining:?} accepted input and presented; idle preview frames 0; shared texture generations 2"
    );
    Ok(())
}
