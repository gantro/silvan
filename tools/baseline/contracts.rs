//! Downstream migration checks for the original 0.4.1 failure cases.
#[path = "examples/counter/component.rs"]
mod counter;
#[path = "examples/gantt/planner.rs"]
mod planner;
use silvan::{prelude::*, *};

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
    let mut doc = Document::new();
    let conflict = doc
        .try_mount(html! {<main>for i in [1,1] { html!{<p>{i}</p>} }</main>})
        .unwrap_err();
    assert!(doc.node(conflict.fragment).is_none());
    assert_eq!((conflict.first_index, conflict.duplicate_index), (0, 1));
    let data = signal(vec![1, 2]);
    let read = data.clone();
    let id = doc.mount(html! {<main>for i in read.get() { html!{<p>{i}</p>} }</main>});
    assert!(!doc.listen(id, "typo", false, |_| {}));
    assert!(doc.listen(id, "click", false, |e| e.prevent_default()));
    assert!(!doc.dispatch(id, "click", EventData::None));
    data.set(vec![2, 1, 2]);
    let old = doc.subtree(id);
    let conflict = doc.try_flush().unwrap_err();
    assert_eq!((conflict.first_index, conflict.duplicate_index), (0, 2));
    assert_eq!(doc.subtree(id), old);
    data.set(vec![2, 1, 3]);
    assert_eq!(doc.try_flush()?, [conflict.fragment]);
    assert!(Value::Layers(vec![]).layer(0).is_none());
    assert!(html! {<div><p/></div>}.with_custom_element(Leaf).is_err());
    let field = ValidatedInput::number(1., None, None, 1.)?;
    assert!(html! {<div><p/></div>}.with_validation(&field).is_err());
    let list = VirtualList::new(2, 24., 1)?;
    let mut snapshot = list.window();
    snapshot.rows = 5..7;
    assert_ne!(list.window(), snapshot);
    println!("Counter, Gantt, checked mount, retry, custom leaf, layers and snapshots passed.");
    Ok(())
}
