# Silvan 0.4.1 baseline for 0.5.0

This is the milestone 0 record for [Silvan](../../crates/silvan/src/lib.rs) at
`97cf1a31cccaca1f94378454a4c304c228d63072`. It freezes the old application boundary so
changes to the facade, canvas and window host can be evaluated independently. Only test
clients, tools and results were added. No published crate or dependency changed.

## Candidate checks

Compare the [reviewed facade](api-0.5.0.json) with a clean build from the
workspace root. The [API guide](../../docs/v0.5.0.md#reviewed-api-changes-from-041)
covers changes relative to the original snapshot. Allow for differences
in Rustdoc formatting when changing toolchains.

```sh
python tools/baseline/api.py --against tools/baseline/api-0.5.0.json
python tools/verify_consumers.py
python tools/baseline/migrations.py --pixels --desktop
python tools/package_release.py
python tools/verify_candidate.py --desktop --output target/candidate.json
```

The consumer check uses a temporary standalone Cargo project. It compiles
the counter, every facade example at its declared minimum features and
the full set together. A separate backend project checks the Winit probe.
The feature test compiles each switch directly and on a dependency of
a minimal client. Run packaging and archive verification sequentially
from a clean commit. The verifier checks the embedded Git revision, all
ten hashes, source files and notices. With a desktop, it runs the counter,
part inspector and Gantt, including a tree test on Windows. Without
`--desktop` it still renders the PNG and needs a graphics adapter.

To test an existing Linux session with both display protocols, pass
`--live` to [the display runner](wayland.py) using the command below.
Also build `viewport` and `gantt` and enable `devtools,hot-reload` on
`editor_preview`. This mode skips nested compositors and reports failure
if any trial fails.

## Migration checks on the 0.5 branch

The frozen sources, hashes, metrics and original API snapshot below describe
0.4.1. To reproduce the original probes, use the milestone 0 checkout at
`06fd0f3`. On this branch the [migration runner](migrations.py) checks the
documented source breaks and their replacements. It also checks all public
inspection types without optional features, a headless registry without canvas,
and the aliases with canvas. The [current consumer](contracts.rs) checks
fallible attachment, empty CSS layers and keyed recovery. A separate
compile-fail consumer checks that a list window cannot be overwritten. The
Gantt migration changes only the temporary copy of the frozen fixture to
handle a fallible leaf and named sort directions.

Run `python tools/baseline/migrations.py --check-only` with each supported
toolchain. Omit `--check-only` for runtime contracts, add `--pixels` for offscreen
readback and `--desktop` for native startup, callback errors, closed addresses
and [hosted keyed recovery](recovery.rs). On Windows the runner sends F6
directly to its own test window after the editor has a selected draft and a
nonzero scroll offset. Other desktop hosts replay the same key from a window
message. `python tests/test_workspace.py` covers the guide handler with defaults,
direct reload and dependency-only reload. See [migration instructions](../../docs/v0.5.0.md).
Use `python tools/baseline/api.py --output target/candidate-api.json` to record
the new 21-profile matrix, including the graphics namespace. Comparing the
new surface directly to the original snapshot intentionally reports differences.

## Optimization

See the [milestone 7 comparison and reproduction instructions](optimization.md) for
the original replay, the pre-optimization build and the candidate. The frozen
results below remain the reference for the proposed targets.

## Accessible controls

Run these checks from the workspace root. The two PowerShell checks need an
unlocked Windows desktop. The calendar uses a temporary consumer project
and the workspace's locked dependencies.

```sh
cargo test --locked -p silvan --no-default-features --features macros,accessibility --test input tree::
cargo test --locked -p silvan --test canvas interaction::
cargo build --locked -p silvan --example viewport
powershell -NoProfile -File tests/tree_uia.ps1 target/debug/examples/viewport.exe
python tools/baseline/calendar.py --windows
```

### Tree and inspector

On 15 December 2026 the [Windows UI Automation check](../../tests/tree_uia.ps1)
found Parts as a tree and Assembly, Base and Cap as tree items. It selected
Base through the selection pattern, collapsed Assembly and verified keyboard
focus on the visible parent. Expansion retained selection. Setting the Base
width to 115 mm through the range pattern updated the drawing's name.
The [input replay](../../tests/canvas/interaction.rs) separately counted one
inspector update for each of row click, Enter, Space and AccessKit Click.
Reactivating the same item produced no extra update.

### Calendar evaluation

**Decision for 0.5.0 — defer the graphical picker.** The [February prototype](calendar.rs)
uses one `ValidatedInput::date` bounded to 5–29 February 2024. The keyboard
test opened at the current value, used arrows for a day or week, stopped at
both bounds and returned focus to the opener. Escape preserved a rejected
`2025-02-29` draft. AccessKit Click committed `2024-02-29` once. The
[Windows probe](calendar_uia.ps1) verified the unavailable fourth day, leap
day activation, updated value and focus return.

The visible month uses seven columns and ordinary buttons. AccessKit reported
zero grid cells and no selected property for the active day. Windows exposed
Invoke and ScrollItem on the leap day. It offered no selection or grid-item
pattern. A reader can request a named date but cannot query its position in
a week or distinguish the selected date from the keyboard cursor through
those patterns. This falls short of an accessible date grid. Existing date
and number fields retain their text fallback and per-field validation.

Carry the popup forward with explicit day-grid semantics, weekday headers,
separate selected and focused states, adjacent-month navigation across year
boundaries, inclusive limits and one confirmation through the existing field
commit path. Repeat the cancellation, focus, IME and reader checks before
exposing a public option. Date ordering remains in the Gantt application.

### Physical screen reader

**Windows Narrator, 15 December 2026.** On the Windows 11 desktop at 150%
scale, we listened to short system audio samples from Narrator
10.0.26100.10075 while operating the running examples. The first pass
announced Assembly at level 2 and Base at level 3. The bridge now converts
one-based tree and heading levels to AccessKit's zero-based values.

| Interaction | Spoken feedback and observed result |
| --- | --- |
| Click Base, then Left after rebuilding | Narrator announced the Parts tree, Base as one of two at level 2 and Assembly as one of one at level 1, expanded. |
| Right, Down, Space | Base was selected. Cap was two of two at level 2 and unselected. The drawing still described Base. Space announced selection and switched the drawing to Cap. |
| Collapse and reopen Assembly | Narrator announced collapsed, then expanded. UI Automation separately confirmed focus on the collapsed parent. |
| Tab to Base width, then Up | Narrator identified the spin button and read 100, then 105. The sample ended during a possible repeat of the number. The exact update count above measures the inspector binding. |
| Open Choose date, Right, Enter | The dialog opened on 28 February. Narrator read 29 February 2024 as a button without grid position or selection. Focus returned to Choose date. The field committed the leap day. |

These checks cover the two examples. They leave other readers and platforms
open. The keyboard and AccessKit tests cover the remaining calendar cases.

#### Steps to repeat and extend

1. Run `cargo run --locked -p silvan --example viewport`. Tab into Parts.
   Check that the reader announces Assembly, its level and expansion state.
   Arrow to Base and press Space. Verify that focus and selection are distinct.
2. Collapse and reopen Assembly. Check focus return and retained selection.
   Tab to the width editor. Change it with Up and check the accessible drawing
   name and the editor's updated value. Listen for duplicate control names or
   announcements from decorative geometry.
3. Run `python tools/baseline/calendar.py --open`. Enter an invalid date,
   open Choose date and navigate by days and weeks. Check which bounds,
   selected state and weekday positions the reader announces. Escape must keep
   the invalid draft. Reopen, choose 29 February and verify focus return.

## Runtime windows

On the 0.5 branch run the two native workloads separately on a visible desktop.

```sh
python tools/baseline/replay.py --desktop
python tools/baseline/runtime.py --output benchmarks/results/v0.5.0-runtime-windows.json
```

The first command replays the frozen client with two preconfigured windows.
The [live driver](runtime.py) builds the editor with default features plus
`devtools` and `hot-reload`. It starts a new process per order. The first
two runs exercise the existing editor and preview, stylesheet edits and
successful shared device recreation. The [runtime runs](../../examples/editor_preview/runtime.rs)
start an editor and an idle peer. After both present, use **File → New draft**
once, then repeat the same command programmatically for 100 cycles in total
per order. In the owner-first run the surviving child opens the next document.

Each cycle compares the settled counts of documents, native windows, rendering
surfaces, accessibility adapters, captures, picker requests and stylesheet
subscriptions. Probes check listener and canvas binding release, pointer
cancellation and messages queued before and after retirement. Counts exclude
the group font registry, registered contour producer and device caches shared
by surviving windows. The [GPU cache budgets](../../crates/silvan-wgpu/src/glyphs.rs)
are 4 MiB for raster pages and 8 MiB for Slug geometry per device. The test
measures live objects. Driver memory usage is outside its scope.

For the idle check, allow 350 ms to settle before opening the first draft.
Present four extra child refreshes, wait 250 ms and check the peer's frame
count again after every retirement. Then edit the shared stylesheet and
verify the surviving editor receives the change. Keep the windows unobscured
and avoid other interaction during the run.

The editor writes to a temporary directory with deterministic picker results.
A final process requests device recreation after presenting once and fails
the texture factory on its second invocation. The [Windows observations](../../benchmarks/results/v0.5.0-runtime-windows.json)
include both close orders and the fatal error path. No physical GPU fault
or system picker interaction is required.

## Repeat the checks on the baseline checkout

Run from the repository root with Python 3.11 or newer and the Rust 1.100.1 toolchain
used for the snapshot. The reference host uses x86-64 Windows MSVC. Use the same
Rustdoc version when comparing rendered signatures. The toolkit's minimum Rust
version is unchanged. Cargo needs the locked dependencies in its cache for offline runs.

```sh
python tools/baseline/api.py
python tools/baseline/migrations.py
python tools/baseline/replay.py
```

These commands need no display. Use `python tools/baseline/migrations.py --pixels`
to render and check the original 640 × 440 PNG on an available GPU backend.
Use `python tools/baseline/replay.py --desktop` to include native window retirement.
All consumer builds use temporary standalone Cargo projects in the Cargo target
directory. They start from the workspace lockfile and Cargo resolves the smaller graph
for each client. Their only toolkit dependency is `silvan`. The offscreen example also
uses `png`. The bundled Inter font and license come from [assets](../../assets/fonts/).
The frozen [source manifest](fixtures/SHA256SUMS) checks all 17 source and asset files
after CRLF normalization. Keep the originals intact as the main examples evolve.

### API and migration checks

[api.py](api.py) generates locked Rustdoc with warnings denied for 20 configurations.
The [snapshot](api-0.4.1.json) holds Cargo feature definitions, signatures with public
fields and trait hooks, inherent methods, constants, variants and prelude aliases.
For each path, follow its `setNN` keys into `availability` to see which profiles expose
that exact shape. These are observed feature combinations, not inferred minimums.
The configurations cover no defaults, the 13 individual features, defaults,
defaults with reload, all features, `headless,canvas`, `desktop,hot-reload` and
`macros,accessibility`. The all-feature inventory has 96 root names, 22 canvas entries
and 24 prelude aliases. Re-exported geometry types retain their Rustdoc declarations.
Third-party module contents, blanket implementations and hidden macro machinery are
outside the comparison. To examine an intentional change without replacing the original,
run `python tools/baseline/api.py --output target/candidate-api.json`.

[migrations.py](migrations.py) checks the original counter and its file-backed
component, Gantt, the exhaustive window handler, the `ui` alias with file templates,
CSS and SVG, and the headless exporter. [contracts.rs](contracts.rs) clicks the
counter and mounts Gantt with task 1 selected. The renamed client also checks
independent state on two mounts. The following failures **must be observed on
0.4.1**. Convert each check to its intended success case as the corresponding fix lands.

| Caller | Expected 0.4.1 outcome |
| --- | --- |
| Exhaustive window handler | Defaults compile. Adding `hot-reload` reports E0004 for `StylesheetReloaded` and `StylesheetError`. |
| Explicit application types under all features | E0432 for `Editor`, `NumericSpacing`, `DomTemplate`, `Rule`, `CssShadow`, `OuterShadow`, `IconLayer` and `EdgeStyle` at the root. |
| `silvan::Result` helper called with `?` in `run_with` | E0277 converting the error to `String`. |
| Headless texture registry | Root import fails with E0432 and the canvas path with E0433. Adding `canvas` permits the latter. |
| Duplicate keys at mount and at flush | Two caught panics. Preflight reports indices 0 and 2. |
| Empty layer list and nonempty custom element | Two caught panics. The corresponding invalid validation attachment returns an error. |
| Listener and row range | An unknown event is accepted. Preventing default returns false from dispatch. A two-row list accepts a writable range of 5..7. |

### Record a comparison

On the matching reference host, select DX12 with `$env:WGPU_BACKEND = 'dx12'` in
PowerShell. Use a new output path for every candidate. The first command runs the
[original suite](../../benchmarks/README.md) with its existing budgets. Omit
`--reference` on another machine.

```sh
python benchmarks/run.py --backend dx12 --reference --offline --output target/reference.json
python tools/baseline/replay.py --desktop --runs 5 --output target/replay.json
```

[traces.rs](traces.rs) uses the public facade with defaults plus `devtools`. Each
[replay](replay.py) starts a new release process per CPU run, then a separate
process per native pair. Each process runs the same inputs in the same order.
The script compares functional results regardless of timing. It fails on missing
samples, changed end states or failed Rust assertions. Startup includes constructing
the workload and its first scene. Prime samples are recorded separately. OS and
driver caches were left in place. A fresh application process does not imply a cold
disk or driver cache.

| CPU workload at 1× | Recorded operations and checks |
| --- | --- |
| Parts, 800 × 600 | Instance a retained 100 × 100 lattice of 8 px rectangles on 10 px centers. Pan to key `(7919 × step + 23) mod 10000` and pick the viewport center through `canvas_point`, inverse camera and a reverse linear path test. Verify the recorded transform, each ID and the sum 323015 including the prime. |
| Table, 420 × 320 | Mount 1,000 keyed rows with one input each, height 32 px and overscan 2. Type Housing, prime with one round trip, scroll 32 rows down and back. Check every offset, eviction, replacement ID and restored text. |
| Gantt, 940 × 556 | Capture the first bar and move 60 half-pixel steps. Check the painted position and unchanged draft until release. The resulting range is June 5–11, 2026. Add 15 tasks, prime once, then repeat eight wheel bursts of −3.5, −36, −72, −5000, 4, 36 and 5000 px. Check clamping, alignment and selection of task 16 at the bottom. |
| Editor, 420 × 320 | Load 1,000 copies of `Field note.` followed by a newline. Prime once, then insert and backspace 32 times. Restore the original 12,000 bytes and caret after every pair. |
| Document lifetime | Mount and unmount a signal-bound draft and its handler in one document arena 101 times including the prime. Check that retired IDs are invalid and never immediately reused. |
| Native windows, 420 × 320 each | Configure two windows before entering the event loop. Change the displayed count on presentation, close after 25 presentations apiece, then check both retired addresses reject sends. Live creation belongs to milestone 5. |

Visual CPU updates include input or signal handling and building the display list.
Picking and document lifetime have no rendering step. The timer excludes state
checks and printing. Work is summed by phase. The allocator counts successful Rust
allocations and reallocations. Retained bytes are the signed change in requested
live heap bytes over the measured operations. Peak extra bytes are the maximum
increase above an individual sample's starting level. Neither includes GPU memory,
allocator overhead or resident process size. Work counters are process-wide, so CPU
and native measurements are isolated. Whole-process durations include setup,
checks, output and teardown. Presentation intervals come from successive successful
host presentations, not physical display scanout. The original suite measures idle
submissions separately.

## Results on 14 December 2026

Clean source exports with a shared Cargo cache reproduced the 142-path inventory,
all expected migration outcomes including the PNG run, and both CPU and native
trace end states. The 17 fixture hashes matched Git revision `97cf1a31ccca`.
Workspace formatting, `python tests/test_workspace.py` (11 tests) and
`python tests/test_release.py` (12 tests) passed.

The [unchanged reference run](../../benchmarks/results/v0.5.0-baseline/windows-dx12.json)
passed all budgets with 199 metrics, 12 editor samples, one producer device and
zero idle submissions over the settled 350 ms interval. It ran on Windows 11 build
26300, Ryzen 5 5600X, RTX 4060, driver 32.0.16.1088, DX12, 60 Hz at 1.5×.
The [trace record](../../benchmarks/results/v0.5.0-baseline/replay.json) contains
the harness hash, per-phase timings and work, native startup and 240 presentation
intervals from five independent pairs. Each window was 630 × 480 physical pixels.
The median time from native startup to first presentation was 535.96 ms across
ten windows. Their individual interval p95s ranged from 16.98 to 17.47 ms.

For each warm phase, take the nearest-rank p95 within each run, then the median
and full range across the five runs. All values below are CPU microseconds.
Correctness is checked separately from the timings.

| Interaction | Samples per run | Median p95 | Range of p95s |
| --- | ---: | ---: | ---: |
| Parts pan | 64 | 13.2 | 10.6–14.4 |
| Parts pick | 64 | 776.4 | 773.2–811.2 |
| Editable table scroll | 64 | 510.7 | 489.4–680.0 |
| Gantt drag | 60 | 396.2 | 372.1–445.1 |
| Gantt wheel | 56 | 2,583.3 | 2,435.6–2,736.5 |
| Editor insert | 32 | 1,253.9 | 1,181.9–2,057.8 |
| Editor backspace | 32 | 1,278.6 | 1,151.3–1,717.2 |
| Document mount | 100 | 1.7 | 1.5–1.8 |
| Document unmount | 100 | 1.4 | 1.3–1.6 |

**Milestone 7 comparison.** The non-canvas interaction selected before timing was
`table.scroll`. Every 64-scroll run made 119,368 allocations and 64 layout passes.
Run p95 varied considerably even at the same work count. Repeat paired measurements
on the same host and inspect the work before attributing a timing change to the code.
The proposed reductions correspond to median p95s of 10.56 µs for pan, 621.12 µs
for pick and 434.095 µs for table scroll. These are comparison targets, separate
from the existing release budgets.

## Desktop coverage and limits

[WSLg, X11 and Cage](../../benchmarks/results/v0.5.0-baseline/wayland.json) and the
[independent labwc run](../../benchmarks/results/v0.5.0-baseline/labwc.json) used
the same x86-64 Linux binaries cross-linked with Clang and LLD for Ubuntu 26.04.1,
dev profile with debug information disabled, on WSLg 1.0.79. Surface probes reported
Mesa 26.0.8 llvmpipe, LLVM 21.1.8 and scale 1. The editor requests 420 × 530 and the
preview 470 × 460 logical pixels. Each cell reports **surface probe / editor closed
first / preview closed first**. Each trial used a new process. A passing editor run
requires the survivor to accept input and present, zero idle preview frames and two
texture generations.

| Display | Vulkan | OpenGL |
| --- | --- | --- |
| WSLg Wayland | Pass / broken pipe / pass | Pass / pass / pass |
| WSLg X11 control | Pass / pass / pass | Pass / pass / pass |
| labwc 0.9.3 headless Wayland | Pass / pass / pass | Pass / pass / pass |
| Cage 0.2.1 headless Wayland | Timeout / timeout / timeout | Pass / timeout / timeout |

The WSLg editor-first trial terminated with OS error 32. The earlier 0.4.1 run
also saw a reset or broken pipe in the other Vulkan order and an intermittent GL
failure. Keep that investigation open. The labwc multi-window control completed
both orders. Cage timed out waiting for an addressed frame with presentation counts
`[3, 2]` and texture generations `[1, 1]`. Its Vulkan surface probe also timed out.
That is a separate observation and does not establish the cause of the disconnect.
The unsupported CSS warning in successful logs is an intentional hot-reload input.

### Repeat the Linux comparison

Use a Debian-family Linux session with both Wayland and X11, Mesa, Cage and labwc.
Run this on the Linux host with the matching Rust toolchain. For cross-built executables
supply the actual revision, host, compiler, profile and executable directory explicitly.
The collector saves failures as evidence. Inspect each trial's `passed` and `log` fields.

```sh
cargo build --locked -p silvan -p silvan-winit --features silvan/hot-reload --example editor_preview --example desktop_probe
python3 tools/baseline/wayland.py --bin-dir target/debug/examples --revision "$(git rev-parse HEAD)" --host "$(uname -smr)" --rustc "$(rustc --version)" --output target/wayland.json
python3 tools/baseline/wayland.py --bin-dir target/debug/examples --revision "$(git rev-parse HEAD)" --host "$(uname -smr)" --rustc "$(rustc --version)" --labwc labwc --output target/labwc.json
```

The headless compositors used wlroots with a single virtual output and pixman.
On this WSL host labwc needed a private mount namespace with a fresh temporary
`/tmp/.X11-unix` directory (mode 1777) for its Xwayland dependency. The shared WSLg
socket directory was left intact. The Silvan client was launched with `DISPLAY`
unset inside both headless compositors.

| System | Available evidence and checks still open for milestone 8 |
| --- | --- |
| Native macOS Metal | No Mac attached. Cross-target builds leave native rendering, both close orders, viewport and Gantt untested. |
| Physical Linux Vulkan and OpenGL | WSL software rendering only. Repeat on native GPU hardware and check both editor orders, viewport and Gantt. |
| Screen readers | The [Windows Narrator run](#physical-screen-reader) covered the tree, numeric stepping and calendar prototype. Check error announcements, sorted Gantt selection, extended canvas navigation and other platforms in milestone 8. |
| Mixed-scale IME | The Windows host has 1680 × 1050 at 96 DPI and 3840 × 2160 at 144 DPI. Only US layout `00000409` was configured. The prior DPI and synthetic IME tests leave live composition, candidate placement, cancellation and commit across displays untested. |
