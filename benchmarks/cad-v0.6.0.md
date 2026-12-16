# Silvan 0.6.0 CAD benchmark specification

**Measured baseline and acceptance tests for the [development plan](../docs/roadmap-v0.6.0.md).** The initial assessment and the [M0 replay](#m0-baseline-replay) are separate measurements of 0.5.0. [B1 passed on the M1 build](#m1-verification). B2–B9 still require qualification on the release candidate. The existing [release budgets](budgets.json) remain in force.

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

## B7. Desktop workbench

Use the [full workbench](../docs/roadmap-v0.6.0.md#workbench-acceptance-scenario) with 10k assembly leaves, the 10k retained drawing, a 200-property grid and a second panel containing a depth-tested WGPU scene of 10,000 instanced boxes. M0 froze the [mesh and shader](../tools/cad/boxes.wgsl) and [camera, visible count and overlay replay](../tools/cad/workbench.json). Both WGSL entry points passed Naga validation. Rendering and timing the combined scene remain open. Use a deterministic 0.5.0 substitute where a new widget is unavailable and label that result separately. Keep one independent document idle. Run with access adapters active.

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

Also measure first launch through the first interactive workbench frame with a prepared in-memory model. Target ≤ 1.5 s median and ≤ 2.5 s maximum across ten launches. Run a 1× → 1.5× → 2× → 1× monitor move during a second trace. Report resize and device recovery stalls separately, verify final physical size and input mapping, and require idle recovery. Keep 120 Hz and additional adapters as characterization runs.

## B8. Endurance and failures

Run one eight-hour reference session with at least 1,000 document open/edit/save/close cycles, 100 pane detachments, 100 worker cancellations, 20 failed saves, 10 malformed workspace restores and five controlled renderer recreations. Alternate close orders. Include a 100k assembly, fractional scrolling and editor recycling. Run a shorter 100-cycle functional sequence on every required physical backend. Reserve fatal-error injection for a separate process.

- After a 50-cycle warmup, record the same quiescent state every 50 cycles. Drain callbacks, complete GPU work, collect retired bindings and keep the same baseline documents open. Compare live Rust heap, accounted GPU allocations, object counts and OS working set separately.
- Require exact baseline counts for windows, documents, mounted rows, effects, handlers, captures, pending pickers, subscriptions, registered producers and device targets. No retired resource may remain reachable. A closed window cannot receive an action.
- At every checkpoint cap extra live Rust heap at 8 MiB and extra accounted GPU allocations at 32 MiB over the warmed baseline. Compare the median of the first and last five checkpoints. Growth must be ≤ 2 MiB CPU and ≤ 8 MiB GPU. Investigate any sustained working-set growth even if allocator counts pass. Record cache occupancy, peak use and recovery spikes.
- Validate saved revisions and document hashes after reopen, after a failed save and after recovery from a forced exit. Zero lost committed changes, incorrect dirty flags, stale replies, hangs, unexpected fatal errors or idle submissions. Preserve the first failing trace and revision.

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

The [M0 runner](#reproduce-or-audit) covers the original assessment and paired control runs. The [B1 runner](#m1-verification) covers bounded updates. Add the remaining workloads and limits with their owning milestones. Preserve the historical profile so that future results can still be compared with 0.5.0.
