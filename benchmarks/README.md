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

## Silvan 0.6.0 candidate

The [Windows DX12 reference replay](results/v0.6.0-windows-dx12.json) uses the same [release budgets](budgets.json) as 0.5.0. Run `python benchmarks/run.py --reference --backend dx12 --output target/reference.json` on the reference host. See the [candidate notes](../docs/release-0.6.0.md) for the separate workbench and platform checks.

## Silvan 0.5.0 optimization checks

On 15 December 2026 the [reference run](results/v0.5.0-windows-dx12.json)
for `9de28b4885e5+0c82b6f4c60e9f28` passed the existing budgets on Windows 11
build 26300, Ryzen 5 5600X, GeForce RTX 4060, driver 32.0.16.1088 and DX12.
Release builds started fresh processes with OS and driver caches left in place.
The 100,000-row list stayed at 52 nodes and under 2 MiB. The original canvas
used 32 draws. The dashboard rendered 64 warm frames with 96 surface passes,
zero restyles, zero new instance buffers and zero glyph or path upload bytes.

For the additional scheduling trace, use a visible desktop with two displays.
Set `WGPU_BACKEND` to match the first argument.

```sh
cargo run --release --locked -p silvan-winit --features devtools --example desktop_probe -- dx12 --trace
```

The [trace](desktop/trace.rs) queues 20 steady movements, 20 bursts of 480
positions and 20 reverse movements. It moves one window to the other display
if available, recreates its renderer, checks the sibling stayed idle and
requires 350 ms without another presentation. Five runs started at 150% scale
and 60 Hz and moved to 100% at 59 Hz. Median event-to-submit p95 was 16.888 ms
for steady movement, 16.888 ms for bursts and 16.895 ms for reversal. The
clock starts on entry to the scheduler and stops just after queue submission.
Neither hardware input delivery nor physical display latency is included.

## Accessible controls

