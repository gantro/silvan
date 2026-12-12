# Release benchmarks

From a desktop session run the optimized workloads and the two-window probe. The runner verifies the backend reported by WGPU and writes JSON with CPU, GPU, driver, Rust version, OS, presentation scale and individual measurements.

```sh
python benchmarks/run.py --backend dx12 --reference --output target/reference.json
python benchmarks/run.py --backend vulkan --output target/vulkan.json
```

`--reference` applies the latency and executable-size ceilings from [budgets.json](budgets.json) on the recorded Windows Ryzen 5 5600X / RTX 4060 machine. Other machines check structural and memory limits and report timings for comparison. Use `--offscreen-only` on machines without a window system. A missing required metric, non-finite measurement, backend mismatch or budget violation makes the runner exit unsuccessfully. The full report is saved on budget failure.

## Workloads

| Workload | Measurement boundary |
| --- | --- |
| 1,000 retained nodes and 100 distinct SVG paths | Time from document construction through first offscreen readback at 640 × 400, including a new device, pipelines and cold resources. Also measures mounting, draw calls, geometry upload bytes and the size of the release Canvas gallery executable with its embedded font. |
| 10,000 visible glyphs | One 100-glyph line repeated on 100 baselines. Both providers use the same shaped run. Physical targets grow with scale to keep every glyph visible at 0.5×, 1×, 2×, 4× and 8×. Each provider/scale starts on a fresh device, followed by five warm re-preparations and frames. Reports CPU preparation and encoding, GPU draw duration, resident texture bytes, additional uploads and mean absolute alpha difference across the union of inked pixels. |
| Reactive text and style updates plus resize | 64 updates of the bound label, CSS class and viewport. Samples cover effect flushing, the combined cascade/layout update, and display-list painting. |
| 100,000-item fixed-height list | 360 × 400 viewport, 20-pixel rows, two overscan rows on each side. Mixes single-row scrolls and 6,000-row jumps over 64 input updates. Counts all live nodes and live Rust heap growth after loading the font. A separate 32-frame sequence measures synchronous scroll-to-readback latency, display-list painting, preparation, GPU time and draw calls. The `p1_list` variant applies a dashed border, elliptical corners, logical padding with CSS math, dotted underlining and letter spacing to the same rows. |
| Dynamic canvas | Sixteen frames each generate and encode 32 changing Bézier paths at 256 × 128. Records CPU construction and GPU preparation together, draw calls, nontransparent pixels, GPU duration and total synchronous frame time. |
| Idle and multi-window | Two native windows share a device and external texture. After initial mapping settles, one invalidation must update only its target. The probe counts submissions during 350 ms of idle time and samples live Rust heap and backend-reported GPU allocation bytes. |

GPU duration comes from WGPU timestamp queries spanning the scene's render passes and excludes the copy to the CPU. The synchronous frame measurements include target creation, queue submission, GPU completion and readback. Offscreen scale is 1× except for the text sweep. A cold resource cache is per renderer. Driver and OS caches retain their ordinary process-to-process behavior. The reported p95 is the nearest-rank percentile within each workload. Five warm text samples give a conservative maximum and do not establish a precise tail distribution.

## Retained editor edits

Run the four native edit workloads from a desktop session. The full desktop benchmark also includes them. Each workload starts a fresh process with the production two-window host, a 1,000-node editor, a retained preview, the editor example's Latin/Hebrew passage and both bundled faces. Only the editor watches the temporary stylesheet. The benchmark enables `devtools` work counters for this executable. [Probe](editor/main.rs)

```sh
python benchmarks/run.py --editor-only --backend dx12 --output target/editor-edits.json
```

`mount` measures startup with a cold renderer through presentation of both windows. `cold` is the first application of the edit after both windows settle. The initial scene's resources are already resident. The probe restores the original state, waits for presentations to settle, and repeats the identical edit for `warm`. Each edit measures time from request to the editor's last presentation for that change. A separate 350 ms observation interval detects peer redraws. File-save latency includes the stylesheet watcher's polling interval. Each timing is a single observation.

| Change in the editor | What the probe exercises | Paragraphs shaped | Taffy passes | CSS compilations | Editor / preview frames |
| --- | --- | ---: | ---: | ---: | ---: |
| Text color | Change the class on one paragraph | 0 | 0 | 0 | 1 / 0 |
| One grapheme | Commit a Hebrew letter and combining mark to the focused textarea, then use Backspace to restore the draft | 1 | 0 | 0 | 1 / 0 |
| Native resize | Request a change from 420 to 320 logical pixels wide and wait for the actual surface size | 0 | 1 | 0 | 1 / 0 |
| Stylesheet save | Atomically replace the watched file and observe the new 8 px paragraph padding | 0 | 1 | 1 | 1 / 0 |

