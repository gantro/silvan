# Virtual lists and tables

Use the `macros` feature to display large collections without mounting every row. Give the container a definite height and each row a fixed height in logical pixels, including spacing. Choose a small overscan to keep nearby rows ready for scrolling.

## Validate record IDs before importing

An `html!` loop such as `for id in rows.get() { ... }` requires unique keys. Duplicate keys panic when Silvan reconciles the children during mounting or a later flush. The `virtual_table` builder checks its initial keys and returns `Err` on duplicates. Handle that error before replacing a mounted view.

For a keyed loop, validate the entire incoming batch before publishing it. This example replaces the order of task IDs. If a task also has imported data, stage that data alongside the IDs until validation succeeds.

```rust
use silvan::Signal;
use std::collections::HashSet;

fn import(rows: &Signal<Vec<u64>>, incoming: Vec<u64>) -> Result<(), u64> {
    let mut seen = HashSet::new();
    for &id in &incoming {
        if !seen.insert(id) {
            return Err(id);
        }
    }
    rows.set(incoming);
    Ok(())
}
```

On error, show the duplicate ID alongside the current view. Leaving the signal alone preserves the mounted rows, keyboard focus, pending edits and undo history. For an append, check the combined old and new IDs. Use durable record IDs so a successful reorder can retain the same controls.

## Fixed-height lists

`virtual_list` returns a scrolling view and its controller. Bind a separate controller to each mounted list. The controller follows normal wheel, touch, focus-reveal and resize updates. Scrolling preserves IDs in overlapping rows. Leaving the mounted range releases a row's handlers, effects and local editor state. Keep persistent row data in the application model. Rows are keyed by index and each row must occupy the declared height, including spacing.

With a `Document` named `document` and a `LayoutTree` named `layout`, mount and bind the list as follows.

```rust
use silvan::{InputView, TextRenderMode, html, virtual_list};

let (rows, controller) = virtual_list(100_000, 20.0, 2, |index| {
    html! { <div style="height:20px">{index}</div> }
})?;
let root = document.mount(rows);
let mut view = InputView::new(document, root, layout, [360., 400.], TextRenderMode::Raster)?;
view.bind_virtual_list(root, controller)?;
view.set_virtual_list_count(root, 80_000)?;
```

Two spacer boxes preserve total scroll extent. A 400-pixel viewport, 20-pixel rows and two overscan rows on each side retain 24 rows at an aligned interior offset. A fractional offset can expose one additional partial row.

## Sortable tables

The [field note index](../examples/README.md#field-note-index) displays 100,000 records. Run it from the workspace root.

```sh
cargo run --locked -p silvan --example note_index
```

Use `virtual_table` with a label, unique `u64` keys, `TableColumn` widths, row height, overscan, a comparator and a cell factory. The comparator receives a zero-based column index and two record keys. The factory returns a `td` view for one key and column. The returned view already carries its controller. Mount the view directly and keep the returned controller to inspect or change table state.

Keep edits in application state keyed by record ID. Sorting keeps visible cells mounted when possible. When a row returns after scrolling out of the mounted range, the factory builds its cells from the stored record. Use the controller to inspect the selected key, active position, current order and mounted range.
