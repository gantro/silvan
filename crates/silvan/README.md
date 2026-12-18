# Silvan

Build native desktop interfaces in Rust with HTML templates, CSS and reactive state. Silvan compiles your markup and styles into typed data, retains the document between events and renders through WGPU. No browser or JavaScript runtime is required.

**Rust 1.95+** · Windows, macOS and Linux · [API reference](https://docs.rs/silvan/latest/silvan/) · MIT

## Install

For the 0.6.0 candidate, extract the matching source kit next to your project. Add Silvan to the `[dependencies]` section of a Rust binary project.

```toml
silvan = { path = "../silvan-0.6.0/crates/silvan", version = "=0.6.0" }
```

## Try a binding

Put this in `src/main.rs` and run `cargo run`. The checkbox follows a Rust signal. You can test the document without creating a window, loading fonts or starting a GPU.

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

## Open a window

Run in a graphical session with a WGPU-compatible driver. Put a licensed TrueType font named `InterVariable.ttf` in the project root, or change the path to your preferred font. Silvan leaves font selection and redistribution to the application.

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

Click **Add one** or press Tab and Enter. The handler updates the signal, and the desktop host refreshes the label after the event. Use `html_file!` and `css_file!` to keep larger templates and styles in separate files. Paths are relative to the Rust file that calls the macro.

## Choose a build

| Use case | Features |
| --- | --- |
| Desktop application | Defaults include `desktop`, `macros`, `accessibility`, `raster-text`, `slug`, `svg` and `canvas`. Canvas also enables `animations`. |
| Document and layout tests | Disable defaults and enable `macros` for compiled templates and styles. |
| Offscreen text and graphics | Disable defaults and enable `headless`, `macros` and `raster-text`. Add `canvas` for paths and embedded WGPU surfaces. A GPU or software adapter is required. |
| Installed font fallback | Add `system-fonts` and call `FontRegistry::discover_system_fonts`. |
| Runtime styles | Add `runtime-css` for `compile_css` or `hot-reload` to watch stylesheet changes. Templates still compile at build time. |
| Frame diagnostics | Add `devtools` to inspect work per frame. |

Silvan implements a desktop subset of HTML and CSS, including block, flex and grid layouts. Use Rust handlers for behavior. Native controls support keyboard focus, IME input and accessibility. Password fields mask displayed and accessible text, while application callbacks can read the underlying value.

## License

Silvan is distributed under the MIT license. The package includes the license text in `LICENSE`.
