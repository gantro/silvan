//! Retained Rust heap for the three-column application, including its full key index.
use super::{CLEAR, Result, font, heap, metric};
use silvan::{App, InputEvent, TablePosition};
use std::hint::black_box;

#[path = "../../examples/note_index/component.rs"]
mod component;

pub(super) fn measure() -> Result {
    let app = App::new()
        .size(530, 420)
        .font(font()?)
        .stylesheet(component::stylesheet());
    let baseline = heap::live();
    let (table, model) = component::note_index(component::NoteIndexProps { count: 100_000 })?;
    let model_bytes = heap::live() - baseline;
    let mut view = app.mount(|| table)?;
    let mut max_rows = 0;
    let mut max_nodes = 0;
    let mut sampled_bytes = 0;
    for round in 0..64 {
        if round % 16 == 0 {
            model.sort_by_column(1)?;
            model.select(TablePosition {
                record: Some(50_000),
                column: 2,
            });
            view.refresh()?;
        }
        let step = if round % 8 == 0 { 120_005. } else { 28. };
        view.handle(InputEvent::Scroll {
            position: [12., 60.],
            delta: [0., step],
        })?;
        black_box(view.scene(CLEAR));
        let nodes = view.document.subtree(view.root);
        let rows = nodes
            .iter()
            .filter(|&&id| {
                view.document
                    .node(id)
                    .unwrap()
                    .attribute("data-record")
                    .is_some()
            })
            .count();
        assert_eq!(rows, model.window().rows.len());
        max_rows = max_rows.max(rows);
        max_nodes = max_nodes.max(nodes.len());
        drop(nodes);
        sampled_bytes = sampled_bytes.max(heap::live() - baseline);
    }
    // Four overscan rows and at most fifteen partly or fully visible data rows.
    assert!(max_rows <= 19);
    metric("table.model_and_template_bytes", model_bytes as f64);
    metric("table.max_mounted_rows", max_rows as f64);
    metric("table.max_live_nodes", max_nodes as f64);
    metric("table.sampled_retained_heap_bytes", sampled_bytes as f64);
    Ok(())
}
