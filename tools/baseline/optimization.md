# Optimization results for Silvan 0.5.0

**15 December 2026 · Windows 11 build 26300 · Ryzen 5 5600X · RTX 4060 · DX12, driver 32.0.16.1088 · Rust 1.100.1**

The [milestone 0 trace](../../benchmarks/results/v0.5.0-baseline/replay.json) set the targets. [Paired data](../../benchmarks/results/v0.5.0-optimization/paired.json) and [independent repeat](../../benchmarks/results/v0.5.0-optimization/repeat.json) record full revisions, binary hashes, launch order, run timings, work counters, heap changes and presentation samples. The candidate is `9de28b4885e5+0c82b6f4c60e9f28`. The suffix is the [source input digest](../../benchmarks/run.py). The original library is the [milestone 0 checkout](https://github.com/gantro/silvan/commit/06fd0f30bbf5fbda5ee679edfe5b474a80ac2066) `06fd0f30bbf5` on 0.4.1. The immediate control is [milestone 6](https://github.com/gantro/silvan/commit/9de28b4885e57ff8349b5f44397da43eb00b7337) at `9de28b4885e5`. The only migration in the frozen Gantt source is the [temporary API adaptation](consumer.py).

## Decision

All three proposed reductions passed against the [frozen medians](README.md#results-on-14-december-2026). They also passed against a fresh run of the original and against milestone 6. Keep the existing [release budgets](../../benchmarks/budgets.json).

| Workload | Frozen p95, µs | Target ceiling, µs | Candidate p95, µs | Reduction vs frozen | Reduction vs milestone 6 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 10,000 parts, pan | 13.2 | 10.56 | 2.5 | 81.1% | 71.3% |
| 10,000 parts, path pick | 776.4 | 621.12 | 124.6 | 84.0% | 85.6% |
| 1,000 editable rows, scroll | 510.7 | 434.095 | 221.8 | 56.6% | 50.8% |

## Paired CPU results

[Inputs and checks](README.md#record-a-comparison) use the same [trace](traces.rs) in all three builds. [The runner](compare.py) alternates launch order. Every run starts a separate optimized process. OS, disk and driver caches remain in place. CPU layout uses 1× scale. Exclude startup and prime samples. Each cell shows **median of the within-run nearest-rank p95s (minimum–maximum)** in µs. The first series has 12 runs per build, the repeat has 18. Keep both series separate.

| Phase | Samples per run | 0.4.1 | Milestone 6 | Candidate |
| --- | ---: | ---: | ---: | ---: |
| parts.pan | 64 | 6.2 (4.3–10.5) | 8.7 (5.8–14.1) | 2.5 (2.2–5.3) |
| parts.pick | 64 | 761.55 (755.2–950.3) | 865.05 (852.4–1062.6) | 124.6 (123.8–134) |
| table.scroll | 64 | 458.9 (405.2–541.7) | 450.75 (393.3–563.8) | 221.8 (216.6–287.4) |
| gantt.drag | 60 | 335.1 (294.3–402) | 319.25 (263.1–413.1) | 353.7 (271.5–382.5) |
| gantt.wheel | 56 | 2343.1 (2297.8–2497.6) | 2402.25 (2299.6–2872.3) | 2317.5 (2265.1–2419) |
| editor.insert | 32 | 1110.95 (1031.3–1464.4) | 1080.65 (1001.8–1476.7) | 1077.2 (996.4–1389) |
| editor.delete | 32 | 1100.5 (995.7–1466.6) | 1092.15 (989.1–1443.4) | 1079.2 (1000.6–1387.2) |
| document.open | 100 | 0.85 (0.8–1.3) | 0.8 (0.8–1.1) | 0.8 (0.8–1.5) |
| document.close | 100 | 0.8 (0.7–1.2) | 0.8 (0.8–1.3) | 0.9 (0.8–1.4) |

| Repeat | Samples per run | 0.4.1 | Milestone 6 | Candidate |
| --- | ---: | ---: | ---: | ---: |
| parts.pan | 64 | 5.35 (4.5–11.8) | 6.7 (5.3–13.6) | 2.5 (2.2–2.8) |
| parts.pick | 64 | 761.8 (753.2–952.6) | 858.4 (848.8–958.9) | 125.1 (123.8–130.1) |
| table.scroll | 64 | 412.15 (398.6–512.2) | 418.05 (402.8–491.1) | 224.25 (217.7–244.6) |
| gantt.drag | 60 | 307.3 (262.4–380.9) | 295.35 (261.1–389.8) | 309.35 (271.7–387.1) |
| gantt.wheel | 56 | 2284.7 (2257–2453) | 2308.75 (2278.1–2987.7) | 2297.75 (2264.5–2654.4) |
| editor.insert | 32 | 1046.25 (996.7–1177.5) | 1046.7 (977.2–1113.4) | 1052.85 (1014–1395.3) |
| editor.delete | 32 | 1051.65 (994.8–1087.1) | 1040.15 (945.9–1087.3) | 1068.45 (983.8–1317) |
| document.open | 100 | 0.8 (0.8–1.1) | 0.8 (0.8–0.9) | 0.8 (0.8–1.4) |
| document.close | 100 | 0.8 (0.7–1) | 0.9 (0.9–0.9) | 0.9 (0.8–1.4) |

- **Pan.** For a bound, standalone canvas the [layout update](../../crates/silvan-core/src/layout.rs) replaces the retained recording directly when all style inputs are identical and there is no active transition. The trace still paints and checks the transform on every update. Across 64 pans, allocations fell from 1,472 to 832, with zero layout passes in both cases. An experimental small-batch shortcut in document flush only saved one allocation per pan and showed no consistent timing gain. It was removed.
- **Pick.** The frozen loop still tests paths in reverse order. A [double-precision control box](../../crates/silvan-schema/src/text.rs) rejects clear misses before [winding](../../crates/silvan-vector/src/path.rs). This adds four doubles per shared outline. The user-supplied viewport can be smaller than the curves. Every expected ID and checksum 323015 passed. The indexed rectangle experiment below is separate.
- **Rows.** [Invalidation](../../crates/silvan-core/src/layout/invalidation.rs) keeps surviving table row styles when only the keyed range changes. A changed descendant invalidates its row. Adjacent selectors, changing interaction, unavailable edit history or a changed ancestor keep conservative reconciliation. Per 64 scrolls, restyles fell from 2,726 to 464 and allocations from 119,432 to 42,620. Both versions ran 64 layout passes, shaped 62 paragraphs and retained a net 34,115 bytes. Candidate peak additional heap per run ranged from 41,914 to 48,446 bytes. The editor was evicted, then restored Housing under a new DOM ID.
- **Gantt.** Each replay checked bar alignment, the draft during capture, the final June 5–11 dates, wheel clamping and selected task 16. Drag rose 10.8% over milestone 6 in the first series and 4.7% in the repeat. Both used 18,448 allocations, three restyles and three layouts. The initial increase above 5% did not repeat. Wheel allocations fell from 227,058 to 209,729. Keep the existing capture and wheel paths.
- **Document close.** The first difference of 0.1 µs is one clock increment here. In the repeat both 0.5 builds measured 0.9 µs, above the freshly built 0.4.1 at 0.8 µs and below the historical 1.4 µs. All three made 100 allocations for 100 closes, invalidated the old IDs and released 48,392 net bytes. No change to teardown or cleanup is justified by this result.

## Build and startup

A clean [macros-only consumer](build_cost.py) used four Cargo jobs, dev incremental compilation without debug info and an empty target directory on each build. One clean build per revision took 26.394 s [before](../../benchmarks/results/v0.5.0-optimization/build-before.json) and 26.406 s [after](../../benchmarks/results/v0.5.0-optimization/build-after.json). Treat these as observations. Five separate warm Cargo invocations changing only one HTML file took a median 851 ms (818–947) and 917 ms (846–1,002), respectively. The compiler rebuilt only the 532,992-byte consumer each time. Running it verified all five changed IDs. The 7.8% difference warrants attention. Both runs used the same macro and compiler code and rebuilt the same target. No build speedup is claimed.

A second series ran the [candidate first](../../benchmarks/results/v0.5.0-optimization/build-after-repeat.json) and [milestone 6 second](../../benchmarks/results/v0.5.0-optimization/build-before-repeat.json). Clean builds took 25.861 and 26.093 s. Across five template edits per build, candidate and control medians were 919 ms (893–980) and 912 ms (851–1,000). The 0.7% difference did not reproduce the initial increase above 5%. The candidate consumer was 532,992 bytes and the control 533,504. Only the application rebuilt for all ten edits. Keep the current asset dependencies.

The first CPU series timed one workload construction and first scene separately in each process. Candidate medians (minimum–maximum) in ms were 1.695 (1.632–2.181) for parts, 1.337 (1.299–1.767) for the table, 3.630 (3.560–4.595) for Gantt and 17.040 (16.566–17.826) for the editor.

Six fresh window pairs per build in each series gave 12 first-present observations and 288 subsequent intervals per build per series. Each pair displayed 420 × 320 logical pixels per window, at 1.5×. The first successful presentation is the first usable frame proxy. It includes opening both windows. The [window trace](traces.rs) changes the count on each presentation and verifies both handles retire.

| First presentation, ms | 0.4.1 | Milestone 6 | Candidate |
| --- | ---: | ---: | ---: |
| First series | 513.762 (502.158–813.730) | 570.926 (560.796–841.504) | 576.889 (569.808–825.691) |
| Repeat | 508.572 (500.739–551.097) | 567.377 (560.096–614.648) | 571.013 (561.478–594.168) |

The repeat shows a 12.3% increase over the original, already 11.6% before this milestone. The candidate adds 0.6% over milestone 6. Interval p95 across 24 samples per surface in the repeat was 17.041 (16.827–17.344), 17.112 (16.974–17.315) and 17.066 (16.805–17.722) ms respectively. Keep the current window and recovery contracts. The setup measurements below identify where to profile startup further. They do not isolate a specific change between 0.4.1 and milestone 6.

## Renderer and memory

[Six pairs of offscreen runs](../../benchmarks/results/v0.5.0-optimization/render.json) used the [original rendering suite](../../benchmarks/suite/rendering.rs) and [dashboard](../../examples/dashboard/bench.rs) on milestone 6 and the candidate in alternating order. Each started a new process. All 12 runs passed the unchanged reference checks. The static scene's first paint was 694.886 ms (693.535–698.515), including 679.945 ms (678.561–683.604) for renderer initialization and preparation. The release gallery grew by 5,120 bytes to 13,332,480 bytes.

Each cell below shows median p95 (range of p95s) in ms. The canvas suite includes its initial frame in its original 16 samples. GPU queries time hardware work. CPU preparation, GPU duration and synchronous render-to-readback intervals overlap and cannot be added. The dashboard GPU query covers compositing.

| Component | Samples per run | Milestone 6 | Candidate |
| --- | ---: | ---: | ---: |
| List scroll CPU | 64 | 0.473 (0.464–0.483) | 0.468 (0.457–0.477) |
| List GPU | 32 | 0.004 (0.003–0.004) | 0.004 (0.003–0.004) |
| List scroll through readback | 32 | 0.854 (0.811–1.305) | 0.858 (0.841–0.964) |
| Canvas prepare | 16 | 1.016 (0.949–1.352) | 1.026 (0.937–1.059) |
| Canvas GPU | 16 | 0.025 (0.024–0.026) | 0.025 (0.024–0.028) |
| Canvas readback | 16 | 6.355 (5.963–6.604) | 6.333 (5.505–6.523) |
| Dashboard input | 64 | 0.533 (0.516–0.550) | 0.525 (0.512–0.537) |
| Dashboard paint | 64 | 0.098 (0.097–0.100) | 0.100 (0.100–0.121) |
| Dashboard prepare | 64 | 0.062 (0.061–0.063) | 0.062 (0.062–0.070) |
| Dashboard composite GPU | 64 | 0.876 (0.861–0.879) | 0.871 (0.861–0.882) |
| Dashboard readback | 64 | 2.894 (2.826–2.962) | 2.852 (2.787–3.011) |

The 100,000-item list peaked at 52 nodes and 565,441 live Rust heap bytes (320 more than the control, inside 2 MiB). The original canvas still used 32 draws. Every dashboard replay retained 64 warm frames, 96 surface passes, zero restyles, zero new instance buffers and zero glyph or path upload bytes. It wrote 236,456 instance bytes in 64 calls. No caching change or looser gate was needed.

### Investigation of repeated increases

The [second six pairs](../../benchmarks/results/v0.5.0-optimization/render-repeat.json) reused the executables and also passed every budget. Four stage medians increased more than 5% in both series. Below are the individual p95 medians in **µs** (minimum–maximum) and the number of pairs exceeding 5%. A five-sample text p95 selects the slowest warm frame. Keep these results visible for the release candidate.

| Stage | n per run | First control | First candidate | Repeat control | Repeat candidate | Pairs above 5% |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| List encoder finish | 32 | 88.35 (72.4–170.8) | 103.4 (80.4–117.1) | 88.45 (74.6–115.8) | 94.05 (86.4–136.4) | 8/12 |
| Slug 0.5× prepare | 5 | 668.4 (558–903.9) | 717.4 (648.2–934) | 590.8 (574–634.1) | 640.2 (547.3–687.4) | 7/12 |
| Raster 2× prepare | 5 | 631.35 (587.4–748.8) | 718.35 (605.2–768.3) | 619.85 (590.9–776.4) | 665.15 (609.8–765.3) | 4/12 |
| Slug 8× GPU | 5 | 4,238.336 (4,231.936–4,833.280) | 4,786.688 (4,462.592–4,809.728) | 4,474.88 (4,450.304–4,797.440) | 4,775.808 (4,232.192–4,913.152) | 7/12 |

- **List.** Both builds submitted a single draw and wrote 69,520 of 281,600 instance bytes over 621 changed ranges. The rise is in [command finalization](../../crates/silvan-wgpu/src/offscreen.rs). That code is unchanged. Keep the single batch. The repeat adds 5.6 µs to this stage. Monitor it alongside total scroll readback.
- **Text preparation.** Both providers uploaded zero bytes after priming. Slug held 56,752 bytes, and raster at 2× held 262,144. The release probe's resolved schema features exclude devtools, so renderer counters compile out. The new path bounds are computed once at outline creation. The [warm loop](../../benchmarks/suite/rendering.rs) reuses the same glyph run. A higher cache-miss count or larger glyph transfer does not explain the measurements. The median paired raster difference in the second series was only 0.3%. Keep the existing glyph caches.
- **Slug GPU.** The shader sources and [glyph sampling](../../crates/silvan-wgpu/src/glyphs.rs) were unchanged. Mean 8× ink delta stayed 6.287366. The paired changes ranged from −5.8% to +13.6%, with three of six repeat pairs above 5%. The cause of the timing shift remains unresolved. Retain the current provider and the 8 ms limit. Recheck this high-zoom case on the release build before considering shader changes.

Other increases above 5% in the first pass, including canvas instance upload, did not cross the threshold in both series. The raw files include every recorded metric, including slower trials.

## Additional CPU and work checks

[Five processes](../../benchmarks/results/v0.5.0-optimization/work.json) used the [supplemental profile](profile.rs). System font discovery took a median 24.809 ms (23.246–26.730) and compiling a three-rule stylesheet took 74.6 µs (70.6–126.4), one sample per process. The following entries are warm CPU µs, median p95 (range), with allocations summed per run. The allocator measures requested live Rust heap bytes. Results still held at the end of a timed function count toward its sample's signed delta. The sum of those deltas can include returned snapshots released before the next sample. Use peak additional bytes to describe transient demand.

| Phase | Samples per process | µs | Allocations | Check or decision |
| --- | ---: | ---: | ---: | --- |
| Resize | 32 | 196.5 (151–264.9) | 13,952 | Two widths, zero CSS compilations |
| Color | 32 | 61.1 (55.5–93.2) | 4,322 | Zero layout passes or shapes |
| Paragraph | 32 | 73.4 (72.2–125.6) | 5,957 | One paragraph shaped per edit. Unrelated glyph run identity, baseline and caret retained |
| Clone 1,000 keys | 32 | 0.4 (0.3–0.6) | 32 | 8,000 extra bytes per sample |
| Clone shared keys | 32 | 0.1 (0.1–0.1) | 0 | Continue using shared immutable order. Preserve same-value signal notifications |
| Table partial scroll | 32 | 100.2 (93.4–118.2) | 4,406 | Zero layouts, restyles or cell factories. Focus, keys and Housing draft retained. Crossing one row created one new cell |
| Table hit | 32 | 0.5 (0.4–0.7) | 0 | Mounted geometry |
| Mounted keys | 32 | 0.1 (0.1–0.2) | 32 | 96 bytes per owned result |
| Sort 1,000 keys | 16 | 52.9 (50.2–57.3) | 64 | Comparator and order update. Refresh outside timer |
| Table AccessKit export | 32 | 71.5 (68.5–83.2) | 10,912 | 23,758 peak extra bytes |
| Tree snapshot | 16 | 1.5 (1.2–4.1) | 16 | 1,000 visible keys |
| Tree AccessKit export | 16 | 1,558.2 (1,204.8–1,882.7) | 64,880 | 526,735 peak extra bytes. Full tree export remains costly |
| Linear rectangle search | 128 | 6.4 (6.3–7) | 0 | 64 model hits and 64 gaps |
| Indexed rectangle search | 128 | 1.7 (1.6–1.8) | 0 | Every key checked against reverse linear search |
| Retained layer | 32 × 64 picks | 55.7 (47.9–77.9) | 0 | Time per 64-pick batch |
| Half-width clip | 32 × 64 picks | 25.0 (24.7–29.4) | 0 | Same positions. The outer clip rejects excluded hits before child traversal |

The [index](../../crates/silvan-core/src/canvas/hits.rs) groups consecutive paint ranges of 16, preserving z-order. At 10,000 regions the first pair's slower pick took 40.6 µs (39.9–45.2) and constructing the index retained 25,000 bytes. One-off queries and overlapping bounds can favor linear search. Fewer than 128 entries or a positive window-space tolerance use the direct search. Blocks with nested groups fall back to exact traversal, and immutable child recordings can share their own index. No transformed-bounds cache or general signal-equality policy was added.

## Desktop scheduling

The [desktop trace](../../benchmarks/desktop/trace.rs) used two 180 × 110 logical windows on real DX12 surfaces. [Five independent launches](../../benchmarks/results/v0.5.0-optimization/work.json) started at 150% scale, 60 Hz. A synthetic stream entered the production scheduler after settling. Each step moved a handle over retained geometry. The middle phase queued 480 points per frame, retaining the last. The final phase reversed direction. This measures the scheduler and presentation path, excluding hardware input delivery and OS event transport.

Each phase has 20 frames and 19 within-phase intervals per launch. Values are ms. The event-to-submit proxy starts at the first queued movement and ends immediately after queue submission at the pre-present callback. It cannot measure physical display latency. Count missed periods by rounding the submit interval to the nearest refresh multiple and counting periods beyond the first. The first interval after each phase change is excluded.

| Phase | Dispatch p95 | Scene prep p95 | Draw through submit p95 | Event-to-submit p50 | Event-to-submit p95 (range) | Submit interval p95 (range) | Missed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Steady | 16.616 | 0.009 | 0.311 | 16.349 | 16.888 (16.826–16.960) | 17.147 (17.048–17.232) | 0/95 |
| Burst | 16.683 | 0.008 | 0.210 | 16.420 | 16.888 (16.750–16.949) | 17.157 (17.018–17.242) | 0/95 |
| Reversal | 16.643 | 0.008 | 0.201 | 16.452 | 16.895 (16.803–17.032) | 17.175 (17.122–17.225) | 0/95 |

The active renderer started in 365.202 ms (343.394–427.575). Adapter selection took 169.216 ms (156.177–184.708), device creation 84.761 ms (76.745–129.193) and pipeline creation 92.955 ms (92.215–94.542). First active presentation took 429.717 ms (404.348–485.321) including the sibling setup. These times are specific to the small scheduler probe.

Each frame visited 104 commands, including one visible 100-rectangle layer and a second culled instance. The comparison covered 8,888 logical instance bytes, with 88 bytes written. Each frame allocated 85–93 times. Peak live Rust heap during the drag was 1,035,400 bytes. After moving the active window to the 100%, 59 Hz monitor, explicit renderer and device recreation took 164.481 ms (163.888–165.044). A new frame presented on all five runs. Peak heap including recreation reached 1,589,052 bytes and settled to 1,446,642. The idle peer retained the original device. The probe does not simulate physical adapter removal. The sibling never presented during the workload. Both windows were idle for at least 350 ms afterward.

In `work.json`, the raw frame arrays hold the zero-based step, input arrival, dispatch, scene prepared, submitted, present returned, allocation count, live bytes, peak bytes, commands, compared bytes and written bytes. Timestamps are ns since trace start. `setup` contains total renderer, adapter, device and pipeline ns then scale and refresh in mHz. `rebuild` contains start, duration, scale and refresh. `idle` records duration, live and peak bytes.

## Correctness and reproduction

[Canvas interaction](../../tests/canvas/interaction.rs) checks replacement of drawings and hits, resize, visibility changes, device scale, focus and pointer capture. The [indexed oracle](../../crates/silvan-core/src/canvas/hits.rs) compares 3,000 points under identity and reflected shear with holes, overlapping shapes, clips and partial blocks. [Virtual table tests](../../tests/virtual_table/editable.rs) combine an attribute edit with a row-window change and exercise adjacent sibling selectors. [Surface tests](../../tests/canvas/surfaces.rs) cover retained resources, clipped instances, pixel output and device recovery. The [multilingual tests](../../tests/multilingual.rs) cover glyphs, keyboard navigation, composition and accessible selection.

The candidate changes `silvan-core` (canvas update, hit regions and virtual table invalidation), `silvan-schema` (shared outline bounds and opt-in counters), `silvan-vector` (path rejection) and `silvan-wgpu` (opt-in renderer measurements). The desktop trace builds as a `silvan-winit` example. All nine crates already use 0.5.0. Manifests, dependency versions and the lockfile are unchanged.

Verification on Windows passed all 267 regular workspace tests. The two manual grid resize profiles also passed in a separate release run with one test thread. The [DX12 reference suite](../../benchmarks/results/v0.5.0-windows-dx12.json) passed with 199 metrics and 12 editor samples. The all-feature canvas suite passed 38 tests. With `macros,accessibility`, 85 input, 21 virtual table and 10 Gantt tests passed. Six multilingual tests and nine headless pixel tests passed. Rust 1.95.0, formatting, Clippy and Rustdoc passed, as did all 14 workspace and 12 release Python checks. Package verification covered the archive consumer, all ten SHA-256 hashes and the changed source files. The viewport and desktop probe also passed cross-target checks for Linux x86-64 and macOS arm64. Native execution on those systems remains for the release candidate.

Key verification commands include the following.

```powershell
cargo fmt --all -- --check
rustfmt --edition 2024 --check tools/baseline/profile.rs
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked --release -p silvan --test css_layout grid_resize_profile -- --ignored --test-threads=1 --nocapture
cargo test --locked -p silvan --all-features --test canvas
cargo test --locked -p silvan --no-default-features --features canvas,macros,headless --test canvas
cargo test --locked -p silvan --no-default-features --features headless --test gpu_pixels
cargo test --locked -p silvan --no-default-features --features headless,raster-text,slug,svg --test text_pixels
cargo test --locked -p silvan --no-default-features --features macros,accessibility --test input --test gantt --test virtual_table
cargo test --locked -p silvan --no-default-features --features macros,headless,accessibility,raster-text,slug --test multilingual
cargo +1.95.0 check --locked --workspace --all-targets --all-features
cargo check --locked -p silvan --example viewport --target x86_64-unknown-linux-gnu --target aarch64-apple-darwin
cargo check --locked -p silvan-winit --features devtools --example desktop_probe --target x86_64-unknown-linux-gnu --target aarch64-apple-darwin
$env:RUSTDOCFLAGS = "-D warnings"
cargo doc --locked --workspace --all-features --no-deps
python tests/test_workspace.py
python tools/package_release.py --offline
python tests/test_release.py
```

Run the following from the workspace root in PowerShell. The historical builds use local Git archives and the same Cargo cache. Keep the reference machine idle while timing. The profiler and comparison harnesses are checkout tools, excluded from the public source kit. The optional native measurements require an unlocked desktop. Omit `--desktop` for just the CPU replays. The reference GPU comparisons below require the documented Windows DX12 machine. Each of the two comparison drivers copies its executables to the Cargo target directory for the repeat.

```powershell
$env:WGPU_BACKEND = "dx12"
$env:CARGO_NET_OFFLINE = "true"
$env:CARGO_BUILD_JOBS = "4"
$env:CARGO_INCREMENTAL = "0"
$env:CARGO_PROFILE_DEV_DEBUG = "0"
python tools/baseline/build_cost.py target/build-before.json --revision 9de28b4
python tools/baseline/build_cost.py target/build-after.json
python tools/baseline/build_cost.py target/build-after-repeat.json
python tools/baseline/build_cost.py target/build-before-repeat.json --revision 9de28b4
python tools/baseline/compare.py target/paired.json --desktop
python tools/baseline/compare.py target/repeat.json --repeat target/paired.json --runs 18 --desktop
python tools/baseline/work.py target/work.json --desktop
python tools/baseline/render_compare.py target/render.json
python tools/baseline/render_compare.py target/render-repeat.json --repeat target/render.json
python benchmarks/run.py --backend dx12 --reference --offline --output target/reference.json
```

The [portable checks](work.py) assert IDs, focus, row creation, bounded restyles, caret and glyph identity, shaping and layout counts, CSS reuse and all pick results. [Render comparisons](render_compare.py) apply the unmodified workload and thresholds on each individual run. The [full reference result](../../benchmarks/results/v0.5.0-windows-dx12.json) additionally includes the 350 ms idle check, shared producer device, editor edits and long notes.
