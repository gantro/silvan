use ui::prelude::*;
use ui::{DisplayList, Outline, PaintCommand, Rect, SceneEvent, WindowAction};

fn component() -> View {
    let count = signal(0);
    let read = count.clone();
    html_file!(
        "view.html",
        value = move || read.get(),
        label = "Count",
        locked = false,
        increment = move |_| count.update(|n| *n += 1)
    )
}

fn icon() -> Outline {
    svg_file!("icon.svg")
}

fn main() -> ui::Result<()> {
    let button = component();
    let panel = html! { <section>child { button }</section> };
    let mut document = Document::new();
    let shell = document.mount(html_file!("shell.html", panel = panel));
    let nested = document
        .subtree(shell)
        .into_iter()
        .find(|&id| document.node(id).unwrap().tag() == Some("button"))
        .unwrap();
    assert_eq!(document.click(nested).len(), 1);
    assert!(document.unmount(shell));
    assert!(document.node(nested).is_none());

    let first = component();
    let second = component();
    assert!(std::ptr::eq(first.template(), second.template()));
    let font = Font::from_bytes(include_bytes!("font.ttf").to_vec(), 0)?;
    let mut view = App::new()
        .font(font)
        .stylesheet(css_file!("style.css"))
        .mount(|| first)?;
    let width = view.layout.bounds(view.root).unwrap().width;
    let doc = &mut view.document;
    let other = doc.mount(second);
    let value = |doc: &Document, root| {
        let span = doc.node(root).unwrap().children().iter().copied()
            .find(|&id| doc.node(id).unwrap().tag() == Some("span")).unwrap();
        doc.node(span).unwrap().children()[0]
    };
    let a = value(doc, view.root);
    let b = value(doc, other);
    assert_eq!(doc.node(view.root).unwrap().attribute("disabled"), None);
    assert_eq!(doc.click(view.root), [a]);
    assert_eq!(doc.node(a).unwrap().text(), Some("1"));
    assert_eq!(doc.node(b).unwrap().text(), Some("0"));
    assert_eq!(
        doc.node(view.root).unwrap().attribute("title"),
        Some("Count")
    );
    let id = doc.node(view.root).unwrap().attribute("id").unwrap();
    let path = icon();
    assert_eq!(path, icon());
    assert!(path.slug_bands().is_some());
    println!("{id} {width} {}", path.bounds().width);

    let inline = svg!(
        r#"<svg viewBox="0 0 16 16"><path fill-rule="evenodd" d="M1 1H15V15H1Z M5 5H11V11H5Z"/></svg>"#
    );
    let ink = Color([0, 0, 0, 255]);
    let scene = DisplayList {
        clear: Color([255; 4]),
        commands: vec![
            PaintCommand::FillPath(Rect::new(0., 0., 16., 16.), path, ink),
            PaintCommand::FillPath(Rect::new(16., 0., 16., 16.), inline, ink),
        ],
    };
    match std::env::args().nth(1).as_deref() {
        #[cfg(feature = "pixels")]
        Some("--pixels") => {
            let mut renderer = ui::OffscreenRenderer::new(&scene)?;
            let pixels = renderer.render(32, 16, 1.)?;
            let red = |x: usize, y: usize| pixels[(y * 32 + x) * 4];
            for x in [0, 16] {
                assert_eq!((red(x, 0), red(x + 2, 2), red(x + 8, 8)), (255, 0, 255));
            }
        }
        Some("--present") => {
            let mut presented = false;
            ui::run_window("Silvan compiled icons", [64, 48], scene, |event| {
                if matches!(event, SceneEvent::Presented) {
                    presented = true;
                    WindowAction::Close
                } else {
                    WindowAction::Keep
                }
            })?;
            assert!(presented);
        }
        None => {}
        Some(arg) => panic!("unknown test argument {arg}"),
    }
    Ok(())
}
