# Silvan HTML and CSS standards support

The HTML and selector review covers the v0.3.0 release candidate. The CSS table includes the subsequent P0 changes. The Word snapshot in this repository describes v0.1.0.

Jump to [HTML elements](#html-elements), [CSS selectors](#css-selectors), or [CSS properties](#css-properties).

**Aligned** means the described use matches the web standard within the shared limits. **Partial** identifies a supported feature with a specific difference. **Generic only** means the tag creates a styleable node without its element-specific HTML behavior.

## HTML elements

The [`html!` compiler](../crates/silvan-compiler/src/html.rs) accepts an open set of tag names. Templates have one root, exact-case closing tags or `/>` endings, quoted literal text, and explicit attribute values such as `disabled=""`. Braced Rust expressions bind dynamic values. The table compares native behavior with the [HTML Living Standard](https://html.spec.whatwg.org/multipage/indices.html#elements-3).

Silvan sources include [input controls](../crates/silvan-core/src/input.rs), [layout and painting](../crates/silvan-core/src/layout.rs) and [roles exposed by the accessibility feature](../crates/silvan-core/src/input/accessibility.rs).

| Element or input type | Status | Behavior and differences |
| --- | --- | --- |
| [`<div>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-div-element) | Aligned | Groups children in a generic block box. Supports class, ID and styling. |
| [`<span>`, `<b>`, `<strong>`](https://html.spec.whatwg.org/multipage/text-level-semantics.html) | Partial | Adjacent text and inline spans share a shaped paragraph. Bold text needs explicit styling. Strong importance has no dedicated accessibility role. |
| [`<p>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-p-element) | Partial | Exposes a paragraph role. A paragraph wraps inline content using Unicode line breaks and bidirectional runs. Set paragraph margins in CSS. |
| [`<h1>`, `<h2>`, `<h3>`](https://html.spec.whatwg.org/multipage/sections.html#the-h1,-h2,-h3,-h4,-h5,-and-h6-elements) | Partial | Each exposes a heading role. The accessibility tree reports the numeric heading level. Set size, weight and margins in CSS. |
| `<h4>`, `<h5>`, `<h6>` | Partial | These headings also expose their numeric level. Use CSS for their appearance. |
| [`<main>`](https://html.spec.whatwg.org/multipage/grouping-content.html#the-main-element) | Aligned | Exposes the main landmark role and groups its children. |
| [`<article>`, `<aside>`, `<section>`, `<header>`, `<footer>`, `<nav>`](https://html.spec.whatwg.org/multipage/sections.html) | Generic only | Group children and match type selectors. Accessibility uses a generic container even where HTML supplies an article or landmark role. |
| [`<ol>`, `<ul>`, `<li>`, `<hr>`](https://html.spec.whatwg.org/multipage/grouping-content.html) | Generic only | Lists have no automatic markers, numbering or list roles. A thematic break needs CSS to draw the rule and has no separator role. |
| [`<form>`](https://html.spec.whatwg.org/multipage/forms.html#the-form-element) | Partial | Groups named radios by their nearest enclosing form. Explicit form owners, submission, reset and constraint validation are unavailable. |
| [`<label>`](https://html.spec.whatwg.org/multipage/forms.html#the-label-element) | Partial | A for/id pair or wrapping label names and activates a control. The first matching external label supplies its accessible name. |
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
| `<table>`, `<thead>`, `<tbody>`, `<tfoot>`, `<tr>`, `<th>`, `<td>` | Partial | Expose table, row-group, row, column/row-header and cell roles. The virtual table uses an interactive grid role, fixed-height rows, explicit tracks, logical indices and a single keyboard focus stop. |
| `<menu popover>` | Partial | A button can open an anchored menu. Arrow keys navigate enabled menu items and Escape restores focus to the trigger. |
| Other tag names | Generic only | Names that fit the template grammar can be styled and receive events. An `<a>` has no link navigation. Use a registered `<img src>` for an SVG parsed by `svg!` or `svg_file!`. |

## CSS selectors

The [selector compiler](../crates/silvan-compiler/src/css.rs) accepts the forms below. The [runtime matcher](../crates/silvan-core/src/cascade.rs) evaluates them against the retained element tree. Comparisons follow [W3C Selectors](https://www.w3.org/TR/selectors-4/) and [HTML’s matching rules](https://html.spec.whatwg.org/multipage/semantics-other.html#matching-html-elements-using-selectors-and-css).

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
| Adjacent sibling `h2 + p` | Aligned | Matches the next element sibling across structural fragments and intervening text. |
| `:hover`, `:active` | Partial | Match the interaction target and its ancestors. Matching uses one stored target for each state. Hovering an external label does not also match its associated control. |
| `:focus` | Aligned | Matches the element that currently holds focus. |
| `:disabled` | Partial | Tests for a disabled attribute on any element. A disabled `fieldset` does not propagate this state to its controls. |
| `:checked` | Partial | Tests for a `checked` attribute on any element. A button with `checked` matches, while a `selected` option with only `selected` does not. |

The general sibling combinator (~), namespace-qualified selectors, attribute operators beyond =, structural or functional pseudo-classes, and pseudo-elements fall outside the supported grammar. An unsupported selector causes stylesheet compilation to fail.

## CSS properties

The [property registry](../crates/silvan-schema/src/css.rs) defines 68 named properties, including shorthands, and accepts custom properties. Rows group properties with the same value rules. [Layout](../crates/silvan-core/src/box_style.rs), [text shaping](../crates/silvan-core/src/paragraph.rs) and [transitions](../crates/silvan-core/src/transition.rs) determine how those values appear. Linked property names lead to their W3C specifications.

Shared limits. [Lengths](https://www.w3.org/TR/css-values-4/#lengths) accept `px`, `em`, `rem`, `vw`, `vh`, percentages where allowed, and unitless zero. Only grid tracks accept `fr`. Width and height accept one percentage plus or minus a pixel length inside `calc()`. Whitespace surrounds the operator. [CSS-wide keywords](https://www.w3.org/TR/css-cascade-5/#defaulting-keywords) include `inherit`, `initial` and `unset`. Silvan rejects `revert` and `revert-layer` on ordinary properties. An unsupported declaration generally fails stylesheet compilation.

| Property or shorthand | Status | Accepted values and differences |
| --- | --- | --- |
| [`display`](https://www.w3.org/TR/css-display-3/#the-display-properties) | Partial | Accepts block, inline text flow, flex, grid and `none`. Silvan groups adjacent inline text into paragraphs. `inline-block`, `contents`, `list-item` and table formatting are unavailable. |
| [`box-sizing`](https://www.w3.org/TR/css-sizing-3/#box-sizing) | Aligned | `content-box` excludes padding and borders from the specified size. `border-box` includes them. The optional control stylesheet sets `border-box` for all elements. |
| [`width`, `height`, `min-width`, `min-height`](https://www.w3.org/TR/css-sizing-3/#sizing-values) | Partial | Accept `auto` or a nonnegative length or percentage. Intrinsic keywords such as `min-content`, `max-content` and `fit-content` are unsupported. |
| `max-width`, `max-height` | Partial | Accept `none` or a nonnegative length or percentage. The same intrinsic sizing keywords are unavailable. |
| [`margin`, `margin-top`, `margin-right`, `margin-bottom`, `margin-left`](https://www.w3.org/TR/css-box-3/#margins) | Partial | Accept `auto`, signed lengths and percentages. The shorthand takes one to four physical sides in CSS order. The shared unit and function limits apply. |
| [`padding`, `padding-top`, `padding-right`, `padding-bottom`, `padding-left`](https://www.w3.org/TR/css-box-3/#paddings) | Partial | Accept nonnegative lengths and percentages. The shorthand expands one to four physical sides in CSS order. The shared unit and function limits apply. |
| [`position`](https://www.w3.org/TR/css-position-3/#position-property) | Partial | Accepts `static`, `relative` and `absolute`. Fixed and `sticky` are unavailable. |
| [`inset`, `top`, `right`, `bottom`, `left`](https://www.w3.org/TR/css-position-3/#inset-properties) | Partial | Accept `auto`, signed lengths and percentages. inset expands one to four values in `top/right/bottom/left` order. Applies within Silvan’s positioning modes. |
| [`gap`, `row-gap`, `column-gap`](https://www.w3.org/TR/css-align-3/#gaps) | Partial | Accept nonnegative lengths and percentages. One gap value sets both axes. Two set row gap then column gap. The standard normal keyword is unsupported. |
| [`flex-direction`](https://www.w3.org/TR/css-flexbox-1/#flex-direction-property) | Aligned | Accepts row, `row-reverse`, column and `column-reverse` in Silvan’s horizontal writing mode. |
| [`flex-wrap`](https://www.w3.org/TR/css-flexbox-1/#flex-wrap-property) | Aligned | Accepts `nowrap`, wrap and `wrap-reverse`. |
| [`flex-grow`, `flex-shrink`](https://www.w3.org/TR/css-flexbox-1/#flex-components) | Aligned | Accept nonnegative numbers. The defaults are 0 for growth and 1 for shrinkage. |
| [`flex-basis`](https://www.w3.org/TR/css-flexbox-1/#flex-basis-property) | Partial | Accepts `auto` and nonnegative lengths or percentages. The content keyword and intrinsic sizing values are unavailable. |
| [`flex`](https://www.w3.org/TR/css-flexbox-1/#flex-property) | Partial | Accepts `none`, `auto`, a grow factor, grow/shrink, grow/basis and grow/shrink/basis. A length or percentage basis alone sets grow and shrink to 1. A numeric grow factor with omitted basis expands to a zero length. Explicit `0%` retains its percentage behavior in an indefinite main axis. Basis keywords share the longhand limits. |
| [`align-items`, `align-self`](https://www.w3.org/TR/css-align-3/#self-alignment) | Partial | Accept start, end, `flex-start`, `flex-end`, center, stretch and baseline. `align-self` also takes `auto`. The baseline fixture aligns padded and unpadded custom leaves. |
| [`justify-content`](https://www.w3.org/TR/css-align-3/#content-distribution) | Partial | Accepts start, end, `flex-start`, `flex-end`, center, `space-between`, `space-around` and `space-evenly`. Explicit normal, stretch, left/right and safe/unsafe modifiers are unavailable. |
| [`grid-template-columns`, `grid-template-rows`](https://www.w3.org/TR/css-grid-2/#explicit-tracks) | Partial | Explicit tracks accept nonnegative lengths, percentages, `fr` units and `auto`. Named lines, `repeat()`, `minmax()`, subgrid and an explicit `none` are unsupported. |
| [`overflow`, `overflow-x`, `overflow-y`](https://www.w3.org/TR/css-overflow-3/#overflow-properties) | Partial | Accept visible, hidden, clip, auto and scroll, with standard cross-axis computed values. Hidden permits focus and programmatic scrolling. Clip prohibits scrolling. Classic gutters follow auto overflow or explicit scroll. Overlay indicators use Silvan artwork and Linux uses a fixed logical width. [Platform details and fixtures](css-support.md#p0-verification-and-migration) |
| [`z-index`](https://www.w3.org/TR/CSS2/visuren.html#z-index) | Partial | Accepts `auto` and integers. Positioned boxes and flex/grid items with integer levels establish stacking contexts. Transforms and opacity groups also isolate descendants. Painting and inverse hit testing use the same order. |
| [`color`, `background-color`](https://www.w3.org/TR/css-color-4/#color-syntax) | Partial | Accept named colors, transparent, hex, legacy and modern RGB/HSL functions and `currentColor`. Output uses 8-bit sRGB. Wide-gamut and relative colors, missing components and general color math remain unsupported. |
| [`background`](https://www.w3.org/TR/css-backgrounds-3/#background) | Partial | Sets one image and a fallback color, position/size, repeat and boxes. Resets omitted longhands. `background-image` accepts none, a registered URL or a linear gradient. CSS gradient stops use premultiplied sRGB interpolation. Multiple layers and fixed/local attachment are unavailable. |
| [`background-size`, `background-position`, `background-repeat`, `background-origin`, `background-clip`](https://www.w3.org/TR/css-backgrounds-3/) | Partial | Natural size, explicit dimensions, cover/contain, axis keywords, percentages and edge offsets, repeat/no-repeat/space/round, and border/padding/content boxes. One layer. Unequally inset rounded clips use circular corners. [Values and defaults](css-support.md#supported-features) |
| [`border-width`, `border-style`, `border-color`](https://www.w3.org/TR/css-backgrounds-3/#borders) | Partial | One value applies to all four sides. Width accepts a nonnegative length. Style accepts solid or `none`. Color accepts the supported palette and `currentColor`. Side-specific values and width keywords are unavailable. |
| [`border`](https://www.w3.org/TR/css-backgrounds-3/#border-shorthands) | Partial | Combines a width, style and color in any order. Omitted components default to `3px`, `none` and the text color. Explicit `currentColor` resolves to the same used color as the longhand. |
| [`opacity`](https://www.w3.org/TR/css-color-4/#transparency) | Aligned | Accepts a number or percentage, clamps it to the range 0–1 and composites the element and its descendants as a group. |
| [`font-size`](https://www.w3.org/TR/css-fonts-4/#font-size-prop) | Partial | Accepts nonnegative lengths and percentages. Relative sizes resolve against the parent font where appropriate. Size keywords such as medium and larger are unavailable. |
| [`font-weight`](https://www.w3.org/TR/css-fonts-4/#font-weight-prop) | Partial | Accepts normal, bold and numbers from 1 to 1000. Text shaping sets the supplied font’s weight axis. The font registry matches family, style and weight and supports explicit grapheme fallback. |
| [`line-height`](https://www.w3.org/TR/css-inline-3/#line-height-property) | Partial | Accepts normal, a nonnegative multiplier, length or percentage. normal uses 1.2 times the font size. Inline spans share line boxes and baselines. |
| [`text-align`](https://www.w3.org/TR/css-text-3/#text-align-property) | Partial | Accepts left, right, center, start and end. Start and end follow paragraph direction. Justification is unavailable. |
| [`white-space`](https://www.w3.org/TR/css-text-3/#white-space-property) | Partial | Accepts normal and `nowrap`. Normal collapses whitespace across inline boundaries and uses Unicode line breaks. Single-line ellipsis requires hidden overflow and nowrap. |
| [`transition`](https://www.w3.org/TR/css-transitions-1/#transition-shorthand-property) | Partial | Accepts comma-separated transitions on opacity, color, background-color, border-color and 2D transform. Each has a duration and optional linear, ease or ease-in-out timing. The animations feature supplies the clock. Supported CSS colors interpolate in premultiplied sRGB. |
| `font-family`, `font-style` | Partial | Family lists select registered faces. Style accepts normal, italic or oblique. Optional system discovery follows explicit faces. |
| `border-radius`, `box-shadow` | Partial | One circular radius and one outer shadow with signed pixel offsets, optional nonnegative pixel blur and trailing color. The outer blur follows a Gaussian reference at the tested scales. [Fixtures and tolerance](css-support.md#p0-verification-and-migration) |
| `transform` | Partial | Ordered 2D translations, scales and rotations about the center of the border box. |
| `text-overflow` | Partial | A single line can clip or show an ellipsis. |
| [`--name`](https://www.w3.org/TR/css-variables-1/#defining-variables) | Partial | Custom properties inherit preserved token streams, including mixed-case identifiers and URLs. Nested fallbacks and cycles resolve before validating the receiving property. Computed-value failure applies unset behavior. Expansion is bounded to 16,384 segments. |

Viewport rules accept inclusive min/max width and height in pixels, nested rules and conditions joined by `and`. `prefers-color-scheme` accepts light or dark. [CSS support and fixtures](css-support.md)

## SVG and font fixtures

Prepared SVG requires a positive viewBox. Groups, paths, rectangles, circles, ellipses, lines and polygons support solid fills and strokes, fill rules, linear gradients and 2D transforms. The compiler diagnoses unsupported elements and attributes, including masks, filters and SVG text. Register the result with the application and reference its key from an image. [SVG preparation](../crates/silvan-vector/src/svg.rs) · [Vector gallery](../examples/vector_gallery/component.rs)

Text uses shared shaped runs for Raster and Slug. Embedded PNG strikes in sbix and CBDT preserve intrinsic color with raster support. The decoder selects a supported strike up to 1024 × 1024 pixels. COLR, SVG glyphs and raw bitmap formats use an available outline or the registry fallback. The bundled fixtures are Inter, Noto Sans Hebrew and Silvan Color Tile. [Provider and fallback contract](../README.md) · [Asset inventory and notices](../assets/README.md) · [Pixel tests](../tests/text_pixels.rs)
