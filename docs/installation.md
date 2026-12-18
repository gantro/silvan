# Installing Silvan

Use Rust 1.95 or newer. For a desktop app, check the [platform requirements](getting-started.md#1-check-desktop-requirements) and supply a licensed font. Library crates contain no fonts.

## Using crates.io

The 0.6.0 candidate is available from the [source kit](#using-the-source-kit), checkout or local archives. For the earlier registry release, create a new binary project and add [Silvan 0.5.0](https://crates.io/crates/silvan/0.5.0). To run the bundled examples, use the [source kit](#using-the-source-kit) or a [checkout](#using-a-checkout).

```sh
cargo new --bin first-window
cd first-window
cargo add silvan@0.5.0
```

For an existing project, add `silvan = "0.5.0"` under `[dependencies]`. Cargo resolves the other eight Silvan packages automatically with the default features. If you previously used local archives, remove the Silvan overrides from `[patch.crates-io]` when switching to the registry.

Follow the [desktop counter](../README.md#build-a-small-app) to open a window or [test a binding](../README.md#test-state-without-a-window) without a font, display or GPU. See the [feature guide](features.md) for headless rendering and smaller builds.

## Using the source kit

The [source kit walkthrough](getting-started.md) includes a complete counter, example fonts and license notices. Use it to run the bundled examples or work with all nine crates locally.

## Using a checkout

To use a sibling checkout named `silvan`, add the following line to `[dependencies]` in your application’s `Cargo.toml`. Adjust the relative path if your project lives elsewhere.

```toml
silvan = { path = "../silvan/crates/silvan", version = "=0.6.0" }
```

Cargo follows the local dependencies between the nine crates. Keep the workspace together. Run `cargo run --locked -p silvan --example counter` inside the checkout to try the bundled fonts and controls.

## Archive-only installation

Use the nine `.crate` files and `SHA256SUMS` from the same [0.6.0 build](release-0.6.0.md). All nine packages use the shared 0.6.0 schema. Create a project with `cargo new --bin archive-demo`. Verify each archive against the manifest before extraction. Extract all nine with `tar -xzf <archive>.crate` into a sibling folder named `vendor`. Each archive contains its own versioned directory. Put these sections in the application's root manifest, replacing its empty dependencies section.

```toml
[dependencies]
silvan = "=0.6.0"

[patch.crates-io]
silvan = { path = "../vendor/silvan-0.6.0" }
silvan-schema = { path = "../vendor/silvan-schema-0.6.0" }
silvan-vector = { path = "../vendor/silvan-vector-0.6.0" }
silvan-text = { path = "../vendor/silvan-text-0.6.0" }
silvan-core = { path = "../vendor/silvan-core-0.6.0" }
silvan-compiler = { path = "../vendor/silvan-compiler-0.6.0" }
silvan-macros = { path = "../vendor/silvan-macros-0.6.0" }
silvan-wgpu = { path = "../vendor/silvan-wgpu-0.6.0" }
silvan-winit = { path = "../vendor/silvan-winit-0.6.0" }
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
