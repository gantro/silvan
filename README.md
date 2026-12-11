# Silvan

Silvan is a retained-mode desktop GUI toolkit for Rust 1.95 and later. The `silvan` crate exposes compiled HTML and CSS, reactive bindings, Taffy layout, native input and accessibility, a GPU canvas, and offscreen rendering.

Run a gallery from the source distribution with a desktop display and a WGPU-compatible driver.

```sh
cargo run --locked -p silvan --example input_gallery
cargo run --locked -p silvan --example canvas_gallery
```

The [editor and preview](examples/README.md#editor-and-preview) run on one event loop. Edit a multilingual draft, send a revision to the other window, or change the running stylesheet.

The [vector gallery](examples/README.md#vector-gallery) shows measured SVG assets, CSS backgrounds and transformed controls.

The [counter and file-backed component guide](examples/README.md#counter) shows how to mount a document with `App`, bind Rust signals to external HTML, and compile SVG icons.

The default features enable Winit, both glyph providers, SVG, canvas and accessibility. For a window-independent renderer, use `default-features = false` and enable `headless` plus the drawing features your application uses.

The [HTML and CSS standards comparison](docs/web-standards-support.md) lists supported elements, selectors and properties and explains where Silvan differs from the web standards.

The [v0.3.0 roadmap](docs/roadmap-v0.3.0.md) reviews the remaining architecture gaps and proposes the next desktop milestones. The [v0.2.0 roadmap](docs/roadmap-v0.2.0.md) records the four milestones behind the editor and preview.

See the [examples](https://github.com/gantro/silvan/tree/main/examples), [CSS support](https://github.com/gantro/silvan/blob/main/docs/css-support.md), [release guide](https://github.com/gantro/silvan/blob/main/docs/release.md) and [performance measurements](https://github.com/gantro/silvan/tree/main/benchmarks).

Silvan code and original artwork are MIT-licensed. The examples embed Inter and Noto Sans Hebrew under the SIL Open Font License 1.1. The source distribution includes the font's copyright and full license in `assets/fonts/Inter-LICENSE` and `assets/fonts/NotoSans-LICENSE`.
