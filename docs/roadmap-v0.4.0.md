# Silvan v0.4.0 roadmap

**Updated on 12 December 2026.** The [v0.3.0 release record](roadmap-v0.3.0.md#release-gates--11-december-2026) and `7dac561da21b` were the starting point. Revision `519f893` implements milestones 1–5. [Milestone 6](#6-v040-rc1) resolves the release review findings. [Milestone 7](#7-v040-rc2) verifies the candidate on Windows and hosted desktops. The [HTML and CSS comparison](web-standards-support.md) describes current support.

The first two milestones address accidental disclosure and lost work. The third targets the cost of typing and navigating long notes. Milestones 4 and 5 remove workarounds for form bindings and responsive panels.

## Release plan

All P0–P2 items below are accepted. **P0** blocks publication. **P1** covers regression protection and developer experience. **P2** covers compatibility, maintenance and unusual layouts. The checkboxes track work remaining after the review.

| Milestone | Target | Deliverable |
| --- | --- | --- |
| [6](#6-v040-rc1) | `v0.4.0-rc.1` | **Verified.** Control behavior, editing and automatic grid sizing have regression coverage. |
| [7](#7-v040-rc2) | `v0.4.0-rc.2` | **Verified.** Windows workflows, hosted Linux and macOS checks, documentation and clean installation. [Results](rc2-verification.md) |
| [8](#8-v040-final) | `v0.4.0` | Verify the final revision and publish the tested artifacts on GitHub. |

## 1. Mask passwords on screen and in accessibility output

**Implemented on 12 December 2026.** At the reviewed revision, `<input type="password">` displayed plain text and sent the complete value to AccessKit. The [password control](input.md#password-fields) now masks text before shaping, exposes a protected field with masked runs and blocks copy and cut.

The [shared editor](../crates/silvan-text/src/editor.rs) maps each bullet to its source grapheme. The owning application retains the real value. Switching protection starts a fresh editor and carries over only the selection when the value is unchanged. Password edits remain excluded from milestone 2 history.

**Verified on Windows.** [Integration tests](../tests/input/password.rs) cover typing, paste, selection, deletion, IME commit and cancellation with combining marks and emoji. They inspect glyphs, accessible values, names, descendant runs and clipboard requests across focus, remount and type changes. Offscreen rendering matched literal bullets pixel for pixel at 1× and 2×. [Windows UI Automation](../tests/input_uia.ps1) verified the protected role and masked edits alongside an ordinary text field in the [input gallery](../examples/input_gallery/main.rs). Physical IME and screen-reader checks are deferred. Masking provides display privacy only.

## 2. Protect unsaved work in the editor and preview

### Let the application defer a window close

**Implemented on 12 December 2026.** [Per-window close requests](input.md#deferring-a-window-close) let an application accept, cancel or defer a native close using its existing message handler. Closing remains immediate by default. The [editor](../examples/editor_preview/main.rs) opts in and uses the same **Save / Discard / Cancel** dialog for close, Open and file drops.

The [file example](../examples/editor_preview/files.rs) compares text to the saved content for the dirty indicator. It also checks the identity of the revision sent to a picker or worker. A change while saving stops the pending action, even if undo later restores the same text. Discard permits a replacement read without clearing the draft until that read succeeds.

**Verified on Windows.** The [native picker tests](../tests/editor_files_uia.ps1) exercised repeated close requests, Cancel, Discard before Open, canceled Save with focus restoration and a successful save before closing. The preview remained interactive. Both [native smoke orders](../examples/editor_preview/smoke.rs) passed. The example tests cover dropped files, failed I/O, late edits and resuming a deferred action once.

### Make an accidental edit reversible

**Implemented on 12 December 2026.** [Undo and redo](input.md#undo-and-redo) restore text and selection through the ordinary input event path. The [history](../crates/silvan-text/src/editor/history.rs) retains changed ranges under a 1 MiB budget per editor. Consecutive typing forms one edit. Paste, cut and each IME commit are separate units.

**Verified.** [Control tests](../tests/input/history.rs) cover both redo shortcuts, directed selections, caret visibility, signal mirroring, unmount, canceled `beforeinput`, IME preedit and invalidating redo on a new edit. The example tests verify that undoing to the saved content clears **Unsaved** and that loading another file with identical text resets both history directions. See [rc.2 platform coverage](rc2-verification.md#platforms) for the Windows keyboard walkthrough and hosted desktop checks.

## 3. Keep typing and navigation responsive in long notes

**Implemented on 12 December 2026.** The [editor benchmark](../benchmarks/README.md#long-notes) now measures typing and navigation at 1, 100 and 1,000 hard lines alongside the existing two-window workloads. The [textarea cache](../crates/silvan-core/src/input/text_layout/cache.rs) retains shaped paragraphs and wrapped lines on both sides of an edit. It updates byte offsets and row positions after splits and joins, releases removed runs and reflows on width changes. Changing font registrations, font metrics or shaping options invalidates the affected editor.

**Typing.** In the [Windows release comparison](../benchmarks/results/v0.4-m3-windows-editor.json), the 1,000-line edit p95 fell from 17.37 ms to **1.51 ms**, below the 8 ms target. The maximum number of paragraphs shaped and reflowed per edit fell from 1,000 to one.

**Navigation.** The same comparison measured **0.17 ms** per caret move at p95, down from 1.90 ms. Caret moves required zero shapes and zero reflows. The editor keeps caret stops and logical text segments in unscrolled coordinates so selection and scrolling can reuse them. The one-line control varied across runs. The [benchmark notes](../benchmarks/README.md#long-notes) include six additional pairs with alternating launch order.

**Verified.** [Regression tests](../tests/input/long_notes.rs) compare incremental and fresh layouts after edits at the start, middle and end, including line breaks, undo, RTL text, emoji, wrapping and IME. They verify scrolled hit tests, selection, caret geometry and accessible offsets at 1× and 2×. Offscreen pixels matched a fresh layout at both scales.

### Long note measurement

The [original planning measurements](../benchmarks/results/v0.4-roadmap-windows-editor.json) predate milestones 1 and 2. They used Windows 11, a Ryzen 5 5600X and scale 1×, CPU only. Each timing is the median of three independent process p95s for `InputView::handle`. This excludes presentation, GPU readback and accessibility tree export.

| Hard lines | Paragraphs shaped per edit | Edit p95 | Caret move p95 |
| ---: | ---: | ---: | ---: |
| 1 | 1 | 0.0595 ms | 0.0129 ms |
| 100 | 100 | 1.8303 ms | 0.1613 ms |
| 1,000 | 1,000 | 17.1343 ms | 2.8128 ms |

To repeat, mount a root `<textarea value={text}/>` with `vec!["Field note."; count].join("\n")`, the control stylesheet, bundled Inter Variable, 19 px text, a 372 × 110 CSS px field and a 420 × 320 viewport in Raster mode. Focus at the end.

Run each workload separately. Alternate commit `x` and Backspace for edits, or Left and Right for caret moves. Warm up with two pairs, then time each input in 32 more pairs. Check the resulting length or caret offset and the change in `Counter::ParagraphsShaped` after every input. Take the 61st sorted time of 64. Repeat all three sizes in each fresh process.

## 4. Make Rust bindings and HTML control state agree

**Implemented on 12 December 2026.** In [inline and file templates](../crates/silvan-macros/src/lib.rs), a Rust `bool` controls the presence of `disabled`, `readonly`, `checked` and `selected`. False removes the attribute. Under [HTML boolean semantics](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#boolean-attributes), a literal `disabled="false"` is still present. Other bindings, including `aria-disabled` in the [editor menu](../examples/editor_preview/editor.html), retain string values.

The [document](../crates/silvan-core/src/document/controls.rs) keeps live checkedness and option selection separate from declared defaults. [`:checked`](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-checked) follows the live choice while `[checked]` and `[selected]` follow the declarations. The [migration guide](input.md#boolean-bindings-and-live-state) covers live accessors, mirroring edits and when a new binding value takes effect.

**Verified.** [Control tests](../tests/input/controls.rs) exercise false → true → false, unchanged string bindings on non-controls, disabled fieldsets and the first legend, named radio groups, single-select options and keyed updates. They check focus, activation, CSS, painted marks and one `input` and `change` pair per user change across pointer, keyboard and AccessKit actions. [Windows UI Automation](../tests/input_uia.ps1) verified both checkbox transitions, mutually exclusive radios and reopening the popup with the chosen option selected. Linux x86-64 and macOS arm64 passed all-feature cross-checks. [Milestone 7](#7-v040-rc2) records hosted input coverage and the screen-reader deferral.

## 5. Let a grid adapt to its panel

**Implemented on 12 December 2026.** The [gallery](../examples/gallery/gallery.css) uses `repeat(auto-fit, minmax(160px, 1fr))` for its cascade cards. Click **Narrow panel** and **Full width** to change the panel width while the window stays the same size.

[Automatic grid columns](css-support.md#automatic-grid-columns) support a single `auto-fit` or `auto-fill` repeat with a positive length minimum and a positive `fr` maximum. Layout resolves the repeat against the available panel width and caps the explicit grid at 1,024 columns before placement. Inline, file-backed and runtime stylesheets share validation. [Compiler tests](../tests/test_compiled_assets.py) check source locations for unsupported forms.

**Verified.** At a fixed 640 × 160 viewport, [geometry tests](../tests/css_layout.rs) changed the sidebar width by 1 CSS px. With three cards and 10 px gaps, a 499 px panel fit two 244.5 px columns and a 500 px panel fit three 160 px columns. Removing the third card at 500 px gave each remaining card 245 px with `auto-fit` and 160 px with `auto-fill`. [Input tests](../tests/input.rs) verified pointer targets, retained focus and DOM Tab order in LTR and RTL with the same compiled stylesheet. The Windows gallery smoke test presented the initial and scrolled frames. All-feature cross-checks passed for Linux x86-64 and macOS arm64. The [rc.2 workflow](../.github/workflows/ci.yml) runs the CSS gallery under Linux Xvfb and checks the layout suite on both desktops.

**Column limit decision.** Keep the 1,024-column limit for now. In the [paired resize benchmark](../benchmarks/README.md#automatic-grid-column-limits), using Taffy’s native 10,000-column limit made the ordinary gallery slightly faster. At 3,840 px with 1 px minimum tracks, median `auto-fit` time rose from 61.7 to 251.7 µs and `auto-fill` from 50.85 to 134.75 µs. Both dense cases slowed down in every pair. Milestone 6 tracks the fractional sizing issue separately.

## 6. v0.4.0-rc.1

### Stabilize controls and editing

- [x] **P0 · Password privacy.** Both [inline](../crates/silvan-compiler/src/html.rs) and [file-backed](../crates/silvan-compiler/src/html/file.rs) templates recognize mixed-case `type` names and reject conflicting spellings at the second attribute. [Password tests](../tests/input/password.rs) verify literal and bound types, committed and composing glyphs, masked AccessKit values and runs, blocked copy and cut, and empty history.
- [x] **P0 · Undo and length limits.** [Undo and redo](../crates/silvan-core/src/input.rs) restore previous values and directed selections even when a limit has since decreased. [History tests](../tests/input/history.rs) cover `value="abcd" maxlength="3"`, a lowered binding, caret visibility, cancelable `beforeinput` and subsequent typing in both inputs and textareas. New edits still enforce the current limit.
- [x] **P0 · Control casing.** [Template compilers](../crates/silvan-compiler/src/html.rs), [live controls](../crates/silvan-core/src/document/controls.rs) and CSS agree on supported input types and boolean keys regardless of ASCII case. [Control tests](../tests/input/controls.rs) cover focus, styling, pointer, keyboard and AccessKit actions, event counts, case-only rebinding, literal strings and ARIA. Unknown literal types produce located errors and invalid bound types fail on refresh.
- [x] **P1 · Regression coverage.** On `519f893`, eight focused input checks failed and the [fractional track](../tests/css_layout.rs) measured 3.998 px. The [password](../tests/input/password.rs), [history](../tests/input/history.rs), [control](../tests/input/controls.rs) and grid regressions now pass with default and isolated features. [Downstream asset checks](../tests/test_compiled_assets.py) verify source locations for conflicting declarations and invalid spellings. The original standalone reproductions also pass.
- [x] **P1 · CSS parity in CI.** The [workflow](../.github/workflows/ci.yml) runs `cargo test --locked -p silvan --no-default-features --features macros,runtime-html --test css_layout` alongside macros alone. The [parity tests](../tests/css_layout.rs) compare `css!`, `css_file!` and `compile_css` rules and check located diagnostics for rejected forms.
- [x] **P1 · Editor stress tests.** [Wrapped-paste tests](../tests/input/long_notes.rs) compare selection, scrolled pointer hits, undo, redo and repeated edits with a fresh layout and confirm that replaced glyph runs are released. [History tests](../crates/silvan-text/src/editor/history.rs) cover eviction one byte below, at and one byte above 1 MiB. All [long-note budgets](../benchmarks/README.md#long-notes) passed.
- [x] **P2 · Automatic grid sizing.** [The grid limiter](../crates/silvan-core/src/layout/engine.rs) keeps 1,024 explicit columns and limits the count separately from track sizing. [Geometry tests](../tests/css_layout.rs) verify that an occupied `repeat(auto-fit, minmax(1px, 0.0001fr))` and an individual track both measure 1 px at 4,096 px. Empty columns, fixed and calculated gaps, negative lines, RTL, milestone 5 transitions and both release resize profiles passed.

**Acceptance verified on 12 December 2026.** The [benchmark runner](../benchmarks/run.py) identified the local candidate as `519f893864fb+a1bf88790c97395b` (base commit plus source fingerprint). The workspace passed 159 tests. The two manual grid profiles passed separately in release mode. Formatting, all-feature Clippy, Rust 1.95 all-target checks, headless pixels, accessibility, feature isolation and downstream diagnostics passed.

All six [editor file tests](../examples/editor_preview/files.rs) passed, including clearing **Unsaved** on undo to the saved text. Both [Windows DX12 shutdown orders](../examples/editor_preview/smoke.rs) kept the surviving window interactive, recorded two shared texture generations and reported zero idle preview frames. [Windows UI Automation](../tests/input_uia.ps1) verified masked password edits, live checkbox, radio and option states, and modal scope and dismissal.

The [Windows reference run](../benchmarks/results/v0.4-rc1-windows-dx12.json) passed all budgets. For 1,000 lines, edit p95 was 1.3711 ms with at most one paragraph shaped and reflowed. Caret p95 was 0.1622 ms with zero shaping and reflow. The dashboard transferred 236,456 warm instance bytes and recorded 3.0948 ms p95 through readback. The desktop probe observed zero idle submissions.

**Handoff to milestone 7.** Linux x86-64 and macOS arm64 passed all-feature cross-compilation at rc.1. See the [rc.2 platform checks](rc2-verification.md#platforms) for desktop evidence.

## 7. v0.4.0-rc.2

### Verify desktop behavior and distribution

**Scope.** Verify Windows on the desktop and accept passing Linux and macOS desktop CI jobs on the candidate revision. Physical IME and candidate placement across displays, live screen-reader output and other hardware checks are deferred until equipment is available. Keep the [manual procedure](input.md#native-input-and-accessibility-checks) for that separate work.

- [x] **P0 · Native input.** [Native Windows checks](rc2-verification.md#platforms) passed for password presentation, keyboard editing, modal focus, file pickers and both close orders. Injected composition and error-path tests passed. The [Linux](https://github.com/gantro/silvan/actions/runs/49061932367/job/150915308409) and [macOS](https://github.com/gantro/silvan/actions/runs/49061932367/job/150915308704) desktop jobs passed on `5744e540cfb0`. Physical checks remain deferred.
- [x] **P0 · Versioning.** Set all nine packages and eight workspace requirements to `0.4.0-rc.2`. Cargo metadata and all nine lockfile entries agree. The [packager](../tools/package_release.py) checks normalized sibling dependencies and package versions. Repeat for final in milestone 8.
- [x] **P0 · Clean packaging.** [Rust 1.95 verification](rc2-verification.md#distribution-and-documentation) passed for nine normalized archives, their library and documentation tests, the source ZIP, assets, notices, links and locked dependencies. The archive consumer ran on Windows x64 and built for i686. The extracted kit built the counter.
- [x] **P0 · Release documentation.** Updated the [README](../README.md), [release guide](release.md) and [support tables](web-standards-support.md). The [candidate notes](v0.4.0-rc.2.md) cover installation, platform limits and migration for controls, booleans, passwords, history and close requests.
- [x] **P1 · Five-minute start.** Built the [published example](getting-started.md) outside the workspace with Rust 1.95.0 and the extracted kit. [Windows UI Automation](../tests/quickstart_uia.ps1) verified that Add one changed Count 0 to Count 1.
- [x] **P1 · Feature matrix.** Documented all 13 [features](features.md), defaults, dependencies and tradeoffs. All eight [resolver tests](../tests/test_workspace.py) passed, including provider and weak desktop integration checks.
- [x] **P1 · Public API documentation.** Expanded the [facade and prelude](../crates/silvan/src/lib.rs) and [App](../crates/silvan/src/app.rs) docs. Rustdoc passed with warnings denied. The runnable snippets passed with macros alone and all features.
- [x] **P1 · Keyboard walkthrough.** Completed the [Windows walkthrough](rc2-verification.md#keyboard-walkthrough) using keyboard input and UI Automation. Tab order, focus outlines, radio and popup navigation, Escape, confirmation and focus return passed.
- [x] **P1 · Example media.** Added [screenshots and short demonstrations](../examples/README.md) of the editor, adaptive gallery and dashboard with text descriptions and run commands.
- [x] **P2 · Dependency and license automation.** Added [RustSec and license checks](release.md#dependency-review) to CI and exercised [failing fixtures](../tests/test_release.py). Updated the cache and two font dependencies and recorded [remaining maintenance notices](rc2-verification.md#dependency-review).
- [x] **P2 · API stability.** Documented [0.x compatibility expectations](v0.4.0-rc.2.md#compatibility-during-0x), public API boundaries, change announcements and migration guidance.

**Acceptance met on 12 December 2026.** All 11 actions passed for [`5744e540cfb0`](https://github.com/gantro/silvan/commit/5744e540cfb03c0419ca386b79b5e021e7b4a7ec). Fresh projects ran from the source kit and from the nine archives using the documented instructions. The first Linux compile failure was resolved before the passing run. [Platform results](rc2-verification.md#platforms) · [Keyboard walkthrough](rc2-verification.md#keyboard-walkthrough) · [Package and documentation checks](rc2-verification.md#distribution-and-documentation) · [Dependency review](rc2-verification.md#dependency-review)

## 8. v0.4.0 final

### Verify and publish

**GitHub-only distribution.** The [release](https://github.com/gantro/silvan/releases/tag/v0.4.0) provides the [source kit](getting-started.md), nine [crate archives](release.md#archive-only-installation), a reference benchmark report and SHA-256 checksums. Publishing to crates.io is deferred until the name is reserved. It is independent of v0.4.0 acceptance.

- [ ] **P0 · Final revision.** Promote the workspace, sibling dependencies and lockfile to `0.4.0`. Finalize the release notes, installation paths and known limitations. Record the exact commit used to build the distribution.
- [ ] **P0 · Final CI and performance.** Pass the Windows, Linux, macOS and Rust 1.95 packaging jobs on that commit. Include DX12, Vulkan, OpenGL and Metal as covered by the [backend matrix](release.md#native-verification), headless pixels, accessibility, shared surfaces, both editor shutdown orders and zero idle submissions. Run the [reference benchmarks](../benchmarks/README.md) and attach the results for the same revision.
- [ ] **P0 · Distribution.** Rebuild and verify the nine archives and source kit for the final version. Publish on GitHub the release notes, tag, downloadable artifacts and SHA-256 manifest. Download the published files, verify checksums and repeat the standalone consumer test through each advertised installation route.

**Acceptance.** The tag, tested commit, advertised version, archives and checksums agree. Link the successful jobs, native results, benchmark report and installation check in the release record. List any open P1 or P2 follow-ups with their user impact.

## What to preserve

The [paired dashboard runs](../benchmarks/README.md#gpu-synchronization-and-incremental-updates) already show 236,456 instance bytes uploaded over 64 warm frames, down from 2,808,872. Input through synchronous readback measured 3.479 ms on DX12 and 3.343 ms on Vulkan at the median process p95. The [DX12 reference budget](../benchmarks/budgets.json) is 16.7 ms. A 1,000-node editor color change now restyles two nodes with no shaping or layout. Preserve those gains and revisit GPU synchronization if an application workload misses its budget.

Before release, run the existing headless and desktop checks, keep idle submissions at zero and update the support tables only for passing cases. Record [deferred hardware verification](rc2-verification.md#platforms) separately from hosted results when the equipment is available.
