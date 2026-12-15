mod files;
#[path = "../multilingual/passage.rs"]
mod passage;
#[cfg(all(feature = "devtools", feature = "hot-reload"))]
mod runtime;
mod smoke;
#[path = "../canvas_gallery/texture.rs"]
mod texture;

use silvan::{
    InputView, Rect,
    canvas::{Canvas, ExternalTextureId, ExternalTextures, TextureAlpha},
    prelude::*,
};
use smoke::{Check, Notice, Role};
use std::{cell::Cell, rc::Rc, sync::mpsc::Sender};

enum Message {
    NewDraft,
    Created(silvan::OpenResult<Message>),
    #[cfg(all(feature = "devtools", feature = "hot-reload"))]
    Trace(runtime::Step),
    CloseRequested,
    Decision(files::Choice),
    FileCommand(FileDialog),
    FileFinished(files::Finished),
    Revision {
        number: u64,
        text: String,
        words: usize,
    },
    Check(Check),
}

fn editor(preview: WindowHandle<Message>, note: &files::Note) -> View {
    let draft = note.draft.text.clone();
    let initial = draft.clone();
    let saved = note.draft.saved.clone();
    let pending = note.pending.clone();
    let current = draft.clone();
    let status = note.draft.clone();
    let edited = draft.clone();
    static REVISION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    html_file!(
        "editor.html",
        initial = move || initial.get(),
        file_disabled = move || pending.get().busy(),
        save_disabled = move || saved.get().as_ref() == Some(&current.get()),
        file_status = move || status.status_label(),
        edit = move |event| edited.set(event.value().unwrap_or_default().into()),
        publish = move |_| {
            let number = REVISION.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let text = draft.get().to_string();
            let preview = preview.clone();
            std::thread::spawn(move || {
                let words = text.split_whitespace().count();
                preview.send(Message::Revision {
                    number,
                    text,
                    words,
                });
            });
        },
    )
}
fn preview(copy: Signal<String>, status: Signal<String>) -> View {
    let large = signal(false);
    let size = large.clone();
    html_file!(
        "preview.html",
        size = move || if size.get() { "large" } else { "normal" },
        passage = move || copy.get(),
        status = move || status.get(),
        toggle = move |_| large.update(|value| *value = !*value),
    )
}

struct Print {
    texture: ExternalTextureId,
    generations: Rc<Cell<u32>>,
}

impl Print {
    fn install(&self, view: &mut InputView<'_>) -> Result<(), String> {
        let node = view
            .document
            .find_id(view.root, "print")
            .ok_or("missing print canvas")?;
        let mut canvas = Canvas::new();
        canvas.texture(Rect::new(0., 0., 260., 54.), self.texture);
        view.layout
            .set_canvas(&view.document, node, canvas.finish())
            .map_err(String::from)
    }
}

fn window_event(
    event: InputWindowEvent<Message>,
    role: Role,
    view: &mut InputView<'_>,
    handle: &WindowHandle<Message>,
    print: &Print,
    observer: &Option<Sender<Notice>>,
) -> silvan::Result<WindowAction> {
    match event {
        InputWindowEvent::Opened => {
            if observer.is_some()
                && view.layout.theme() != view.layout.system_theme().unwrap_or_default()
            {
                return Err("initial window style did not follow the OS preference".into());
            }
            print.install(view)?;
        }
        InputWindowEvent::Presented => {
            smoke::notify(observer, Notice::Frame(role, print.generations.get()))
        }
        InputWindowEvent::Message(Message::Check(check)) => {
            return smoke::check(check, role, view, handle);
        }
        InputWindowEvent::Message(Message::Revision { .. }) => {
            return Err("worker result reached the editor".into());
        }
        InputWindowEvent::File(_) => {}
        InputWindowEvent::Message(
            Message::NewDraft
            | Message::Created(_)
            | Message::FileCommand(_)
            | Message::FileFinished(_)
            | Message::CloseRequested
            | Message::Decision(_),
        ) => {
            return Err("file command reached the preview".into());
        }
        InputWindowEvent::ThemeChanged => {
            smoke::notify(observer, Notice::Theme(role, view.layout.theme()))
        }
        #[cfg(feature = "hot-reload")]
        InputWindowEvent::StylesheetReloaded => smoke::notify(observer, Notice::Reloaded(role)),
        #[cfg(feature = "hot-reload")]
        InputWindowEvent::StylesheetError(err) => {
            smoke::notify(observer, Notice::CssError(role, err))
        }
        _ => {}
    }
    Ok(WindowAction::Keep)
}

