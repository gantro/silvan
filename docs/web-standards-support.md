# Silvan HTML and CSS standards support

These tables describe the 0.4 line, including live form state, password protection and automatic grid columns. See the [release notes and platform limits](v0.4.1.md#desktop-support-and-limits).

Jump to [HTML elements](#html-elements), [CSS selectors](#css-selectors), [CSS properties](#css-properties), or [SVG and fonts](#svg-and-fonts).

**Aligned** means the described use matches the web standard within the shared limits. **Partial** identifies a supported feature with a specific difference. **Generic only** means the tag creates a styleable node without its element-specific HTML behavior.

## HTML elements

The [`html!` compiler](../crates/silvan-compiler/src/html.rs) accepts an open set of tag names. Templates have one root, exact-case closing tags or `/>` endings, quoted literal text, and explicit attribute values such as `disabled=""`. Braced Rust expressions bind dynamic values. The table compares native behavior with the [HTML Living Standard](https://html.spec.whatwg.org/multipage/indices.html#elements-3).

Silvan 0.4.1 adds [child-view slots](../examples/README.md#authoring-file-backed-components). Use `child { panel }` in inline markup or `{child:panel}` in a file. Both insert a view without adding an element. Plain braces in child position still bind text.

Whole-attribute Rust [boolean bindings](input.md#boolean-bindings-and-live-state) set presence for `disabled`, `readonly`, `checked` and `selected`. Literal and bound strings such as `"false"` remain present. Other attributes, including ARIA states, retain string values.

Silvan sources include [input controls](../crates/silvan-core/src/input.rs), [layout and painting](../crates/silvan-core/src/layout.rs) and [roles exposed by the accessibility feature](../crates/silvan-core/src/input/accessibility.rs).

| Element or input type | Status | Behavior and differences |
| --- | --- | --- |
| [`<div>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-div-element) | Aligned | Groups children in a generic block box. Supports class, ID and styling. |
| [`<span>`, `<b>`, `<strong>`](https://html.spec.whatwg.org/multipage/text-level-semantics.html) | Partial | Adjacent text and inline spans share a shaped paragraph. Bold text needs explicit styling. Strong importance has no dedicated accessibility role. |
| [`<p>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-p-element) | Partial | Exposes a paragraph role. A paragraph wraps inline content using Unicode line breaks and bidirectional runs. Set paragraph margins in CSS. |
| [`<h1>`, `<h2>`, `<h3>`](https://html.spec.whatwg.org/multipage/sections.html#the-h1,-h2,-h3,-h4,-h5,-and-h6-elements) | Partial | Each exposes a heading role. AccessKit uses zero-based levels, so `h1` exports 0 and Windows reports level 1. Set size, weight and margins in CSS. |
| `<h4>`, `<h5>`, `<h6>` | Partial | These headings also expose their numeric level. Use CSS for their appearance. |
| [`<main>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-main-element) | Aligned | Exposes the main landmark role and groups its children. |
| [`<article>`, `<aside>`, `<section>`, `<header>`, `<footer>`, `<nav>`](https://html.spec.whatwg.org/multipage/sections.html) | Generic only | Group children and match type selectors. Accessibility uses a generic container even where HTML supplies an article or landmark role. |
| [`<ol>`, `<ul>`, `<li>`, `<hr>`](https://html.spec.whatwg.org/multipage/grouping-content.html) | Generic only | Lists have no automatic markers, numbering or list roles. A thematic break needs CSS to draw the rule and has no separator role. |
| [`<form>`](https://html.spec.whatwg.org/multipage/forms.html#the-form-element) | Partial | Groups named radios by their nearest enclosing form. Explicit form owners, submission, reset and constraint validation are unavailable. |
| [`<label>`](https://html.spec.whatwg.org/multipage/forms.html#the-label-element) | Partial | A for/id pair or wrapping label names and activates a control. The first matching external label supplies its accessible name. |
| [`<button>`, `<input type="button">`](https://html.spec.whatwg.org/multipage/form-elements.html#the-button-element) | Partial | Pointer, Enter and Space activate the button. Input buttons display value. Buttons support modal commands. Standard submit and reset behavior is unavailable. |
| [`<input type="text">`](https://html.spec.whatwg.org/multipage/input.html) | Partial | This is the default when type is omitted. Supports selection, clipboard, IME, [undo and redo](input.md#undo-and-redo), `readonly` and `maxlength`. Recognized types without a specialized widget also use this editor. For example, number has no numeric validation. [Unknown input types](input.md#boolean-bindings-and-live-state) produce diagnostics. |
| `date`, `datetime-local`, `month`, `week`, `time` inputs | Text fallback | A type alone accepts `2026-02-31` as text. The [opt-in date editor](input.md#opt-in-validated-editors) checks calendar dates and inclusive bounds on commit. No graphical picker. |
| `number` input | Text fallback | A type alone accepts `abc`. The [opt-in numeric editor](input.md#opt-in-validated-editors) checks finite values, bounds and steps, with Up and Down for stepping. |
| `email`, `search`, `tel`, `url` inputs | Text fallback | Single-line editor with ordinary text actions. No format validation or specialized search controls. |
| `color`, `file` inputs | Text fallback | Single-line editor. No color or file picker. Applications can [request file selection](input.md#window-owned-file-selection) separately. |
| `image`, `reset`, `submit` inputs | Text fallback | Single-line editor. No image button, form reset or submission. Use a button with a Rust handler for commands. |
| [`<input type="password">`](https://html.spec.whatwg.org/multipage/input.html#password-state-(type=password)) | Partial | [Password fields](input.md#password-fields) mask committed and composing text, expose protected accessibility semantics and block copy, cut and history. The application retains the value. Browser password management and autofill are outside this control. |
| `<input type="checkbox">`, `<input type="radio">` | Partial | Pointer, Space and AccessKit change live checkedness independently of the declared default. A changed Rust binding updates both. Radios group by nonempty name and enclosing form. Explicit form owners and form reset are unavailable. |
| `<input type="range">` | Partial | Pointer and keyboard adjust value using min, max and `step`. A slider with `step="any"` falls back to a `step` of 1. |
| `<input type="hidden">` | Partial | Creates no visible box or focus stop. Its value has no form-submission path. |
| [`<textarea>`](https://html.spec.whatwg.org/multipage/form-elements.html#the-textarea-element) | Partial | Supports multiline editing, selection, bounded undo and redo, and IME. A value attribute overrides child text, and edits write back to that attribute. HTML uses child text for the default and a separate live value. |
| [`<select>`, `<option>`](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element) | Partial | A popup selects one enabled option by identity and keeps `selected` defaults intact. The stored value comes from the option's value or text. A Silvan `value` binding on the select can set the choice. Disabled optgroups disable their options. Group labels, multiple selection and size-based list boxes are unavailable. |
| [`<dialog>`](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element) | Partial | Supports modal opening, focus trapping, Escape cancellation and focus restoration. The close command closes the current modal. HTML also supports targeted close requests and a dialog return value. |
| [`<img>`](https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element) | Partial | Looks up `src` in the application’s image registry and uses the image’s intrinsic size and aspect ratio. URL fetching, `srcset` selection and `alt` fallback text are unavailable. |
| [`<canvas>`](https://html.spec.whatwg.org/multipage/canvas.html#the-canvas-element) | Partial | The canvas feature scales a retained Rust drawing into the CSS box. Default size is 300 × 150. Silvan accepts positive fractional dimensions and replaces zero with the default. HTML uses nonnegative integers and a drawing context. |
| `<table>`, `<thead>`, `<tbody>`, `<tfoot>`, `<tr>`, `<th>`, `<td>` | Partial | Expose table, row-group, row, column/row-header and cell roles. The virtual table uses an interactive grid role, fixed-height rows, explicit tracks, logical indices and a single keyboard focus stop. |
| `<menu popover>` | Partial | A button can open an anchored menu. Arrow keys navigate enabled menu items and Escape restores focus to the trigger. |
| Other tag names | Generic only | Names that fit the template grammar can be styled and receive events. An `<a>` has no link navigation. Use a registered `<img src>` for an SVG parsed by `svg!` or `svg_file!`. |

### Fallbacks and accessibility

**Text fallback** preserves the declared input type and uses the same editor as `text`. [Validate drafts in application code](input.md#validating-text-drafts) before changing the model. With accessibility enabled, these are the AccessKit roles and actions for ordinary enabled elements without scrollable overflow.

| Element | Role | Actions |
| --- | --- | --- |
| Every editable text fallback above | `TextInput` | `Focus`, `ScrollIntoView`, `SetTextSelection`, `SetValue`, `ReplaceSelectedText`. Read-only fields omit the last two. No increment, decrement or picker actions. |
| `ValidatedInput::number` | `SpinButton` | Text actions plus `Increment` and `Decrement` when editable. Exposes draft text, committed numeric value, bounds, step and any commit error. |
| `ValidatedInput::date` | `DateInput` | Text actions, draft text and any commit error. No picker actions. |
| [Controller-backed tree](collections.md#keyed-trees) | `Tree`, nested `TreeItem` | Label, level, sibling position and set size, selection, branch expansion, `Focus`, `ScrollIntoView`, `Click` and the applicable `Expand` or `Collapse` action. |
| `div` with `role="tree"` or `role="treeitem"` | `GenericContainer` | Adding `tabindex` enables `Focus` and `ScrollIntoView`. No built-in tree navigation, expansion or selection. |
| Labelled, focusable `canvas` | `Canvas` | `Focus` and `ScrollIntoView`. Drawing commands create no accessible children or per-shape actions. |

## CSS selectors

The [selector compiler](../crates/silvan-compiler/src/css.rs) accepts the forms below. The [runtime matcher](../crates/silvan-core/src/cascade.rs) evaluates them against the retained element tree. Comparisons follow [W3C Selectors](https://www.w3.org/TR/selectors-4/) and [HTML’s matching rules](https://html.spec.whatwg.org/multipage/semantics-other.html#matching-html-elements-using-selectors-and-css).

| Selector and example | Status | Matching behavior and differences |
| --- | --- | --- |
| Universal `*` | Aligned | Matches every element, including the root. Text and internal template fragments are excluded. |
| Type `button` | Partial | Compares exact tag spelling. For example, BUTTON does not match `<button>`. HTML element names match ASCII case-insensitively on the web. |
| Class `.note` | Aligned | Matches one case-sensitive token in the space-separated class attribute. |
| ID `#save` | Aligned | Matches the complete, case-sensitive id value. |
| Presence `[disabled]` | Partial | An empty value counts as present. Names for `type`, `disabled`, `readonly`, `checked`, `selected` and `maxlength` match without regard to ASCII case. Other names use exact spelling. |
| Equality `[type="text"]` | Partial | The same name rules apply. Input type values match without regard to ASCII case. Other values compare exactly. The i and s comparison flags are unsupported. |
| Compound `button.save` | Aligned | Requires every component to match the same element. The components contribute their standard specificity. |
| List `h1, h2` | Aligned | Either selector can match. Each matching selector contributes its own specificity. |
| Descendant `main p` | Aligned | Matches a p at any depth under main. Child, conditional and keyed fragments are transparent. |
| Child `main > p` | Aligned | Matches a p whose nearest element parent is main. |
| Adjacent sibling `h2 + p` | Aligned | Matches the next element sibling across structural fragments and intervening text. |
| [`:hover`, `:active`](https://html.spec.whatwg.org/multipage/semantics-other.html#pseudo-classes) | Partial | Hover follows the mouse, including over disabled controls. A primary press or a held Space on an eligible button activates it. Touch contact can activate without hovering. Both states include ancestors through the nearest open top-layer panel and also match a label’s associated control. Silvan tracks one target per state. |
| [`:focus`, `:focus-visible`](https://www.w3.org/TR/selectors-4/#the-focus-visible-pseudo) | Aligned | Focus stays on the focused element after a click. Focus-visible indicates keyboard navigation, text and date entry, and automatic modal focus. A shortcut chord alone does not switch to keyboard navigation. |
| `:disabled` | Partial | Applies to supported controls, fieldsets and option groups. Includes disabled fieldset ancestry except the first legend subtree and options under a disabled optgroup. Use `[disabled]` for literal attribute presence. |
| `:checked` | Partial | Matches checked checkboxes and radios and the current single-select option. `[checked]` and `[selected]` still match the declared defaults after interaction. |
| [`:root` and `:focus-within`](https://www.w3.org/TR/selectors-4/) | Aligned | Template fragments are transparent. Focus-within includes the focused element and its ancestors up to and including the nearest open modal or popover, or the root when neither is present. |
| [`::placeholder` and `::selection`](https://www.w3.org/TR/css-pseudo-4/) | Partial | Editor placeholder color and selection foreground and solid background colors only. |

Silvan rejects general sibling selectors (`~`), namespaces, attribute operators beyond `=` and pseudo-classes or pseudo-elements outside the table above.

## CSS properties

The [property registry](../crates/silvan-schema/src/css.rs) defines 217 named properties, including shorthands, and accepts custom properties. Rows group properties with the same value rules. [Layout](../crates/silvan-core/src/box_style.rs), [text shaping](../crates/silvan-core/src/paragraph.rs) and [transitions](../crates/silvan-core/src/transition.rs) determine how those values appear. Linked property names lead to their W3C specifications.

### Shared value rules

- [Lengths](https://www.w3.org/TR/css-values-4/#lengths) accept `px`, `em`, `rem`, `ch`, `lh`, `vw`, `vh`, percentages where allowed, and unitless zero. Only grid tracks accept `fr`.
- Lengths and percentages can use `calc()` sums, differences, unitless scaling and division, and nested `min()`, `max()` and `clamp()` with compatible units. Put spaces around binary `+` and `-`.
- [CSS-wide keywords](https://www.w3.org/TR/css-cascade-5/#defaulting-keywords) include `inherit`, `initial` and `unset`. Silvan rejects `revert` and `revert-layer` on ordinary properties. An unsupported declaration generally fails stylesheet compilation.

### Property reference

| Property or shorthand | Status | Accepted values and differences |
| --- | --- | --- |
| [`display`](https://www.w3.org/TR/css-display-3/#the-display-properties) | Partial | Block, inline text flow, inline-block, inline-flex, flex, grid and none. Text groups and atomic inline boxes share baseline-aligned rows. Explicit initial, unset and invalid winning substitutions resolve to inline. Inline edges advance text and relative offsets move the affected [fragments](css-support.md#text-and-sizing-limits). Contents, list-item and table formatting are unavailable. |
| [`box-sizing`](https://www.w3.org/TR/css-sizing-3/#box-sizing) | Aligned | `content-box` excludes padding and borders from the specified size. `border-box` includes them. The optional control stylesheet sets `border-box` for all elements. |
| [`width`, `height`, `min-width`, `min-height`](https://www.w3.org/TR/css-sizing-3/#sizing-values) | Partial | Accept auto or a nonnegative length or percentage. Preferred and minimum sizes also accept min-content, max-content and fit-content. See the [intrinsic measurement limits](css-support.md#text-and-sizing-limits). |
| `max-width`, `max-height` | Partial | Accept `none` or a nonnegative length or percentage. Intrinsic keywords follow the same measurement rules as minimum sizes. |
| [`margin`, `margin-top`, `margin-right`, `margin-bottom`, `margin-left`](https://www.w3.org/TR/css-box-3/#margins) | Partial | Accept `auto`, signed lengths and percentages. The shorthand takes one to four physical sides in CSS order. The shared unit and function limits apply. |
| [`padding`, `padding-top`, `padding-right`, `padding-bottom`, `padding-left`](https://www.w3.org/TR/css-box-3/#paddings) | Partial | Accept nonnegative lengths and percentages. The shorthand expands one to four physical sides in CSS order. Editor text and labels use the content box. Horizontal padding advances ordinary inline text. |
| [`position`](https://www.w3.org/TR/css-position-3/#position-property) | Partial | Supports static, relative, absolute, fixed and sticky. Transforms contain fixed descendants. Sticky boxes clamp against their scrollport and containing block. |
| [`inset`, `top`, `right`, `bottom`, `left`](https://www.w3.org/TR/css-position-3/#inset-properties) | Partial | Accept `auto`, signed lengths and percentages. inset expands one to four values in `top/right/bottom/left` order. Applies within Silvan’s positioning modes. |
| [`gap`, `row-gap`, `column-gap`](https://www.w3.org/TR/css-align-3/#gaps) | Partial | Accept nonnegative lengths and percentages. One gap value sets both axes. Two set row gap then column gap. Normal produces zero gap in flex and grid. |
| [`flex-direction`](https://www.w3.org/TR/css-flexbox-1/#flex-direction-property) | Aligned | Accepts row, `row-reverse`, column and `column-reverse` in Silvan’s horizontal writing mode. |
| [`flex-wrap`](https://www.w3.org/TR/css-flexbox-1/#flex-wrap-property) | Aligned | Accepts `nowrap`, wrap and `wrap-reverse`. |
| [`flex-grow`, `flex-shrink`](https://www.w3.org/TR/css-flexbox-1/#flex-components) | Aligned | Accept nonnegative numbers. The defaults are 0 for growth and 1 for shrinkage. |
| [`flex-basis`](https://www.w3.org/TR/css-flexbox-1/#flex-basis-property) | Partial | Accepts auto, nonnegative lengths or percentages, min-content, max-content and fit-content. The `content` keyword measures the content even with a specified main size. |
| [`flex`](https://www.w3.org/TR/css-flexbox-1/#flex-property) | Partial | Accepts `none`, `auto`, a grow factor, grow/shrink, grow/basis and grow/shrink/basis. A length or percentage basis alone sets grow and shrink to 1. A numeric grow factor with omitted basis expands to a zero length. Explicit `0%` retains its percentage behavior in an indefinite main axis. Basis keywords share the longhand limits. |
| [`align-items`, `align-self`](https://www.w3.org/TR/css-align-3/#self-alignment) | Partial | Accept normal, start, end, `flex-start`, `flex-end`, center, stretch and baseline. `align-self` also takes `auto`. |
| [`justify-content`](https://www.w3.org/TR/css-align-3/#content-distribution) | Partial | Accepts start, end, `flex-start`, `flex-end`, center, `space-between`, `space-around` and `space-evenly`. Normal follows the layout model. Stretch expands auto tracks in grid and acts like flex-start in flex. Left/right and safe/unsafe modifiers are unavailable. |
| [`grid-template-columns`, `grid-template-rows`](https://www.w3.org/TR/css-grid-2/#explicit-tracks) | Partial | Explicit tracks accept nonnegative lengths, percentages, `fr` units, auto, min-content and max-content. Both axes support fixed-count `repeat()` and `minmax()`. Columns also accept [one automatic repeat](css-support.md#automatic-grid-columns) with a positive length minimum and positive `fr` maximum. Explicit `none` clears the template. Named lines and subgrid are unsupported. |
| [`grid-auto-columns`, `grid-auto-rows`, `grid-auto-flow`](https://www.w3.org/TR/css-grid-2/#implicit-grids) | Partial | Cycle implicit sizing patterns up to 1,024 entries. Row and column flow, without dense packing or repeat functions in the implicit sizing list. |
| [`place-items`, `place-self`, `place-content`](https://www.w3.org/TR/css-align-3/) | Partial | One or two supported alignment values. Content baseline defaults the second axis to start. Cross-track content baseline groups are unavailable. |
| [`scrollbar-gutter`](https://www.w3.org/TR/css-overflow-3/#scrollbar-gutter-property), [`overscroll-behavior` and X/Y longhands](https://www.w3.org/TR/css-overscroll-1/) | Partial | Auto, stable and stable both-edges on horizontal-writing scrollports. Classic bars reserve space. Auto chains residual input, contain and none suppress it per axis. No local bounce or browser navigation. |
| [`overflow`, `overflow-x`, `overflow-y`](https://www.w3.org/TR/css-overflow-3/#overflow-properties) | Partial | Accept visible, hidden, clip, auto and scroll, with standard cross-axis computed values. Hidden permits focus and programmatic scrolling. Clip prohibits scrolling. Classic gutters follow auto overflow or explicit scroll. Overlay indicators use Silvan artwork and Linux uses a fixed logical width. [Scrolling and focus](css-support.md#scrolling-and-focus) |
| [`scroll-padding`](https://www.w3.org/TR/css-scroll-snap-1/#scroll-padding) and side, inline and block forms | Partial | Auto (zero clearance), nonnegative lengths and percentages of the relevant scrollport dimension. Controls focus, caret and accessibility reveal. |
| [`scroll-margin`](https://www.w3.org/TR/css-scroll-snap-1/#scroll-margin) and side, inline and block forms | Partial | Signed lengths expand or contract the target for reveal. Both families support horizontal logical mapping. Scroll snapping is unavailable. |
| [`z-index`](https://www.w3.org/TR/CSS2/visuren.html#z-index) | Partial | Accepts `auto` and integers. Integer token syntax is required even after variable substitution. Positioned boxes and flex/grid items with integer levels establish stacking contexts. Transforms and opacity groups also isolate descendants. Painting and inverse hit testing use the same order. |
| [`color`, `background-color`](https://www.w3.org/TR/css-color-4/#color-syntax) | Partial | Accept named colors, transparent, hex, legacy and modern RGB/HSL functions and `currentColor`. Output uses 8-bit sRGB. Wide-gamut and relative colors, missing components and general color math remain unsupported. |
| `grid-area`, `grid-row`, `grid-column` and start/end longhands, `justify-items`, `justify-self` | Partial | Numeric lines in either direction, positive spans, auto placement and common grid-axis alignment. Explicit tracks and line indices are bounded. |
| [`background`](https://www.w3.org/TR/css-backgrounds-3/#background) | Partial | Sets an ordered image list and a final-layer fallback color, position/size, repeat and boxes. Resets omitted longhands. `background-image` accepts none, a registered URL or a linear gradient. CSS gradient stops use premultiplied sRGB interpolation. Fixed/local attachment is unavailable. |
| [`background-size`, `background-position`, `background-repeat`, `background-origin`, `background-clip`](https://www.w3.org/TR/css-backgrounds-3/) | Partial | Natural size, explicit dimensions, cover/contain, axis keywords, percentages and edge offsets, repeat/no-repeat/space/round, and border/padding/content boxes. Comma-separated lists cycle to the image count. Inner clip radii account for each adjacent inset. [Values and defaults](css-support.md#supported-features) |
| [`border-width`, `border-style`, `border-color`](https://www.w3.org/TR/css-backgrounds-3/#borders) | Partial | Each accepts one to four values. Physical side shorthands and width/style/color longhands override individual sides. Width accepts nonnegative lengths and thin/medium/thick. Style accepts none, hidden, solid, dotted and dashed. Color accepts the supported palette and currentColor. |
| [`border`](https://www.w3.org/TR/css-backgrounds-3/#border-shorthands) | Partial | Combines a width, style and color in any order. Omitted components default to `3px`, `none` and the text color. Explicit `currentColor` resolves to the same used color as the longhand. |
| [`opacity`](https://www.w3.org/TR/css-color-4/#transparency) | Aligned | Accepts a number or percentage, clamps it to the range 0–1 and composites the element and its descendants as a group. |
| [`font-size`](https://www.w3.org/TR/css-fonts-4/#font-size-prop) | Partial | Accepts nonnegative lengths and percentages. Relative sizes resolve against the parent font where appropriate. Absolute size keywords xx-small through xxx-large and relative smaller/larger are supported. |
| [`font-weight`](https://www.w3.org/TR/css-fonts-4/#font-weight-prop) | Partial | Accepts normal, bold, bolder, lighter and numbers from 1 to 1000. Text shaping sets the supplied font’s weight axis. The font registry matches family, style and weight and supports explicit grapheme fallback. |
| [`line-height`](https://www.w3.org/TR/css-inline-3/#line-height-property) | Partial | Accepts normal, a nonnegative multiplier, length or percentage. normal uses 1.2 times the font size. Inline spans share line boxes and baselines. |
| [`text-align`](https://www.w3.org/TR/css-text-3/#text-align-property) | Partial | Accepts left, right, center, start and end. Start and end follow paragraph direction. Justification is unavailable. |
| [`white-space`](https://www.w3.org/TR/css-text-3/#white-space-property) | Partial | Accepts normal, nowrap, pre, pre-wrap and pre-line. Normal collapses whitespace across inline boundaries and uses Unicode line breaks. Nested inline spans can suppress or restore soft wrapping. |
| [`transition`](https://www.w3.org/TR/css-transitions-1/#transition-shorthand-property) | Partial | Accepts comma-separated transitions on opacity, color, background-color, border-color and 2D transform. Shorthand and all four longhands support list matching, signed delays, easing keywords, cubic Bézier curves and shortened reversals. The animations feature supplies the clock. Removing a rendered subtree with `display:none` cancels its tracks. Supported CSS colors interpolate in premultiplied sRGB. |
| `font-family`, `font-style` | Partial | Family lists select registered faces and common generic families. Style accepts normal, italic or oblique. Optional system discovery follows explicit faces. |
| `border-radius`, `box-shadow` | Partial | Four independently sized circular or elliptical corners, including percentages and individual corner longhands. Ordered inset and outer shadows accept signed lengths and spread, nonnegative blur and color before or after the lengths. |
| [`transform`](https://www.w3.org/TR/css-transforms-1/#transform-rendering) | Partial | Ordered 2D translations, scales, rotations, skews and matrices. Two-dimensional transform-origin uses the border box. Transformed boxes establish containing blocks for absolute and fixed descendants. Scroll ranges include transformed bounds and retain the original extent. Non-replaced inline boxes ignore transforms. |
| [`text-overflow`](https://www.w3.org/TR/css-overflow-3/#text-overflow) | Partial | Clip or mark each overflowing line at the inline end, including an unbreakable word on a wrapped line. Elision keeps the full layout and selection stops. Scrolling horizontally away from the origin exposes clipped text. |
| `text-shadow` | Partial | Inherited, ordered and optionally blurred glyph shadows in Raster and Slug. Decoration strokes have no shadow. |
| `caret-color`, `user-select` | Partial | Inherited caret color, currentColor and auto. Mouse selection supports auto, none, text and atomic all. Touch retains scrolling. |
| `outline`, `outline-width/style/color`, `outline-offset` | Partial | Layout-neutral outline around the border box. Signed offsets, width keywords, currentColor and auto/none/solid/dashed/dotted styles. |
| `visibility`, `pointer-events`, `cursor` | Partial | Visible/hidden and auto/none inherit and allow descendant overrides. Native cursor keywords include none, text, grab and directional resizing. URL cursors and SVG-specific targeting are unavailable. |
| `font`, `letter-spacing`, `word-spacing`, `overflow-wrap` | Partial | Common style, weight, size/line-height and family shorthand. Signed spacing lengths and normal. Normal, anywhere and break-word wrap at shaped boundaries. |
| `text-decoration` and line, style, thickness and color longhands | Partial | Underline and line-through propagate across inline spans. Solid, double, dotted, dashed and wavy strokes. Thickness takes auto, from-font, lengths and percentages. |
| `aspect-ratio`, `flex-flow`, `order`, `align-content` | Partial | Preferred ratios (optionally auto), direction/wrap shorthand, integer visual order and common content-distribution values. |
| [`border-inline`, `border-block`, logical sides, width/style/color and corner radii](https://www.w3.org/TR/css-logical-1/) | Partial | Horizontal writing maps all 28 names through direction and the physical border cascade. |
| [`accent-color`](https://www.w3.org/TR/css-ui-4/#widget-accent) and [`color-scheme`](https://www.w3.org/TR/css-color-adjust-1/) | Partial | Inherited accent on enabled checks, radios and ranges. Local schemes affect the default control palette. Host preference queries in author CSS remain independent. |
| [`font-variant-numeric`](https://www.w3.org/TR/css-fonts-4/#font-variant-numeric-prop) and [`tab-size`](https://www.w3.org/TR/css-text-3/#tab-size-property) | Partial | Normal, proportional or tabular digits with font support. Nonnegative lengths or space counts position preserved tabs. |
| `direction` and logical margin, padding, inset and sizing | Partial | Horizontal LTR/RTL. Inline/block start and end, axis-pair shorthands, inline/block sizes and their min/max forms. Physical declarations participate in the same cascade. |
| `object-fit`, `object-position`, `transform-origin` | Partial | Fill, contain, cover, none and scale-down. Object position accepts physical keywords, lengths, percentages and edge offsets. Two-dimensional origins use a border-box position. |
| [`--name`](https://www.w3.org/TR/css-variables-1/#defining-variables) | Partial | Custom properties inherit preserved token streams, including mixed-case identifiers and URLs. Nested fallbacks and cycles resolve before validating the receiving property. Computed-value failure applies unset behavior. Expansion is bounded to 16,384 segments. |

Viewport rules accept inclusive min/max width and height in pixels, nested rules and conditions joined by `and`. `prefers-color-scheme` accepts light or dark. `prefers-reduced-motion` accepts reduce and no-preference and supports its boolean form. [CSS guide](css-support.md)

## SVG and fonts

Prepared SVG requires a positive `viewBox`. Groups, paths, rectangles, circles, ellipses, lines and polygons support solid fills and strokes, fill rules, linear gradients and 2D transforms. The compiler diagnoses unsupported elements and attributes, including masks, filters and SVG text. Register the result with the application and reference its key from an image. See the [vector gallery](../examples/README.md#vector-gallery).

Raster and Slug render the same positioned glyphs. For supported bitmap strikes, font selection and missing glyphs, see [font selection and rendering](features.md#font-selection-and-rendering). The [example assets](../assets/README.md) include Inter, Noto Sans Hebrew and Silvan Color Tile.
