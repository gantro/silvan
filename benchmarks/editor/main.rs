//! Each invocation measures the same edit twice on two real, retained application windows.
#[path = "../../examples/multilingual/passage.rs"]
mod passage;

use Counter::*;
use silvan::{Counter, Image, InputEvent, Presentation, Property, Value, prelude::*};
use std::{
    io::Write,
    path::Path,
    sync::{Arc, mpsc},
    time::{Duration, Instant},
};

const WIDTH: u32 = 420;
const HEIGHT: u32 = 320;
const BASE: &str = "#note { padding-left: 0px }";
const SAVED: &str = "#note { padding-left: 8px }";
const COUNTERS: [(Counter, &str); 12] = [
    (NodesVisited, "nodes_visited"),
    (NodesRestyled, "nodes_restyled"),
    (ParagraphsShaped, "paragraphs_shaped"),
    (LayoutPasses, "layout_passes"),
    (StylesheetsCompiled, "stylesheets_compiled"),
    (InstanceAllocations, "instance_allocations"),
    (InstanceBytes, "instance_bytes"),
    (RasterBytes, "raster_bytes"),
    (SlugBytes, "slug_bytes"),
    (ImageBytes, "image_bytes"),
    (GradientBytes, "gradient_bytes"),
    (UniformBytes, "uniform_bytes"),
];
type Counts = [u64; COUNTERS.len()];
fn counts() -> Counts {
    COUNTERS.map(|(counter, _)| counter.read())
}

#[derive(Clone, Copy, PartialEq)]
enum Edit {
    Color,
    Text,
    Resize,
    Stylesheet,
}
impl Edit {
    fn parse(name: &str) -> silvan::Result<Self> {
        Ok(match name {
            "color" => Self::Color,
            "grapheme" => Self::Text,
            "resize" => Self::Resize,
            "stylesheet" => Self::Stylesheet,
            _ => return Err(format!("unknown editor workload {name}").into()),
        })
    }
}

enum Action {
    FocusDraft,
    Apply(bool),
}

fn document(accent: Signal<bool>) -> View {
    // Main, textarea, paragraph and text, two images, a structural fragment and 993 leaves.
    html! {
        <main><textarea id="draft" value={passage::TEXT}/>
        <p id="note" class={move || if accent.get() { "accent" } else { "" }}>{passage::TEXT}</p>
        <img src="chip"/><img src="leaf"/>
        for _key in 0..993 { html! { <div/> } }
        </main>
    }
}