On 15 December 2026 the Windows 11 reference desktop (Ryzen 5 5600X,
GeForce RTX 4060, 1.5× scale) ran the [part inspector](../examples/README.md#part-inspector)
and a bounded February calendar prototype. Each dev build started a fresh
process with OS and driver caches left in place. Windows UI Automation and
the viewport smoke test ran with DX12. Both drawing and dragging settled
with no new frames for 300 ms after release.

After correcting the level conversion, Windows Narrator 10.0.26100.10075
announced Assembly at level 1, Base and Cap at level 2, their sibling positions
and the change from focused to selected on Space. Moving focus alone left the
drawing unchanged. The width editor announced 100 and then 105. Narrator
identified 29 February as a button without day-grid context. The graphical
picker remains deferred.

## Runtime window lifetime

Use the [editor replay](../examples/editor_preview/runtime.rs) on a visible desktop.
Each invocation starts a fresh process. Keep the windows unobscured.

```sh
cargo run --locked -p silvan --example editor_preview --features devtools,hot-reload -- --runtime-smoke child-first
cargo run --locked -p silvan --example editor_preview --features devtools,hot-reload -- --runtime-smoke owner-first
cargo run --locked -p silvan --example editor_preview --features devtools,hot-reload -- --runtime-smoke recovery-failure
```

The [15 December 2026 runs](results/v0.5.0-runtime-windows.json) used Windows 11,
Ryzen 5 5600X, GeForce RTX 4060, DX12 and 1.5× scale. Each order opened 100 drafts.
The idle peer submitted zero frames after settling, including during four extra
child refreshes. Every retirement restored two documents, two native windows,
two render targets, two accessibility adapters and two stylesheet subscriptions.
There were no outstanding captures or pickers. A stylesheet edit reached the
survivor after the last retirement. Closing the group released all tracked objects.

The counts cover live window resources. Surviving windows share the device,
font registry and contour texture. Device caches can retain up to 4 MiB of
raster pages and 8 MiB of Slug geometry. The replay leaves OS and driver caches
in place. It uses real file writes with scripted picker responses. The final
invocation fails a texture producer during device recreation and checks that
the group returns the error and retires its handles.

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

### Embedded surface resizing

On 13 December 2026 the [resize tests](../tests/canvas/surfaces.rs) ran on Windows 11 build 26300, Ryzen 5 5600X, GeForce RTX 4060, driver 32.0.16.1088 and Rust 1.100.1. Both DX12 and Vulkan passed. Run the following command once per backend with `WGPU_BACKEND` set to `dx12` or `vulkan`.

```sh
cargo test --locked -p silvan --no-default-features --features canvas,macros,headless --test canvas surfaces -- --nocapture
```

The first draw allocated a 40 × 32 target. Two captured splitter moves changed its width to 72 and 56 at 1×. A 2× draw reused the scene and allocated 112 × 64. A fresh renderer rebuilt the same target from the registry. All five readbacks contained exactly one red pixel per sampled row on blue, and the center mapped to (50, 20) in the 100 × 40 drawing. A separate 1.5× case reused the pixels of two transformed instances on an unchanged second frame.

The optimized DX12 dashboard replay above at 1× with automatic sizing recorded 64 warm frames, 96 producer passes, 236,456 instance bytes in 64 writes, zero warm restyles, zero new instance buffers and zero glyph or path upload bytes. The warm readback frame p95 was 3.74 ms.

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

### Captured drags at window boundaries

For the frame pacing change, the same 960 ms Gantt sweep ran with **all** Windows messages enabled, including repeated cursor-leave notifications caused by the stationary system cursor. Flushing on each crossing left just the press visible during the sweep. Keeping the last move and its boundary state together restored continuous updates. Both runs below committed the correct July 4–10 range. The interval statistics exclude the pause between the press and the first movement.

| Requested frames in flight | Presentations including press | Interval p50 / p95 (ms) | Release to final presentation (ms) |
| ---: | ---: | ---: | ---: |
| 1 | 59 | 17.14 / 19.83 | 16.99 |
| 2 | 59 | 16.61 / 19.89 | 17.09 |

These are local timings for synthetic input on a 60 Hz display. The window callback reports submission to the presentation queue. Physical pointer latency also depends on the mouse, compositor and display.

## Gantt wheel scrolling

Run the [Gantt wheel profile](../tests/gantt.rs) on its own. It mounts 40 tasks at 940 × 556 logical pixels with a 16 px classic scrollbar, warms the view with a 108 px scroll, then scrolls up 40 times and down 40 times over the timeline. Each sample includes logical input dispatch and building the display list at 1×. The test checks work counts and the final position.

```sh
cargo test --locked -p silvan --features devtools --test gantt wheel_profile -- --ignored --nocapture
```

The Windows 11 build 26300 machine with a Ryzen 5 5600X and Rust 1.100.1 produced these local debug results on 13 December 2026.

| Wheel step | CPU time before p50 / p95 (ms) | CPU time after p50 / p95 (ms) | Layout passes before → after | Nodes restyled before → after |
| --- | ---: | ---: | ---: | ---: |
| 36 px | 15.66 / 24.30 | 7.58 / 8.14 | 148 → 74 | 8,865 → 3,981 |
| 3 px | 6.95 / 16.25 | 3.62 / 7.00 | 16 → 8 | 972 → 444 |

The outer table reported about 0.000061 px of vertical overflow. An automatic second scrollbar reserved 16 px and triggered a second layout pass. The body now owns vertical scrolling. Row changes invalidate the affected branch, and partial-row moves reuse existing geometry when viewport bindings leave the DOM unchanged.

With automatic table scrollbars, the columns fit and the body gains 16 px of height. Repeating the same CPU profile on this machine gave 80 layout passes for 80 changes to the mounted row range at 36 px and 8 passes for 8 changes at 3 px. The table reuses its vertical gutter during scrolling. Median / p95 times were 7.92 / 9.27 ms and 3.68 / 7.98 ms respectively.

A separate temporary Windows harness used the 40-task example on a GeForce RTX 4060 at 1.5× and 60 Hz, with the first frame already presented. It sent wheel messages to its own window and suppressed cursor exits caused by the stationary physical cursor. A single notch moved 36 px over several frames. Next, 240 fractional wheel messages at 4 ms intervals moved the body another 720 px. Both backends ended at the expected offset and stopped presenting for at least 350 ms before the check ended.

| Backend | Presentations during the burst and settling | Callback interval p50 / p95 (ms) |
| --- | ---: | ---: |
| Vulkan | 63 | 16.28 / 23.18 |
| DX12 | 64 | 15.88 / 23.47 |

The callback intervals include variation in CPU work as rows mount and unmount. They measure submissions, with physical display timing outside the measurement.

## Desktop frame pacing

The [two-window probe](desktop_probe.rs) accepts an optional maximum frame latency of `1` or `2`. Set `WGPU_BACKEND` to match the first argument. For example, in PowerShell run

```powershell
$env:WGPU_BACKEND = 'vulkan'
cargo run --locked -p silvan-winit --example desktop_probe -- vulkan 1
cargo run --locked -p silvan-winit --example desktop_probe -- vulkan 2
```

Without a latency argument the probe checks that a burst of 480 positions produces one frame on the first window. With a latency argument it continues redrawing that window for 120 more frames. Both modes check that the other window stays idle and that neither submits a frame during the final 350 ms.

The results below are from 13 December 2026 on Windows 11 build 26300, Ryzen 5 5600X, GeForce RTX 4060, 60 Hz, 1.5× scale, Rust 1.100.1, debug build. Two 180 × 110 logical windows shared one warmed device. The active surface repeated a clear after the initial scene change. Each row covers 120 intervals between redraw starts and 120 CPU wall times inside `SurfaceRenderer::draw`, including acquisition and submission. The probe cannot measure when a pixel reaches the display.

| Backend | Requested frames in flight | Interval p50 / p95 (ms) | Draw p50 / p95 (ms) | Idle submissions |
| --- | ---: | ---: | ---: | ---: |
| Vulkan | 1 | 16.637 / 17.141 | 0.476 / 0.720 | 0 |
| Vulkan | 2 | 16.629 / 17.080 | 0.482 / 0.788 | 0 |
| DX12 | 1 | 16.655 / 17.149 | 0.565 / 0.781 | 0 |
| DX12 | 2 | 16.596 / 17.175 | 0.567 / 0.883 | 0 |

Both settings tracked the 60 Hz refresh interval on this light workload. Two remains the default to allow CPU and GPU work to overlap. Repeat the measurement with a representative scene before selecting one for an application.

## Reading the results

- **Cold and warm frames.** The first frame includes device creation, pipeline setup and resource uploads. Repeating a frame reuses renderer caches. A target resize may require new output and readback buffers.
- **GPU timing.** Render-pass timestamps exclude the copy to CPU memory. Compare the wait and copy metrics with the [transfer guide](../docs/canvas.md#measuring-transfers-and-readback). Add the cost of your own passes when interpreting compositing time.
- **Text.** The glyph workload draws 10,000 glyphs with raster and outline providers at 0.5× to 8×. It uses the same shaped text for both providers. With five warm samples the nearest-rank p95 is the maximum.
- **Virtualization.** The 100,000-item list uses a 360 × 400 viewport, 20-pixel rows and two overscan rows on either side. Compare live nodes and memory during small scrolls and jumps. See [virtual lists and tables](../docs/collections.md).

## Silvan 0.4.1 candidate on Windows

The [13 December reference run](results/v0.4.1-windows-dx12.json) passed the [portable and timing budgets](budgets.json) for build `0e91773624fb+b4da750a76c80256`. The suffix identifies the local build inputs, including the validated editors. The optimized DX12 run used Windows 11 build 26300, Ryzen 5 5600X, GeForce RTX 4060, driver 32.0.16.1088 and Rust 1.100.1. OS and driver caches were left in place.

| Workload and cache state | Observed | Budget |
| --- | --- | --- |
| Two native windows after settling, 1.5× at 60 Hz | One producer device and zero idle submissions | One device and zero submissions |
| 100,000-item list at 1×, 64 scrolls and jumps on one retained view | 52 live nodes at peak and 565,009 retained bytes | At most 52 nodes and 2,097,152 bytes |
| List scrolling, CPU and GPU readback p95 | 0.8747 ms CPU and 1.1018 ms through readback | 2 ms and 16.7 ms |
| Dashboard at 1× after one full replay | 64 frames, 96 surface passes, zero restyles, zero new instance buffers, zero glyph and path bytes | All exact counts matched |
| Warm dashboard uploads and readback | 236,456 instance bytes in 64 writes and 3.0967 ms p95 | At most 702,218 bytes, 64 writes and 16.7 ms |

The first dashboard readback took 529.7 ms including device setup. The warm readback time measures work through CPU access to the pixels. Display latency depends on the window and monitor.

## Silvan 0.4.1 candidate on Linux

The same build inputs ran on Ubuntu 26.04 x86-64 under WSLg on the Windows reference host. The Linux debug executables used Mesa llvmpipe (LLVM 21.1.8, 256 bits) at 1×. Each process created fresh renderer state. The [two-window probe](desktop_probe.rs) measured idle work after the windows settled. No reference timing limits were applied to software rendering.

| Display and backend | Presentations per window | Producer devices | Idle submissions | Editor close orders |
| --- | --- | --- | --- | --- |
| X11, Vulkan | 2 and 1 | 1 | 0 | Both passed |
| X11, OpenGL | 2 and 1 | 1 | 0 | Both passed |
| Wayland, Vulkan | 3 and 2 | 1 | 0 | Connection lost in both orders |
| Wayland, OpenGL | 3 and 2 | 1 | 0 | Initial disconnect, both passed on retry |

The viewport picked Base at 200% zoom and stayed idle for 300 ms in all four configurations. Counter and Gantt presented on each. The editor connection failure was specific to the WSLg Wayland runs in this matrix. Its cause is still open.

## Silvan 0.4.0 on Windows

The [full reference report](results/v0.4.0-windows-dx12.json) was recorded on Windows 11 build 26300, Ryzen 5 5600X, GeForce RTX 4060, driver 32.0.16.1088 and Rust 1.100.1. The suite used an optimized DX12 build. The native windows ran at 1.5×. The dashboard and CPU long-note probes used 1×.

| Workload | Result |
| --- | --- |
| 1,000-line note, median p95 across three warm processes | 1.1485 ms per edit and 0.1453 ms per caret move |
| 1,000-node editor, warm color change | Two nodes restyled, zero layout passes, zero preview frames |
| Dashboard, 64 warm frames | 3.5451 ms p95 through readback, 236,456 instance bytes uploaded and zero restyles |
| Two native surfaces | One producer device and zero submissions during the 350 ms idle interval |
