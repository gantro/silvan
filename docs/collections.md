# Virtual lists and tables

Use the `macros` feature to display large collections without mounting every row. Give the container a definite height and each row a fixed height in logical pixels, including spacing. Choose a small overscan to keep nearby rows ready for scrolling.

## Validate record IDs before importing

An `html!` loop such as `for id in rows.get() { ... }` requires unique keys. Use `silvan::validate_keys` before mounting the initial data or publishing an update. It accepts any iterator of keys implementing `Eq` and `Hash`, including borrowed IDs. It needs no optional features.

Validate the **complete proposed order**. For a replacement, check just the incoming IDs. For an append, include the existing IDs so a new record cannot reuse an old key. The first repeat returns `DuplicateKey<K>` with the key and the two zero-based indices in that order.

```rust
use silvan::{DuplicateKey, Signal, signal, validate_keys};

fn replace(rows: &Signal<Vec<u64>>, next: Vec<u64>) -> Result<(), DuplicateKey<u64>> {
    validate_keys(next.iter().copied())?;
    rows.set(next);
    Ok(())
}

fn append(rows: &Signal<Vec<u64>>, incoming: &[u64]) -> Result<(), DuplicateKey<u64>> {
    let mut next = rows.get();
    next.extend_from_slice(incoming);
    replace(rows, next)
}

fn main() -> silvan::Result<()> {
    let rows = signal(vec![10, 20]);
    let err = append(&rows, &[30, 20]).unwrap_err();
    assert_eq!((err.key, err.first_index, err.duplicate_index), (20, 1, 3));
    assert_eq!(rows.get(), [10, 20]);

    append(&rows, &[30])?;
    replace(&rows, vec![30, 10, 20])?;
    assert_eq!(rows.get(), [30, 10, 20]);
    Ok(())
}
```

For records, pass the same key the loop will use, for example `validate_keys(tasks.iter().map(|task| &task.id))`. Stage the records and any lookup maps until validation succeeds. The helper checks uniqueness only. Callers still validate missing IDs, field values and references between records. Use durable IDs so a reorder retains each record's controls.

In an event handler, catch a rejected import and show the error alongside the current view. Leaving the signal and data unchanged preserves focus, text selection, drafts and undo history. For an append, subtract the previous length from `duplicate_index` to locate the conflict in the incoming batch, assuming the current IDs are unique.

## Recover a rejected loop

The same `html!` syntax works with checked mounting and updates. Validate the
complete candidate order before publishing whenever possible. For a loop over
a signal owned by another component, handle rejection at the document boundary.

```rust
use silvan::{Document, html, signal};

fn main() -> silvan::Result<()> {
    let keys = signal(vec![1, 2]);
    let read = keys.clone();
    let mut doc = Document::new();
    let root = doc.try_mount(html! {
        <ol>for id in read.get() { html! { <li id={id}>{id}</li> } }</ol>
    })?;
    let first = doc.find_id(root, "1").unwrap();
    keys.set(vec![2, 1, 2]);
    let conflict = doc.try_flush().unwrap_err();
    assert_eq!((conflict.first_index, conflict.duplicate_index), (0, 2));
    assert_eq!(doc.find_id(root, "1"), Some(first));
    keys.set(vec![2, 1, 3]);
    doc.try_flush()?;
    assert_eq!(doc.find_id(root, "1"), Some(first));
    Ok(())
}
```

A failed `try_mount` drops the entire attempted view. During reconciliation
each loop checks the order before invoking a factory. New children remain
detached until their nested loops have mounted successfully. A rejected
branch retains its children, handlers and subscriptions. Other bindings in
the batch still run. Application signals, factory side effects and external
data are the caller's responsibility. Correct the source signal to retry.

`KeyConflict` contains zero-based `first_index` and `duplicate_index`, the
template `slot`, the macro call `location` and the loop `fragment`. Failed
initial or nested mounts retire their temporary IDs. Inspect the source
location in that case. Use `validate_keys` for the typed duplicate key,
including key types without `Debug`. Table replacements return
`CollectionError::DuplicateKey` with the key and both indices.

