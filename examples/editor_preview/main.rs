#[path = "../multilingual/passage.rs"]
mod passage;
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
    Revision {
        number: u64,
        text: String,
        words: usize,
    },
    Check(Check),
}

fn editor(preview: WindowHandle<Message>) -> View {
    let draft = signal(passage::TEXT.to_owned());
    let edited = draft.clone();
    let mut number = 0;
    html_file!(
        "editor.html",
        initial = passage::TEXT,
        edit = move |event| edited.set(event.value().unwrap_or_default().to_owned()),
        publish = move |_| {
            number += 1;
            let number = number;
            let text = draft.get();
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
) -> Result<WindowAction, String> {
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
        InputWindowEvent::ThemeChanged => {
            smoke::notify(observer, Notice::Theme(role, view.layout.theme()))
        }
        #[cfg(feature = "hot-reload")]
        InputWindowEvent::StylesheetReloaded => smoke::notify(observer, Notice::Reloaded(role)),
        #[cfg(feature = "hot-reload")]
        InputWindowEvent::StylesheetError(err) => {
            smoke::notify(observer, Notice::CssError(role, err))
        }
    }
    Ok(WindowAction::Keep)
}

fn main() -> silvan::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let app = App::new()
        .size(420, 430)
        .font_registry(passage::fonts()?)
        .icon("leaf", svg_file!("../../assets/leaf.svg"));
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
    let target = preview.clone();
    let editor = windows.open(
        |app| {
            let app = app.title("Silvan · Field notes");
            #[cfg(feature = "hot-reload")]
            if let Some(file) = &live {
                return app.watch_stylesheet(&file.0);
            }
            app
        },
        || editor(target),
        move |event, view, handle| {
            window_event(event, Role::Editor, view, handle, &print, &observer)
        },
    )?;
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
