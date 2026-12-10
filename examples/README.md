# Application examples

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

Open the counter and click **Increment**. The inline `html!` template mounts once. Its click handler updates a signal, and the text slot supplies the new number to the renderer. The example uses fixed logical coordinates for its layout and hit testing.

```sh
cargo run --locked -p silvan --example counter
```

Append `-- --smoke` to present the counter, simulate one button click and exit after presenting the update. The integration tests also exercise the component without a window or GPU.

```sh
cargo test --locked -p silvan --no-default-features --features macros --test counter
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

`Font::shape` accepts one horizontal run at a logical font size. Reuse its `Arc<GlyphRun>` in `DrawGlyphRun` commands and supply a baseline, color and explicit provider. Raster uses unhinted coverage at physical size and quarter-pixel phase. Slug reuses normalized curves across sizes. The icon loader accepts a single filled SVG path with a viewBox, caller-supplied color, and nonzero or even-odd fill.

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
