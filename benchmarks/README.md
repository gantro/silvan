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
| 100,000-item fixed-height list | 360 × 400 viewport, 20-pixel rows, two overscan rows on each side. Mixes single-row scrolls and 6,000-row jumps over 64 input updates. Counts all live nodes and live Rust heap growth after loading the font. A separate 32-frame sequence measures synchronous scroll-to-readback latency. |
| Dynamic canvas | Sixteen frames each generate and encode 32 changing Bézier paths at 256 × 128. Records CPU construction and GPU preparation together, draw calls, nontransparent pixels, GPU duration and total synchronous frame time. |
| Idle and multi-window | Two native windows share a device and external texture. After initial mapping settles, one invalidation must update only its target. The probe counts submissions during 350 ms of idle time and samples live Rust heap and backend-reported GPU allocation bytes. |

GPU duration comes from WGPU timestamp queries spanning the scene's render passes and excludes the copy to the CPU. The synchronous frame measurements include target creation, queue submission, GPU completion and readback. Offscreen scale is 1× except for the text sweep. A cold resource cache is per renderer. Driver and OS caches retain their ordinary process-to-process behavior. The reported p95 is the nearest-rank percentile within each workload. Five warm text samples give a conservative maximum and do not establish a precise tail distribution.

## Cache and latency budgets

Cold calibration on the reference desktop measured 595 ms to first readback, 0.30 ms to mount the static document, and 0.55 ms p95 for CPU scroll updates. Those measurements informed a 1,000 ms startup ceiling. The scroll and dynamic canvas synchronous frame ceilings are 16.7 ms. Each provider has an 8 ms warm GPU ceiling across the zoom range. These values apply to the workloads and machine above.

Silvan retains at most four raster atlas pages totaling 4 MiB and 512 Slug geometries totaling 8 MiB per device. Prepared scenes can hold evicted bindings until their last draw. The CPU font outline LRU contains at most 1,024 glyphs per face. The gradient cache holds up to 64 stop textures, and simultaneous offscreen layer attachments have a 256 MiB budget. Mounted style/layout/paragraph data follow DOM lifetime. The virtual-list workload has ceilings of 52 live nodes and 2 MiB of additional live Rust allocations. Counters distinguish texture payload uploaded, live cache bytes, hits and evictions. The text test forces both providers to evict and reuses the previously prepared bindings to check pixel correctness.

## Recorded results

| Reference workload | Observed | Budget |
| --- | ---: | ---: |
| Static first paint through readback | 394 ms | 1,000 ms |
| Virtual list, maximum live nodes | 52 | 52 |
| Virtual list, scroll through readback, p95 | 1.06 ms | 16.7 ms |
| 10,000 glyphs at 8×, warm GPU p95, raster / Slug | 0.083 / 4.77 ms | 8 ms each |
| Idle submissions across two windows | 0 | 0 |

The [repeat run](results/windows-dx12.json) passed all checks and recorded 98 measurements. An [earlier run](results/windows-dx12-initial.json) took 1,087 ms to first paint against the same 1,000 ms ceiling. Startup varied between launches. The repeat measured 383 ms inside device creation, pipeline initialization and first scene preparation. See the [release guide](../docs/release.md) for the native backend and source-package checks.

### v0.2.0 milestone 3 rendering checks

On 10 December 2026 the [vector and box fixtures](../tests/vector_boxes.rs) passed on Windows with a Ryzen 5 5600X and GeForce RTX 4060 using both Vulkan and DX12. A fresh renderer uploaded six host-encoded SVG layers for the 40-pixel marker. The 80-pixel marker hit the cache for all six layers. Re-preparing and reading the scene at 1× and 2× kept the upload count at six. Both backends passed the gradient, rounded border, image, opacity and transformed control probes at both scales.

### v0.2.0 milestone 4 window checks

On 10 December 2026 the Windows DX12 [editor and preview](../examples/README.md#editor-and-preview) passed both close orders on the GeForce RTX 4060 at 150% display scale. Each debug run started with cold device caches. After initial presentation settled, opening the editor’s modal produced zero additional preview frames. The shared external texture producer ran once on the original device and once on the replacement. Both surfaces presented on the replacement device, and the surviving window accepted input after its peer closed. The [Windows UI Automation check](../tests/window_uia.ps1) edited the draft through the native accessibility API, read the worker’s revision in the preview and changed its type size while the editor was modal.

On the same host, both close orders passed on Ubuntu with Vulkan on X11 under WSLg and on Wayland using an isolated Weston 14 headless compositor. The WSLg Wayland compositor itself intermittently disconnected during these checks. The Linux preference test used a private D-Bus session to check the initial dark preference and subsequent light, unspecified and dark notifications.

On the hosted macOS runner, both surfaces used Metal on the Apple Paravirtual device at 1× scale. The probe recorded one producer device and zero idle submissions. The editor and preview passed both close orders, including presentation after shared-device recreation. [Metal job for the four milestone commits](https://github.com/gantro/silvan/actions/runs/48668280186/job/149587157141)
