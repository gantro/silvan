# Silvan 0.6.0 CAD benchmark specification

**Measured baseline and acceptance tests for the [development plan](../docs/roadmap-v0.6.0.md).** The initial assessment and the [M0 replay](#m0-baseline-replay) are separate measurements of 0.5.0. [B1 passed on the M1 build](#m1-verification). [B2 and B3 passed on M2](#m2-verification). [B4 passed on M3](#m3-verification) and [B5 passed on M4](#m4-verification). [The command tests in B6 passed on M5](#m5-verification). [Docking and restore passed on M6](#m6-verification). [All B6 workloads passed on M7](#m7-verification). The [M8 replay](#m8-input-verification) passed. Pen, touch and trackpad input are experimental and require automated testing only. All nine gates require qualification on the release candidate. The existing [release budgets](budgets.json) remain in force.

## Observed on 0.5.0

Local exploratory measurements at `9c0c4f1` on Windows 11 build 26300, Ryzen 5 5600X, Rust 1.100.1, release, default features, Inter, 1×. Each result is the median of three fresh processes’ nearest-rank percentiles. Four warmups preceded each group. OS caches stayed warm. These CPU intervals exclude native input, accessibility tree generation, application geometry, GPU work and presentation.

| Operation | Loaded leaves in collapsed branches | Samples per process | p50 ms | p95 ms | Three run p95s in ms |
| --- | ---: | ---: | ---: | ---: | --- |
| Pan beside tree | 0 | 32 | 0.59 | 0.75 | 0.7544, 0.7848, 0.6663 |
| Pan beside tree | 1,000 | 32 | 2.75 | 4.41 | 4.4074, 3.2019, 4.5039 |
| Pan beside tree | 10,000 | 32 | 41.61 | 52.04 | 43.6008, 52.0434, 56.2680 |
| Select in tree | 1,000 | 32 | 3.67 | 5.71 | 7.2857, 4.2176, 5.7080 |
| Select in tree | 10,000 | 32 | 97.35 | 101.21 | 127.0179, 100.4405, 101.2090 |
| Toggle 100 children | 10,000 | 16 | 1,030.49 | 1,221.80 | 1132.9856, 1221.8041, 1237.2818 |
| Select and flush only | 10,000 | 16 | 60.19 | 62.83 | 62.8275, 61.5226, 65.1977 |
| Circle pick, 0 px | — | 64 | 0.0011 | 0.0020 | 0.0017, 0.0023, 0.0020 |
| Circle pick, 3 px | — | 64 | 1.95 | 3.76 | 3.8517, 3.7610, 3.6032 |

The original tree had one expanded group with **Base** and **Cap**, plus 100 groups with equal numbers of hidden leaves. The visible order had 103 rows, of which only a subset fit on screen. The standalone tree retained 4,414 DOM nodes with 1,000 hidden leaves and 40,414 with 10,000. This explains the need to count mounted nodes separately from logical records.

- **Pan.** In a 1,200 × 720 logical window, place a scrolling 400 × 720 tree beside an 800 × 720 canvas. Translate one retained grid of 100 × 100 rectangles, each 8 × 8 at pitch 10, by one pixel per step. Measure the signal write through `try_refresh` and `scene`.
- **Tree.** In a standalone 400 × 720 view alternate selection of Base and Cap, then toggle the first collapsed group. Include refresh and display-list construction. The separate flush test uses the two-pane layout, alternating selection through `Document::try_flush` only. The tests are separate distributions. Subtracting their percentiles cannot isolate layout cost.
- **Picking.** Record a 100 × 100 grid of filled circular paths, radius 4, pitch 16, centers starting at (8, 8), curve tolerance 0.01. Pick the center of key `(7919 × i + 23) mod 10000` with an identity transform, once per tolerance. These are 2D hit regions.

At 16 samples p95 is the slowest observation. The 0.5.0 [standalone CPU trace](../tools/baseline/optimization.md) also used a different picking loop and canvas placement. Preserve both controls.

## M0 baseline replay

**15 December 2026 · Clean 0.5.0 export · Correctness passed · 6 of 10 timing checks failed.** The [comparison](results/v0.6.0/9c0c4f1/windows-dx12/cad.json) and [raw samples](results/v0.6.0/9c0c4f1/windows-dx12/cad.samples.json) preserve this run independently of the earlier three processes. Both runs used the same Silvan revision. Differences between them do not establish an optimization.

### Reproduce or audit

Run from the repository root with Python 3.11+, Cargo, Git history containing `9c0c4f1` and the locked dependencies cached. On a fresh checkout, use `cargo fetch --locked` to populate the cache. The reference command builds a temporary, facade-only release consumer against a clean Git archive and launches each of the five groups five times.

```sh
python benchmarks/cad.py --baseline --reference --backend dx12 --output target/cad.json
```

The [runner](cad.py) writes the comparison and a sibling `cad.samples.json`. Exit **0** means all requested checks passed, **1** means valid observations missed one or more timing limits and **2** indicates invalid evidence, arguments or a failed probe. Expect **1** on this baseline. Omit `--baseline` to use the working checkout. Omit `--reference` for a portable correctness check without a timing verdict. Choose a backend when including the producer. The following commands check the 0.5.0 inventory, exercise a small subset, recompute the archived verdict and test the validator.

```sh
python tools/cad/freeze.py
python benchmarks/cad.py --case editor --case pick --runs 1 --output target/cad-smoke.json
python benchmarks/cad.py --validate benchmarks/results/v0.6.0/9c0c4f1/windows-dx12/cad.samples.json --output target/recheck.json
python tests/test_cad_bench.py
```

The [inventory](../tools/cad/snapshot-0.5.0.json) pins the original manifests, lockfile, examples, release budgets and API snapshot. It fingerprints the resolved normal dependency graph for each of the 21 Windows feature profiles. The [client](../tools/cad/probe.rs), [edit and producer tests](../tools/cad/contracts.rs), Inter font and license, and [expected results and limits](cad-budgets-v0.6.0.json) have separate SHA-256 checks. The baseline build checks these inputs and the exported graph before compiling. It resolves the downstream lock offline and rejects registry package drift. The two B7 inputs are frozen separately.

### Fresh distributions

Windows 11 build 26300, Ryzen 5 5600X, RTX 4060 DX12 driver 32.0.16.1088, Balanced power, Rust 1.100.1, release, defaults plus `devtools` and `headless`, Inter, 1×. Each process starts cold with OS and driver caches retained. The **assessment** profile keeps the four warmups and short series from the original investigation. The table shows the median of each run’s nearest-rank percentile and the minimum and maximum run p95 in ms. The longer paired [candidate protocol](#measurement-protocol) starts when there is a candidate to compare.

| Operation | Samples per run | p50 ms | p95 ms | p99 ms | Run p95 range in ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pan, 0 hidden | 32 | 0.5761 | 0.6731 | 0.8375 | 0.6329–0.9180 |
| Pan, 1k | 32 | 2.7560 | 3.1391 | 3.3083 | 3.0354–3.2134 |
| Pan, 10k | 32 | 42.2802 | 47.0994 | 47.4690 | 43.4824–49.6922 |
| Select, 1k | 32 | 3.6729 | 4.2854 | 4.4837 | 3.9947–7.6589 |
| Select, 10k | 32 | 99.7271 | 104.9706 | 105.5962 | 101.6140–139.3282 |
| Toggle 10 children, 1k | 16 | 15.4317 | 17.2092 | 17.2092 | 16.0214–28.9196 |
| Toggle 100 children, 10k | 16 | 1,048.0906 | 1,080.9587 | 1,080.9587 | 1,064.1923–1,311.1047 |
| Flush, 0 hidden | 16 | 0.0144 | 0.0147 | 0.0147 | 0.0145–0.0199 |
| Flush, 1k | 16 | 0.7163 | 0.9247 | 0.9247 | 0.7600–1.3273 |
| Flush, 10k | 16 | 55.3697 | 58.8566 | 58.8566 | 56.7964–60.7007 |
| Square, 0 px | 64 | 0.0010 | 0.0018 | 0.0022 | 0.0017–0.0019 |
| Square, 3 px | 64 | 0.2952 | 0.5979 | 0.8024 | 0.5868–0.6087 |
| Circle, 0 px | 64 | 0.0010 | 0.0014 | 0.0014 | 0.0013–0.0014 |
| Circle, 3 px | 64 | 1.8797 | 3.7457 | 3.8900 | 3.6810–4.1251 |

- **Correctness.** All 2,480 timed actions passed. The standalone tree had 4,414 and 40,414 nodes with 103 visible keys at rest. Base and Cap alternated selection. Each branch closed with Cap selected. Each pan placed the retained layer at the expected offset. All 1,280 picks returned the requested key. Across 20 drafts the editor rejected off-step and malformed values and ended at 16 mm, revision 2, in every run. Each 32 × 16 offscreen surface returned red, cached red, then blue on invalidation with one factory call, two draws and successful retirement.
- **Timing decisions.** Both zero-hidden pan limits, the 1k pan p99 and the exact circle pick passed. Pan at 1k missed p95 and pan at 10k missed both p95 and p99. Selection and branch toggling at 10k and the 3 px circle pick missed their p95 limits. All five runs exceeded each of those six limits. Other series are diagnostics. The validator also rejects an injected 52.04 ms pan against 4 ms.
- **Clocks and counters.** The CPU total sums disjoint action, refresh and scene intervals. Explicit flush replaces refresh and omits scene. A pick times only the query. Result inspection, display-list destruction and output occur outside the timer. The 0.5.0 process counters are differenced around one active view at a time. Editor and producer records have separate clocks. Readback totals include waiting and stay outside CPU interaction timings. An unavailable GPU timestamp is `null` with a reason in the portable report and invalidates a reference run. Zero is a measurement.
- **M1 lead.** For 10k pan, the median across runs of the within-run median refresh was 41.823 ms and scene construction was 0.491 ms. All five existing work counters stayed at zero. Every 10k toggle visited 40,414 nodes and restyled 40,413. Instrument work inside refresh before attributing its cost to a specific subsystem.
- **M2 adapter.** Keep the frozen `tree()` client as the compatibility control. In a separately named virtual-tree case change only widget construction, mounted-row lookup by stable key after recycling and the mounted-node expectation. Reuse the model, sizes, selection order, expansion actions, camera and pick sequence. Publish separate mounted counts and the adapter diff with that case.

## Proposed targets at a glance

All times below are ceilings on the reference system. Unless explicitly marked otherwise, times are warm p95. Structural counts, resource ownership and correctness checks apply on every host that runs the case.

| ID | Required result | Owner milestone |
| --- | --- | --- |
| [B1](#b1-update-work) | Doubling subscribers costs ≤ 2.5× the dependency work. A pan leaves unrelated panels untouched. | M1 |
| [B2](#b2-pan-beside-the-tree) | Pan through display list ≤ 4 ms at 10k leaves and ≤ 5 ms at 100k | M2 |
| [B3](#b3-assembly-operations) | At 10k leaves select ≤ 8 ms, toggle ≤ 16 ms, scroll ≤ 4 ms | M2 |
| [B4](#b4-geometry-and-precision) | Pick among 10k circles at 3 px ≤ 0.5 ms. Zero incorrect results. | M3 |
| [B5](#b5-live-views) | 100 create and retire cycles, no unintended device recreation, no stale bindings | M4, M6 |
| [B6](#b6-commands-docking-and-properties) | Shortcut dispatch ≤ 1 ms, live splitter ≤ 8 ms, 100-part commit ≤ 16 ms | M5–M7 |
| [B7](#b7-desktop-workbench) | 60 Hz at 1080p and 4K, ≤ 1% long intervals and ≤ 25 ms from scheduler entry to submission | M8–M9 |
| [B8](#b8-endurance-and-failures) | Eight-hour endurance run, 1,000 document cycles, bounded memory and zero lost edits | M9 |
| [B9](#b9-regression-controls) | Existing budgets, public consumers and platform checks pass | M10 |

A 60 Hz refresh interval is approximately 16.67 ms. The 4 ms pan target leaves time for rendering and application work. A branch operation may consume most of one frame. Measure the complete pipeline separately in B7. CPU preparation, GPU execution and presentation can overlap.

## Measurement protocol

1. **Freeze workloads.** Store generators, fonts, hashes, input traces, expected model and selection states, and exact commands with the runner. Preserve a compatibility run of the original client. Measure the new virtual explorer with the same data and actions, explicitly labeling its different mounting policy. Use `0x0600` as the default generated-case seed and publish the actual trace.
2. **Control the machine.** Apply numeric timing budgets on the [Windows reference system](README.md#silvan-050-optimization-checks), Ryzen 5 5600X, RTX 4060, DX12. Log OS build, driver, adapter, CPU, display refresh, logical and physical size, scale, power mode, toolchain, feature flags, revision, working changes, dataset and cache state. Rebaseline both builds after a driver or toolchain change. Report timing on other hosts independently.
3. **Collect paired runs.** Use release builds and alternate old/new launch order for at least five independent pairs on comparable cases. Use five fresh candidate processes for new cases, including the 100k virtual explorer. Warm up 32 operations per repeating case, then collect at least 256 observations per process, per size and action. Keep first-use operations separate. For cold launch measure ten fresh processes, report median and maximum, and state which OS and driver caches remained warm. Explicit cycle counts and endurance durations below override these defaults. Preserve the existing suite’s own sampling rules in B9.
4. **Separate clocks.** Record handler entry, state update, flush, projection, layout, painting, render preparation, encoding, queue submission, GPU passes, readback and presentation callbacks. Use timestamps around each actual interval. Keep synchronous readback out of interactive timings. Record cold allocations, live and peak heap, GPU bytes by resource class, uploads, restyles, mounted rows, bindings and idle submissions. Collect structural counters in a separate instrumented replay when measurement overhead is significant.
5. **Judge each case.** Compute nearest-rank p50, p95 and p99 per run, then report medians and ranges across runs. Compare each timing ceiling with the median of the specified run percentile. Require at least four of five runs to meet it, or ≥ 80% for larger series. Exact checks, structural ceilings, cold maxima and endurance limits must pass every run. Never pool platforms, input types, scene sizes or cache states. Missing required samples, clock errors, nonfinite metrics and correctness failures invalidate the result.
6. **Retain evidence.** Write raw samples, result summaries, comparison reports and failing traces under `benchmarks/results/v0.6.0/<revision>/<machine>/`. Record an explicit reason for unsupported metrics. Use device timestamps on the reference adapter. Report an unavailable optional GPU clock elsewhere without inventing a time. A blocked required hardware run remains open.

## B1. Update work

- **Shared signal.** Update one source observed by 1k, 2k, 5k and 10k effects. Alternate dependencies, update a source twice in one batch, then unmount half the observers. Count dependency slots inspected, added and removed, including scans. Each doubling from 1k to 2k and 5k to 10k costs ≤ 2.5× the work at the smaller size. An unchanged dependency set must not accumulate subscriptions. One evaluation per affected observer per batch, zero callbacks after unmount.
- **Damage isolation.** Repeat the pan on the original tree with a focused editor in a sibling panel, caret blinking disabled. Compare the same inputs against a forced full refresh. For a camera-only frame require zero sidebar editor scans, tree row visits, restyles, layout passes, text shaping, glyph uploads and static path uploads attributable to unchanged panels. A simultaneous edit must invalidate exactly the affected content and required ancestors.
- **Correctness.** Alternate pans with resizes, scrolls, hover changes, popup opens, focus changes and clip edits for 10,000 seeded operations. Check state on each step. At every 100th step and each discontinuity compare hit targets, accessibility bounds and same-backend offscreen output with the full refresh.

### M1 verification

Run from the repository root with the M0 dependencies cached. The [B1 runner](update.py) builds the [M1 probe](../tools/cad/update.rs) as a downstream release consumer. It adds one case to a temporary copy of the M0 client, reusing its model generator, font, canvas placement check and selection checks. The original fixture and limits stay frozen. Run the paired compatibility command separately so neither benchmark competes for CPU or GPU time.

```sh
python benchmarks/update.py --backend dx12 --output target/update.json
python benchmarks/update.py --validate benchmarks/results/v0.6.0/m1/windows-dx12/update.json
python benchmarks/cad.py --paired --reference --backend dx12 --output target/cad.json
```

The first command checks structural limits and correctness. Numeric latency is diagnostic for B1. The paired command alternates launch order across five pairs and writes both summaries and sample files. Its exit code reflects the working build’s assessment limits. Expect exit 1 until the outstanding selection, toggle and picking targets pass.

**Shared signal.** Each process mounted independent effects, read the same source twice per effect, switched a second dependency between two sources and wrote the shared signal twice before each flush. It also tested writes to the inactive source, unchanged subscriptions, a write before retiring half the observers, then removal of the survivors. Every flush checked the exact callback order. All runs had one callback per affected observer, balanced subscriptions and no callback after unmount.

| Initial observers | Work with all live | Work with half live | Batch p95, all live | Batch p95, half live |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 4,620,422 | 2,307,922 | 0.3576 ms | 0.2206 ms |
| 2,000 | 9,241,422 | 4,616,422 | 0.8226 ms | 0.3747 ms |
| 5,000 | 23,104,422 | 11,541,922 | 1.8764 ms | 1.0655 ms |
| 10,000 | 46,209,422 | 23,084,422 | 5.1616 ms | 1.6951 ms |

Work counts sum inspected, added and removed dependency slots during 32 warmups, 256 measured batches and the following queued removal. The separate stable-dependency check sits outside these counts. The largest doubling ratio was **2.0003×** against 2.5×. CPU intervals run from the first write through flush. Per-effect cleanup times are nested within them. For 10,000 observers, cleanup averaged 0.750 ms per batch at the median across processes. The structural gate uses work counts because timing noise can dominate a single batch.

**Damage isolation.** Five fresh processes on the Windows DX12 reference machine used the original 40,414-node tree, the 800 × 720 drawing with 10,000 retained rectangles, and an extra 240 px panel with a focused width field and a static vector icon. The pointer stayed outside the drawing. The offscreen view had no blinking timer. The timed interval includes the signal write, refresh, native accessibility invalidation check and scene construction. Rendering and pixel readback were separate. The median run p95 was 0.0276 ms for pan and 21.8519 ms for selection.

| Instrumented work | 288 pans in each process | One forced refresh of the same view |
| --- | ---: | ---: |
| Restyled nodes | 0 | 40,419 |
| Projected layout nodes | 0 | 10,110 |
| Editor scans | 0 | 1 |
| Accessibility ID visits | 0 | 40,421 |
| Layout passes | 0 | 1 |
| Repainted nodes and fragments | 0 | 716 |
| Patched drawing slots | 288 | 0 |

Mean camera refresh time was 4.94 µs per frame at the median across processes. The forced control took 217.95 ms at the median, including 31.27 ms of projection. This deliberately invalidated control is distinct from ordinary 0.5.0 refresh. There were zero paragraph shapes or reflows, raster glyph bytes or Slug glyph/path bytes during pan. Explicit comparison with a forced refresh preserved the stationary hit, caret, semantic nodes and all RGBA pixels. A simultaneous width change and pan rebuilt the field, patched the drawing and touched zero tree nodes in the style, projection, semantic and paint trace. The mixed frame also matched forced-refresh pixels.

**Differential replay.** Each run also used [two independent 360 × 200 fixtures](../tools/cad/replay.rs), one with retained updates and one with full cascade, Taffy invalidation, projection and control discovery. The smaller fixture makes per-step comparison practical. The large tree is measured separately above. Seed `0x0600` controls pan, scroll, hover and viewport values. Every 100 steps include 84 camera changes and 16 discontinuities. The latter cover resize, scroll, hover, overlapping popup open/close, focus reveal, IME preedit/cancel, clipping and transform changes, capture and blur, rejected nested keys, repair, unmount and text replacement.

The replay compared stable node identities by first-seen ordinal within each document, current focus, capture, popup, editor state, IME area, scroll offsets, four hit points, canvas picks and cursors after every step. After each discontinuity and every 100th step it compared the AccessKit focus and complete node list at 1.5× and the exact output pixels from two independent DX12 renderers at 1×. All 50,000 steps and 8,500 checkpoints passed. See the [per-run counters, samples and environment](results/v0.6.0/m1/windows-dx12/update.json).

### Paired M0 controls

The paired assessment reuses the short M0 sampling schedule for compatibility. The B1 profile above uses the longer M1 sampling schedule. Both use nearest-rank within-run percentiles followed by the median across runs. The interactive CPU intervals omit GPU wait and presentation.

Each series consists of five alternating pairs on the same Windows DX12 hardware, with the features, cache state and workload in [Fresh distributions](#fresh-distributions). The first M1 build was `cc6caf826e4b+93efb5fcaf342555`. After a fix to accessibility invalidation on option scrolling, the repeat used the final B1 build `cc6caf826e4b+79ab979d7fd54d22`. Both controls used clean exports of `9c0c4f1`. The table reports median run p95 in milliseconds. A dash marks a diagnostic series.

| Operation | First 0.5.0 | First M1 | Repeat 0.5.0 | Repeat M1 | p95 limit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Pan, 0 hidden | 0.6800 | 0.0103 | 0.6917 | 0.0080 | 2 |
| Pan, 1k | 3.4085 | 0.0119 | 3.3108 | 0.0082 | 2 |
| Pan, 10k | 45.0183 | 0.0083 | 45.0673 | 0.0113 | 4 |
| Select, 1k | 4.7863 | 1.9561 | 4.2648 | 1.7862 | — |
| Select, 10k | 104.7817 | 24.2163 | 102.5439 | 20.8924 | 8 |
| Toggle 10 children, 1k | 17.6453 | 5.4342 | 17.2426 | 5.1574 | — |
| Toggle 100 children, 10k | 1,238.7439 | 249.2085 | 1,124.7091 | 246.8925 | 16 |
| Flush, 0 hidden | 0.0145 | 0.0313 | 0.0139 | 0.0183 | — |
| Flush, 1k | 0.8162 | 0.2256 | 0.8111 | 0.2307 | — |
| Flush, 10k | 57.6284 | 3.2210 | 57.7719 | 2.5824 | — |
| Square, 0 px | 0.0018 | 0.0018 | 0.0020 | 0.0018 | — |
| Square, 3 px | 0.6037 | 0.6223 | 0.5971 | 0.5984 | — |
| Circle, 0 px | 0.0015 | 0.0018 | 0.0014 | 0.0020 | 0.05 |
| Circle, 3 px | 3.7831 | 4.1497 | 3.7129 | 3.7729 | 0.5 |

**Verdict.** All correctness checks passed with the original 40,414-node tree and 40,418-node two-pane view. M1 met seven of ten timing limits in both series, including all three pan p99 limits. No run met the remaining three p95 limits. Selection and disclosure belong to M2. The 3 px circle query remains open for M3. Its initial 9.69% slowdown dropped to 1.62% on repeat.

**Regression follow-up.** Two small costs increased by more than 5% twice. In the repeat, flush with no hidden leaves rose 4.4 µs. Separate stage p95s rose from 0.6 to 1.0 µs for the write and 13.3 to 17.3 µs for flush. This case still updates 100 groups and includes dependency instrumentation. Check the cost without per-edge profiling during M2. Exact circle queries rose 0.6 µs, with overlapping run p95 ranges of 1.3–2.6 µs and 1.3–3.4 µs. The picker code was unchanged. Recheck that variance with longer samples during M3. Neither increase approaches a frame budget in isolation. Both need resolution before B9 sign-off.

- First series · [0.5.0](results/v0.6.0/m1/windows-dx12/cad.baseline.json) · [raw 0.5.0](results/v0.6.0/m1/windows-dx12/cad.baseline.samples.json) · [M1](results/v0.6.0/m1/windows-dx12/cad.json) · [raw M1](results/v0.6.0/m1/windows-dx12/cad.samples.json)
- Repeat · [0.5.0](results/v0.6.0/m1/windows-dx12/repeat.baseline.json) · [raw 0.5.0](results/v0.6.0/m1/windows-dx12/repeat.baseline.samples.json) · [M1](results/v0.6.0/m1/windows-dx12/repeat.json) · [raw M1](results/v0.6.0/m1/windows-dx12/repeat.samples.json)

## B2. Pan beside the tree

Repeat the baseline pan with 0, 1k, 10k and 100k hidden leaves in the new explorer. Use 100 groups through 10k and 1,000 groups of 100 for 100k. Keep the canvas geometry, viewport, scroll origin and number of rows in the viewport fixed. Reverse at 100 px so the drawing stays visible. Outside the timed interval, check that each sample changes the scene transform and places the expected grid cell under a known test point.

| Loaded leaves | Pan CPU p95 | Pan CPU p99 |
| --- | ---: | ---: |
| 0 and 1k, each | 2 ms | 4 ms |
| 10k | 4 ms | 8 ms |
| 100k | 5 ms | 10 ms |

Repeat with an accessibility subscriber and a stationary pointer outside the canvas. Include semantic diff generation in that run and report it separately. Apply the same ceilings. No sidebar rows should mount or unmount during pan.

## B3. Assembly operations

Keep 24 px rows, 720 px of viewport height and three overscan rows on each side. A partial row can bring the total to 37. Permit one pinned editor or focused row and cap simultaneous mounted rows at **38**. Cap the reference explorer’s DOM subtree at **512 nodes**. Include spacers, decorations and any pinned row. Count logical model and search-index storage separately.

| Action through display-list construction | 10k p95 | 100k p95 |
| --- | ---: | ---: |
| Alternate two visible selections | 8 ms | 10 ms |
| Expand or collapse one 100-child group | 16 ms | 20 ms |
| Scroll one row or a fractional row | 4 ms | 5 ms |
| Reveal a distant key and focus its row | 12 ms | 20 ms |
| Apply a filter and show the first correct result | 50 ms | 100 ms |

Time expansion and collapse separately. For scrolling, open enough groups for continuous scrolling. Include reversals, first/last jumps and an unchanged mounted range. A fractional move within the same range creates no row. For filtering, alternate a single match, a 10% match and no matches. Measure from accepted keystroke to the first correct display list including scheduled work and debounce. Limit any single UI-thread slice of a long search to 8 ms. Late results cannot replace newer ones.

Repeat selection, disclosure and scroll with accessibility updates enabled. Verify keys, range anchors, selected count, focus, scroll offsets and announced positions against a simple reference model. Record cold mount and model construction separately. At 100k the median time from an already constructed forest to a usable first list must be ≤ 250 ms. Lazy worker I/O has its own clock.

### M2 verification

**B2 and B3 passed on 15 December 2026.** The [raw data and per-run percentiles](results/v0.6.0/m2/windows-dx12/assembly.json) cover build `413fd55c2c8a+df71170f8656fbf3`. Windows 11 build 26300, Ryzen 5 5600X, RTX 4060 DX12 driver 32.0.16.1088, Rust 1.100.1, release, default features plus `devtools` and `headless`, Inter at 1×. The host retained its OS and driver caches. All five independent processes met every applicable limit. No timing threshold changed.

Run the [explorer benchmark](assembly.py) from the workspace root with cached dependencies. Run the frozen client separately to compare like-for-like behavior on the original widget.

```sh
python benchmarks/assembly.py --reference --backend dx12 --output target/assembly.json
python benchmarks/assembly.py --validate benchmarks/results/v0.6.0/m2/windows-dx12/assembly.json
python benchmarks/cad.py --paired --reference --backend dx12 --output target/cad.json
```

The [adapter](../tools/cad/assembly.rs) adds a case to a temporary copy of the [frozen client](../tools/cad/probe.rs). It replaces `Tree::new` and `tree` with `Explorer::new` and `explorer`, reacquires temporary row IDs by key and checks the mounted window. The 0–10k inputs keep Working, Base, Cap, groups 10–109 and leaves starting at 1000. At 100k the last ten of 1,000 group keys use 110990–110999 to avoid collisions with the unchanged part keys. The larger case has 100 children per group. The original tree remains a separate compatibility control.

Each process performed 32 warmups followed by 256 measured actions per size, operation and accessibility mode. The tables show medians of nearest-rank run percentiles in ms. All 51,200 measured actions were checked outside the timers. CPU intervals end at display-list construction. The accessibility variant includes checking for changes and generating the AccessKit update when needed. The DX12 adapter is identified outside the timed loop. GPU execution, presentation and native screen-reader latency are outside B2 and B3.

#### B2 results

| Hidden leaves | p95 | p99 | AccessKit p95 | AccessKit p99 | p95 / p99 limits |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 0 | 0.0023 | 0.0024 | 0.0023 | 0.0024 | 2 / 4 |
| 1,000 | 0.0032 | 0.0046 | 0.0049 | 0.0052 | 2 / 4 |
| 10,000 | 0.0032 | 0.0049 | 0.0032 | 0.0032 | 4 / 8 |
| 100,000 | 0.0032 | 0.0032 | 0.0032 | 0.0033 | 5 / 10 |

The 1,200 × 720 view included the 400 px explorer and 800 px drawing with the same 10,000 rectangles. Each step moved one pixel and reversed at 100 px. The accessibility run held the pointer at (120, 54) and published the initial semantic tree. All 11,520 steps including warmups changed the instance transform, placed the expected cell under its probe point and kept the same 33 row IDs at offset zero. There were no layout projection visits.

#### B3 results

| Action | 10k p95 | 10k AccessKit | 100k p95 | 100k AccessKit | Limits 10k / 100k |
| --- | ---: | ---: | ---: | ---: | ---: |
| Select Base or Cap | 0.3041 | 0.3484 | 0.2979 | 0.4185 | 8 / 10 |
| Expand 100 children | 1.6171 | 1.5961 | 1.5798 | 1.6155 | 16 / 20 |
| Collapse 100 children | 1.5202 | 1.5615 | 1.5388 | 1.6602 | 16 / 20 |
| Scroll one row, including reversals | 0.8279 | 0.8898 | 0.8569 | 0.9572 | 4 / 5 |
| Fractional scroll in the same range | 0.1841 | 0.2604 | 0.1830 | 0.2461 | 4 / 5 |
| Jump between first and last | 2.2339 | 2.1392 | 2.0519 | 2.1461 | 4 / 5 |
| Reveal distant key and focus | 2.2050 | — | 2.9376 | — | 12 / 20 |
| Filter to one match | 0.2819 | — | 1.1355 | — | 50 / 100 |
| Filter to 10% of leaves | 2.4248 | — | 5.7070 | — | 50 / 100 |
| Filter to no matches | 0.3673 | — | 2.5081 | — | 50 / 100 |

A dash means the protocol did not request a separate accessibility timing for that action. The replay opened eight groups for scrolling. It compared mounted keys with an independent preorder, checked every mounted row’s bounds and scroll offset, and verified the cursor, anchor, selection, expansion and announced logical positions. Fractional moves between 2.5 and 9.5 px preserved all row handles. At both sizes the peak was **37 rows and 41 DOM nodes** including the root, keyed fragment and two spacers. Departing rows retire before replacements mount. The rename editor replaces one row. The limits are 38 rows and 512 nodes.

The search clock starts when the accepted query is passed to the controller. There is no debounce. It includes dispatch, worker execution, result delivery, application and the first correct list. The worker alternated the last part’s full name, `0-` and `Absent`. Search dispatch and result application took at most 3.5088 ms at 10k and 0.2320 ms at 100k. From worker return through display-list construction the longest intervals were 6.8655 and 3.5535 ms. Both stayed under the 8 ms UI slice ceiling. The driver waits for each result between slices. The [desktop example](../examples/assembly/main.rs) delivers results through a window message.

| Loaded leaves | Model construction median | First list median | Forest payload bytes | Lowercase search bytes |
| --- | ---: | ---: | ---: | ---: |
| 10,000 | 2.1364 ms | 1.7627 ms | 2,185,598 | 98,804 |
| 100,000 | 23.7015 ms | 1.8291 ms | 17,727,086 | 1,087,904 |

The table covers first use in the five workload processes. In ten additional fresh 100k processes, construction took **24.0441 ms median**, 24.8564 ms maximum. The already built forest reached its first usable list in **2.4064 ms median**, 2.6793 ms maximum, against 250 ms. Font and application setup sit between these two clocks. Storage estimates use record and map capacities plus owned label and lowercase buffers. They exclude allocator overhead, the projection, application state and transient worker snapshots. The delayed provider’s 350 ms simulated I/O is exercised separately in the desktop smoke test.

#### Compatibility and regression checks

The [B1 replay](results/v0.6.0/m2/windows-dx12/update.json) passed 50,000 steps and 8,500 checkpoints. Doubling the observers took at most 2.0003× the dependency work. With the original tree and a focused editor, pan and selection took 0.0317 and 24.6713 ms p95.

The original widget mounts every part. Five alternating pairs of the frozen client passed the correctness checks. The timing check returned a failure for three of ten limits. Results below are median p95 in ms. Compare the [0.5.0 report](results/v0.6.0/m2/windows-dx12/cad.baseline.json) and [raw samples](results/v0.6.0/m2/windows-dx12/cad.baseline.samples.json) with the [M2 report](results/v0.6.0/m2/windows-dx12/cad.json) and [raw samples](results/v0.6.0/m2/windows-dx12/cad.samples.json).

| Frozen client | 0.5.0 | M2 | Decision |
| --- | ---: | ---: | --- |
| Pan beside 10k leaves | 42.6610 | 0.0082 | Passed 4 ms |
| Select at 10k | 101.8003 | 19.6258 | Missed 8 ms. Use the explorer for large trees |
| Toggle at 10k | 1,146.6712 | 228.2916 | Missed 16 ms. Use the explorer for large trees |
| Flush at 10k | 60.7470 | 2.2553 | Diagnostic only |
| Pick at 3 px among 10k circles | 3.7071 | 3.7123 | Missed 0.5 ms. Keep open for M3 |

The [DX12 release suite](results/v0.6.0/m2/windows-dx12/release.json) passed with 199 metrics and 12 editor samples. The 100k list peaked at 52 nodes and 566,737 retained heap bytes. Canvas draws stayed at 32 and idle submissions at zero. Static first paint took 663.9695 ms and the gallery binary occupied 13,442,048 bytes. The [legacy replay](results/v0.6.0/m2/windows-dx12/legacy.json) passed five CPU and five two-window trials covering 250 native presentations. The full release qualification, including clean and incremental build timings, remains scheduled for M10.

#### Short operations with and without counters

In the frozen run, flushing a selection with zero hidden leaves rose from 14.4 to 17.7 µs p95. Exact square and circle picks rose from 1.6 to 1.8 µs and 1.5 to 2.2 µs. All three exceeded the 5% investigation threshold. To check the impact of profiling, run `python tools/cad/controls.py --output target/controls.json`. The [diagnostic](../tools/cad/controls.py) extends a temporary copy of those cases to 32 warmups and 256 checked samples, with five pairs per feature configuration. It preserves the selection and picking clocks. An [initial run](results/v0.6.0/m2/windows-dx12/controls.json) overlapped other checks. The [isolated repeat](results/v0.6.0/m2/windows-dx12/controls.quiet.json) after all builds and tests finished gave these median p95 values in µs.

| Operation | 0.5.0 with counters | M2 with counters | 0.5.0 without | M2 without |
| --- | ---: | ---: | ---: | ---: |
| Select and flush, zero hidden leaves | 14.2 | 19.4 | 21.9 | 14.4 |
| Exact square pick | 1.6 | 1.7 | 1.6 | 1.5 |
| Exact circle pick | 1.5 | 1.6 | 1.6 | 1.6 |

The profiled flush stage alone rose from 13.6 to 18.3 µs. The selection write went from 0.6 to 1.1 µs. The profiled build counts dependency work on each edge and records cleanup time. Without `devtools` none of the three combined intervals regressed in this series. The unprofiled baseline flush varied from 14.1 to 29.6 µs across runs, so the observed difference does not establish a speedup. The profiled exact picks differ by 0.1 µs with overlapping ranges. Keep the profiled costs visible for B9 and recheck exact picks alongside the M3 changes. These diagnostic results do not supersede any reference timing.

## B4. Geometry and precision

Use the original circle grid and a 100k grid of 1,000 columns by 100 rows. Test 0, 3 and 6 logical px tolerance separately. Include center hits, near-edge hits and misses. Time the first index build separately from warm queries, and report peak index memory.

| Query | Required warm CPU p95 |
| --- | ---: |
| 10k circles, exact | 0.05 ms |
| 10k circles, 3 or 6 px | 0.50 ms |
| 100k circles, each tolerance | 1.50 ms |
| 100k grid, crossing or enclosed marquee covering 100 cells | 4 ms |

Compare against an exhaustive reverse-order query for at least 10,000 seeded cases spanning holes, partial overlap, transformed clips, invisible groups, retained instances, screen handles, strokes, negative scales and shear. Validate candidate completeness, final order and exact boundary behavior. A fully overlapping scene is a separate worst-case report with mandatory correctness. No missing eligible key, false final hit or stale result is acceptable. Reusing a layer across 1,000 pans must not rebuild its index.

Use model origins at 0 and ±10⁹ units with 0.001-unit local details. Test scales from 10⁻³ to 10³ logical px per model unit, 1×, 1.5× and 2× device scale, and 1,000 paired zoom-in/out operations. For points in the viewport require model → window → model reprojection error ≤ 0.01 logical px and ≤ 0.25 physical px anchor drift over the full sequence. Compare equivalent locally rebased renders within one physical pixel. Check the selected key where adjacent details are at least two physical pixels apart. Invalid inverses must leave the camera unchanged.

### M3 verification

**B4 passed on 15 December 2026** with build `d8eb4b750319+f6c2a834e081788a`. The
[recorded inputs, samples and per-process statistics](results/v0.6.0/m3/windows-dx12/geometry.json)
cover five fresh release processes on Windows 11 build 26300, AMD Ryzen 5 5600X,
Balanced power, RTX 4060 DX12 driver 32.0.16.1088, Rust 1.100.1, defaults plus
`devtools` and `headless`. OS and driver caches were retained. Timings cover CPU
queries, with separate offscreen GPU comparisons for precision and recovery.

```sh
python benchmarks/geometry.py --reference --backend dx12 --output target/geometry.json
python benchmarks/geometry.py --reference --validate benchmarks/results/v0.6.0/m3/windows-dx12/geometry.json
```

The [runner](geometry.py) builds an offline [facade consumer](../tools/cad/geometry.rs).
Each of the 23 series used 32 warmups and 256 measured queries in each process.
All 29,440 timed results were checked outside their intervals. Each of the 20
budgeted series met its p95 limit in **all five runs**. Values in the next
two tables are medians of per-process nearest-rank percentiles, in milliseconds.

#### B4 point queries

| Circles | Tolerance | Center p95 | Near edge p95 | Miss p95 | Limit per case |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 10,000 | 0 px | 0.0015 | 0.0013 | 0.0010 | 0.05 |
| 10,000 | 3 px | 0.0012 | 0.0010 | 0.0010 | 0.50 |
| 10,000 | 6 px | 0.0012 | 0.0027 | 0.0031 | 0.50 |
| 100,000 | 0 px | 0.0090 | 0.0086 | 0.0133 | 1.50 |
| 100,000 | 3 px | 0.0084 | 0.0079 | 0.0083 | 1.50 |
| 100,000 | 6 px | 0.0082 | 0.0100 | 0.0188 | 1.50 |

The grid uses 100 rows and 100 or 1,000 columns. Each cell is 16 × 16 logical
pixels with a radius-4 circle at its center, recorded at 0.01 approximation
tolerance. Visit key `(7919 × i + 23) mod count` starting with warmup zero.
Edge offsets are (3.75, 0), (6.75, 0) and (6.8, 6.8) respectively. The diagonal
avoids the adjacent circle at 6 px. Misses use (8, 8) for all tolerances.

#### B4 area and overlap queries

| Scene and query | p50 | p95 | p99 | p95 range | p95 limit |
| --- | ---: | ---: | ---: | ---: | ---: |
| 100k crossing | 0.2345 | 0.3016 | 0.3852 | 0.2807–0.3877 | 4 |
| 100k enclosed | 0.2395 | 0.3287 | 0.4026 | 0.3227–0.3923 | 4 |
| 10k coincident, frontmost | 0.0003 | 0.0003 | 0.0003 | 0.0003–0.0005 | — |
| 10k coincident, cycle all | 2.0686 | 2.3748 | 2.6938 | 2.3023–3.3616 | — |
| 10k coincident, miss all | 4.0097 | 4.2865 | 4.6543 | 4.2517–5.0355 | — |

Marquees visit 10 × 10 cells starting at column `73i mod 991` and row
`43i mod 91`. Alternate a full 160 × 160 box with a 5 px inset on all sides.
Crossing returns 100 keys in reverse order. Enclosure alternates 100 and 64.
For the adversarial scene all 10,000 keys use the same circle. At 3 px the
center returns key 9999 first and cycling returns every key back to zero.
The (6.5, 6.5) miss survives every bounds check and forces 10,000 outline tests.
Only correctness is mandatory for this separate scene. High overlap still
costs linear work.

#### B4 index and correctness

| Circles | First index median | Maximum | Peak block allocation |
| ---: | ---: | ---: | ---: |
| 10,000 | 0.1202 ms | 0.1244 ms | 25,000 bytes |
| 100,000 | 1.7494 ms | 2.0865 ms | 250,000 bytes |

The index clock starts after recording and retention. The flat grid uses one
boxed array of 16-entry block bounds with no auxiliary index tree. The byte
count measures that allocation’s payload, excluding allocator metadata, paths,
paint commands and result buffers. Each process instanced the same layer across
1,000 pans per grid and checked the hit every time. The
[core test](../crates/silvan-core/src/canvas/hits.rs) also checks that the
index address stays fixed through 1,000 changes in the outer transform.

The [oracle](../tools/cad/oracle.rs) replayed the same seed `0x0600` in each
process. Each run checked the following cases with **zero disagreements**.

- 10,000 point queries compared indexed first and all hits with an exhaustive
  reverse paint traversal. The reference shares the vector path predicates
  and computes transforms, rectangular tests, clip eligibility and ordering
  independently. It recorded 12,547 ring, 8,528 expanded stroke, 3,679 rectangle
  and 644 screen handle hits. Three retained instances included reflected and
  sheared transforms, a 0.125-unit clip, a holed mask, transparent paint,
  a zero-opacity group and a singular transform.
- 10,000 marquee queries checked both policies against all 144 transformed
  rectangles and triangles with independent convex polygon clipping. There were
  70,094 crossing and 3,863 enclosed hits. Every point and area result appeared
  in its candidate list in order, including multiplicity.
- The [integration tests](../tests/canvas/picking.rs) cover repeated keys,
  reordering, replacement, half-open rectangles, curved clips, edge contact,
  thin intersections, disconnected islands and cancelled contours. The
  [vector tests](../crates/silvan-vector/src/coverage.rs) also check a clipped
  lens and a sheared ellipse.

#### B4 precision and recovery

The [precision replay](../tools/cad/precision.rs) used 63 combinations per
process. Model origins were (0, 0), (+10⁹, −10⁹) and (−10⁹, +10⁹), with seven
decade scales from 0.001 to 1,000 logical px per unit and device scales 1×,
1.5× and 2×. Each 128 × 96 logical scene included 0.001-unit details. Only
relative coordinates were converted to single precision.

| Check | Worst observed across all runs | Required |
| --- | ---: | ---: |
| Round trip, including reprojection | 0.000122071 logical px | ≤ 0.01 |
| Anchor displacement after either half of 1,000 zoom pairs per combination | 0.000976563 physical px | ≤ 0.25 |
| Difference from origin-centered rendering | 0 physical px | ≤ 1 |
| Wrong key at eligible detail spacing | 0 of 144 checks per process | 0 |
| Invalid matrix accepted or camera changed | 0 | 0 |

Zoom factors alternated 1.1 and its reciprocal about the small feature.
All comparisons gave identical RGBA buffers. A separate recovery test dropped
the first renderer, created a second device from the retained scene and
verified identical pixels and the frontmost key on both sides of a clip.
This covers offscreen recreation. Live application surface recovery remains
part of B5.

#### M3 compatibility checks

Five alternating pairs of the frozen client passed every correctness check.
The 0.5.0 build came from `9c0c4f1`. Compare its
[report](results/v0.6.0/m3/windows-dx12/cad.baseline.json) and
[raw samples](results/v0.6.0/m3/windows-dx12/cad.baseline.samples.json)
with the [M3 report](results/v0.6.0/m3/windows-dx12/cad.json) and
[raw samples](results/v0.6.0/m3/windows-dx12/cad.samples.json).
The four warmups and original short series are unchanged. This provides a
direct comparison with the old picker independently of the longer B4 traces.

| Frozen query | 0.5.0 p95 | M3 p95 | Decision |
| --- | ---: | ---: | --- |
| Circle, exact | 0.0019 ms | 0.0014 ms | No increase |
| Circle, 3 px | 3.8354 ms | 0.0012 ms | Passed 0.5 ms |
| Square, exact | 0.0021 ms | 0.0014 ms | No increase |
| Square, 3 px | 0.6569 ms | 0.0012 ms | Diagnostic |
| Pan beside 10k leaves | 45.5995 ms | 0.0088 ms | Passed 4 ms |
| Select at 10k | 104.3147 ms | 21.5285 ms | Missed 8 ms on the persistent tree |
| Toggle at 10k | 1,279.6408 ms | 302.2927 ms | Missed 16 ms on the persistent tree |
| Flush with zero hidden leaves | 0.0147 ms | 0.0194 ms | Repeat with profiling disabled |

The comparison command exited with a timing failure on the persistent
tree. Eight of ten limits now pass. The two remaining misses belong to the
original widget whose row IDs must outlive scrolling and disclosure. Use the
[M2 explorer](../docs/collections.md#virtual-assembly-explorer) for large models.
The 3 px circle query that remained open after M2 now passes in the unchanged
client and in all three B4 input distributions.

The [B1 replay](results/v0.6.0/m3/windows-dx12/update.json) passed 50,000 steps,
8,500 checkpoints and the 2.5× work ceiling. The highest measured work ratio
was 2.0003×. The large persistent tree beside a focused editor measured
0.0274 ms p95 for pan and 22.9490 ms for selection. The
[B2 and B3 replay](results/v0.6.0/m3/windows-dx12/assembly.json) passed all
limits with a peak of 37 rows and 41 nodes. At 100k hidden leaves the virtual
explorer recorded 0.0032 ms p95 for pan, 0.3058 ms for selection, 1.5441 ms for
expansion and 1.5015 ms for collapse.

The [DX12 reference suite](results/v0.6.0/m3/windows-dx12/release.json) passed
with 199 metrics and 12 editor samples. The original list used 52 nodes and
566,737 retained heap bytes. Canvas draws stayed at 32 and idle submissions at
zero. Static first paint took 678.7052 ms. The gallery binary occupied
13,474,816 bytes. The [legacy replay](results/v0.6.0/m3/windows-dx12/legacy.json)
passed five CPU trials and five two-window trials with 250 presentations.
Clean build and incremental template timings remain part of release qualification.

#### M3 short-operation repeat

The [independent paired repeat](results/v0.6.0/m3/windows-dx12/controls.json)
used `python tools/cad/controls.py --output target/controls.json` after the
other verification jobs finished on 16 December. It extended each series
to 32 warmups and 256 samples across five alternating pairs. Values are
median p95 in µs.

| Operation | Profiled 0.5.0 | Profiled M3 | Normal 0.5.0 | Normal M3 |
| --- | ---: | ---: | ---: | ---: |
| Select and flush with zero hidden leaves | 23.3 | 22.6 | 14.1 | 10.6 |
| Exact square pick | 1.6 | 1.2 | 1.2 | 1.3 |
| Exact circle pick | 1.6 | 1.4 | 1.4 | 1.4 |

The 4.7 µs increase in the short profiled flush did not repeat. Exact circle
picking matched the baseline without profiling. The normal square measurement
rose 0.1 µs with overlapping run ranges of 1.1–1.4 µs and 1.1–1.9 µs. The
profiled measurements went in the other direction in both series. Track the
small variation with B9. No historical limits changed.

## B5. Live views

Start with one visible view, then register a second producer after presentation. Exercise sizes from 320 × 240 to 1,920 × 1,080 physical px. Run 100 create, detach, resize, re-dock and retire cycles per process. Include a second offscreen device and a window that never samples the surface.

| Test | Required outcome |
| --- | --- |
| Late registration | No device replacement. One successful factory invocation per participating device and registration. First usable frame from a warm, precompiled producer ≤ 100 ms p95. Measure pipeline creation separately. |
| Shared and independent views | Matching consumers reuse a result. Unrelated windows submit zero frames. Moving one view must not resize another independent view. |
| Worker burst | Queue 480 invalidations before one draw. The consumer renders the latest revision once. A fully clipped target stays pending until visible. |
| Invalid extent and factory error | Oversize rejection preserves the document. A valid retry succeeds. A failed late factory cannot invalidate other registrations. |
| Retirement and recovery | After completion and explicit collection, no retired binding, outstanding capture or live retired producer remains. Recreate the device five times. Each surviving factory runs once per new device and pixels and picks match. |

Use the [surface tests](../tests/canvas/surfaces.rs) to compare the center, a one-pixel edge and clip boundaries before and after scale changes. Verify a failed teardown or stale callback cannot draw into a recycled view.

### M4 verification

**B5 passed on 16 December 2026.** The [five-process report and raw traces](results/v0.6.0/m4/windows-dx12/live_views.json) cover working build `30651937c09e+79ae39427f54de5b`. Each process warmed up 32 full cycles, then measured 100. All five p95s met the 100 ms limit. The slowest of 500 timed presentations took 18.2146 ms.

| Registration to native presentation | Median across runs | Run range |
| --- | ---: | ---: |
| p50 | 17.0190 ms | 16.9803–17.0966 ms |
| p95 | 17.5337 ms | 17.4501–17.6279 ms |
| p99 | 17.6545 ms | 17.5507–18.0428 ms |

The [native replay](../examples/live_views/replay.rs) runs on the public facade. The reference host used Windows 11 build 26300, Balanced power, Ryzen 5 5600X, RTX 4060 DX12 driver 32.0.16.1088, 1,680 × 1,050 at 59 Hz, 1.5× scale, Rust 1.100.1, release defaults plus `devtools,headless`. The main window measured 640 × 240 logical and 960 × 360 physical pixels. The offscreen reader used 1×. OS and driver caches stayed warm. B5 uses a deterministic cycle sequence. It has no randomized geometry.

The interval starts before registration and ends at the desktop host’s first successful presentation of that ID. It includes factory binding, target allocation, depth and pick passes, compositing and submission. It excludes synchronous readback. The host timestamps the return from presentation. Physical scanout is outside the measurement. The [producer](../examples/live_views/producer.rs) builds color and ID pipelines once per device. First-device construction took a median 9.8538 ms offscreen and 9.4251 ms on the desktop. The run medians over all 12 device generations ranged from 8.1314 to 10.2093 ms. Separate GPU timestamps cover offscreen composition after resizing, excluding producer passes.

| Check | Observed in every process, including warmup |
| --- | --- |
| Late binding and sharing | The first camera and pipelines stayed live. Each of 132 temporary producers ran its factory once on the desktop device and once on the pre-existing export device. Two matching windows reused the result. Alternating a full-size view and thumbnail retained both extents. |
| Detach and re-dock | The recording moved between two open native windows. It started at 320 × 240 and retried at 640 × 480, 960 × 540, 1,280 × 720 or 1,920 × 1,080 physical pixels. The independent view kept its size and draw count. Dock layout and OS window placement belong to M6. |
| Invalidation | Each cycle queued 480 worker changes. The hidden recording did no work. A single draw used revision 480 on each device once visible. A later worker wake alone drove the final live draw. The unrelated window submitted zero frames through the cycles. Deliberate whole-device recovery follows this interval. |
| Failure and teardown | A closing window retired its ID during factory execution. A second factory failed locally on both devices. The original view still worked. All 132 oversized requests recovered on the same ID. Retirement preceded the final GPU wait. Collection left no live producer guards or outstanding pick readbacks. Duplicate removal and stale worker calls failed. |
| Depth, scale and recovery | A near bracket drawn before its base stayed on top. Camera motion changed the two integer picks from (42, 7) to (7, 42). Clips, the crosshair and premultiplied color matched. Five forced desktop replacements and five fresh export devices reproduced the picks and the complete offscreen image. Each surviving factory ran exactly 12 times including the initial devices. |

The [surface tests](../tests/canvas/surfaces.rs) also check a single-texel line at 1×, 1.25× and 2×, a per-device factory rejection, stale calls and lifetime after explicit collection. The interactive [example](../examples/live_views/main.rs) adds both cameras after a blank first presentation and exercises both single-sample color and four-sample resolve. The B5 timing uses four samples for both views to reuse the warm pipelines.

Run from the repository root on a native desktop. Supply the actual display mode. For a portable correctness run, omit `--reference` and select the backend. A portable zero in `composition_ns` means the optional timestamp was unavailable.

```sh
python benchmarks/live_views.py --reference --backend dx12 --display "1680x1050 59 Hz" --output target/live_views.json
python benchmarks/live_views.py --reference --validate benchmarks/results/v0.6.0/m4/windows-dx12/live_views.json
cargo run --locked --release -p silvan --example live_views --features devtools,headless -- --smoke
```

#### M4 regression checks

The [DX12 release suite](results/v0.6.0/m4/windows-dx12/release.json) passed 199 metrics and 12 editor samples. The original list retained 566,737 bytes with 52 live nodes. The canvas took 32 draws and idle submissions stayed at zero. Static first paint took 701.7417 ms. The gallery executable occupied 13,497,344 bytes. The [legacy replay](results/v0.6.0/m4/windows-dx12/legacy.json) passed five CPU trials and five two-window trials with 250 presentations.

The [editor runtime replay](results/v0.6.0/m4/windows-dx12/runtime.json) passed both close orders, 100 dynamic window cycles per order and the injected recovery failure. The idle peer stayed at zero submissions. In the mandatory-print case the [handler](../examples/editor_preview/runtime.rs) explicitly escalated a local rejection to terminate the group, preserving the fatal teardown check. The B5 replay handles a rejection locally and continues.

Five alternating pairs of the frozen client passed all correctness checks. See the [0.5.0 report](results/v0.6.0/m4/windows-dx12/cad.baseline.json) and [samples](results/v0.6.0/m4/windows-dx12/cad.baseline.samples.json) alongside the [M4 report](results/v0.6.0/m4/windows-dx12/cad.json) and [samples](results/v0.6.0/m4/windows-dx12/cad.samples.json). The first pairs overlapped compilation for other checks. Treat these compatibility timings as diagnostic. The B5 series ran separately. On the frozen producer the third readback after invalidation took a median 0.2396 ms on 0.5.0 and 0.2399 ms on M4. Both rendered the expected red, cached red and updated blue sequence.

The frozen comparison returned a timing failure on two of ten M4 limits. At 10k leaves the persistent tree measured 22.8853 ms p95 for selection and 317.6635 ms for a toggle. The budgets are 8 ms and 16 ms. Pan passed at 0.0084 ms. Keep the original tree for clients requiring persistent row identity and use the [virtual explorer](../docs/collections.md#virtual-assembly-explorer) for large models. The [B2 and B3 replay](results/v0.6.0/m4/windows-dx12/assembly.json) passed all its limits on the same build.

| Virtual explorer | Pan p95 | Select p95 | Expand p95 | Collapse p95 | Scroll p95 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 10k leaves | 0.0032 ms | 0.2771 ms | 1.6943 ms | 1.6461 ms | 0.9054 ms |
| 100k leaves | 0.0045 ms | 0.3119 ms | 1.7015 ms | 1.7308 ms | 0.8318 ms |

The [B1 update replay](results/v0.6.0/m4/windows-dx12/update.json) passed with a maximum work ratio of 2.0003× per doubling. The [B4 geometry replay](results/v0.6.0/m4/windows-dx12/geometry.json) passed all 20 timing limits and the precision and recovery checks. At 3 px tolerance, the largest median p95 across center, edge and miss was 0.0013 ms at 10k circles and 0.0084 ms at 100k.

#### M4 short-operation repeat

The frozen zero-hidden-leaf selection and flush rose from 13.9 µs p95 to 28.5 µs with profiling. [Five independent pairs against 0.5.0](results/v0.6.0/m4/windows-dx12/controls.json) repeated that increase. A [second comparison against M3](results/v0.6.0/m4/windows-dx12/controls-m3.json) used the same [control driver](../tools/cad/controls.py) with a clean archive of `3065193` as the comparison build. Both series alternated launch order and used 32 warmups and 256 operations per process. Values are median p95 in µs. The two M4 columns come from separate series.

| Operation | 0.5.0 | M4 paired with 0.5.0 | M3 | M4 paired with M3 |
| --- | ---: | ---: | ---: | ---: |
| Select and flush with profiling | 14.0 | 29.5 | 18.5 | 30.4 |
| Select and flush without profiling | 14.5 | 16.3 | 17.1 | 14.9 |
| Exact square pick without profiling | 1.6 | 1.2 | 1.2 | 1.2 |
| Exact circle pick without profiling | 1.6 | 1.4 | 1.3 | 1.3 |

The profiled M3-to-M4 stage measurements put most of the increase in `try_flush` (17.4 to 28.7 µs) and 0.5 µs in the selection write. This CPU interval ends before scene creation. M4 leaves the tree and reactive implementation unchanged. The profiled path measures [effect cleanup and subscription work](../crates/silvan-core/src/reactive.rs) on every evaluation. The timings alone do not establish why that path varied. Without profiling, M4 rose 1.8 µs against 0.5.0 with overlapping run ranges and fell 2.2 µs against M3. No viewport timing limit or B1 work ceiling was missed. Keep the profiled increase open for B9. Before release sign-off, isolate counter and cleanup clock costs on a controlled build and resolve or explicitly accept the measured overhead.

## B6. Commands, docking and properties

| Workload | Timing ceiling | Correctness requirement |
| --- | ---: | --- |
| Dispatch one shortcut in 1,000 registered commands | 1 ms | Time key dispatch through invocation of a no-op handler. Zero duplicate actions, including repeat or chord cancellation. |
| Filter 1,000 commands or open a nested menu | 8 ms each | Include refresh and scene. Preserve enabled state, focus and keyboard traversal. |
| Resize a splitter in a 12-panel, eight-tab workspace | 8 ms | Include layout and scene. Correct logical size, clips, hit targets and release position on every frame. |
| Restore the same layout into existing windows | 50 ms | Include validation, mounting and scene. Report native window creation separately. |
| Edit one numeric draft in a 200-property grid | 4 ms | Include validation feedback and scene. Preserve composition and directed selection. |
| Apply one value to 100 selected parts | 16 ms | Include the in-memory update, history, inspector and scene. Check that failure is atomic and undo restores distinct values. |

Repeat with a non-English decimal locale and a mixed-value selection. Exclude external CAD solver and disk time from these UI targets. Inject a 500 ms worker delay separately and continue panning against B2 while the result is pending. Discard stale revisions and report the end-to-end completion time.

### M5 verification

The command portion of B6 passed on 16 December 2026 with build `2cddbdade491+3fd1e8b519801ba0`. The suffix identifies the working source and benchmark inputs. [Raw samples, hashes, trace and distributions](results/v0.6.0/m5/windows-dx12/commands.json) are retained with the [runner](commands.py) and [Rust workload](../examples/commands/bench.rs). Docking, restoration and property editing belong to M6 and M7.

| Command workload | p50 ms | p95 ms | p99 ms | Run p95 range in ms | Limit ms | Runs passing |
| --- | ---: | ---: | ---: | --- | ---: | ---: |
| Dispatch | 0.0246 | 0.0486 | 0.0550 | 0.0250–0.0503 | 1 | 5/5 |
| Filter and build scene | 0.9433 | 1.4716 | 1.5267 | 0.9290–1.4906 | 8 | 5/5 |
| Open submenu and build scene | 0.7202 | 1.0628 | 1.1189 | 0.7207–1.1140 | 8 | 5/5 |

**Protocol.** Windows 11 build 26300, Ryzen 5 5600X, Balanced power, RTX 4060 DX12 driver 32.0.16.1088, 1680 × 1050 at 59 Hz and 150% desktop scale. Rust 1.100.1, release, default features plus `devtools,headless`, Inter. The CPU fixture mounts the [command studio](../examples/commands/main.rs) controls in an 840 × 650 logical view at 1×. No native event queue, physical target, GPU, accessibility publication or presentation participates in these intervals. The hardware desktop check is separate. Five fresh processes kept OS caches warm. Each process warmed up each case 32 times, then recorded 256 samples. The table reports medians of per-process nearest-rank percentiles. Each case had to pass in at least four runs and at the median. All correctness checks include warmups.

- **Dispatch.** The registry contains 1,000 commands with distinct accelerators. Primary+G invokes ID 999. The handler only checks the ID and increments a counter. Timing includes key delivery, routing, the handler and input refresh. Each iteration then sends auto-repeat and cancels a shared chord prefix with Escape. Each process recorded exactly 288 invocations. No repeats or canceled chords fired.
- **Filter.** Entering Greek `δ` and pressing Backspace alternate between 10 and 1,000 matches. The search scans every entry and mounts up to eight keyed results. Timing includes editor input, the update and scene construction. Outside the timer, the probe checks the query and focus, then verifies that Down skips disabled ID 0 and selects ID 100 or 1 as appropriate.
- **Submenu.** Right opens an eight-item child of an already open menu. Timing ends after scene construction. The probe verifies the focused command, wraps from ID 1 to 7, returns to the parent with Left and checks the original opener on dismissal. Scene destruction, result checks and trace output are outside the timed scene operations.

Run from the workspace root with cached dependencies. Omit `--reference` on other machines to report local distributions without enforcing Windows limits.

```sh
python benchmarks/commands.py --reference --display "1680x1050 59 Hz at 150%, RTX 4060 DX12 driver 32.0.16.1088, CPU workload at 1x" --output target/commands.json
python benchmarks/commands.py --reference --validate benchmarks/results/v0.6.0/m5/windows-dx12/commands.json
python tests/test_cad_bench.py
```

#### M5 regression checks

Five alternating pairs of the frozen client passed correctness. See the [0.5.0 report](results/v0.6.0/m5/windows-dx12/cad.baseline.json) and [raw samples](results/v0.6.0/m5/windows-dx12/cad.baseline.samples.json) alongside the [M5 report](results/v0.6.0/m5/windows-dx12/cad.json) and [raw samples](results/v0.6.0/m5/windows-dx12/cad.samples.json). The candidate passed eight of ten limits. At 10k leaves the persistent tree still missed the 8 ms selection and 16 ms toggle targets, so the comparison returned a timing failure. Pan passed at 0.0081 ms p95. The [B1 replay](results/v0.6.0/m5/windows-dx12/update.json) passed, with a maximum work ratio of 2.0003× per doubling.

| 10k leaves, p95 in ms | Selection | Branch toggle or expansion | Collapse |
| --- | ---: | ---: | ---: |
| 0.5.0 persistent tree | 106.9469 | 1,291.5951 | Combined with expansion |
| M5 persistent tree | 21.2945 | 305.1165 | Combined with expansion |
| M5 virtual explorer | 0.3194 | 1.5293 | 1.5693 |

The [first B2–B3 series](results/v0.6.0/m5/windows-dx12/assembly.json) passed correctness, pan, selection, traversal and scrolling. One of 3,840 measured 10k filter frames exceeded the 8 ms maximum. Process 3, zero-based frame 70, applied the 24th measured `0-` query matching 10% of parts. The frame took 8.2745 ms. The larger of dispatch and application was 0.0062 ms. The end-to-end interval including the worker was 8.8419 ms. The recorded clocks do not isolate the cause of the spike. The 10k filter frame median p95 was 1.9022 ms.

An [independent five-process repeat](results/v0.6.0/m5/windows-dx12/assembly-repeat.json) on the same build passed all limits. Filter frame maxima were 4.8896 ms at 10k and 3.5639 ms at 100k. Keep the initial miss open for B9 and repeat the maximum check during release qualification. These are explorer filter timings. The B6 palette has a separate workload and p95 limit.

The [B4 geometry replay](results/v0.6.0/m5/windows-dx12/geometry.json) passed all 20 timing limits as well as the precision and recovery checks. The [B5 live viewport replay](results/v0.6.0/m5/windows-dx12/live_views.json) passed all five runs with a median p95 of 17.5225 ms against the 100 ms limit.

The [DX12 release suite](results/v0.6.0/m5/windows-dx12/release.json) passed 199 metrics and 12 editor samples. The original list retained 567,249 bytes with 52 live nodes. Canvas draws stayed at 32 and idle submissions at zero. Static first paint took 700.6262 ms. The gallery executable occupied 13,554,688 bytes. The [legacy replay](results/v0.6.0/m5/windows-dx12/legacy.json) passed five CPU and five two-window trials with 250 presentations. Both close orders, 200 dynamic window cycles and the recovery failure passed in the [editor replay](results/v0.6.0/m5/windows-dx12/runtime.json). The idle peer submitted no frames.

Reproduce with the commands for [B1 and the paired frozen client](#m1-verification), [B2 and B3](#m2-verification), [B4](#m3-verification), [B5](#m4-verification) and [B9](#b9-regression-controls). Use separate output paths for each run. The release suite used `--offline`. The editor and short-operation checks used `python tools/baseline/runtime.py --output target/runtime.json` and `python tools/cad/controls.py --output target/controls.json` with `WGPU_BACKEND=dx12`.

#### M5 short-operation repeat

The frozen selection and flush without hidden leaves rose from 14.0 µs to 17.3 µs p95 with profiling. The [independent replay](results/v0.6.0/m5/windows-dx12/controls.json) repeated the profiled increase. It ran five alternating pairs with 32 warmups and 256 samples per process using the [short-operation driver](../tools/cad/controls.py). Each cell is the median of five p95s in µs.

| Operation | 0.5.0 profiled | M5 profiled | 0.5.0 normal | M5 normal |
| --- | ---: | ---: | ---: | ---: |
| Selection and flush | 14.2 | 27.1 | 22.5 | 14.4 |
| Exact square pick | 1.6 | 1.3 | 1.5 | 1.3 |
| Exact circle pick | 1.7 | 1.3 | 1.4 | 1.4 |

The profiled flush stage alone increased from 13.6 to 25.5 µs p95. The corresponding unprofiled stage fell from 21.6 to 13.5 µs. The extra 12.9 µs in the profiled operation can affect developer measurements. The repeat showed no slowdown in normal builds. This workload ends before scene creation and does not dispatch commands. Keep the [M4 instrumentation follow-up](#m4-short-operation-repeat) open for B9.

### M6 verification

**B5 and the docking portion of B6 passed on 16 December 2026.** Build `741269bd242f+704dfe9b157494eb` ran on Windows 11 26300, Ryzen 5 5600X, Balanced power, GeForce RTX 4060 DX12 driver 32.0.16.1088, 1,680 × 1,050 at 59 Hz and 150% scale, rustc 1.100.1. The build suffix hashes working source and benchmark inputs. Each workload ran in five fresh release processes with default features, devtools and headless. OS and driver caches were retained. Each column gives the median of five per-process percentiles in milliseconds. The range spans all five p95s.

| Workload | p50 | p95 | p99 | p95 range | Limit | Passed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Splitter move | 0.8441 | 1.1210 | 1.3030 | 1.0367–1.4527 | 8 | 5/5 |
| Splitter release | 0.8406 | 1.0706 | 1.2415 | 1.0091–1.4648 | 8 | 5/5 |
| Existing host layout restore | 3.9742 | 5.9319 | 6.1770 | 5.7166–6.0416 | 50 | 5/5 |
| New inspector through presentation | 19.7432 | 22.4272 | 22.6970 | 21.8414–23.3390 | Separate clock | — |
| Live viewport registration | 17.0265 | 17.4994 | 17.6222 | 17.4338–17.6303 | 100 | 5/5 |
| Shortcut dispatch | 0.0235 | 0.0293 | 0.0438 | 0.0240–0.0472 | 1 | 5/5 |
| Palette filter | 0.8124 | 1.3676 | 1.4708 | 0.9242–1.4811 | 8 | 5/5 |
| Nested menu | 0.6484 | 1.0584 | 1.0826 | 0.6973–1.0883 | 8 | 5/5 |

**Workspace clock.** The [runner](docking.py) stores the [raw timings, source hashes and traces](results/v0.6.0/m6/windows-dx12/docking.json). The [Rust workload](../examples/workspace/bench.rs) uses 12 panels with eight drawing tabs at 1,080 × 640 logical pixels and 1×. After 32 warmups, each process times 256 pointer moves, 256 releases and 256 restores. Seed `0x0600` selects the splitter positions. The release moves another five pixels. Every step checks layout bounds, panel visibility, clipping, capture and hit targets. Both input clocks include refresh, layout and scene construction. After changing the ratio, restore parses and validates a versioned snapshot, mounts the full tree in the existing app configuration and produces a scene. It checks exact normalized text and geometry. These CPU clocks exclude disk access, GPU rendering and native window creation.

**Transfers.** After timing, each process performs 100 transfers with a real DX12 offscreen renderer. Both documents exercise 320 × 230 logical pixels at 1× and 2×. The trace identifies the panel and physical extent for each cycle. Assertions cover single ownership, pixels, hit tests, physical AccessKit bounds, canceled composition, selection direction, focus, draft and normalized layout equality. Another five [native processes](../examples/workspace/native.rs) each reject a hidden destination after initialization and then open, present and retire 100 inspectors at the observed desktop scale of 1.5×. Native timing starts at the open request and includes first presentation, with the failed attempt excluded. Closing the child returns the editor to the parent. The last cycle closes the parent first. The [UI Automation test](../tests/workspace_uia.ps1) additionally checks a corrupt file, floating layout persistence, draft survival and a real close prompt. Mixed-scale physical monitor moves are still due in M10.

**Live views and commands.** The [B5 replay](results/v0.6.0/m6/windows-dx12/live_views.json) now routes ownership through the dock. All 660 lifecycles including warmups round-tripped the layout, re-docked and retired the view. No unrelated frames or orphans were observed. The slowest timed registration took 19.1118 ms. Per-process median pipeline pair creation took 7.9551–8.2801 ms. The [B6 command replay](results/v0.6.0/m6/windows-dx12/commands.json) retained the [M5 workload](#m5-verification). The property workloads remain open for M7.

Run from the workspace root on a desktop. Supply the actual display mode and use the appropriate backend. Omit `--reference` for portable checks. To audit without a GPU, use `--validate` on the stored reports.

```sh
python benchmarks/docking.py --reference --backend dx12 --display "1680x1050 59 Hz at 150%, RTX 4060 DX12 driver 32.0.16.1088" --output target/docking.json
python benchmarks/live_views.py --reference --backend dx12 --display "1680x1050 59 Hz" --output target/live_views.json
python benchmarks/commands.py --reference --display "1680x1050 59 Hz at 150%, RTX 4060 DX12 driver 32.0.16.1088, CPU workload at 1x" --output target/commands.json
python benchmarks/docking.py --reference --validate benchmarks/results/v0.6.0/m6/windows-dx12/docking.json
python tests/test_cad_bench.py
```

#### M6 regression checks

The frozen client passed correctness in five alternating pairs. Compare the [0.5.0 report](results/v0.6.0/m6/windows-dx12/cad.baseline.json) and [samples](results/v0.6.0/m6/windows-dx12/cad.baseline.samples.json) with the [M6 report](results/v0.6.0/m6/windows-dx12/cad.json) and [samples](results/v0.6.0/m6/windows-dx12/cad.samples.json). M6 passed eight of ten original timing limits. The comparison returned a timing failure for two persistent-tree operations. Keep the control in the qualification suite and use the virtual explorer for large assemblies.

| Persistent tree at 10k leaves | 0.5.0 p95 | M6 p95 | Limit |
| --- | ---: | ---: | ---: |
| Selection | 100.4610 ms | 19.3865 ms | 8 ms |
| Branch toggle | 1,066.2742 ms | 227.9410 ms | 16 ms |
| Pan | 41.5551 ms | 0.0086 ms | 4 ms |

Every paired median p95 improved in this series. The profiled small-tree flush took 18.9 µs on 0.5.0 and 17.3 µs on M6. This run did not reproduce the increase seen in the [M5 repeat](#m5-short-operation-repeat). Retain that earlier result for B9.

The [B1 replay](results/v0.6.0/m6/windows-dx12/update.json) passed with a maximum work ratio of 2.0003× per doubling. The [B2 and B3 virtual explorer](results/v0.6.0/m6/windows-dx12/assembly.json) passed with 10k selection at 0.2377 ms p95 and expansion at 1.3428 ms p95. The slowest filter frames at 10k and 100k took 3.5043 and 3.5540 ms respectively, below the 8 ms ceiling. The [B4 geometry replay](results/v0.6.0/m6/windows-dx12/geometry.json) passed the timing, precision and recovery checks. The slowest median p95 among the 100k point-pick cases was 0.0105 ms.

The [DX12 release suite](results/v0.6.0/m6/windows-dx12/release.json) passed 199 metrics and 12 editor samples. Static first paint took 645.4482 ms. The gallery occupied 13,592,576 bytes. The original list used 567,249 retained bytes and 52 live nodes. Canvas draws stayed at 32 and idle submissions at zero. The [legacy client](results/v0.6.0/m6/windows-dx12/legacy.json) passed five CPU trials and 250 presentations across five pairs of windows. The [runtime replay](results/v0.6.0/m6/windows-dx12/runtime.json) passed both close orders with 100 dynamic cycles each, a stale save and a rejected open per order, plus the fatal recovery case. Resource counts returned to zero at exit.

Reproduce with the commands for the [paired frozen client and B1](#m1-verification), [B2 and B3](#m2-verification), [B4](#m3-verification) and [B9](#b9-regression-controls). Run the release suite with `--offline` and use `python tools/baseline/runtime.py --output target/runtime.json` with `WGPU_BACKEND=dx12` for the editor replay. Use separate output paths to retain the historical controls.

### M7 verification

**All B6 rows passed on 16 December 2026** on build `741269bd242f+4c9e61f278c646fa`. The suffix identifies the working source and benchmark inputs. Five fresh release processes per workload used the Windows 11 build 26300 reference machine with a Ryzen 5 5600X in Balanced mode, GeForce RTX 4060, DX12 driver 32.0.16.1088, 1,680 × 1,050 at 59 Hz, 150% scaling and rustc 1.100.1. All builds used default features with devtools and headless. OS and driver caches stayed warm.

The table reports the median of the five per-process percentiles in milliseconds and the full p95 range. Every timed ceiling passed in all five runs. See [property samples](results/v0.6.0/m7/windows-dx12/properties.json), [command samples](results/v0.6.0/m7/windows-dx12/commands.json) and [docking samples](results/v0.6.0/m7/windows-dx12/docking.json).

| CPU workload unless noted | p50 | p95 | p99 | p95 range | p95 limit |
| --- | ---: | ---: | ---: | ---: | ---: |
| Draft, point | 0.5857 | 0.9177 | 0.9845 | 0.8068–0.9454 | 4 |
| Draft, comma | 0.5804 | 0.6971 | 0.8565 | 0.6459–0.9687 | 4 |
| Apply, point | 0.7875 | 1.2911 | 1.3383 | 1.2769–1.3084 | 16 |
| Apply, comma | 0.7737 | 0.9661 | 1.1766 | 0.8889–1.3078 | 16 |
| Reject locked part, point | 0.6546 | 1.0469 | 1.0894 | 1.0421–1.0765 | 16 |
| Reject locked part, comma | 0.6397 | 0.8409 | 1.0225 | 0.7910–1.0629 | 16 |
| Shortcut dispatch | 0.0237 | 0.0295 | 0.0424 | 0.0255–0.0497 | 1 |
| Palette filter | 0.8113 | 0.9628 | 1.3573 | 0.9517–1.3859 | 8 |
| Nested menu | 0.6043 | 0.8770 | 0.9745 | 0.7293–1.0799 | 8 |
| Splitter motion | 0.8552 | 1.4229 | 1.4802 | 0.9890–1.4641 | 8 |
| Splitter release | 0.8493 | 1.4159 | 1.4538 | 0.9445–1.4467 | 8 |
| Restore layout | 3.3336 | 5.6669 | 6.1184 | 4.3138–5.7654 | 50 |
| Native open through presentation | 19.4214 | 22.6400 | 23.3381 | 21.7347–22.7980 | Separate clock |

**Mixed edit.** The [driver](properties.py) starts the [workbench replay](../examples/cad_workbench/bench.rs) at 1,080 × 660 logical pixels and 1×. Each of two documents has 10,000 parts and 200 properties in 25 categories. Eight properties mount per page. The first document selects keys 1000 through 1099 with 100 distinct starting widths. The second document stays at revision 0. The same trace runs with a declared decimal point and decimal comma.

Each process warms up 32 iterations, then records 256 per locale using seed `0x0600`. A draft replaces selected text with a length ending in a quarter millimetre. Alternate drafts add an incompatible angle. The clock includes input handling, feedback and scene construction. Directed selection, composition, cancellation and caret checks run outside the clock. Each Enter clock runs through scene construction. The first attempt encounters a locked plate, then unlocking permits a single 100-part update. Assertions compare every original value, the rejected draft, error, focus, revision, undo depth and idle document. One undo restores all distinct widths. Each locale ends at revision 576. The clock excludes disk access, external solvers, presentation and pixel readback.

**Delayed validation.** A separate 1,680 × 720 view adds a 480 px inspector to the B2 400 px explorer and 800 × 720 canvas with 10,000 retained rectangles. One worker waits 500 ms and returns an obsolete revision and a current request. The UI pans throughout, with 32 warmups and 256 measured pans, then continues until delivery. The access run includes semantic invalidation and publication when dirty, with a stationary pointer outside the canvas. Each pan verifies the transform, a grid cell, scroll origin and the same 33 mounted explorer IDs. No nodes were projected during the measured camera changes.

| Hidden leaves | Pan p95 | Pan p99 | With access p95 | With access p99 | B2 p95 / p99 limits |
| --- | ---: | ---: | ---: | ---: | ---: |
| 0 | 0.0039 | 0.0040 | 0.0038 | 0.0039 | 2 / 4 |
| 1,000 | 0.0047 | 0.0068 | 0.0047 | 0.0057 | 2 / 4 |
| 10,000 | 0.0047 | 0.0063 | 0.0047 | 0.0069 | 4 / 8 |
| 100,000 | 0.0048 | 0.0062 | 0.0047 | 0.0050 | 5 / 10 |

All 40 delayed completions rejected the stale request and committed the current one once. Request through updated scene took a median 501.7181 ms, with a range of 500.8152–502.6159 ms. The replay checked 24,473 camera changes, including warmups and continued panning. The initial trial revealed that pre-mount selection had scrolled two rows down. The published run explicitly reveals the first group and requires the original B2 scroll offset and row count.

Use the [M5 command method](#m5-verification) and [M6 docking method](#m6-verification) to rerun those cases. Run the following from the workspace root with the actual display information. Omit `--reference` on other machines.

```sh
python benchmarks/properties.py --reference --display "1680x1050 59 Hz at 150%, RTX 4060 DX12 driver 32.0.16.1088, CPU workload at 1x" --output target/properties.json
python benchmarks/properties.py --reference --validate benchmarks/results/v0.6.0/m7/windows-dx12/properties.json
python benchmarks/commands.py --reference --validate benchmarks/results/v0.6.0/m7/windows-dx12/commands.json
python benchmarks/docking.py --reference --validate benchmarks/results/v0.6.0/m7/windows-dx12/docking.json
python tests/test_cad_bench.py
```

#### M7 regression checks

The [B2 and B3 explorer replay](results/v0.6.0/m7/windows-dx12/assembly.json) passed in five fresh processes. Selection and expansion at 10k leaves measured 0.2843 and 1.5584 ms p95. The maximum filter frames were 3.1908 ms at 10k and 2.9817 ms at 100k. Both met the 8 ms maximum.

The [DX12 release suite](results/v0.6.0/m7/windows-dx12/release.json) passed 199 metrics and 12 editor samples. First paint took 584.0980 ms. The gallery occupied 13,614,080 bytes. The list retained 567,249 bytes with 52 live nodes. The canvas used 32 draws and idle submissions stayed at zero. The [legacy replay](results/v0.6.0/m7/windows-dx12/legacy.json) passed five CPU trials and 250 two-window presentations. The [runtime replay](results/v0.6.0/m7/windows-dx12/runtime.json) returned to zero resources after 100 dynamic cycles per close order and the injected recovery failure. Reproduce with the [explorer](#m2-verification) and [release](#b9-regression-controls) commands plus `python tools/baseline/runtime.py --output target/runtime.json` under DX12.

#### M7 paired command and docking checks

In the separate [M6](#m6-verification) and M7 runs the median p95 increased from 1.1210 to 1.4229 ms during splitter motion and from 1.0706 to 1.4159 ms on release. Both changes exceeded the [5% investigation threshold](#b9-regression-controls).

The [comparison driver](../tools/cad/compare_inspector.py) replayed the unchanged command and workspace examples in [five alternating pairs](results/v0.6.0/m7/windows-dx12/paired.json) on the same reference machine. The driver checked the M6 source kit digest, matching lockfiles and identical example sources. Both revisions use package version 0.5.0. A preliminary build with a shared Cargo output directory returned identical binaries and was discarded before timing. The recorded replay used isolated build directories and verified distinct executable hashes. Each fresh process warmed up 32 times and recorded 256 actions per case. These CPU measurements exclude native window creation.

| Workload | M6 median p95 ms | M7 median p95 ms | M6 p95 range ms | M7 p95 range ms | Ceiling ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Shortcut dispatch | 0.0255 | 0.0263 | 0.0239–0.0269 | 0.0244–0.0305 | 1 |
| Palette filter | 0.8524 | 0.8435 | 0.8441–1.0869 | 0.8253–1.0558 | 8 |
| Nested menu | 0.6909 | 0.6499 | 0.6329–0.7494 | 0.6259–0.7729 | 8 |
| Splitter motion | 0.9128 | 0.9172 | 0.8803–1.5343 | 0.9113–0.9688 | 8 |
| Splitter release | 0.9159 | 0.9041 | 0.8977–1.5114 | 0.8987–1.0703 | 8 |
| Restore layout | 3.4743 | 3.4967 | 3.3604–3.5044 | 3.3363–3.6716 | 50 |

All six workloads met their original limits in every pair. Splitter motion increased 0.5% and release decreased 1.3%. The independent series did not reproduce either increase above 5%. The largest relative increase was 3.1% for dispatch, equivalent to 0.8 µs. The earlier [M6 regression checks](#m6-regression-checks) remain part of B9.

Run with the trusted M6 source archive and its adjacent `SHA256SUMS` on the reference machine.

```sh
python tools/cad/compare_inspector.py target/m6-kit/dist/silvan-0.5.0/silvan-0.5.0-source.zip --display "1680x1050 59 Hz at 150%, RTX 4060 DX12 driver 32.0.16.1088, CPU workload at 1x" --output target/paired.json
```

### M8 input verification

**The input replay passed on 16 December 2026 with build `82fd8771c9ba+bc44212ba5722d4c`.** Pen, touch and trackpad input are experimental. Keep their automated replay and unit tests mandatory. Physical testing is deferred. M8 checks delivery, editing and recovery. The combined frame and latency measurements in B7 belong to the integrated workbench in M9.

The [driver](devices.py) launched the [workbench replay](../examples/cad_workbench/input_replay.rs) five times per decimal setting. Each run used a new release process, default features with devtools and headless, the embedded Inter font, two 10,000-part documents, 200 properties each and a 1,080 × 660 logical window at 1×. The host ran Windows 11 build 26300 on a Ryzen 5 5600X in Balanced mode with rustc 1.100.1. OS caches were warm. These are correctness traces without presentation, warmups or timing thresholds.

| Assertion per process | Result |
| --- | --- |
| Keyboard-only mixed edit | Selected 1000, 1002 and 1004, rejected the angle expression, applied 14.7 mm, restored 10, 10.2 and 10.4 mm and reapplied 14.7 mm. One undo entry and zero redo entries remained. Revisions were 3 and 0. |
| IME, focus and feedback | Search, rename and width passed cancellation, preedit, commit and undo. Logical candidate rectangles stayed inside the editors. AccessKit exposed all selected rows and the validation error. Live messages stayed unchanged across the stroke. |
| Pen and mouse | All 480 moves arrived in order with the expected pressure ramp, measured zero X tilt and unavailable Y tilt. Repeating an extra-button press and release invoked one action. An absolute mouse drag permitted coalescing. Escape restored the camera. |
| Gestures | The second contact canceled the first tool. Increasing separation from 8 to 16 px panned 4 px and zoomed 2×. Trackpad packets reversed both changes. |
| Controller | Eight normalized virtual reports included a dead-zone sample, six-axis motion, neutral, orbit, disconnect and a late packet. Disconnect rolled back only the active motion. No held buttons, live captures or extra model edits remained. |

The [raw report](results/v0.6.0/m8/windows-dx12/devices.json) retains the ordered events once per locale and SHA-256 digests from every process. All ten matched. The [native run](results/v0.6.0/m8/windows-dx12/native.txt) used the RTX 4060 and DX12 driver 32.0.16.1088. Both locales passed both workbench smoke modes. The worker routed the [recorded software stream](../examples/cad_workbench/controller.rs) through the actual window queue. [UI Automation](../tests/devices_uia.ps1) invoked the camera controls and verified the model summary. Moving the test window between the 3,840 × 2,160 and 1,680 × 1,050 displays produced a 144 → 96 → 144 DPI sequence. The pen and composition packets were synthetic. See [device coverage](../docs/roadmap-v0.6.0.md#m8-device-coverage) for experimental channels and hardware limits.

```sh
python benchmarks/devices.py --output target/devices.json
python benchmarks/devices.py --validate benchmarks/results/v0.6.0/m8/windows-dx12/devices.json
cargo test --locked -p silvan-winit --lib
cargo test --locked -p silvan --no-default-features --features macros,accessibility --test input devices::
cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --input-smoke
```

Repeat with `--input-smoke --comma`, `--smoke` and `--smoke --comma`. On Windows run `./tests/properties_uia.ps1 -Executable target/release/examples/cad_workbench.exe` and `./tests/devices_uia.ps1 -Executable target/release/examples/cad_workbench.exe -Monitors`. Omit `-Monitors` on single-display systems. The monitor probe requires two displays with different scale factors.

#### M8 regression checks

All B6 ceilings passed in five of five processes. These are median within-run percentiles in milliseconds. Each CPU input case used 32 warmups and 256 samples. Native window creation used a separate process and clock. The [properties replay](results/v0.6.0/m8/windows-dx12/properties.json) now includes the two mounted canvases, commands, navigation buttons and model summary. An applied change redraws the selected plates. This increases the work measured against the same 4 and 16 ms budgets. See the [command](results/v0.6.0/m8/windows-dx12/commands.json) and [docking](results/v0.6.0/m8/windows-dx12/docking.json) reports for the unchanged controls.

| Workload | p50 | p95 | p99 | p95 limit | Runs passing |
| --- | ---: | ---: | ---: | ---: | ---: |
| Edit, point | 0.6669 | 1.0298 | 1.1207 | 4 | 5 |
| Edit, comma | 0.6593 | 0.8143 | 0.9352 | 4 | 5 |
| Apply, point | 1.0222 | 1.6318 | 1.7015 | 16 | 5 |
| Apply, comma | 1.0107 | 1.1844 | 1.3690 | 16 | 5 |
| Reject locked part, point | 0.7492 | 1.1660 | 1.2227 | 16 | 5 |
| Reject locked part, comma | 0.7446 | 0.8746 | 1.0176 | 16 | 5 |
| Shortcut dispatch | 0.0241 | 0.0398 | 0.0442 | 1 | 5 |
| Palette filter | 0.8403 | 1.4654 | 1.5302 | 8 | 5 |
| Nested menu | 0.6144 | 1.0802 | 1.1070 | 8 | 5 |
| Splitter motion | 0.8362 | 1.1017 | 1.4219 | 8 | 5 |
| Splitter release | 0.8319 | 1.1359 | 1.3895 | 8 | 5 |
| Restore layout | 3.4286 | 5.5585 | 5.9654 | 50 | 5 |
| Native open to presentation | 19.7478 | 22.2525 | 23.1304 | Separate clock | — |

All 40 delayed validation trials discarded the stale reply and applied the current request once. Median end-to-end completion was 501.5049 ms including the 500 ms delay, with a range of 500.8258–502.4040 ms. Across the B2 pan runs at 0, 1k, 10k and 100k hidden leaves, with and without accessibility, the largest median p95 was 0.0071 ms and the largest median p99 was 0.0076 ms. All p95 and p99 limits held.

In the separate milestone runs, shortcut dispatch, filtering and submenu p95 rose above the 5% investigation threshold. The [alternating replay](results/v0.6.0/m8/windows-dx12/paired.json) used the [same comparison procedure](#m7-paired-command-and-docking-checks) with a checked M7 source archive. These are CPU times.

| Workload | M7 median p95 ms | M8 median p95 ms | M7 p95 range ms | M8 p95 range ms | Ceiling ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Shortcut dispatch | 0.0290 | 0.0260 | 0.0248–0.0394 | 0.0254–0.0293 | 1 |
| Palette filter | 0.9464 | 0.9577 | 0.9267–0.9822 | 0.9101–1.0028 | 8 |
| Nested menu | 0.7145 | 0.7581 | 0.6588–0.7849 | 0.7069–0.9834 | 8 |
| Splitter motion | 1.0145 | 1.0142 | 0.9376–1.3705 | 0.9940–1.1528 | 8 |
| Splitter release | 1.0164 | 1.0150 | 0.9507–1.3295 | 0.9878–1.2296 | 8 |
| Restore layout | 3.7077 | 3.7723 | 3.5323–5.6977 | 3.5294–3.7981 | 50 |

The five pairs reproduced an increase for nested menus alone, from 0.7145 to 0.7581 ms p95. That is 43.6 µs or 6.1%. The p95 ranges overlap. At p50 the change was 0.5959 to 0.6047 ms. The clock covers ArrowRight, focus transfer, layout and scene construction. No extended input or native delivery runs inside that clock.

A [15-pair repeat](results/v0.6.0/m8/windows-dx12/command-repeat.json) isolated commands using the same checked executables, alternating launch order with M8 first in eight pairs. The M8 submenu p95 was higher in three of 15 pairs. Its median fell from 0.7582 ms on M7 to 0.7273 ms on M8. Dispatch measured 0.0282 and 0.0280 ms respectively, filtering 0.9433 and 0.9751 ms. All 30 processes met all three budgets. No increase above 5% persisted in the longer series. Retain the shorter result for B9 and repeat on the release candidate. The data do not identify a single cause for the variation.

Use the [M7 commands](#m7-verification) with the current display configuration, separate output paths and DX12. For the comparison on the reference machine, keep the M7 source ZIP beside its checksum file and run the following command from the workspace root.

```sh
python tools/cad/compare_inspector.py --candidate m8 target/m7-kit/dist/silvan-0.5.0/silvan-0.5.0-source.zip --display "3840x2160 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088, CPU 1x" --output target/m8-pairs.json
python tools/cad/repeat_commands.py target/m8-pairs.json --output target/m8-command-repeat.json
```

## B7. Desktop workbench

Use the [full workbench](../docs/roadmap-v0.6.0.md#workbench-acceptance-scenario) with 10k assembly leaves, the 10k retained drawing, a 200-property grid and a second panel containing a depth-tested WGPU scene of 10,000 instanced boxes. M0 froze the [mesh and shader](../tools/cad/boxes.wgsl) and [camera, visible count and overlay replay](../tools/cad/workbench.json). Both WGSL entry points passed Naga validation. See [M9 verification](#m9-verification) for the combined scene and traces. Use a deterministic 0.5.0 substitute where a new widget is unavailable and label that result separately. Keep one independent document idle. Run with access adapters active.

Test 1,920 × 1,080 physical px at 1× and 3,840 × 2,160 at 2×, FIFO, two frames in flight, 60 Hz. For each size run steady pan/zoom, orbit with highlights, drag reversal and burst input as separate traces. Sustain each for 60 seconds after warmup. Schedule input independently of completed frames so slow frames cannot reduce offered load. Use 120 samples/s for steady motion and a burst of 480 samples every 250 ms on top of continuous motion for the burst case. Verify the last accepted input revision reaches the display list. Keep sample-preserving freehand replay separate.

| Interval | Target on both sizes |
| --- | ---: |
| Active CPU work from dispatch through scene, preparation and encoding, excluding waits | ≤ 8 ms p95 |
| GPU composition and controlled producer, measured across their combined passes | ≤ 10 ms p95 |
| Latest eligible input entering the scheduler to queue submission of its frame | ≤ 25 ms p95 and ≤ 40 ms p99 |
| Consecutive active frame submissions | ≤ 18.5 ms p95 and ≤ 33.5 ms p99 |
| Active intervals longer than 1.5 refresh periods | ≤ 1% per trace |
| Settled idle submissions in both windows | 0 during 10 seconds after 350 ms to settle |

Count intended versus delivered revisions, coalesced samples and elapsed refresh periods. A missing final update fails. For continuous motion require at least 98% of expected refresh opportunities to receive a submission. Record first receipt as well as latest receipt for coalesced frames. Log acquisition stalls and callback intervals separately. A callback or submission timestamp cannot establish physical input-to-photon latency.

Also measure first launch through the first interactive workbench frame with a prepared in-memory model. Target ≤ 1.5 s median and ≤ 2.5 s maximum across ten launches. For M9, move the window from 1.5× to 1× and back to the original display. Keep the extended 1× → 1.5× → 2× → 1× route for M10. Report resize and device recovery stalls separately, verify final physical size and input mapping, and require idle recovery. Keep 120 Hz and additional adapters as characterization runs.

## B8. Endurance and failures

Run one eight-hour reference session with at least 1,000 document open/edit/save/close cycles, 100 pane detachments, 100 worker cancellations, 20 failed saves, 10 malformed workspace restores and five controlled renderer recreations. Alternate close orders. Include a 100k assembly, fractional scrolling and editor recycling. Run a shorter 100-cycle functional sequence on Windows DX12 hardware and in hosted Linux and macOS CI. Reserve fatal-error injection for a separate process.

- After a 50-cycle warmup, record the same quiescent state every 50 cycles. Drain callbacks, complete GPU work, collect retired bindings and keep the same baseline documents open. Compare live Rust heap, accounted GPU allocations, object counts and OS working set separately.
- Require exact baseline counts for windows, documents, mounted rows, effects, handlers, captures, pending pickers, subscriptions, registered producers and device targets. No retired resource may remain reachable. A closed window cannot receive an action.
- At every checkpoint cap extra live Rust heap at 8 MiB and extra accounted GPU allocations at 32 MiB over the warmed baseline. Compare the median of the first and last five checkpoints. Growth must be ≤ 2 MiB CPU and ≤ 8 MiB GPU. Investigate any sustained working-set growth even if allocator counts pass. Record cache occupancy, peak use and recovery spikes.
- Validate saved revisions and document hashes after reopen, after a failed save and after recovery from a forced exit. Zero lost committed changes, incorrect dirty flags, stale replies, hangs, unexpected fatal errors or idle submissions. Preserve the first failing trace and revision.

### Hosted workbench checks

The [GitHub workflow](../.github/workflows/ci.yml) runs the release workbench for 100 cycles on each of five hosted configurations. Linux uses Mesa software rendering on X11 with Xvfb and Openbox and on Wayland with a headless Weston compositor. Both sessions exercise Vulkan and OpenGL independently. macOS uses Metal on a hosted Apple Silicon runner. Linux and macOS are supported. Their physical hardware paths are **experimental and unverified** for 0.6.0. Windows DX12 remains the physical reference.

Run in an active graphical session with the appropriate backend (`vulkan`, `gl` or `metal`) and a fresh output directory. The release build runs offline after the initial fetch. For physical Windows, use `--backend dx12 --reference` and supply the actual display description.

```sh
cargo fetch --locked
python3 -B benchmarks/workbench.py --only lifecycle --cycles 100 --backend vulkan --display "Linux X11" --output target/workbench
python3 -B benchmarks/workbench.py --validate --output target/workbench
```

Each job checks forced-exit recovery, export, ten launches, the two close orders and 100 document cycles. The runner verifies the requested backend, model hashes, revision, focus, history, six controlled recoveries, resource counts at cycles 50 and 100, and every idle boundary. The raw trace, recovery model, crop and reports are uploaded even when a later step fails. Driver diagnostics remain in the job log.

The ten startup measurements are informational on hosted runners (`launch_ok: null`). WGPU 31 provides no allocator report for Metal or OpenGL. When every checkpoint on one of those functional runs has the unsupported sentinel `-1`, the report lists GPU allocation telemetry as unavailable and omits its growth measurement. An intermittent gap, invalid sentinel, unavailable heap, missing DX12 or Vulkan allocation measurement, or measured growth over budget fails. The two checkpoints cannot establish a ten-sample trend. The Windows reference and eight-hour requirements are unchanged.

#### Hosted results, 18 December 2026

All five workbench jobs in [GitHub Actions run #45](https://github.com/gantro/silvan/actions/runs/50348632692) passed on `bccf8a7`. The Linux release builds used Ubuntu 26.04 and llvmpipe (LLVM 22.1.2) at 1×. The ARM64 macOS 26.7.3 build used the Apple Paravirtual device at 1×. Each launch used a new process with OS and driver caches retained. These timings describe the hosted runners and are unsuitable for comparing hardware.

| Report | 100 cycles | Recovery p95 | Accounted GPU bytes at 50 → 100 |
| --- | ---: | ---: | ---: |
| [X11 Vulkan](results/v0.6.0/m9/hosted/x11-vulkan/lifecycle.json) | 19.285 s | 126.31 ms | 795,892 → 795,892 |
| [X11 OpenGL](results/v0.6.0/m9/hosted/x11-gl/lifecycle.json) | 18.584 s | 95.14 ms | Unavailable |
| [Wayland Vulkan](results/v0.6.0/m9/hosted/wayland-vulkan/lifecycle.json) | 19.670 s | 113.47 ms | 861,428 → 795,892 |
| [Wayland OpenGL](results/v0.6.0/m9/hosted/wayland-gl/lifecycle.json) | 29.921 s | 128.19 ms | Unavailable |
| [macOS Metal](results/v0.6.0/m9/hosted/macos-metal/lifecycle.json) | 88.282 s | 74.32 ms | Unavailable |

The [offline tests](../tests/test_workbench.py) replay the raw files beside each report. Every run recovered revision 4 with model hash `067b0b2c396a8559`, completed both close orders and verified all six scheduled device recoveries. Live resource counts matched at both checkpoints. The largest increase in live Rust heap was 7,450 bytes on Wayland Vulkan. All 500 measured idle intervals had zero submissions.

In [the first X11 OpenGL job](https://github.com/gantro/silvan/actions/runs/50346172690/job/155311248101), an EGL diagnostic entered the timing stream. The harness now parses only stdout and keeps driver messages on stderr. [Wayland OpenGL on Ubuntu 24.04](https://github.com/gantro/silvan/actions/runs/50347581778/job/155316110982) completed the export but failed to create a WGPU surface on the first window. The [Ubuntu 26.04 job](https://github.com/gantro/silvan/actions/runs/50348632692/job/155319752493) passed with Mesa 26.2.4 and Weston 14.0.2. The compositor and driver both changed, so this result does not isolate the failing component or qualify the older stack.

#### Windows hardware check, 18 December 2026

The [100-cycle DX12 report](results/v0.6.0/m9/windows-dx12/functional-100/lifecycle.json) on `87c00a2` used Windows 11 build 26300, Balanced power, a Ryzen 5 5600X and an RTX 4060 with driver 32.0.16.1088. The release binary and fixtures matched the [eight-hour run](#b8-eight-hour-windows-run). With fresh processes and warm OS and driver caches, launch median was 597.81 ms and maximum was 733.08 ms. The sequence took 22.212 s with six recoveries (360.99 ms p95). All 100 idle intervals were quiet. [Cycles 50 and 100](results/v0.6.0/m9/windows-dx12/functional-100/endurance.txt) had identical resource counts, no additional live Rust heap and 1,179,648 accounted GPU bytes each.

At 3840 × 2160 and 150% scale, [four resizes](results/v0.6.0/m9/windows-dx12/functional-100/resize.json) took 9.76–13.70 ms from request to presentation. All picked plate 1000. Both windows then submitted zero idle frames. [Editing](results/v0.6.0/m9/windows-dx12/functional-100/smoke.txt), [renderer repair](results/v0.6.0/m9/windows-dx12/functional-100/recovery-smoke.txt) and [input replay](results/v0.6.0/m9/windows-dx12/functional-100/input-smoke.txt) passed.

The [device UI Automation test](../tests/devices_uia.ps1) ran with `-Monitors` against the release workbench. It checked capture, focus and synthetic composition through a return trip to the 1680 × 1050 display at 100%. The [desktop UI Automation tests](results/v0.6.0/m9/windows-dx12/functional-100/windows-uia.txt) used debug examples, including a separate editor round trip from 100% to 150% and back. The accessible draft height changed from 110 to 165 to 110 physical pixels. The peer stayed at 96 DPI. These tests do not cover a 200% display, spoken Narrator output or live Japanese IME candidates.

## B9. Regression controls

Run the [existing benchmark suite](README.md) unchanged on the reference host, including the original 100k list limits of 52 live nodes and 2 MiB, 32 canvas draws and zero idle submissions. Preserve all exact dashboard counts and text budgets. Keep first paint, binary size, clean build, incremental template rebuild and two-window startup visible alongside CAD timings.

```sh
python benchmarks/run.py --reference --backend dx12 --output target/reference.json
python tools/baseline/replay.py --desktop --runs 5 --output target/legacy-replay.json
```

Any existing budget violation fails qualification. For an unaffected metric that worsens by more than 5%, repeat an independent paired series. A repeated regression requires a profile, explanation, impact on the user and explicit resolution before signing off. Never move a threshold after seeing a candidate result to turn it green.

### Execution schedule

| When | Evidence to collect |
| --- | --- |
| Every affected change | Unit and integration tests, reduced seeded replay, work counts, feature isolation and accessibility checks |
| Nightly | Full geometry oracle, virtual tree stress, headless pixels, window lifetimes, backend smoke tests and a short endurance sample |
| Milestone exit | Five paired reference runs where comparable, raw traces, timing distributions and a written decision on any missed target |
| Final candidate | B1–B9, cold-start series, full endurance session, physical platform matrix and extracted source-kit walkthrough |

The [M0 runner](#reproduce-or-audit) covers the original assessment and paired control runs. The [B1 runner](#m1-verification) covers bounded updates. The [explorer runner](#m2-verification) covers B2 and B3. The [geometry runner](#m3-verification) covers B4. The [live view runner](#m4-verification) covers B5. The [command runner](#m5-verification) covers shortcuts, search and menus in B6. The [docking runner](#m6-verification) covers splitter, restore and destination lifetimes. The [property runner](#m7-verification) covers mixed edits, validation and concurrent pan. The [workbench runner](#m9-verification) integrates these controls with desktop frame traces, failure injection, B8 and the unchanged release suite. Preserve the historical profile so that future results can still be compared with 0.5.0.

### M9 verification

**Windows DX12, 16 December 2026.** [Raw measurements](results/v0.6.0/m9/windows-dx12/) on Windows 11 build 26300, Balanced power, Ryzen 5 5600X, RTX 4060 driver 32.0.16.1088, Rust 1.100.1, release, default features plus devtools and headless, bundled Inter. Reports include source fingerprints for successive working builds based on `cee6132` and `94a31c3`. The interactive traces and lifecycle runs include the executable SHA-256. OS and driver caches remained warm. Use a fresh output path for each series.

```sh
python benchmarks/workbench.py --reference --backend dx12 --display "3840x2160 60Hz 150%, RTX 4060 DX12 32.0.16.1088" --output target/m9
python benchmarks/workbench.py --output target/m9 --validate
python tools/cad/repeat_release.py --output target/release-pairs
python tools/cad/extend_workbench.py
```

The first command runs B1–B9. Use `--only controls` for B1–B6, input, B9 and historical controls, `--only frames` for native B7, `--only resize` for desktop size changes or `--only lifecycle` for launch, recovery and B8. The default collects one set of eight 60-second traces and 1,000 functional cycles. Add `--full` for five frame series and an eight-hour lifecycle run. Use `--only lifecycle --full` on a dedicated desktop to run B8 separately. The runner continues after a control misses its budget and reports a nonzero exit. Validation recomputes the saved frame and lifecycle measurements, including failed timings. It does not certify a platform or a complete release.

#### Integrated controls

| Workload | Observations |
| --- | --- |
| [B1](results/v0.6.0/m9/windows-dx12/update.json) | Maximum work ratio 2.000251. Median pan p95 0.0258 ms. |
| [B2 and B3](results/v0.6.0/m9/windows-dx12/assembly.json) | Virtual explorer passed. Median cold 100k mount 2.955 ms. At 10k, selection and expansion p95 were 0.296 and 1.419 ms. |
| [B4](results/v0.6.0/m9/windows-dx12/geometry.json) and [B5](results/v0.6.0/m9/windows-dx12/live_views.json) | Geometry checks passed. Live views met the limit in all five runs with median p95 17.505 ms. |
| [Commands](results/v0.6.0/m9/windows-dx12/commands.json), [docking](results/v0.6.0/m9/windows-dx12/docking.json) and [properties](results/v0.6.0/m9/windows-dx12/properties.json) | B6 passed. Median p95 dispatch 0.0246 ms, restore 5.699 ms and decimal-point apply 1.645 ms. [Input](results/v0.6.0/m9/windows-dx12/devices.json) passed ten processes in two locales. All M8 automated input requirements passed. |
| [Frozen client](results/v0.6.0/m9/windows-dx12/cad.json) and [0.5.0](results/v0.6.0/m9/windows-dx12/cad.baseline.json) | Correctness passed. The fully mounted 10k tree missed selection and toggle in all five candidate runs at 17.160 and 291.979 ms p95. The old build measured 129.171 and 1,245.788 ms. Use the virtual explorer for large assemblies. Keep the nonzero historical result visible. |
| [0.5.0 combined substitute](results/v0.6.0/m9/windows-dx12/substitute.json) | One offscreen sweep at each size with a fully mounted tree, 200 inputs, 10k rectangles and the same box producer. After 32 warmups the median update through scene creation was 64.895 ms at 1× and 62.144 ms at 2× across 256 frames per size. Includes access tree construction. The separate total includes synchronous readback. Cargo activity and the first paired control overlapped this diagnostic. No native interval or producer-only comparison is available. |
| [B9](results/v0.6.0/m9/windows-dx12/run.json) | Original reference budgets passed. 52 live nodes, 567,249 retained bytes, 32 canvas draws, zero idle submissions. Gallery 13,609,984 bytes, first paint 639.529 ms. Dashboard warm counts and text limits passed. |
| [Build](results/v0.6.0/m9/windows-dx12/build.json) and [0.5.0](results/v0.6.0/m9/windows-dx12/build-050.json) | A single clean macros-only build took 31.696 s versus 27.441 s. Median template rebuild 737.092 versus 724.201 ms. [Two-window startup](results/v0.6.0/m9/windows-dx12/legacy.json) to the later first presentation took a median 611.124 ms over five processes. |

The first [controls log](results/v0.6.0/m9/windows-dx12/controls.json) records two nonzero exits. The substitute's client manifest initially captured its dependency's workspace. Moving the two manifests into sibling directories fixed the build. The linked substitute report is the successful repeat. The other exit records the historical tree limits above.

#### Regression repeats

The first B9 run had 39 timing or size increases above 5% against the [archived candidate](results/v0.5.0-candidate/final-reference.json). The [five alternating release pairs](results/v0.6.0/m9/windows-dx12/release/comparison.json) used the unchanged release runner and budgets, a local archive of 9c0c4f1 and separate Cargo target directories. All ten processes met the fixed limits. Seventeen median increases exceeded 5%, twelve of them also seen in the initial comparison. First paint changed from 644.437 to 639.078 ms, list CPU p95 from 0.482 to 0.471 ms and dashboard readback p95 from 2.836 to 2.791 ms. The gallery grew from 13,332,480 to 13,609,984 bytes.

The decorated P1 list stood out. Readback p95 rose from 1.555 to 1.843 ms, with finalizing the offscreen commands and copy accounting for 0.657 versus 0.893 ms. Draws remained 80, instance writes 32 and uploaded bytes 129,360. GPU painting measured 0.0686 and 0.0696 ms. A [ten-pair replay](results/v0.6.0/m9/windows-dx12/release/probes.json) of the same binaries without intervening Cargo commands reversed those differences in total readback (1.669 to 1.641 ms) and finalization (0.812 to 0.737 ms). Seven of the 17 flagged metrics concerned the P1 list. The additional series retained four increases above 5% across the release probes.

| Repeated p95 | 0.5.0 median | Candidate median | Scope |
| --- | ---: | ---: | --- |
| Style and layout | 27.90 µs | 29.65 µs | A signal changes text and a class while the viewport width alternates. Seven of ten pairs rose by over 5%. |
| P1 pixel copy | 66.95 µs | 79.45 µs | Copying rows out of mapped offscreen storage. Seven of ten pairs rose by over 5%. |
| P1 map request | 0.65 µs | 0.75 µs | Six of ten pairs rose by over 5%. |
| P1 map completion | 0.45 µs | 0.50 µs | Four of ten pairs rose by over 5%. |

Only style and layout are on the ordinary interactive path. The other three timings measure synchronous capture. The update control calls layout directly and the offscreen producer timestamps are disabled. The [performance follow-up](#m9-performance-follow-up) revisits these deltas, the single clean build and B6 on the same machine.

The [B6 repeat](results/v0.6.0/m9/windows-dx12/paired.json) used the M8 source kit and M9 in five alternating pairs. Native handoff changed from 23.235 to 23.467 ms. The original increases above 5% for native handoff, decimal-comma apply and reject did not recur. Empty access-enabled pan repeated at 3.8 versus 4.0 µs. Plain empty pan also took 3.8 and 4.0 µs, plain 100k pan 4.7 and 5.1 µs, and decimal-comma edit 735.2 and 788.4 µs. All B6 gates passed. Retain these deltas for the next comparison.

Run the following after collecting the release pairs. Use the verified M8 source kit alongside its SHA256SUMS.

```sh
python tools/cad/repeat_release.py --output target/release-pairs --probes
python tools/cad/compare_inspector.py target/m8-kit/dist/silvan-0.5.0/silvan-0.5.0-source.zip --candidate m9 --display "3840x2160 60Hz 150%, RTX 4060 DX12 32.0.16.1088" --output target/m9/paired.json
```

#### M9 performance follow-up

The 16 December follow-up used the Windows DX12 reference host described above. The release suite, fixed budgets and 5% review rule stayed unchanged. Each series alternated which version ran first. Release pairs compare with `9c0c4f1`. The B6 pairs use the verified M8 source kit. Times below are medians of process p95s unless stated otherwise. Separate series had different absolute timings, so compare the two versions within each series.

**Build cost.** [Five clean pairs](results/v0.6.0/m9/windows-dx12/performance/build-pairs.json) used Git archives of 0.5.0 and `94a31c3`, empty target directories, four jobs, debug information disabled and a warm offline dependency cache. Median clean builds took 30.636 and 32.164 s (+4.99%). Median template rebuilds took 1,066.167 and 1,052.252 ms. Each of the 50 edits rebuilt only the consumer and produced the expected new text. The original 15.5% clean-build increase did not repeat. The macros-only development executable grew from a median 533,504 to 592,384 bytes. This is a separate size cost from the release gallery.

**First pass.** Build `94a31c35c296+2476a0c4469e7ff6` avoids building a discarded set and vector of changed nodes when refreshing input. Text children retain their computed style, while the paragraph supplies their geometry. Offscreen targets reuse a map completion slot across submissions. Failed readbacks still evict the target. The row packing algorithm and timing boundaries are unchanged.

All ten [release runs](results/v0.6.0/m9/windows-dx12/performance/release/comparison.json) passed fixed limits. [Ten independent pairs](results/v0.6.0/m9/windows-dx12/performance/release/probe-summary.json) measured P1 map request at 0.85 → 0.55 µs, map completion at 0.55 → 0.40 µs and pixel copy at 81.80 → 74.65 µs. The pixel copy improvement varied by process. Style and layout still took 25.35 → 27.80 µs. Signal effects and P1 instance uploads also crossed 5% in both series. The [companion repeat](results/v0.6.0/m9/windows-dx12/performance/release/companions.json) cleared the dashboard and editor flags. Caret movement in a 1,000-line note measured 172.6 → 170.8 µs with no increase over 5% in any pair. In the [first B6 repeat](results/v0.6.0/m9/windows-dx12/performance/paired.json), all absolute gates passed, but decimal-comma edits and other short timings varied.

**Second pass.** Build `94a31c35c296+65b21272dac4eea9` uses the built-in property tags for computed style lookups. The cascade still handles custom property names, selectors and other user-provided strings with randomized hashing. Public flushes preserve first-change order and only allocate a separate deduplication set after eight distinct nodes have changed. Input refresh still drains the same queue, runs radio reconciliation and records key conflicts.

All ten [release runs](results/v0.6.0/m9/windows-dx12/performance/final/release/comparison.json) met the fixed budgets. The [independent replay](results/v0.6.0/m9/windows-dx12/performance/final/release/probes.json) ran the same two executables with no intervening builds. The [recomputed summary](results/v0.6.0/m9/windows-dx12/performance/final/release/probe-summary.json) preserves the counts of pairs above 5%. Each cell below shows 0.5.0 → updated M9.

| Median p95 in µs | Five release pairs | Ten independent pairs | Independent pairs over 5% |
| --- | ---: | ---: | ---: |
| Signal effects | 0.90 → 0.60 | 0.75 → 0.55 | 0 |
| Style and layout | 32.20 → 27.30 | 28.05 → 24.95 | 2 |
| P1 map request | 1.00 → 0.70 | 0.75 → 0.50 | 2 |
| P1 map completion | 0.80 → 0.50 | 0.50 → 0.40 | 0 |
| P1 pixel copy | 93.20 → 103.20 | 79.25 → 80.75 | 4 |
| P1 scroll through readback | 3,186.70 → 2,981.60 | 1,890.70 → 1,752.50 | 3 |

**Decision on the original four timings.** Close the style and map regressions. Pixel copy exceeded 5% in one of five full-suite pairs. Its median increase of 10.73% fell to 1.89% in the independent series. Close that finding as non-repeating. Readback still copies all 400 padded rows into 576,000 tightly packed RGBA bytes. All 80 draws, 32 instance writes and 129,360 uploaded bytes remained present. Neither interactive frames nor captures require a budget exception.

**Build and control reruns.** A final clean pair measured [0.5.0](results/v0.6.0/m9/windows-dx12/performance/final/build-050.json) at 36.331 s and [the optimized build](results/v0.6.0/m9/windows-dx12/performance/final/build.json) at 31.716 s. Median template edits took 1,092.691 and 1,061.330 ms. Only the consumer rebuilt. This pair confirms that the earlier 15.5% slowdown is not consistent. It does not establish a build speedup. The release gallery grew by 275,968 bytes (2.07%). The macros-only development binary grew by 58,368 bytes (10.94%). The latter measures a development consumer linked to the expanded document and input implementation. Both sizes remain visible for candidate review.

| Final control | Result |
| --- | --- |
| [B1](results/v0.6.0/m9/windows-dx12/performance/final/update.json) | Bounded updates passed. Median pan p95 0.028 ms. |
| [B2 and B3](results/v0.6.0/m9/windows-dx12/performance/final/assembly.json) | Cold 100k mount 2.773 ms median. Selection and expansion of the 10k explorer measured 0.247 and 1.484 ms p95. |
| [B4](results/v0.6.0/m9/windows-dx12/performance/final/geometry.json) and [B5](results/v0.6.0/m9/windows-dx12/performance/final/live_views.json) | All geometry checks passed. All five view runs passed, median p95 17.483 ms. |
| [B6 against M8](results/v0.6.0/m9/windows-dx12/performance/final/paired.json) | All absolute gates passed. Command dispatch 0.0299 → 0.0214 ms, restore 3.722 → 3.312 ms, native handoff 22.666 → 20.997 ms. Comma edit 0.785 → 0.701 ms, apply 1.252 → 1.040 ms, rejection 0.873 → 0.757 ms. Empty pan was 3.8 µs in both builds with either accessibility mode. |
| [Device replay](results/v0.6.0/m9/windows-dx12/performance/final/devices.json) | All ten processes matched. Zero stuck buttons, live captures or extra edits. |
| [B9 companions](results/v0.6.0/m9/windows-dx12/performance/final/release/companions.json) | All ten repeats passed. The 1,000-line edit flag did not persist (1,402.3 → 1,431.7 µs). Dashboard readback 3.517 → 3.335 ms. |

For the additional B9 comparisons, run the following immediately after the five release pairs and the normal `--probes` replay. Use the same output directory and leave the compiled executables in place. The comparison command reports a nonzero exit for any increase over 5%, even if all fixed budgets pass. The two results are recorded separately.

```sh
python tools/cad/repeat_release.py --output target/release-pairs --companions
python tools/cad/repeat_release.py --output target/release-pairs --reverse
```

**B6 decision.** Only plain pan with 100k parts exceeded the 5% review threshold in the five optimized pairs (4.6 → 6.2 µs, three pairs above 5%). The [ten-pair inspector repeat](results/v0.6.0/m9/windows-dx12/performance/final/properties-repeat.json) verified both executable hashes, alternated launch order and rechecked both sets of five processes per build. Plain 100k pan measured 4.7 → 4.7 µs. Both empty pans measured 3.85 → 3.85 µs. Comma edit measured 830 → 849 µs. Each of the 20 processes also exercised eight delayed workers. Close the original pan and edit findings as non-repeating.

The longer repeat had increases in access-enabled pan at 10k (4.70 → 5.20 µs) and 100k (4.70 → 5.95 µs), and in comma apply (1.283 → 1.448 ms). All three went the other way in the five pairs, with limits of 4, 5 and 16 ms respectively. Retain both sets of measurements for qualification.

**B9 order check.** The [reverse series](results/v0.6.0/m9/windows-dx12/performance/final/release/reverse.json) repeated ten pairs with opposite starting order and identical executable digests. Style and layout measured 27.20 → 25.15 µs, P1 map request 0.90 → 0.60 µs, completion 0.50 → 0.45 µs and copy 87.10 → 71.20 µs. P1 scroll through readback fell from 2.543 to 2.242 ms. The four original findings remained closed.

Of the 22 timings over 5% in the final five pairs, the companion replay covered one and the independent release probes covered 21. Four also crossed 5% in the first ten probe pairs. P1 instance upload (17.30 → 18.55 µs) and 4× Slug warm encoding (518.00 → 574.25 µs) no longer did in the reverse series (22.15 → 17.95 µs and 509.10 → 513.00 µs). Close those two as inconsistent across the two launch orders.

**List wait and canvas preparation.** Both exceeded 5% in all three short series. Run `python tools/cad/profile_stages.py target/release-pairs` on the same source to investigate. The [diagnostic](../tools/cad/profile_stages.py) instruments temporary copies with separate Cargo targets. It retains the [raw stages](results/v0.6.0/m9/windows-dx12/performance/final/release/stages.json) from five more alternating pairs of fresh processes. Each uses 32 warmups followed by 256 measured frames per workload. The original release runs and fixed limits stand.

| Median process p95 in ms | First ten pairs | Reverse ten pairs | Longer profile |
| --- | ---: | ---: | ---: |
| List blocking poll | 0.1914 → 0.2361 | 0.1930 → 0.2671 | 0.1878 → 0.1860 |
| List scroll through readback | 1.2383 → 1.2218 | 1.3803 → 1.2080 | 0.8587 → 0.7772 |
| Canvas preparation | 1.1637 → 1.2443 | 1.0841 → 1.2559 | 1.1626 → 1.2056 |
| Canvas render and readback after preparation | 6.5081 → 6.3296 | 6.6355 → 6.3919 | Outside the additional profile |

The list wait measures the CPU blocking inside device polling, including callbacks. It depends on how much work is still pending at the poll. It is the second slowest sample of 32. Both versions wrote 69,520 instance bytes and measured 4.096 µs of GPU paint. In the longer profile, two of five M9 wait p95s were above 240 µs and the other three were at most 186 µs. Median wait p99 fell from 902.5 to 864.6 µs. Accept the short wait variation for synchronous captures. Scroll through readback improved in each paired series above, and desktop frames do not map an offscreen buffer to display the list.

The release canvas p95 is the maximum of just 16 frames. In the diagnostic, the worst of the first 16 fell in frame one or two in eight of ten processes. The longer median p95 for constructing 32 paths measured 17.0 → 17.3 µs. Display-list creation took 0.1 µs in both builds. Preparing the GPU scene and dropping the list took 1.1501 → 1.1877 ms. The short runs kept 32 draws, 45,056 uploaded bytes and 24.576 µs of GPU paint. Accept the residual 43 µs increase in sustained preparation (+3.70%). It is small against the 8 ms active CPU budget. Keep the short maxima visible on the frozen candidate. Neither the profile nor the GPU clock identifies a single cause of these peaks. Preparation and render are separate intervals, so their percentiles cannot establish a combined frame time.

#### M9 Windows review replay

The [Windows review actions](../docs/roadmap-v0.6.0.md#m9-windows-review-actions) use working source `d27729024913+80c3f8e6c0283cf5` on the reference Windows 11 DX12 machine. Native replays use release builds with default features, devtools and headless, a fresh process per trace and warm OS and driver caches. The 3840 × 2160 desktop runs at 60 Hz and 150%, with the second display at 100%. Run the following commands from the workspace root in order. The full sampling flag applies only to B7.

```sh
cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --recovery-smoke
python benchmarks/workbench.py --only lifecycle --cycles 1000 --reference --backend dx12 --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/review
python benchmarks/workbench.py --only resize --reference --backend dx12 --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/review
python benchmarks/workbench.py --only frames --full --reference --backend dx12 --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/review
python benchmarks/workbench.py --only controls --reference --backend dx12 --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/review
python benchmarks/workbench.py --validate --output target/review
python benchmarks/workbench.py --only frames --full --reference --backend dx12 --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/review/repeat
python benchmarks/workbench.py --validate --output target/review/repeat
```

The [interactive viewport test](results/v0.6.0/m9/windows-dx12/review/recovery-smoke.txt) passed. Both windows started with unsaved widths (18 and 21 mm) and separate 17 mm drafts. After a producer rejected registration, the test observed a fresh depth render, checked both selections, committed values, revisions, undo depths and draft text, then replaced the peer's draft with 27 mm.

**Lifecycle and resize.** The [review binary](results/v0.6.0/m9/windows-dx12/review/lifecycle.json) used SHA-256 `8db2deb0fad79963c5f1d142b9c3826fa52d33a006055e8a4976c82d9d4b8cb8`. Both close orders, forced-exit recovery, crop verification and ten launches passed. Launch took 679.06 ms median and 733.19 ms maximum. Four [resize presentations](results/v0.6.0/m9/windows-dx12/review/resize.txt) at 150% took 17.541, 16.170, 14.929 and 13.931 ms. All hit plate 1000, and neither idle window submitted another frame. This verifies resizing on one display. The two-display walkthrough remains recorded separately.

All 20 [functional checkpoints](results/v0.6.0/m9/windows-dx12/review/endurance.txt) matched across 1,000 cycles in 286.737 s. Device recovery over 51 recreations took 596.78 ms p50, 619.06 ms p95 and 642.42 ms p99. Peak extra heap measured 1,709,472 bytes and median growth 862,720 bytes. Accounted GPU memory peaked at zero extra bytes with a median change of −65,536 bytes. The short-run limits passed.

From cycle 100 to 1,000, comparing every 100 cycles at the same recovery phase, live heap increased at every checkpoint from 2,639,348 to 4,344,612 bytes (+1,705,264). Accounted GPU bytes held at 1,114,112 throughout these checkpoints. The first and last five working-set medians were 353,832,960 and 365,494,272 bytes. The heap trend resembles the [earlier allocation trace](#failure-and-endurance-evidence). This replay did not establish a plateau or the cause of native working-set changes. Keep the eight-hour B8 action open.

**B7 first series.** The [40 traces](results/v0.6.0/m9/windows-dx12/review/frames.json) delivered every final revision, submitting 143,984 of 1,440,000 offers and coalescing 1,296,016. All idle checks and percentile gates passed. Worst p95s across traces were 1.884 ms active CPU, 6.672 ms GPU span, 24.538 ms latest input to submission and 17.377 ms submission interval. Worst p99 latency and interval were 24.774 and 25.070 ms. These maxima occurred in different traces.

**The first full B7 run failed the per-trace late-interval gate.** The [second 1080p pan](results/v0.6.0/m9/windows-dx12/review/pan-1-2.txt.gz) recorded 41 of 3,599 intervals over 25 ms (1.14% against 1%). The other 1080p pan runs recorded 16, 0, 0 and 0. Across the 41 misses, redraw starts were 16.19–17.10 ms apart. Median surface acquisition took 9.331 ms, compared with 0.008 ms on the preceding frames. Median drawing work excluding acquisition was 0.786 ms. The longest submission gap was 49.804 ms, with a maximum acquisition wait of 32.522 ms. These clocks show where the delay occurred. They cannot identify the underlying driver or compositor behavior. Keep the original failure in the record.

**B7 independent repeat, 17 December.** All [40 traces](results/v0.6.0/m9/windows-dx12/review/repeat/frames.json) passed with the same executable, five trials per workload and resolution, and unchanged limits. No interval exceeded 25 ms. The workbench submitted 144,040 of 1,440,000 offers and coalesced 1,295,960. Every final revision arrived and all settled idle checks passed. Worst per-trace p95s were 1.413 ms active CPU, 7.881 ms GPU span, 4.067 ms latest input to submission, 17.407 ms submission interval and 2.613 ms acquisition. Worst p99 latency and interval were 5.439 and 20.354 ms. The first series' miss did not recur. Recheck it on the frozen candidate.

The [evidence test](../tests/test_workbench.py) recalculates both series from all 80 compressed traces, checks the executable hash against the resize and lifecycle reports, and verifies the separate outcomes of the first run and repeat.

**Control results.** All current workbench controls and fixed release budgets passed. The [control runner](results/v0.6.0/m9/windows-dx12/review/controls.json) returned nonzero for the separately measured, fully mounted historical tree. Times in the table are medians of process p95s unless labeled otherwise.

| Control | Windows DX12 result |
| --- | --- |
| [B1](results/v0.6.0/m9/windows-dx12/review/update.json) and [B2–B3](results/v0.6.0/m9/windows-dx12/review/assembly.json) | Bounded-update pan 0.0249 ms. The virtual explorer selected and expanded at 10k in 0.2371 and 1.3639 ms. At 100k the same operations took 0.2303 and 1.3763 ms. |
| [B4](results/v0.6.0/m9/windows-dx12/review/geometry.json) and [B5](results/v0.6.0/m9/windows-dx12/review/live_views.json) | Crossing and enclosure took 0.3132 and 0.3201 ms. Live views measured 17.4719 ms. |
| B6 [commands](results/v0.6.0/m9/windows-dx12/review/commands.json), [docking](results/v0.6.0/m9/windows-dx12/review/docking.json) and [properties](results/v0.6.0/m9/windows-dx12/review/properties.json) | Dispatch 0.0243 ms, restore 3.3633 ms and native handoff 20.7628 ms. Slower locale edit, apply and reject measured 0.6492, 1.0184 and 0.7125 ms. All ten [input replays](results/v0.6.0/m9/windows-dx12/review/devices.json) passed. |
| [B9](results/v0.6.0/m9/windows-dx12/review/run.json) | First paint 561.04 ms, 52 live list nodes, 563,153 retained bytes, 32 canvas draws and zero idle submissions. Release gallery 13,618,176 bytes. |
| [Build](results/v0.6.0/m9/windows-dx12/review/build.json) against [0.5.0](results/v0.6.0/m9/windows-dx12/review/build-050.json) | One clean pair took 24.068 → 24.348 s. Median template rebuild 680.00 → 643.10 ms. The development executable grew from 533,504 to 591,872 bytes. |
| [Historical comparison](results/v0.6.0/m9/windows-dx12/review/cad.json) | At 10k, the fully mounted tree took 16.8546 ms for selection and 161.5658 ms for toggling. All five processes missed the 8 and 16 ms limits. Use the virtual explorer for this scale. Recomputing the [raw samples](results/v0.6.0/m9/windows-dx12/review/cad.samples.json) reproduced exactly those two misses. |

#### Desktop frame results

**Performance rerun.** The [fixed build](results/v0.6.0/m9/windows-dx12/performance/final/frames.json) passed all eight 60-second traces at 1080p and 4K. All final revisions arrived and both windows settled to zero submissions. Of 288,000 revisions, 28,807 were submitted and 259,193 coalesced. Worst per-trace p95s were 1.840 ms active CPU, 7.433 ms GPU span, 7.141 ms latest input to submission and 17.338 ms submission interval. Worst p99 latency and interval were 7.341 and 17.606 ms. These are separate maxima. This single series is a regression check. The full five-series results below belong to the earlier build.

One interval exceeded 25 ms. At row 2028 in the [1080p burst](results/v0.6.0/m9/windows-dx12/performance/final/burst-1-1.txt.gz), the 37.976 ms gap between submissions included a 29.743 ms gap between redraw starts. Drawing through submission took 9.434 ms. Acquisition took 0.029 ms and the GPU span was 0.635 ms. The clocks do not establish the cause of the delay.

**All 40 [native traces](results/v0.6.0/m9/windows-dx12/frames.json) passed.** Each case used five fresh processes, 32 warmups, a 60-second independent input clock and two native windows. DX12 used FIFO with two frames in flight on a 60 Hz 3840 × 2160 display at 150% OS scale. Borderless surfaces used the specified physical dimensions and fixed replay scales. AccessKit adapters were installed and the application generated an access tree on each dispatch. This measures application work without a screen reader. Each raw gzip file has a display line, idle counts and one row per active submission. Column names, per-run percentiles, ranges and pass counts are in the report.

Values below are medians of the five run percentiles in milliseconds. GPU span includes any gap between passes. The producer reuses the existing texture when the camera is stationary. Independent percentiles need not sum to the span.

| Size and case | CPU p95 | Producer p95 | Composition p95 | GPU span p95 | Latest input p95 / p99 | Submission interval p95 / p99 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1080p pan | 1.365 | 0 | 1.334 | 1.338 | 1.896 / 2.184 | 17.105 / 17.261 |
| 1080p orbit | 1.244 | 0.465 | 1.374 | 1.840 | 2.299 / 2.586 | 17.139 / 17.363 |
| 1080p drag | 1.200 | 0 | 1.366 | 1.370 | 2.082 / 2.242 | 17.207 / 17.430 |
| 1080p burst | 1.197 | 0 | 1.363 | 1.368 | 1.979 / 2.155 | 17.116 / 17.360 |
| 4K pan | 1.204 | 0 | 6.087 | 6.092 | 2.015 / 2.162 | 17.136 / 17.298 |
| 4K orbit | 1.206 | 0.894 | 6.052 | 6.902 | 1.918 / 2.294 | 17.117 / 17.289 |
| 4K drag | 1.195 | 0 | 6.119 | 6.125 | 1.929 / 2.174 | 17.130 / 17.253 |
| 4K burst | 1.185 | 0 | 6.118 | 6.122 | 1.867 / 2.082 | 17.103 / 17.215 |

Across 1,440,000 offered revisions there were 144,039 submissions and 1,295,961 coalesced revisions. Every run submitted the final revision, verified the recorded scene and checked both idle windows for ten seconds. Each covered at least 3,600 refresh opportunities. Worst run p95 values were 1.710 ms active CPU, 6.903 ms GPU span, 0.021 ms acquisition, 4.950 ms latest input to submission and 17.275 ms submission interval. Worst p99 latency and interval were 5.204 and 17.498 ms. Presentation times are callbacks after presenting. These clocks cannot measure scanout or physical input latency.

The [initial series](results/v0.6.0/m9/windows-dx12/initial/frames.json) missed the 4K orbit ceiling at 10.457 ms p95. Silvan composition took 9.668 ms and the producer 0.799 ms p95. The workbench now clears to the same opaque background once and skips an extra full-window fill. The five repeat spans were 6.9007, 6.9028, 6.9018, 6.9018 and 6.8997 ms p95. Compilation overlapped the original measurement. The comparison cannot isolate the effect of the fill change.

Two intervals exceeded 25 ms in the repeat, at most 0.028% of any trace. In 1080p pan run 2, zero-based row 46, dispatch began 27.397 ms after the preceding dispatch and the submission interval was 27.508 ms. Acquisition took 0.029 ms and GPU work 0.577 ms. In run 3 row 1332 the 32.598 ms gap included 12.776 ms of preparation. GPU work took 1.302 ms and acquisition 0.031 ms. Neither frame incurred a full layout or semantic visit. The original pan run also had a 38.45 ms gap at row 3164, with 38.126 ms between redraw starts. The recorded clocks locate these delays but do not establish the cause of the scheduling gaps.

In the [native resize replay](results/v0.6.0/m9/windows-dx12/resize.json), four calls at 150% scale reached matching presentations in 13.186, 15.614, 11.037 and 11.584 ms. Each pixel-rounded pointer hit plate 1000. The last size was 1650 × 1080 and neither window redrew after settling.

The M9 [physical walkthrough](../docs/workbench.md#monitor-walkthrough) passed on `cee6132c0481+f989d9978c4b2f87` using the Windows DX12 reference desktop. `SetWindowPos` moved Assembly A from the 3840 × 2160 primary at 150% to the 1680 × 1050 secondary at 100% and back. The [raw trace](results/v0.6.0/m9/windows-dx12/monitor-walk.txt) and [report](results/v0.6.0/m9/windows-dx12/monitor-walk.json) show two distinct monitor IDs and the original ID on return. Matching presentations took 15.587, 11.218, 15.437 and 11.735 ms from each size request. All four picks hit plate 1000, the client returned to 1650 × 1080 px and both windows submitted zero frames during ten idle seconds. M10 retains the extended 200% check.

#### Failure and endurance evidence

[Launch and session data](results/v0.6.0/m9/windows-dx12/lifecycle.json) and [raw checkpoints](results/v0.6.0/m9/windows-dx12/endurance.txt) came from the same executable. Ten fresh launches took 709.25 ms median and 758.16 ms maximum from entering the example to the first interactive presentation with the producer populated. This excludes process creation. The [two close orders](results/v0.6.0/m9/windows-dx12/scenario.txt) and the [recovery snapshot](results/v0.6.0/m9/windows-dx12/recovery.model) passed the [scenario checks](../docs/roadmap-v0.6.0.md#m9-evidence). The 10k and 100k final hashes were `067b0b2c396a8559` and `cbb1822d3ca394bf`.

The [first interruption](results/v0.6.0/m9/windows-dx12/initial/interrupted.txt) occurred in cycle 20 during device recovery. The host attempted to drain a surface before it had presented again. Waiting for a recovered presentation before checking resources fixed that ordering. The [failed build](results/v0.6.0/m9/windows-dx12/initial/session.json) remains recorded.

The repeat ran 1,000 cycles in 394.275 seconds. It alternated close orders, loaded 100 assemblies of 100k parts, scrolled fractionally and recycled editors. Each cycle included a detach, an interrupted validation, a failed write, a stale completion and a malformed workspace. The 51 controlled device recoveries took 778.64 ms p50, 1,144.23 ms p95 and 2,947.84 ms p99. Compilation overlapped this functional run. Measure stalls again on an otherwise idle host.

| Every 50 cycles | Observed | Limit |
| --- | --- | --- |
| Live resource counts | 20 matches. One host, document, target and adapter. Two rows, 16 effects, 14 subscriptions, zero handlers, captures, pickers, producer bindings and producer targets. | Exact |
| Live Rust heap | Peak above cycle 50 was 789,672 bytes. Last five minus first five median −113,208 bytes. Process peak 61,595,485 bytes. | 8 MiB extra, 2 MiB median growth |
| Accounted GPU memory | Peak above baseline zero. Median change −65,536 bytes. Glyph cache 262,144 bytes throughout. | 32 MiB extra, 8 MiB median growth |
| OS working set | 232,955,904 to 416,215,040 bytes. First and last five medians 269,058,048 and 353,714,176 bytes. | Investigate sustained growth |

Checkpoints alternate between cycles immediately following a device recreation and cycles ten iterations later. Comparing like phases reveals a trend hidden by the required five-checkpoint median. Rust heap rose by 789,672 bytes from 50 to 950 and 789,520 bytes from 100 to 1,000. The larger working-set change has no matching increase in reported GPU allocations. No cause has been established. The [subsequent eight-hour run](#b8-eight-hour-windows-run) measured the Windows trend. The functional run alone cannot establish long-term stability.

The [second 1,000-cycle run](results/v0.6.0/m9/windows-dx12/recheck/lifecycle.json) used the updated menu and resize build without competing compilations. It finished in 279.944 seconds. The ten launches measured 690.94 ms median and 729.55 ms maximum. All 51 device recreations completed, with p50, p95 and p99 of 664.14, 735.03 and 791.70 ms. Both runs produced the same [crop](results/v0.6.0/m9/windows-dx12/recheck/crop.ppm) and hashes.

The [20 checkpoints](results/v0.6.0/m9/windows-dx12/recheck/endurance.txt) matched the original live counts. Peak extra heap was 791,576 bytes. The prescribed median changes were −109,664 bytes for live heap and −65,536 bytes for GPU memory. Comparing cycles 100 and 1,000 again showed a 789,952-byte heap increase. The working-set medians rose from 331,665,408 to 373,497,856 bytes. Collect allocator call sites and native memory attribution on the long run before closing this finding.

**Allocation follow-up.** A temporary Windows diagnostic consumer repeated 300 cycles with the same document, UI Automation and recovery workload. It counted outstanding allocation sizes every 20 cycles, when the device was in the same recovery phase. Between cycles 100 and 300 the control grew by 378,576 bytes. The net change in 152-byte and 720-byte allocations accounted for 378,480 bytes. These size counts include any allocation of the same size.

The [allocation report](results/v0.6.0/m9/windows-dx12/performance/allocation-trace.json) also identifies the call sites sampled in cycles 39–41. After cycle 300 the nine surviving 152-byte allocations came from `accesskit_windows::node::PlatformNode::new`. Six 720-byte allocations came from `accesskit_windows::context::Context::new`. The trace used Windows stack capture and the local PDB. All sampled pointers of these sizes fit the tracking table. AccessKit platform nodes hold weak context references. Allocation survival alone does not establish that a document, tree or renderer remains live.

Two experiments released the [Windows UI Automation raised-event map](https://learn.microsoft.com/en-us/windows/win32/api/uiautomationcoreapi/nf-uiautomationcoreapi-uiareturnrawelementprovider) at window destruction or immediately before dropping the adapter. Both retained the same sampled counts, with 380,208 and 382,216 bytes of growth respectively. Neither experiment is part of the runtime. Keep B8 open to measure provider lifetimes and the native working set over eight hours, with accessibility enabled. The short trace cannot establish whether these references eventually expire.

**Optimized build.** The [lifecycle report](results/v0.6.0/m9/windows-dx12/performance/final/lifecycle.json) and [raw log](results/v0.6.0/m9/windows-dx12/performance/final/endurance.txt) use the same executable as the eight-trace performance rerun. The crop and recovered model matched. Ten launches took 713.08 ms median and 801.92 ms maximum. The functional run finished 1,000 cycles in 285.659 s. All 20 live counts matched. The 51 device recoveries took 602.44, 639.79 and 651.68 ms at p50, p95 and p99.

Peak extra live heap was 1,707,232 bytes. First to last five-checkpoint median growth was 862,384 bytes. Accounted GPU memory peaked at zero extra bytes, with a median change of −65,536 bytes. These changes meet the short-run limits. The working-set medians rose from 341,639,168 to 370,515,968 bytes. From cycles 100 to 1,000 live heap grew by 1,711,176 bytes, more than in either earlier run.

For a like-phase comparison on the same desktop, the [unmodified M9 executable](results/v0.6.0/m9/windows-dx12/performance/before-endurance.json) from the independent source-kit build ran 300 cycles. Between cycles 100 and 300, its [raw checkpoints](results/v0.6.0/m9/windows-dx12/performance/before-endurance.txt) showed 373,056 bytes of growth, compared with 384,888 on the optimized build. The earlier executable ran during packaging. Use that run only for live allocation counts. The trend predates the optimizations. These data do not explain the difference between sessions or establish a long-term bound. The eight-hour session and outstanding physical checks remain open.

#### B8 interrupted Windows sessions

**17 December 2026 · Failed idle checks · Qualification open.** Both attempts used the [Windows review executable](results/v0.6.0/m9/windows-dx12/review/lifecycle.json) at commit `c9e086d1d6aa`, SHA-256 `8db2deb0fad79963c5f1d142b9c3826fa52d33a006055e8a4976c82d9d4b8cb8`. Windows 11, RTX 4060 DX12 32.0.16.1088, 150% primary display, accessibility enabled, release with devtools and headless, warm OS and driver caches. The requested schedule was 1,000 cycles over 28,800 seconds. Both preflights passed. Neither endurance process reached the completion marker. No partial times or cycles carry over.

| Attempt | Approximate interval of the failed check, Eastern | Last model verified | Host frames before and after the wait | Result |
| --- | --- | --- | --- | --- |
| [First trace](results/v0.6.0/m9/windows-dx12/b8-aborted/first/endurance.txt) · [runner](results/v0.6.0/m9/windows-dx12/b8-aborted/first/runner.txt) | 15:36:42–15:37:10 | Cycle 913 after 7 h 18 min | 960 → 961 | 18 checkpoints and 46 controlled device recoveries |
| [Repeat trace](results/v0.6.0/m9/windows-dx12/b8-aborted/repeat/endurance.txt) · [runner](results/v0.6.0/m9/windows-dx12/b8-aborted/repeat/runner.txt) | 16:22:03–16:22:32 | Cycle 5 after 2 min 24 s | 2 → 9 | One recovery, before the first checkpoint |

The times bound the scheduled waits using the process exit times and 28.8-second cadence. Neither log timestamps the actual repaint. Both failures followed an ordinary 10k cycle in A-then-B close order, away from a scheduled recovery. This also describes hundreds of successful cycles. The repeat failed early enough that hours of retained state are unnecessary for this symptom. The logs preserve both process failures (Rust exit 101, runner exit 1). In the saved runner output the checkout prefix is shortened to `.`.

**What the assertion measures.** The [scenario](../examples/cad_workbench/studio/scenario.rs) writes each cycle line after verifying the saved model and before final window retirement. The [host](../examples/cad_workbench/studio/endurance.rs) checks retirement, drains GPU work, records the presentation count and compares it with the count when the timer fires. This drain leaves the native event queue independent. A late event can arrive during that wait. The host does not issue periodic draw requests while waiting.

The [desktop loop](../crates/silvan-winit/src/windows.rs) counts every successful presentation. Window focus loss can invalidate the host through [input dispatch](../crates/silvan-core/src/input.rs), even with no editor focused. Pointer activity, resize or exposure can also redraw it. On Windows, Winit 0.30.13 delivers both requested and native paints as `RedrawRequested`. A cached scene can be presented without any document edit. The first counter exactly fits one initial frame, 46 recoveries and one additional frame per cycle. The second fits just startup and recovery before its final wait. This difference is consistent with different desktop activation or exposure patterns. The logs cannot identify which event, if any, caused a particular frame.

Windows System and Application logs showed no event in either failed interval. Checks of enabled shell, session, power and device logs revealed no corresponding transition or display reset. Ordinary window messages are absent from these logs. A scheduler defect, pending paint or external input cannot be distinguished retrospectively. Before another long run, record the timestamp, frame count, pending invalidation and request state at each wait boundary, plus the last native event category, draw reason and presentation time for any intervening frame. Preserve the zero-idle-submission rule.

**What the first trace establishes.** The [offline checks](../tests/test_workbench.py) verified all 913 model records, including 91 assemblies with 100k parts. All hashes, revision 4, Width focus, history 2/0 and close orders matched. All 18 checkpoints through cycle 900 matched the baseline resource counts, including one accessibility adapter and zero producer bindings or targets. The 46 device recoveries took 623.26 ms median and 713.59 ms p95. The [partial report](results/v0.6.0/m9/windows-dx12/b8-aborted/first/lifecycle.json) contains only preflight measurements. The full validator rejects both sessions.

| Measure | Observations through cycle 900 |
| --- | --- |
| Rust heap | Peak extra live bytes 1,526,360. First to last five-checkpoint median change +658,432 bytes. Both are within the interim limits. |
| Comparable recovery phases | Cycles 100 → 900 grew from 2,632,104 to 4,151,368 bytes (+1,519,264). Cycles 50 → 850 grew by 1,526,360 bytes. All 16 same-phase steps increased. |
| Accounted GPU memory | Alternated between 1,114,112 and 1,179,648 bytes by recovery phase. Zero peak increase over warmup. Glyph bytes stayed at 262,144. |
| Working set | First and last five-checkpoint medians differed by +80.05 MiB. These groups contain different numbers of recovery cycles. Comparing two blocks with five recoveries each gives +44.02 MiB. |

The [short run](results/v0.6.0/m9/windows-dx12/review/endurance.txt) on the same executable grew by 1,512,328 bytes from cycles 100 to 900 in 227 seconds. The paced run covered those cycles in 23,040 seconds. Retention was 1,890 and 1,899 bytes per cycle respectively. This points toward work repeated per cycle. The [earlier allocation samples](results/v0.6.0/m9/windows-dx12/performance/allocation-trace.json) implicate Windows accessibility provider and context allocations. These sessions did not capture new call stacks or prove ownership of the growing allocations. No plateau is visible.

**Windows process counters.** A separate observer sampled [911 idle periods](results/v0.6.0/m9/windows-dx12/b8-aborted/first/native.csv) at cycles 3–913 using process memory, handle and GUI counters about five seconds after observing each cycle line. The first sample followed observer startup. Memory fields are bytes. From cycles 51–150 to 801–900, median private working set rose by 38.02 MiB and private commit by 37.81 MiB. Median process handles rose from 523 to 674. GDI objects stayed at 10 and USER objects fluctuated between 20 and 21. The working set fell by a median 95.75 MiB on the next cycle in all 43 recovery pairs from cycle 60 through 901. Temporary spikes and sustained growth coexist.

The [65 Windows snapshots](results/v0.6.0/m9/windows-dx12/b8-aborted/first/kinds.csv) group handles by type and committed virtual regions by type every ten cycles from 270 to 910. Each of the 32 intervals containing a controlled recreation added two mutexes, two section handles and 90,112 mapped bytes. Each of the 32 intervening intervals added zero of all three. Totals increased by 64 mutexes, 64 section handles and 2.75 MiB mapped. Mapped virtual bytes and resident bytes are different measures. These snapshots cannot identify the owning library. Trace old device teardown and mapped handle lifetimes separately from the Rust heap trend.

**Status.** Restart deferred at the user's request. The next qualification attempt needs a fresh, uninterrupted session.

#### B8 Windows retirement and repaint replay

**17 December 2026 · 1,000-cycle functional run passed · Eight-hour run deferred at the time.** The [release build and report](results/v0.6.0/m9/windows-dx12/b8-retirement/lifecycle.json) identify source `6ea0d243b96b+b1cc7ccadb54495f`, Windows 11 26300, Ryzen 5 5600X, Balanced power, RTX 4060 DX12 32.0.16.1088, 3840 × 2160 at 150% and 1680 × 1050 at 100%. Default features including accessibility, plus devtools and headless, rustc 1.100.1, fresh processes and warm OS and driver caches. The executable hash is recorded in the report. The unpaced [session](results/v0.6.0/m9/windows-dx12/b8-retirement/endurance.txt) ran for **205.838 seconds**. Both interrupted traces remain archived.

**Repaint evidence.** A development build installed the replacement host surface before the host drew its first recovery frame. At cycle 20 the idle assertion saw 22 → 23 frames. With [scheduling diagnostics](results/v0.6.0/m9/windows-dx12/b8-retirement/diagnostics.json), the matching cycle showed a queued device recovery at frame 22. The [session host](../examples/cad_workbench/studio/endurance.rs) now completes that pending recovery before draining the device and timing idle. Frame 23 was then present at both boundaries. This explains a reproducible recovery race. Neither earlier aborted session recorded its triggering event, and neither failed at a scheduled recovery.

The [scheduler](../crates/silvan-winit/src/scheduler.rs) records the first and latest invalidation, whether recovery coalesced with other work, request time and most recent native event kind. Each `redraw` line carries the cycle, phase, sample time, cumulative presentations, draw start, present time, first and last causes, invalidation and request times, native event kind and event time. Times are microseconds from session start. A dash or zero denotes an absent observation. A paint without a recorded invalidation is labelled `native-paint`. Winit may coalesce a native exposure with a pending request, so the last native event alone cannot establish causation. No key text or coordinates are logged.

**Retention investigation.** The [isolated controls](results/v0.6.0/m9/windows-dx12/b8-retirement/diagnostics.json) used separate processes. The notification filters and modified AccessKit build were confined to diagnosis.

* The [earlier allocation trace](results/v0.6.0/m9/windows-dx12/performance/allocation-trace.json) identified 152-byte platform nodes and 720-byte context allocations. Over cycles 20–40, normal notification dispatch added 35,720 live bytes. Suppressing only property notifications still added 40,216. Suppressing only focus notifications reduced the change to 4,248. Suppressing all notifications gave −16. In a paired test with OLE drop registration off in both processes, the original COM setup added 42,160 live bytes. A multithreaded apartment gave −1,488. Size counts alone cannot identify every allocation.
* The [Windows host](../crates/silvan-winit/src/windows/apartment.rs) now owns a balanced COM initialization for the desktop lifetime. UI Automation remains active. The shell delivers file paths over `WM_DROPFILES`. Windows UI Automation passed the property, device, workspace, command and editor dialog tests. A same-process shell message delivered two Unicode paths in order. The [input guide](../docs/input.md) covers the absence of OLE hover notifications and the existing-STA fallback. The memory result applies to the default Silvan-owned apartment.
* In a direct D3D12 probe, six iterations of device creation alone gave a flat handle count. Creating and dropping a direct queue gave 333, 335, 337, 339, 341 and 343. Fences, shader-visible heaps and command allocators showed no such slope. The requesting window could also close before its peer obtained the replacement, creating another queue. Controlled DX12 recreation now drains and checks the [native device and queue](../crates/silvan-wgpu/src/surface.rs), reuses those healthy COM interfaces for fresh wgpu state, and [shares the replacement](../crates/silvan-winit/src/windows.rs) before the requester can retire. A failed health check or real loss uses full replacement. The 51 controlled recoveries do not simulate physical GPU removal.

| Check | Result |
| --- | --- |
| Launch, failure and export | Ten launches, median 620.67 ms and maximum 653.58 ms. Forced exit, snapshot recovery, crop and the [two-order scenario](results/v0.6.0/m9/windows-dx12/b8-retirement/scenario.txt) passed. |
| Model and lifetime | All 1,000 revisions and hashes verified, including 100 large assemblies. All 20 checkpoints matched the host baseline, with no surviving captures, pickers or producer bindings or targets. |
| Device and idle | 51 recoveries at 367.86 ms median and 373.28 ms p95. 50 waits for a pending host recovery. Of 1,052 presentations, the first cause was style once, focus loss 1,000 times and device recovery 51 times. Zero presentations during 1,000 timed waits. |
| Rust heap | Peak extra 12,944 bytes against 8 MiB. Last five minus first five medians −750,380 bytes against 2 MiB. The alternating recovery phases skew that median. Comparing cycle 100 with 1,000 gave 2,646,695 → 2,644,343 bytes (−2,352). Comparing 50 with 950 gave 3,404,787 → 3,416,083 (+11,296). |
| GPU | 1,179,648 accounted bytes at every checkpoint. The glyph cache reported 262,144 bytes throughout. Zero peak or median increase against 32 and 8 MiB. |
| Windows objects | 491–501 process handles, 10 GDI and 24–26 USER objects. Every checkpoint recorded 20 mutexes, 10 section handles and 17,321,984 committed mapped bytes. |
| Process memory | Last five minus first five medians rose 12.25 MiB for working set, 12.09 MiB for private working set and 12.44 MiB for private commit. Four-checkpoint blocks contain equal numbers of both recovery phases. Working-set medians were 328.81, 346.11, 348.21, 348.55 and 349.71 MiB. The last ten samples spanned 347.60–351.80 MiB. The early rise slowed. A longer observation is still needed. |

The [runner](workbench.py) flushes redraw records as they arrive and [samples Windows counters](windows_counters.py) in the parent at retirement. A checkpoint includes at least 50 ms of measured idle to allow sampling before the next open or exit. Every presentation during idle still fails. The [replay tests](../tests/test_workbench.py) check presentation sequence, idle boundaries, native measurements and the original B8 limits. Run the offline audit without opening windows using the following command.

```sh
python -B benchmarks/workbench.py --validate --output benchmarks/results/v0.6.0/m9/windows-dx12/b8-retirement
```

#### B8 Windows replay after the repaint fixes

**17 December 2026 (local) · Passed 1,000 functional cycles in 223.898 s.** The [release report](results/v0.6.0/m9/windows-dx12/b8-repaint/lifecycle.json) records commit `b0f535c0a811`, the executable and fixture hashes, and the command. The Windows 11 build 26300 desktop used a Ryzen 5 5600X on Balanced power and an RTX 4060 with DX12 driver 32.0.16.1088. The workbench ran at 150% on the 3840 × 2160 display with a 1680 × 1050 display at 100%. Rust 1.100.1 built the default features including accessibility, plus devtools and headless. Processes started fresh with warm OS and driver caches.

The [raw session](results/v0.6.0/m9/windows-dx12/b8-repaint/endurance.txt) recorded **zero presentations in 1,000 idle intervals**. The host presented once at startup and 51 times for device recovery. In all 50 cases where a recovery frame was pending at retirement, the frame arrived before the idle timer started. The median time from the wait record to presentation was 14.19 ms. No paint was pending at either boundary of any interval. The intervals totaled 3.500 s in this unpaced run. Eight-hour qualification was deferred at the time.

The [previous run](#b8-windows-retirement-and-repaint-replay) took 205.838 s and recorded 1,000 host paints triggered by focus loss. This run took 8.8% longer and recorded no such paints or ordinary `redraw-wait` events. The different native event sequences limit timing comparisons. The [hosted Windows](https://github.com/gantro/silvan/actions/runs/50207038474/job/154841973633) and [macOS](https://github.com/gantro/silvan/actions/runs/50207038474/job/154841973601) scenarios on this commit exercised focus transitions. The [offline tests](../tests/test_workbench.py) also reject a pending focus paint at idle entry.

| Check | Verified result |
| --- | --- |
| Launch and recovery | Ten launches measured 613.64 ms median and 720.16 ms maximum against 1,500 and 2,500 ms limits. The forced exit, [recovered model](results/v0.6.0/m9/windows-dx12/b8-repaint/recovery.model), [2× export](results/v0.6.0/m9/windows-dx12/b8-repaint/crop.ppm) and [two close orders](results/v0.6.0/m9/windows-dx12/b8-repaint/scenario.txt) passed. The model and crop matched the previous run byte for byte. |
| Documents and resources | All 900 assemblies of 10,000 parts and 100 assemblies of 100,000 parts matched the expected hash, revision 4, Width focus and undo/redo depths 2/0. Each close order ran 500 times. All 20 checkpoints matched the same 12 resource counts, with one accessibility adapter and no captures, pickers, producer bindings or targets. |
| Controlled device recovery | All 51 completed. Median 367.91 ms, p95 379.55 ms and p99 390.56 ms. |
| Live Rust heap | The largest checkpoint increase over cycle 50 was 4,704 bytes against 8 MiB. The last five minus first five medians gave −747,604 bytes against 2 MiB. Comparing equivalent recovery phases gave −5,272 bytes from cycle 100 to 1,000 and −936 bytes from 50 to 950. The Rust allocator recorded a high of 58.03 MiB during the workload. |
| GPU | Every sample recorded 1,179,648 accounted bytes and 262,144 glyph cache bytes. Peak and median growth were zero against 32 and 8 MiB limits. |
| Windows objects | 491–501 process handles, 10 GDI and 25–26 USER objects. All samples recorded 20 mutexes and 10 section handles. Committed mapped memory held at 31.52 MiB from cycle 50 onward, 15 MiB above the prior run's baseline. The trace does not identify the cause of that difference. |
| Process memory | Comparing the first and last five checkpoints, median working set rose 8.94 MiB, private working set 8.70 MiB and private commit 8.70 MiB. Working-set medians for successive blocks of four checkpoints were 326.91, 341.97, 341.54, 344.24 and 344.89 MiB. The last five rose 0.74 MiB over the preceding five. Sustained growth remains an open question for the longer run. |

Recompute the archived results without opening any windows.

```sh
python -B benchmarks/workbench.py --validate --output benchmarks/results/v0.6.0/m9/windows-dx12/b8-repaint
```

#### M9 frozen Windows candidate replay

**17 December 2026 (local) · 40/40 B7 traces and 1,000 functional B8 cycles passed.** The [subsequent eight-hour run](#b8-eight-hour-windows-run) used the same executable. The Windows replay used the last green main commit `b0f535c0a811346ac9e175a126368b432955c135` as the candidate. There was no 0.6.0 release-candidate tag. The manifests still identify 0.5.0.

The [frame report](results/v0.6.0/m9/windows-dx12/candidate/frames.json) records `b0f535c0a811+b7b92fa91e10a35c`. Pending benchmark documentation caused the runner to append a source fingerprint. All 345 tracked inputs checked across the manifests, lockfile, crates, assets, examples, benchmark code and tools matched the commit after line-ending normalization. Recomputing the fingerprint from Git gave the same suffix. The [input inventory](results/v0.6.0/m9/windows-dx12/candidate/inputs.json) uses `9c0c4f1` for the frozen 0.5.0 control. All five fixture hashes and the workbench fixture matched. Frame, resize and lifecycle reports share one executable SHA-256 with the [previous short replay](#b8-windows-replay-after-the-repaint-fixes).

Windows 11 build 26300, Ryzen 5 5600X on Balanced power, GeForce RTX 4060 DX12 driver 32.0.16.1088. The desktop used 3840 × 2160 at 60 Hz and 150% with a 1680 × 1050 secondary at 100%. Rust 1.100.1 built the release workbench with the default features including accessibility, plus devtools and headless. Runs used fresh processes and warm OS and driver caches.

**B7 and 1080p pan.** Each of pan/zoom, orbit with highlights, drag reversal and burst input ran five times at 1080p 1× and 4K 2×. Each trace had 32 warmup frames and 60 measured seconds. Of 1,440,000 offered revisions, 144,028 reached submission and 1,295,972 coalesced. Every final revision arrived. The lowest refresh coverage was 99.83%. Both windows stayed idle throughout each ten-second check.

| 1080p pan trial | Submission interval p95 (ms) | p99 (ms) | Longest (ms) | Intervals over 25 ms |
| --- | ---: | ---: | ---: | ---: |
| [1](results/v0.6.0/m9/windows-dx12/candidate/pan-1-1.txt.gz) | 17.1543 | 17.4614 | 59.2966 | 4/3,594 (0.111%) |
| 2 | 17.0391 | 17.3256 | 24.4514 | 0/3,600 |
| 3 | 17.1876 | 17.4717 | 20.0648 | 0/3,600 |
| 4 | 17.1357 | 17.4269 | 18.1188 | 0/3,600 |
| 5 | 17.3140 | 17.5404 | 17.9014 | 0/3,600 |
| Per-trace limit | 18.5 | 33.5 | — | 1% |

The [earlier 41/3,599 miss](results/v0.6.0/m9/windows-dx12/review/frames.json) did not recur. Trial 1 had four long intervals around 40.10–40.24 s. The first 50.9380 ms gap included 35.5920 ms in submission. The next three gaps of 59.2966, 28.5448 and 33.3299 ms included 50.8199, 26.4997 and 31.3144 ms in surface acquisition. The trace identifies where the time elapsed but cannot establish the underlying cause. The only other gaps above 25 ms were two in [1080p burst trial 3](results/v0.6.0/m9/windows-dx12/candidate/burst-1-3.txt.gz).

Across all 40 traces the worst p95 was 1.8072 ms for active CPU work and 8.1459 ms for the combined GPU span. The separate producer and composition p95 maxima were 0.5683 and 7.8787 ms on different traces. Worst latest-input-to-submit p95/p99 measured 23.2382/23.3889 ms. Worst submission interval p95/p99 measured 17.3567/17.6223 ms. All four [native resizes](results/v0.6.0/m9/windows-dx12/candidate/resize.json) at 150% hit plate 1000, presented in 11.01–13.41 ms and returned to idle. The two-display walkthrough remains the earlier physical check.

**Scenario and B8.** The [two close orders](results/v0.6.0/m9/windows-dx12/candidate/scenario.txt), [mixed edit and rollback](results/v0.6.0/m9/windows-dx12/candidate/smoke.txt), [viewport recovery](results/v0.6.0/m9/windows-dx12/candidate/recovery-smoke.txt) and [controller disconnect during orbit](results/v0.6.0/m9/windows-dx12/candidate/input-smoke.txt) passed. The separate fatal-exit recovery produced a [model](results/v0.6.0/m9/windows-dx12/candidate/recovery.model) and [2× crop](results/v0.6.0/m9/windows-dx12/candidate/crop.ppm) identical to the previous replay. Ten launches took 638.53 ms median and 774.55 ms maximum.

The [lifecycle run](results/v0.6.0/m9/windows-dx12/candidate/lifecycle.json) completed in 224.871 s. The 900 assemblies of 10,000 parts and 100 of 100,000 matched hashes and revisions, with 500 closes in each order. All 20 checkpoints matched the baseline resource counts. All 51 controlled recreations completed at 372.06 ms median, 381.72 ms p95 and 389.13 ms p99. The host presented once for style and 51 times for recovery. All 50 pending recovery paints finished before idle began. There were zero idle presentations in 1,000 intervals totaling 3.497 s.

| Measure from the [raw checkpoints](results/v0.6.0/m9/windows-dx12/candidate/endurance.txt) | Previous run | Candidate repeat |
| --- | ---: | ---: |
| Peak extra live Rust heap above cycle 50 | 4,704 B | 2,544 B |
| Rust heap change, cycles 100 → 1,000 | −5,272 B | −40 B |
| Rust heap change, cycles 50 → 950 | −936 B | −3,216 B |
| Accounted GPU / glyph cache at every checkpoint | 1,179,648 / 262,144 B | 1,179,648 / 262,144 B |
| Process handles / GDI / USER | 491–501 / 10 / 25–26 | 491–501 / 10 / 25–26 |
| Mutexes / section handles / mapped memory | 20 / 10 / 31.52 MiB | 20 / 10 / 31.52 MiB |
| Working set, first → last five medians | 335.94 → 344.88 MiB | 338.58 → 344.49 MiB |
| Working set / private working set / private commit change | +8.94 / +8.70 / +8.70 MiB | +5.91 / +5.86 / +6.52 MiB |
| Last five versus preceding five, working set / private commit | +0.74 / +0.68 MiB | +0.34 / +0.83 MiB |

The first and last five checkpoints differ in recovery phase mix. Their live-heap medians differed by −758,092 bytes. The two same-phase comparisons above are more informative. Successive four-checkpoint blocks balance both phases. Working-set medians were 337.72, 343.32, 342.27, 344.58 and 344.73 MiB. Private commit medians were 642.82, 648.53, 647.43, 649.41 and 650.11 MiB. The smaller overall working-set increase mainly reflects a higher starting median. The late increases prompted the [eight-hour check](#b8-eight-hour-windows-run).

**Regression controls.** The [control command](results/v0.6.0/m9/windows-dx12/candidate/controls.json) returned nonzero only for the historical [fully mounted tree](results/v0.6.0/m9/windows-dx12/candidate/cad.json). All five processes missed selection and toggle at 10k, with median p95 of 18.8187 and 193.4963 ms against 8 and 16 ms. B1–B6 and input passed for the workbench.

| Workload | Candidate result |
| --- | --- |
| [B1](results/v0.6.0/m9/windows-dx12/candidate/update.json) and [B2–B3](results/v0.6.0/m9/windows-dx12/candidate/assembly.json) | Pan 0.0292 ms p95. Virtual selection and expansion took 0.2705 and 1.5759 ms at 10k, 0.2269 and 1.3935 ms at 100k. |
| [B4](results/v0.6.0/m9/windows-dx12/candidate/geometry.json) and [B5](results/v0.6.0/m9/windows-dx12/candidate/live_views.json) | Crossing and enclosed queries took 0.2787 and 0.3083 ms p95. Live views measured 17.4798 ms p95. |
| B6 [commands](results/v0.6.0/m9/windows-dx12/candidate/commands.json), [workspace](results/v0.6.0/m9/windows-dx12/candidate/docking.json) and [properties](results/v0.6.0/m9/windows-dx12/candidate/properties.json) | Dispatch 0.0271 ms, submenu 0.5664 ms, restore 3.3884 ms and native handoff 21.6809 ms p95. Slower locale edit, apply and reject took 0.7177, 1.2121 and 0.8548 ms. |
| [Device replay](results/v0.6.0/m9/windows-dx12/candidate/devices.json) | Ten processes passed with no stuck buttons, surviving captures or extra edits. |
| [B9 release suite](results/v0.6.0/m9/windows-dx12/candidate/run.json) | All fixed budgets passed across 199 metrics and 12 editor samples. 52 live list nodes, 563,153 retained bytes, 32 canvas draws, zero idle submissions. First paint 582.96 ms. Gallery binary 13,765,120 bytes. |

The [legacy suite](results/v0.6.0/m9/windows-dx12/candidate/legacy.json) completed five CPU and five two-window trials. Median time to first presentation was 582.38 and 576.71 ms for surfaces 0 and 1. The [0.5.0 substitute](results/v0.6.0/m9/windows-dx12/candidate/substitute.json) recorded 512 runs.

**B9 build costs.** One [0.5.0](results/v0.6.0/m9/windows-dx12/candidate/build-050.json) and [candidate](results/v0.6.0/m9/windows-dx12/candidate/build.json) comparison measured 28.179 → 29.499 s for a clean build and 699.42 → 759.96 ms for the median of five template edits. In [three more pairs](results/v0.6.0/m9/windows-dx12/candidate/build-pairs) with alternating order, median clean time was 28.362 → 28.898 s (+1.9%) and median per-process template rebuild was 760.39 → 777.56 ms (+2.3%). Only the consumer rebuilt. The macros-only development binary grew from 533,504 to 591,872 bytes (+10.94%). The release gallery grew from 13,332,480 to 13,765,120 bytes (+3.25%).

**B9 timing review.** All ten [alternating release runs](results/v0.6.0/m9/windows-dx12/candidate/release/comparison.json) passed fixed limits. The comparison returned nonzero for 24 median increases above 5%. Five [companion pairs](results/v0.6.0/m9/windows-dx12/candidate/release/companions.json) cleared the dashboard and stylesheet increases. The 100-line caret still took 15.0 → 17.5 µs. [Ten isolated pairs](results/v0.6.0/m9/windows-dx12/candidate/release/notes.json) using the same editor binaries measured 18.50 → 17.85 µs. Only two pairs were over 5% slower. All editor checks passed.

Of the 21 graphics timings flagged, ten crossed 5% in [ten independent pairs](results/v0.6.0/m9/windows-dx12/candidate/release/probe-summary.json) and seven in [ten opposite-order pairs](results/v0.6.0/m9/windows-dx12/candidate/release/reverse.json). Five crossed in both. Across these 20 pairs the median p95 for the whole styled-list scroll through readback fell from 2.2743 to 2.1318 ms. Cards fell from 2.8957 to 2.8206 ms. Canvas render through readback rose from 6.3999 to 6.4606 ms (+0.95%).

**Readback profile.** Five additional alternating pairs used the [same patch](results/v0.6.0/m9/windows-dx12/candidate/release/readback.patch) in separate temporary exports of the two commits. The patch records the existing stage counters outside the timed work and extends each loop to 288 frames. The [raw profile](results/v0.6.0/m9/windows-dx12/candidate/release/readback.json) includes every frame, the column order and both executable hashes. The table shows 0.5.0 → candidate medians of per-process p95 in µs. The opening sample uses the original 32 list or 16 canvas frames. The final column uses frames 33–288.

| Stage | First ten pairs | Opposite order | Profile opening sample | Profile after warmup |
| --- | ---: | ---: | ---: | ---: |
| Styled list submission | 103.20 → 108.85 | 108.15 → 117.95 | 102.7 → 103.8 | 94.3 → 92.5 |
| Card list blocking poll | 942.00 → 1,025.30 | 1,108.65 → 1,262.45 | 968.6 → 1,081.5 | 1,248.7 → 1,091.2 |
| Canvas instance upload | 16.95 → 18.15 | 17.80 → 20.30 | 17.5 → 18.2 | 12.7 → 11.5 |
| Canvas map request | 1.80 → 1.90 | 1.85 → 2.00 | 2.0 → 1.8 | 1.5 → 1.4 |
| Canvas pixel copy | 41.80 → 45.10 | 40.95 → 58.70 | 41.2 → 48.8 | 6.1 → 6.0 |

All five increases disappeared after warmup. Instance bytes written matched frame for frame. With 16 samples, nearest-rank p95 is the maximum. In all ten profile processes the longest canvas frame came first. The opening card poll and canvas pixel copy still cost an extra 112.9 and 7.6 µs respectively. The corresponding opening whole-frame p95 fell from 2.7812 to 2.7070 ms and 6.6612 to 6.5238 ms. The poll includes waiting for GPU completion and callbacks. Pixel copy packs mapped data into a CPU image. Neither result establishes an on-screen pan cost. Retain the two opening costs for release review. No timing limit changed.

**Reproduction.** Run the workbench phases serially from the pinned checkout with DX12, offline Cargo and a fresh output directory. The commands below cover the short scenario only. Use the display description from the [report](results/v0.6.0/m9/windows-dx12/candidate/frames.json) on the reference desktop. The historical tree and relative B9 warnings produce the nonzero results described above.

```powershell
$dest = "target/candidate-repeat"
$flags = @("--reference", "--backend", "dx12", "--display", "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088", "--output", $dest)
python -B benchmarks/workbench.py --only frames --full @flags
python -B benchmarks/workbench.py --only resize @flags
python -B benchmarks/workbench.py --only lifecycle --cycles 1000 @flags
python -B benchmarks/workbench.py --only controls @flags
python -B tools/cad/repeat_release.py --output "$dest/release"
python -B tools/cad/repeat_release.py --output "$dest/release" --probes
python -B tools/cad/repeat_release.py --output "$dest/release" --companions
python -B tools/cad/repeat_release.py --output "$dest/release" --reverse
```

For the diagnostic, apply the patch to each temporary export and build with `cargo build --locked --offline --release -p silvan --features headless --example release_bench`. Run on DX12, candidate first in odd pairs. Each `trace` line contains the workload and the array of samples. Recompute the archived workbench and regression checks without opening windows using the following commands.

```sh
python -B benchmarks/workbench.py --validate --output benchmarks/results/v0.6.0/m9/windows-dx12/candidate
python -B tests/test_workbench.py
python -B tests/test_cad_bench.py
```

#### B8 eight-hour Windows run

**18 December 2026 · Passed on the first attempt.** The [release report](results/v0.6.0/m9/windows-dx12/b8-eight-hour/lifecycle.json) records one continuous 28,800,000 ms session from approximately 00:17 to 08:17 Eastern. The runner exited 0 with full sampling enabled. No time from earlier attempts contributed. Checkout `15be5303a75c` added benchmark evidence to `b0f535c`. The executable SHA-256 and all five fixture hashes match the [frozen Windows candidate](#m9-frozen-windows-candidate-replay).

The reference desktop ran Windows 11 build 26300 on a Ryzen 5 5600X with Balanced power, GeForce RTX 4060 and DX12 driver 32.0.16.1088. The host used 3840 × 2160 at 150% with a 1680 × 1050 secondary at 100%. Rust 1.100.1 built the release workbench with default features including accessibility, plus devtools and headless. Processes started fresh with warm OS and driver caches. A temporary Windows execution request kept the display and system awake during the run.

| Check | Observed result |
| --- | --- |
| Startup and recovery | Ten launches took 725.13 ms median and 821.94 ms maximum against limits of 1,500 and 2,500 ms. The forced exit, separate-process recovery and [two close orders](results/v0.6.0/m9/windows-dx12/b8-eight-hour/scenario.txt) passed. The [restored model](results/v0.6.0/m9/windows-dx12/b8-eight-hour/recovery.model) and [2× crop](results/v0.6.0/m9/windows-dx12/b8-eight-hour/crop.ppm) matched the candidate byte for byte. |
| Documents | All 900 assemblies of 10,000 parts and 100 of 100,000 matched their saved hashes, revision 4, Width focus and undo/redo depths 2/0. Each close order ran 500 times. |
| Resource retirement | Every checkpoint matched all 12 resource counts. One accessibility adapter remained with the host. No captures, pickers, producer bindings or producer targets survived. |
| Device recovery | All 51 controlled recreations completed. Median 409.92 ms, p95 490.59 ms and p99 496.35 ms. The test used a healthy DX12 device. |
| Repaint and idle | Of 1,052 host presentations, the first recorded cause was style once, focus loss 1,000 times and recovery 51 times. All 50 pending recovery frames arrived before idle entry, a median wait of 7.69 ms. **Zero idle presentations** across 1,000 intervals totaling 28,524.98 s (99.05% of elapsed time). |
| Live Rust heap | Peak increase of 1,960 bytes from cycle 50 against 8 MiB. Last five minus first five medians gave −774,324 bytes against 2 MiB. The high-water mark during the workload was 60,783,068 bytes. |
| GPU memory | 1,179,648 accounted bytes and 262,144 glyph cache bytes at all 20 checkpoints. Peak and median increases were zero against 32 and 8 MiB. |
| Windows objects | 505–507 handles, 10 GDI and 24–25 USER objects. Every sample had 20 mutexes and 10 section handles. Committed mapped memory rose by one 4,096-byte page at cycle 200 and stayed at 31,629,312 bytes through cycle 1,000. |

**Process memory.** The [raw trace](results/v0.6.0/m9/windows-dx12/b8-eight-hour/endurance.txt) records a checkpoint every 50 cycles. Device recovery ran on cycle 1 and every 20 cycles thereafter. Samples 100, 200, …, 1,000 therefore follow recovery immediately. Samples 50, 150, …, 950 follow it by ten cycles. The first five checkpoints include three of the latter, while the last five include three of the former. The table retains the original comparison and also compares the first and last five samples of each phase separately.

| Change in median | All checkpoints | Immediately after recovery | Ten cycles later |
| --- | ---: | ---: | ---: |
| Working set | +67.21 MiB | +3.18 MiB | +1.35 MiB |
| Private working set | +67.16 MiB | +3.12 MiB | +1.30 MiB |
| Private commit | +227.30 MiB | +3.58 MiB | +1.39 MiB |
| Live Rust heap | −774,324 B | −664 B | +392 B |

Working set and private commit fell at **every** checkpoint following a higher recovery sample, nine comparisons in total. The median drops were 63.48 and 224.25 MiB respectively. Blocks of four consecutive samples contain two of each phase. Their working-set medians were 241.45, 246.72, 261.47, 261.24 and 262.04 MiB. Private commit medians were 465.62, 470.35, 485.42, 485.24 and 486.55 MiB. Comparing individual endpoints, live heap changed by +872 bytes from cycle 100 to 1,000 and +64 bytes from 50 to 950.

**Decision.** The Windows eight-hour limits passed. Recovery timing accounts for most of the difference between the first and last five process samples. The smaller changes within phases had no matching rise in live resource counts, GPU allocations or queue handles. The counters cannot attribute all private allocations or establish behavior beyond eight hours. Linux and macOS use [hosted 100-cycle checks](#hosted-workbench-checks) for 0.6.0.

The report includes the original invocation. Recompute the archived measurements and the phase comparisons offline with the following commands.

```sh
python -B benchmarks/workbench.py --validate --output benchmarks/results/v0.6.0/m9/windows-dx12/b8-eight-hour
python -B tests/test_workbench.py
```

## M10 release qualification

**Accepted for 0.6.0 on 18 December 2026.** The project owner accepted the [M9 eight-hour run](#b8-eight-hour-windows-run) for long-session memory, the M10 [40-minute frame series](#b7-frame-series) and [1,000 cycles](#b8-short-run-and-recovery), and the focused monitor retest on `94d72cc`. The nine crates’ implementation files were unchanged. The example changed between builds. The original traces retain their measured durations and revisions. No further full repeat is required. Live Japanese IME and a physical 200% display remain unverified and nonblocking.

**18 December 2026 · [Decision record](../docs/roadmap-v0.6.0.md#m10-decision-record) · [Evidence](results/v0.6.0/m10)**

The main Windows series used clean commit `4d404eb6243add357e761f0c47cef80025326755` and baseline `9c0c4f1`. Windows 11 build 26300, Ryzen 5 5600X, Balanced, RTX 4060 DX12 driver 32.0.16.1088, Rust 1.100.1. The 3840 × 2160 display ran at 60 Hz and 150%, the 1680 × 1050 display at 100%. Use the [input fingerprints](results/v0.6.0/m10/inputs.json) and per-report arguments for the fixtures, seeds and cache policies. Archived control commands use checkout-relative output paths. The [WSLg](../docs/roadmap-v0.6.0.md#m10-evidence) and [hosted runs](results/v0.6.0/m10/hosted) are separate.

### B1–B6 on the frozen candidate

These timings are medians of five per-process warm p95s in milliseconds. Each workload passed its own correctness and timing checks. The controls also run the older fully mounted tree separately.

| Check | Measurements and outcome |
| --- | --- |
| [B1 update](results/v0.6.0/m10/windows-dx12/controls/update.json) | Pan 0.0246. The structural checks passed. |
| [B2–B3 virtual assembly](results/v0.6.0/m10/windows-dx12/controls/assembly.json) | Select and expand took 0.1974 and 1.2606 at 10k, 0.2096 and 1.2198 at 100k. At 100k pan took 0.0032. |
| [B4 indexed drawing](results/v0.6.0/m10/windows-dx12/controls/geometry.json) | Exhaustive comparisons passed. Slowest 100k point case 0.0105, crossing 0.2735, enclosed 0.2991. |
| [B5 live views](results/v0.6.0/m10/windows-dx12/controls/live_views.json) | All five passed. Warm registration p95 17.5271, p99 17.6603. |
| [B6 commands](results/v0.6.0/m10/windows-dx12/controls/commands.json) and [docking](results/v0.6.0/m10/windows-dx12/controls/docking.json) | Dispatch 0.0189, filter 0.7850, submenu 0.4788, split 1.0846, restore 3.1649, native detach 18.5792. |
| [B6 properties](results/v0.6.0/m10/windows-dx12/controls/properties.json) and [device replay](results/v0.6.0/m10/windows-dx12/controls/devices.json) | Slower of the decimal-point and comma trials per operation was 0.6225 edit, 0.9699 apply and 0.6992 reject. No stuck buttons, retained captures or extra edits. |

**The [combined command](results/v0.6.0/m10/windows-dx12/controls/controls.json) exited 1.** The [historical 10k tree](results/v0.6.0/m10/windows-dx12/controls/cad.json) failed selection and toggle in all five processes, at 18.4673 and 163.8779 ms against 8 and 16 ms. [0.5.0](results/v0.6.0/m10/windows-dx12/controls/cad.baseline.json) took 97.1453 and 1013.2106 ms. Large assemblies in this qualification use the M2 virtual explorer. Keep the persistent-row tree for small outlines. Both missed targets remain visible in the replay. The [0.5.0 workbench substitute](results/v0.6.0/m10/windows-dx12/controls/substitute.json) measured 51.1791 and 50.9003 ms p95 at the two scales.

### B7 frame series

All [40 one-minute traces](results/v0.6.0/m10/windows-dx12/frames.json) passed. The workbench ran in release mode with defaults, devtools and headless, warm driver and OS caches and a separate process per trace. The 15,430,144-byte executable had SHA-256 `c665fef91f3ff532a0dd17781f2f5a80813a7b83c8263c3ba37fd9bf1c4f0116` throughout B7, native resize and B8. The harness scheduled 1,440,000 input revisions. All final revisions arrived. There were **zero intervals over 25 ms** and zero settled submissions. The table gives the medians of five runs in ms. The scale is the benchmark target scale.

| Target and input | Active CPU p95 | GPU span p95 | Input to submit p95 | Interval p95 | Interval p99 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 1080p 1× pan | 1.3256 | 5.5030 | 2.0675 | 17.0465 | 17.2230 |
| 1080p 1× orbit | 1.3229 | 2.5559 | 1.9257 | 17.0666 | 17.1436 |
| 1080p 1× reversal | 1.2391 | 3.2031 | 1.9267 | 17.0382 | 17.1787 |
| 1080p 1× burst | 1.2941 | 3.1949 | 2.0455 | 17.0523 | 17.1986 |
| 4K 2× pan | 1.2422 | 7.8111 | 1.9339 | 17.0626 | 17.2109 |
| 4K 2× orbit | 1.2346 | 5.5112 | 1.8598 | 17.0486 | 17.1689 |
| 4K 2× reversal | 1.2204 | 7.9043 | 1.8287 | 17.0506 | 17.1625 |
| 4K 2× burst | 1.2327 | 7.8520 | 2.1439 | 17.0473 | 17.1921 |

The highest individual p95s were 1.3852 ms active CPU, 7.9360 ms GPU span, 2.5913 ms input to submit and 17.2297 ms between frames. The highest p99s for the last two were 2.8033 and 17.5268 ms. **1080p pan** p99 was 17.3092, 17.2230, 17.1134, 17.1695 and 17.3810 ms. The M9 late-interval excursion did not recur.

### B8 short run and recovery

[Ten fresh launches](results/v0.6.0/m10/windows-dx12/lifecycle.json) took 604.10 ms median and 688.74 ms maximum with warm OS and driver caches. The [scenario](results/v0.6.0/m10/windows-dx12/scenario.txt) saved revision 4 with hash `067b0b2c396a8559` in AB and BA order. The separate fatal process, recovered file and 100 × 40 [crop](results/v0.6.0/m10/windows-dx12/crop.ppm) passed. [Resize](results/v0.6.0/m10/windows-dx12/resize.txt) took 13.9811, 12.7170, 10.7863 and 12.0395 ms at 150%. Every pick returned plate 1000 and both windows stayed idle for ten seconds.

The [1,000-cycle run](results/v0.6.0/m10/windows-dx12/endurance.txt) took 193.226 s. All 51 recoveries passed with median 352.80 ms and p95 365.22 ms. Of 1,052 host presentations, one began with style, 1,000 with focus loss and 51 with device recovery. The 49 recovery waits were not presentations. No idle interval submitted a frame.

- All 20 checkpoints had the same live resource counts and 1,179,648 GPU bytes. Live heap peaked 27,816 bytes above the initial checkpoint. Comparing the same recovery phases, cycles 50 to 950 gained 5,536 bytes and 100 to 1,000 lost 3,752 bytes. The mixed-phase median difference of −758,708 bytes overstates the reduction.
- The handle range was 504–514, with a median change of −5. Each checkpoint had 20 mutexes, 10 sections, 10 GDI objects and 31,731,712 mapped bytes. USER objects ranged from 23 to 25.
- Working-set medians in successive groups of five were 336.715, 344.480, 347.453 and 347.406 MiB. Private commit was 645.902, 653.570, 656.422 and 656.559 MiB. The early rise slowed without matching growth in live resources. The [accepted eight-hour result](#b8-eight-hour-windows-run) was measured separately on the M9 executable.

### B9 candidate comparisons

**All fixed budgets passed.** The [release suite](results/v0.6.0/m10/windows-dx12/controls/run.json) recorded 199 metrics and 12 editor samples. The list retained 563,153 bytes and 52 nodes. Canvas draws stayed at 32, idle submissions at zero. The [legacy consumer](results/v0.6.0/m10/windows-dx12/controls/legacy.json) passed five CPU runs and five two-window trials. The median time to the later first presentation was 576.97 ms.

The [five alternating pairs](results/v0.6.0/m10/windows-dx12/release/comparison.json) passed all fixed checks. Median first paint moved from 528.29 to 526.85 ms. The release gallery grew from 13,332,480 to 13,765,120 bytes (+3.25%). The comparison exited 1 for 28 median increases over 5%. All nine dashboard and editor flags cleared in [five independent pairs](results/v0.6.0/m10/windows-dx12/release/companions.json). Dashboard readback frame p95 was 2.9776 → 2.8691 ms, 1,000-line note edit p95 983.3 → 980.4 µs and editor color workload mount 565.37 → 555.27 ms.

**Graphics investigation.** Of the 19 other flags, seven repeated in [ten probe pairs](results/v0.6.0/m10/windows-dx12/release/probe-summary.json) and four in [ten pairs starting in the opposite order](results/v0.6.0/m10/windows-dx12/release/reverse.json). Two repeated in both orders. The table gives median per-process p95 in µs from 0.5.0 → 0.6.0. The [extended profile](results/v0.6.0/m10/windows-dx12/release/readback.json) used five more pairs from identically instrumented source exports. It records 256 frames after 32 warmups and 32 text samples after eight warmups.

| Stage | First ten pairs | Opposite order | Extended profile |
| --- | ---: | ---: | ---: |
| Styled list blocking wait | 622.90 → 710.05 | 343.80 → 717.60 | 241.4 → 247.5 |
| Raster text encoding at 8× | 92.60 → 98.90 | 86.35 → 93.80 | 75.4 → 77.1 |
| M9 watch, card list wait | 1656.90 → 1623.00 | 1615.95 → 1687.60 | 646.9 → 643.0 |
| M9 watch, canvas pixel copy | 39.45 → 40.80 | 56.00 → 47.50 | 30.4 → 4.9 |

The poll measures how long the CPU still has to wait for completion and callbacks during synchronous readback. The wait increased 2.5% after warmup, with identical instance writes and an improvement in the complete styled list frame from 1.4955 to 1.4063 ms. Interactive frames do not perform this synchronous copy. For text the original five warm samples make p95 the slowest encode. In the extended profile CPU encoding increased by 1.7 µs (+2.3%), GPU p95 held at 101.376 µs and preparation fell from 661.5 to 640.5 µs. The opening canvas pixel copy still cost 35.4 versus 33.4 µs. Neither of the two repeated flags exceeded 5% after warmup. Accept the observed short-sample variability. Keep the original flags and all thresholds.

**Build costs.** [Five fresh build pairs](results/v0.6.0/m10/windows-dx12/build-pairs) measured 22.897 → 23.728 s (+3.6%) for clean builds and 609.67 → 650.71 ms (+6.7%) for the median template edit. Only the consumer rebuilt. In [ten more pairs](results/v0.6.0/m10/windows-dx12/build-pairs/template.json) with separate warm targets, five edits per block and Cargo artifact timestamps, median wall time increased from 794.74 to 810.48 ms (+2.0%). Only two of ten pairs exceeded 5%. The interval from the last fresh dependency to the rebuilt executable rose from 479.97 to 504.48 ms (+5.1%), partially offset by a shorter wait for fresh dependencies. This interval includes compilation, linking and reporting. Accept the small development-time increase. Every edited ID reached the executable without a dependency rebuild.

The macros-only development executable grew from 533,504 to 591,872 bytes (+10.94%) in the original build pairs. In the isolated follow-up the candidate measured 592,384 bytes. Of the 58,880 extra bytes in that pair, 43,520 were code, 10,240 read-only data and 5,120 exception metadata. The [mount profile](results/v0.6.0/m10/windows-dx12/release/readback.json) also shows 72 → 96 bytes for the view value but the same median 191,604 additional live heap bytes for the 1,000-node scene. This profile does not assign the binary growth to individual features. Accept the larger on-disk footprint for this release. Retain both development and release sizes for future comparisons.

### Physical monitor follow-up

**Corrected build `94d72cce8bd7`, focused checks only.** The initial [drag](results/v0.6.0/m10/monitor-fix/stalled-1.txt) and [repeat](results/v0.6.0/m10/monitor-fix/stalled-2.txt) on `4d404eb` both stopped progressing after the first resize. During a native move the DPI change could replace the requested size. With no further presentation the old test could wait for the full ten-minute harness timeout. Both stalled processes were stopped. The corrected guided test retries every 250 ms with a ten-second deadline per outstanding request. Once the scale changes or a size is accepted, pending callbacks from that step cannot resize the next step.

The [corrected physical trace](results/v0.6.0/m10/monitor-fix/monitor-walk.txt) took 12.21, 264.70, 19.29 and 261.17 ms from request to presentation. The second and fourth times each include one retry. The four picks and ten-second idle check passed. [Ordinary resizes](results/v0.6.0/m10/monitor-fix/resize.txt) on the same binary took 13.63, 12.62, 11.87 and 8.86 ms. The new [archive checksums and example results](results/v0.6.0/m10/monitor-fix/candidate.json) are specific to the follow-up. The frame and endurance results above belong to the earlier executable. Use the [walkthrough](../docs/workbench.md#monitor-walkthrough) to repeat the physical test.

### Reproduce the M10 checks

Use the clean release commit, the reference displays and a new output directory per qualification. Keep the source revision and binary unchanged between the frame and lifecycle runs. Run timed tests serially. `--only controls` runs B1–B6, device replay, release and legacy clients, build costs and finally the historical paired replay. Expect exit 1 for the historical comparison above. The alternating B9 command also returns 1 for a comparison flag. Check `budget_failures` separately and run all three follow-ups.

```sh
python -B benchmarks/workbench.py --backend dx12 --reference --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/m10-windows --only frames --full
python -B benchmarks/workbench.py --backend dx12 --reference --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/m10-windows --only lifecycle --cycles 1000
python -B benchmarks/workbench.py --backend dx12 --reference --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/m10-windows --only resize
python -B benchmarks/workbench.py --backend dx12 --reference --display "3840x2160 60Hz 150%, 1680x1050 100%, RTX 4060 DX12 32.0.16.1088" --output target/m10-windows/controls --only controls
python -B tools/cad/repeat_release.py --output target/m10-windows/release
python -B tools/cad/repeat_release.py --output target/m10-windows/release --probes
python -B tools/cad/repeat_release.py --output target/m10-windows/release --reverse
python -B tools/cad/repeat_release.py --output target/m10-windows/release --companions
```

For build costs run `python -B tools/baseline/build_cost.py FILE` five times per version with distinct output paths. Append `--revision 9c0c4f1` for the baseline. Alternate which version goes first, starting with 0.5.0. For the extended profiles apply [this patch](results/v0.6.0/m10/windows-dx12/release/readback.patch) only to temporary exports of each revision. Build `cargo build --locked --offline --release -p silvan --features headless --example release_bench`. Run each executable five times on DX12, alternating order and starting with the candidate. The `trace` lines give the sample arrays in the [profile](results/v0.6.0/m10/windows-dx12/release/readback.json).

The following offline checks use the checkout containing this report. The last command reproduces the two legacy tree misses and exits 1.

```sh
python -B tests/test_workbench.py QualificationChecks
python -B benchmarks/workbench.py --validate --output benchmarks/results/v0.6.0/m10/windows-dx12
python -B benchmarks/cad.py --reference --validate benchmarks/results/v0.6.0/m10/windows-dx12/controls/cad.samples.json --output target/m10-tree-audit.json
```
