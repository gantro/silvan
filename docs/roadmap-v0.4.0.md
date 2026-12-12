# Silvan v0.4.0 roadmap

**Proposed on 12 December 2026** after reviewing `main` at `7dac561da21b`. The [v0.3.0 release record](roadmap-v0.3.0.md#release-gates--11-december-2026) covers the starting point. The milestones below describe proposed behavior. The [HTML and CSS comparison](web-standards-support.md) describes current support.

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

The [existing benchmark](../benchmarks/editor/main.rs) edits a short multilingual paragraph. The [textarea cache](../crates/silvan-core/src/input/text_layout.rs) rebuilds every newline-delimited paragraph when the displayed string changes. On the reference CPU, a single edit to 1,000 lines already took more than a 60 Hz frame at p95, before GPU work.

1. **Typing.** Reuse unchanged shaped paragraphs across edits. Update offsets after splits and joins, reflow on width changes and invalidate affected runs when font or shaping inputs change. Release obsolete entries as text is deleted.
2. **Navigation.** Moving one character in the same note took 2.81 ms at p95 with zero shaping. The [visual rebuild](../crates/silvan-core/src/input/paint.rs) still asks for [line layout](../crates/silvan-text/src/paragraph.rs) across the note. Reuse line breaks and caret stops when only selection or caret position changes. Keep scrolling, IME placement and accessibility in sync.

**Proposed targets.** Promote both probes below into the editor benchmark. Shape at most one paragraph per measured edit and bring the 1,000-line edit p95 to **8 ms or less** on the same machine, leaving roughly half a 60 Hz frame for other work. Require zero paragraph reflows on the measured caret moves and verify that navigation time improves. Retain the short-input control.

**Correctness.** Compare with a fresh layout after edits at the start, middle and end, including line breaks, undo, RTL text, emoji, wrapping and IME. Verify hit tests, selection, caret geometry and accessible offsets at 1× and 2×.

### Long note measurement

[Release measurements](../benchmarks/results/v0.4-roadmap-windows-editor.json) used Windows 11, a Ryzen 5 5600X and scale 1×, CPU only. Each timing is the median of three independent process p95s for `InputView::handle`. This excludes presentation, GPU readback and accessibility tree export.

| Hard lines | Paragraphs shaped per edit | Edit p95 | Caret move p95 |
| ---: | ---: | ---: | ---: |
| 1 | 1 | 0.0595 ms | 0.0129 ms |
| 100 | 100 | 1.8303 ms | 0.1613 ms |
| 1,000 | 1,000 | 17.1343 ms | 2.8128 ms |

To repeat, mount a root `<textarea value={text}/>` with `vec!["Field note."; count].join("\n")`, the control stylesheet, bundled Inter Variable, 19 px text, a 372 × 110 CSS px field and a 420 × 320 viewport in Raster mode. Focus at the end.

Run each workload separately. Alternate commit `x` and Backspace for edits, or Left and Right for caret moves. Warm up with two pairs, then time each input in 32 more pairs. Check the resulting length or caret offset and the change in `Counter::ParagraphsShaped` after every input. Take the 61st sorted time of 64. Repeat all three sizes in each fresh process.

## 4. Make Rust bindings and HTML control state agree

**Reproduced.** `<input disabled={false}/>` refused focus and matched `:disabled`. A checkbox with `checked={false}` matched `:checked`. The [macro](../crates/silvan-macros/src/lib.rs) and [document bindings](../crates/silvan-core/src/document.rs) stringify the value. Under [HTML boolean semantics](https://html.spec.whatwg.org/multipage/common-microsyntaxes.html#boolean-attributes), even a literal `disabled="false"` is present.

- Preserve Rust booleans for whole-attribute bindings to `disabled`, `readonly`, `checked` and `selected` in inline and file templates. False removes the attribute. Preserve literal presence and strings such as `aria-disabled="false"` in the [editor menu](../examples/editor_preview/editor.html).
- Separate live checkedness and option selection from declared defaults. Today [activation](../crates/silvan-core/src/input.rs) rewrites attributes. After a user toggle, [`:checked`](https://html.spec.whatwg.org/multipage/semantics-other.html#selector-checked) must follow live state while `[checked]` and `[selected]` continue to reflect markup. Provide live state accessors and a migration example for callers currently reading attributes. Define how later binding updates affect a user-edited control.

**Acceptance.** In [control tests](../tests/input.rs), exercise false → true → false, disabled fieldsets and the first legend, named radio groups and single-select options. Pointer, keyboard and AccessKit must agree on focus, activation, styling and emitted events. Verify one notification per change and unchanged string binding behavior on non-controls.

## 5. Let a grid adapt to its panel

The [gallery](../examples/gallery/gallery.css) switches between four and two columns at a viewport breakpoint. A sidebar can shrink the content area without changing that viewport. Authors currently have to measure the panel themselves to choose a column count.

Support [automatic grid repetition](https://www.w3.org/TR/css-grid-2/#auto-repeat) for a single column repeat with a fixed positive length minimum and flexible maximum, starting with `repeat(auto-fit, minmax(160px, 1fr))` and its `auto-fill` counterpart. Retain the [1,024-track bound](css-support.md#p4-verification-and-remaining-deviations). Keep compiled and runtime CSS validation consistent and diagnose unsupported forms.

**Acceptance.** Resize a gallery panel at fixed viewport width. With 10 px gaps and three cards, 499 CSS px fits two columns and 500 fits three. Remove the third card at 500 px. With `auto-fit` the remaining cards each occupy 245 px. With `auto-fill` each stays 160 px wide. Check [geometry](../tests/css_layout.rs), RTL placement, pointer targets, retained focus and DOM Tab order without recompiling CSS.

## What to preserve

The [paired dashboard runs](../benchmarks/README.md#gpu-synchronization-and-incremental-updates) already show 236,456 instance bytes uploaded over 64 warm frames, down from 2,808,872. Input through synchronous readback measured 3.479 ms on DX12 and 3.343 ms on Vulkan at the median process p95. The [DX12 reference budget](../benchmarks/budgets.json) is 16.7 ms. A 1,000-node editor color change now restyles two nodes with no shaping or layout. Preserve those gains and revisit GPU synchronization if an application workload misses its budget.

Before release, run the existing headless and desktop checks, keep idle submissions at zero and update the support tables only for passing cases. Exercise the changed controls with native IME and screen readers on Windows, Linux and macOS. Record the outstanding [physical Linux and macOS checks](roadmap-v0.3.0.md#native-behavior-and-remaining-blockers) separately from hosted results.
