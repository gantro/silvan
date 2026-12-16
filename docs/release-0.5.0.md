# Silvan 0.5.0 release notes

**15 December 2026** · [Migration guide and API changes](v0.5.0.md#reviewed-api-changes-from-041) · [Installation](installation.md) · [Examples](../examples/README.md)

Start with the [counter](getting-started.md) or open the [part inspector](../examples/README.md#part-inspector).
In the inspector, select a part in the tree, step its width, then pick the same part
in the drawing. The inspector and the drawing share a selection. The example
also supports keyboard input, undo and a resizable GPU surface.

All nine packages use version 0.5.0 and require Rust 1.95 or later. Run
`cargo add silvan@0.5.0` to install [Silvan from crates.io](https://crates.io/crates/silvan/0.5.0).

**Hardware verification remains open on Linux and macOS.** Linux tests passed on
Mesa software rendering under X11 and labwc Wayland. The macOS runner used an
Apple Paravirtual device. Testing Vulkan and OpenGL on a physical Linux GPU and
Metal on a physical Mac remains follow-up work. See the [platform results](#platform-evidence-and-remaining-limits)
for the WSLg Vulkan issue and the available workarounds.

## Capabilities

| Task | Available in 0.5.0 | Boundary |
| --- | --- | --- |
| Build a desktop UI | Compiled HTML, CSS, signals, typed event names, fallible updates and typed errors | HTML is compiled at build time. `runtime-css` loads CSS. See [feature flags](features.md). |
| Recover from data errors | Checked mounts and updates, duplicate key diagnostics and retry with retained IDs | Choose the checked [collection APIs](collections.md#recover-a-rejected-loop) for external data. |
| Edit a drawing | Camera transforms, tolerance in logical pixels, capture, keyed picks and retained layers | Native pinch remains unverified. The two-contact helper is opt-in. See [canvas interaction](canvas.md). |
| Draw and export | Screen overlays, hairlines, circular radial gradients, image patterns, resizable GPU surfaces and clipped offscreen scenes | Both stretch paints passed clipping and reuse tests. GPU output still requires a compatible adapter. |
| Manage documents | Open windows during a running session, cancel pending requests and route messages to live owners | UI factories run on the UI thread. Handle local failures before propagating fatal errors. See [window lifetimes](v0.5.0.md#runtime-windows). |
| Navigate controls | Keyed tree, accessible selection, focus restoration, numeric stepping and optional validated date text | The graphical calendar is deferred. Its prototype lacked selected-day and grid-position information for readers. See [controls](input.md). |

## Run the examples

Run from the extracted source directory. The export writes a 720 × 400 PNG.
For an existing program, follow the [counter, handler, loop, list and canvas changes](v0.5.0.md#first-migration-checks)
before changing the drawing or event architecture.

```sh
cargo run --locked -p silvan --example counter
cargo run --locked -p silvan --example viewport
cargo run --locked -p silvan --example gantt
cargo run --locked -p silvan --no-default-features --features canvas,headless --example drafting_export -- drawing.png
```

## Performance

The [Windows DX12 reference workload](../benchmarks/README.md#silvan-050-optimization-checks)
ran on a Ryzen 5 5600X and GeForce RTX 4060. The following CPU figures are
medians of warm run p95s in microseconds, comparing the frozen 0.4.1 trace
with 12 runs of the optimized library. An independent 18-run series confirmed
all three targets. These are CPU operations, excluding display latency.

| Workload | 0.4.1 | 0.5.0 | Reduction |
| --- | ---: | ---: | ---: |
| Pan 10,000 parts | 13.2 | 2.5 | 81.1% |
| Pick a path among 10,000 parts | 776.4 | 124.6 | 84.0% |
| Scroll 1,000 editable rows | 510.7 | 221.8 | 56.6% |

The [reference suite](../benchmarks/results/v0.5.0-windows-dx12.json) kept
the original budgets. The 100,000-item list peaked at 52 nodes and under 2 MiB.
The original canvas needed 32 draws. The dashboard recorded 64 warm frames,
96 surface passes and zero restyles, new instance buffers or glyph and path uploads.
Four stage medians rose by more than 5% in both optimization comparisons
despite staying within budget. They were list encoder finalization, 0.5× Slug
preparation, 2× raster preparation and 8× Slug GPU time. Two more series of six pairs each on the release
candidate did not reproduce any of those increases above 5%. Two-window first
presentation was also slower than in 0.4.1. Most of that increase preceded
the optimization work.

## Platform evidence and remaining limits

| Environment | Observations and limits |
| --- | --- |
| Windows 11, DX12 | The reference desktop covered two displays at 100% and 150%, idle windows, device recreation, editor close order, the inspector and Gantt. Windows Narrator read branch levels, collapse state, sibling positions and a width step. This covers a subset of controls. |
| Linux X11 | WSLg with Mesa llvmpipe passed Vulkan and OpenGL surface, editor, viewport, Gantt and simulated recovery checks. This is software rendering. |
| Linux Wayland | WSLg OpenGL passed those checks. A Vulkan editor-first close reproduced a display connection reset. A separate recovery trial lost the connection during setup. Both surface and close-order tests passed under labwc with both backends. Use X11 or the tested OpenGL path on affected WSLg sessions. The Xvfb runtime test requires a window manager to keep an idle peer away from the initial pointer. Native Linux GPU results are outstanding. |
| macOS Metal | The hosted Apple Paravirtual device passed surface, inspector, Gantt and runtime recovery probes on Metal. Confirm physical adapter, reader and display behavior on a Mac before claiming hardware coverage. |
| Keyboard and text composition | Automated tests cover keyboard focus, preedit, cancellation, commit and caret placement. Simulated Japanese composition preserved focus and the Windows candidate rectangle through two 100% → 150% → 100% display changes. Live composition and visible candidate placement remain unverified. |

A renderer rebuild exercises the recovery path under controlled conditions.
Physical adapter removal, native multi-touch gestures and speech on every
platform remain outside the verified coverage.
