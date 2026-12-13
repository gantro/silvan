# Building and checking a Silvan release

For 0.4.0 see [release notes and compatibility](v0.4.0.md), [installation](getting-started.md), [features](features.md) and [GitHub release](https://github.com/gantro/silvan/releases/tag/v0.4.0). The CSS priorities below refer to the CSS roadmap.

P1 changes the control theme’s keyboard focus border to an outline. Custom themes can use `:focus-visible` and `outline-offset` to preserve control geometry. A transformed static container now anchors its absolute descendants, including when its transform is an explicit identity. [P1 behavior and limits](css-support.md#p1-verification-and-remaining-deviations)

The [P0 CSS migration notes](css-support.md#p0-verification-and-migration) cover changed background defaults, gradient and transition midpoints, flex bases, scrollbars and shadow edges.

P2 changes how interrupted transitions reverse. Durations shorten according to eased progress at the style change, including when the change falls between frames. The [P2 contract](css-support.md#p2-verification-and-remaining-deviations) lists the supported grid, positioning, painting, motion and text-selection behavior.

Use Rust 1.95 or newer and Python 3.12 or newer. Silvan is a library distributed as nine Cargo archives and a source kit with runnable examples. The public application dependency is `silvan`.

```sh
python tools/verify_assets.py
python tools/package_release.py
```

The packaging command reads the current workspace, including local changes. It builds the normalized Cargo archives, unpacks them into a clean workspace with local patches for the nine sibling crates, and runs their unit and documentation tests with all features. A standalone consumer depends on the archived facade and runs a compiled template. Pass `--consumer-target i686-pc-windows-msvc` on a Windows host with that target installed to build the same consumer for a second architecture. Verification checks external pins against the source lockfile and resolves relative documentation links inside the extracted kit. It also unpacks the source ZIP, checks every Cargo target there, and verifies the three font fixtures, the three SVG assets and their notices. Use `--offline` with a populated Cargo cache.

The verified artifacts and their SHA-256 manifest are written under `target/dist/silvan-0.4.0/`. The source kit contains the lockfile, test fixtures, galleries, workloads and guides. Each crate contains an MIT notice, a README and redistributable Rust sources. Embedded WGSL and the default stylesheet travel with their owning crates. The galleries use the fonts and copyright notices supplied together in the source kit. A downstream application embedding the font must distribute its OFL notice alongside its executable. The v0.4.0 release is GitHub-only. Registry publication is deferred until the name is reserved.

To use the source kit from another project, extract it alongside the application and add the facade to the application's manifest.

```toml
[dependencies]
silvan = { path = "../silvan-0.4.0/crates/silvan" }
```

### Archive-only installation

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

For a font-free check, put the following in `src/main.rs` and run `cargo run`. A desktop application needs its own licensed font or the kit's font and notice.

```rust
use silvan::{Document, html};
fn main() {
    let mut doc = Document::new();
    let root = doc.mount(html! { <p id="note">"Field note"</p> });
    assert_eq!(doc.find_id(root, "note"), Some(root));
}
```

### Dependency review

Run the checks from the workspace root. CI compares all resolved external package names, versions and declared license expressions with the reviewed inventory. A change, missing license, failed audit, vulnerability or unsoundness fails the gate. Review maintenance warnings and yanked releases before shipping.

```sh
cargo install cargo-audit --version 0.23.0 --locked
python tools/verify_dependencies.py
python tests/test_release.py
```

Use `cargo tree --locked --all-features --target all -i NAME` to trace each finding. Upgrade the affected package or its parent, then run the audit again. For an intentional change, inspect the package license and notices, update attribution where required and run `python tools/verify_dependencies.py --write-inventory`. Review the diff before committing. The inventory records Cargo metadata only. The separate asset check verifies the bundled files and notices. With a populated cache, `--licenses-only` skips the live advisory lookup.

## Native verification

Set `WGPU_BACKEND` to the backend to test, then run the commands below on a machine with a display. Pass the same backend name to `desktop_probe`. On Linux CI a Mesa driver and Xvfb provide the GPU and display. On Windows use `$env:WGPU_BACKEND='dx12'` in PowerShell.

```sh
WGPU_BACKEND=vulkan cargo run --locked -p silvan-winit --example desktop_probe -- vulkan
WGPU_BACKEND=vulkan cargo test --locked -p silvan --all-features --test gpu_pixels --test text_pixels --test canvas
cargo test --locked -p silvan --no-default-features --features macros --test virtual_list
```

| Platform | Backend to request | Checks |
| --- | --- | --- |
| Windows | `dx12`, `vulkan` | Actual adapter, dual-surface presentation, golden pixels and DPI. The Windows job also exercises UI Automation. |
| Linux | `vulkan`, `gl` | Vulkan and capable OpenGL drivers, offscreen pixels, window presentation, shared resources and passive redraw. |
| macOS | `metal` | Actual Metal adapter, offscreen pixels and native window presentation. |

The native probe opens two windows, samples a producer texture created once on a shared device, changes one scene, then observes both windows for 350 ms after the changed frame. A backend mismatch, additional idle submission, missing frame or timeout fails the probe. Each surface keeps its own presentation size and scene. A second surface can use `SurfaceRenderer::shared_surface` on a compatible adapter and surface format. The probe records Rust heap usage and WGPU's allocation total on drivers exposing it. Driver reservations and compositor memory are outside that total.

For the Windows picker test, build `editor_preview` with its default features and run `powershell -NoProfile -File tests/editor_files_uia.ps1`. On a physical Windows desktop with different scales on its first two displays, `tests/window_dpi_uia.ps1` moves the editor between them and verifies the draft's accessible bounds, focus and selected text. The preview remains on the first display. [0.3.0 release gates](roadmap-v0.3.0.md#native-behavior-and-remaining-blockers)

### Earlier 0.3 verification results

The Windows 11 run used an NVIDIA RTX 4060 at 150% display scale. Windows UI Automation exercised text editing, toggling, modal scope and dismissal. D3D12 and Vulkan presented both surfaces and kept the second window idle when the first scene changed. Ubuntu 26.04 under WSLg used Mesa llvmpipe (LLVM 21.1.8) at scale 1. Both Vulkan and OpenGL passed the native probe and offscreen pixel suite. One concurrent Ubuntu Vulkan test process exited with SIGSEGV. Running the GPU cases sequentially with the Mesa software ICD selected passed, including the test that creates two devices. The Linux GPU CI steps run these cases sequentially.

On December 10, 2026, GitHub Actions verified commit `e2afc42` on macOS 26.7.2 (arm64). WGPU selected Metal on the `Apple Paravirtual device` at scale 1. Both windows presented from one producer device. Updating the first window left the second idle, and the probe observed zero submissions during the 350 ms idle interval. All 16 Canvas, GPU pixel and text tests passed, and the Canvas gallery completed its native smoke run. [Metal CI job and logs](https://github.com/gantro/silvan/actions/runs/48554352563/job/149179425159)

## Virtualized fixed-height lists

`virtual_list` returns a scrolling view and its controller. Mount the view in a container with a definite height, then bind its mounted root to the `InputView`. The controller follows normal wheel, touch, focus-reveal and resize updates. Scrolling preserves IDs in overlapping rows. Leaving the mounted range releases a row's handlers, effects and local editor state. Keep persistent row data in the application model. Rows are keyed by index and each row must occupy the declared height, including spacing.

```rust
let (rows, controller) = virtual_list(100_000, 20.0, 2, |index| {
    html! { <div style="height:20px">{index}</div> }
})?;
let root = document.mount(rows);
let mut view = InputView::new(document, root, layout, [360., 400.], TextRenderMode::Raster)?;
view.bind_virtual_list(root, controller)?;
view.set_virtual_list_count(root, 80_000)?;
```

Two spacer boxes preserve total scroll extent. A 400-pixel viewport, 20-pixel rows and two overscan rows on each side retain 24 rows at an aligned interior offset. A fractional offset can expose one additional partial row. The benchmark counts every live node, including row text and structural nodes.

See the [benchmark procedure and budgets](../benchmarks/README.md) and [asset provenance](../assets/README.md).
