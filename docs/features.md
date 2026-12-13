# Choosing facade features

Start with the default `silvan` dependency for a desktop app. Cargo combines features requested by all dependencies. A weak integration such as `silvan-winit?/accessibility` takes effect only if another feature enables the window host. Turning defaults off keeps the document, signals, layout, text shaping, schema and CPU vector support.

| Feature | Default | What it enables | When to choose it |
| --- | --- | --- | --- |
| `desktop` | Yes | `silvan-winit`, WGPU, clipboard and `rfd` dialogs | Native event loop and surfaces. Choose text providers separately with defaults off. |
| `macros` | Yes | `silvan-macros` and its host compiler | Compile templates, CSS, components and the control theme. Also exposes virtual list and table builders. |
| `raster-text` | Yes | `silvan-wgpu/raster-text`, text rasterization and PNG decoding | Small text and supported color bitmap strikes. Uses glyph atlas space. |
| `slug` | Yes | `silvan-wgpu/slug` and outline glyph support | Scalable analytic paths. Keep raster for color bitmap fallback. |
| `svg` | Yes | `slug`, `silvan-vector/svg` with `roxmltree` | Monochrome SVG icons. Add `macros` for `svg!` and `svg_file!`. |
| `canvas` | Yes | `slug`, vector paths, core canvas and `animations` | Retained drawings, hit testing and user WGPU surfaces. No window required. |
| `animations` | Via canvas | `silvan-core/animations` | Transition timing and easing without the canvas dependencies. Active animations require frames. |
| `accessibility` | Yes | Core AccessKit tree and actions, plus the native adapter with `desktop` | Keep enabled for assistive technology. A standalone host supplies scale and routes actions. |
| `system-fonts` | No | `silvan-text/system-fonts` and `fontdb` | Discover installed fallback faces explicitly. Results depend on the machine. Supply a primary font. |
| `runtime-html` | No | Target-side `silvan-compiler` | Exposes `compile_css`. HTML templates still use the build-time macros. Increases target dependencies. |
| `hot-reload` | No | `runtime-html` and optional desktop integration | Poll a stylesheet with `StylesheetFile` or watch via `App` on desktop. Includes the runtime compiler. |
| `headless` | No | `silvan-wgpu/headless` and `OffscreenRenderer` | Render to pixels without a window. Requires a GPU adapter or software driver. Readback synchronizes with the GPU. |
| `devtools` | No | Core counters and optional desktop presentation diagnostics | Inspect work per frame. Enable during measurement when counters are needed. |

For an offscreen text app using the [extracted kit](getting-started.md), replace the dependency line with this one.

```toml
silvan = { path = "../silvan-0.4.0-rc.2/crates/silvan", default-features = false, features = ["headless", "macros", "raster-text"] }
```

Both text providers consume the same positioned glyphs. Without either, leave text out of rendered scenes. The [provider tests](../tests/text_modes.rs) cover the disabled and single-provider paths. [Resolver tests](../tests/test_workspace.py) check host, target and windowing dependencies.

## Explore the API

Build the full reference using `cargo doc --locked -p silvan --no-deps --all-features`. Open `target/doc/silvan/index.html` and start with the prelude. Run `cargo test --locked -p silvan --doc --no-default-features --features macros` for the binding and event examples. Use `cargo test --locked -p silvan --doc --all-features` for the full facade.
