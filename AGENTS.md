# Working on Silvan

Silvan is a desktop-first, retained-mode Rust GUI toolkit. Its facade exposes compiled HTML templates and CSS, signals, retained documents, Taffy layout, display lists, windows, offscreen rendering, shaped glyph runs, monochrome SVG icons, accessible form controls, and a GPU vector canvas. The [runnable examples](examples/README.md) exercise the first six milestones in the [v0.1 architecture specification](silvan_technical_architecture.docx).

## Where changes belong

| Crate under `crates/` | Owns | Allowed internal dependencies |
| --- | --- | --- |
| `silvan` | Public API, prelude, app builder and macro re-exports | Selected runtime crates, macros, optional runtime compiler |
| `silvan-schema` | IDs, geometry, immutable templates, typed CSS and display-list contracts | None |
| `silvan-macros` | Host-side procedural macro entry points, Rust token parsing and emission | Compiler, schema |
| `silvan-compiler` | Markup and CSS parsing, selectors, validation and asset compilation | Schema, vector |
| `silvan-core` | DOM, signals, cascade, layout, widgets, events and painting | Schema, text, vector |
| `silvan-text` | Font discovery, fallback, shaping, paragraph layout, editing and glyph providers | Schema, vector for outline encoding |
| `silvan-vector` | CPU paths, stroke expansion, SVG preparation and Slug encoding | Schema |
| `silvan-wgpu` | GPU resources, pipelines, atlases, batching, clips and compositing | Schema, text, vector |
| `silvan-winit` | Event loop, windows, input, accessibility and redraw scheduling | Core, WGPU backend |

Keep dependencies acyclic. Core and compiler must build independently of Winit and WGPU. The renderer must support an offscreen target independently of Winit. Put shared dependency versions, the Rust 1.95 minimum and lints in the root manifest.

## Implementation contracts

- **Compilation.** Share the compiler between inline and file-backed `html!`, `css!` and `svg!` forms. Emit immutable templates, typed rules and prepared paths. Bind per-instance state at mount time. Track external file changes through generated includes or build-script dependencies. Report invalid input with source locations. Keep the compiler on the build host unless runtime loading is selected.
- **DOM and scheduling.** Use generational IDs and keep the logical DOM separate from layout boxes and fragments. Mutate documents and dispatch events on the UI thread. Batch effects, preserve identity across keyed reorders and release effects, handlers and resources on unmount. A color edit needs paint only, a resize reuses compiled CSS, and an idle window submits no frames.
- **CSS and layout.** Keep style, DOM and layout in core. Resolve the cascade into typed styles, preserve layout-dependent percentages, and use Taffy for block, flex and basic grid. Silvan owns inline text, baselines and intrinsic measurement. Diagnose unsupported CSS in strict mode and test each feature before claiming support. See the [CSS support contract](docs/css-support.md).
- **Input and accessibility.** Use logical CSS pixels for layout and physical pixels for rasterization and targets. Invert transforms and honor clips when hit-testing in reverse paint order. Preserve capture, target and bubble dispatch. Include keyboard focus, IME caret placement and accessibility semantics in widget changes.
- **Text and vector graphics.** Shape and lay out text once. Raster and Slug consume the same positioned runs, advances, clusters and baselines. Handle color and bitmap glyph fallback explicitly. Glyph outlines, SVG and canvas paths share the CPU path encoder. Validate fill rules and curve approximation at different scales.
- **Painting.** Core emits ordered geometry, resource handles, transforms, clips and layers. WGPU owns GPU resources and separates preparation from encoding. Preserve painter order when batching, blend premultiplied alpha in linear light, and retain enough CPU data for device recovery.
- **Features.** Keep facade features additive. Use `--no-default-features --features headless` for offscreen-only builds. Weak forwarding such as `silvan-winit?/accessibility` lets an integration follow `desktop` without enabling a window on its own. Define a fallback or diagnostic for unavailable providers when implementing them.

## Verification

Run from the workspace root. Check the affected feature in isolation as well as with the defaults. The dependency tests check the resolved graph for each configuration.

```sh
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked -p silvan --no-default-features --features macros --test counter
cargo test --locked -p silvan --no-default-features --features macros --test css_layout
cargo test --locked -p silvan --no-default-features --features macros,accessibility --test input
cargo test --locked -p silvan --no-default-features --features canvas,macros,headless --test canvas
cargo check --locked -p silvan --no-default-features
cargo check --locked -p silvan --no-default-features --features headless
cargo test --locked -p silvan --no-default-features --features headless --test gpu_pixels
cargo test --locked -p silvan --no-default-features --features headless,raster-text,slug,svg --test text_pixels
python tests/test_workspace.py
```

Keep unit tests with the owning crate. Use `tests/` for cross-crate integration and visual fixtures. Exercise scale changes, IME, focus, clipping and paint order as those systems land. Verify desktop builds on Windows, Linux and macOS, and run representative rendering and accessibility tests on real hardware. Record machine, backend, scale factor, workload and cache state with results in `benchmarks/`.

Use the [release guide](docs/release.md) for packaging, asset verification and native backend checks. The [benchmark suite](benchmarks/README.md) records the milestone-seven budgets and reference-machine results.

## Delivery order

Deliver a testable artifact at each milestone (§12 of the specification).

1. Open a window and render rectangles, clips and images both onscreen and offscreen with event-driven redraws.
2. Compare raster and Slug text from the same shaped runs and render an SVG icon.
3. Mount a compiled counter with signals, stable IDs and dynamic slots.
4. Exercise the supported cascade, Taffy layout and scrolling in the CSS gallery.
5. Verify native controls, focus, editing, IME and accessibility.
6. Exercise reusable canvas paths, gradients, transitions, external textures and layers.
7. Measure budgets, test virtualization and desktop backends, verify asset licenses, and finish packaging.
