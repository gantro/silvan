# Application examples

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

Append `-- --smoke` to activate the control and exit after the final frame. The [canvas guide](../docs/canvas.md) describes recording, texture ownership and transitions.

## Input gallery

Edit a field notebook entry using text, a checkbox, grouped radios, a slider and a select popup. Open **Preview observation** with the mouse, a touch or the keyboard. Escape closes it and returns focus to its opener.

```sh
cargo run --locked -p silvan --example input_gallery
```

Append `-- --smoke` for a self-closing edit and dialog presentation check. See the [native controls guide](../docs/input.md) for the event API, supported keys, IME and screen-reader checks.

## CSS gallery

Run the gallery, click **Reverse order** to change the flex layout, and resize the window to exercise the grid and viewport rules. Scroll inside the sample panel to see remaining wheel movement pass to the page.

```sh
cargo run --locked -p silvan --example gallery
```

The [gallery stylesheet](gallery/gallery.css) compiles with `css_file!`. The cascade sample also uses a default sheet compiled with `css!` and inline declarations. Append `-- --smoke` to present the initial and scrolled frames and exit. The [CSS support matrix](../docs/css-support.md) lists the implemented values and shorthands.

## Counter

Open the counter and click **Increment**. The app builder mounts the template, applies its stylesheet and connects native input to the retained document. Each mount owns its count signal. The button's layout box supplies the hit region. [Component](counter/component.rs) · [HTML](counter/counter.html) · [CSS](counter/counter.css)

```sh
cargo run --locked -p silvan --example counter
```

Append `-- --smoke` to present the counter, simulate one button click and exit after presenting the update. The integration tests also exercise the component without a window or GPU.

```sh
cargo test --locked -p silvan --no-default-features --features macros --test counter
```

### Authoring file-backed components

Import `silvan::prelude::*`. Configure the window with `App::new().title(...).size(width, height)`, supply a face with `.font(font)`, append author stylesheets with `.stylesheet(sheet)`, and pass a component function to `.run(component)`. Sizes use logical pixels. The builder includes the control stylesheet when the `macros` feature is enabled. Use `.mount(component)` to get the same styled input view for a custom host or headless test.

`html_file!` reads a UTF-8, single-root template with XML quoting and nesting rules. Close empty elements with `/>`. Write literal text directly and use XML escapes such as `&amp;`. Whitespace-only text nodes are ignored. A whole text node or quoted attribute value can contain a named slot, such as `{value}`. Use `on-click="{increment}"` for a click handler and the same `on-` spelling for other supported events. Pass Rust expressions by name at the invocation. A closure used for text or an attribute runs when its signal dependencies change.

```rust
html_file!("counter.html",
    value = move || displayed.get(),
    increment = move |_| count.update(|n| *n += 1),
)
```

Both HTML forms produce a shared immutable template and bind the component's Rust state on each mount. Inline `html!` additionally accepts Rust `if` and keyed `for` child expressions.

`svg!(r#"<svg viewBox="0 0 8 8"><path d="M0 0H8V8Z"/></svg>"#)` and `svg_file!("icon.svg")` produce an `Outline` for `PaintCommand::FillPath` with the `macros` and `svg` features. Supply a positive viewBox. Paths, rectangles, circles, ellipses, lines and polygons may appear inside groups. Groups inherit fill, stroke and color, and compose translate, scale, rotate and matrix transforms. Fills support nonzero and even-odd rules. Paints accept `none`, `currentColor`, named or hex colors and local linear gradients defined in `defs`. The default fill takes the instance color. Gradients support ordered solid-color stops, stop opacity and object-box or user-space coordinates. Strokes support width, cap and join. The host expands strokes and encodes each layer. Calls at the same macro site share those outlines and bands. Use `Canvas::icon` to instance the same asset in a canvas drawing. Unsupported elements and attributes produce located diagnostics.

All three file macros resolve paths relative to the invoking Rust file. Cargo tracks the asset itself, including changes that leave the Rust source untouched. To run the downstream acceptance fixture on a machine with a display, GPU adapter and a second installed Rust target, run the command below with that target's triple.

```sh
python tests/test_compiled_assets.py --pixels --present --target i686-pc-windows-msvc
```

## Multilingual paragraph editor

Edit the draft and resize the window to reflow the live preview. Text between the two dashes has a separate span color. The application registers Inter followed by Noto Sans Hebrew. CSS selects a family list, weight and style. When a requested family lacks an entire grapheme, Silvan tries the next face and then the remaining registered families. If every face misses, it shapes U+FFFD with the preferred face and uses that face’s missing-glyph outline when necessary. [Component](multilingual/component.rs) · [Stylesheet](multilingual/paragraph.css)

```sh
cargo run --locked -p silvan --example multilingual
cargo run --locked -p silvan --example multilingual -- --slug
cargo test --locked -p silvan --all-features --test multilingual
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

For a window smoke test, append `-- --once` to the window command. It exits after presenting the first frame. To check offscreen pixels, run `cargo test --locked -p silvan --no-default-features --features headless --test gpu_pixels`.

## Planned examples

Build these examples against the `silvan` facade as their milestones land.

| Example | Behavior to demonstrate |
| --- | --- |
| `multi_window` | Share resources while tracking input, surfaces and redraws per window. |