These counts held on the Ryzen 5 5600X / RTX 4060 at 1.5× under Windows DX12 and Vulkan for both the first edit and the repeat. Each visit count was **1,000**. The cascade computed styles for **999** nodes and traversed one transparent keyed fragment. Each edit allocated one GPU instance buffer. The first grapheme commit uploaded 2,140 raster bytes and the first resize uploaded 5,101. Both warm repeats reused those glyphs. [DX12 records](results/v0.3-m1-windows-dx12.json) · [Vulkan records](results/v0.3-m1-windows-vulkan.json)

The JSON records the source revision, machine, actual backend, adapter, driver, scale per window, operation and cache state. A revision suffix fingerprints local source changes. Counters are process-wide deltas across each isolated interval, including the CSS compiler's worker thread. Node visits count the style traversal including structural fragments, and restyles count cascade evaluations. Paragraph shapes count calls to the shared paragraph shaper, including editor text. GPU bytes count instance payloads, raster masks, Slug geometry, RGBA images, gradient stops and viewport uniforms at their upload sites. They exclude readbacks, empty attachments and writes made by external producers. Frame counts come from successful native presentations.

## Cache and latency budgets

Cold calibration on the reference desktop measured 595 ms to first readback, 0.30 ms to mount the static document, and 0.55 ms p95 for CPU scroll updates. Those measurements informed a 1,000 ms startup ceiling. The scroll and dynamic canvas synchronous frame ceilings are 16.7 ms. Each provider has an 8 ms warm GPU ceiling across the zoom range. These values apply to the workloads and machine above.

Silvan retains at most four raster atlas pages totaling 4 MiB and 512 Slug geometries totaling 8 MiB per device. Prepared scenes can hold evicted bindings until their last draw. The font glyph cache holds up to 1,024 entries per face instance, including at most 8 MiB of decoded strike pixels. Retained runs own their pixels independently. Color RGBA and grayscale mask pages share the existing raster atlas budget. Raster upload bytes include all four channels for a color glyph. The gradient cache holds up to 64 stop textures, and simultaneous offscreen layer attachments have a 256 MiB budget. Mounted style/layout/paragraph data follow DOM lifetime. The virtual-list workload has ceilings of 52 live nodes and 2 MiB of additional live Rust allocations. Counters distinguish texture payload uploaded, live cache bytes, hits and evictions. The text test forces both providers to evict and reuses the previously prepared bindings to check pixel correctness.

## CSS P0 reference run

The final Windows DX12 run passed all release budgets on the Ryzen 5 5600X and RTX 4060. The editor and preview ran at 1.5×. The cold and warm color edits each visited 1,000 nodes, computed 999 styles, shaped zero paragraphs, ran zero layouts and presented one editor frame. The idle windows submitted zero frames. [P0 measurements and machine details](results/css-p0-windows-dx12.json)

| Workload | Prior release, three launches | P0, one launch | Budget |
| --- | ---: | ---: | ---: |
| Static first paint | 496–650 ms | 491 ms | 1,000 ms |
| Update style/layout p95 | 0.021–0.033 ms | 0.037 ms | 0.5 ms |
| Update paint p95 | 0.0008–0.0012 ms | 0.0016 ms | 0.1 ms |
| List scroll through readback p95 | 0.83–2.40 ms | 1.72 ms | 16.7 ms |

An intermediate implementation compiled the Gaussian shadow into the general paint pipeline and measured 1,266 ms for first paint. The renderer now creates a dedicated shadow pipeline on first use. The static scene retained its 101 draw calls. A separate offscreen fixture verifies that repeating a one-pixel image 8,192 times costs one draw. The timings above describe individual launches with ordinary OS and driver cache behavior. [Prior release runs](results/v0.3-release-dx12.json) · [Tiling and shadow fixtures](../tests/vector_boxes.rs)

## CSS P1 reference run

On the Windows DX12 reference desktop, the flat and styled workloads each retained 52 live nodes. The styled list adds dashed borders, elliptical corners, logical padding and dotted text decorations. The table reports p95 over 32 scroll-to-readback frames, except draw calls, which count the last frame. [P1 measurements and machine details](results/css-p1-windows-dx12.json)

| List workload | Paint | GPU preparation | GPU draw | Scroll through readback | Draw calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flat | 0.021 ms | 0.113 ms | 0.004 ms | 1.27 ms | 1 |
| P1 styles | 0.051 ms | 0.094 ms | 0.070 ms | 2.93 ms | 80 |

