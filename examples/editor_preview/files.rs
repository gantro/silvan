use silvan::{EventData, InputView, prelude::*};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    rc::Rc,
};

#[derive(Clone)]
pub struct Draft {
    pub text: Signal<Rc<str>>,
    pub saved: Signal<Option<Rc<str>>>,
    initial: Rc<str>,
    status: Signal<String>,
}

impl Draft {
    // Compare contents for dirtiness, since undo can restore the saved text.
    fn dirty(&self) -> bool {
        self.saved.get().as_ref().unwrap_or(&self.initial) != &self.text.get()
    }

    pub fn report(&self, status: String) {
        self.status.set(status);
    }

    pub fn status_label(&self) -> String {
        if self.dirty() {
            format!("Unsaved · {}", self.status.get())
        } else {
            self.status.get()
        }
    }
}

pub struct Note {
    pub draft: Draft,
    path: Option<PathBuf>,
    line_ending: &'static str,
    pub(super) pending: Signal<Pending>,
    after_save: Option<Intent>,
}

#[derive(Clone)]
pub(super) enum Intent {
    Close,
    Open,
    Drop(PathBuf),
}

#[derive(Clone, Copy)]
pub enum Choice {
    Save,
    Discard,
    Cancel,
}

#[derive(Clone)]
pub(super) enum Pending {
    Idle,
    Confirm(Intent),
    Picker(FileDialog, Rc<str>),
    Working(Rc<str>),
}

