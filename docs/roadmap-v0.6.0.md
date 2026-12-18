# Silvan 0.6.0 development plan

**M10 complete · [0.6.0 accepted at A−](#m10-decision-record) · 18 December 2026 · Baseline 0.5.0 at `9c0c4f1` · [Integrated workbench](#m9-integrated-workbench)**

A designer should be able to pan a drawing beside a large assembly tree, edit several parts in one operation, detach a second view, and recover from a failed save without losing work. The primary deliverable is a runnable **CAD workbench** built through Silvan’s public Rust API. Every milestone adds a testable part of that workflow.

**Current decision.** Use the [virtual assembly explorer](collections.md#virtual-assembly-explorer) for large models, [indexed hit regions](canvas.md#cycling-and-directional-selection) for dense drawings and [live GPU views](canvas.md#adding-a-view-after-presentation) for independent cameras. Keep `tree()` for outlines that require persistent row IDs. Use one [command registry](input.md#commands-and-shortcuts) per window. The [workspace](input.md#docking-and-document-workspaces) and [property inspector](#m7-property-inspector) passed B6. The [M8 input replay](#m8-input-and-accessibility) passed. Pen, touch and trackpad input are experimental with automated coverage. The [M9 workbench](workbench.md) passed the [Windows and hosted checks](#m9-evidence). The [M10 release candidate](#m10-decision-record) passed the 40-minute frame series and 1,000 cycles. The project owner accepted those runs, the M9 eight-hour run and the focused monitor retest for 0.6.0. Japanese IME and a physical 200% display remain open and nonblocking.

**Desktop scope for 0.6.0.** Windows DX12 is the physical hardware qualification target. Linux and macOS are supported and receive mandatory hosted CI coverage. Physical Linux and macOS configurations are **experimental and unverified**. Testing them on physical hardware is outside this release. Keep hosted results separate from Windows hardware evidence.

## What earns an A−

This is a proposed product acceptance standard for a professional desktop CAD **UI**. The earlier C+ was an engineering judgment. Reassess the candidate against the following tests. Each row is required, and missing evidence leaves that row open.

| Decision | Required evidence under the [0.6.0 decision](#m10-decision-record) |
| --- | --- |
| Does a large assembly stay interactive? | M1–M2 and B1–B3 pass with 10,000 and 100,000 loaded leaves. The 10,000-leaf targets are ≤ 4 ms p95 for pan, ≤ 8 ms for selection and ≤ 16 ms for a branch toggle. |
| Can a user trust the viewport? | M3–M4 and B4–B5 pass. Indexed picks agree with exhaustive queries. Two live views survive independent scaling, late registration and device recreation. |
| Can a professional work without fighting the UI? | M5–M8 and B6 pass. All steps in the [acceptance scenario](#workbench-acceptance-scenario) work by keyboard and pointer, with accessible alternatives for spatial operations. |
| Is actual desktop use responsive and recoverable? | M9 and B7–B8 pass. The combined 4K workload meets the frame pacing target. The endurance run has no lost edits, stale actions, resource leaks or idle submissions. |
| Can a team adopt and ship it? | M0, M10 and B9 pass. Physical desktop evidence, downstream migrations, packaged examples, repeatable results and known limits are available. |

**A− requires all five decisions to pass.** No averaging across workloads or platforms. Any reproducible data loss, wrong-object edit, crash, unrecoverable focus trap or silent unsupported configuration blocks approval. An A additionally requires an independent downstream CAD pilot with a representative model and a second physical GPU class meeting the same interaction targets. Track those as stretch evidence. An earlier preview may report partial coverage without claiming A−.

## Scope and ownership

| Layer | Owns in 0.6.0 |
| --- | --- |
| `silvan-schema`, `silvan-compiler`, `silvan-macros` | Shared immutable types and event vocabulary where needed. Keep inline and file templates equivalent, retain located errors and compile assets on the host. |
| `silvan-core`, `silvan-text` | Signals, document updates, tree projection, focus, navigation, input, commands, accessibility and reusable editing behavior. Preserve shared shaping and IME geometry. |
| `silvan-vector`, `silvan-core` canvas | Path math and exact geometry tests in vector. Camera, retained instances, screen-space tolerance, query ordering and input in core. |
| `silvan-wgpu`, `silvan-winit` | Device resources, surface binding and recovery in WGPU. Event delivery, native windows, scale changes, device adapters and redraw scheduling in Winit. |
| `silvan` | Additive public controllers, views, feature forwarding and migration examples. Prototype reusable widgets here before proposing another crate. |
| Workbench application | Model IDs, units and expression evaluation, constraint rules, snapping, 3D rendering and picking, transactions, project files and recovery policy. Supply small reference implementations behind public interfaces. |

Keep Rust 1.95 and current default features. Keep core and compiler independent of Winit and WGPU. Headless builds must remain window-free. Optional native integrations use weak feature forwarding and expose capability checks or typed errors. Preserve the current `tree()` identity contract for small trees. Make recycling explicit in the scalable alternative. All new names and file paths below are proposals.

## Delivery sequence

Estimates are **engineering weeks of effort**, including tests and documentation. They assume familiarity with the codebase, existing desktop infrastructure and access to test hardware. They exclude waiting for equipment and the optional pilot. The original estimate was 42–65 weeks. The M7 review leaves 9–14 engineering weeks for M8–M10. Calendar time depends on staffing and overlap.

| Milestone | Depends on | Effort | Demonstrable result |
| --- | --- | ---: | --- |
| [M0](#m0-baseline-and-test-fixtures) | 0.5.0 | 2–3 | **Complete.** Reproducible baseline, frozen consumer and failing performance checks |
| [M1](#m1-bounded-update-work) | M0 | 3–5 | **Complete.** Responsive canvas inside a multi-panel document |
| [M2](#m2-assembly-tree) | M1 | 5–8 | **Complete.** Virtualized, accessible, multi-select assembly explorer |
| [M3](#m3-picking-and-coordinate-precision) | M0 | 4–6 | **Complete.** Indexed point picks, directional marquees and a rebased drawing |
| [M4](#m4-live-gpu-viewports) | M0 | 4–6 | **Complete.** Independent GPU views created and retired during a session |
| [M5](#m5-commands-and-menus) | M0 | 4–6 | **Complete.** Rebindable commands, nested menus, toolbars and searchable palette |
| [M6](#m6-docking-and-documents) | M1, M4, M5 | 7–11 | **Complete.** Keyboard docking, transactional detachment, document histories and versioned layouts |
| [M7](#m7-property-inspector) | M2, M5 | 4–6 | **Complete.** Mixed-value editing with validation, units and single-step undo |
| [M8](#m8-input-and-accessibility) | M2, M3, M5 | 3–5 | **Complete.** Accessible navigation and device replay passed. Pen, touch and trackpad remain experimental |
| [M9](#m9-integrated-workbench) | M1–M8 | 4–6 | **Complete.** [Windows DX12](#m9-evidence) passed all 40 B7 traces and eight hours of B8. All five hosted configurations passed 100 cycles each. |
| [M10](#m10-release-qualification) | M9 | 2–3 | **Accepted with two nonblocking hardware checks open.** Verified kit, [platform results and decision record](#m10-decision-record) |

Use the two-document workspace, inspector, explorer and canvas for M8 input and accessibility checks. Arrange the remaining [Windows equipment](#desktop-baseline-and-m10-equipment) for M10. M9 integrates the completed tools.

### Delivery checkpoints

| Review | Proceed when | If the check fails |
| --- | --- | --- |
| Scalability after M1–M3 | [B1–B4](../benchmarks/cad-v0.6.0.md#b1-update-work) **passed** on the [M3 reference build](#m3-picking-and-coordinate-precision). | Separate the original tree, virtual tree and canvas-only traces. Fix repeated work before increasing panel complexity. |
| Desktop integration after M4–M8 | [B5 passed with docking on M6](../benchmarks/cad-v0.6.0.md#m6-verification). [B6 passed on M7](../benchmarks/cad-v0.6.0.md#m7-verification). M8 passed replay. Retain automated pen, touch and trackpad checks. A failed detach leaves the original editor usable. | Exercise registration failure and focus transfer independently. Keep the last working single-window layout available during development. |
| Candidate freeze before M9 | Public API, fixtures, benchmark limits and the hardware matrix have been reviewed. | Re-estimate outstanding work and publish a preview if needed. Defer the independent pilot, vendor-specific device packages and cosmetic customization first. |
| Release decision after M10 | [B7–B9](../benchmarks/cad-v0.6.0.md#b7-desktop-workbench) and every A− row have evidence. | Keep the failed row open with its reproducer and owner. Rerun the affected workflow and integrated suite after the fix. |

## Workbench acceptance scenario

Grow `examples/cad_workbench` from the [part inspector](../examples/viewport/view.rs), [drafting scene](../examples/drafting/scene.rs) and [editor lifecycle](../examples/editor_preview/main.rs). Use only the facade and public application hooks. Maintain a deterministic event replay and a human walkthrough of the same document.

1. Open assembly A with 10,000 parts, a tree, property grid, drawing, commands and a second live WGPU view. Open B with independent history. Edit A while B remains idle.
2. Pan, zoom, orbit, hover a thin edge and drag a crossing marquee. Reveal a part from the drawing. Filter the tree, select three nonadjacent parts and inspect their mixed widths. Verify model keys and highlight order after every action.
3. Enter an invalid length, correct it to `1/2 in + 2 mm` and commit **14.7 mm** to all three parts. Undo and redo once each. Start a handle drag and cancel it. Check original values, final revision and focus against the replay log.
4. Float the inspector, split a viewport, move it to a different display scale and re-dock it. Restore the saved layout with one display missing. Repeat with the keyboard. Recreate the GPU device while a draft exists.
5. Simulate a failed save, retry, and edit while the retry is pending. A stale success must leave the newer edit dirty. Cancel close, save the latest revision, close A, use B and then close B. Reverse close order on the next run.
6. Reopen the file and compare its canonical model hash with the last saved revision. Export an offscreen crop at 2× and check geometry, dimensions, clipping and absence of editor overlays. Verify released resources and the idle peer throughout.

## M0. Baseline and test fixtures

**Owners** · Benchmarks, facade, release engineering · **Artifact** · Downstream 0.5.0 workbench fixture and one command that produces a machine-readable comparison.

- [x] Preserve the 0.5.0 [public API inventory](../tools/baseline/api-0.5.0.json), example consumers, feature graph and existing [performance budgets](../benchmarks/budgets.json). Add fixtures for a keyed tree, typed editor, canvas and device producer.
- [x] Recreate the [assessment workloads](../benchmarks/cad-v0.6.0.md#observed-on-050) outside `target/`. Freeze data generators, ordered input, fonts, expected states and hashes. Use the same client on both revisions where possible. Record the minimal adapter for a new virtual tree separately.
- [x] Add a CAD benchmark mode beside [the existing runner](../benchmarks/run.py) with per-stage timings, per-view counters and raw samples. Add tests for missing cases, an incorrect pick, a stale edit, negative or nonfinite values, invalid hardware and a deliberately missed budget.
- [x] Identify machines, display scales, readers, IMEs and input devices for M10. Reproduce the [0.5.0 desktop limits](release-0.5.0.md#platform-evidence-and-remaining-limits) before changing the host.

**Accept when** a clean 0.5.0 checkout with the new harness reproduces the 40,414-node case and the correct end states. Record fresh distributions separately. The validator must reject the recorded 52.04 ms pan against the 4 ms budget and distinguish unsupported measurements from zero. The unchanged release suite still passes.

**Accepted 15 December 2026.** [Run the baseline with one command](../benchmarks/cad-v0.6.0.md#reproduce-or-audit). The [comparison](../benchmarks/results/v0.6.0/9c0c4f1/windows-dx12/cad.json) records the failed 0.6.0 performance targets separately from M0 correctness. Silvan’s runtime, manifests, public API, examples and release budgets are unchanged. This is the starting point for M1–M10.

| M0 check | Evidence and outcome |
| --- | --- |
| Frozen 0.5.0 inputs | The [inventory](../tools/cad/snapshot-0.5.0.json) matched a clean export of `9c0c4f160df67fb92289290dda8fa98b9893e5f7` for 68 source files and 21 feature profiles. The API comparison matched 224 public paths. The consumer checks covered 19 facade binaries, the standalone backend and 14 optional features. |
| Original workloads and end states | The [raw trace](../benchmarks/results/v0.6.0/9c0c4f1/windows-dx12/cad.samples.json) contains five independent runs of each group. The 10k tree mounted 40,414 nodes with 103 visible keys. All 2,480 CPU actions, 20 typed edits and 15 device frames matched the expected results. See the [fresh distributions and virtual-tree adapter plan](../benchmarks/cad-v0.6.0.md#fresh-distributions). |
| Failure detection | The [validator tests](../tests/test_cad_bench.py) rejected incomplete traces, wrong picks, stale edits or frames, invalid durations, changed inputs and mismatched hardware. Injecting a 52.04 ms pan failed the 4 ms limit in all five runs. Unavailable GPU time remained distinct from a measured zero. Replaying the recorded samples reproduced the comparison byte for byte. |
| Unchanged controls | The [DX12 release suite](../benchmarks/results/v0.6.0/9c0c4f1/windows-dx12/release.json) passed with 199 metrics, 12 editor samples, 52 peak live list nodes and zero idle submissions. The [legacy replay](../benchmarks/results/v0.6.0/9c0c4f1/windows-dx12/legacy.json) passed five CPU and two-window runs. These controls ran in the working checkout. Their revision suffixes identify local benchmark inputs. |
| Integration | `cargo test --locked --workspace` passed 267 tests with 2 ignored. The two ignored tests are manual grid resize profiles. Formatting, workspace and downstream Clippy with warnings denied, 14 workspace checks, 12 release tests and the asset audit passed. The [desktop CI job](../.github/workflows/ci.yml) now runs the 18 CAD validator tests on saved data without requiring a reference GPU. |

**Next decision.** At 10k leaves the new p95 measurements are 47.10 ms for pan, 104.97 ms for selection and 1,080.96 ms for branch toggle. Six of ten reference timing checks failed. M1 should instrument refresh first. The existing counters report no layout, restyling or shaping during the slow pan. Keep the original tree as the compatibility control in M2. M3 owns the missed 3 px picking target.

### Desktop baseline and M10 equipment

| Environment | Reproduced before host changes | Still needed for M10 |
| --- | --- | --- |
| Windows 11 build 26300, Ryzen 5 5600X, RTX 4060, DX12 | Keyboard and mouse, 1,680 × 1,050 at 100% and 3,840 × 2,160 at 150%. The [IME replay](../benchmarks/results/v0.6.0/9c0c4f1/windows-dx12/ime-replay.txt) retained focus and the candidate exclusion rectangle through two 96 → 144 → 96 DPI trips. Synthetic kana preedit, cancel and commit passed. | The physical 200% move and live Japanese IME check remain nonblocking follow-ups. [Narrator, UI Automation and keyboard traversal](#windows-accessibility) passed on the candidate. |
| WSLg 1.0.79, Ubuntu 26.04.1, Mesa 26.0.8 llvmpipe, 1× | Across [run 1](../benchmarks/results/v0.6.0/9c0c4f1/wslg.json) and [run 2](../benchmarks/results/v0.6.0/9c0c4f1/wslg-repeat.json), X11 passed 24/24, Wayland Vulkan 9/12 and Wayland OpenGL 11/12. Both backends passed all six [labwc controls](../benchmarks/results/v0.6.0/9c0c4f1/labwc.json) combined. | [Retested in M10](#m10-evidence). Keep X11 as the tested fallback. Exclude WSLg Wayland Vulkan for the observed editor-first reset. |
| Physical Linux GPU | No physical Linux GPU was available. WSLg exercises software rendering. | Hosted Vulkan and OpenGL passed under X11 and Wayland. Physical GPU, displays, Orca and IBus/Mozc are experimental and unverified. |
| Physical Mac | Only [prior hosted Metal evidence](release-0.5.0.md#platform-evidence-and-remaining-limits) is available. | Hosted Metal passed. Physical Apple silicon, Retina and external displays, VoiceOver and Japanese input are experimental and unverified. |

The Linux runs reused cross-linked 0.5.0 candidate binaries from `b0145c9`. Changes under the crates between that build and `9c0c4f1` were confined to README files. Repeat [the Linux probe](../tools/baseline/wayland.py) with `--live` twice and `--labwc` once, both close orders, software rendering and fresh processes. A failed client connection alone does not establish the cause. Physical Linux and Mac checks are deferred beyond 0.6.0. No six-axis controller was identified. Keep vendor-specific support unverified until hardware is available.

For the Windows controls, run the [B9 commands](../benchmarks/cad-v0.6.0.md#b9-regression-controls) with DX12. This run used `--offline` for the release suite and `WGPU_BACKEND=dx12` for the legacy replay. The additional monitor test used the local 0.5.0 release probe `rc-ime-live-v0.5.0.rs` built against the default facade in release mode with `--replay`. The probe source is local to this machine. Its SHA-256 was `e8575d32baa8b0d15cbb31521f45a534959fd78daa7d1c1df5ebbd83d8b04b07`.

## M1. Bounded update work

**Owners** · Core, schema instrumentation, Winit · **Artifact** · A pan and selection replay in a document containing a tree, live text field and independent sidebar.

- [x] Profile [effect cleanup](../crates/silvan-core/src/reactive.rs), [input refresh](../crates/silvan-core/src/input.rs) and [layout projection](../crates/silvan-core/src/layout.rs) separately. Instrument dependency edges visited, editor scans, projected rows, style changes and display-list rebuilds per subtree.
- [x] Replace repeated subscriber-vector scans with direct removal handles or an equivalent bounded scheme. Retain weak ownership, deduplication, dynamic dependencies, nested-effect recovery and deterministic batch order.
- [x] Track dirty canvases, editor membership and changed branches. Reuse placement inside a document when only recording or placement inside a fixed canvas changes. Invalidate on size, ancestor style, transform, scroll, clip, stacking, active transition or custom intrinsic-size change.
- [x] Compare the optimized output with forced full refresh after randomized edits. Include a stationary cursor, focus reveal, capture loss, overlapping popups, IME and a rejected nested loop.

**Accept when** B1 passes, a camera-only pan performs no sidebar layout, editor scan or shaping, and full versus incremental runs produce the same IDs, hit targets, focus, caret, accessibility bounds and pixels. Report results with the original tree so M2’s row reduction cannot hide a remaining full traversal.

**B1 passed on 15 December 2026** with build `cc6caf826e4b+79ab979d7fd54d22`. The suffix identifies the working source and benchmark inputs. See [commands, protocol and distributions](../benchmarks/cad-v0.6.0.md#m1-verification) and [raw B1 results](../benchmarks/results/v0.6.0/m1/windows-dx12/update.json). All five runs used the Windows 11 DX12 reference machine. The large-tree fixture keeps all 40,414 nodes mounted.

| Acceptance check | Observed outcome |
| --- | --- |
| Bounded dependency work | Direct generational removal handles keep the live subscription order. Doubling the shared observers from 1k to 2k or 5k to 10k cost at most 2.0003× the work, under the 2.5× limit. Batched writes, repeated reads, changing dependencies, nested rejection recovery and queued unmounts preserved the expected callbacks. |
| Camera isolation | The focused-editor fixture measured **0.0276 ms p95** from camera change through scene construction, including the accessibility change check. Across 1,440 pans, one drawing slot changed per frame. There were zero editor scans, restyles, projection visits, layout passes, paragraph shapes, semantic visits, unrelated paints or glyph/path upload bytes. |
| Concurrent edit | A width edit during pan rebuilt the field and patched the drawing. The per-node trace showed zero restyles, projection, semantic or paint work in the tree. The mixed frame matched forced-refresh pixels. |
| Correctness oracle | Five runs of 10,000 seeded actions matched on node identity, focus, capture, caret, scroll state, hit targets and picks. All 8,500 comparison points matched on AccessKit nodes, focus and exact DX12 pixels. Each process also compared the large tree against forced refresh. |
| Existing release controls | The [unchanged DX12 suite](../benchmarks/results/v0.6.0/m1/windows-dx12/release.json) passed 199 metrics and 12 editor samples. It retained the 52-node list peak, 32 canvas draws, zero warm glyph/path upload bytes and zero idle submissions. |

**Implementation.** `silvan-core` keeps a per-document drawing journal, a control membership index, changed projection branches and [retained paint commands](../crates/silvan-core/src/layout/recording.rs). Nested canvas updates copy only the enclosing command groups when older frames still share them. `silvan-schema` records per-node work with `Counter::trace` under `devtools`. `silvan-winit` skips unchanged semantic publications, preserves initial tree requests and republishes after scale changes. Scrolling an open option list also invalidates the semantic tree.

**Limits.** A missing journal interval or uncertain geometry takes the normal reconciliation path. Custom painters may change independently of measurement and disable command reuse. Virtual collections still reconcile their viewport state. Complex simultaneous edits, including a field inside a transformed layer, can require broader painting. The 10,000-action oracle uses a compact scene to make frequent pixel comparisons practical. The separate assembly run verifies large-tree isolation. These are CPU and offscreen results. Desktop frame pacing stays open for B7.

**Verification**

- The workspace passed 274 tests. Both manual grid resize profiles passed separately in release mode. The focused `devtools,headless` run passed 148 tests. The no-default and headless builds, isolated feature tests, Rust formatting and workspace and downstream Clippy with warnings denied passed.
- All 14 workspace checks, 25 CAD validator tests and 12 release tests passed. The offline packaging check verified bundled assets, the extracted source kit, nine crate archives and an archive-only consumer. All ten SHA-256 hashes matched. The local verification build kept the 0.5.0 manifests.
- Windows UI Automation verified the [tree and viewport](../tests/tree_uia.ps1) and [input gallery](../tests/input_uia.ps1). Five [legacy CPU and two-window trials](../benchmarks/results/v0.6.0/m1/windows-dx12/legacy.json) passed. The viewport and desktop probe passed `cargo check` for Linux x86-64 and macOS arm64. Physical Linux and macOS verification is outside 0.6.0.

**Next step.** The [repeated paired comparison](../benchmarks/cad-v0.6.0.md#paired-m0-controls) passed all correctness checks and seven of ten timing limits. At 10k leaves, the original two-pane pan fell from 45.0673 to 0.0113 ms p95. The focused-editor replay measured 21.8519 ms p95 for selection. Keep the original control in M2 while adding the virtual explorer.

| Open timing check | M1 p95 | Limit | Next work |
| --- | ---: | ---: | --- |
| Select at 10k leaves | 20.8924 ms | 8 ms | M2 · Bound the number of mounted rows |
| Toggle 100 children at 10k leaves | 246.8925 ms | 16 ms | M2 · Update only the affected range |
| Pick among 10k circles at 3 px | 3.7729 ms | 0.5 ms | M3 · Index positive-tolerance queries |

Track the repeated increases in the zero-hidden-leaf flush (+4.4 µs) and exact circle query (+0.6 µs) for B9. The [comparison report](../benchmarks/results/v0.6.0/m1/windows-dx12/repeat.json) retains the original thresholds.

## M2. Assembly tree

**Owners** · Core collections and input, facade · **Artifact** · An explorer over 100,000 loaded leaves with a delayed child provider.

- [x] Separate the keyed forest, projected visible order and mounted row window. Reuse [list and table virtualization](collections.md#fixed-height-lists). Keep a key-to-row map, overscan and a stable scroll anchor. Avoid rebuilding the entire forest for a single disclosure.
- [x] Support independent cursor, selection set and range anchor, Ctrl/Command toggle, Shift range, keyboard reveal, filter with ancestors, reorder, rename, icons and visibility toggles. Expose drag-and-drop and keyboard reparent requests. Reject cycles, duplicate keys and invalid application moves atomically.
- [x] Model unloaded, loading, ready and failed children. Apply worker results on the UI thread by document, parent key and request generation. Ignore obsolete replies after collapse, replacement or close. Keep drafts and view state keyed outside recyclable nodes.
- [x] Expose depth, sibling position, set size, expansion, selection and focus to AccessKit. Materialize an offscreen target before focusing it. Test filtering and collapse with hidden selections, removed anchors, partially visible rows and active rename.

**Accept when** B2–B3 pass, keyboard and pointer range operations yield identical ordered keys, a late child cannot resurrect a removed branch, and recycled rows never retain the previous part’s state. Run the current [tree tests](../tests/input/tree.rs) unchanged for the original API. Confirm the new explorer remains operable without a pointer.

**B2 and B3 passed on 15 December 2026** with build `413fd55c2c8a+df71170f8656fbf3`. Run `cargo run --locked --release -p silvan --example assembly` for the [100,000-part explorer](../examples/README.md#assembly-explorer). The [benchmark protocol and results](../benchmarks/cad-v0.6.0.md#m2-verification) include separate accessibility timings, storage estimates, cold starts and a [machine-readable report](../benchmarks/results/v0.6.0/m2/windows-dx12/assembly.json).

| Acceptance check | Observed outcome |
| --- | --- |
| B2 · Pan beside the explorer | At 0, 1k, 10k and 100k leaves, all five processes met both p95 and p99 limits with and without an accessibility subscriber. All 11,520 pans kept the original 33 mounted row IDs and the expected grid cell under the probe. |
| B3 · Window and startup | The peak was 37 mounted rows and 41 DOM nodes against ceilings of 38 and 512. Fractional scroll kept the same IDs. Across ten fresh 100k processes model construction took 24.0441 ms median. The first list then took 2.4064 ms median, below 250 ms. |
| B3 · Interaction and filtering | At 100k the p95 times were 0.2979 ms to select, 1.5798 to expand, 1.5388 to collapse, 0.8569 to scroll one row and 2.9376 to reveal and focus a distant part. A 10% filter took 5.7070 ms. The longest UI slice across both sizes was 6.8655 ms against 8 ms. |
| Selection, moves and focus | The [input tests](../tests/input/explorer.rs) matched ordered pointer and keyboard ranges, including the case without a surviving anchor. Drag and keyboard requests identified the same move. Invalid destinations, cycles, stale requests, duplicate keys and application vetoes preserved the live forest. |
| Eviction and late results | Scrolling away from an active rename and filtering it out kept the draft, icon and visibility attached to their key. A partial top row kept its position across disclosure above it. The tests rejected wrong-document, superseded, collapsed, removed and closed-view replies. The native smoke test discarded an obsolete reply before displaying a delayed child and selecting the last part by keyboard. |
| AccessKit | The replay checked depth, sibling position, set size, selection, expansion and focus. The 1.5× test materialized the distant row before focusing it. [Windows UI Automation](../tests/assembly_uia.ps1) exercised selection, collapse, focus recovery, remount, delayed loading and search. |

**Implementation.** The [controller](../crates/silvan-core/src/explorer.rs) indexes preorder by key, skips collapsed subtrees by their end position and splices the changed visible range. The [facade](../crates/silvan/src/explorer.rs) uses one control per mounted record and two spacers. A single native text input replaces the renamed row. The [guide](collections.md#virtual-assembly-explorer) describes the UI-thread and worker contracts, keyboard controls and the application’s move policy.

**Limits.** Keys are the durable identity in the explorer. A row that leaves overscan loses its DOM ID, undo history and IME preedit. A draft’s text survives on the controller. Reparenting and installing child batches stage and validate the full forest. Disclosure touches the affected range and updates positions in the visible suffix. Search runs on a worker in the example. No timings here qualify end-to-end desktop pacing, provider latency or a fully expanded 100,000-row scroll run.

**Compatibility.** All five [original tree tests](../tests/input/tree.rs) ran unchanged, alongside nine new explorer tests. The [B1 rerun](../benchmarks/results/v0.6.0/m2/windows-dx12/update.json) passed. The [paired control](../benchmarks/cad-v0.6.0.md#compatibility-and-regression-checks) passed correctness and seven of ten timing limits. At 10k leaves the persistent tree still needed 19.6258 ms p95 for selection and 228.2916 ms for toggling, above 8 and 16 ms. The virtual explorer met both limits. A 3 px circle pick took 3.7123 ms against 0.5 ms. M3 owns this miss. Keep the original tests and timing limits in place.

**Verification on the reference host**

- The workspace passed 283 tests. Both ignored grid profiles passed separately in release mode. The isolated macros, accessibility, canvas, GPU and text runs passed 71, 125, 40, 3 and 6 tests respectively. The no-default, headless and minimal desktop example builds passed.
- Rust formatting, workspace and downstream Clippy with warnings denied, 14 workspace checks, 32 benchmark validator tests, 12 release tests and the asset audit passed. Offline packaging verified the extracted source kit, nine crates and an archive-only consumer. All ten hashes matched. The manifests remain at 0.5.0.
- The [DX12 release suite](../benchmarks/results/v0.6.0/m2/windows-dx12/release.json) passed with 199 metrics and 12 editor samples. The [legacy replay](../benchmarks/results/v0.6.0/m2/windows-dx12/legacy.json) passed five CPU and five two-window trials. Windows passed the assembly smoke test and the assembly, original tree and general input UI Automation checks.
- The assembly and viewport examples and desktop probe cross-checked for x86-64 Linux and Apple Silicon macOS. Only Windows ran on physical hardware here. [Desktop CI](../.github/workflows/ci.yml) includes the new assembly smoke test. Physical Linux and macOS checks are deferred beyond 0.6.0.

**B9 follow-up.** The [longer control series](../benchmarks/cad-v0.6.0.md#short-operations-with-and-without-counters) repeated the small flush and exact-pick increases with profiling enabled. Without `devtools`, all three medians matched or improved on 0.5.0. Keep monitoring the profiled costs and revisit exact picks in M3.

## M3. Picking and coordinate precision

**Owners** · Core canvas, vector, facade · **Artifact** · An interactive drawing and an exhaustive geometry oracle.

- [x] Extend [hit-region indexing](../crates/silvan-core/src/canvas/hits.rs) to positive tolerances. Conservatively project the logical-pixel search area through nested transforms, then run exact shape and clip tests. Retain reverse painter order, even-odd holes, expanded strokes, transparent paint rules and exact rectangle boundaries.
- [x] Provide ordered candidate queries for cycling through overlaps. Distinguish bounds candidates from exact window containment and crossing selection. Define duplicate-key behavior for repeated instances. Keep snap ranking, occlusion and 3D ray tests in the application.
- [x] Add checked `f64` point conversions alongside [existing camera methods](../crates/silvan-core/src/canvas/camera.rs). Demonstrate a local drawing origin near the camera before conversion to GPU precision. Reject invalid or singular transforms without changing the previous camera.
- [x] Test large offsets, shear, reflection, narrow clips, 1×–2× scale changes and repeated zoom anchored on one feature. Compare hit coordinates and rendered pixels with an equivalent origin-centered scene.

**Accept when** B4 passes with no oracle disagreements. Verify the frontmost key remains stable after pan, reorder, clipping and recovery. Marquee direction changes selection policy predictably. No existing `f32` caller requires edits.

**B4 passed on 15 December 2026** with build `d8eb4b750319+f6c2a834e081788a`.
Run `cargo run --locked --release -p silvan --example picking` to try the
[interactive drawing](../examples/README.md#geometry-selection). The
[full report](../benchmarks/cad-v0.6.0.md#m3-verification) and
[raw data](../benchmarks/results/v0.6.0/m3/windows-dx12/geometry.json) include
29,440 timed queries and the separate overlap case. All 20 budgeted series
passed in every reference process.

| Acceptance check | Observed outcome |
| --- | --- |
| Indexed point picks | For 10k circles, the largest median p95 of center, near-edge and miss queries was 0.0015 ms exact, 0.0012 ms at 3 px and 0.0031 ms at 6 px. At 100k the slowest was 0.0188 ms against 1.50 ms. The retained index survived 1,000 pans per grid. |
| Candidates and ordering | The [exhaustive replay](../tools/cad/oracle.rs) found no disagreements or missing candidates across 10,000 seeded point and 10,000 seeded area queries per run. The [integration tests](../tests/canvas/picking.rs) confirmed the frontmost key followed paint order after reorder, pan, clipping and rebinding. Repeated instances preserve one occurrence per matching key per instance. |
| Directional selection | On 100k circles a 100-cell crossing took 0.3016 ms p95 and enclosure took 0.3287 ms against 4 ms. The native smoke test clicked through two overlapping parts and checked both drag directions. Left-to-right encloses the visible fill. Right-to-left requires positive-area overlap. |
| Camera and recovery | All 63 origin, scale and DPI combinations passed. Worst round-trip error was 0.000123 logical px or less and maximum anchor drift was below 0.001 physical px across 1,000 zoom pairs. Locally rebased renders matched byte for byte. Invalid inverses preserved the camera. Recreating the offscreen device preserved the pixels and keys on both sides of a clip. |
| Source compatibility | The original `f32` signatures remain available. The [canvas guide](canvas.md#large-model-coordinates) covers the new `f64` conversions, local origins, query modes and duplicate keys. The frozen client and existing viewport continue to use the original API. |

**Implementation and limits.** The [picker](../crates/silvan-core/src/canvas/hits.rs)
projects the logical search square through each inverse transform. The bounds
test is conservative. Final point tests use the recorded paths and exact clip
predicates. The [area test](../crates/silvan-vector/src/coverage.rs) compares
winding intervals of the filled contours and clips. Complex contours can
require pairwise curve intersection work. Fully coincident shapes defeat
bounds rejection. Cycling 10k coincident hits took 2.3748 ms p95 and a miss
through the stack took 4.2865 ms. Ranking, 3D occlusion and rays remain
application responsibilities.

**Scalability checkpoint.** B1–B4 passed together. The [B1 update replay](../benchmarks/results/v0.6.0/m3/windows-dx12/update.json) passed 50,000 steps with at most 2.0003× the dependency work per doubling. The [B2–B3 rerun](../benchmarks/results/v0.6.0/m3/windows-dx12/assembly.json) still peaked at 37 rows and 41 nodes. At 10k leaves it measured 0.0032 ms p95 for pan, 0.3692 ms for selection, 1.9653 ms for expansion and 1.8803 ms for collapse.

**Compatibility.** The [paired replay](../benchmarks/cad-v0.6.0.md#m3-compatibility-checks) found no correctness failures. The 3 px circle pick improved from 3.8354 ms p95 on 0.5.0 to 0.0012 ms on M3, passing the original 0.5 ms limit. Eight of ten timing limits passed. The persistent tree still missed the 8 ms selection and 16 ms toggle targets at 10k leaves, measuring 21.5285 and 302.2927 ms. The virtual explorer remains the recommended large-model API.

**Verification completed 16 December 2026**

- The workspace passed 292 tests. Both manual grid profiles passed separately in release mode. Isolated macros, accessibility, canvas, GPU and text runs passed 71, 125, 47, 3 and 6 tests respectively. No-default, headless and reduced desktop builds passed.
- Rust formatting and Clippy with warnings denied passed for the workspace and the downstream geometry probe. All 14 workspace checks, 40 CAD validator tests, 12 release tests and the asset audit passed. Offline packaging verified the extracted source kit, nine crates and an archive-only consumer. All ten hashes matched. The manifests remain at 0.5.0.
- The [DX12 release suite](../benchmarks/results/v0.6.0/m3/windows-dx12/release.json) passed with 199 metrics and 12 editor samples. The [legacy replay](../benchmarks/results/v0.6.0/m3/windows-dx12/legacy.json) passed five CPU and five two-window trials. Windows passed the picking and assembly smoke tests and the assembly, original tree and general input UI Automation checks.
- The picking, viewport and assembly examples and the desktop probe passed cross-compilation checks for x86-64 Linux and Apple Silicon macOS. [Desktop CI](../.github/workflows/ci.yml) now exercises the picking smoke test. Only Windows ran on physical hardware here. Linux and macOS hardware verification is deferred beyond 0.6.0.

**B9 follow-up.** The [independent repeat](../benchmarks/cad-v0.6.0.md#m3-short-operation-repeat) did not reproduce the short profiled flush slowdown. Without profiling, exact circle picks matched 0.5.0 and exact square picks rose 0.1 µs with overlapping run ranges. Keep those measurements visible for release qualification.

## M4. Live GPU viewports

**Owners** · WGPU, Winit, facade · **Artifact** · Two independent views of one scene, created after first presentation, plus an offscreen consumer.

- [x] Extend the [external texture registry](../crates/silvan-wgpu/src/external.rs) to synchronize new registrations with existing devices. Use a stable logical handle and per-device binding state. Bind safely at a preparation boundary. Expose pending, ready, rejected and retired outcomes.
- [x] Support independent physical extents, depth resources, optional producer-side multisample resolve, worker invalidation, explicit retirement and deterministic recreation. Avoid resizing the same backing texture back and forth between unequal views.
- [x] Keep factory failures local when the device is healthy. Exercise rejection, smaller retry, stale handles, close during registration and retirement with work in flight. Invalidate only visible consumers. Keep UI painters, clips and premultiplied alpha correct.
- [x] Test a producer with depth-tested geometry, an object-ID buffer and camera-dependent redraw. Demonstrate overlay alignment and reading the correct object after a resize. Document the application’s responsibility for format conversion and reconstructible CPU state.

**Accept when** B5 passes. Creating a second view does not recreate the device or rebuild the first view’s pipeline. A failed new producer leaves existing views usable. Live and offscreen devices independently adopt late registrations and retire them. Recovery reruns each surviving factory once per replacement device.

**Accepted on 16 December 2026.** [B5 passed in all five processes](../benchmarks/cad-v0.6.0.md#m4-verification) on Windows DX12 build `30651937c09e+79ae39427f54de5b`. The median p95 from late registration to first presentation was **17.5337 ms** against a 100 ms limit. The five p95s ranged from 17.4501 to 17.6279 ms over 500 measured cycles after 160 warmups. See the [raw timings and lifecycle traces](../benchmarks/results/v0.6.0/m4/windows-dx12/live_views.json).

Run the [two-camera example](../examples/README.md#live-gpu-views) with `cargo run --locked --release -p silvan --example live_views --features devtools,headless`. Both cameras appear after the first presentation. Pan the right camera to move the bracket and crosshair independently. The [registration guide](canvas.md#adding-a-view-after-presentation) explains automatic synchronization in desktop windows, explicit `sync_textures` on the existing offscreen renderer, per-device errors, format conversion and CPU recovery state.

| Acceptance check | Result |
| --- | --- |
| First device and pipelines stay live | The desktop and export devices each built a pipeline pair. No additional pair or first-view factory call occurred through 132 cycles per process. Matching consumers shared one draw. Unequal extents stayed independent. |
| Worker delivery and resizing | The clipped target deferred all 480 changes until visible. One draw consumed revision 480 on each device. Every oversized request recovered on the same ID. The unrelated window presented zero frames during the cycles. |
| Local failure and retirement | The [native replay](../examples/live_views/replay.rs) closed a window inside a factory and rejected another producer without losing the original scene. Both devices released every temporary producer. Stale callbacks and duplicate removals failed safely. |
| Recovery and picks | Five desktop and five offscreen replacements per process invoked both surviving factories once per device. The offscreen image matched byte for byte. The depth-tested picks matched both cameras across resizing and recovery. The [surface tests](../tests/canvas/surfaces.rs) also checked the single-pixel edge, center and clip boundaries at 1×, 1.25× and 2×. |

**Scope.** M4 moves the live view between existing native windows. M6 owns the docking controls, window placement, persistence and focus transfer. Recovery used deliberate device replacement. The physical desktop matrix remains part of M10.

**Verification completed 16 December 2026**

- The workspace passed 292 tests. Both ignored grid profiles passed separately in release mode. Isolated macros, accessibility, headless canvas, GPU and text runs passed 71, 125, 49, 3 and 6 tests. The no-default, headless and reduced desktop builds passed.
- Formatting, Clippy with warnings denied, 14 workspace checks, 47 CAD evidence tests, 12 release checks and the asset audit passed. Offline packaging verified the source kit, nine crates, an archive-only consumer and all ten hashes. The manifests remain at 0.5.0.
- The [release, legacy and editor checks](../benchmarks/cad-v0.6.0.md#m4-regression-checks) passed, including 250 native presentations and 200 dynamic window cycles. The interactive two-camera example and the short lifecycle replay passed on physical Windows DX12 hardware.
- The desktop examples and probe passed cross-compilation checks for x86-64 Linux and Apple Silicon macOS. [Desktop CI](../.github/workflows/ci.yml) now runs the short viewport replay. Physical Linux and macOS checks are outside 0.6.0.

**Compatibility.** [B1](../benchmarks/results/v0.6.0/m4/windows-dx12/update.json), [B2–B3](../benchmarks/results/v0.6.0/m4/windows-dx12/assembly.json) and [B4](../benchmarks/results/v0.6.0/m4/windows-dx12/geometry.json) passed again on this build. The [frozen client comparison](../benchmarks/cad-v0.6.0.md#m4-regression-checks) passed correctness and eight of ten timing limits. The original persistent tree still missed selection and toggle at 10k leaves, measuring 22.8853 and 317.6635 ms p95. The virtual explorer passed at the same size with 0.2771 ms selection, 1.6943 ms expansion and 1.6461 ms collapse. Windows UI Automation verified that the camera button retained focus after invocation. The existing assembly, tree and input accessibility checks also passed.

**B9 follow-up.** The [independent CPU repeats](../benchmarks/cad-v0.6.0.md#m4-short-operation-repeat) measured 30.4 µs p95 on M4 versus 18.5 µs on M3 for a profiled small-tree selection and flush. Without profiling the corresponding measurements were 14.9 and 17.1 µs. Isolate the instrumentation cost before release sign-off. M4’s live view criteria passed.

## M5. Commands and menus

**Owners** · Core events and input, facade, Winit · **Artifact** · A command palette, nested menu, context menu and configurable toolbar invoking the same handlers.

- [x] Define command IDs, labels, enabled and checked states, default accelerators, user overrides, registration lifetime and a typed invocation result. Detect conflicting bindings at registration and remap time. Include multi-key chords, timeout and Escape cancellation.
- [x] Define shortcut scope. Respect modal boundaries, active composition, editor-local shortcuts and active tool cancellation before document and application fallback. Preserve distinct modifiers and key identity where available. Handle AltGr and platform Command mappings.
- [x] Implement keyboard traversal of submenus, disabled items, dismissal and focus restoration. Build a searchable palette, toolbar overflow, reorderable buttons, tooltips, status feedback and a restore-defaults action. Expose names, state, shortcuts and focus through AccessKit.
- [x] Test text undo versus model undo, command removal during dispatch, close during a chord, key repeat, hidden commands, and shortcuts changed while a menu is open.

**Accept when** every enabled route invokes the same action exactly once. A disabled or out-of-scope action never fires. Closing a nested menu or palette returns focus to a live opener or the documented fallback. A conflicting remap preserves the last usable keymap. Meet the command targets in B6.

**Command targets passed on 16 December 2026** with build `2cddbdade491+3fd1e8b519801ba0`. The suffix identifies the working source and benchmark inputs. See the [B6 method and distributions](../benchmarks/cad-v0.6.0.md#m5-verification) and [raw report](../benchmarks/results/v0.6.0/m5/windows-dx12/commands.json). All five reference processes met each p95 limit. The remaining B6 workloads cover docking and properties.

| Workload with 1,000 registered commands | Median p95 | Limit | Observations |
| --- | ---: | ---: | ---: |
| Shortcut through handler and refresh | 0.0486 ms | 1 ms | 1,280 |
| Filter, refresh and scene | 1.4716 ms | 8 ms | 1,280 |
| Open submenu, refresh and scene | 1.0628 ms | 8 ms | 1,280 |

**Try it.** Run `cargo run --locked -p silvan --example commands`. In the [example](../examples/commands/main.rs), **View → Display**, the plan’s context menu, the palette, the toolbar and Ctrl+G (Command+G on macOS) change the same grid state. Use **More** to change the binding or restore defaults. The [input guide](input.md#commands-and-shortcuts) describes registration lifetime, shortcut priority and focus recovery.

| Acceptance check | Evidence |
| --- | --- |
| Each enabled route invokes once | The [input tests](../tests/input/commands.rs) count calls through the nested menu, keyboard and pointer context menus, palette, toolbar, overflow, shortcut, direct API and AccessKit. The benchmark counted exactly 1,440 calls including warmups, with zero extra calls on repeat or chord cancellation. |
| Disabled, hidden and out-of-scope commands stay inactive | The [core router](../crates/silvan-core/src/commands.rs) and [input dispatch](../crates/silvan-core/src/input/commands.rs) check eligibility at invocation. Tests cover dialog isolation, tool cancellation, document and application fallback, text versus model undo, IME, AltGr, distinct modifiers and physical keys. A listener or handler can remove a registration during dispatch. |
| Chords and keymap changes are safe | Shared prefixes work. Conflicting registration or remapping leaves the prior map usable. A remap updates an open submenu without changing focus. Timeout, Escape, a mismatched suffix, window blur and closing a view cancel a pending chord. Extending the timeout cannot revive an expired chord. |
| Dismissal and recovery preserve focus | Left and Escape unwind a submenu. Activation returns to the original opener. Removal during dispatch and removal while a menu or palette is open both exercise the fallback to the first eligible tab stop outside the stack. With none, focus returns to the active modal or clears. |
| Configurable, accessible controls | The [facade widgets](../crates/silvan/src/commands.rs) share labels, checked state, shortcuts and feedback. Tests exercise toolbar reorder, capacity, overflow, restore, keyboard paging and composition. [Windows UI Automation](../tests/commands_uia.ps1) verified submenu expansion, disabled state, focus, a shared toggle, palette filtering and activation. |

**Scope.** The [Winit adapter](../crates/silvan-winit/src/input.rs) preserves logical and physical identity when available. The host supplies toolbar capacity and saves any overrides it wants to keep across sessions. M6 owns workspace persistence. M8 and M10 retain the physical keyboard, IME and assistive technology matrix. The CPU benchmark excludes native delivery and presentation. The [desktop smoke test](../.github/workflows/ci.yml) exercises the actual window.

**Verification completed 16 December 2026**

- `cargo test --locked --workspace` passed 303 tests, including the ten [command integration tests](../tests/input/commands.rs) and the native modifier mapping unit test. The two ignored grid profiles passed separately in release mode. The [feature checks](#existing-verification-commands) passed with macros, accessibility, headless rendering, no defaults and reduced desktop features. Formatting and all-target, all-feature Clippy passed with warnings denied.
- `cargo run --locked --release -p silvan --example commands --features devtools,headless -- --smoke` and `./tests/commands_uia.ps1 -Executable target/release/examples/commands.exe` passed on Windows 11 DX12 at 150% scale. The overflow remap and restore actions both returned focus to **More**. The existing assembly, viewport tree and input gallery UI Automation tests passed.
- The isolated runs passed 71 macro and layout tests, 135 accessibility and input tests, 49 canvas tests, three GPU pixel tests and six text pixel tests. Default features plus headless passed 185 integration tests. Python passed 14 workspace, 50 benchmark and 12 release checks. The asset and license audit passed.
- The command example, related examples and desktop probe passed cross-compilation checks for x86-64 Linux and Apple Silicon macOS. Only Windows ran natively. The frozen fixtures and all 21 resolved dependency profiles matched the baseline. The source inventory includes the new examples and facade manifest entry. `python tools/verify_consumers.py` checked 23 external facade targets, the standalone desktop probe and all 14 individual features directly and through a peer dependency.
- `python tools/baseline/api.py --output target/m5-api.json` found 253 public paths across 21 profiles. All 224 baseline paths remain available in their original profiles. The inventory includes earlier milestones’ signature changes. M5 adds command types, widgets, routing methods and a `Keyboard` variant to the non-exhaustive `InputEvent`. The original `Key` input remains available.
- `python tools/package_release.py --offline` verified the extracted kit, nine crate archives and an archive-only consumer. All ten hashes matched. The source kit includes the example, benchmark workload and integration tests. Package versions remain at 0.5.0 pending release qualification.
- The [release and compatibility checks](../benchmarks/cad-v0.6.0.md#m5-regression-checks) verified 199 release metrics, 12 editor samples, 250 presentations and 200 dynamic window cycles. B1, B4 and B5 passed. Live view registration through presentation measured 17.5225 ms p95 against 100 ms.

**Open regression checks.** The [frozen tree](../benchmarks/results/v0.6.0/m5/windows-dx12/cad.json) still missed the 10k selection and toggle targets at 21.2945 and 305.1165 ms p95. The virtual explorer measured 0.3194 ms for selection and 1.5293 ms for expansion. One [10k explorer filter frame](../benchmarks/results/v0.6.0/m5/windows-dx12/assembly.json) took 8.2745 ms against an 8 ms maximum. The [independent replay](../benchmarks/results/v0.6.0/m5/windows-dx12/assembly-repeat.json) passed with a 4.8896 ms maximum. Preserve the initial miss for qualification. The [profiled small-tree flush](../benchmarks/cad-v0.6.0.md#m5-short-operation-repeat) also needs B9 follow-up. These checks are separate from the M5 command criteria. No limits changed.

## M6. Docking and documents

**Owners** · Facade, core layout and input, Winit · **Artifact** · A two-document workspace with tabs, split groups, floating inspectors and versioned layout restore.

- [x] Implement a pure layout model of split ratios, tab groups, active tabs, panel IDs, floating bounds and minimum sizes. Keep document, view and window identities separate. Support keyboard resizing and moving, tab reorder, drop previews, cancel, reset and reopen.
- [x] Make detachment transactional. Create and initialize the destination, then transfer view state and retire the old mount. If opening fails, restore the old pane, draft, cursor, active tool and focus. Cancel captured drags exactly once. Resolve composition before moving an editor.
- [x] Persist an application-owned versioned snapshot in logical units. Validate cycles, duplicates, malformed sizes, unknown panels and stale versions. Clamp to available work areas, recover missing monitors and provide a usable default layout. Respect platform restrictions on positioning.
- [x] Keep per-document undo, dirty state, pending saves, close prompts and camera state independent. Cover closing the last view versus closing one of several views, failed saves, stale worker replies and native close in both orders.

**Accept when** B5–B6 pass for detach and restore. Cycle 100 times with two documents and two scales. Never duplicate an owner, orphan a floating panel, lose a draft or close the wrong revision. A saved layout round-trips to the same normalized layout on unchanged displays. Corrupt input opens a usable workspace with a diagnostic.

**M6 passed on 16 December 2026** with build `741269bd242f+704dfe9b157494eb`. See the [method, environment and distributions](../benchmarks/cad-v0.6.0.md#m6-verification). Each timed limit passed in five of five processes. Native creation has its own clock.

| Workload | Median p95 | Limit | Evidence |
| --- | ---: | ---: | --- |
| B5 late view registration through first presentation | 17.4994 ms | 100 ms | [Live views](../benchmarks/results/v0.6.0/m6/windows-dx12/live_views.json) |
| B6 splitter motion through scene | 1.1210 ms | 8 ms | [Workspace replay](../benchmarks/results/v0.6.0/m6/windows-dx12/docking.json) |
| B6 release at a different position | 1.0706 ms | 8 ms | Same replay |
| B6 validation, mount, layout and scene | 5.9319 ms | 50 ms | Same replay |
| Native open request through first presentation | 22.4272 ms | Report separately | Same replay |
| B6 dispatch, filter and submenu | 0.0293 / 1.3676 / 1.0584 ms | 1 / 8 / 8 ms | [Commands](../benchmarks/results/v0.6.0/m6/windows-dx12/commands.json) |

Run `cargo run --locked --release -p silvan --example workspace`. Add `-- --layout my-layout.txt` for persistence or `-- --smoke` for a short lifecycle check. See the [controls](../examples/README.md#docking-workspace) and [integration guide](input.md#docking-and-document-workspaces).

- **Layout and input.** The [core model](../crates/silvan-core/src/dock.rs) computes minimum sizes and logical bounds. The [facade](../crates/silvan/src/workspace.rs) keeps keyed tab bodies mounted across reorders and group moves. The [input tests](../tests/input/dock.rs) cover pointer capture, drop previews, cancellation, keyboard controls, AccessKit splitter actions and focus, IME cancellation, directed selection and editor undo.
- **Transactional windows.** [Winit](../crates/silvan-winit/src/windows.rs) stages the native window and GPU surface before the [host](../examples/workspace/native.rs) transfers the live editor and commits ownership. Five injected failures kept the old mount, draft, selection, focus, camera and tool. All 500 successful native cycles checked ownership and return, including parent-first and child-first close. The [GPU replay](../examples/workspace/bench.rs) ran 500 additional transfers across both documents and 1× and 2× targets. It verified pixels, hit tests, focus, AccessKit bounds and identical normalized floating snapshots. No orphan or lost draft was observed.
- **Persistence and revisions.** The [model tests](../crates/silvan-core/src/dock/tests.rs) exercise bad trees, versions, panel identities, malformed geometry, monitor loss and stale transfer tickets. [Document histories](../crates/silvan-core/src/dock/documents.rs) passed last-view and multi-view close, independent cameras, pending and failed saves, undo during a save, obsolete replies and reuse of a view ID. The [Windows UI Automation test](../tests/workspace_uia.ps1) opened a corrupt file, verified the diagnostic, edited both sides of a transfer, hid and reopened a panel, restored a saved floating layout without replacing newer text and saved through the close prompt.

**Scope.** The example floats one inspector at a time and simulates document persistence in memory. The layout file is real. The desktop ran at 150%. The two-scale checks used physical offscreen GPU targets and modeled work areas. Winit provides full monitor bounds and an optional origin. Hosts can supply smaller usable areas. M10 covers physical Windows mixed-DPI migration and hosted Linux and macOS checks. B6 property editing is due in M7.

#### M6 verification commands

- `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` and `cargo test --locked --workspace` passed. The workspace ran 310 tests. Both ignored grid profiles passed separately with `cargo test --locked --release -p silvan --test css_layout grid_resize_profile -- --ignored --test-threads=1`.
- The isolated macro suites passed 71 tests. The macros and accessibility input, table and Gantt suites passed 138. The isolated canvas, GPU and text suites passed 49, 3 and 6 respectively. The combined default and headless suites passed 188. Minimal, headless and desktop-only example configurations compiled.
- `cargo run --locked --release -p silvan --example workspace --features devtools,headless -- --smoke` and `./tests/workspace_uia.ps1 -Executable target/release/examples/workspace.exe` passed on Windows DX12. The workspace example and desktop probe passed `cargo check` for `x86_64-unknown-linux-gnu` and `aarch64-apple-darwin`.
- `python tests/test_workspace.py`, `python tests/test_cad_bench.py` and `python tests/test_release.py` passed 14, 53 and 12 tests. `python tools/verify_consumers.py` checked 24 facade targets, the desktop probe and all 14 features directly and through a peer. `python tools/verify_assets.py` and `python tools/package_release.py --offline` passed. All ten archive hashes matched. The kit retains the current 0.5.0 package version.
- `python tools/cad/freeze.py --output target/m6-inputs.json` preserved the fixtures, workbench and all 21 dependency profiles. `python tools/baseline/api.py --output target/m6-api.json` found 257 paths and retained all 224 baseline paths in their original profiles. The new paths since M5 are `dock`, `workspace`, `EditorTransfer` and `WindowPlacement`. New methods extend `InputView`, `App`, `WindowOpener` and `WindowHandle`.

**Regression checks.** [B1–B4 passed](../benchmarks/cad-v0.6.0.md#m6-regression-checks). The [original 10k tree](../benchmarks/results/v0.6.0/m6/windows-dx12/cad.json) still missed the 8 ms selection and 16 ms toggle ceilings at 19.3865 and 227.9410 ms p95. Use the [virtual explorer](../benchmarks/results/v0.6.0/m6/windows-dx12/assembly.json) for large assemblies. Selection and expansion took 0.2377 and 1.3428 ms p95. Keep the original control and the M5 instrumentation follow-up in B9. The [release suite](../benchmarks/results/v0.6.0/m6/windows-dx12/release.json) passed 199 metrics and 12 editor samples. The legacy and runtime replays passed 250 presentations and 200 dynamic cycles with zero idle peer submissions.

## M7. Property inspector

**Owners** · Facade, core controls, text and application fixture · **Artifact** · A categorized property grid bound to the selection in M2.

- [x] Add keyboard cell navigation, expandable categories, resizable columns, mixed values, read-only and unavailable states, reset, inline errors and custom editors. Keep field drafts by selection and property ID. Use full labels, units and associated validation messages.
- [x] Extend [validated editing](input.md#opt-in-validated-editors) with application-supplied parsing, display formatting, precision, stepping and validation. The sample handles metric and imperial lengths, fractional inches, a declared decimal locale, arithmetic and incompatible dimensions. Keep the canonical model value separate from rounded display text.
- [x] Preflight all selected objects before committing one change set. On failure keep the draft, identify the invalid part and leave every value and the undo stack unchanged. Specify Enter, blur, Escape, selection change, IME commit, paste and asynchronous validation supersession.
- [x] Verify text undo before commit and application undo after commit. Preserve distinct old values on multi-edit undo. Provide accessible alternatives for dragging, switching visibility and changing dimensions.

**Accept when** B6 passes and the workbench edit succeeds for three parts with distinct starting values. Reject `1 mm + 2 deg`, division by zero, nonfinite values and one locked part without partial mutation. Reformat through five unit changes with no change to the canonical value. An invalid draft survives recycling and a failed close.

**M7 passed on 16 December 2026** with build `741269bd242f+4c9e61f278c646fa`. All B6 limits passed in five of five processes, including both declared decimal separators and both B2 worker traces. See the [measurement method and distributions](../benchmarks/cad-v0.6.0.md#m7-verification) and [raw property and worker samples](../benchmarks/results/v0.6.0/m7/windows-dx12/properties.json).

| Workload | Decimal point p95 | Decimal comma p95 | Limit |
| --- | ---: | ---: | ---: |
| Draft, feedback and scene in a 200-property inspector | 0.9177 ms | 0.6971 ms | 4 ms |
| Commit one change to 100 parts, update history and scene | 1.2911 ms | 0.9661 ms | 16 ms |
| Reject one locked part and show the error | 1.0469 ms | 0.8409 ms | 16 ms |

- **Grid and selection.** The [property controller](../crates/silvan-core/src/properties.rs) uses the M2 explorer's stable keys. The [facade](../crates/silvan/src/property_grid.rs) mounts a page of cells, including category buttons, status messages, a label-width slider, reset and application editors. [Input tests](../tests/input/properties.rs) checked two simultaneous drafts across page eviction, selection changes and category collapse, along with keyboard navigation, read-only and unavailable cells, accessible labels, units and errors.
- **Canonical values.** [Validated editing](../crates/silvan-core/src/validation.rs) now accepts `ValueFormat`. The [sample parser](../examples/cad_workbench/units.rs) handles metric and imperial units, fractions, arithmetic and explicit decimal separators. A high-precision value remained bit-identical through five unit changes. Stepping started from the canonical value. The [input guide](input.md#property-edits-and-history) specifies focus, IME, paste and history boundaries.
- **Atomic edit.** The [two-document workbench](../examples/cad_workbench/main.rs) selected plates 1000, 1002 and 1004 at 10, 10.2 and 10.4 mm. `1 mm + 2 deg`, division by zero, nonfinite values and a lock on 1002 preserved all three values and the history. `1/2 in + 2 mm` committed 14.7 mm to all three. Undo restored each original value and redo reapplied 14.7 mm. The revision reached 3 with the width field focused. Assembly B stayed at revision 0. An invalid draft survived page eviction, another selection, switching documents and a refused close. The host restored the original tab, selection, page, draft and focus.
- **Worker and access.** The [worker replay](../examples/cad_workbench/bench.rs) rejected an obsolete reply and applied the current result once in each of 40 trials. Median completion was 501.7181 ms including an injected 500 ms delay. Pan met the B2 p95 and p99 limits at every size. The [Windows automation test](../tests/properties_uia.ps1) verified error feedback, dimension changes, undo, redo, label resizing without dragging, visibility and reset.

**Reproduce.** Run `cargo run --locked --release -p silvan --example cad_workbench` and follow the [walkthrough](../examples/README.md#cad-property-workbench). Both `-- --smoke` and `-- --smoke --comma` passed on Windows DX12. Run `./tests/properties_uia.ps1 -Executable target/release/examples/cad_workbench.exe` to exercise real UI Automation. The [command](../benchmarks/results/v0.6.0/m7/windows-dx12/commands.json) and [workspace](../benchmarks/results/v0.6.0/m7/windows-dx12/docking.json) reports cover the other B6 rows on the same source.

**Scope.** The sample uses in-memory models, 200 properties per document and eight fields per page. The delay is synthetic. The drawing summarizes the first three selected plates. M8 covers device and IME replay. M10 covers live IME and accessibility checks. M9 integrates full drawing, GPU and window lifetimes. A− qualification remains open.

#### M7 verification commands

- `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` and `cargo test --locked --workspace` passed. The workspace ran 315 tests. The two manual grid profiles passed separately under `cargo test --locked --release -p silvan --test css_layout grid_resize_profile -- --ignored --test-threads=1`.
- `cargo test --locked -p silvan --no-default-features --features macros,accessibility --test input properties::` passed five focused tests. The complete isolated macro suites passed 71 tests. The accessibility, input, table and Gantt run passed 143 tests, the canvas run passed 49 and GPU and text pixel tests passed 3 and 6. The combined default and headless suites passed 193. The workbench compiled with only desktop, macros, canvas and raster text. The example and desktop probe passed `cargo check` for Linux x86-64 and macOS arm64. Native tests ran on Windows.
- `python tools/cad/freeze.py --output target/m7-inputs.json` matched the fixtures, workbench and all 21 dependency profiles. `python tools/baseline/api.py --output target/m7-api.json` found 261 public paths. All 224 baseline paths remain available. M7 adds `ValueFormat`, `properties`, `property_grid` and `property_grid_with` and extends `ValidatedInput`.
- `python tests/test_workspace.py`, `python tests/test_cad_bench.py` and `python tests/test_release.py` passed 14, 57 and 12 tests. `python tools/verify_consumers.py` checked 25 facade targets, the desktop probe and all 14 features directly and through a peer. Asset verification and `python tools/package_release.py --offline` passed. The ten archive hashes and the M7 source files in the kit matched. The package version remains 0.5.0.
- The [standalone explorer and desktop checks](../benchmarks/cad-v0.6.0.md#m7-regression-checks) passed B2 and B3, 199 release metrics, 12 editor samples, 250 presentations and 200 dynamic window cycles.
- A [five-pair M6 and M7 comparison](../benchmarks/cad-v0.6.0.md#m7-paired-command-and-docking-checks) found no increase above 5% across the six comparable B6 CPU workloads. Splitter motion took 0.9128 ms on M6 and 0.9172 ms on M7 at p95.

## M8. Input and accessibility

**Owners** · Winit, core input and accessibility, facade · **Artifact** · Recorded device traces, a capability inspector and a keyboard-only workbench walkthrough.

- [x] Add an opt-in path for extra mouse buttons. Offer experimental pen pressure and tilt, touch gestures and native trackpad zoom and pan. Distinguish unavailable data from a zero reading. Avoid duplicate synthesized mouse actions. Preserve every freehand sample and coalesce only eligible absolute moves.
- [x] Provide a documented adapter for six-axis controllers such as SpaceMouse. Route motion through the focused view, expose dead zones and cancellation, and demonstrate disconnect during orbit. Keep device SDKs optional and outside core.
- [x] Verify capture, focus loss, modal interruption, monitor changes, tool switching and device unplug. Supply ordinary mouse and keyboard equivalents. Validate tab order, focus visibility, high-contrast styling, reduced motion and accessible actions across the new controls.
- [x] Exercise IME preedit, cancellation, commit, candidate placement and undo in rename, command search and dimension editors. Keep accessible selection, property errors and a textual model summary synchronized without announcing every pointer move.
- [x] Keep [automated tests](../tests/input/devices.rs) and replay mandatory for **experimental pen, touch and trackpad input**. Defer physical device testing while these paths are experimental.

**Accept when** replayed traces deterministically end with no stuck button, live capture, double activation or extra transaction. Complete the same edit by keyboard alone. Test pen samples, two-contact transforms and trackpad gestures automatically. Demonstrate the six-axis adapter with a recorded stream and a missing-device fallback. Require physical verification before claiming support for a named controller. Record unsupported combinations explicitly.

**M8 complete. Replay verified on 16 December 2026 with build `82fd8771c9ba+bc44212ba5722d4c`.** The suffix identifies the working source and benchmark inputs. A repeat on `cee6132c0481+763d11177ce69306` matched the original traces, digests and final state across ten release processes in two locales. See the [replay record](../benchmarks/cad-v0.6.0.md#m8-input-verification), [raw traces](../benchmarks/results/v0.6.0/m8/windows-dx12/devices.json) and [native checks](../benchmarks/results/v0.6.0/m8/windows-dx12/native.txt).

| Check | Observed result |
| --- | --- |
| Input ownership | The [input tests](../tests/input/devices.rs) and [workbench](../examples/cad_workbench/input_replay.rs) retained all 480 moves in order, delivered one extra-button activation and left zero held buttons, captures or extra edits. A second contact canceled the single-contact tool. Absolute mouse pan allowed batching. Pen and relative motion bypassed it. |
| Controller | The [adapter](../examples/cad_workbench/controller.rs) supplied eight recorded virtual packets, including a late packet after disconnect. The window worker interrupted orbit, restored the previous camera and left the idle view unchanged. A missing controller exposed keyboard and button alternatives. |
| Interruption and access | Escape, blur, modal entry, focus transfer, retirement and explicit cancellation passed. [Windows UI Automation](../tests/devices_uia.ps1) exercised camera controls, contrast, the capability inspector and the selection summary. On two physical displays the test moved its window from 144 to 96 to 144 DPI. The synthetic stroke canceled on departure. Width retained focus, composition and an in-field candidate rectangle on return. |
| Keyboard edit | The [walkthrough](../examples/README.md#keyboard-only-workbench) selected 1000, 1002 and 1004 from a single selection, rejected `1 mm + 2 deg` and applied `1/2 in + 2 mm`. Undo restored 10, 10.2 and 10.4 mm. Redo restored 14.7 mm. A finished at revision 3 with one undo entry and Width focused. B stayed at revision 0. |
| Text and semantics | Three IME replays per process exercised preedit, cancellation, commit, candidate geometry and undo in command search, rename and width. AccessKit reported the selected keys, error and updated model summary. Moving the pen left the live messages unchanged. Keyboard focus had a visible outline and reduced motion required no animation. |

The changes cover the event vocabulary in `silvan-schema`, routing and cancellation in `silvan-core`, the [native adapter](../crates/silvan-winit/src/devices.rs) in `silvan-winit`, and the `silvan::devices` facade. The [input guide](input.md#extended-device-input) describes the opt-in contract and [controller stream](input.md#six-axis-controllers).

#### M8 device coverage

| Combination | Evidence and remaining work |
| --- | --- |
| Windows 11, DX12, two displays | Native presentation, UI Automation and mixed-DPI window moves passed. Keyboard and composition sequences were injected through the input API. Only US English was configured. The live Japanese IME check remains open and nonblocking. [Spoken Narrator feedback](#windows-accessibility) passed in M10. |
| Pen, touch and trackpad (experimental) | Windows reported zero digitizer flags and zero maximum contacts. No matching digitizer HID was found. The Windows pen history and mask conversion, Winit gesture translation and two-contact logic have automated coverage. Physical pressure, tilt, synthesized mouse suppression and native gestures remain unverified on hardware. These checks are deferred. Winit 0.30.13 exposes desktop pinch on macOS and can expose desktop pan through pixel scroll. A conventional line wheel gives no native gesture information. |
| Six-axis and additional buttons | Software traces only. No standard multi-axis HID was identified. No named controller, vendor driver or physical extra-button mapping is qualified. |
| Linux and macOS | Cross-compilation only. No physical input, screen reader or compositor qualification. There is no native tilt provider in these adapters. |

**Optional hardware follow-up.** Before promoting an experimental input path, run the workbench with `-- --trace-input` and capture the output with device, OS, driver, backend and scale. Draw and cancel a pressure ramp, release outside the viewport, switch tool and unplug during motion. Check that missing axes stay absent, measured zeros remain present, one physical action yields one result and capture ends. Pan and pinch with real contacts and a native trackpad. Check **Inspect input**, the final camera, selection and undo depth against the replay. Keep unsupported channels explicit. M9 owns the combined B7 frame timings and endurance work.

#### M8 verification commands

- `cargo fmt --all -- --check`, `cargo clippy --locked --workspace --all-targets --all-features -- -D warnings` and `cargo test --locked --workspace` passed. The workspace ran 322 tests. The two ignored grid resize profiles passed separately in release mode. Rustdoc passed with warnings denied.
- `cargo test --locked -p silvan-winit --lib` passed 15 tests. The [five device tests](../tests/input/devices.rs) passed with only macros and accessibility. The standalone example parser test rejected malformed and nonfinite packets. The isolated accessibility, input, table and Gantt run passed 148 tests. The macros-only counter, CSS and input run passed 172. Canvas passed 49, GPU pixels 3 and text pixels 6.
- Minimal and headless checks passed. The workbench compiled with only desktop, macros, canvas and raster text. `cargo check --locked -p silvan --example cad_workbench --target x86_64-unknown-linux-gnu --target aarch64-apple-darwin --target i686-pc-windows-msvc` passed.
- `python tools/cad/freeze.py --output target/m8-inputs.json` matched the frozen workload and fixtures. All 21 Silvan feature combinations remained intact. The five Windows profiles that include desktop also enable `Win32_UI_Input` and `Win32_UI_Input_Pointer` in the existing `windows-sys` dependency. Package versions and the lockfile stayed unchanged.
- `python tools/baseline/api.py --output target/m8-api.json` reported 262 public paths. The new module is `devices`. `InputView`, `EventData` and `EventName` gained device APIs. All 261 M7 paths and their feature combinations remain available.
- `python tests/test_workspace.py`, `python tests/test_cad_bench.py` and `python tests/test_release.py` passed 14, 60 and 12 tests. Asset verification passed. `python tools/verify_consumers.py --only examples` checked 25 external facade targets and the standalone desktop probe. `python tools/package_release.py --offline` passed. The ten archive hashes and workbench sources matched.
- `python benchmarks/devices.py --validate benchmarks/results/v0.6.0/m8/windows-dx12/devices.json` independently checks the recorded digests, pen order and pressure, editor traces, controller events and final state. The [native commands](../benchmarks/cad-v0.6.0.md#m8-input-verification) include both decimal modes, the recorded worker stream and the two-display probe.

**[B6 regression checks](../benchmarks/cad-v0.6.0.md#m8-regression-checks)** passed in every process with the updated workbench. The slower locale measured 1.0298 ms p95 for an edit and 1.6318 ms for a 100-part commit, against 4 and 16 ms limits. All 40 delayed validations passed. A 6.1% increase in the five-pair submenu comparison did not persist across 15 more pairs. Keep both series for B9.

## M9. Integrated workbench

**Owners** · All runtime crates, examples, benchmarks · **Artifact** · One packaged example with deterministic replay, hardware walkthrough, headless export and endurance log.

- [x] Run the automated [acceptance scenario](#workbench-acceptance-scenario) and B1–B9 as one candidate suite. Include the actual tree, property grid, command state, menus, docked and floating panels, depth-tested scene, text overlays and accessibility updates. Measure the work of the sample GPU producer separately from Silvan composition.
- [x] Complete the [physical monitor walkthrough](workbench.md#monitor-walkthrough) on two displays at 150% and 100%. Verify sizes, input mapping and idle recovery after returning to the original display.
- [x] Investigate and resolve the [performance findings](../benchmarks/cad-v0.6.0.md#m9-performance-follow-up) against unchanged limits. Repeat B1–B6, input, workbench, lifecycle and release controls on source `94a31c35c296+65b21272dac4eea9`.
- [x] Run two full B7 series, native resize and the 1,000-cycle functional test on one Windows review build. Preserve both series and [verify the reports against the raw traces](../tests/test_workbench.py).
- [x] Repeat the full automated scenario on the [frozen Windows candidate](../benchmarks/cad-v0.6.0.md#m9-frozen-windows-candidate-replay) `b0f535c`. Recheck all five 1080p pan traces against the original limits.
- [x] Trace input receipt, dispatch, signal flush, projection, layout, paint, encoding, submission, GPU timestamps and presentation intervals. Diagnose missed frames using the recorded counters. Recheck correctness after each optimization.
- [x] Run the failure script with a delayed worker, invalid geometry, repeated loads, device recreation, failed producer, invalid workspace and disk-write failure. Preserve recovery snapshots after a simulated fatal exit and verify restoration in a new process.
- [x] Complete the 1,000-cycle functional stress test on Windows DX12 and check all 20 quiescent checkpoints.
- [x] Run the [100-cycle workbench sequence](../.github/workflows/ci.yml) on hosted Linux Vulkan and OpenGL under X11 and Wayland and on hosted macOS Metal. Verify reports against raw traces and keep physical hardware qualification on Windows.
- [x] Verify the [guide](workbench.md#extension-exercise) automatically in an extracted source kit. Add a property and a command and render a custom viewport in a facade-only consumer.
- [x] Have an independent reviewer build the example from the guide, add a property and a command, and connect a custom viewport without private imports. The independent subagent recommended closure after all seven consumer tests passed.

#### M9 Windows review actions

The review of `d277290` reproduced the save and draft failures in a separate client. Source review identified the interactive viewport failure path. The short endurance run showed memory growth that needed an eight-hour check.

- [x] **Critical — Reject save replies from other document managers.** [Save tickets](../crates/silvan-core/src/dock/documents.rs) now carry the issuing manager's identity. The [replacement test](../crates/silvan-core/src/dock/tests.rs) reused document ID, view ID and revision. Both old outcomes returned `Stale`. The replacement remained open, dirty and pending. Its own failure kept the document open and only its successful retry closed the view.
- [x] **High — Recover unfinished edits when parts disappear.** The [grid](../crates/silvan/src/property_grid.rs) shows copyable text and an explicit discard action. The [two-part regression](../tests/input/properties.rs) removed a part during validation, rejected the late reply, restored the draft when the part returned and preserved an unrelated edit. The [close check](../examples/cad_workbench/main.rs) focused the recovered text, reached Discard by keyboard and cleared the last draft without changing the surviving part. Closing and unit changes were unblocked.
- [x] **High — Keep both documents open after a viewport rejection.** The [interactive handler](../examples/cad_workbench/studio/mod.rs) and [scripted run](../examples/cad_workbench/studio/scenario.rs) share recovery. The new `--recovery-smoke` injected a bad producer, waited for a freshly painted depth view, checked both selections, edits, drafts and history, and sent new input to the peer. Windows DX12 and Linux Xvfb Vulkan passed. A rejected primary producer falls back to a plain background until the user requests device recreation.
- [x] **High — Establish long-session memory stability.** The [eight-hour Windows DX12 run](../benchmarks/cad-v0.6.0.md#b8-eight-hour-windows-run) passed on the same executable as the [candidate replay](../benchmarks/cad-v0.6.0.md#m9-frozen-windows-candidate-replay).
  - [x] Record scheduled and native repaint evidence, recovery waits, presentations and both boundaries of every idle interval. Reject any idle presentation in the live run and in offline replay.
  - [x] Trace the [earlier heap growth](../benchmarks/cad-v0.6.0.md#failure-and-endurance-evidence) to Windows accessibility notifications. Keep accessibility enabled and verify matching recovery phases after the COM change.
  - [x] Isolate native queue retention, share the replacement across all affected windows and verify mutex, section and mapped-memory counts at every checkpoint.
  - [x] Repeat [1,000 cycles on DX12](../benchmarks/results/v0.6.0/m9/windows-dx12/b8-retirement/lifecycle.json) and audit the raw measurements against the existing limits.
  - [x] Rerun [1,000 cycles after the repaint fixes](../benchmarks/results/v0.6.0/m9/windows-dx12/b8-repaint/lifecycle.json) on `b0f535c`. Verify all 20 checkpoints and every idle boundary against the [raw trace](../benchmarks/results/v0.6.0/m9/windows-dx12/b8-repaint/endurance.txt).
  - [x] Complete one uninterrupted [eight-hour B8](../benchmarks/results/v0.6.0/m9/windows-dx12/b8-eight-hour/lifecycle.json) with accessibility enabled. Verify the working set, private commit, heap, GPU, handles and all 1,000 idle intervals against the [raw trace](../benchmarks/results/v0.6.0/m9/windows-dx12/b8-eight-hour/endurance.txt).

**Accept when** all four review actions pass and the baseline and candidate reports include raw evidence for every required workload. A fresh replay reaches the expected model hash, focus, history and live-resource counts after every failure path. The benchmark record identifies exactly which hardware and device capabilities were exercised.

#### M9 evidence

**Controller replay follow-up, 18 December 2026.** The separate [macOS desktop test in run #45](https://github.com/gantro/silvan/actions/runs/50348632692/job/155319752590) missed the worker's orbit. Delivering packets after a window blur reproduced the missed orbit locally. The [regression test](../examples/cad_workbench/input_replay.rs) verifies that blurred input leaves the camera alone. The smoke test now verifies the order of all eight worker packets, restores the saved focus and applies the recording in one UI turn. Live input still checks focus for every packet. Two native Windows DX12 trials per decimal mode passed. Both modes run in Windows and macOS CI.

**Hosted verification, 18 December 2026.** All five workbench jobs passed on `bccf8a7` in [run #45](https://github.com/gantro/silvan/actions/runs/50348632692). The [archived reports and traces](../benchmarks/cad-v0.6.0.md#hosted-results-18-december-2026) passed independent replay. Linux X11 and Wayland each ran Vulkan and OpenGL on llvmpipe. macOS used paravirtualized Metal. Each configuration completed 100 cycles, both close orders, six device recoveries and 100 idle intervals with zero idle submissions. OpenGL and Metal lack GPU allocation telemetry. Windows DX12 and Linux Vulkan retained the allocation checks.

**Windows physical verification, 18 December 2026.** The [RTX 4060 DX12 replay](../benchmarks/results/v0.6.0/m9/windows-dx12/functional-100/lifecycle.json) used the same executable and fixtures as the eight-hour run. All 100 cycles passed in 22.212 s. Both close orders, six device recoveries and 100 quiet idle intervals passed. The [four native resizes](../benchmarks/results/v0.6.0/m9/windows-dx12/functional-100/resize.txt) picked plate 1000 and left both windows idle.

The [workbench UI Automation probe](../benchmarks/results/v0.6.0/m9/windows-dx12/functional-100/devices-uia.txt) verified capture cancellation, focus and synthetic composition across 150% → 100% → 150%. The [desktop controls and keyboard tests](../benchmarks/results/v0.6.0/m9/windows-dx12/functional-100/windows-uia.txt) also passed, including editor movement in the reverse direction while its peer stayed at 100%. The [M10 speech walkthrough](#windows-accessibility) passed. The 200% display and live Japanese candidates remain open and nonblocking.

**Eight-hour B8, 18 December 2026.** Windows DX12 passed on `15be5303a75c` in one uninterrupted run. The workbench executable and fixtures matched the frozen candidate. All 1,000 document cycles, 51 controlled device recoveries and 20 resource checkpoints passed. The host presented 1,000 times on focus loss and **zero times during measured idle**. The [offline audit](../tests/test_workbench.py) and all 89 workbench and CAD benchmark tests passed.

The [memory analysis](../benchmarks/cad-v0.6.0.md#b8-eight-hour-windows-run) found that checkpoints immediately after recovery used more process memory than those ten cycles later. The first and last five samples contained different proportions of these phases. The overall working-set median rose 67.21 MiB. Comparing the first and last five within each phase gave increases of 3.18 and 1.35 MiB respectively. Peak extra live heap was 1,960 bytes. Accounted GPU bytes, mutexes and section handles stayed constant. Retain the phase comparisons for future runs.

**Frozen Windows candidate, 17 December 2026.** With no 0.6.0 RC tag available, the [automated replay](../benchmarks/cad-v0.6.0.md#m9-frozen-windows-candidate-replay) used the last green main commit `b0f535c`. The [40 DX12 traces](../benchmarks/results/v0.6.0/m9/windows-dx12/candidate/frames.json) all passed. One 1080p pan had four gaps above 25 ms in 3,594 intervals (0.11%, limit 1%). Its longest gap was 59.30 ms. The other four had none. Both close orders, recovery, export and native resize passed.

The [same executable](../benchmarks/results/v0.6.0/m9/windows-dx12/candidate/lifecycle.json) completed 1,000 cycles in 224.871 s with 20 matching checkpoints and zero idle submissions. At equivalent recovery phases live Rust heap fell 40 bytes from cycle 100 to 1,000. Accounted GPU bytes, mutexes, section handles and mapped bytes stayed flat. The working-set median rose 5.91 MiB between the first and last five checkpoints, including 0.34 MiB between the last two groups. The previous replay rose 8.94 and 0.74 MiB respectively. Both ended near 345 MiB. The eight-hour run was on hold at that point.

**Candidate controls.** B1–B6, device replay and all fixed B9 budgets passed. The [historical 10k tree](../benchmarks/results/v0.6.0/m9/windows-dx12/candidate/cad.json) kept the aggregate controls command nonzero. Selection and toggle took 18.82 and 193.50 ms against 8 and 16 ms. The workbench's [virtual explorer](../benchmarks/results/v0.6.0/m9/windows-dx12/candidate/assembly.json) took 0.27 and 1.58 ms. The [B9 comparison](../benchmarks/results/v0.6.0/m9/windows-dx12/candidate/release/comparison.json) flagged 24 increases above 5%. Five repeated in both graphics launch orders. [Longer profiles](../benchmarks/results/v0.6.0/m9/windows-dx12/candidate/release/readback.json) cleared all five after warmup. Retain the higher opening card wait and canvas copy times for M10. The offline audit and 88 workbench and CAD benchmark tests passed.

**Windows review.** Source `d27729024913+80c3f8e6c0283cf5` passed 328 workspace tests and seven CAD workbench tests. The isolated input, virtual table and Gantt run passed 149 tests. Formatting, strict Clippy, Rustdoc, headless and minimal builds, asset verification, source-kit packaging and all ten archive hashes passed. All 104 Python checks passed, including the audit of both B7 series. See the [review replay](../benchmarks/cad-v0.6.0.md#m9-windows-review-replay) for the native measurements.

**Review benchmarks, 16–17 December.** Both B7 series used the same executable and unchanged thresholds. The [first series](../benchmarks/results/v0.6.0/m9/windows-dx12/review/frames.json) passed 39/40 traces. One 1080p pan exceeded 25 ms on 41 of 3,599 intervals (1.14%, limit 1%). The [repeat](../benchmarks/results/v0.6.0/m9/windows-dx12/review/repeat/frames.json) passed 40/40 with no late intervals and a worst input-to-submit p95 of 4.067 ms. Both delivered every final revision and submitted no frames after settling.

The [1,000-cycle replay](../benchmarks/results/v0.6.0/m9/windows-dx12/review/lifecycle.json) passed all 20 functional checkpoints and short-run memory limits. Heap grew by 1,705,264 bytes from cycle 100 to 1,000 at comparable recovery phases. Long-session stability remained open at that point. B1–B6, input and B9 passed for the workbench. The separate [fully mounted tree](../benchmarks/results/v0.6.0/m9/windows-dx12/review/cad.json) still missed both 10k limits. Virtual selection and expansion at 10k took 0.2371 and 1.3639 ms.

**B8 interrupted, 17 December.** Both [Windows DX12 sessions](../benchmarks/cad-v0.6.0.md#b8-interrupted-windows-sessions) failed the idle assertion on `c9e086d`. The host presented one extra frame at cycle 913 and seven at cycle 5 on the repeat. The counter includes native paints. The triggering events were not logged. The first session verified 913 saved models and 18 matching checkpoints before stopping. Live heap rose by 1,519,264 bytes between cycles 100 and 900. All 32 sampled intervals with device recreation added two mutexes, two section handles and 88 KiB of mapped memory apiece. The 32 intervening intervals showed no such growth.

**B8 short replay, 17 December.** The [instrumented Windows run](../benchmarks/cad-v0.6.0.md#b8-windows-retirement-and-repaint-replay) completed 1,000 cycles in 205.838 s. All 20 checkpoints matched. The 51 controlled recoveries took 373.28 ms p95. The host presented once at startup, 1,000 times after focus loss and 51 times for recovery. All 1,000 measured waits were idle. A pending recovery paint can outlive surface installation. The replay now waits for that paint before starting the timer. The original failures cannot be attributed retrospectively.

At cycles 100 and 1,000, live Rust heap changed by **−2,352 bytes** compared with +1,705,264 on the previous review build. Peak extra live heap was 12,944 bytes and extra accounted GPU memory was zero. All 20 samples had 20 mutexes, 10 sections and 17,321,984 mapped bytes. Process handles ranged from 491 to 501. The working-set median rose 12.25 MiB between the first and last five checkpoints, including 1.20 MiB between the last two groups of five. Long-session stability remained open at that point.

**Short replay verification.** Formatting, strict Clippy, minimal, desktop-only and headless builds passed. The Windows runs passed 329 workspace tests, 19 all-feature windowing tests, seven workbench tests and 247 isolated-feature tests. The 109 Python unit checks included 23 workbench checks. Compiled assets, the independent table consumer, recovery and input smoke tests, native UI Automation and shell path delivery passed. Packaging, all ten archive hashes and the first-window UI Automation check from the source kit passed. See the [Windows file drop and COM behavior](input.md) for host integration limits.

**B8 after the repaint fixes, 17 December.** The [Windows DX12 rerun](../benchmarks/cad-v0.6.0.md#b8-windows-replay-after-the-repaint-fixes) on `b0f535c` passed 1,000 cycles in 223.898 s. All model hashes and 20 resource checkpoints matched. All 51 controlled recoveries completed at 379.55 ms p95. The host finished all 50 queued recovery paints before measurement. **Zero frames appeared during 1,000 idle intervals.** This run recorded no focus-loss paints. The hosted scenarios below exercised focus transitions.

Across the 20 checkpoints, live Rust heap exceeded the cycle 50 baseline by at most 4,704 bytes and fell 5,272 bytes from cycle 100 to 1,000. Accounted GPU growth was zero. All samples held at 20 mutexes and 10 section handles. Mapped memory stayed at 31.52 MiB, 15 MiB above the previous baseline. Median working set rose 8.94 MiB between the first and last five checkpoints. The [eight-hour run](#m9-evidence) subsequently verified long-session stability.

**GitHub Actions.** [Run #42 on the same commit](https://github.com/gantro/silvan/actions/runs/50207038474) passed all five jobs. Windows DX12, Linux Vulkan and macOS Metal each passed the workbench replay and 200 runtime window cycles with zero idle peer frames. The table records the earlier [failures on d277290](https://github.com/gantro/silvan/actions/runs/49970744795) and their follow-up.

| Job | Diagnosis and local verification |
| --- | --- |
| [Windows DX12](https://github.com/gantro/silvan/actions/runs/49970744795/job/154028119244) | Reproduced the timeout. Windows exposes the owned inspector under its owner. The [UI Automation test](../tests/workspace_uia.ps1) now looks there and excludes child windows when checking the original editor's retirement. Float, edit, redock, restore, native close and save passed. Command, property and device UI Automation also passed. |
| [Linux Vulkan](https://github.com/gantro/silvan/actions/runs/50207038474/job/154841973580) and [macOS Metal](https://github.com/gantro/silvan/actions/runs/50207038474/job/154841973601) | The [command replay](../examples/commands/main.rs) captures both popup scenes in one UI turn so a native blur between presentations cannot interrupt the key sequence. [Openbox placement](../.github/workflows/runtime-openbox.xml) keeps Linux views visible. The [workbench](../examples/cad_workbench/studio/endurance.rs) lets macOS activation settle and drains pending paints before measuring idle. |

Run the [interactive workbench](workbench.md) or replay both native close orders with `cargo run --locked --release -p silvan --example cad_workbench --features devtools,headless -- --scenario target/session-1`. Supply a new session directory. See the [measurement record](../benchmarks/cad-v0.6.0.md#m9-verification) for workload limits and scope.

| Check | Earlier Windows DX12 evidence |
| --- | --- |
| [Two native documents](../benchmarks/results/v0.6.0/m9/windows-dx12/scenario.txt) | Pointer and keyboard activation, thin edge hover, crossing selection, filtered keys 1000, 1002, 1004 and AccessKit selection passed. Width rejection left all values unchanged. Commit, undo, redo and drag cancellation ended at 14.7 mm and revision 3. |
| Inspector and renderer | Float, split, restore with a missing monitor and redock retained the 17 mm draft. A rejected producer and controlled recreation preserved the field, history and selection. Monitor geometry here is simulated. |
| Writes and recovery | A real failed write preserved the previous file. A delayed save and stale validation left the newer edit intact. Cancelling close and saving Height at 9 mm ended at revision 4 with Width focused and history 2/0. Both close orders rejected late actions. |
| [Forced exit](../benchmarks/results/v0.6.0/m9/windows-dx12/recovery.model) | A writer exited with status 86 after syncing the snapshot. A fresh process recovered hash `067b0b2c396a8559`, revision 4, Width focus and fresh history 0/0. A 2× model-only [export](../benchmarks/results/v0.6.0/m9/windows-dx12/export.txt) verified 100 × 40 physical pixels, clipping and absence of chrome. |
| [Desktop traces](../benchmarks/results/v0.6.0/m9/windows-dx12/frames.json) | All 40 traces passed at 1080p and 4K, including 1.44 million scheduled revisions, zero lost final revisions and no settled idle submissions. Worst p95 CPU 1.710 ms and GPU 6.903 ms. Worst input-to-submit p99 5.204 ms. See [B7 analysis](../benchmarks/cad-v0.6.0.md#desktop-frame-results) for the first failure and the two late intervals. |
| [Native resize](../benchmarks/results/v0.6.0/m9/windows-dx12/resize.txt) and [two-display walkthrough](../benchmarks/results/v0.6.0/m9/windows-dx12/monitor-walk.json) | Both passed. On the physical 150% → 100% → 150% trip, plate 1000 was picked at 1650 × 1080, 1160 × 760, 1140 × 740 and 1650 × 1080 px. Both windows submitted zero frames during ten settled seconds. The 200% transition remains in M10. |
| [Controls](../benchmarks/cad-v0.6.0.md#integrated-controls) | B1–B6, virtual explorer, input replay and existing release budgets passed. The separate fully mounted historical client missed selection and toggle limits at 10k. |
| [Endurance](../benchmarks/results/v0.6.0/m9/windows-dx12/endurance.txt) | 1,000 cycles in 394.275 s, including 100 loads of 100k parts, 1,000 detachments, interrupted validations, failed writes and malformed restores, plus 51 device recreations. Every checkpoint matched the host baseline. The [subsequent eight-hour run](#m9-evidence) completed duration qualification on Windows. |
| [Earlier functional repeat](../benchmarks/results/v0.6.0/m9/windows-dx12/recheck/lifecycle.json) | 1,000 cycles in 279.944 s. All 20 counts matched. Device recovery p95 735.03 ms. Peak extra live heap 791,576 bytes and zero extra accounted GPU bytes. |
| [Optimized workbench](../benchmarks/results/v0.6.0/m9/windows-dx12/performance/final/frames.json) | All eight 60-second traces passed. Of 288,000 revisions, 28,807 were submitted and 259,193 coalesced. All final revisions arrived and both windows settled to zero submissions. Worst p95 CPU 1.840 ms, GPU span 7.433 ms, input to submit 7.141 ms and submission interval 17.338 ms. [One long interval](../benchmarks/cad-v0.6.0.md#desktop-frame-results) reached 37.976 ms. |
| [Optimized lifecycle](../benchmarks/results/v0.6.0/m9/windows-dx12/performance/final/lifecycle.json) | Same executable as the eight traces. Scenario, both close orders, recovery and export passed. 1,000 cycles in 285.659 s, 20 exact checkpoints and 51 device recoveries at 639.79 ms p95. Peak extra heap 1,707,232 bytes, zero extra accounted GPU memory. [Allocation sampling](../benchmarks/cad-v0.6.0.md#failure-and-endurance-evidence) found surviving Windows accessibility allocations. Keep their lifetimes and the growing working set under investigation in B8. |
| [Original findings](../benchmarks/cad-v0.6.0.md#regression-repeats) and [performance follow-up](../benchmarks/cad-v0.6.0.md#m9-performance-follow-up) | All ten optimized release runs met unchanged limits. In ten independent pairs against 0.5.0, style and layout fell from 28.05 to 24.95 µs p95. P1 map request fell from 0.75 to 0.50 µs and completion from 0.50 to 0.40 µs. Pixel copy rose 1.89% and fell in the reverse series. The 15.5% clean-build increase did not repeat. The release gallery grew 2.07% and the macros-only development binary 10.94%. |
| [Additional timing review](../benchmarks/results/v0.6.0/m9/windows-dx12/performance/final/release/stages.json) | List wait and canvas preparation exceeded 5% in both short replays. In five longer pairs, wait measured 187.8 → 186.0 µs and canvas preparation 1.1626 → 1.2056 ms (+3.70%). Accept the residual 43 µs cost and retain the short maxima in candidate review. No limit changed. |
| [B6 replay](../benchmarks/results/v0.6.0/m9/windows-dx12/performance/final/paired.json) and [additional inspector pairs](../benchmarks/results/v0.6.0/m9/windows-dx12/performance/final/properties-repeat.json) | All gates passed against M8. Native handoff fell from 22.67 to 21.00 ms p95. Plain pan with 100k parts measured 4.7 µs on both builds in ten additional pairs. The earlier empty-pan and comma-edit increases did not persist. |
| [Downstream consumer](../tools/cad/extend_workbench.py) and [independent build](../benchmarks/results/v0.6.0/m9/windows-dx12/independent-build.txt) | The subagent built the extracted source kit offline and verified both close orders and the 2× export. Its separate consumer depended only on `silvan`. A new Stock allowance command edited three parts in one undo step. A custom viewport tracked edits, undo and redo across two sizes. All seven tests passed without private imports or missing hooks. |
| Build and packaging | The optimized build passed 326 workspace tests and five workbench unit tests. Both manual grid profiles passed in the original run. Formatting, strict Clippy, Rustdoc, isolated features, raw report checks, source kit and ten archive hashes passed. Linux x86-64, macOS ARM64 and Windows x86 checks were compile-only. |
| API inventory | No previously available facade path disappeared across 21 profiles. DeviceSnapshot and SurfaceProfile are new. The all-features configuration now enables WGPU devtools. The other 20 resolved profiles match M8. |

**Monitor follow-up.** Moving the workspace from the 3840 × 2160 primary at 150% to a 1680 × 1050 display at 100% exposed a placement error. The new [monitor test](../examples/README.md#docking-workspace) verified both inspectors at their panel positions and against the right and bottom edges. Windows ownership and stacking passed, followed by 100 detachments with no orphans. A separate regression follows a painted plate through drags at three compact workbench widths and checks middle-button panning at two integrated plan sizes. The original 40-trace series predates these fixes. The optimized eight-trace replay and both full Windows review series include them.

**Decision.** All four [Windows review actions](#m9-windows-review-actions) passed. The Windows DX12 scenario repeat, two-display walkthrough, independent example build and eight-hour B8 check are complete. The [hosted matrix](../benchmarks/cad-v0.6.0.md#hosted-workbench-checks) passed. M9 is complete. Physical Linux and macOS checks remain experimental and unverified outside the 0.6.0 release criteria.

## M10. Release qualification

**Owners** · Release engineering and platform maintainers · **Artifact** · Reproducible 0.6.0 candidate, migration guide, performance report and completed decision table.

| Required environment | Manual and automated evidence |
| --- | --- |
| Windows 11, physical DX12 | Reference B1–B9 runs, 100% ↔ 150% display moves, 4K, UI Automation and Narrator. Follow up on 200% and live Japanese IME separately. |
| Hosted Linux | Vulkan and OpenGL under X11 and Wayland, both window close orders, drag cancellation, recovery and 100-cycle workbench reports |
| Hosted macOS, Metal | Command mappings, multi-window recovery and a 100-cycle workbench report |
| WSLg | Retest the Wayland Vulkan disconnect with the same editor-first sequence and a second compositor. Keep software, virtualized and physical results separate. |

- [x] Run keyboard, focus, picking and idle checks, the full B7 series and a 1,000-cycle B8 check on `4d404eb`.
- [x] Correct the guided test stall and repeat physical picking, focus, resize and idle checks at 100% and 150% on `94d72cc`.
- [x] Verify spoken Narrator feedback for hierarchy, selection and errors. Record the driver, reader and active input configuration.
- [ ] **Nonblocking.** Extend the real monitor trip to 200% and recheck picking, focus and idle behavior.
- [ ] **Nonblocking.** Verify Japanese IME composition and a visible candidate window. Record the installed IME version.
- [x] Document the [WSLg exclusion and tested X11 fallback](release-0.6.0.md#desktop-coverage-and-limits). Keep X11 and Wayland hosted regression checks mandatory.
- [x] Compare the 21 existing public feature profiles and any new ones against 0.5.0. Compile facade-only consumers on Rust 1.95 and stable, including dependency-only feature activation. Document deliberate breaks with before/after callers, supported fallbacks and a tested migration. Preserve the counter, Gantt, editor, dashboard, viewport and headless export.
- [x] Run the [workspace CI matrix](../.github/workflows/ci.yml), the focused checks below and B9. Verify aligned crate versions, dependency direction, the lockfile, asset notices, licenses, downstream consumers and rustdoc. Keep benchmark-only dependencies outside the runtime.
- [x] Update the source-kit allowlist, public guides, example list, archive tests and candidate verifier for the new example. From a clean candidate, verify checksums and run the packaged workbench, counter, Gantt and headless export. Leave planning documents out of the source kit.
- [x] Verify the [M9 save, draft and interactive viewport fixes](#m9-windows-review-actions) on the frozen candidate. Link the regression results and prior eight-hour memory report.
- [x] Accept the 40-minute frame series and 1,000 cycles on `4d404eb` together with the focused monitor retest on `94d72cc`. The project owner waived the additional integrated repeat.
- [x] Accept the uninterrupted [M9 eight-hour B8 run](../benchmarks/cad-v0.6.0.md#b8-eight-hour-windows-run) for long-session memory sign-off.
- [x] Publish a decision record for each A− row with revision, machine, command, evidence path, outcome and open defects. Record the exact build for each check and the scope of the accepted results.

**Accept when** every required row passes under the [dated decision](#m10-decision-record), with a record of unsupported optional devices. Hardware that was unavailable stays marked unverified. Release notes may only claim demonstrated capabilities.

### M10 evidence

**WSLg, 18 December 2026.** On Windows 11 build 26300, Ubuntu 26.04.1, Mesa 26.0.8 llvmpipe and 1× scale, [first](../benchmarks/results/v0.6.0/m10/wslg/live-1.json) and [second](../benchmarks/results/v0.6.0/m10/wslg/live-2.json) runs reproduced a connection reset in both Vulkan editor-first trials on WSLg Wayland. X11 passed 24/24 across Vulkan and GL. Wayland GL passed 12/12 on this sample, but had a prior disconnect. The same cross-linked 0.6.0 executables at `a1901f2` passed [6/6 labwc controls](../benchmarks/results/v0.6.0/m10/wslg/labwc.json). Use X11 for this WSLg setup. The specific failing component is unresolved. Run `tools/baseline/wayland.py` twice with `--live` and once with `--labwc labwc` per the [probe instructions](../tools/baseline/README.md), with the X11 keyboard library available and Mesa software rendering selected.

**18 December 2026 · Release approved.** The nine workspace crates and lockfile are aligned at 0.6.0. [Frozen candidate](https://github.com/gantro/silvan/commit/4d404eb6243add357e761f0c47cef80025326755) `4d404eb6243a` produced the [full benchmark record](../benchmarks/cad-v0.6.0.md#m10-release-qualification). A physical drag exposed a stall in the guided test. Follow-up `94d72cce8bd7` changed only the example and two guides. Its [focused Windows checks](#windows-accessibility) passed. The two builds have separate evidence and checksums.

### M10 decision record

The table evaluates `4d404eb6243a` on the Windows 11 reference PC, Ryzen 5 5600X, RTX 4060 DX12 driver 32.0.16.1088, Rust 1.100.1. The [input manifest](../benchmarks/results/v0.6.0/m10/inputs.json) identifies the 21 feature profiles, fixtures and budgets. In the table, `--only` selects a workload in `python -B benchmarks/workbench.py --backend dx12 --reference`.

**18 December 2026 · Scope of approval.** The project owner accepted the M9 endurance run at `15be530`, the M10 frame series and lifecycle run at `4d404eb`, and the focused physical retest at `94d72cc`. Across these revisions only README files changed under `crates/`. Workspace version pins and the workbench example changed. The results apply to the recorded builds. No extra eight-hour, 40-minute or 1,000-cycle run was performed for the tag.

| A− decision | Outcome | Command, evidence and remaining issues |
| --- | --- | --- |
| Large assemblies | **Pass with the virtual explorer** | `--only controls` passed [B1–B3](../benchmarks/cad-v0.6.0.md#b1b6-on-the-frozen-candidate) on the scalable path. At 10k, selection and expansion were 0.1974 and 1.2606 ms p95. At 100k they were 0.2096 and 1.2198 ms. The separate [persistent tree replay](../benchmarks/results/v0.6.0/m10/windows-dx12/controls/cad.json) kept the combined command at exit 1. It missed both 10k targets in every run. |
| Viewport trust | **Pass** | `--only controls` passed the [indexed oracle](../benchmarks/results/v0.6.0/m10/windows-dx12/controls/geometry.json) and [live views](../benchmarks/results/v0.6.0/m10/windows-dx12/controls/live_views.json). The [recovery smoke test](../benchmarks/results/v0.6.0/m10/candidate.json) exercised a rejected producer with an active draft. |
| Professional interaction | **Pass with two nonblocking follow-ups** | `--only controls`, [keyboard and UI Automation](../benchmarks/results/v0.6.0/m10/windows-dx12/windows-uia.txt) and [Narrator](#windows-accessibility) passed the covered workflows. The corrected two-display walkthrough passed on `94d72cc`. The 200% transition and visible Japanese IME candidates remain unverified. Track the repeated spoken validation message. |
| Responsive and recoverable desktop | **Pass** | `--only frames --full` passed [40/40 traces](../benchmarks/cad-v0.6.0.md#b7-frame-series) without a single interval over 25 ms. `--only lifecycle --cycles 1000` passed [both close orders and 51 recoveries](../benchmarks/cad-v0.6.0.md#b8-short-run-and-recovery). The [M9 endurance run](../benchmarks/cad-v0.6.0.md#b8-eight-hour-windows-run) passed the eight-hour limits. |
| Adoption and shipping | **Pass** | [Ten CI jobs](https://github.com/gantro/silvan/actions/runs/50357048085), [30 Windows checks](../benchmarks/results/v0.6.0/m10/checks.json), `python tools/verify_consumers.py` on both toolchains and `python tools/verify_candidate.py --desktop` passed. [B9](../benchmarks/cad-v0.6.0.md#b9-candidate-comparisons) passed fixed limits. See [release notes](release-0.6.0.md) for installation, migration and platform limits. |

**A− accepted for 0.6.0.** All five rows pass within the scope above. [GitHub release](https://github.com/gantro/silvan/releases/tag/v0.6.0) · [Silvan on crates.io](https://crates.io/crates/silvan/0.6.0). The optional independent CAD pilot and second GPU class remain outside the A− decision.

### Windows accessibility

The [native tests](../benchmarks/results/v0.6.0/m10/windows-dx12/windows-uia.txt) exercised menus, keyboard focus, editor and preview, property rejection, history, tree and table navigation, workspace restoration, dialogs, and the 96 → 144 → 96 DPI editor trip. The preview stayed at 96 DPI. The [workbench monitor test](../benchmarks/results/v0.6.0/m10/windows-dx12/devices-uia.txt) passed capture cancellation, focus and synthetic composition at 144 → 96 → 144 DPI. The first [attempt](../benchmarks/results/v0.6.0/m10/monitor-fix/stalled-1.txt) and a [second drag](../benchmarks/results/v0.6.0/m10/monitor-fix/stalled-2.txt) on `4d404eb` stalled after the initial 150% pick. The window changed scale but never presented the requested 1160 × 760 size. The [guided test fix](../examples/cad_workbench/studio/resize.rs) retries pending requests while retaining the original start time, ignores retired timers, times out after ten seconds and accepts Close.

On `94d72cce8bd7`, the [physical walk](../benchmarks/results/v0.6.0/m10/monitor-fix/monitor-walk.json) passed 150% → 100% → 150%. Run `--only monitor-walk` and follow the [title-bar instructions](workbench.md#monitor-walkthrough). Both scale transitions retried once. The [raw trace](../benchmarks/results/v0.6.0/m10/monitor-fix/monitor-walk.txt) recorded plate 1000 at 1650 × 1080, 1160 × 760, 1140 × 740 and 1650 × 1080. Both windows stayed idle for ten seconds. [Ordinary resize](../benchmarks/results/v0.6.0/m10/monitor-fix/resize.json), [monitor input](../benchmarks/results/v0.6.0/m10/monitor-fix/devices-uia.txt), formatting, strict workspace Clippy, nine workbench tests and the [new source kit and desktop walkthrough](../benchmarks/results/v0.6.0/m10/monitor-fix/candidate.json) passed. The project owner accepted this focused retest for the guided test fix.

On the initial candidate, Windows Narrator reported file version 10.0.26100.10075, numeric resource version 10.0.26100.10248. With the release `cad_workbench` open, select Group 00, press Down and Space, then move to the next plate. System audio confirmed the expanded group at level one, Plate 1000 at level two and position one of 100, the one-part selection and 10.000 mm width, and the unselected sibling at position two. In Width, replacing the value with `x` announced “Expected a number.” Pasting `1 mm + 2 deg` announced “Incompatible dimensions” twice in one sample. Escape restored 10.000 mm. The duplicate announcement is a usability issue. No invalid value was applied.

The user language list had only en-US with keyboard 0409:00000409. A Japanese IME version and visible conversion candidates could not be verified. Check preedit, candidate placement, cancellation and commit on a host with that input method enabled. The available displays cover 100% and 150%. Run `--only monitor-walk --three-displays` for the remaining 100% → 150% → 200% → 100% route. A 4K render target at 2× does not exercise a native DPI change.

### Release engineering

- **Compatibility.** The [per-profile diff](../benchmarks/results/v0.6.0/m10/api-diff.json) against 0.5.0 shows 224 → 265 recorded facade paths, no removed paths and no change in public feature declarations. [Migration examples](v0.6.0.md) cover the deliberate `Counter` and `Presentation` changes. The old caller compiled on `9c0c4f1` and raised E0004 and E0027 on 0.6.0. The migrated caller compiled on both. Stable and 1.95 checked 25 facade targets, a standalone desktop probe and 14 direct and peer feature activations each.
- **Local verification.** [Checks and test names](../benchmarks/results/v0.6.0/m10/checks.json) include strict Clippy and rustdoc, 329 workspace tests, eight workbench tests, 199 focused tests with defaults and 149, 49, 70, four and six tests in isolated configurations. Workspace graph, release, CAD and workbench Python suites passed 14, 15, 60 and 33 checks respectively at freeze. The two ignored grid profiles passed separately in release mode. After the fix and archival checks, the four Python suites passed 14, 15, 60 and 39 tests (128 total). The asset notices and all 373 dependency licenses passed.
- **M9 regressions.** The [focused tests](../benchmarks/results/v0.6.0/m10/checks.json) rejected old save outcomes after manager replacement, kept the missing part's draft copyable, allowed focus and explicit discard on close, and removed a rejected primary producer until retry. The [packaged workbench](../benchmarks/results/v0.6.0/m10/candidate.json) passed `--recovery-smoke` and the AB and BA scenarios. The [M9 eight-hour memory report](../benchmarks/cad-v0.6.0.md#b8-eight-hour-windows-run) provides the accepted long-session evidence. The M10 [short sample](../benchmarks/results/v0.6.0/m10/windows-dx12/lifecycle.json) has `full_duration: false`.
- **Distribution.** [Windows checksums and walkthrough](../benchmarks/results/v0.6.0/m10/candidate.json) cover nine Cargo archives and the source ZIP. The extracted kit ran counter, viewport, Gantt, workbench, recovery and export. The 2× crop matched the saved pixels and the window-free drafting example produced a 720 × 400 PNG. [Reproduction](../benchmarks/results/v0.6.0/m10/reproduction.json) matched all 348 unpacked kit files across Windows stable and Ubuntu Rust 1.95. The local ZIP regenerated byte-for-byte. The cross-host archives have distinct checksums. After line-ending normalization the only differing crate entries were eight lockfiles with local sibling checksums. All 373 third-party pins matched.
- **Hosted platforms.** [Run 48](../benchmarks/results/v0.6.0/m10/ci.json) passed all ten jobs on the frozen commit, including the dependency audit, packaging and three desktop jobs. Each [hosted workbench report](../benchmarks/results/v0.6.0/m10/hosted) passed both close orders, 100 cycles, six recoveries and 100 quiet intervals. On llvmpipe, X11 Vulkan and GL took 23.626 and 17.372 s, Wayland Vulkan and GL 25.537 and 23.093 s. Virtualized Apple Metal took 88.894 s. GL and Metal lacked GPU allocation telemetry. These are functional checks. Physical Linux and macOS remain experimental and unverified.

### Existing verification commands

Run from the workspace root. On a clean checkout of `4d404eb6243a`, compare the API with the reviewed 0.6.0 inventory and regenerate the candidate fingerprints. The [migration guide](v0.6.0.md) explains the changes from the separate 0.5.0 baseline. The [CAD replay](../benchmarks/cad-v0.6.0.md#reproduce-or-audit) has its own exit codes for timing failures.

```sh
python tools/baseline/api.py --against tools/baseline/api-0.6.0.json
python tools/cad/freeze.py --output target/candidate-inputs.json
python tests/test_workbench.py
python tests/test_cad_bench.py
python benchmarks/commands.py --reference --validate benchmarks/results/v0.6.0/m7/windows-dx12/commands.json
python benchmarks/live_views.py --reference --validate benchmarks/results/v0.6.0/m6/windows-dx12/live_views.json
python benchmarks/docking.py --reference --validate benchmarks/results/v0.6.0/m7/windows-dx12/docking.json
python benchmarks/properties.py --reference --validate benchmarks/results/v0.6.0/m7/windows-dx12/properties.json
python benchmarks/update.py --validate benchmarks/results/v0.6.0/m1/windows-dx12/update.json
cargo fmt --all -- --check
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace
cargo test --locked -p silvan --features devtools,headless --example cad_workbench
cargo test --locked -p silvan --features headless --test canvas --test input --test virtual_list --test virtual_table
cargo test --locked -p silvan --no-default-features --features macros,accessibility --test input --test virtual_table --test gantt
cargo test --locked -p silvan --no-default-features --features canvas,macros,headless --test canvas
cargo check --locked -p silvan --no-default-features
cargo check --locked -p silvan --no-default-features --features headless
python tests/test_workspace.py
python tools/verify_consumers.py
python tests/test_release.py
python tools/package_release.py
python tools/verify_candidate.py --desktop --output target/candidate.json
```

### Recording progress

For each milestone, record the candidate revision, affected crates, verification command, observed result, benchmark or screenshot location and unresolved issues beside the checklist. Keep results under `benchmarks/results/` with the machine and workload metadata in the [measurement protocol](../benchmarks/cad-v0.6.0.md#measurement-protocol). Keep unrun checks open and record any decision to make them nonblocking.