The P0 flat-list readback measured 1.72 ms. P1 measured 0.030 ms for update style/layout and 0.0013 ms for update paint. Static first paint took 495 ms with 101 draws. The cold and warm editor color changes each presented one editor frame, shaped zero paragraphs and ran zero layouts. The idle probe submitted zero frames. All release budgets passed. [P0 comparison](results/css-p0-windows-dx12.json) · [Release budgets](budgets.json)

## CSS P2 reference run

The same 100,000-row list scrolls in a 360 × 400 logical-pixel viewport at 1× on the Windows DX12 Ryzen 5 5600X / RTX 4060 reference machine. Each workload retained 52 live nodes. The P2 cards use a diagonal gradient, 5 px corners, an outer spread shadow and an inset shadow. Paint, preparation, GPU draw and scroll through readback are p95 across 32 frames. Draw calls count the final frame. [Workload](suite/main.rs) · [Machine, timings and cache counters](results/css-p2-windows-dx12.json)

| Rows | Paint | GPU preparation | GPU draw | Scroll through readback | Draw calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flat | 0.026 ms | 0.083 ms | 0.003 ms | 1.16 ms | 1 |
| P1 styles | 0.062 ms | 0.091 ms | 0.071 ms | 2.66 ms | 80 |
| P2 shadowed cards | 0.060 ms | 0.093 ms | 0.466 ms | 2.47 ms | 102 |

All reference release budgets passed. Update style/layout measured 0.056 ms p95 and update paint measured 0.0026 ms p95. Static first paint took 527 ms. The P1 flat-list control measured 1.27 ms through readback in its original run. At 1.5×, the cold and warm editor color edits each visited 1,000 nodes, recomputed 999 styles, shaped zero paragraphs, ran zero layouts and presented one editor frame. The native idle probe submitted zero frames. [P1 comparison](results/css-p1-windows-dx12.json) · [Release budgets](budgets.json)

## CSS P3 reference run

