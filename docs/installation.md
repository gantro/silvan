# Installing Silvan 0.4.0

Use Rust 1.95 or newer. The [first window guide](getting-started.md) uses the GitHub source kit and includes a font, a complete application and desktop setup instructions. The library crates themselves contain no fonts.

## Using a checkout

To use a sibling checkout named `silvan`, add the following line to `[dependencies]` in your application’s `Cargo.toml`. Adjust the relative path if your project lives elsewhere.

```toml
silvan = { path = "../silvan/crates/silvan", version = "=0.4.0" }
```

Cargo follows the local dependencies between the nine crates. Keep the workspace together. Run `cargo run --locked -p silvan --example counter` inside the checkout to try the bundled fonts and controls.

## Using crates.io

After the registry release is available, use `silvan = "0.4.0"` under `[dependencies]`. For a specific build, see the [feature guide](features.md). When moving from local archives to the registry, remove the Silvan overrides from `[patch.crates-io]`.

## Archive-only installation

Download all nine `.crate` files and `SHA256SUMS` from the [GitHub release](https://github.com/gantro/silvan/releases/tag/v0.4.0). Create a project with `cargo new --bin archive-demo`. Verify each archive against the manifest before extraction. Extract all nine with `tar -xzf <archive>.crate` into a sibling folder named `vendor`. Each archive contains its own versioned directory. Put these sections in the application's root manifest, replacing its empty dependencies section.

```toml
[dependencies]
silvan = "=0.4.0"

[patch.crates-io]
silvan = { path = "../vendor/silvan-0.4.0" }
silvan-schema = { path = "../vendor/silvan-schema-0.4.0" }
silvan-vector = { path = "../vendor/silvan-vector-0.4.0" }
silvan-text = { path = "../vendor/silvan-text-0.4.0" }
silvan-core = { path = "../vendor/silvan-core-0.4.0" }
silvan-compiler = { path = "../vendor/silvan-compiler-0.4.0" }
silvan-macros = { path = "../vendor/silvan-macros-0.4.0" }
silvan-wgpu = { path = "../vendor/silvan-wgpu-0.4.0" }
silvan-winit = { path = "../vendor/silvan-winit-0.4.0" }
```

To check the installation without a font, put the following in `src/main.rs` and run `cargo run`. A desktop application needs its own licensed font or the kit's font and notice.

```rust
use silvan::{Document, html};
fn main() {
    let mut doc = Document::new();
    let root = doc.mount(html! { <p id="note">"Field note"</p> });
    assert_eq!(doc.find_id(root, "note"), Some(root));
}
```
