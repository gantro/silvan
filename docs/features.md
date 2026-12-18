# Choosing Cargo features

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
| `runtime-css` | No | Target-side `silvan-compiler` | Exposes `compile_css`. HTML templates still use the build-time macros. Increases target dependencies. |
| `runtime-html` | No | Alias for `runtime-css` | Compatibility for existing manifests. |
| `hot-reload` | No | `runtime-css` and optional desktop integration | Poll a stylesheet with `StylesheetFile` or watch via `App` on desktop. Includes the runtime compiler. |
| `headless` | No | `silvan-wgpu/headless` and `OffscreenRenderer` | Render to pixels without a window. Requires a GPU adapter or software driver. Readback synchronizes with the GPU. |
| `devtools` | No | Core counters and optional desktop presentation diagnostics | Inspect work per frame. Enable during measurement when counters are needed. |

For an offscreen text app, use the [0.6.0 kit](getting-started.md) with desktop defaults disabled. See [migration](v0.6.0.md) for changes to diagnostics and input events.

```toml
silvan = { path = "../silvan-0.6.0/crates/silvan", version = "=0.6.0", default-features = false, features = ["headless", "macros", "raster-text"] }
```

Both text providers consume the same positioned glyphs. Without either, leave text out of rendered scenes.

## Window handlers across feature sets

All desktop builds expose the same non-exhaustive `InputWindowEvent`. Only the hot-reload integration starts a stylesheet watcher. Match what your window handles and include a fallback for future events. The same handler below builds with defaults, direct reload and reload enabled by another dependency. See the [0.5 migration guide](v0.5.0.md) for typed errors, listener removal and startup behavior.

```rust
use silvan::prelude::*;

pub fn open_status(windows: &mut silvan::Windows<'_, String>) -> silvan::Result<WindowHandle<String>> {
    let status = signal(String::new());
    let label = status.clone();
    windows.open(
        |app| app.title("Status"),
        || html! { <p>{move || label.get()}</p> },
        move |event, _, _| match event {
            InputWindowEvent::Message(text) => {
                status.set(text);
                Ok(WindowAction::Refresh)
            }
            InputWindowEvent::StylesheetError(error) => {
                status.set(error.to_string());
                Ok(WindowAction::Refresh)
            }
            InputWindowEvent::StylesheetReloaded => {
                status.set("Styles updated".to_owned());
                Ok(WindowAction::Refresh)
            }
            _ => Ok(WindowAction::Keep),
        },
    )
}
```

## Font selection and rendering

Supply a primary face with `App::font` or build a `FontRegistry` and pass it to `App::font_registry`. For installed fallback faces, enable `system-fonts` and call `fonts.discover_system_fonts()`. Explicit faces take precedence for each grapheme. Without discovery, the registry uses only the faces your application supplies.

If a grapheme has no matching face, Silvan shapes U+FFFD with the preferred explicit face and uses its missing-glyph symbol when necessary. To make rendering predictable across machines, distribute the same licensed fonts with your application.

`App` uses `TextRenderMode::Auto` by default. Use `App::text_mode` to request `Raster` or `Slug`. Raster samples glyphs at physical size. Slug reuses outline curves across scales. With `raster-text`, embedded PNG strikes in `sbix` and `CBDT` retain their colors and follow text opacity. The decoder selects the highest supported strike up to 1,024 × 1,024 pixels. Other formats, including COLR, SVG glyphs and raw bitmap strikes, fall back to monochrome outlines when available and then to other registered faces.

See the [text comparison](../examples/README.md#text-and-svg) and [font licenses](../assets/README.md).

## API reference

Browse [Silvan 0.5.0 on docs.rs](https://docs.rs/silvan/0.5.0/silvan/). From a checkout or source kit, run `cargo doc --locked -p silvan --no-deps --all-features --open` and start with `silvan::prelude`.