fn settled(
    handles: &[WindowHandle<Action>; 2],
    after: u64,
    target_width: Option<u32>,
) -> silvan::Result<[Presentation; 2]> {
    let start = Instant::now();
    while start.elapsed() < Duration::from_secs(20) && handles.iter().all(WindowHandle::is_open) {
        if let [Some(editor), Some(peer)] = handles.each_ref().map(WindowHandle::last_presentation)
            && editor.frames > after
            && target_width.is_none_or(|w| {
                (f64::from(editor.physical_size[0]) - f64::from(w) * editor.scale).abs() <= 1.
            })
            && editor.at.max(peer.at).elapsed() >= Duration::from_millis(350)
        {
            return Ok([editor, peer]);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let observed = handles.each_ref().map(|window| {
        window
            .last_presentation()
            .map(|p| (p.frames, p.physical_size, p.scale))
    });
    Err(format!("timed out waiting for two settled windows after editor frame {after}, requested width {target_width:?}, last presentations {observed:?}").into())
}

fn report(
    phase: &str,
    start: Instant,
    before: Counts,
    old_frames: [u64; 2],
    panes: &[Presentation; 2],
) {
    for ((counter, name), old) in COUNTERS.into_iter().zip(before) {
        println!("metric\t{phase}.{name}\t{}", counter.read() - old);
    }
    for ((pane, old), name) in panes.iter().zip(old_frames).zip(["editor", "preview"]) {
        println!("metric\t{phase}.{name}_frames\t{}", pane.frames - old);
    }
    let end = if phase == "mount" {
        panes[0].at.max(panes[1].at)
    } else {
        panes[0].at
    };
    println!(
        "metric\t{phase}.present_ms\t{}",
        (end - start).as_secs_f64() * 1000.
    );
}

fn measure(
    edit: Edit,
    path: &Path,
    handles: &[WindowHandle<Action>; 2],
    applied: &mpsc::Receiver<bool>,
    start: Instant,
    initial: Counts,
) -> silvan::Result<()> {
    let mut panes = settled(handles, 0, None)?;
    report("mount", start, initial, [0; 2], &panes);
    for (name, pane) in ["editor", "preview"].into_iter().zip(&panes) {
        println!("meta\t{name}_scale\t{}", pane.scale);
        println!("meta\t{name}_backend\t{:?}", pane.adapter.backend);
        println!("meta\t{name}_adapter\t{}", pane.adapter.name);
        println!(
            "meta\t{name}_driver\t{} {}",
            pane.adapter.driver, pane.adapter.driver_info
        );
    }
    if edit == Edit::Text {
        if !handles[0].send(Action::FocusDraft) {
            return Err("editor closed".into());
        }
        panes = settled(handles, panes[0].frames, None)?;
    }
    for (phase, changed) in [("cold", true), ("restore", false), ("warm", true)] {
        let old = panes.each_ref().map(|p| p.frames);
        let before = counts();
        let start = Instant::now();
        let width = if changed { 320 } else { WIDTH };
        match edit {
            Edit::Resize => {
                if !handles[0].request_inner_size([width, HEIGHT]) {
                    return Err("editor closed".into());
                }
            }
            Edit::Stylesheet => {
                let next = path.with_extension("tmp");
                let css = if changed { SAVED } else { BASE };
                std::fs::File::create_new(&next)?.write_all(css.as_bytes())?;
                std::fs::rename(next, path)?;
            }
            _ => {
                if !handles[0].send(Action::Apply(changed)) {
                    return Err("editor closed".into());
                }
            }
        }
        if edit != Edit::Resize
            && applied
                .recv_timeout(Duration::from_secs(10))
                .map_err(silvan::Error::application)?
                != changed
        {
            return Err("the editor applied a different change".into());
        }
        panes = settled(handles, old[0], (edit == Edit::Resize).then_some(width))?;
        if panes[1].frames != old[1] {
            return Err(format!("{phase} redrew the settled preview").into());
        }
        if phase != "restore" {
            report(phase, start, before, old, &panes);
        }
    }
    Ok(())
}

fn main() -> silvan::Result<()> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let [name, path] = args.as_slice() else {
        return Err("expected workload and a new temporary stylesheet path".into());
    };
    let edit = Edit::parse(name.to_str().ok_or("invalid workload")?)?;
    let path = Path::new(path);
    // The runner supplies a fresh path for each process.
    std::fs::File::create_new(path)?.write_all(BASE.as_bytes())?;
    let initial = counts();
    let start = Instant::now();
    let sheet = css!(
        r#"
        main { background-image: linear-gradient(white, ivory) }
        p, textarea { font-family: Inter, 'Noto Sans Hebrew'; font-size: 20px }
        p.accent { color: blue }
        img { width: 12px; height: 12px }
    "#
    );
    let app = App::new()
        .size(WIDTH, HEIGHT)
        .font_registry(passage::fonts()?)
        .image(
            "chip",
            Arc::new(Image::from_rgba8(1, 1, vec![0, 100, 80, 255])?),
        )
        .icon("leaf", svg_file!("../../assets/leaf.svg"))
        .stylesheet(sheet);
    let mut windows = app.windows()?;
    let accent = signal(false);
    let view_accent = accent.clone();
    let (ack, applied) = mpsc::channel();
    let editor = windows.open(
        |app| app.title("Silvan benchmark editor").watch_stylesheet(path),
        move || document(view_accent),
        move |event, view, _| {
            match event {
                InputWindowEvent::Opened => {
                    let nodes = view.document.subtree(view.root).len();
                    if nodes != 1000 {
                        return Err(format!("expected 1000 editor nodes, found {nodes}").into());
                    }
                    println!("meta\teditor_nodes\t{nodes}");
                }
                InputWindowEvent::Message(Action::FocusDraft) => {
                    let draft = view.document.find_id(view.root, "draft").unwrap();
                    view.focus_node(draft)?;
                    return Ok(WindowAction::Replace(view.scene(Color([255; 4]))));
                }
                InputWindowEvent::Message(Action::Apply(changed)) => {
                    let redraw = match edit {
                        Edit::Color => {
                            let note = view.document.find_id(view.root, "note").unwrap();
                            accent.set(changed);
                            if view.document.flush() != [note] {
                                return Err("expected only the paragraph class to change".into());
                            }
                            view.refresh()?;
                            let blue = Color([0, 0, 255, 255]);
                            if (view.layout.style(note).unwrap().color() == blue) != changed {
                                return Err("unexpected computed paragraph color".into());
                            }
                            WindowAction::Replace(view.scene(Color([255; 4])))
                        }
                        Edit::Text => {
                            let draft = view.document.find_id(view.root, "draft").unwrap();
                            // Shin plus shin dot is one extended grapheme.
                            let event = if changed {
                                InputEvent::Commit("שׁ".into())
                            } else {
                                InputEvent::Key {
                                    key: "Backspace".into(),
                                    pressed: true,
                                    repeat: false,
                                    modifiers: Default::default(),
                                    text: None,
                                }
                            };
                            view.handle(event)?;
                            let expected = if changed {
                                format!("{}שׁ", passage::TEXT)
                            } else {
                                passage::TEXT.into()
                            };
                            if view.editor(draft).unwrap().value() != expected {
                                return Err("unexpected committed draft".into());
                            }
                            WindowAction::Replace(view.scene(Color([255; 4])))
                        }
                        _ => return Err("unexpected document mutation".into()),
                    };
                    ack.send(changed).map_err(|e| e.to_string())?;
                    return Ok(redraw);
                }
                InputWindowEvent::StylesheetReloaded => {
                    let id = view.document.find_id(view.root, "note").unwrap();
                    let Some(Value::Length(padding, silvan::Unit::Px)) = view
                        .layout
                        .style(id)
                        .and_then(|s| s.get(&Property::PaddingLeft))
                    else {
                        return Err("missing reloaded padding".into());
                    };
                    ack.send(*padding == 8.).map_err(|e| e.to_string())?;
                }
                InputWindowEvent::StylesheetError(error) => return Err(error.into()),
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    let peer = windows.open(
        |app| app.title("Silvan benchmark preview"),
        || html! {<main><p>{passage::TEXT}</p></main>},
        |_, _, _| Ok(WindowAction::Keep),
    )?;
    std::thread::scope(|s| -> silvan::Result<()> {
        let worker = s.spawn(move || {
            let handles = [editor, peer];
            let result = measure(edit, path, &handles, &applied, start, initial);
            for h in handles {
                h.close();
            }
            result
        });
        windows.run()?;
        worker.join().expect("benchmark worker panicked")
    })
}
