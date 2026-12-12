# Silvan v0.4.0 roadmap

**Proposed on 12 December 2026** after reviewing `main` at `7dac561da21b`. The [v0.3.0 release record](roadmap-v0.3.0.md#release-gates--11-december-2026) covers the starting point. The milestones below record implementation and verification. The [HTML and CSS comparison](web-standards-support.md) describes current support.

The first two milestones address accidental disclosure and lost work. The third targets the cost of typing and navigating long notes. The last two remove workarounds for form bindings and responsive panels.

## 1. Mask passwords on screen and in accessibility output

**Implemented on 12 December 2026.** At the reviewed revision, `<input type="password">` displayed plain text and sent the complete value to AccessKit. The [password control](input.md#password-fields) now masks text before shaping, exposes a protected field with masked runs and blocks copy and cut.

The [shared editor](../crates/silvan-text/src/editor.rs) maps each bullet to its source grapheme. The owning application retains the real value. Switching protection starts a fresh editor and carries over only the selection when the value is unchanged. Password edits remain excluded from milestone 2 history.

**Verified on Windows.** [Integration tests](../tests/input/password.rs) cover typing, paste, selection, deletion, IME commit and cancellation with combining marks and emoji. They inspect glyphs, accessible values, names, descendant runs and clipboard requests across focus, remount and type changes. Offscreen rendering matched literal bullets pixel for pixel at 1× and 2×. [Windows UI Automation](../tests/input_uia.ps1) verified the protected role and masked edits alongside an ordinary text field in the [input gallery](../examples/input_gallery/main.rs). Physical IME and screen-reader checks on other desktops remain open. Masking provides display privacy only.

## 2. Protect unsaved work in the editor and preview

### Let the application defer a window close

**Implemented on 12 December 2026.** [Per-window close requests](input.md#deferring-a-window-close) let an application accept, cancel or defer a native close using its existing message handler. Closing remains immediate by default. The [editor](../examples/editor_preview/main.rs) opts in and uses the same **Save / Discard / Cancel** dialog for close, Open and file drops.

The [file example](../examples/editor_preview/files.rs) compares text to the saved content for the dirty indicator. It also checks the identity of the revision sent to a picker or worker. A change while saving stops the pending action, even if undo later restores the same text. Discard permits a replacement read without clearing the draft until that read succeeds.

**Verified on Windows.** The [native picker tests](../tests/editor_files_uia.ps1) exercised repeated close requests, Cancel, Discard before Open, canceled Save with focus restoration and a successful save before closing. The preview remained interactive. Both [native smoke orders](../examples/editor_preview/smoke.rs) passed. The example tests cover dropped files, failed I/O, late edits and resuming a deferred action once.

### Make an accidental edit reversible

**Implemented on 12 December 2026.** [Undo and redo](input.md#undo-and-redo) restore text and selection through the ordinary input event path. The [history](../crates/silvan-text/src/editor/history.rs) retains changed ranges under a 1 MiB budget per editor. Consecutive typing forms one edit. Paste, cut and each IME commit are separate units.

**Verified.** [Control tests](../tests/input/history.rs) cover both redo shortcuts, directed selections, caret visibility, signal mirroring, unmount, canceled `beforeinput`, IME preedit and invalidating redo on a new edit. The example tests verify that undoing to the saved content clears **Unsaved** and that loading another file with identical text resets both history directions. Native Linux and macOS shortcut and window checks remain open.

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

**Verified.** [Control tests](../tests/input/controls.rs) exercise false → true → false, unchanged string bindings on non-controls, disabled fieldsets and the first legend, named radio groups, single-select options and keyed updates. They check focus, activation, CSS, painted marks and one `input` and `change` pair per user change across pointer, keyboard and AccessKit actions. [Windows UI Automation](../tests/input_uia.ps1) verified both checkbox transitions, mutually exclusive radios and reopening the popup with the chosen option selected. Linux x86-64 and macOS arm64 passed all-feature cross-checks. Native input and screen-reader checks on those platforms remain open.

## 5. Let a grid adapt to its panel

**Implemented on 12 December 2026.** The [gallery](../examples/gallery/gallery.css) uses `repeat(auto-fit, minmax(160px, 1fr))` for its cascade cards. Click **Narrow panel** and **Full width** to change the panel width while the window stays the same size.

[Automatic grid columns](css-support.md#automatic-grid-columns) support a single `auto-fit` or `auto-fill` repeat with a positive length minimum and a positive `fr` maximum. Layout resolves the repeat against the available panel width and caps the explicit grid at 1,024 columns before placement. Inline, file-backed and runtime stylesheets share validation. [Compiler tests](../tests/test_compiled_assets.py) check source locations for unsupported forms.

**Verified.** At a fixed 640 × 160 viewport, [geometry tests](../tests/css_layout.rs) changed the sidebar width by 1 CSS px. With three cards and 10 px gaps, a 499 px panel fit two 244.5 px columns and a 500 px panel fit three 160 px columns. Removing the third card at 500 px gave each remaining card 245 px with `auto-fit` and 160 px with `auto-fill`. [Input tests](../tests/input.rs) verified pointer targets, retained focus and DOM Tab order in LTR and RTL with the same compiled stylesheet. The Windows gallery smoke test presented the initial and scrolled frames. All-feature cross-checks passed for Linux x86-64 and macOS arm64. Native gallery runs on those platforms remain open.

## What to preserve

The [paired dashboard runs](../benchmarks/README.md#gpu-synchronization-and-incremental-updates) already show 236,456 instance bytes uploaded over 64 warm frames, down from 2,808,872. Input through synchronous readback measured 3.479 ms on DX12 and 3.343 ms on Vulkan at the median process p95. The [DX12 reference budget](../benchmarks/budgets.json) is 16.7 ms. A 1,000-node editor color change now restyles two nodes with no shaping or layout. Preserve those gains and revisit GPU synchronization if an application workload misses its budget.

Before release, run the existing headless and desktop checks, keep idle submissions at zero and update the support tables only for passing cases. Exercise the changed controls with native IME and screen readers on Windows, Linux and macOS. Record the outstanding [physical Linux and macOS checks](roadmap-v0.3.0.md#native-behavior-and-remaining-blockers) separately from hosted results.
