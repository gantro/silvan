# Silvan

**A desktop GUI toolkit for Rust.** Build windows with HTML templates and CSS, bind them to Rust state, and draw custom graphics alongside native input controls. Silvan compiles templates and styles at build time and renders through WGPU without a browser or JavaScript runtime.

[Get started](docs/getting-started.md) · [Examples](examples/README.md) · [Feature flags](docs/features.md) · [HTML and CSS reference](docs/web-standards-support.md) · [What’s new in 0.4.0](docs/v0.4.0.md)

[![Windward dashboard with an interactive power chart, 32 wind turbines and a direction indicator](docs/media/dashboard.png)](examples/README.md#wind-farm-dashboard)

*The [Windward example](examples/README.md#wind-farm-dashboard) connects a draggable canvas chart to two embedded WGPU surfaces. [Watch the interaction](docs/media/dashboard.apng) or [run the benchmark](benchmarks/README.md#dashboard-replay).*

## Try Silvan

Use **Rust 1.95 or newer** on Windows, macOS or Linux. For desktop examples, run in a graphical session with a compatible graphics driver. From the repository root or the extracted [0.4.0 source kit](https://github.com/gantro/silvan/releases/tag/v0.4.0), run one of these examples.

```sh
cargo run --locked -p silvan --example counter
cargo run --locked -p silvan --example editor_preview
cargo run --locked --release -p silvan --example dashboard
```

## Build a small app

The [first window guide](docs/getting-started.md) covers desktop prerequisites, fonts and project setup. For a project next to an extracted `silvan-0.4.0` directory, add this line under `[dependencies]` in `Cargo.toml`.

```toml
silvan = { path = "../silvan-0.4.0/crates/silvan", version = "=0.4.0" }
```

Once 0.4.0 is available on crates.io, the dependency line becomes `silvan = "0.4.0"`. The [archive installation guide](docs/installation.md) covers using the GitHub packages directly.

Copy `assets/fonts/InterVariable.ttf` from the source kit into your project root, alongside `Cargo.toml`. Put the following in `src/main.rs` and run `cargo run` from the project root.

```rust
use silvan::prelude::*;

fn main() -> silvan::Result<()> {
    let font = Font::from_bytes(std::fs::read("InterVariable.ttf")?, 0)?;
    App::new()
        .title("Counter")
        .size(300, 160)
        .font(font)
        .stylesheet(css!("main { padding: 24px; } p { margin-bottom: 16px; }"))
        .run(|| {
            let count = signal(0_u32);
            let label = count.clone();
            html! {
                <main>
                    <p>{move || format!("Count {}", label.get())}</p>
                    <button on:click={move |_| count.update(|n| *n += 1)}>"Add one"</button>
                </main>
            }
        })
}
```

Click **Add one** or press Tab and Enter. The handler and label share a signal. Silvan refreshes the bound text after each event and keeps the rest of the document mounted. The [file-backed counter](examples/README.md#counter) moves the template and stylesheet into their own files.

## What you can build

| Capability | How it works | Explore |
| --- | --- | --- |
| Responsive layouts | Combine flex and grid with custom properties, media queries and panel-sized automatic columns. | [CSS guide](docs/css-support.md) |
| Forms and editors | Bind control state, handle keyboard and pointer input, compose text with an IME and expose accessible names and values. | [Controls and input](docs/input.md) |
| Large collections | Mount visible rows and a small overscan region. Keep edits in your application model as rows leave the viewport. | [Lists and tables](docs/collections.md) |
| Custom graphics | Reuse paths, gradients and SVG icons. Attach hit regions to a canvas or composite a WGPU pass with the UI. | [Canvas and WGPU](docs/canvas.md) |
| Multiple windows | Send updates between independent documents and handle pending edits before closing. | [Editor and preview](examples/README.md#editor-and-preview) |
| Image export | Render offscreen to pixels using a GPU or software adapter. | [Offscreen examples](examples/README.md#gpu-foundation) |

Silvan implements a [desktop subset of HTML and CSS](docs/web-standards-support.md). Rust supplies application logic. The default build includes the window host, macros, accessibility, raster and outline text, SVG, canvas and animations. See the [feature guide](docs/features.md) for font fallback, runtime styles and smaller builds.

## Test state without a window

A `Document` can mount a template and resolve bindings with no font, GPU or event loop. When driving the document yourself, call `flush` after changing signals.

```rust
use silvan::prelude::*;

fn main() {
    let enabled = signal(false);
    let checked = enabled.clone();
    let mut doc = Document::new();
    let id = doc.mount(html! {
        <input type="checkbox" checked={move || checked.get()}/>
    });

    assert!(!doc.is_checked(id));
    enabled.set(true);
    doc.flush();
    assert!(doc.is_checked(id));
}
```

For the full API reference, run `cargo doc --locked -p silvan --all-features --no-deps --open` from the workspace root.

## License

Silvan and its original artwork are [MIT licensed](LICENSE). The examples use Inter and Noto Sans Hebrew under the SIL Open Font License 1.1. Include the applicable [font notices](assets/README.md) when redistributing those fonts.
