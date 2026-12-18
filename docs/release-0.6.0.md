# Silvan 0.6.0 release notes

**18 December 2026** · [GitHub downloads and checksums](https://github.com/gantro/silvan/releases/tag/v0.6.0) · [crates.io](https://crates.io/crates/silvan/0.6.0) · [API reference](https://docs.rs/silvan/0.6.0/silvan/)

Silvan 0.6.0 adds the [CAD workbench](workbench.md), virtual assembly browsing, indexed canvas selection, independent live GPU views, command routing, docking and multi-part property edits. The [migration guide](v0.6.0.md) covers source changes for diagnostic consumers.

## Install and check

Use Rust 1.95 or newer. Run `cargo add silvan@0.6.0` in your project. For the bundled examples, download the source kit from GitHub. Verify `silvan-0.6.0-source.zip` and the nine `.crate` archives against `SHA256SUMS` from the same build. Follow the [first-window walkthrough](getting-started.md) or [archive installation](installation.md#archive-only-installation). The source kit includes the workbench, shaders, bundled font licenses and runnable examples. It omits development plans and repository-only qualification tools.

From the extracted directory, choose an unused session path. The scenario saves a model, opens both document close orders, injects failures and checks recovery. Export the saved model in a fresh process. The final command exercises the window-free feature set.

```sh
cargo run --locked -p silvan --example cad_workbench --features devtools,headless -- --scenario session
cargo run --locked -p silvan --example cad_workbench --features devtools,headless -- --export session/assembly.svnmodel plan.ppm
cargo run --locked -p silvan --example drafting_export --no-default-features --features canvas,headless -- drawing.png
```

The workbench produces a 100 × 40 pixel crop. The separate drafting example produces a 720 × 400 PNG. See [examples](../examples/README.md) for the counter, editor, dashboard, viewport and Gantt, and the [reference workloads](../benchmarks/README.md) for repeatable performance checks.

## CAD workbench qualification

The [release decision](https://github.com/gantro/silvan/blob/v0.6.0/docs/roadmap-v0.6.0.md#m10-decision-record) accepts the M9 eight-hour Windows run, the M10 40-minute frame series and 1,000 cycles, and the focused monitor retest after a fix to the example. The library code stayed unchanged across these builds. The [benchmark report](https://github.com/gantro/silvan/blob/v0.6.0/benchmarks/cad-v0.6.0.md#m10-release-qualification) identifies the executable for each run. Use the virtual assembly explorer for large models. The persistent `tree()` missed the 10,000-leaf selection and toggle targets.

## Desktop coverage and limits

- Windows 11 DX12 is the physical reference. The available displays cover 100% and 150%. Narrator announced hierarchy, selection and validation errors on the initial 0.6.0 candidate. A pasted validation error was announced twice. Two checks remain open and nonblocking for 0.6.0. A physical move to a 200% display and Japanese IME composition with a visible candidate window are unverified.
- Linux X11 and Wayland with Vulkan and OpenGL, and macOS Metal, are supported with hosted testing. Physical Linux and Mac hardware checks are experimental and unverified for this release. Hosted timings describe virtual or software renderers. OpenGL and Metal lack allocator telemetry in this WGPU version.
- On WSLg with Ubuntu 26.04 and Mesa 26.0.8 software rendering, closing the editor first can reset the Wayland Vulkan connection. Exclude that WSLg path. Use X11 with the X11 keyboard library installed and `DISPLAY` set. In a WSL shell, run `env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET WGPU_BACKEND=vulkan cargo run --locked -p silvan --example editor_preview --features hot-reload -- --smoke editor-first`. Repeat with `preview-first`. The same binaries passed the close-order control under labwc. Native Linux driver behavior remains unverified.
- Pen, touch and trackpad input are experimental. Automated device tests cover recorded and synthetic input. Six-axis controller support is an integration boundary. Hardware calibration and vendor SDKs are outside the toolkit. Keep pointer and keyboard alternatives available.