struct Editor {
    note: files::Note,
    preview: WindowHandle<Message>,
    opener: silvan::WindowOpener<'static, Message>,
    print: Rc<Print>,
    observer: Option<Sender<Notice>>,
    save_probe: Option<smoke::SaveProbe>,
    bound: bool,
    #[cfg(all(feature = "devtools", feature = "hot-reload"))]
    trace: Option<runtime::Trace>,
}
impl Editor {
    fn root(&self) -> View {
        editor(self.preview.clone(), &self.note)
    }
    fn open_child(&self, owner: &WindowHandle<Message>) -> silvan::Result<()> {
        let mut child = Editor {
            note: files::Note::new(""),
            preview: self.preview.clone(),
            opener: self.opener.clone(),
            print: self.print.clone(),
            observer: None,
            save_probe: None,
            bound: false,
            #[cfg(all(feature = "devtools", feature = "hot-reload"))]
            trace: self.trace.clone(),
        };
        let root = child.root();
        self.opener.request_open(
            owner,
            |app| app.title("Silvan · New draft"),
            || root,
            move |event, view, handle| child.event(event, view, handle),
            Message::Created,
        )?;
        Ok(())
    }
    fn event(
        &mut self,
        event: InputWindowEvent<Message>,
        view: &mut InputView<'_>,
        handle: &WindowHandle<Message>,
    ) -> silvan::Result<WindowAction> {
        #[cfg(all(feature = "devtools", feature = "hot-reload"))]
        if let Some(trace) = &mut self.trace {
            trace.observe(&event);
        }
        let task = match event {
            #[cfg(all(feature = "devtools", feature = "hot-reload"))]
            InputWindowEvent::Message(Message::Trace(step)) => {
                return runtime::step(step, self, view, handle);
            }
            InputWindowEvent::Message(Message::NewDraft) => {
                if view.modal().is_some() || self.note.pending.get().busy() {
                    return Ok(WindowAction::Keep);
                }
                view.close_popup()?;
                self.open_child(handle)?;
                return Ok(WindowAction::Refresh);
            }
            InputWindowEvent::Message(Message::Created(result)) => {
                if let Err(error) = result {
                    self.note
                        .draft
                        .report(format!("Could not open a new draft — {error}"));
                    return Ok(WindowAction::Refresh);
                }
                return Ok(WindowAction::Keep);
            }
            InputWindowEvent::Opened if !self.bound => {
                let owner = handle.clone();
                let new = view
                    .document
                    .find_id(view.root, "new")
                    .ok_or("missing New draft command")?;
                view.document.listen(new, "click", false, move |_| {
                    owner.send(Message::NewDraft);
                });
                let owner = handle.clone();
                files::bind_commands(view, move |command| {
                    owner.send(Message::FileCommand(command));
                });
                let owner = handle.clone();
                files::bind_confirmation(view, move |choice| {
                    owner.send(Message::Decision(choice));
                });
                self.bound = true;
                return window_event(
                    event,
                    Role::Editor,
                    view,
                    handle,
                    &self.print,
                    &self.observer,
                );
            }
            InputWindowEvent::Message(Message::FileCommand(dialog)) if view.modal().is_none() => {
                view.close_popup()?;
                self.note.request(dialog)
            }
            InputWindowEvent::Message(Message::FileCommand(_)) => None,
            InputWindowEvent::Message(Message::CloseRequested) => self.note.close(),
            InputWindowEvent::Message(Message::Decision(choice)) => {
                if view.modal() != view.document.find_id(view.root, "unsaved") {
                    return Ok(WindowAction::Keep);
                }
                view.close_modal()?;
                self.note.resolve(choice)
            }
            InputWindowEvent::FileRejected { dialog, reason } => {
                eprintln!("Could not start {dialog:?}: {reason}");
                self.note
                    .selected(silvan::FileSelection { dialog, path: None })
            }
            InputWindowEvent::File(mut selection) => {
                if view.modal().is_some() {
                    selection.path = None;
                }
                self.note.selected(selection)
            }
            InputWindowEvent::Message(Message::FileFinished(result)) => self.note.finish(result),
            _ => {
                return window_event(
                    event,
                    Role::Editor,
                    view,
                    handle,
                    &self.print,
                    &self.observer,
                );
            }
        };
        let Some(mut task) = task else {
            return Ok(WindowAction::Keep);
        };
        if let Some(probe) = &mut self.save_probe {
            task = probe.observe(task, &mut self.note, view, &self.observer)?;
        }
        task.update_view(view)?;
        match task {
            files::FileTask::Close => return Ok(WindowAction::Close),
            files::FileTask::Pick(dialog, suggested) => {
                handle.pick_file(dialog, suggested);
            }
            files::FileTask::Work(job) => {
                let owner = handle.clone();
                std::thread::spawn(move || {
                    owner.send(Message::FileFinished(job.run()));
                });
            }
            _ => {}
        }
        Ok(WindowAction::Refresh)
    }
}