`try_click` dispatches and checks the batch. `try_flush` reports the first
outstanding conflict. `take_key_conflicts` drains any remaining rejections.
The compatibility methods `flush` and `click` return changed IDs, leaving
rejections available until consumed, superseded or unmounted. Use `mount`
only for known-valid initial orders because it panics on a duplicate.

For a mounted input view call `try_refresh` after changing data or use
`handle_outcome` for synthetic input. Match `Error::KeyConflict`. A native
window receives `InputWindowEvent::UpdateRejected`. See the
[hosted example](v0.5.0.md#recoverable-updates) for handling a rejected import.

## Keyed trees

Use `Tree` for an outline with one selected item and an independent keyboard
cursor. The controller works without optional features. Enable `macros` for
`tree(label, &controller)` and `accessibility` for AccessKit. Each item has
a unique `u64` application key. Put the same key in the drawing and the
inspector's model. Use one controller per independently navigable tree.

```rust
use silvan::{Document, Tree, TreeItem, tree};

fn main() -> silvan::Result<()> {
    let parts = Tree::new(vec![
        TreeItem::new(10, "Assembly").with_children(vec![
            TreeItem::new(1, "Base"),
            TreeItem::new(2, "Cap"),
        ]),
    ])?;
    let mut document = Document::new();
    let root = document.try_mount(tree("Parts", &parts))?;
    assert!(parts.select(Some(2)));
    document.try_flush()?;
    assert_eq!(parts.snapshot().visible_keys, [10, 1, 2]);
    assert_eq!(parts.focused(), Some(10));
    assert_eq!(parts.selected(), Some(2));
    document.unmount(root);
    Ok(())
}
```

A binding reading `selected()` runs only on a selection change. Repeating
`select(Some(key))` still reveals that item and returns `false` if selection
was unchanged. Unknown keys leave the previous state intact. Use `select(None)`
to clear selection or `reveal(key)` to expose a path without selecting it.
Both reveal operations open ancestors, clear an excluding filter if needed and
request scrolling on the next refresh. They leave the window's focus alone.

| Input | Result |
| --- | --- |
| Tab or Shift+Tab | Enter at the remembered cursor or leave the tree in one step |
| Up, Down, Home, End | Move to the previous, next, first or last visible row |
| Right | Expand a branch, then move to its first visible child |
| Left | Collapse a branch, otherwise move to its parent |
| Enter, Space, row click, AccessKit Click | Select that key |
| Click the disclosure sign (+ or −), AccessKit Expand or Collapse | Change expansion independently of selection |

`snapshot()` returns an owned copy of the cursor, selection, expanded keys,
visible preorder and filter. Use `set_filter` for case-insensitive label
matches and their ancestors. Filtering and collapse retain hidden selections.
Pass a new forest to `replace` to sort, rename, add, reparent or remove items.
Duplicate keys reject the entire replacement with both preorder indices.
Removing the selected key clears selection.

When the cursor disappears, the nearest surviving visible ancestor wins,
then the same visible position or the last row. An empty tree keeps a tab stop
on its container. When results return, focus starts at the first visible row.
Only a tree that held keyboard focus transfers it. The view retains a keyed
row per item, including filtered and collapsed rows. Reordering and filtering
preserve live `NodeId` values. Remounting the same controller restores the
application keys and state with fresh DOM identities.

The [part inspector](../examples/README.md#part-inspector) uses this
controller for canvas picking, keyboard activation and accessible selection.

## Virtual assembly explorer

Use `Explorer::new(items)?` with the same unique `TreeItem` keys as the small tree. Mount `explorer("Assembly", &parts)` in a parent with a definite height. The controller works without optional features. The view requires `macros`. Use one controller per document view. The [assembly example](../examples/assembly/main.rs) includes background search, a delayed child provider and application approval of proposed moves.

The scrollport uses 24 px rows and three rows of overscan on each side. Only the current window has DOM identities. Reacquire a handle with `view.explorer_row(root, key)` after scrolling. Overlapping rows keep their IDs. Eviction retires the old handlers and editor. The controller retains the draft text, cursor, selection, range anchor, icon and visibility by key. Rename swaps the button for a native text input. The editor’s undo history and IME preedit belong to that mount.

| Operation | Controls |
| --- | --- |
| Enter or leave the explorer | Tab or Shift+Tab |
| Move the cursor without changing selection | Up, Down, Home, End, Page Up or Page Down |
| Open or enter a branch, close it or return to its parent | Right and Left, or click the disclosure sign |
| Select or toggle a part | Enter, Space or click. Hold Ctrl (Command on macOS) to toggle |
| Extend or add a range | Shift with a navigation key or click. Add Ctrl or Command to preserve the existing set |
| Rename | F2, then Enter to save a nonblank name or Escape to discard |
| Toggle model visibility | V or click the square. Hidden objects keep their rows |
| Request a move | Drag onto a destination row or use Ctrl/Command+X, navigate and Ctrl/Command+V |
| Request sibling reorder | Alt+Up or Alt+Down |

`selected()` returns model preorder, including hidden selections. Shift uses the projected order. A missing or hidden anchor falls back to the previous cursor. `row_index(key)` and `key_at(index)` translate between application keys and visible indices. `reveal(key)` scrolls and opens ancestors without taking focus. `view.focus_explorer(root, key)?` also materializes the row and transfers focus. If the focused row scrolls away the scrollport holds focus until its cursor is visible again. AccessKit reports depth, selection, expansion and logical sibling position even when the parent is outside the mounted window.

### Loading, filtering and moving

- Mark a childless record with `set_unloaded(key)`. On expansion, drain `take_load()` on the UI thread. Send each ticket to a worker and return it with `Result<Vec<TreeItem>, String>`. Call `complete_load(ticket, result)?` on the UI thread. A failure leaves a retryable branch. Duplicate keys reject the update before publication. A reply for another controller, collapsed path, replaced forest or closed view returns `Ok(false)`. Unmount cancels requests. Use `close()` if the application closes its document before unmounting.
- For large forests send `parts.search(query)` to a worker, call `run()` there and return the result to `apply_filter` on the UI thread. The newest request wins. The filter includes case-insensitive substring matches and their ancestors. Clearing it restores the unfiltered disclosure state. Use synchronous `set_filter` for small models. Reissue an in-flight query after replacing or editing its source data.
- Drain `take_move()` and call `apply_move(request, allow)` with an application policy. Destination indices count siblings after removal. `None` denotes the forest root. Invalid indices, unknown keys, cycles, unavailable destinations, stale requests and policy rejection leave the forest intact. To replace the entire order, call `replace(items)?`. After controller edits outside event callbacks, refresh the owning input view.

## Fixed-height lists

`virtual_list` returns a scrolling view and its controller. Bind a separate controller to each mounted list. The controller follows normal wheel, touch, focus-reveal and resize updates. Scrolling preserves IDs in overlapping rows. Leaving the mounted range releases a row's handlers, effects and local editor state. Keep persistent row data in the application model. Rows are keyed by index and each row must occupy the declared height, including spacing.

With a `Document` named `document` and a `LayoutTree` named `layout`, mount and bind the list as follows.

```rust
use silvan::{InputView, TextRenderMode, html, virtual_list};

let (rows, controller) = virtual_list(100_000, 20.0, 2, |index| {
    html! { <div style="height:20px">{index}</div> }
})?;
let root = document.try_mount(rows)?;
let mut view = InputView::new(document, root, layout, [360., 400.], TextRenderMode::Raster)?;
view.bind_virtual_list(root, controller.clone())?;
view.set_virtual_list_count(root, 80_000)?;
```

Two spacer boxes preserve total scroll extent. A 400-pixel viewport, 20-pixel rows and two overscan rows on each side retain 24 rows at an aligned interior offset. A fractional offset can expose one additional partial row.

### Reading a row window

`VirtualList::window()` and `VirtualTable::window()` return an owned
`RowWindow`. Reads inside a binding subscribe to changes. Cloning a controller
shares the model. Editing a returned snapshot only changes the local copy.
Use `list.set_count(n)` to validate the new extent and clamp the range, then
call `view.try_refresh()` outside an event. `view.set_virtual_list_count(root, n)`
does both. A rejected extent leaves the previous count and window intact.

All ranges are zero-based and half-open in current record order. They are
empty before placement or when the body has zero height. A row touching
only an edge has zero intersection.

| Read | Rows included | Example with 20 px rows, 61 px offset, 100 px body and overscan 2 |
| --- | --- | --- |
| `window.rows` | Mounted, including overscan on each available side | `1..11` |
| `window.intersecting` | Positive overlap with the body, including partial rows | `3..9` |
| `window.fully_visible` | Entire row inside the body | `4..8` |

`before` and `after` are spacer heights in logical pixels outside the mounted
range. `table.mounted_keys()`, the compatibility spelling `visible_keys()`
and the settled `TableViewport` rows and keys include overscan. Use
`table.viewport().offset` for movement within a row.

## Sortable tables

The [field note index](../examples/README.md#field-note-index) displays 100,000 records. Run it from the workspace root.

```sh
cargo run --locked -p silvan --example note_index
```

Use `virtual_table` with a label, unique `u64` keys, `TableColumn` widths, row height, overscan, a comparator and a cell factory. The comparator receives a zero-based column index and two record keys. The factory returns a `td` view for one key and column. The returned view already carries its controller. Mount the view directly and keep the returned controller to inspect or change table state.

Keep edits in application state keyed by record ID. Sorting keeps visible cells mounted when possible. When a row returns after scrolling out of the mounted range, the factory builds its cells from the stored record. Use the controller to inspect the selected key, active position, current order and mounted range.

`sort()` returns a zero-based column with `SortDirection::Ascending` or
`SortDirection::Descending`, or `None` in insertion order. Repeated header
activation reverses direction. `replace_keys` reapplies the current direction
and preserves surviving selection and first-column pinning.

### Insert, filter and restore records

Pass the complete set of desired IDs to `table.replace_keys(keys)`. For example, a filter can pass the matching IDs and later restore the original IDs. Make new records available to the comparator before calling the method. An active sort applies to the new set in the same direction. Without a sort, the supplied order determines the rows.

```rust
use silvan::{InputView, VirtualTable};

fn show_tasks(
    view: &mut InputView<'_>,
    table: &VirtualTable,
    keys: Vec<u64>,
) -> silvan::Result<()> {
    table.replace_keys(keys)?;
    view.try_refresh()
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

1. Select a task and edit its name, dates and completion. The [validated fields](input.md#opt-in-validated-editors) accept `YYYY-MM-DD` dates from June 1 through July 31, 2026, including both endpoints. Enter or blur checks one date. Escape restores its last valid commit. **Apply** asks the [schedule](../examples/gantt/schedule.rs) to check the task name and start/finish order before updating the bar. Try June 31 or a finish before the start. The error appears below the editor and the bar stays put. **Reset** restores the saved task.
2. Drag the [bar](../examples/gantt/bar.rs) to the right by 30 logical pixels. At 10 px per day, June 2–8 becomes June 5–11. The bar follows the pointer continuously, and its date label previews the nearest whole day. Release snaps the bar to that day and commits once. Escape and pointer cancellation discard the preview. With focus in the grid, Shift+Left and Shift+Right move a day at a time. Use **Undo** or Ctrl+Z (Command+Z on macOS) in the grid to reverse an edit. Text fields keep their own undo history.
3. Add tasks and sort by **Task** or **Start date**. Press Enter or Space on a header to sort from the keyboard. The table pins names and scrolls the week labels with the timeline. Each bar is a custom table cell, so it stays in its task’s row even during a partial scroll.

The in-memory map owns each task, draft and completion flag by ID. The selected ID drives the editor. Sorting changes row positions, and scrolling can destroy and recreate a cell. The [integration tests](../tests/gantt.rs) check that the new cell announces the same name, dates and completion and that the selected task survives.
