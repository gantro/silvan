# Silvan HTML and CSS standards support

Version 0.1.0, revision [91de5b6](https://github.com/gantro/silvan/tree/91de5b686bbb701fb90bd294321f271efd2e8773). Reviewed 10 December 2026.

Jump to [HTML elements](#html-elements), [CSS selectors](#css-selectors), or [CSS properties](#css-properties).

**Aligned** means the described use matches the web standard within the shared limits. **Partial** identifies a supported feature with a specific difference. **Generic only** means the tag creates a styleable node without its element-specific HTML behavior.

## HTML elements

The [`html!` compiler](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-compiler/src/html.rs) accepts an open set of tag names. Templates have one root, exact-case closing tags or `/>` endings, quoted literal text, and explicit attribute values such as `disabled=""`. Braced Rust expressions bind dynamic values. The table compares native behavior with the [HTML Living Standard](https://html.spec.whatwg.org/multipage/indices.html#elements-3).

Silvan sources include [input controls](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-core/src/input.rs), [layout and painting](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-core/src/layout.rs) and [roles exposed by the accessibility feature](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-core/src/input/accessibility.rs).

| Element or input type | Status | Behavior and differences |
| --- | --- | --- |
| [`<div>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-div-element) | Aligned | Groups children in a generic block box. Supports class, ID and styling. |
| [`<span>`, `<b>`, `<strong>`](https://html.spec.whatwg.org/multipage/text-level-semantics.html) | Generic only | Adjacent text and spans lay out as separate boxes. Bold text needs explicit styling. Strong importance has no dedicated accessibility role. |
| [`<p>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-p-element) | Partial | Exposes a paragraph role. Text wraps within each text leaf. Set paragraph margins in CSS. |
| [`<h1>`, `<h2>`, `<h3>`](https://html.spec.whatwg.org/multipage/sections.html#the-h1,-h2,-h3,-h4,-h5,-and-h6-elements) | Partial | Each exposes a heading role. Silvan omits the heading level from the accessibility tree. Set size, weight and margins in CSS. |
| `<h4>`, `<h5>`, `<h6>` | Generic only | These names compile as containers. They receive neither a heading role nor a heading level. |
| [`<main>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-main-element) | Aligned | Exposes the main landmark role and groups its children. |
| [`<article>`, `<aside>`, `<section>`, `<header>`, `<footer>`, `<nav>`](https://html.spec.whatwg.org/multipage/sections.html) | Generic only | Group children and match type selectors. Accessibility uses a generic container even where HTML supplies an article or landmark role. |
| [`<ol>`, `<ul>`, `<li>`, `<hr>`](https://html.spec.whatwg.org/multipage/grouping-content.html) | Generic only | Lists have no automatic markers, numbering or list roles. A thematic break needs CSS to draw the rule and has no separator role. |
| [`<form>`](https://html.spec.whatwg.org/multipage/forms.html#the-form-element) | Partial | Groups named radios by their nearest enclosing form. Explicit form owners, submission, reset and constraint validation are unavailable. |
| [`<label>`](https://html.spec.whatwg.org/multipage/forms.html#the-label-element) | Partial | A for/id pair or wrapping label names and activates a control. Only the first matching external label supplies its accessible name. |
| [`<button>`, `<input type="button">`](https://html.spec.whatwg.org/multipage/form-elements.html#the-button-element) | Partial | Pointer, Enter and Space activate the button. Input buttons display value. Buttons support modal commands. Standard submit and reset behavior is unavailable. |
| [`<input type="text">`](https://html.spec.whatwg.org/multipage/input.html) | Partial | This is the default when type is omitted. Supports selection, clipboard, IME, `readonly` and `maxlength`. Unhandled types also use this editor. For example, password displays plain text and number has no numeric validation. |
| `<input type="checkbox">`, `<input type="radio">` | Partial | Pointer and Space change `checked` state. Radios use name and enclosing form for mutual exclusion. Interaction rewrites the `checked` attribute. HTML tracks live checkedness separately from its default. |
| `<input type="range">` | Partial | Pointer and keyboard adjust value using min, max and `step`. A slider with `step="any"` falls back to a `step` of 1. |
| `<input type="hidden">` | Partial | Creates no visible box or focus stop. Its value has no form-submission path. |
| [`<textarea>`](https://html.spec.whatwg.org/multipage/form-elements.html#the-textarea-element) | Partial | Supports multiline editing, selection and IME. A value attribute overrides child text, and edits write back to that attribute. HTML uses child text for the default and a separate live value. |
| [`<select>`, `<option>`](https://html.spec.whatwg.org/multipage/form-elements.html#the-select-element) | Partial | A popup selects one enabled option. Its value comes from value or its text. A value attribute on select can choose the option. Multiple selection, size-based list boxes and `optgroup` behavior are unavailable. |
| [`<dialog>`](https://html.spec.whatwg.org/multipage/interactive-elements.html#the-dialog-element) | Partial | Supports modal opening, focus trapping, Escape cancellation and focus restoration. The close command closes the current modal. HTML also supports targeted close requests and a dialog return value. |
| [`<img>`](https://html.spec.whatwg.org/multipage/embedded-content.html#the-img-element) | Partial | Looks up `src` in the application’s image registry and uses the image’s intrinsic size and aspect ratio. URL fetching, `srcset` selection and `alt` fallback text are unavailable. |
| [`<canvas>`](https://html.spec.whatwg.org/multipage/canvas.html#the-canvas-element) | Partial | The canvas feature scales a retained Rust drawing into the CSS box. Default size is 300 × 150. Silvan accepts positive fractional dimensions and replaces zero with the default. HTML uses nonnegative integers and a drawing context. |
| Other tag names | Generic only | Names that fit the template grammar can be styled and receive events. For example, `<a>` has no link navigation and `<table>` has no table layout. Inline `<svg>` is generic here. Use `svg_icon()` to load a single monochrome path at runtime. |

## CSS selectors

The [selector compiler](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-compiler/src/css.rs) accepts the forms below. The [runtime matcher](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-core/src/cascade.rs) evaluates them against the retained element tree. Comparisons follow [W3C Selectors](https://www.w3.org/TR/selectors-4/) and [HTML’s matching rules](https://html.spec.whatwg.org/multipage/semantics-other.html#matching-html-elements-using-selectors-and-css).

| Selector and example | Status | Matching behavior and differences |
| --- | --- | --- |
| Universal `*` | Aligned | Matches every element, including the root. Text and internal template fragments are excluded. |
| Type `button` | Partial | Compares exact tag spelling. For example, BUTTON does not match `<button>`. HTML element names match ASCII case-insensitively on the web. |
| Class `.note` | Aligned | Matches one case-sensitive token in the space-separated class attribute. |
| ID `#save` | Aligned | Matches the complete, case-sensitive id value. |
| Presence `[disabled]` | Partial | An empty value counts as present. Attribute names use exact spelling, so `[DISABLED]` misses a lowercase disabled attribute. |
| Equality `[type="text"]` | Partial | Compares names and values exactly, including HTML enumerated values such as type. The i and s comparison flags are unsupported. |
| Compound `button.save` | Aligned | Requires every component to match the same element. The components contribute their standard specificity. |
| List `h1, h2` | Aligned | Either selector can match. Each matching selector contributes its own specificity. |
| Descendant `main p` | Aligned | Matches a p at any depth under main. Internal conditional and keyed fragments are transparent. |
| Child `main > p` | Aligned | Matches a p whose nearest element parent is main. |
| `:hover`, `:active` | Partial | Match the interaction target and its ancestors. Matching uses one stored target for each state. Hovering an external label does not also match its associated control. |
| `:focus` | Aligned | Matches the element that currently holds focus. |
| `:disabled` | Partial | Tests for a disabled attribute on any element. A disabled `fieldset` does not propagate this state to its controls. |
| `:checked` | Partial | Tests for a `checked` attribute on any element. A button with `checked` matches, while a `selected` option with only `selected` does not. |

Sibling combinators (+ and ~), namespace-qualified selectors, attribute operators beyond =, structural or functional pseudo-classes, and pseudo-elements fall outside the supported grammar. An unsupported selector causes stylesheet compilation to fail.

## CSS properties

The [property registry](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-schema/src/css.rs) accepts 56 named properties plus custom properties. Rows group properties with the same value rules. [Layout](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-core/src/box_style.rs), [text shaping](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-core/src/paragraph.rs) and [transitions](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/crates/silvan-core/src/transition.rs) determine how those values appear. Linked property names lead to their W3C specifications.

Shared limits. [Lengths](https://www.w3.org/TR/css-values-4/#lengths) accept `px`, `em`, `rem`, `vw`, `vh`, percentages where allowed, and unitless zero. Only grid tracks accept `fr`. CSS math functions such as `calc()` are unsupported. [CSS-wide keywords](https://www.w3.org/TR/css-cascade-5/#defaulting-keywords) include `inherit`, `initial` and `unset`. Silvan rejects `revert` and `revert-layer` on ordinary properties. An unsupported declaration generally fails stylesheet compilation.

| Property or shorthand | Status | Accepted values and differences |
| --- | --- | --- |
| [`display`](https://www.w3.org/TR/css-display-3/#the-display-properties) | Partial | Accepts block, flex, grid and `none`. The default box is block. Inline, `inline-block`, `contents`, `list-item` and table formatting are unavailable. |
| [`box-sizing`](https://www.w3.org/TR/css-sizing-3/#box-sizing) | Aligned | `content-box` excludes padding and borders from the specified size. `border-box` includes them. The optional control stylesheet sets `border-box` for all elements. |
| [`width`, `height`, `min-width`, `min-height`](https://www.w3.org/TR/css-sizing-3/#sizing-values) | Partial | Accept `auto` or a nonnegative length or percentage. Intrinsic keywords such as `min-content`, `max-content` and `fit-content` are unsupported. |
| `max-width`, `max-height` | Partial | Accept `none` or a nonnegative length or percentage. The same intrinsic sizing keywords are unavailable. |
| [`margin`, `margin-top`, `margin-right`, `margin-bottom`, `margin-left`](https://www.w3.org/TR/css-box-3/#margins) | Partial | Accept `auto`, signed lengths and percentages. The shorthand takes one to four physical sides in CSS order. The shared unit and function limits apply. |
| [`padding`, `padding-top`, `padding-right`, `padding-bottom`, `padding-left`](https://www.w3.org/TR/css-box-3/#paddings) | Partial | Accept nonnegative lengths and percentages. The shorthand expands one to four physical sides in CSS order. The shared unit and function limits apply. |
| [`position`](https://www.w3.org/TR/css-position-3/#position-property) | Partial | Accepts `relative` and `absolute`. Omission produces `static` positioning, but an explicit `static` declaration is rejected. Fixed and `sticky` are unavailable. |
| [`inset`, `top`, `right`, `bottom`, `left`](https://www.w3.org/TR/css-position-3/#inset-properties) | Partial | Accept `auto`, signed lengths and percentages. inset expands one to four values in `top/right/bottom/left` order. Applies within Silvan’s positioning modes. |
| [`gap`, `row-gap`, `column-gap`](https://www.w3.org/TR/css-align-3/#gaps) | Partial | Accept nonnegative lengths and percentages. One gap value sets both axes. Two set row gap then column gap. The standard normal keyword is unsupported. |
| [`flex-direction`](https://www.w3.org/TR/css-flexbox-1/#flex-direction-property) | Aligned | Accepts row, `row-reverse`, column and `column-reverse` in Silvan’s horizontal writing mode. |
| [`flex-wrap`](https://www.w3.org/TR/css-flexbox-1/#flex-wrap-property) | Aligned | Accepts `nowrap`, wrap and `wrap-reverse`. |
| [`flex-grow`, `flex-shrink`](https://www.w3.org/TR/css-flexbox-1/#flex-components) | Aligned | Accept nonnegative numbers. The defaults are 0 for growth and 1 for shrinkage. |
| [`flex-basis`](https://www.w3.org/TR/css-flexbox-1/#flex-basis-property) | Partial | Accepts `auto` and nonnegative lengths or percentages. The content keyword and intrinsic sizing values are unavailable. |
| [`flex`](https://www.w3.org/TR/css-flexbox-1/#flex-property) | Partial | Accepts `none`, `auto`, a grow factor, grow/shrink, grow/basis and grow/shrink/basis. A basis alone, such as `flex: 12px`, is rejected. A numeric grow factor with omitted basis expands to `0%`. |
| [`align-items`, `align-self`](https://www.w3.org/TR/css-align-3/#self-alignment) | Partial | Accept start, end, `flex-start`, `flex-end`, center and stretch. `align-self` also takes `auto`. Explicit normal, baseline alignment and safe/unsafe modifiers are unavailable. |
| [`justify-content`](https://www.w3.org/TR/css-align-3/#content-distribution) | Partial | Accepts start, end, `flex-start`, `flex-end`, center, `space-between`, `space-around` and `space-evenly`. Explicit normal, stretch, left/right and safe/unsafe modifiers are unavailable. |
| [`grid-template-columns`, `grid-template-rows`](https://www.w3.org/TR/css-grid-2/#explicit-tracks) | Partial | Explicit tracks accept nonnegative lengths, percentages, `fr` units and `auto`. Named lines, `repeat()`, `minmax()`, subgrid and an explicit `none` are unsupported. |
| [`overflow`, `overflow-x`, `overflow-y`](https://www.w3.org/TR/css-overflow-3/#overflow-properties) | Partial | Accept visible, hidden, `auto` and scroll. The shorthand sets horizontal then vertical overflow. Both `auto` and scroll use the same scroll behavior. The clip keyword is unavailable. |
| [`z-index`](https://www.w3.org/TR/CSS2/visuren.html#z-index) | Partial | Accepts `auto` and integers. Silvan sorts siblings by this value even for ordinary `static` boxes. The resulting order can differ from CSS stacking contexts across nested elements. |
| [`color`, `background-color`](https://www.w3.org/TR/css-color-4/#color-syntax) | Partial | Accept named colors, transparent and 3-, 4-, 6- or 8-digit hex. Functional colors such as `rgb()` and `hsl()`, and `currentColor` for these two declarations, are unavailable. |
| [`background`](https://www.w3.org/TR/css-backgrounds-3/#background) | Partial | Sets a single solid background color from the same palette. Images, gradients, layers and the other background shorthand components are unsupported. |
| [`border-width`, `border-style`, `border-color`](https://www.w3.org/TR/css-backgrounds-3/#borders) | Partial | One value applies to all four sides. Width accepts a nonnegative length. Style accepts solid or `none`. Color accepts the supported palette and `currentColor`. Side-specific values and width keywords are unavailable. |
| [`border`](https://www.w3.org/TR/css-backgrounds-3/#border-shorthands) | Partial | Combines a width, style and color in any order. Omitted components default to `3px`, `none` and the text color. The shorthand rejects explicit `currentColor` even though `border-color` accepts it. |
| [`opacity`](https://www.w3.org/TR/css-color-4/#transparency) | Aligned | Accepts a number or percentage, clamps it to the range 0–1 and composites the element and its descendants as a group. |
| [`font-size`](https://www.w3.org/TR/css-fonts-4/#font-size-prop) | Partial | Accepts nonnegative lengths and percentages. Relative sizes resolve against the parent font where appropriate. Size keywords such as medium and larger are unavailable. |
| [`font-weight`](https://www.w3.org/TR/css-fonts-4/#font-weight-prop) | Partial | Accepts normal, bold and numbers from 1 to 1000. Text shaping sets the supplied font’s weight axis. Relative weights and CSS selection among `static` font faces are unavailable. |
| [`line-height`](https://www.w3.org/TR/css-inline-3/#line-height-property) | Partial | Accepts normal, a nonnegative multiplier, length or percentage. normal uses 1.2 times the font size. Line boxes belong to individual text leaves, which limits mixed inline layouts. |
| [`text-align`](https://www.w3.org/TR/css-text-3/#text-align-property) | Partial | Accepts left, right, center, start and end. start maps to left and end to right even for right-to-left text. Justification is unavailable. |
| [`white-space`](https://www.w3.org/TR/css-text-3/#white-space-property) | Partial | Accepts normal and `nowrap`. Each text leaf collapses ASCII whitespace. Normal wraps at those spaces. Preserved whitespace, preformatted modes and broader Unicode line breaking are unavailable. |
| [`transition`](https://www.w3.org/TR/css-transitions-1/#transition-shorthand-property) | Partial | Accepts `none` or opacity followed by a duration in s or `ms` and optional `linear`, `ease` or `ease-in-out`. Animation requires the animations feature, included by canvas. Delays, lists and other properties are unavailable. |
| [`--name`](https://www.w3.org/TR/css-variables-1/#defining-variables) | Partial | Custom properties `inherit` and support `var()` with nested fallbacks and cycle detection. Values use Silvan’s token grammar. Strings, URLs and most functions are rejected, and identifier values are lowercased. |

Viewport conditions belong to `@media`. Silvan accepts inclusive min/max width and height in `px` (also unitless zero), nested rules and conditions joined by and. The [CSS support contract](https://github.com/gantro/silvan/blob/91de5b686bbb701fb90bd294321f271efd2e8773/docs/css-support.md) identifies additional features planned for later versions.