impl Pending {
    pub(super) fn busy(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

pub enum FileTask {
    Confirm,
    Close,
    Focus,
    Loaded,
    Pick(FileDialog, Option<PathBuf>),
    Work(Job),
}

impl FileTask {
    pub fn update_view(&self, view: &mut InputView<'_>) -> Result<(), String> {
        let field = view.document.find_id(view.root, "draft").unwrap();
        match self {
            Self::Confirm => {
                view.close_modal()?;
                view.focus_node(field)?;
                view.show_modal(view.document.find_id(view.root, "unsaved").unwrap())?;
            }
            Self::Loaded => {
                // Opening a different file can leave the bound string unchanged.
                view.clear_history(field);
                view.focus_node(field)?;
            }
            Self::Focus | Self::Pick(..) => {
                view.focus_node(field)?;
            }
            Self::Work(_) => view.end_typing(field),
            Self::Close => {}
        }
        Ok(())
    }
}
pub struct Job {
    dialog: FileDialog,
    path: PathBuf,
    text: String,
    line_ending: &'static str,
}
pub struct Finished {
    dialog: FileDialog,
    path: PathBuf,
    result: io::Result<String>,
}

impl Job {
    pub fn run(self) -> Finished {
        let result = match self.dialog {
            FileDialog::Open => fs::read_to_string(&self.path),
            _ => {
                let encoded = if self.line_ending == "\n" {
                    std::borrow::Cow::Borrowed(self.text.as_str())
                } else {
                    std::borrow::Cow::Owned(self.text.replace('\n', self.line_ending))
                };
                write_note(&self.path, &encoded).map(|()| self.text)
            }
        };
        Finished {
            dialog: self.dialog,
            path: self.path,
            result,
        }
    }
}

// Stage beside the destination, so a failed write leaves the previous file intact.
fn write_note(path: &Path, text: &str) -> io::Result<()> {
    let target = match path.canonicalize() {
        Ok(target) => target,
        Err(err) if err.kind() == io::ErrorKind::NotFound => path.to_owned(),
        Err(err) => return Err(err),
    };
    let permissions = match fs::metadata(&target) {
        Ok(m) if m.is_file() && !m.permissions().readonly() => Some(m.permissions()),
        Ok(_) => {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "destination is not a writable file",
            ));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut temp = tempfile::NamedTempFile::new_in(parent)?;
    temp.write_all(text.as_bytes())?;
    if let Some(permissions) = permissions {
        temp.as_file().set_permissions(permissions)?;
    }
    temp.as_file().sync_all()?;
    temp.persist(target)?;
    Ok(())
}

impl Note {
    pub fn new(text: &str) -> Self {
        let initial: Rc<str> = text.into();
        Self {
            draft: Draft {
                text: signal(initial.clone()),
                initial,
                saved: signal(None),
                status: signal("Untitled".into()),
            },
            path: None,
            line_ending: "\n",
            pending: signal(Pending::Idle),
            after_save: None,
        }
    }

    pub fn close(&mut self) -> Option<FileTask> {
        // A clean window can retire its native picker. Never retire the
        // owner of an in-flight write before reconciling its result.
        if matches!(self.pending.get(), Pending::Picker(..))
            && !self.draft.dirty()
            && self.after_save.is_none()
        {
            return Some(FileTask::Close);
        }
        self.guard(Intent::Close)
    }

    fn guard(&mut self, intent: Intent) -> Option<FileTask> {
        if self.pending.get().busy() {
            return None;
        }
        if self.draft.dirty() {
            self.pending.set(Pending::Confirm(intent));
            Some(FileTask::Confirm)
        } else {
            Some(self.proceed(intent))
        }
    }

    fn proceed(&mut self, intent: Intent) -> FileTask {
        match intent {
            Intent::Close => FileTask::Close,
            Intent::Open => self.pick(FileDialog::Open),
            Intent::Drop(path) => self.work(FileDialog::Open, path),
        }
    }

    pub fn resolve(&mut self, choice: Choice) -> Option<FileTask> {
        let Pending::Confirm(intent) = self.pending.get() else {
            return None;
        };
        self.pending.set(Pending::Idle);
        match choice {
            Choice::Cancel => Some(FileTask::Focus),
            Choice::Discard => Some(self.proceed(intent)),
            Choice::Save => {
                self.after_save = Some(intent);
                self.request(FileDialog::Save)
            }
        }
    }

    pub fn request(&mut self, dialog: FileDialog) -> Option<FileTask> {
        if self.pending.get().busy() {
            return None;
        }
        if dialog == FileDialog::Open {
            return self.guard(Intent::Open);
        }
        if dialog == FileDialog::Save
            && let Some(path) = self.path.clone()
        {
            return self.draft.dirty().then(|| self.work(dialog, path));
        }
        Some(self.pick(dialog))
    }

    fn pick(&mut self, dialog: FileDialog) -> FileTask {
        self.pending
            .set(Pending::Picker(dialog, self.draft.text.get()));
        FileTask::Pick(dialog, self.path.clone())
    }

    fn work(&mut self, dialog: FileDialog, path: PathBuf) -> FileTask {
        // Pin this revision so even editing then undoing during a save
        // cancels a deferred close or Open.
        let draft = self.draft.text.get();
        let text = draft.to_string();
        self.pending.set(Pending::Working(draft));
        FileTask::Work(Job {
            dialog,
            path,
            text,
            line_ending: self.line_ending,
        })
    }

    pub fn selected(&mut self, selection: FileSelection) -> Option<FileTask> {
        let FileSelection { dialog, path } = selection;
        match self.pending.get() {
            Pending::Idle if dialog == FileDialog::Open => self.guard(Intent::Drop(path?)),
            Pending::Picker(expected, revision) if dialog == expected => {
                if let Some(path) = path
                    && Rc::ptr_eq(&revision, &self.draft.text.get())
                {
                    return Some(self.work(dialog, path));
                }
                self.pending.set(Pending::Idle);
                self.after_save = None;
                Some(FileTask::Focus)
            }
            _ => None,
        }
    }

    pub fn finish(&mut self, result: Finished) -> Option<FileTask> {
        let Pending::Working(original) = self.pending.get() else {
            return None;
        };
        self.pending.set(Pending::Idle);
        let next = self.after_save.take();
        let mut text = match result.result {
            Ok(text) => text,
            Err(err) => {
                self.draft
                    .status
                    .set(format!("{} — {err}", result.path.display()));
                return Some(FileTask::Focus);
            }
        };
        let unchanged = Rc::ptr_eq(&original, &self.draft.text.get());
        let opening = result.dialog == FileDialog::Open;
        if opening {
            if !unchanged {
                self.draft
                    .status
                    .set("Open canceled because the draft changed.".into());
                return Some(FileTask::Focus);
            }
            self.line_ending = match text.find(['\r', '\n']).map(|i| &text[i..]) {
                Some(s) if s.starts_with("\r\n") => "\r\n",
                Some(s) if s.starts_with('\r') => "\r",
                _ => "\n",
            };
            text = text.replace("\r\n", "\n").replace('\r', "\n");
        }
        let saved: Rc<str> = text.into();
        if opening {
            self.draft.text.set(saved.clone());
        }
        self.draft.saved.set(Some(saved));
        self.draft.status.set(result.path.display().to_string());
        self.path = Some(result.path);
        if opening {
            Some(FileTask::Loaded)
        } else if unchanged && let Some(intent) = next {
            Some(self.proceed(intent))
        } else {
            Some(FileTask::Focus)
        }
    }
}

pub fn bind_confirmation(view: &mut InputView<'_>, dispatch: impl Fn(Choice) + Clone + 'static) {
    for (name, choice) in [
        ("confirm-save", Choice::Save),
        ("discard", Choice::Discard),
        ("cancel", Choice::Cancel),
    ] {
        let send = dispatch.clone();
        let id = view.document.find_id(view.root, name).unwrap();
        view.document
            .listen(id, "click", false, move |_| send(choice));
    }
    let dialog = view.document.find_id(view.root, "unsaved").unwrap();
    view.document.listen(dialog, "cancel", false, move |e| {
        e.prevent_default();
        dispatch(Choice::Cancel);
    });
}

pub fn bind_commands(view: &mut InputView<'_>, dispatch: impl Fn(FileDialog) + Clone + 'static) {
    for (name, dialog) in [
        ("open", FileDialog::Open),
        ("save", FileDialog::Save),
        ("save-as", FileDialog::SaveAs),
    ] {
        let send = dispatch.clone();
        let id = view
            .document
            .find_id(view.root, name)
            .expect("editor menu item");
        view.document
            .listen(id, "click", false, move |_| send(dialog));
    }
    view.document.listen(view.root, "keydown", false, move |e| {
        let EventData::Key {
            key,
            modifiers,
            repeat,
        } = &e.data
        else {
            return;
        };
        if !modifiers.shortcut || modifiers.alt {
            return;
        }
        let dialog = match (key.to_ascii_lowercase().as_str(), modifiers.shift) {
            ("o", false) => FileDialog::Open,
            ("s", false) => FileDialog::Save,
            ("s", true) => FileDialog::SaveAs,
            _ => return,
        };
        if !repeat {
            dispatch(dialog);
        }
        e.prevent_default();
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use silvan::{InputEvent, Modifiers};
    use std::{cell::RefCell, rc::Rc};

    fn finish(note: &mut Note, task: Option<FileTask>) {
        let Some(FileTask::Work(job)) = task else {
            panic!("expected a file operation")
        };
        note.finish(job.run());
    }

    #[test]
    fn repeated_close_save_failures_and_new_edits_never_discard_a_draft() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("current.txt");
        let mut note = Note::new("sample");
        assert!(matches!(note.close(), Some(FileTask::Close)));
        note.draft.text.set("working".into());
        assert!(matches!(note.close(), Some(FileTask::Confirm)));
        assert!(note.close().is_none());
        assert!(matches!(
            note.resolve(Choice::Cancel),
            Some(FileTask::Focus)
        ));
        for destination in [None, Some(dir.path().to_owned()), Some(path.clone())] {
            assert!(matches!(note.close(), Some(FileTask::Confirm)));
            assert!(matches!(
                note.resolve(Choice::Save),
                Some(FileTask::Pick(FileDialog::Save, _))
            ));
            assert!(note.close().is_none());
            let task = note.selected(FileSelection {
                dialog: FileDialog::Save,
                path: destination,
            });
            let next = if let Some(FileTask::Work(job)) = task {
                if job.path == path {
                    note.draft.text.set("changed during save".into());
                }
                note.finish(job.run())
            } else {
                task
            };
            assert!(matches!(next, Some(FileTask::Focus)));
            assert!(note.draft.dirty() && !note.pending.get().busy());
            assert!(note.after_save.is_none());
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), "working");
        assert_eq!(note.draft.text.get().as_ref(), "changed during save");
        assert!(matches!(note.close(), Some(FileTask::Confirm)));
        let Some(FileTask::Work(job)) = note.resolve(Choice::Save) else {
            panic!()
        };
        assert!(matches!(note.finish(job.run()), Some(FileTask::Close)));
        assert_eq!(fs::read_to_string(&path).unwrap(), "changed during save");
        note.draft.text.set("not saved".into());
        assert!(matches!(note.close(), Some(FileTask::Confirm)));
        assert!(matches!(
            note.resolve(Choice::Discard),
            Some(FileTask::Close)
        ));
        assert_eq!(fs::read_to_string(&path).unwrap(), "changed during save");
    }

    #[test]
    fn save_before_drop_preserves_the_destination_and_resumes_only_once() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("original.txt");
        let other = dir.path().join("other.txt");
        fs::write(&other, "other").unwrap();
        let mut note = Note::new("sample");
        note.draft.text.set("mine".into());
        let drop = FileSelection {
            dialog: FileDialog::Open,
            path: Some(other),
        };
        assert!(matches!(
            note.selected(drop.clone()),
            Some(FileTask::Confirm)
        ));
        assert!(note.close().is_none());
        assert!(matches!(
            note.resolve(Choice::Save),
            Some(FileTask::Pick(..))
        ));
        let Some(FileTask::Work(save)) = note.selected(FileSelection {
            dialog: FileDialog::Save,
            path: Some(source.clone()),
        }) else {
            panic!()
        };
        let Some(FileTask::Work(read)) = note.finish(save.run()) else {
            panic!()
        };
        assert!(note.resolve(Choice::Discard).is_none());
        assert_eq!(fs::read_to_string(source).unwrap(), "mine");
        assert_eq!(note.draft.text.get().as_ref(), "mine");
        assert!(matches!(note.finish(read.run()), Some(FileTask::Loaded)));
        assert_eq!(note.draft.text.get().as_ref(), "other");
        note.draft.text.set("new".into());
        assert!(matches!(
            note.request(FileDialog::Open),
            Some(FileTask::Confirm)
        ));
        let Some(FileTask::Work(save)) = note.resolve(Choice::Save) else {
            panic!()
        };
        assert!(matches!(
            note.finish(save.run()),
            Some(FileTask::Pick(FileDialog::Open, _))
        ));
        note.draft.text.set("even newer".into());
        assert!(matches!(note.selected(drop), Some(FileTask::Focus)));
        assert_eq!(note.draft.text.get().as_ref(), "even newer");
    }

    #[test]
    fn undo_restores_saved_status_and_opening_identical_text_clears_history() {
        let dir = tempfile::tempdir().unwrap();
        let mut note = Note::new("draft");
        let (draft, edit) = (note.draft.text.clone(), note.draft.text.clone());
        let mut view = App::new().font_registry(super::super::passage::fonts().unwrap())
            .mount(|| html! {<main><textarea id="draft" value={move || draft.get()} on:input={move |e| edit.set(e.value().unwrap().into())}/></main>}).unwrap();
        let field = view.document.find_id(view.root, "draft").unwrap();
        view.focus_node(field).unwrap();

        let type_key = |s: &str| InputEvent::Key {
            key: s.into(),
            text: Some(s.into()),
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        };
        view.handle(type_key("!")).unwrap();
        assert!(note.draft.status_label().starts_with("Unsaved"));
        note.request(FileDialog::Save);
        let task = note
            .selected(FileSelection {
                dialog: FileDialog::Save,
                path: Some(dir.path().join("one")),
            })
            .unwrap();
        task.update_view(&mut view).unwrap();
        let FileTask::Work(job) = task else { panic!() };
        view.handle(type_key("?")).unwrap();
        note.finish(job.run())
            .unwrap()
            .update_view(&mut view)
            .unwrap();
        assert!(note.draft.dirty() && note.draft.status_label().starts_with("Unsaved"));
        assert!(view.undo(field).unwrap());
        assert_eq!(note.draft.text.get().as_ref(), "draft!");
        assert!(!note.draft.dirty() && !note.draft.status_label().starts_with("Unsaved"));
        assert!(view.editor(field).unwrap().can_redo());
        let other = dir.path().join("two");
        fs::write(&other, "draft!").unwrap();
        let Some(FileTask::Work(job)) = note.selected(FileSelection {
            dialog: FileDialog::Open,
            path: Some(other),
        }) else {
            panic!()
        };
        note.finish(job.run())
            .unwrap()
            .update_view(&mut view)
            .unwrap();
        assert!(!view.undo(field).unwrap() && !view.redo(field).unwrap());
        assert_eq!(view.focused(), Some(field));
    }

    #[test]
    fn picker_and_drop_round_trip_and_failed_operations_preserve_the_editor() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.txt");
        let dest = dir.path().join("copy.txt");
        let original = "Field notes\nשלום\n";
        fs::write(&source, original).unwrap();
        let mut note = Note::new("draft");
        let draft = note.draft.text.clone();
        let edit = draft.clone();
        let mut view = App::new().font_registry(super::super::passage::fonts().unwrap())
            .mount(|| html! {<main><textarea id="draft" value={move || draft.get()} on:input={move |e| edit.set(e.value().unwrap().into())}/></main>}).unwrap();
        let field = view.document.find_id(view.root, "draft").unwrap();
        view.focus_node(field).unwrap();
        let open = FileSelection {
            dialog: FileDialog::Open,
            path: Some(source.clone()),
        };
        for picker in [true, false] {
            if picker {
                assert!(matches!(
                    note.request(FileDialog::Open),
                    Some(FileTask::Pick(..))
                ));
            }
            let selection = if picker {
                open.clone()
            } else {
                let native = silvan::event::WindowEvent::DroppedFile(source.clone());
                FileSelection::from_window_event(&native).unwrap()
            };
            assert_eq!(selection, open);
            let task = note.selected(selection);
            finish(&mut note, task);
            view.refresh().unwrap();
            assert_eq!(view.editor(field).unwrap().value(), original);
            assert_eq!(note.path.as_ref(), Some(&source));
        }
        view.handle(InputEvent::Commit("שׁ".into())).unwrap();
        let edited = view.editor(field).unwrap().value().to_owned();
        assert_ne!(edited, original);
        for dialog in [FileDialog::Open, FileDialog::SaveAs] {
            let task = note.request(dialog);
            if dialog == FileDialog::Open {
                assert!(matches!(task, Some(FileTask::Confirm)));
                assert!(matches!(
                    note.resolve(Choice::Discard),
                    Some(FileTask::Pick(..))
                ));
            } else {
                assert!(matches!(task, Some(FileTask::Pick(..))));
            }
            assert!(note.pending.get().busy());
            let selection = view.editor(field).unwrap().selection();
            view.handle(InputEvent::WindowBlur).unwrap();
            assert!(matches!(
                note.selected(FileSelection { dialog, path: None }),
                Some(FileTask::Focus)
            ));
            assert!(!note.pending.get().busy());
            view.handle(InputEvent::WindowFocus).unwrap();
            assert_eq!(view.focused(), Some(field));
            assert_eq!(view.editor(field).unwrap().selection(), selection);
            assert_eq!(view.editor(field).unwrap().value(), edited);
            assert_eq!(note.path.as_ref(), Some(&source));
        }
        let bad = dir.path().join("invalid.txt");
        fs::write(&bad, [0xff]).unwrap();
        for (dialog, path) in [
            (FileDialog::Open, bad),
            (FileDialog::SaveAs, dir.path().into()),
        ] {
            if matches!(note.request(dialog), Some(FileTask::Confirm)) {
                note.resolve(Choice::Discard);
            }
            let task = note.selected(FileSelection {
                dialog,
                path: Some(path),
            });
            finish(&mut note, task);
            view.refresh().unwrap();
            assert_eq!(view.editor(field).unwrap().value(), edited);
            assert_eq!(note.path.as_ref(), Some(&source));
            assert_eq!(view.focused(), Some(field));
            assert_eq!(fs::read_to_string(&source).unwrap(), original);
        }
        note.request(FileDialog::SaveAs);
        let task = note.selected(FileSelection {
            dialog: FileDialog::SaveAs,
            path: Some(dest.clone()),
        });
        finish(&mut note, task);
        assert_eq!(fs::read_to_string(&dest).unwrap(), edited);
        note.draft.text.set("new draft".into());
        let task = note.selected(FileSelection {
            dialog: FileDialog::Open,
            path: Some(dest.clone()),
        });
        assert!(matches!(task, Some(FileTask::Confirm)));
        let task = note.resolve(Choice::Discard);
        finish(&mut note, task);
        view.refresh().unwrap();
        assert_eq!(view.editor(field).unwrap().value(), edited);
        view.handle(InputEvent::Commit("!".into())).unwrap();
        let task = note.request(FileDialog::Save);
        finish(&mut note, task);
        assert_eq!(
            fs::read_to_string(dest).unwrap(),
            note.draft.text.get().as_ref()
        );
    }

