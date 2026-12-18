# Application examples

Run these commands from a checkout or the [source kit](../docs/getting-started.md). Start with the [counter](#counter) for a minimal component or the [editor](#editor-and-preview) for multi-window input and file handling. For a two-document CAD application, start with the [workbench and its recovery and export commands](../docs/workbench.md). The screenshots show each app at 1× scale. Open a demonstration to see it in motion.

| Example | Screenshot | Demonstration |
| --- | --- | --- |
| [Editor and preview](#editor-and-preview) | ![Field notes editor with a multilingual draft, File menu and preview button](../docs/media/editor.png) | [Edit a note, open the unsaved changes dialog and return to the draft](../docs/media/editor.apng) |
| [CSS gallery](#css-gallery) | ![Four cascade cards in a wide panel below the flex and grid samples](../docs/media/gallery.png) | [Narrow the panel so its four cards wrap into two rows without resizing the window](../docs/media/gallery.apng) |
| [Wind farm dashboard](#wind-farm-dashboard) | ![A power chart, the wind field with turbine T-13 selected and a compass](../docs/media/dashboard.png) | [Drag the time cursor, then move between turbines to update output, wind and heading](../docs/media/dashboard.apng) |

## Wind farm dashboard

```sh
cargo run --locked --release -p silvan --example dashboard
```

Windward displays one simulated day at North Bank, a fictional offshore wind farm. Drag the output chart to scrub in 15-minute steps. Click, tap or drag across the 32 turbine markers to inspect individual readings. The arrows beside the clock step time and **Reset view** restores 14:30 UTC and T-13. The window rests between interactions.

Tab to either canvas. Left and Right step one sample or turbine. Up and Down move an hour or a row. Home and End jump to the limits. The chart reuses its recorded axes, fill and forecast while moving the cursor. Changing time updates the WGPU flow field and compass. Changing the turbine reuses the field and updates the markers, details and compass.

Resize the window or move it to a display with a different scale. The flow field and compass use [resizable WGPU surfaces](../docs/canvas.md#embedded-wgpu-surfaces). The field shader reads the target's new aspect ratio while the turbine markers and pointer input stay in logical canvas coordinates.

For [benchmarking](../benchmarks/README.md#dashboard-replay) or a PNG export, enable `headless`. Both use the window's actual document, stylesheet and GPU passes at 1160 × 764 and 1× scale.

```sh
cargo run --locked --release -p silvan --features headless,devtools --example dashboard -- --bench
cargo run --locked --release -p silvan --features headless --example dashboard -- --snapshot target/dashboard.png
```

[Dashboard](dashboard/main.rs) · [Input and data](dashboard/model.rs) · [Chart and markers](dashboard/chart.rs) · [WGPU passes](dashboard/surfaces.rs) · [Shaders](dashboard/wind.wgsl) · [Canvas API](../docs/canvas.md)

## Live GPU views

Run `cargo run --locked --release -p silvan --example live_views --features devtools,headless`.
After the first presentation the [example](live_views/main.rs) adds two cameras
to the window and an existing offscreen renderer. **Pan second camera** moves
the orange bracket and its crosshair in the right view. The left view stays
fixed. The [producer](live_views/producer.rs) checks object IDs at the center
and three quarters across the view. See [late registration](../docs/canvas.md#adding-a-view-after-presentation).

Add `-- --demo-smoke` for one automatic pan or `-- --smoke` for two detach,
resize, return and retirement cycles and five device replacements. Both close automatically.

## Geometry selection

Run `cargo run --locked --release -p silvan --example picking` for a [flange drawing](picking/main.rs)
recorded relative to a model origin at (+10⁹, −10⁹). Click the hub twice to cycle to
the plate underneath. Drag right to enclose whole parts or left to select every
part the box crosses. Use the wheel to zoom about the pointer.

Tab to the drawing. Enter cycles parts, the arrow keys pan, + and − zoom and
Home resets the view. Add `-- --smoke` to check both marquee directions and
overlap cycling in a native window. See [canvas selection](../docs/canvas.md#cycling-and-directional-selection).

## CAD property workbench

For the [integrated workbench](../docs/workbench.md) run `cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --studio assembly.svnmodel`. This opens a drawing, a depth-tested live viewport, dockable inspector and independent scratch document. The guide includes the keyboard walkthrough, replay and offscreen export.

Run `cargo run --locked --release -p silvan --example cad_workbench` for the compact inspector. Each assembly tab has its own 10,000 parts, 200 properties and in-memory history. The explorer and property grid share one selection. The drawing shows the first three selected parts. Use **Select three** to return to plates 1000, 1002 and 1004.

1. Check the mixed **Width** field. Try `1 mm + 2 deg`, press Enter and check the inline error. Choose **Lock 1002**, enter `1/2 in + 2 mm` and press Enter. Check that none of the three widths changed.
2. Unlock the part and press Enter in the field. Each width becomes 14.7 mm. **Undo** restores 10, 10.2 and 10.4 mm. **Redo** reapplies one transaction. Cycle **Change width units** five times to return to millimetres.
3. Use Alt+arrows to navigate cells on the current page. The arrow keys on the column slider resize without dragging. Enter activates category headers. The paging buttons recycle eight properties at a time. **Toggle visibility** operates on the selection. Edit **Bore diameter** or try its custom 8 mm button.
4. Leave a bad draft, change page and switch assembly tabs. Closing the window reveals the unfinished field. Correct it or press Escape. This example keeps edits in memory for this session.

Add `-- --comma` to declare a decimal comma and try `0,5 in + 2 mm`. Add `-- --smoke` to run the two-document acceptance replay and close automatically. See the [workbench](cad_workbench/main.rs), [length policy](cad_workbench/units.rs) and [property editing guide](../docs/input.md#property-edits-and-history).

### Keyboard-only workbench

1. Tab to **Commands** and press Enter. Search for **Fit view** or **Inspect input**. Escape returns to the opener. The next two stops are **Inspect input** and **Contrast**. Activate the latter for white text on black with yellow keyboard focus.
2. Tab into **Assembly**. Press Home, Down and Enter to select only plate 1000. F2 renames it. Escape cancels composition first, then rename. To extend the selection, press Down twice and Primary+Space, then repeat. Primary is Ctrl on Windows and Linux and Command on macOS. Confirm the summary reads **3 selected · mixed widths · 0 hidden**.
3. Tab to **Assembly view**. The arrow keys pan, + and − zoom, [ and ] orbit and Home fits. Mouse users can drag to pan, wheel to zoom and click the camera buttons. Escape cancels a drag. The buttons also provide accessible actions. Motion is immediate even when the desktop requests reduced motion.
4. Tab through Pan, Zoom, Orbit and Fit, then the inspector pager, column width and Dimensions header to **Width (mm)**. Type `1 mm + 2 deg` and press Enter. The field keeps the invalid draft. Press Primary+A, type `1/2 in + 2 mm`, and press Enter. The summary changes to 14.700 mm. Undo with Primary+Z and redo with Primary+Y. The same field keeps focus. Assembly B has independent selection and history.

Run `cargo run --locked --release -p silvan --example cad_workbench -- --input-replay` for the [automated walkthrough](cad_workbench/input_replay.rs). It starts with one part and uses keyboard events for selection and editing. Use `--input-smoke` for the native window and worker disconnect, or `--trace-input` for a live log of the viewport packets. Pen, touch and trackpad input are experimental. [Extended input](../docs/input.md#extended-device-input) and the [controller guide](../docs/input.md#six-axis-controllers) describe capabilities and fallback behavior.

## Docking workspace

To test a second display, run `cargo run --locked --release -p silvan --example workspace -- --monitor-smoke`. Move the workspace onto the other display. The test floats both inspectors in turn, checks their display, scale and position, and closes the windows. Use a desktop that reports absolute window positions.

Run `cargo run --locked -p silvan --example workspace`. The eight drawing tabs share two document histories. Edit a part name, switch between its views and try **Zoom**. **Split view** moves B Plan into its own group. Drag a tab to preview its destination, then release to move it or press Escape to cancel. On a tab, Alt+Left and Alt+Right reorder it. Alt+Up and Alt+Down move it between groups. On a divider, use the matching arrows to resize and hold Shift for single-pixel steps.

Choose **Float inspector** and edit the part in the new window. **Dock inspector** or the title-bar close button returns the draft to the workspace. This example floats one inspector at a time. **Hide layers**, **Reopen** and **Reset** operate on the layout. Closing a dirty workspace offers save, discard or cancel. Document saves in this demonstration are in memory.

**Save layout** and **Restore layout** use a session snapshot. Add `-- --layout my-layout.txt` to load it on startup and write it to that file on **Save layout**. Missing or invalid input displays a diagnostic and opens the default layout. Add `-- --smoke` instead for two native transfers and a failed opening with rollback. See the [source](workspace/main.rs), [window handlers](workspace/native.rs) and [workspace guide](../docs/input.md#docking-and-document-workspaces).

## Command studio

Run `cargo run --locked -p silvan --example commands`. Open **View → Display** or right-click the plan and choose **Show grid**. The toolbar, menu and searchable palette share the same check state. The disabled **Lock selection** is skipped by keyboard navigation.

Use Ctrl+P to search, Ctrl+G to toggle the grid and Ctrl+K followed by F to fit the part. Substitute Command on macOS. Alt+Left and Alt+Right reorder visible toolbar buttons. Under **More**, bind the grid to F6 or restore the original bindings and button order.

Add `-- --smoke` to exercise nested menus, the palette and focus restoration, then close automatically. See the [source](commands/main.rs) and [command routing guide](../docs/input.md#commands-and-shortcuts).

## Assembly explorer

Run `cargo run --locked --release -p silvan --example assembly` to browse 100,000 loaded parts in 1,000 groups. Expand **Supplier library** to request a delayed child. Type `Part 999-99` in the filter to find the last part and its parent.

Tab into the tree. Right opens a group, arrows move the cursor and Shift extends selection. Press F2 to rename a part, then Enter to commit or Escape to cancel. Press V to toggle visibility. Drag a part onto another row or use Ctrl+X and Ctrl+V (Command on macOS) to request a move. The example protects the supplier branch. See [the controller and keyboard guide](../docs/collections.md#virtual-assembly-explorer).

Add `-- --smoke` to check stale worker replies, materialize the final part, select it by keyboard and close automatically. The [example source](assembly/main.rs) uses only the public facade.

## Part inspector

```sh
cargo run --locked -p silvan --example viewport
```

Select **Base** or **Cap** in the [parts tree](../docs/collections.md#keyed-trees)
and look for the gold handle on the matching part. **Assembly** selects both.
Use the disclosure sign or Left and Right to collapse and expand. Up and Down
move focus. Enter or Space selects. Picking in the drawing reveals the row
and leaves keyboard focus in the drawing.

Edit width or height in millimetres. Press Enter or leave the field to commit
a multiple of five. Minimum width is 40 mm and minimum height is 30 mm. Both
axes stop at 16,777,215 mm to keep every step exact in the drawing. Invalid
drafts stay with their part. The drawing's accessible label describes the selected
parts, positions and dimensions. The outlines and handles add no tab stops.

Select a part or drag a marquee across both. Drag a part to move it or the
gold handle to resize it. Edits snap to five model units. Escape cancels an
edit. **Undo** restores the last committed geometry.

| Action | Pointer | Keyboard with drawing focused |
| --- | --- | --- |
| Select | Click a part | Left or Right, or use **Next part** |
| Move | Drag a selection | Shift + Left or Right |
| View | Middle-drag to pan and wheel to zoom at the cursor | **+**, **-**, **F** to fit, **0** to reset |
| Commands | Right-click a part | Shift + F10, then Tab to a command |
| Undo | **Undo** | Ctrl + Z or Command + Z |

Hold Shift while scrolling or move over the inspector to scroll the page.
The [viewport](viewport/view.rs) keeps snapping and edit history in the
application. See [interaction checks](../tests/canvas/interaction.rs) and
[offscreen checks](../tests/canvas/viewport.rs). Add `-- --smoke` to replay
a stroke and a drag in a native window. Each sequence must present and then
stay idle for 300 ms.

## Drafting and clipped export

The [slide plate](drafting/main.rs) uses a resizable drawing pane. Drag the
divider or focus it and press Left or Right. Move the pointer across the
drawing to snap the guide in 5 mm increments. Click to place the carriage.
With the drawing focused, use Left or Right followed by Enter. The inspector
also offers a labelled slider, a placement button and both positions as text.

```sh
cargo run --locked -p silvan --example drafting
cargo run --locked -p silvan --no-default-features --features canvas,headless --example drafting_export -- target/plate.png
```

The [shared recording](drafting/scene.rs) retains the plate and carriage
independently. The [PNG export](drafting/export.rs) prints the central
360 × 200 drawing units at 2× without the snapping guide, handle or selection
outline. See [retained drawings](../docs/canvas.md#retained-drawings-and-overlays).
Add `-- --smoke` to the desktop command to check that worker updates and
a smaller retry after a rejected resize leave a second window idle.

## Field note index

Run `cargo run --locked -p silvan --example note_index` to open 100,000 notes. Tab enters the table. Arrow keys move between column headers and data cells. Home and End move to the first and last columns, Page Up and Page Down move a viewport, and Ctrl+Home/End (Command on macOS) reach the first header and last cell. Enter or Space on a header sorts that column. Activate **Review progress** on a data row to change that note’s review level. The edit follows the record through sorting and scrolling. [Example](note_index/component.rs)

`virtual_table` takes unique `u64` record keys, named pixel-width tracks, a fixed row height, an overscan count, a comparator and a cell factory. The factory returns a `td` view for one record and column. Keep durable edits in application state keyed by record ID. Visible rows retain their mounted cells across a reorder. Returning to an evicted row constructs a fresh cell from its record. The controller exposes the selected key, active position, current order lookup and mounted range. [Table API](../crates/silvan/src/virtual_table.rs)

With the `macros` feature, `#[component]` turns named parameters into a properties struct with the function’s visibility and public fields. For example, `review_cell(record: u64, reviews: Reviews)` is called as `review_cell(ReviewCellProps { record, reviews })`. Use `#[component(PropsName)]` to choose the struct name. Rust checks the fields, and each call consumes its own properties. The review cell attaches a `CustomElement` to an empty `td`. It measures and paints in content-box pixels and handles the same activation from keyboard, pointer and assistive technology. A changed measurement revision takes effect on the next view refresh. [Review cell](note_index/component.rs) · [Virtual lists and tables](../docs/collections.md)

## Gantt starter

```sh
cargo run --locked -p silvan --example gantt
```

The first task runs June 2–8. Drag its blue bar 30 logical pixels to the right or focus the table and press Shift+Right three times. The task now runs June 5–11. Escape cancels a drag. **Undo** reverses the whole drag in one step.

Select a task, edit its name or dates, check **Complete** and choose **Apply**. The [date editors](../docs/input.md#opt-in-validated-editors) check each date on Enter or focus loss. The schedule checks their order on Apply. **Reset** discards that task’s draft. Use **+ Add task** to fill the table, then select a heading to sort. This in-memory schedule covers June and July 2026. The [collections guide](../docs/collections.md#gantt-starter) explains how the example keeps the task and its bar together.

The executable embeds the kit’s Inter font and [license](../assets/fonts/Inter-LICENSE). Pass `-- --font-license` to print the notice. See the [asset credits](../assets/README.md) for redistribution details.

## Vector gallery

The trail markers share one compiled SVG at its intrinsic size and twice that size. Each marker inherits its own CSS color. The trail-name field sits at an angle inside a rounded, scrollable map backed by a registered image. Edit the name or scroll the map to exercise pointer and caret placement. [Component](vector_gallery/component.rs) · [SVG](vector_gallery/marker.svg) · [CSS](vector_gallery/gallery.css)

```sh
cargo run --locked -p silvan --example vector_gallery
```

Append `-- --once` to exit after presentation. Register icons with `App::icon` or `LayoutTree::set_icon` and reference the key in an `img` source. Register RGBA images with `App::image` or `LayoutTree::set_image` to use them in `background-image: url(key)`.

## Canvas gallery

Activate **Open rosette** to animate sixteen instances of one Bézier path. The other two prints show a procedural external WGPU texture and overlapping shapes composited in an opacity layer. The layout adapts when the window narrows.

```sh
cargo run --locked -p silvan --example canvas_gallery
```

The [canvas guide](../docs/canvas.md) describes recording, texture ownership and transitions.

## Input gallery

Edit a field notebook entry using text, a checkbox, grouped radios, a slider and a select popup. Open **Preview observation** with the mouse, a touch or the keyboard. Escape closes it and returns focus to its opener.

```sh
cargo run --locked -p silvan --example input_gallery
```

See the [native controls guide](../docs/input.md) for the event API, supported keys, IME and accessibility.

## CSS gallery

Run the gallery, click **Reverse order** to change the flex layout, and resize the window to exercise the grid and viewport rules. Scroll inside the sample panel to see remaining wheel movement pass to the page.

In **The cascade**, click **Narrow panel** to limit the grid to 499 CSS px, then **Full width** to release the limit. Keep the window wide enough for at least three cards. The [automatic columns](../docs/css-support.md#automatic-grid-columns) wrap and expand as the panel changes width.

```sh
cargo run --locked -p silvan --example gallery
```

The [gallery stylesheet](gallery/gallery.css) compiles with `css_file!`. The cascade sample also uses a default sheet compiled with `css!` and inline declarations. The [CSS support matrix](../docs/css-support.md) lists the implemented values and shorthands.

## Counter

Open the counter and click **Increment**. The app builder mounts the template, applies its stylesheet and connects native input to the retained document. Each mount owns its count signal. The button's layout box supplies the hit region. [Component](counter/component.rs) · [HTML](counter/counter.html) · [CSS](counter/counter.css)

```sh
cargo run --locked -p silvan --example counter
```

### Authoring file-backed components

Import `silvan::prelude::*`. Configure the window with `App::new().title(...).size(width, height)`, supply a face with `.font(font)`, append author stylesheets with `.stylesheet(sheet)`, and pass a component function to `.run(component)`. Sizes use logical pixels. The builder includes the control stylesheet when the `macros` feature is enabled. Use `.mount(component)` to get the same styled input view for a custom host or headless test.

`html_file!` reads a UTF-8, single-root template with XML quoting and nesting rules. Close empty elements with `/>`. Write literal text directly and use XML escapes such as `&amp;`. Text nodes retain their whitespace. A space between inline elements separates words and can wrap. Indentation between block boxes produces no extra line, and `&#160;` preserves a nonbreaking space. Use element IDs when looking up controls in an indented template. A whole text node or quoted attribute value can contain a named slot, such as `{value}`. Spaces around a text slot remain part of the paragraph. Use `on-click="{increment}"` for a click handler and the same `on-` spelling for other supported events. Pass Rust expressions by name at the invocation. A closure used for text or an attribute runs when its signal dependencies change.

```rust
html_file!("counter.html",
    value = move || displayed.get(),
    increment = move |_| count.update(|n| *n += 1),
)
```

Both HTML forms share immutable templates across instances. To insert a component that returns a `View`, use an explicit child slot. The [Gantt starter](gantt/planner.rs) builds its grid once and moves it into its chart this way.

```rust
let grid = html! { <section id="grid"/> };
let chart = html! { <main>child { grid }</main> };
```

For the file-backed equivalent, put `<main>{child:grid}</main>` in `chart.html` and use `html_file!("chart.html", grid = grid)`. A named child slot occupies a whole text node, with optional surrounding whitespace. Ordinary `{grid}` requests text conversion.

An expression such as `child { panel() }` runs once when building the parent. Signals inside the panel continue to update its nodes. Use inline `if visible.get() { panel() }` to create a fresh panel each time it becomes visible, or `for id in keys.get() { panel(id) }` to retain one per key through a reorder.

`svg!(r#"<svg viewBox="0 0 8 8"><path d="M0 0H8V8Z"/></svg>"#)` and `svg_file!("icon.svg")` produce an `Outline` for `PaintCommand::FillPath` with the `macros` and `svg` features. Supply a positive viewBox. Paths, rectangles, circles, ellipses, lines and polygons may appear inside groups. Groups inherit fill, stroke and color, and compose translate, scale, rotate and matrix transforms. Fills support nonzero and even-odd rules. Paints accept `none`, `currentColor`, named or hex colors and local linear gradients defined in `defs`. The default fill takes the instance color. Gradients support ordered solid-color stops, stop opacity and object-box or user-space coordinates. Strokes support width, cap and join. The host expands strokes and encodes each layer. Calls at the same macro site share those outlines and bands. Use `Canvas::icon` to instance the same asset in a canvas drawing. Unsupported elements and attributes produce located diagnostics.

All three file macros resolve paths relative to the invoking Rust file. Cargo tracks the asset itself, including changes that leave the Rust source untouched.

## Multilingual paragraph editor

Edit the draft and resize the window to reflow the live preview. Text between the two dashes has a separate span color. The application registers Inter followed by Noto Sans Hebrew. CSS selects a family list, weight and style. When a requested family lacks an entire grapheme, Silvan tries the next face and then the remaining registered families. If every face misses, it shapes U+FFFD with the preferred face and uses that face’s missing-glyph outline when necessary. [Component](multilingual/component.rs) · [Stylesheet](multilingual/paragraph.css)

```sh
cargo run --locked -p silvan --example multilingual
cargo run --locked -p silvan --example multilingual -- --slug
```

## Text and SVG

Open the raster and Slug comparison. Both columns paint the same Inter glyph runs at matching baselines. The leaf icon uses the Slug shader.

```sh
cargo run --locked -p silvan --example text_comparison
```

To save the comparison as a PNG on a machine with a graphics adapter, run the headless example.

```sh
cargo run --locked -p silvan --no-default-features --features headless,raster-text,slug,svg --example text_comparison -- --png comparison.png
```

`Font::shape` accepts one horizontal run at a logical font size. Reuse its `Arc<GlyphRun>` in `DrawGlyphRun` commands and supply a baseline, color and explicit provider. Raster uses unhinted coverage at physical size and quarter-pixel phase. Slug reuses normalized curves across sizes. The example supplies its own color for the icon's filled path. The [vector gallery](#vector-gallery) uses the layered SVG subset.

## GPU foundation

Open the landscape in a Winit window. Click to move the image inside its clip. Resizing or changing the display scale redraws the scene. The event loop sleeps between updates.

```sh
cargo run --locked -p silvan --example gpu_foundation
```

Render the same initial scene into a 640 × 440 PNG using a headless WGPU device. This command works without a display server and requires a hardware or software graphics adapter.

```sh
cargo run --locked -p silvan --no-default-features --features headless --example gpu_offscreen -- landscape.png
```

## Editor and preview

Edit the multilingual draft in **Field notes**, then choose **Send to preview**. A worker counts the words and sends the revision to **Reading copy**. Older revisions yield to newer ones. Open **About** in the editor and change the type size in the preview to try independent modal and focus scopes. Closing either window leaves the other running. [Example source](editor_preview/main.rs)

Choose **File → New draft** for a blank editor while the original stays open. Each editor has its own file, undo history and unsaved-changes dialog. They publish to the same reading copy. Close the original and try opening another draft from the new editor.

Use **File → Open** or drop a UTF-8 note onto **Field notes**. **Save** writes the current path or prompts for an untitled note. **Save As** chooses a destination. The shortcuts are Ctrl+O, Ctrl+S and Ctrl+Shift+S on Windows and Linux, or Command with the same keys on macOS. Focus **File** and press Down to open the menu. Escape returns to **File**. Canceling or encountering a read or write error preserves the current note. The reading copy stays interactive during file selection and updates when you choose **Send to preview**.

The initial sample is clean. Edit the draft to see **Unsaved**. Undo with Ctrl+Z and redo with Ctrl+Y or Ctrl+Shift+Z, or use Command+Z and Shift+Command+Z on macOS. Returning to the saved text clears **Unsaved**. Closing the editor, opening another note or dropping a file onto a changed draft offers **Save**, **Discard** and **Cancel**. Escape cancels. If the draft changes while saving, the editor stays open with the newer edits. [Undo and redo](../docs/input.md#undo-and-redo) · [Per-window close requests](../docs/input.md#deferring-a-window-close)

```sh
cargo run --locked -p silvan --example editor_preview
cargo run --locked -p silvan --example editor_preview --features hot-reload -- --watch examples/editor_preview/workspace.css
```

Call `App::windows::<Message>()` once. Each `windows.open(configure, root, handler)` mounts a separate document, inherits the common app settings and returns a clonable `WindowHandle<Message>`. Configure the initial editor and preview before `windows.run()`. Keep a [window opener](../docs/v0.5.0.md#runtime-windows) for new drafts. In a worker, `handle.send(value)` queues work for the addressed UI-thread handler. The return value reports whether the message was queued. Closing a window retires its address and discards queued messages for it. After updating signals in a handler, return `WindowAction::Refresh` to refresh that window. Compatible surfaces share the device, font and image caches, and registered external textures. Register producers with `windows.set_external_textures(...)` to rebuild these textures on device recreation.

Read `view.layout.system_theme()` on `InputWindowEvent::Opened` and `ThemeChanged`. It returns an optional OS preference. The effective `theme()` falls back to light. Set a common or per-window preference with `App::theme_override`, or change it at runtime with `handle.set_theme_override(Some(ColorScheme::Dark))`. Pass `None` to follow the system again. CSS can use `@media (prefers-color-scheme: dark)`. On Linux Silvan subscribes to the desktop’s appearance preference through the [XDG Settings portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html).

With the `hot-reload` feature, `App::watch_stylesheet(path)` requires a valid final author sheet on initial mount or open. Fix an initial error and retry. It watches later edits while the window is open. A valid save replaces that sheet in the mounted document, preserves focus and selection and clamps scroll to the new content bounds. A parse error goes to stderr and the window’s `StylesheetError` callback with its path, line and column. The last valid styles stay active until the next successful save. Windows watching the same path share each subsequent compilation.