The Windows 11 DX12 reference run used a Ryzen 5 5600X, RTX 4060 and the [P2 list workloads](#css-p2-reference-run) at 1×. Each kept 52 live nodes out of 100,000 rows. The table shows p95 across 32 frames on a retained renderer, with draw calls for the final frame. [Machine, metrics and editor cache states](results/css-p3-windows-dx12.json)

| Rows | Paint | GPU preparation | GPU draw | Scroll through readback | Draw calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flat | 0.019 ms | 0.092 ms | 0.003 ms | 2.10 ms | 1 |
| P1 styles | 0.058 ms | 0.109 ms | 0.070 ms | 2.62 ms | 80 |
| P2 shadowed cards | 0.056 ms | 0.092 ms | 0.469 ms | 3.28 ms | 102 |

All configured [budgets](budgets.json) passed. Style/layout updates measured 0.027 ms p95 and update paint measured 0.0013 ms. Draw counts match P2. Flat and shadowed readback times increased from 1.16 and 2.47 ms in the historical P2 run. A preliminary run overlapping other builds measured 17.24 ms for P1 styles. The recorded run above was repeated after the builds finished. These end-to-end timings include synchronous GPU readback and vary with system load.

At 1.5×, both the cold and warm editor color edits visited 1,000 nodes and recomputed 999 styles. Each presented one editor frame with zero paragraphs shaped, layout passes or preview frames. The two-window idle probe submitted zero frames.

## CSS P4 reference run

The [Windows 11 DX12 run](results/css-p4-windows-dx12.json) on the Ryzen 5 5600X and RTX 4060 passed the [release budgets](budgets.json). It recorded 118 metrics and 12 editor samples. The retained [list workloads](#css-p2-reference-run) each kept 52 of 100,000 rows live at 1x. Times are p95 across 32 frames, with draw counts from the last frame.

| Rows | Paint | GPU preparation | GPU draw | Scroll through readback | Draw calls |
| --- | ---: | ---: | ---: | ---: | ---: |
| Flat | 0.017 ms | 0.075 ms | 0.004 ms | 1.12 ms | 1 |
| P1 styles | 0.061 ms | 0.093 ms | 0.070 ms | 2.44 ms | 80 |
| P2 shadowed cards | 0.063 ms | 0.140 ms | 0.467 ms | 2.96 ms | 102 |

Draw counts matched [P3](#css-p3-reference-run). Style/layout p95 was 0.0474 ms versus 0.027 ms in P3. Update paint measured 0.0025 ms versus 0.0013 ms. The runs used the same reference machine at different times, so the difference cannot be attributed to any single feature. At 1.5x both cold and warm editor color edits visited 1,000 nodes, restyled 999, shaped zero paragraphs and performed zero layouts. Each presented one editor frame and zero preview frames. Idle submissions remained zero.

The separate [P4 probes](../tests/css_layout.rs) exercise active styles. Moving focus twice in a mounted five-element tree with `:focus-within` restyled five elements per move without relayout. Run this test alone because the development counters are process-wide. The CPU grid test uses a retained keyed list, one implicit column, alternating 18 and 22 px tracks and 64 successive resizes from 321 to 384 CSS px wide after the initial layout at 320 px. These are arithmetic means in release mode on the same machine. The CPU probe uses logical pixels without a GPU target, raster scale or readback.

| Implicit rows | First run per resize | Final run per resize |
| ---: | ---: | ---: |
| 16 | 42.6 us | 58.4 us |
| 128 | 312.7 us | 301.4 us |
| 512 | 1,767.2 us | 1,291.8 us |

```sh
cargo test --locked -p silvan --all-features --test css_layout p4_root_and_focus_within_follow_elements_across_fragments -- --exact --nocapture
cargo test --locked --release -p silvan --no-default-features --features macros --test css_layout p4_grid_resize_profile -- --ignored --exact --nocapture
python benchmarks/run.py --backend dx12 --reference --output benchmarks/results/css-p4-windows-dx12.json
```

## Recorded results

| Reference workload | Observed | Budget |
| --- | ---: | ---: |
| Static first paint through readback | 394 ms | 1,000 ms |
| Virtual list, maximum live nodes | 52 | 52 |
| Virtual list, scroll through readback, p95 | 1.06 ms | 16.7 ms |
| 10,000 glyphs at 8×, warm GPU p95, raster / Slug | 0.083 / 4.77 ms | 8 ms each |
| Idle submissions across two windows | 0 | 0 |

The [repeat run](results/windows-dx12.json) passed all checks and recorded 98 measurements. An [earlier run](results/windows-dx12-initial.json) took 1,087 ms to first paint against the same 1,000 ms ceiling. Startup varied between launches. The repeat measured 383 ms inside device creation, pipeline initialization and first scene preparation. See the [release guide](../docs/release.md) for the native backend and source-package checks.

### v0.3.0 candidate repeat

Three sequential DX12 desktop runs on the reference machine passed the reference and structural budgets at revision `5a40aae`. First offscreen readback was 650.32 / 496.23 / 569.79 ms. Warm 4× Slug preparation was 1.300 / 1.028 / 1.276 ms p95. Each native probe observed zero idle submissions. The complete records include all launch conditions and the separate editor measurements. [Candidate results](results/v0.3-release-dx12.json) · [Release gates](../docs/roadmap-v0.3.0.md#dx12-performance)

### v0.2.0 milestone 3 rendering checks

On 10 December 2026 the [vector and box fixtures](../tests/vector_boxes.rs) passed on Windows with a Ryzen 5 5600X and GeForce RTX 4060 using both Vulkan and DX12. A fresh renderer uploaded six host-encoded SVG layers for the 40-pixel marker. The 80-pixel marker hit the cache for all six layers. Re-preparing and reading the scene at 1× and 2× kept the upload count at six. Both backends passed the gradient, rounded border, image, opacity and transformed control probes at both scales.

### v0.2.0 milestone 4 window checks

On 10 December 2026 the Windows DX12 [editor and preview](../examples/README.md#editor-and-preview) passed both close orders on the GeForce RTX 4060 at 150% display scale. Each debug run started with cold device caches. After initial presentation settled, opening the editor’s modal produced zero additional preview frames. The shared external texture producer ran once on the original device and once on the replacement. Both surfaces presented on the replacement device, and the surviving window accepted input after its peer closed. The [Windows UI Automation check](../tests/window_uia.ps1) edited the draft through the native accessibility API, read the worker’s revision in the preview and changed its type size while the editor was modal.

On the same host, both close orders passed on Ubuntu with Vulkan on X11 under WSLg and on Wayland using an isolated Weston 14 headless compositor. The WSLg Wayland compositor itself intermittently disconnected during these checks. The Linux preference test used a private D-Bus session to check the initial dark preference and subsequent light, unspecified and dark notifications.

On the hosted macOS runner, both surfaces used Metal on the Apple Paravirtual device at 1× scale. The probe recorded one producer device and zero idle submissions. The editor and preview passed both close orders, including presentation after shared-device recreation. [Metal job for the four milestone commits](https://github.com/gantro/silvan/actions/runs/48668280186/job/149587157141)

### Automatic text rendering

The v0.3.0 qualification reuses the 10,000-glyph Inter workload on a Windows 11 machine with a Ryzen 5 5600X and a GeForce RTX 4060. One hundred rows share the same 5-logical-pixel shaped run. Each provider draws the rows at 0°, then at 15°, using scales 0.5×, 1×, 2×, 4× and 8× and returning through the same scales. Each forward pose includes one preparation and draw with empty device caches. A separate device retains caches through the round trip. Each step records its first frame and p95 across five warm frames. GPU times use render-pass timestamps. The JSON records also include CPU preparation, provider counts and milestone 1 resource counters. [DX12 record](results/v0.3-m4-windows-dx12.json) · [Vulkan record](results/v0.3-m4-windows-vulkan.json)

Coverage error is the mean absolute alpha difference in the union of ink pixels, on a 0–255 scale. The reference draws one row at four times the target resolution and area-averages each 4 × 4 block. At 0.25°, the smallest sampled tilt, Slug reduced error from 22.75 to 6.79 at 0.5× and from 29.26 to 10.04 at 2× on both backends. The angular sweep also covers 0.5°, 1°, 2°, 4°, 8°, 22.5° and 45°.

| Backend | Rotation | Zoom | Cold CPU prepare, Raster / Slug (ms) | Warm GPU p95, Raster / Slug (ms) | Coverage error, Raster / Slug | Auto on forward zoom |
| --- | ---: | ---: | ---: | ---: | ---: | --- |
| DX12 | 0° | 8× | 2.61 / 1.19 | 0.31 / 22.26 | 5.35 / 2.59 | Raster |
| DX12 | 15° | 4× | 1.85 / 1.29 | 0.11 / 7.24 | 40.69 / 9.35 | Slug |
| DX12 | 15° | 8× | 2.25 / 1.51 | 1.57 / 23.32 | 27.13 / 6.24 | Raster |
| Vulkan | 0° | 8× | 4.21 / 1.30 | 0.10 / 5.78 | 5.35 / 2.59 | Raster |
| Vulkan | 15° | 4× | 1.58 / 5.05 | 0.04 / 3.15 | 40.69 / 9.35 | Slug |
| Vulkan | 15° | 8× | 5.35 / 1.20 | 0.12 / 6.29 | 27.13 / 6.24 | Slug |

Auto keeps axis-aligned text on Raster. With both providers available, a fresh run tilted at least 0.25° from a pixel axis uses Slug from 2.5 to 20 physical pixels per em on DX12 and from 2.5 to 40 on Vulkan. Those ceilings are the largest forward steps that met the existing 8 ms warm GPU budget for rotated text on this machine. Once active, Slug holds through small changes in angle until alignment. After switching to Raster, re-entry requires at least 0.25° of tilt and a size at or below half the ceiling. On the DX12 reverse sweep, Auto stayed on Raster at 4× and returned to Slug at 2×. Each warm frame used the expected provider for all 10,000 glyphs and uploaded zero glyph bytes. Across the forward and reverse steps, the highest Auto warm GPU p95 was 6.17 ms on DX12 and 6.09 ms on Vulkan.

Metal and GL use Raster in Auto pending qualification. A single-provider build uses its available provider, and an outline too large for a raster mask can use Slug when compiled in. Embedded color bitmaps use their RGBA strike in either outline mode. The thresholds describe this workload on one GPU. Reproduce the comparisons with `python benchmarks/qualify_text.py --backend dx12 --output target/text-dx12.json` or select `vulkan`.

### Virtualized table memory

The field note index keeps a sort order and reverse index for all 100,000 record keys. Each mounted row has three explicit grid tracks and a measured review cell. The release probe counts requested live Rust heap bytes above a baseline taken after app configuration and font loading. It samples after each of 64 scrolls and display-list constructions, with four sorts and jumps to the selected record. The 530 × 420 logical-pixel viewport fits fourteen 28-pixel data rows below the header. A partly visible row and two overscan rows on either side bring the bound to nineteen.

| Metric | Three fresh Windows processes |
| --- | ---: |
| Model and unmounted view | 3,030,025 bytes each |
| Maximum mounted data rows | 19 each |
| Maximum live DOM nodes, including the header and structural fragments | 146 each |
| Maximum sampled retained heap, including the model | 4,645,304 / 4,645,304 / 4,674,904 bytes |

These samples cover CPU-side retained state at 1×. Temporary sort scratch space and GPU resources fall outside the measurement. The single-column list has its own 52-node and 2 MiB budgets. Reproduce the table measurement with `cargo run --release --locked -p silvan --features headless --example release_bench -- --table-memory`. [Machine and run records](results/v0.3-m5-windows-table.json) · [Probe](suite/table.rs)
