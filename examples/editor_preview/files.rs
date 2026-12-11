use silvan::{EventData, InputView, prelude::*};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

pub struct Note {
    pub draft: Signal<String>,
    pub saved: Signal<Option<String>>,
    pub status: Signal<String>,
    path: Option<PathBuf>,
    line_ending: &'static str,
    pub(super) pending: Signal<Pending>,
}

#[derive(Clone)]
pub(super) enum Pending {
    Idle,
    Picker(FileDialog),
    Working(std::rc::Rc<str>),
}

impl Pending {
    pub(super) fn busy(&self) -> bool {
        !matches!(self, Self::Idle)
    }
}

pub enum FileTask {
    Pick(FileDialog, Option<PathBuf>),
    Work(Job),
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
        Self {
            draft: signal(text.to_owned()),
            saved: signal(None),
            status: signal("Untitled".into()),
            path: None,
            line_ending: "\n",
            pending: signal(Pending::Idle),
        }
    }
    pub fn request(&mut self, dialog: FileDialog) -> Option<FileTask> {
        if self.pending.get().busy() {
            return None;
        }
        if dialog == FileDialog::Save
            && let Some(path) = self.path.clone()
        {
            if self.saved.get().as_ref() == Some(&self.draft.get()) {
                return None;
            }
            return self.selected(FileSelection {
                dialog,
                path: Some(path),
            });
        }
        self.pending.set(Pending::Picker(dialog));
        Some(FileTask::Pick(dialog, self.path.clone()))
    }
    pub fn selected(&mut self, selection: FileSelection) -> Option<FileTask> {
        match self.pending.get() {
            Pending::Working(_) => return None,
            Pending::Picker(dialog) if selection.dialog != dialog => return None,
            _ => {}
        }
        let Some(path) = selection.path else {
            self.pending.set(Pending::Idle);
            return None;
        };
        let text = self.draft.get();
        self.pending.set(Pending::Working(text.as_str().into()));
        Some(FileTask::Work(Job {
            dialog: selection.dialog,
            path,
            text,
            line_ending: self.line_ending,
        }))
    }
    pub fn finish(&mut self, result: Finished) {
        let Pending::Working(original) = self.pending.get() else {
            return;
        };
        self.pending.set(Pending::Idle);
        match result.result {
            Ok(_) if result.dialog == FileDialog::Open && self.draft.get() != original.as_ref() => {
                self.status
                    .set("Open canceled because the draft changed.".into());
            }
            Ok(mut text) => {
                if result.dialog == FileDialog::Open {
                    self.line_ending = match text.find(['\r', '\n']).map(|i| &text[i..]) {
                        Some(s) if s.starts_with("\r\n") => "\r\n",
                        Some(s) if s.starts_with('\r') => "\r",
                        _ => "\n",
                    };
                    text = text.replace("\r\n", "\n").replace('\r', "\n");
                    self.draft.set(text.clone());
                }
                self.saved.set(Some(text));
                self.status.set(result.path.display().to_string());
                self.path = Some(result.path);
            }
            Err(err) => self
                .status
                .set(format!("{} — {err}", result.path.display())),
        }
    }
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
    fn picker_and_drop_round_trip_and_failed_operations_preserve_the_editor() {
        let dir = tempfile::tempdir().unwrap();
        let source = dir.path().join("source.txt");
        let dest = dir.path().join("copy.txt");
        let original = "Field notes\nשלום\n";
        fs::write(&source, original).unwrap();
        let mut note = Note::new("draft");
        let draft = note.draft.clone();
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
            assert!(matches!(note.request(dialog), Some(FileTask::Pick(..))));
            assert!(note.pending.get().busy());
            let selection = view.editor(field).unwrap().selection();
            view.handle(InputEvent::WindowBlur).unwrap();
            assert!(
                note.selected(FileSelection { dialog, path: None })
                    .is_none()
            );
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
        let task = note.selected(FileSelection {
            dialog: FileDialog::SaveAs,
            path: Some(dest.clone()),
        });
        finish(&mut note, task);
        assert_eq!(fs::read_to_string(&dest).unwrap(), edited);
        note.draft.set("new draft".into());
        let task = note.selected(FileSelection {
            dialog: FileDialog::Open,
            path: Some(dest.clone()),
        });
        finish(&mut note, task);
        view.refresh().unwrap();
        assert_eq!(view.editor(field).unwrap().value(), edited);
        view.handle(InputEvent::Commit("!".into())).unwrap();
        let task = note.request(FileDialog::Save);
        finish(&mut note, task);
        assert_eq!(fs::read_to_string(dest).unwrap(), note.draft.get());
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
        note.draft.set("edited during read".into());
        finish(&mut note, job);
        assert!(note.path.is_none());
        assert_eq!(note.draft.get(), "edited during read");
        let job = note.selected(open);
        finish(&mut note, job);
        assert_eq!(note.draft.get(), "first\nsecond\n");
        note.draft.set("שלום\n".into());
        let job = note.request(FileDialog::Save);
        note.draft.set("later edit\n".into());
        finish(&mut note, job);
        assert_eq!(fs::read_to_string(path).unwrap(), "שלום\r\n");
        assert_eq!(note.draft.get(), "later edit\n");
        assert_eq!(note.saved.get().as_deref(), Some("שלום\n"));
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
