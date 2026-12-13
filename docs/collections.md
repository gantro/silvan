# Virtual lists and tables

Use the `macros` feature to display large collections without mounting every row. Give the container a definite height and each row a fixed height in logical pixels, including spacing. Choose a small overscan to keep nearby rows ready for scrolling.

## Validate record IDs before importing

An `html!` loop such as `for id in rows.get() { ... }` requires unique keys. Duplicate keys panic when Silvan reconciles the children during mounting or a later flush. The `virtual_table` builder and `VirtualTable::replace_keys` both return `Err` on duplicates.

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

### Insert, filter and restore records

Pass the complete set of desired IDs to `table.replace_keys(keys)`. For example, a filter can pass the matching IDs and later restore the original IDs. Make new records available to the comparator before calling the method. An active sort applies to the new set in the same direction. Without a sort, the supplied order determines the rows.

```rust
use silvan::{InputView, VirtualTable};

fn show_tasks(
    view: &mut InputView<'_>,
    table: &VirtualTable,
    keys: Vec<u64>,
) -> Result<(), String> {
    table.replace_keys(keys)?;
    view.refresh()
}
```

Refresh the owning view after changing the model outside input dispatch. The refresh clamps scrolling and updates the mounted rows and accessible row count, which includes the header. A key that stays mounted keeps its cell IDs. Removing the selected record clears selection. Removing the active record moves focus within the grid to the same column's header. An empty table still supports header navigation and sorting.

A duplicate ID or non-finite total height returns an error before changing the table. Application data remains the caller's responsibility. Keep the previous data available until the table accepts an import.

The table shows a vertical scrollbar only when the rows exceed the body height and a horizontal scrollbar only when the columns exceed the available width. Classic scrollbars reserve space while visible. Overlay scrollbars leave the body size unchanged.

### Align an overlay to a row

Read `table.viewport()` inside a reactive binding to follow partial-row scrolling. It returns one `TableViewport` for the last settled layout. Before the first refresh it is empty.

| Field | Meaning |
|---|---|
| `body` | Visible content rectangle in logical window pixels, excluding the header and reserved scrollbar space |
| `offset` | Horizontal scroll of the outer table and vertical scroll of the inner body, in logical pixels |
| `rows` | Half-open range of mounted indices in sorted order, including overscan |
| `keys` | IDs in that same range and order |

For an untransformed table with the full body in view, compute the top of a mounted task in window coordinates as follows. Clip the overlay to `body`, since a mounted row may be partially or fully outside it.

```rust
use silvan::VirtualTable;

fn task_top(table: &VirtualTable, key: u64, row_height: f32) -> Option<f32> {
    let frame = table.viewport();
    let i = frame.keys.iter().position(|&id| id == key)?;
    Some(frame.body.y + (frame.rows.start + i) as f32 * row_height - frame.offset[1])
}
```

With 24 px rows and a 24 px header, the third task moves from y = 23 to y = 18 when the body scrolls from 49 to 54 px. The [overlay test](../tests/virtual_table/editable.rs) shows this update while `window().rows` and `visible_keys()` stay unchanged. Use those two methods when only membership and spacer heights matter.

### Pin the name column

Call `table.set_first_column_pinned(true)` before mounting or before a refresh. The first fixed track and its header stay at the left edge. Other tracks scroll behind that boundary and are clipped there for painting, hit testing and accessibility. Keyboard navigation reveals a cell in the remaining space. Pass `false` to restore the default scrolling behavior.

For a custom timeline cell, set its size to fill the track, for example `width:480px;height:24px`. A `CustomElement` can otherwise use its intrinsic size. The pointer arrives in local content coordinates, so a bar starting at x = −50 receives x = 160 for a window click at x = 110. Silvan already accounts for the horizontal scroll.

When every drag position can be computed from the initial press, a custom element can return `true` from `coalesce_mouse_moves()`. The desktop host keeps the latest captured mouse position until redraw or the next ordered event, including button release. A `pointermove` listener on the element or an ancestor keeps every sample. Coalescing is off by default. Leave it off for freehand drawing. Touch and direct `InputView::handle` calls always deliver individual moves.

## Gantt starter

Run the [Gantt example](../examples/gantt/main.rs) from a checkout or the extracted source kit.

```sh
cargo run --locked -p silvan --example gantt
```

The [view](../examples/gantt/planner.rs) embeds Inter from `assets/fonts/InterVariable.ttf`. The [font notice](../assets/fonts/Inter-LICENSE) ships with the kit and is available with `-- --font-license`.

1. Select a task and edit its name, dates and completion. Type dates as `YYYY-MM-DD`. The [schedule](../examples/gantt/schedule.rs) accepts June 1 through July 31, 2026, including both endpoints. **Apply** checks the whole draft. Try June 31 or a finish before the start. The error appears below the editor and the bar stays put. **Reset** restores the saved fields.
2. Drag the [bar](../examples/gantt/bar.rs) to the right by 30 logical pixels. At 10 px per day, June 2–8 becomes June 5–11. The bar follows the pointer continuously, and its date label previews the nearest whole day. Release snaps the bar to that day and commits once. Escape and pointer cancellation discard the preview. With focus in the grid, Shift+Left and Shift+Right move a day at a time. Use **Undo** or Ctrl+Z (Command+Z on macOS) in the grid to reverse an edit. Text fields keep their own undo history.
3. Add tasks and sort by **Task** or **Start date**. Press Enter or Space on a header to sort from the keyboard. The table pins names and scrolls the week labels with the timeline. Each bar is a custom table cell, so it stays in its task’s row even during a partial scroll.

The in-memory map owns each task, draft and completion flag by ID. The selected ID drives the editor. Sorting changes row positions, and scrolling can destroy and recreate a cell. The [integration tests](../tests/gantt.rs) check that the new cell announces the same name, dates and completion and that the selected task survives.