fn main() -> silvan::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let app = App::new()
        .size(420, 530)
        .font_registry(passage::fonts()?)
        .icon("leaf", svg_file!("../../assets/leaf.svg"));
    #[cfg(all(feature = "devtools", feature = "hot-reload"))]
    if let [flag, order] = args.as_slice()
        && flag == "--runtime-smoke"
    {
        return runtime::run(app.stylesheet(css_file!("workspace.css")), order);
    }
    let usage = "usage: editor_preview [--smoke editor-first|preview-first | --watch FILE (requires hot-reload)]";
    let (app, first) = match args.as_slice() {
        [] => (app.stylesheet(css_file!("workspace.css")), None),
        [flag, order] if flag == "--smoke" => (
            app.stylesheet(css_file!("workspace.css")),
            Some(Role::parse(order)?),
        ),
        #[cfg(feature = "hot-reload")]
        [flag, path] if flag == "--watch" => (app.watch_stylesheet(path), None),
        _ => return Err(usage.into()),
    };
    #[cfg(feature = "hot-reload")]
    let live = first.map(|_| smoke::LiveFile::new()).transpose()?;
    let (tx, rx) = std::sync::mpsc::channel();
    let observer = first.map(|_| tx);
    let mut windows = app.windows::<Message>()?;
    let mut textures = ExternalTextures::new();
    let generations = Rc::new(Cell::new(0));
    let count = generations.clone();
    let texture = textures.register(TextureAlpha::Straight, move |device, queue| {
        let view = texture::contours(device, queue)?;
        count.set(count.get() + 1);
        Ok(view)
    });
    windows.set_external_textures(textures);
    let print = Rc::new(Print {
        texture,
        generations,
    });
    let reading_print = print.clone();
    let reading_observer = observer.clone();
    let copy = signal(passage::TEXT.to_owned());
    let status = signal("Original draft".to_owned());
    let (revision_text, revision_status) = (copy.clone(), status.clone());
    let mut latest = 0;
    let preview = windows.open(
        |app| app.title("Silvan · Reading copy").size(470, 460),
        || preview(copy, status),
        move |event, view, handle| {
            if let InputWindowEvent::Message(Message::Revision {
                number,
                text,
                words,
            }) = event
            {
                if number <= latest {
                    return Ok(WindowAction::Keep);
                }
                latest = number;
                revision_status.set(format!("Revision {number} · {words} words"));
                smoke::notify(&reading_observer, Notice::Published(words));
                revision_text.set(text);
                return Ok(WindowAction::Refresh);
            }
            window_event(
                event,
                Role::Preview,
                view,
                handle,
                &reading_print,
                &reading_observer,
            )
        },
    )?;
    let mut document = Editor {
        note: files::Note::new(passage::TEXT),
        preview: preview.clone(),
        print,
        observer,
        opener: windows
            .opener()
            .with_close_handler(|| Message::CloseRequested),
        bound: false,
        save_probe: first.map(|_| smoke::SaveProbe::new()).transpose()?,
        #[cfg(all(feature = "devtools", feature = "hot-reload"))]
        trace: None,
    };
    let editor_view = document.root();
    let editor = windows.open(
        |app| {
            let app = app.title("Silvan · Field notes");
            #[cfg(feature = "hot-reload")]
            if let Some(file) = &live {
                return app.watch_stylesheet(&file.0);
            }
            app
        },
        || editor_view,
        move |event, view, handle| document.event(event, view, handle),
    )?;
    windows.on_close_requested(&editor, || Message::CloseRequested)?;
    if let Some(first) = first {
        std::thread::scope(|s| -> silvan::Result<()> {
            let monitor = s.spawn(move || {
                let result = smoke::verify(
                    &editor,
                    &preview,
                    rx,
                    first,
                    #[cfg(feature = "hot-reload")]
                    live.as_ref(),
                );
                editor.close();
                preview.close();
                result
            });
            windows.run()?;
            monitor
                .join()
                .map_err(|_| "window verification panicked")??;
            Ok(())
        })
    } else {
        windows.run()
    }
}
