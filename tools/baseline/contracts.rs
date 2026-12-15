//! Behavioral baseline. An expected panic is isolated in a throwaway document.
#[path = "examples/counter/component.rs"]
mod counter;
#[path = "examples/gantt/planner.rs"]
mod planner;
use silvan::{prelude::*, *};

fn expect_panic(f: impl FnOnce(), message: &str) {
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    let error = std::panic::catch_unwind(std::panic::AssertUnwindSafe(f));
    std::panic::set_hook(hook);
    let error = error.expect_err("0.4.1 failure changed");
    let text = error
        .downcast_ref::<String>()
        .map(String::as_str)
        .or_else(|| error.downcast_ref::<&str>().copied())
        .unwrap();
    assert!(text.contains(message), "unexpected panic: {text}");
}

struct Leaf;
impl CustomElement for Leaf {
    fn measure(&self, _: MeasureConstraints) -> [f32; 2] {
        [0.; 2]
    }
    fn paint(&self, _: [f32; 2], _: &mut Vec<PaintCommand>) {}
}

fn main() -> silvan::Result<()> {
    let mut counter = counter::app()?.mount(counter::counter)?;
    let button = counter.document.find_id(counter.root, "increment").unwrap();
    counter.document.click(button);
    let value = counter.document.find_id(counter.root, "value").unwrap();
    assert!(
        counter
            .document
            .subtree(value)
            .iter()
            .any(|id| counter.document.node(*id).unwrap().text() == Some("1"))
    );
    let _ = counter.scene(counter::PAPER);
    let (root, table) = planner::build()?;
    let gantt = planner::app()?.mount(|| root)?;
    assert_eq!(table.selected(), Some(1));
    assert!(gantt.document.find_id(gantt.root, "bar-1").is_some());

    let duplicate = validate_keys([2, 1, 2]).unwrap_err();
    assert_eq!((duplicate.first_index, duplicate.duplicate_index), (0, 2));
    expect_panic(
        || {
            Document::new().mount(html! {<main>for i in [1,1] { html!{<p>{i}</p>} }</main>});
        },
        "duplicate key",
    );
    let mut doc = Document::new();
    let data = signal(vec![1, 2]);
    let read = data.clone();
    let id = doc.mount(html! {<main>for i in read.get() { html!{<p>{i}</p>} }</main>});
    assert!(!doc.listen(id, "typo", false, |_| {}));
    assert!(doc.listen(id, "click", false, |e| e.prevent_default()));
    assert!(!doc.dispatch(id, "click", EventData::None));
    data.set(vec![2, 1, 2]);
    expect_panic(
        || {
            doc.flush();
        },
        "duplicate key",
    );
    expect_panic(
        || {
            Value::Layers(vec![]).layer(0);
        },
        "zero",
    );
    expect_panic(
        || {
            html! {<div><p/></div>}.with_custom_element(Leaf);
        },
        "custom elements require an empty element",
    );
    let field = ValidatedInput::number(1., None, None, 1.)?;
    assert!(html! {<div><p/></div>}.with_validation(&field).is_err());
    let list = VirtualList::new(2, 24., 1)?;
    list.window().set(RowWindow {
        rows: 5..7,
        before: 0.,
        after: 0.,
    });
    assert_eq!(list.window().get().rows, 5..7);
    println!(
        "Counter and Gantt mounted. Unknown listener rejected. Four panics and writable row range remain for milestone 2."
    );
    Ok(())
}