    #[test]
    fn a_late_read_preserves_new_edits_and_a_save_retains_crlf() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("windows.txt");
        fs::write(&path, "first\r\nsecond\r\n").unwrap();
        let open = FileSelection {
            dialog: FileDialog::Open,
            path: Some(path.clone()),
        };
        let mut note = Note::new("initial");
        let job = note.selected(open.clone());
        note.draft.text.set("edited during read".into());
        finish(&mut note, job);
        assert!(note.path.is_none());
        assert_eq!(note.draft.text.get().as_ref(), "edited during read");
        assert!(matches!(note.selected(open), Some(FileTask::Confirm)));
        let job = note.resolve(Choice::Discard);
        finish(&mut note, job);
        assert_eq!(note.draft.text.get().as_ref(), "first\nsecond\n");
        note.draft.text.set("שלום\n".into());
        let job = note.request(FileDialog::Save);
        note.draft.text.set("later edit\n".into());
        finish(&mut note, job);
        assert_eq!(fs::read_to_string(path).unwrap(), "שלום\r\n");
        assert_eq!(note.draft.text.get().as_ref(), "later edit\n");
        assert_eq!(note.draft.saved.get().as_deref(), Some("שלום\n"));
    }

    #[test]
    fn shortcuts_and_menu_send_each_command_once() {
        let mut view = App::new().font_registry(super::super::passage::fonts().unwrap())
            .mount(|| html!{<main><button command="show-popover" commandfor="m" id="file">"File"</button>
                <menu popover="" id="m"><button role="menuitem" id="open">"Open"</button><button role="menuitem" id="save">"Save"</button><button role="menuitem" id="save-as">"Save As"</button></menu></main>}).unwrap();
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        bind_commands(&mut view, move |cmd| log.borrow_mut().push(cmd));
        let opener = view.document.find_id(view.root, "file").unwrap();
        view.focus_node(opener).unwrap();
        let mut key = |key: &str, shortcut, shift, pressed, repeat| {
            view.handle(InputEvent::Key {
                key: key.into(),
                modifiers: Modifiers {
                    shortcut,
                    shift,
                    alt: false,
                },
                pressed,
                repeat,
                text: None,
            })
            .unwrap();
        };
        for (i, (k, shift)) in [("o", false), ("s", false), ("S", true)]
            .into_iter()
            .enumerate()
        {
            key(k, true, shift, true, false);
            key(k, true, shift, true, true);
            key(k, true, shift, false, false);
            key("ArrowDown", false, false, true, false);
            for _ in 0..i {
                key("ArrowDown", false, false, true, false);
            }
            key("Enter", false, false, true, false);
        }
        use FileDialog::*;
        assert_eq!(*seen.borrow(), [Open, Open, Save, Save, SaveAs, SaveAs]);
    }
}
