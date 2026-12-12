//! CPU-only counterpart to the two-window editor benchmark.
use silvan::{
    Cascade, Counter, Document, Font, InputEvent, InputView, LayoutTree, Modifiers, TextRenderMode,
    control_stylesheet, css, html,
};
use std::time::Instant;

fn key(name: &str) -> InputEvent {
    InputEvent::Key {
        key: name.into(),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::default(),
        text: None,
    }
}

fn measure(lines: usize, editing: bool) -> silvan::Result<()> {
    let text = vec!["Field note."; lines].join("\n");
    let len = text.len();
    let mut doc = Document::new();
    let root = doc.mount(html! {<textarea value={text}/>});
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let style = css!("textarea { font-size:19px; width:372px; height:110px }");
    let layout = LayoutTree::new(Cascade::new(&[control_stylesheet()], &[style]), font);
    let mut view = InputView::new(doc, root, layout, [420., 320.], TextRenderMode::Raster)?;
    assert!(view.focus_node(root)?);
    let mut times = Vec::with_capacity(64);
    let (mut shapes, mut reflows) = (0, 0);
    for i in 0..68 {
        let first = i % 2 == 0;
        let event = match (editing, first) {
            (true, true) => InputEvent::Commit("x".into()),
            (true, false) => key("Backspace"),
            (false, true) => key("ArrowLeft"),
            (false, false) => key("ArrowRight"),
        };
        let shaped = Counter::ParagraphsShaped.read();
        let flowed = Counter::ParagraphsReflowed.read();
        let start = Instant::now();
        view.handle(event)?;
        let elapsed = start.elapsed();
        let editor = view.editor(root).unwrap();
        let length = len + usize::from(editing && first);
        assert_eq!(editor.value().len(), length);
        assert_eq!(editor.caret(), length - usize::from(!editing && first));
        if i >= 4 {
            times.push(elapsed);
            shapes = shapes.max(Counter::ParagraphsShaped.read() - shaped);
            reflows = reflows.max(Counter::ParagraphsReflowed.read() - flowed);
        }
    }
    times.sort_unstable();
    println!(
        "metric\t{lines}.p95_us\t{:.3}",
        times[60].as_secs_f64() * 1e6
    );
    println!("metric\t{lines}.max_shapes\t{shapes}");
    println!("metric\t{lines}.max_reflows\t{reflows}");
    Ok(())
}

fn main() -> silvan::Result<()> {
    let editing = match std::env::args().nth(1).as_deref() {
        Some("edit") => true,
        Some("caret") => false,
        _ => return Err("expected edit or caret".into()),
    };
    for lines in [1, 100, 1000] {
        measure(lines, editing)?;
    }
    Ok(())
}
