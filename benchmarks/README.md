# Measuring Silvan performance

The benchmark suite measures input latency, layout, rendering, memory and idle behavior. Compare the same workload, driver, scale and cache state. A measurement through CPU readback includes a wait for the GPU, so it cannot predict the time to present a normal desktop frame.

## Run a workload

Use Python and Cargo from the workspace root. Choose a backend supported by the machine (`dx12`, `metal`, `vulkan` or `gl`). Omit native windows with `--offscreen-only`. The CPU-only editor workload runs without a graphics adapter.

```sh
python benchmarks/run.py --backend dx12 --output target/desktop.json
python benchmarks/run.py --backend vulkan --offscreen-only --output target/offscreen.json
python benchmarks/run.py --long-notes-only --output target/notes.json
```

The runner records the machine and measurements as JSON. It checks structural and memory limits on all machines. Use `--reference` only on a matching reference system to apply the [timing and size thresholds](budgets.json). Driver and OS caches can stay warm between launches.

## Dashboard replay

Run the [dashboard](../examples/README.md#wind-farm-dashboard) directly for tab-separated metrics. The second command disables the desktop host and accessibility adapter.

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

## Long notes

The [CPU workload](editor/long_notes.rs) measures `InputView::handle` with a focused textarea containing 1, 100 or 1,000 lines. Edits alternate between typing and Backspace. Navigation alternates Left and Right. The probe warms each case, measures 64 inputs per process and reports the median p95 across three processes. It excludes rendering, presentation and accessibility tree export.

Look at the maximum number of paragraphs shaped and reflowed as well as the timing. A single-line edit should touch only its paragraph. Moving the caret in this workload should reuse the layout.

## Gantt drag

Run the [drag profile](../tests/gantt.rs) alone because the work counters are process-wide. The debug profile matches the default example command.

```sh
cargo test --locked -p silvan --features devtools --test gantt drag_profile -- --ignored --nocapture
```

The probe mounts one task at 940 × 556 logical pixels and warms the view with a press and two moves. It then moves the pointer 120 px right and back in 1 px steps. Each sample includes input dispatch and building the display list. The assertion covers style work across 24 date changes. GPU rendering and native presentation are outside the measurement.

On 13 December 2026, the Windows 11 build 26300 machine with a Ryzen 5 5600X and Rust 1.100.1 ran this CPU workload at 1× with the continuous bar preview. With the original custom-element style handling, 240 moves restyled 18,240 nodes and took 6.29 ms per move at the median. Checking measurement revisions separately reduced those figures to 24 nodes and 2.62 ms. Both runs made 24 layout passes. These local timings are diagnostic. Only the work count is checked.

### Sustained native input

The CPU probe cannot detect redraw starvation. For the native check on the same machine, a temporary Windows harness sent 480 mouse positions to its own Gantt window at 2 ms intervals, independently of presentation. The debug build used Vulkan on a GeForce RTX 4060 at 1.5×, 1410 × 834 physical pixels, with the first frame and press already presented. The harness kept the system cursor stationary and suppressed the resulting artificial window-leave messages in both runs.

| Delivery during the 960 ms sweep | Presentations during capture, including the press | Release to final presentation |
|---|---:|---:|
| Every position, with a no-op capture listener | 1 | About 990 ms |
| Latest position before redraw | 63 | About 32 ms |

Both runs moved the seven-day task by 32 days. The [scheduler test](../crates/silvan-winit/src/scheduler.rs) checks that a pending redraw uses the latest position. The [Gantt tests](../tests/gantt.rs) cover capture, listeners, cancellation and snapping. For manual verification, drag back and forth without pausing. Check that the bar follows the mouse through the sweep and stops on a whole day at release.

The [two-window probe](desktop_probe.rs) also queues a burst of 480 positions on the first window after both windows settle. On the same Vulkan setup only that window presented again. The probe recorded zero idle submissions.

## Reading the results

- **Cold and warm frames.** The first frame includes device creation, pipeline setup and resource uploads. Repeating a frame reuses renderer caches. A target resize may require new output and readback buffers.
- **GPU timing.** Render-pass timestamps exclude the copy to CPU memory. Compare the wait and copy metrics with the [transfer guide](../docs/canvas.md#measuring-transfers-and-readback). Add the cost of your own passes when interpreting compositing time.
- **Text.** The glyph workload draws 10,000 glyphs with raster and outline providers at 0.5× to 8×. It uses the same shaped text for both providers. With five warm samples the nearest-rank p95 is the maximum.
- **Virtualization.** The 100,000-item list uses a 360 × 400 viewport, 20-pixel rows and two overscan rows on either side. Compare live nodes and memory during small scrolls and jumps. See [virtual lists and tables](../docs/collections.md).

## Silvan 0.4.0 on Windows

The [full reference report](results/v0.4.0-windows-dx12.json) was recorded on Windows 11 build 26300, Ryzen 5 5600X, GeForce RTX 4060, driver 32.0.16.1088 and Rust 1.100.1. The suite used an optimized DX12 build. The native windows ran at 1.5×. The dashboard and CPU long-note probes used 1×.

| Workload | Result |
| --- | --- |
| 1,000-line note, median p95 across three warm processes | 1.1485 ms per edit and 0.1453 ms per caret move |
| 1,000-node editor, warm color change | Two nodes restyled, zero layout passes, zero preview frames |
| Dashboard, 64 warm frames | 3.5451 ms p95 through readback, 236,456 instance bytes uploaded and zero restyles |
| Two native surfaces | One producer device and zero submissions during the 350 ms idle interval |
