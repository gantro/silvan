# Silvan

Silvan is a retained-mode desktop GUI toolkit for Rust 1.95 and later. The `silvan` crate exposes compiled HTML and CSS, reactive bindings, Taffy layout, native input and accessibility, a GPU canvas, and offscreen rendering.

**[Install 0.4.0 and build your first window](docs/getting-started.md)** · [Release notes and migration](docs/v0.4.0.md) · [Feature matrix](docs/features.md) · [GitHub release](https://github.com/gantro/silvan/releases/tag/v0.4.0)

Run a gallery from the source distribution with a desktop display and a WGPU-compatible driver.

```sh
cargo run --locked -p silvan --example input_gallery
cargo run --locked -p silvan --example canvas_gallery
cargo run --locked --release -p silvan --example dashboard
```

The [wind farm dashboard](examples/README.md#wind-farm-dashboard) links a draggable canvas chart to two embedded WGPU surfaces. Its [benchmark](benchmarks/README.md#dashboard-replay) drives the same UI without a window.

The [editor and preview](examples/README.md#editor-and-preview) run on one event loop. Edit a multilingual draft, send a revision to the other window, or change the running stylesheet.

The [vector gallery](examples/README.md#vector-gallery) shows measured SVG assets, CSS backgrounds and transformed controls.

The [counter and file-backed component guide](examples/README.md#counter) shows how to mount a document with `App`, bind Rust signals to external HTML, and compile SVG icons.

The default features enable Winit, both glyph providers, SVG, canvas and accessibility. For a window-independent renderer, use `default-features = false` and enable `headless` plus the drawing features your application uses.

For installed font fallback, enable `system-fonts`, call `fonts.discover_system_fonts()` on a `FontRegistry`, and pass it to `App::font_registry`. Explicit faces take precedence for each grapheme. Without a matching face, Silvan shapes U+FFFD with the preferred explicit face and uses its missing-glyph symbol if necessary. Without discovery, the registry uses only the faces the application supplies.

With `raster-text`, embedded PNG strikes in `sbix` and `CBDT` fonts keep their own colors and follow the text opacity. The decoder selects the highest supported strike up to 1024 × 1024 pixels. Other formats, including COLR, SVG-in-OpenType and raw bitmap strikes, use a monochrome outline when available and otherwise fall through the registry. `App` defaults to `TextRenderMode::Auto`. Applications can select `Raster` or `Slug` explicitly with `App::text_mode`. [Provider measurements](benchmarks/README.md#automatic-text-rendering)

The [HTML and CSS standards comparison](docs/web-standards-support.md) lists supported elements, selectors and properties and explains where Silvan differs from the web standards.

The [v0.4.0 roadmap](docs/roadmap-v0.4.0.md) is complete. See the [final verification record](docs/roadmap-v0.4.0.md#8-v040-final) and [reference measurements](benchmarks/README.md#v040-release-results). The [v0.3.0](docs/roadmap-v0.3.0.md) and [v0.2.0](docs/roadmap-v0.2.0.md) roadmaps record earlier milestones and verification results.

See the [examples](https://github.com/gantro/silvan/tree/main/examples), [CSS support](https://github.com/gantro/silvan/blob/main/docs/css-support.md), [release guide](https://github.com/gantro/silvan/blob/main/docs/release.md) and [performance measurements](https://github.com/gantro/silvan/tree/main/benchmarks).

Silvan code and original artwork are MIT-licensed. The examples embed Inter and Noto Sans Hebrew under the SIL Open Font License 1.1. The source distribution includes the font's copyright and full license in `assets/fonts/Inter-LICENSE` and `assets/fonts/NotoSans-LICENSE`.
