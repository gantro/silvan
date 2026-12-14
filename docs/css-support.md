# Styling Silvan applications

Silvan 0.4.0 recognizes 217 named CSS properties, including shorthands, plus custom properties. See the [property and selector reference](web-standards-support.md#css-properties) for individual values and limits.

[Supported features](#supported-features) · [Responsive grids](#automatic-grid-columns) · [Scrolling](#scrolling-and-focus) · [Migration](#updating-existing-styles)

`css!` compiles a string literal. `css_file!` compiles a file relative to the invoking Rust source and tracks edits through Cargo. Both emit typed selector and declaration data. The optional `runtime-html` feature exposes the same stylesheet compiler as `compile_css`. Static HTML style attributes compile into shared declaration lists. For signal-bound style attributes, the layout tree caches declarations until the source changes.

## Retained style updates

Each layout tree tracks its own position in a document's history of the last 64 attribute edits. Assigning the same value leaves the history unchanged. On a stable tree, a class, attribute or inline-style change recomputes the affected element and its descendants. This preserves inherited values, custom properties and descendant selector matching. Overlapping changes in a batch share one traversal. A stylesheet containing an adjacent sibling selector widens these updates to the layout parent, across transparent template fragments.

For hover, active, focus, focus-visible and focus-within, Silvan checks the relevant selector compounds on the old and new input paths. A state change that cannot affect a selector needs no cascade work. Text and canvas bindings can still trigger measurement, layout and repaint.

Structural edits, skipped history, stylesheet replacement and changes to global style inputs such as viewport size trigger full reconciliation. The same fallback covers uncertain dependencies including custom elements, selects, `ch` measurements and changes to fixed positioning or containing blocks. No manual invalidation is required.

## Supported features

| Area | Accepted syntax and behavior |
| --- | --- |
| Selectors | Type, universal, class, ID, attribute presence and exact equality, compounds, comma lists, descendant, child and adjacent sibling (`+`) combinators. Adjacency follows element order, skips text and crosses structural template fragments. Supported pseudo-classes are `:hover`, `:active`, `:focus`, `:focus-visible`, `:focus-within`, `:root`, `:disabled` and `:checked`. See [selector behavior](web-standards-support.md#css-selectors). `::placeholder` and `::selection` accept the paint properties listed below. Structural template fragments are transparent. |
| Cascade | Ordered default and author sheets, inline styles, importance, specificity, source order, inherited text properties, `inherit`, `initial`, `unset`. Custom properties preserve token boundaries, spelling and whitespace, including case-sensitive asset keys. Substitution works inside supported functions and shorthands. Nested fallbacks and cycles resolve per element. A winning declaration that becomes invalid after substitution takes its unset behavior. |
| Dimensions | Physical and logical width, height and min/max constraints, `content-box` and `border-box`. Lengths accept px, %, em, rem, ch, lh, vw, vh and unitless zero. Layout-dependent percentages retain their basis across resizes. Use `calc()` for sums, differences, unitless multipliers and unitless divisors, and `min()`, `max()` or `clamp()` for comparisons, including nested expressions. Preferred and min/max sizes and flex basis also accept `min-content`, `max-content` and `fit-content`. `flex-basis:content` measures content independently of the preferred main size. `aspect-ratio` accepts auto, a ratio, or both. |
| Spacing and positioning | Physical and horizontal logical margins, padding, sizes and insets. Cascade order decides competing physical and logical declarations after resolving `direction`. Margin and inset accept auto and negative offsets. Static, relative, absolute, sticky and fixed positioning. Sticky insets refer to the nearest scrollport. Fixed offsets refer to the viewport or nearest transformed ancestor. Row/column gap and one- or two-value `gap` accept `normal` (zero in flex and grid). |
| Box layout | Block, inline text, inline-block, inline-flex, flex, grid and none. Flex supports `flex-flow`, direction, wrapping, growth, shrinkage and basis. Flex and grid use stable `order`, item/self alignment, `align-content` and `justify-content`. Supported normal alignment follows the formatting context. Grid tracks accept lengths, percentages, auto, fr, min-content, max-content, `minmax()` and fixed-count `repeat()`. Columns also support [automatic repetition](#automatic-grid-columns). Explicit track lists also accept `none`. Implicit tracks use `grid-auto-rows`, `grid-auto-columns` and `grid-auto-flow:row` or `column`. Use numeric `grid-area`, `grid-row`, `grid-column` or their start/end longhands. `place-items`, `place-self` and `place-content` set both alignment axes. `justify-items` and `justify-self` align items within their grid areas. |
| Measurement and text | `font` sets style, weight, size, line height and family. Registered families and common generics, relative weights and absolute/relative size keywords participate in shaping. Shared bidirectional runs provide measurement, wrapping, caret stops and painting. `white-space` accepts normal, nowrap, pre, pre-wrap and pre-line. `overflow-wrap` accepts normal, anywhere and break-word. Letter/word spacing accept normal or signed lengths. Numeric spacing and preserved tabs use inherited `font-variant-numeric` and `tab-size`. With non-visible horizontal overflow, `text-overflow: ellipsis` marks each line whose contents overflow after wrapping. Decorations support underline and line-through, color, five styles, and auto, from-font or explicit thickness. |
| Colors | CSS names, transparent, 3/4/6/8-digit hex, comma and space forms of `rgb()`/`rgba()` and `hsl()`/`hsla()`, numeric or percentage alpha, and slash alpha in space syntax. Hue accepts degrees, radians, gradians and turns. `currentColor` on `color` inherits. In backgrounds, gradient stops, borders and shadows it uses the element’s text color. |
| Backgrounds | Comma-separated registered bitmaps, linear gradients or `none` above a fallback color. The first image is frontmost. Other background lists repeat to match the number of images and discard excess entries. Bitmaps default to their natural size, gradients to the positioning area. Initial values are `auto auto` size, `0% 0%` position, `repeat repeat`, `padding-box` origin and `border-box` clip. Size accepts lengths, percentages, `auto`, `contain` and `cover`. Position accepts keywords, lengths, percentages and edge offsets. Repeat accepts axis pairs, `repeat-x`, `repeat-y`, `no-repeat`, `space` and `round`. Origin and clip take border, padding or content boxes. The `background` shorthand resets omitted longhands for each layer. Only the last layer can specify a color, and its clip applies to the color. It accepts the default `scroll` attachment. Its optional size follows position and `/`. A single box sets origin and clip, two boxes set them in that order. A missing asset leaves the color visible. |
| Gradients | `linear-gradient()` accepts an angle, a side or a corner direction and two or more colors. Each stop may have one signed length, percentage or length-percentage expression. Positions can extend beyond the gradient line. CSS gradients interpolate the supported sRGB endpoints in premultiplied, gamma-encoded sRGB. Coincident stops can form a hard edge. The GPU composites the result in linear light. |
| Borders and shadows | Physical and logical side shorthands, axis pairs, width/style/color longhands and physical and logical corner radii. One to four values per axis in `border-radius` with optional `/` for elliptical corners. Border and outline widths accept lengths and thin/medium/thick. Borders accept none, hidden, solid, dashed and dotted. Outline accepts none, auto, solid, dashed and dotted and has a signed length offset. Comma-separated `box-shadow` layers accept two signed offsets, optional nonnegative blur, signed spread, `inset` and a color before or after the lengths. The first shadow is frontmost. `text-shadow` inherits and accepts offsets, optional blur and color. Both default to `currentColor`. Blur uses σ equal to half the CSS blur radius. Shadow and outline leave layout and pointer bounds unchanged. |
| Overflow | `visible`, `hidden`, `clip`, `auto` and `scroll` on either axis. When the other axis is scrollable, `visible` computes to `auto` and `clip` to `hidden`. Hidden permits programmatic and focus scrolling. Clip has no scroll range. Wheel/touch scroll an eligible axis and chain the remaining delta at its limit. Auto shows a scrollbar on overflow. Scroll supplies it even when the content fits. Classic scrollbars reserve a gutter, overlay scrollbars use the content area. `scrollbar-gutter` controls stable reservation. `overscroll-behavior` and its X/Y longhands control chaining. Paint, inverse hit testing, IME and accessibility use the scroll clips. Offsets persist across restyling and clamp when content shrinks. |
| Scroll clearance | `scroll-padding` and `scroll-margin` each support `-top`, `-right`, `-bottom`, `-left`, `-inline`, `-block` and both `-start` and `-end` longhands for each logical axis. Physical shorthands take one to four values in top/right/bottom/left order. Axis pairs take one or two values in start/end order. Padding accepts `auto` and nonnegative lengths or percentages. Margin accepts signed lengths. These non-inherited offsets affect reveal without adding layout space. |
| Transforms | Ordered 2D translate, rotate, scale, skew and six-number matrix functions. Translate percentages use the border box. Angle units include deg, grad, rad and turn. `transform-origin` defaults to center. A transformed box establishes a containing block for absolutely positioned and fixed descendants, including when its matrix is the identity. |
| Visibility and pointing | Inherited `visibility: visible/hidden` preserves layout. Inherited `pointer-events: auto/none` controls pointer targeting. A descendant can override either value. `cursor` accepts desktop keywords including `none` and directional resize cursors. |
| Replaced content | Registered bitmaps, prepared SVG images and retained canvases use `object-fit: fill/contain/cover/none/scale-down` and `object-position`. The default fills the content box, centered. Overflowing content is cropped to the content edge. |
| Media rules | Min/max width/height in px with inclusive bounds, `prefers-color-scheme: light` or `prefers-color-scheme: dark` (one value per condition), `prefers-reduced-motion` with `reduce`, `no-preference` or its boolean form, nested rules and `and` conditions. |

The root, each sticky or fixed box, each modal or anchored top layer, a positioned box or flex/grid item with integer `z-index`, a box with a transform list (including an identity transform), and an opacity group below 1 establish stacking contexts. Each context paints its owner, negative levels, normal flow, positioned auto and zero-level participants, then positive levels. Ties follow tree order, modified by `order` within flex/grid containers. Ordinary wrappers preserve descendant participation in the enclosing context and keep their overflow clips. Hit testing walks this paint order in reverse.

For a prepared SVG, register `App::new().icon("marker", svg_file!("marker.svg"))` and use `<img src="marker" alt="Trail marker"/>` in the template. The viewBox supplies intrinsic dimensions, CSS sizes each instance, and `currentColor` uses the instance's text color. Both gallery images share the prepared geometry. [Vector gallery](../examples/vector_gallery/component.rs)

Inherited `caret-color` accepts a supported color, `currentColor` or `auto`. The latter two use the editor’s text color. `user-select` accepts `auto`, `text`, `none` and `all`. A mouse drag selects shaped text in logical document order. The platform copy shortcut copies the selection. Mutable editors always contain their own selection, including when styled with `none` or `all`. Read-only controls honor the declared mode.

## Automatic grid columns

Use [automatic repetition](https://www.w3.org/TR/css-grid-2/#auto-repeat) when the panel can resize independently of the window. Layout counts the columns that fit in the grid's content box after padding and borders. Changing a sidebar width or adding a card reuses the compiled stylesheet.

```css
.cards {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(160px, 1fr));
    gap: 10px;
}
```

Three cards need 500 CSS px for one row, including two 10 px gaps. At 499 px the third wraps. With only two cards at 500 px, choose the behavior you want.

- `auto-fit` collapses empty columns and their adjoining gaps after placement. Each card expands to 245 px.
- `auto-fill` keeps empty columns and their gaps. Each card stays 160 px wide, leaving room for the next card.

Silvan accepts one automatic `repeat()` as the entire `grid-template-columns` value. Its pattern must be a single `minmax()` with a positive length minimum (`px`, `em`, `rem`, `ch`, `lh`, `vw` or `vh`) and a positive `fr` maximum. At least one column is generated before empty columns collapse, so the minimum can overflow a narrow panel. The explicit grid is capped at 1,024 columns before placement. Both modes keep the declared minimum and gap during sizing. Empty `auto-fit` columns still collapse, even with a fractional maximum below `1fr`.

Compiled and runtime CSS reject automatic rows, implicit repeats, mixed track lists, percentage or intrinsic minima and nonpositive sizes. An invalid `var()` substitution makes the declaration unset. See the [gallery](../examples/README.md#css-gallery).

## Canvas and effects

A `canvas` element uses its width and height attributes for intrinsic measurement and clips its retained drawing to the CSS content box. CSS `opacity` accepts a number or percentage and composites the element and descendants as one group. With the `animations` feature, `transition-property` accepts `all`, `none` and the five targets `opacity`, `color`, `background-color`, `border-color` and `transform`. `transition-duration` accepts nonnegative times and `transition-delay` accepts signed times in milliseconds or seconds. `transition-timing-function` accepts `linear`, `ease`, `ease-in`, `ease-out`, `ease-in-out`, `step-start`, `step-end` and `cubic-bezier()`. Shorter lists repeat. The last matching property entry supplies its timing. The shorthand resets all four lists. For example, `transition: opacity 120ms ease-out -30ms, transform 200ms linear`. CSS colors interpolate in premultiplied, gamma-encoded sRGB. Canvas gradients retain their linear-light interpolation. Matching transform functions interpolate their arguments, including percentage translation against the current box. Different function lists use 2D matrix decomposition. The starting style applies immediately. Retargeting samples at the style-change time. Reversing an active transition shortens the duration and scales a negative delay using its eased progress. The final tick publishes the target and releases the animation clock. Canvas drawings also support affine transforms, gradient paints and path clips. See the [canvas guide](canvas.md).

## Scrolling and focus

Use `overflow: hidden` to clip a viewport that still needs to reveal focused children. Use `clip` to prohibit scrolling and `auto` to show scrollbars only on overflow. For a sticky toolbar, reserve its height on the scroller. Give individual targets extra space with `scroll-margin`.

```css
.pane {
    overflow: auto;
    scroll-padding-top: 40px;
    scrollbar-gutter: stable;
    overscroll-behavior-y: contain;
}
.toolbar { position: sticky; top: 0; height: 40px; z-index: 1; }
.pane button { scroll-margin: 4px; }
```

Focus reveal clamps to the available range. Explicit `LayoutTree::scroll_to` coordinates remain unchanged by scroll padding. Accessibility offsets use physical pixels at the window scale. For transformed descendants, Silvan projects the rendered bounds onto the scrollport axes. Offsets stay nonnegative. Negative-origin overflow may be unreachable.

A stable gutter reserves vertical space along the inline edge for classic scrollbars, even when content fits. Use `stable both-edges` to mirror it. Overlays reserve no space. Windows and macOS supply native metrics and preferences. Linux uses a 12 CSS pixel width and checks `GTK_OVERLAY_SCROLLING` or the desktop portal preference, falling back to overlays. Headless trees default to zero-width indicators.

## Text and sizing limits

- **Inline content.** Shaped fragments share line metrics. An empty span has no independent box. Use `inline-block` for an atomic badge that needs a transform. Horizontal LTR and RTL are supported. Vertical writing and full bidirectional edge slicing are outside the supported subset.
- **Intrinsic sizes.** Use `min-content`, `max-content` and `fit-content` as keywords. The functional `fit-content()` form is unsupported. An indefinite cross size uses max-content for height measurement. Cyclic percentage contributions, padding and wrapping can differ from browser layout.
- **Font metrics.** `ch` uses the shaped zero advance, falling back to `0.5em`. Normal `lh` is `1.2em`. Editors without a declared line height use a 1.35 multiplier for their own spacing. Set `line-height` explicitly to coordinate text with control artwork.
- **Overflow.** An ellipsis changes the visible glyphs while preserving the full line’s advances, caret stops and hit geometry. Scrolling away from the horizontal origin exposes the full run using clipping. Two-sided markers, custom strings and line clamping are unsupported.
- **Numeric values.** In CSS math, multiply by a number and divide by a finite nonzero number. Use spaces around binary `+` and `-` operators. A winning declaration that becomes invalid during variable substitution takes its unset behavior.

## Updating existing styles

| If your stylesheet relies on… | Use this spelling or behavior |
| --- | --- |
| A checked or disabled control | Use `:checked` or `:disabled` for live state. Use `[checked]` or `[disabled]` for attribute presence. [Bindings and live state](input.md#boolean-bindings-and-live-state) |
| A pressed button | Use `button:active`. Releasing the primary pointer ends the press. The button can still match `:hover` while the mouse rests over it and `:focus` while it holds focus. |
| A visible keyboard focus indicator | Use `:focus-visible` with `outline` and `outline-offset` to preserve control geometry. Use `:focus` when the styling should persist after a mouse click. |
| An explicit block box | Set `display: block`. `initial`, `unset` and invalid winning substitutions restore inline flow. |
| Integer counts and positions | Use `order: 2`, `z-index: -1`, `grid-column: 2` and `repeat(2, 1fr)`. Decimal and exponent tokens fail in integer slots, including after variable substitution. |
| A percentage flex basis | Write `flex: 1 1 0%`. The omitted basis in `flex: 1` is a zero length. |
| A stretched background | Use `background: url(chart) 0 0 / 100% 100% no-repeat border-box` with a registered asset key. |
| A transformed containing block | Animate to an identity transform to keep absolute and fixed descendants anchored. Setting `transform: none` changes the containing block at the target style change. |
| Color interpolation | CSS gradients and transitions use premultiplied sRGB. An opaque black-to-white midpoint is `#808080`. Canvas gradients interpolate in linear light. |
