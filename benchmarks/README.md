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
| [Wind farm dashboard](#dashboard-replay) | Replay two pointer drags through a mounted dashboard with a retained chart, 32 turbine markers, changing text, a WGPU flow field and a WGPU compass. |
| Idle and multi-window | Two native windows share a device and external texture. After initial mapping settles, one invalidation must update only its target. The probe counts submissions during 350 ms of idle time and samples live Rust heap and backend-reported GPU allocation bytes. |

GPU duration comes from WGPU timestamp queries spanning the scene's render passes and excludes the copy to the CPU. Synchronous frames include queue submission, GPU completion and readback. The first frame at a new size also allocates a target and readback buffer. Subsequent frames at that size reuse them. Offscreen scale is 1× except for the text sweep. A cold resource cache is per renderer. Driver and OS caches retain their ordinary process-to-process behavior. The reported p95 is the nearest-rank percentile within each workload. Five warm text samples give a conservative maximum and do not establish a precise tail distribution.

## Dashboard replay

Run the [dashboard](../examples/README.md#wind-farm-dashboard) directly for tab-separated metrics, or use the release runner above for machine metadata, validation and a JSON report. The release runner builds the dashboard with the default features plus `headless,devtools`. The second command below omits Winit and AccessKit for a separate headless configuration.

```sh
cargo run --locked --release -p silvan --features headless,devtools --example dashboard -- --bench
cargo run --locked --release -p silvan --no-default-features --features canvas,macros,raster-text,headless,devtools --example dashboard -- --bench
```

The [replay](../examples/dashboard/bench.rs) uses the same compiled template, font, CSS, signals, hit testing and render passes as the native example. It renders at 1160 × 764, scale 1×. The cold sample starts after mounting, before display-list creation and device setup. It ends at first readback. One complete replay populates the caches. The probe restores the initial selection and runs the same gestures on the same renderer.

The timeline drag visits 32 quarter-hour samples, 45 minutes apart, starting at 00:15. The second drag visits all 32 turbines at the last selected time. Each contributes one pointer down and 31 captured moves. The probe checks the selection and capture after every input and releases capture after each gesture. The two releases are outside the 64 frame timings. Aggregate CPU work counters include the releases.

| Metric | Measurement |
| --- | --- |
| `input_p95_ms` | Pointer dispatch, effect flush, retained style and layout update, control and accessibility state |
| `paint_p95_ms`, `prepare_p95_ms` | Display-list construction and WGPU preparation, measured separately |
| `encode_p95_ms` | CPU encoding of instance transfers, embedded passes and UI |
| `composite_gpu_p95_ms`, `draw_calls` | Timestamped UI passes on supported adapters and the last frame's Silvan draws. Both exclude the application passes. |
| `readback_frame_p95_ms` | From pointer dispatch through both application and UI GPU work to an RGBA buffer in CPU memory. Native presentation and display refresh are outside this interval. |
| `warm_surface_passes` | 32 flow field updates plus 64 compass updates. Selecting a different turbine reuses the field. |
| `warm_glyph_and_path_bytes`, `warm_instance_allocations` | Additional glyph and path payload bytes and vertex buffer allocations. The latter requires `devtools`. Instance data and application uniforms still change. |

The portable checks require 64 measured frames, 96 producer passes, zero warm restyles, zero new warm instance buffers and zero warm glyph or path uploads. The dashboard may send at most 702,218 instance bytes (one quarter of the original replay) in at most 64 host writes. The DX12 reference run also checks the existing 16.7 ms synchronous frame target for this workload.

### Original dashboard results

The [full Windows 11 DX12 reference run](results/dashboard-windows-dx12.json) and the [final offscreen repeat](results/dashboard-offscreen-windows-dx12.json) on a Ryzen 5 5600X and RTX 4060 passed every applicable budget. First render through readback took 510 and 711 ms on fresh devices. The 64 warm frames measured **3.20 and 3.16 ms p95** from pointer input through readback. These measurements exclude display refresh and compositor latency.

| Warm phase | Full suite p95 (ms) | Offscreen repeat p95 (ms) |
| --- | ---: | ---: |
| Dispatch, effects, layout and accessibility | 0.689 | 0.687 |
| Display-list construction | 0.109 | 0.096 |
| WGPU preparation | 0.122 | 0.102 |
| CPU command encoding | 0.042 | 0.038 |
| GPU composition | 0.848 | 0.857 |

The phases have independent percentiles. The total also includes application GPU work, queue submission, waiting and pixel copies. Of 128 possible surface refreshes, the dashboard needed 96. The map background stayed resident during the entire turbine drag. Silvan issued 55 draws on the last frame. The replay uploaded 2,808,872 bytes of instance data, allocated zero new instance buffers and uploaded zero glyph or path bytes. In the separate 1.5× two-window test, idle submissions remained zero.

## Optimization results

The [paired DX12 measurements](results/optimization-windows-dx12.json) compare the [existing release workloads](suite/main.rs) at `85e669dc14af` with the optimized build on the same Windows 11 Ryzen 5 5600X and RTX 4060 machine. Both used release builds with default features plus `headless`. The dashboard is new and has no baseline. The recorded build predates the additional compile-time `Sync` bound on surface callbacks.

Each column is the median of six per-process p95 values in milliseconds. The first three pairs launched the baseline first. The other three pairs reversed that order. Each launch started with fresh renderer caches at 1× scale except for the text zoom sweep. OS and driver caches persisted. Negative changes indicate less time. Percentages use unrounded values.

| Workload | Before (ms) | After (ms) | Change |
| --- | ---: | ---: | ---: |
| Flat list, CPU scroll | 0.512 | 0.424 | −17.1% |
| P1 styled list, CPU scroll | 0.962 | 0.655 | −31.9% |
| P2 shadowed cards, CPU scroll | 0.864 | 0.573 | −33.6% |
| Flat list, scroll through readback | 1.143 | 1.159 | +1.4% |
| P1 styled list, scroll through readback | 2.810 | 2.032 | −27.7% |
| P2 shadowed cards, scroll through readback | 3.171 | 2.816 | −11.2% |
| P2 shadowed cards, paint | 0.061 | 0.066 | +8.8% |
| Dynamic canvas, construction and preparation | 1.252 | 1.031 | −17.7% |
| Dynamic canvas, frame through readback | 6.191 | 6.457 | +4.3% |
| Raster text, warm preparation at 1× | 1.113 | 0.788 | −29.2% |
| Slug text, warm preparation at 1× | 0.959 | 0.734 | −23.5% |
| Slug text, warm encoding at 4× | 0.701 | 0.415 | −40.7% |

CPU scroll time fell in all six pairs for every list. The flat list retained 560,905 bytes, down from 566,953, with the same 52 live nodes. End-to-end results varied more. Flat-list readback ranged from 0.99–1.49 ms before and 0.80–1.37 ms after. The dynamic canvas p95 is the slowest of just 16 frames per launch. Its readback ranges overlapped at 5.45–7.07 ms before and 6.10–7.82 ms after. The data do not isolate a cause for either increase.

### Retained resources and tradeoffs

- The layout tree reuses computed styles for text and canvas changes while the DOM structure, attributes, stylesheets, viewport and interaction state are stable. Paragraph projection, measurement and transitions still run as needed. Custom elements, native selects and font-dependent `ch` lengths keep the full update path. Fragment ranges accelerate bounds, picking and accessibility queries while preserving interleaved inline boxes.
- A prepared scene reuses its instance buffer across frames. Capacity grows to a power of two within the device limit. A buffer larger than both 4 KiB and four times the next payload is replaced. Each renderer also keeps up to 2 MiB of temporary CPU instance storage. The renderer skips redundant pipeline, binding, viewport and scissor changes without reordering draws.
- An offscreen renderer keeps the most recent target and readback buffer until the next size change or renderer drop. At 1160 × 764 this costs about 7 MiB for the two RGBA copies including row padding, before driver overhead. The dashboard's two application targets add about 1.8 MiB per device. This trades a higher idle memory footprint for fewer allocations on subsequent frames.

## GPU synchronization and incremental updates

The list, dynamic canvas and dashboard workloads share [readback instrumentation](suite/readback.rs). Each measures CPU p95 in milliseconds for instance comparison and transfer recording, command buffer completion, queue submission, map request, blocking device poll, mapped range acquisition, RGBA packing and unmapping. Composition uses render-pass timestamps. Adapters with encoder timestamps also measure the texture-to-buffer copy. GPU times overlap CPU intervals. Percentiles are computed independently.

Instance comparison and transfer recording now take place during encoding. Earlier builds charged queue writes to preparation. Compare whole frames or the dedicated `instance_upload_p95_ms` metric across builds. The dynamic canvas timer starts after preparation. The lists and dashboard include preparation. The first list draw initializes a new instance buffer. The dashboard includes a separate unmeasured warm-up.

Each surface keeps the initialized prefix of its instance buffer on the CPU, including any unused tail until the buffer is replaced. The comparison is byte-exact at the granularity of an 88-byte instance. The renderer packs scattered ranges into 64 KiB staging chunks and records separate copies into the original offsets. Single contiguous runs use queue writes. A replacement buffer or device needs the full payload on its first draw. If several scene updates precede one draw, only the last scene is compared with the last encoded data. Draw order, resource bindings and redraws of external surfaces remain independent of those byte comparisons.

### Dashboard timing

The [paired dashboard runs](results/dashboard-profile-windows.json) used Windows 11, a Ryzen 5 5600X and a GeForce RTX 4060. Both builds included timing instrumentation. The baseline otherwise used `ddc3f5f835b0`. Six pairs of release processes per backend alternated which build launched first. Each process used the same 1× warm-up and 64-frame replay described above. The values below are medians of the six per-process p95s in milliseconds.

| Phase | DX12 before | DX12 after | Vulkan before | Vulkan after |
| --- | ---: | ---: | ---: | ---: |
| Input through layout | 0.698 | 0.566 | 0.687 | 0.545 |
| Scene preparation | 0.121 | 0.074 | 0.090 | 0.070 |
| Command encoding | 0.042 | 0.082 | 0.026 | 0.042 |
| Instance transfer work within preparation or encoding | 0.041 | 0.010 | 0.013 | 0.010 |
| Finish command buffer | 0.422 | 0.356 | 0.223 | 0.206 |
| Queue submission | 0.092 | 0.092 | 0.056 | 0.053 |
| Blocking device poll | 1.808 | 1.664 | 1.894 | 1.908 |
| GPU texture copy | 0.354 | 0.383 | 0.274 | 0.274 |
| CPU allocation and row packing | 0.542 | 0.542 | 0.532 | 0.543 |
| **Input through readback** | **3.547** | **3.479** | **3.479** | **3.343** |

Input time fell about 19% on DX12 and 21% on Vulkan. Median end-to-end time fell about 2% and 4% respectively, with overlapping run ranges. The largest measured CPU interval was the blocking poll. Each map request and post-poll acquisition took under 0.002 ms at the reported median p95, though callbacks may run inside the poll. Command encoding includes the new instance comparisons and scattered copies. The [DX12 desktop report](results/sync-windows-dx12.json) and [Vulkan offscreen report](results/sync-windows-vulkan.json) also include the three lists and fully changing canvas.

### Upload volume and restyles

The [Windows DX12 release suite](results/sync-windows-dx12.json) recorded 199 metrics and 12 editor samples on a Ryzen 5 5600X and RTX 4060. All reference budgets passed. The following totals cover each workload's measured frames at 1×. Payload counts the instance bytes in the prepared scenes. Sent counts the bytes actually transferred.

| Workload | Frames | Payload (bytes) | Sent (bytes) | Reduction | Changed ranges | Host writes |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Dashboard | 64 | 2,808,872 | 236,456 | 91.6% | 543 | 64 |
| Flat list | 32 | 281,600 | 69,520 | 75.3% | 621 | 32 |
| P1 styled list | 32 | 450,560 | 129,360 | 71.3% | 1,241 | 32 |
| P2 shadowed cards | 32 | 512,512 | 76,736 | 85.0% | 621 | 32 |
| Dynamic canvas | 16 | 45,056 | 45,056 | 0% | 16 | 16 |

All 32 paths in the dynamic canvas change each frame. The dashboard retained 55 draws and 96 producer passes, with zero new glyph or path bytes. Its gestures went from 528 restyles to zero because the affected selectors did not change their match. The changing text still caused 399 paragraph shapes and 64 layout passes.

At 1.5×, both color edits in the 1,000-node editor visited and restyled only the paragraph and its text. Each transferred 4,136 instance bytes, shaped zero paragraphs and ran zero layouts. The [previous run](results/dashboard-windows-dx12.json) restyled 999 nodes and sent 8,976 bytes per edit. The grapheme edit restyled one node. The viewport resize and stylesheet replacement still restyled 999 nodes each. All edits left the preview idle. The [invalidation rules](../docs/css-support.md#retained-style-updates) describe the full-update fallbacks.

## Long notes

The [CPU editor probe](editor/long_notes.rs) measures how much work a single input triggers in a focused textarea. It runs with `--editor-only` and the full desktop suite. To run it independently without a window or GPU, use

```sh
python benchmarks/run.py --long-notes-only --output target/long-notes.json
```

Add `--reference` on the reference CPU to enforce the [timing budgets](budgets.json). Every machine checks the maximum paragraph counts over the measured inputs. Each edit may shape and reflow at most one paragraph. Caret movement must do neither. `Counter::ParagraphsReflowed` counts calls to `ShapedParagraph::layout`, separately from Taffy box layout.

Each workload runs in three fresh release processes using `macros,devtools,accessibility` with default features disabled. For each size, the probe joins copies of `Field note.` with LF and focuses the end of the note. It uses bundled Inter Variable at 19 px, Raster mode, the control stylesheet, a 372 × 110 CSS px textarea, a 420 × 320 viewport and scale 1×. Edits alternate committing `x` and Backspace. Navigation alternates Left and Right. Two warm-up pairs precede 32 measured pairs. The probe checks the byte length and caret offset after each input. It reports the 61st sorted time of 64 for `InputView::handle`. This excludes rendering, presentation and accessibility tree export.

### v0.4.0 milestone 3 results

[Windows 11 release results](results/v0.4-m3-windows-editor.json) on the Ryzen 5 5600X. The baseline uses `3cec69c0628c` with the same workload and reflow instrumentation. Times are medians of three process p95s in milliseconds.

| Hard lines | Edit before | Edit after | Caret before | Caret after |
| ---: | ---: | ---: | ---: | ---: |
| 1 | 0.0424 | 0.0661 | 0.0064 | 0.0044 |
| 100 | 1.8939 | 0.2472 | 0.2167 | 0.0149 |
| 1,000 | 17.3666 | 1.5080 | 1.9008 | 0.1736 |

For 1,000 lines the maximum shapes and reflows per edit both fell from 1,000 to one. A caret move went from 1,000 reflows to zero, with zero shaping in both builds. The reference checks require an edit p95 of at most 8 ms and a caret p95 below the [original 2.8128 ms measurement](results/v0.4-roadmap-windows-editor.json).

The one-line editing result varied across runs. Six additional pairs alternated which build ran first. Median one-line edit p95 was 48.7 µs before and 45.5 µs after, with three wins for each build. The paired 1,000-line medians fell from 17.367 to 1.081 ms for editing and from 1.915 to 0.151 ms for navigation. The report retains the individual trials. These measurements cover edits near the end of many short paragraphs. A change inside a single very long paragraph still reshapes that paragraph.

### v0.4.0-rc.1 verification

The [rc.1 reference run](results/v0.4-rc1-windows-dx12.json) used Windows 11, Rust 1.100.1, a Ryzen 5 5600X and RTX 4060. The CPU-only long-note workload ran at 1×. At 1,000 lines the median process p95 was 1.3711 ms per edit and 0.1622 ms per caret move. A measured edit shaped and reflowed at most one paragraph. Caret motion did neither.

At 1.5× on DX12, changing one editor color restyled two nodes, triggered zero layout passes and shaped zero paragraphs. The preview stayed idle. The dashboard measured 3.0948 ms p95 through readback across 64 warm frames, with 236,456 instance bytes uploaded. The two-window probe observed zero idle submissions. The recorded run followed a passing run that overlapped other builds. We repeated the suite with the build queue idle to isolate timings.

### v0.4.0 release results

The [full reference report](results/v0.4.0-windows-dx12.json) covers [commit `5cc2832dcd7a`](https://github.com/gantro/silvan/commit/5cc2832dcd7a633508e5f8636a275dee005538f9) on Windows 11 build 26300, Ryzen 5 5600X, GeForce RTX 4060, driver 32.0.16.1088 and Rust 1.100.1. The optimized DX12 suite passed the [reference budgets](budgets.json) with 199 metrics and 12 editor samples. The native windows ran at 1.5×. The dashboard and CPU long-note probes used 1×.

| Workload | Result |
| --- | --- |
| 1,000-line note, median p95 across three warm processes | 1.1485 ms per edit and 0.1453 ms per caret move |
| 1,000-node editor, warm color change | Two nodes restyled, zero layout passes, zero preview frames |
| Dashboard, 64 warm frames | 3.5451 ms p95 through readback, 236,456 instance bytes uploaded and zero restyles |
| Two native surfaces | One producer device and zero submissions during the 350 ms idle interval |

The [GitHub release](https://github.com/gantro/silvan/releases/tag/v0.4.0) includes this report as `silvan-0.4.0-windows-dx12.json` and its digest in `SHA256SUMS`.

## Retained editor edits

Run the four native edit workloads and the CPU long-note probe from a desktop session. The full desktop benchmark also includes them. Each native workload starts a fresh process with the production two-window host, a 1,000-node editor, a retained preview, the editor example's Latin/Hebrew passage and both bundled faces. Only the editor watches the temporary stylesheet. The benchmark enables `devtools` work counters for this executable. [Probe](editor/main.rs)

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

The historical v0.3 milestone 1 runs on the Ryzen 5 5600X / RTX 4060 at 1.5× under Windows DX12 and Vulkan recorded 1,000 visits, 999 computed styles, one transparent fragment and one new GPU instance buffer for each edit. The first grapheme commit uploaded 2,140 raster bytes and the first resize uploaded 5,101. Both warm repeats reused those glyphs. See [current edit counts](#upload-volume-and-restyles), [original DX12 records](results/v0.3-m1-windows-dx12.json) and [original Vulkan records](results/v0.3-m1-windows-vulkan.json).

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

## Automatic grid column limits

On 12 December 2026 we compared Silvan at `519f893` with a build using Taffy 0.15.1’s native 10,000-column limit. The 499–500 px gallery gained 0.6 µs per resize. With denser tracks, both `auto-fit` and `auto-fill` took longer in every pair once the grid exceeded 1,024 columns. Silvan retains the lower limit. The [release plan](../docs/roadmap-v0.4.0.md#6-v040-rc1) tracks fractional sizing at the cap.

Each cell gives the median process p50 / p95 in **microseconds per resize**. The [process results](results/v0.4-grid-limits-windows.json) include card widths and timings in nanoseconds.

| Panel widths (CSS px) | Minimum / gap (px) | Mode | Silvan 1,024 | Taffy 10,000 |
| --- | --- | --- | ---: | ---: |
| 499–500 | 160 / 10 | `auto-fit` | 11.50 / 14.75 | 10.90 / 14.00 |
| 499–500 | 160 / 10 | `auto-fill` | 11.50 / 17.10 | 10.90 / 12.10 |
| 3,839–3,840 | 160 / 10 | `auto-fit` | 12.40 / 16.80 | 11.90 / 13.75 |
| 3,839–3,840 | 160 / 10 | `auto-fill` | 12.40 / 23.80 | 11.80 / 12.40 |
| 1,023–1,024 | 1 / 0 | `auto-fit` | 80.95 / 111.55 | 79.20 / 100.15 |
| 1,023–1,024 | 1 / 0 | `auto-fill` | 44.85 / 73.60 | 43.80 / 63.70 |
| 3,839–3,840 | 1 / 0 | `auto-fit` | 61.70 / 94.60 | 251.70 / 339.65 |
| 3,839–3,840 | 1 / 0 | `auto-fill` | 50.85 / 78.65 | 134.75 / 216.80 |
| 3,839–3,840 | 0.25 / 0 | `auto-fit` | 57.20 / 82.95 | 621.05 / 750.00 |
| 3,839–3,840 | 0.25 / 0 | `auto-fill` | 48.95 / 78.00 | 571.60 / 688.55 |

The [probe](../tests/css_layout.rs) measured `LayoutTree::update` on Windows 11, Ryzen 5 5600X, Rust 1.100.1, release profile. It uses logical pixels on the CPU, with no GPU or raster scale. It keeps three children, a compiled sheet and a 120 px panel height, alternating widths by 1 px. Each case warms up for 32 updates and measures the next 200. The `auto-fit` cards remained 1,280 px wide at 3,840 px with both dense patterns. The 0.25 px `auto-fill` case reached 10,000 tracks in the Taffy build, measured from a 0.384 px card.

To repeat the comparison, use two isolated builds. In the second, set [`MAX_GRID_TRACKS`](../crates/silvan-schema/src/css.rs) to `10_000` and remove the [engine’s](../crates/silvan-core/src/layout/engine.rs) `bound_auto_columns` override and its stored style. Call `compute_grid_layout` directly for grids. Build both before collecting times. Run 16 pairs of fresh processes, alternating launch order in each batch of eight pairs and reversing the starting order for the second batch.

```sh
cargo test --locked --release -p silvan --no-default-features --features macros --test css_layout automatic_grid_resize_profile -- --ignored --exact --nocapture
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
