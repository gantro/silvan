# Application examples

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
| `counter` | Compile a template, update a signal on click and repaint the bound text. |
| `gallery` | Exercise supported CSS, layout and native controls. |
| `text` | Compare raster and Slug rendering while preserving advances and baselines. |
| `canvas` | Reuse paths, apply transforms and draw into the retained scene. |
| `multi_window` | Share resources while tracking input, surfaces and redraws per window. |
