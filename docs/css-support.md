# CSS support contract

The [CSS support roadmap](css-roadmap.md) prioritizes conformance fixes and additions for desktop controls, text, and layout.

`css!` compiles a string literal. `css_file!` compiles a file relative to the invoking Rust source and tracks edits through Cargo. Both emit typed selector and declaration data. The optional `runtime-html` feature exposes the same stylesheet compiler as `compile_css`. Static HTML style attributes compile into shared declaration lists. For signal-bound style attributes, the layout tree caches declarations until the source changes.

## Supported features

| Area | Accepted syntax and behavior |
| --- | --- |
| Selectors | Type, universal, class, ID, attribute presence and exact equality, compounds, comma lists, descendant, child and adjacent sibling (`+`) combinators. Adjacency follows element order, skips text and crosses structural template fragments. Hover and active include ancestors. Focus matches the focused node. Disabled and checked use attribute presence. Structural template fragments are transparent. |
| Cascade | Ordered default and author sheets, inline styles, importance, specificity, source order, inherited text properties, `inherit`, `initial`, `unset`. Custom properties accept the supported value tokens. Nested `var()` fallbacks and cyclic references resolve per element. |
| Dimensions | Width, height, min/max, `content-box` and `border-box` sizing. Lengths support px, %, em, rem, vw, vh and unitless zero. Relative font and viewport units resolve during style computation. Box percentages resolve during layout. On `width` and `height`, `calc(50% - 12px)` and `calc(25% + 4px)` combine one percentage and one pixel length. Whitespace surrounds the operator. Taffy supplies the percentage basis and clamps the result to zero or greater. |
| Spacing and positioning | Margin, padding and inset accept one to four values, with physical side longhands. Margin and inset also accept auto and negative offsets. Static, relative and absolute positioning, plus row/column gap and the one- or two-value gap shorthand. |
| Box layout | Block, inline text, flex, grid and none. Flex supports direction, wrap, grow, shrink, basis, `flex`, align-items, align-self (including baseline alignment) and justify-content. Grid supports explicit row and column tracks using lengths, percentages, auto and fr. |
| Measurement and text | Application font families in CSS fallback order, weight 1–1000 or normal/bold, normal/italic/oblique style, font size and line height. Text and inline spans share Unicode line breaks and bidirectional visual runs. Normal whitespace collapses across span boundaries. Start/end alignment follows paragraph direction. A single line supports `white-space: nowrap; overflow: hidden; text-overflow: ellipsis`. Registered images and prepared SVG icons retain intrinsic dimensions and aspect ratios. An icon uses its viewBox size. |
| Paint | Text color and solid background color. A single background image accepts a registered URL stretched over the border box or a linear gradient. Gradients take an angle or a cardinal direction and at least two colors with optional percentage stops. The background shorthand accepts one color or image. Borders support uniform width, solid/none style, color, shorthand and a single circular corner radius in length units. Colors accept CSS names, transparent and three-, four-, six- or eight-digit hex. One outer `box-shadow` accepts two signed pixel offsets, an optional nonnegative pixel blur and an optional trailing color (default `currentColor`). Unitless zero is valid. The renderer uses a smooth distance-based falloff around the rounded silhouette, excludes the original border box and applies ancestor clips. Spread, inset and shadow lists are outside this grammar. Shadows leave layout and hit regions unchanged. |
| Overflow | Visible, hidden, auto and scroll on either axis or via overflow. Paint, inverse pointer hit testing, IME placement and accessible bounds share transformed scroll clips and rounded corners. Wheel deltas chain at scroll limits. Offsets survive restyling and resize and clamp when content shrinks. |
| Transforms | Ordered 2D translate, rotate and scale functions about the center of the border box. Translate accepts lengths and percentages of the box. Scale accepts one or two numbers. Angles accept deg, rad and turn. Axis-specific translate and scale functions are supported. Transform edits reuse box layout. |
| Media rules | Min/max width/height in px with inclusive bounds, `prefers-color-scheme: light` or `prefers-color-scheme: dark` (one value per condition), nested media rules and `and` conditions. |

The root, each modal or anchored top layer, a positioned box or flex/grid item with integer `z-index`, a box with a transform list (including an identity transform), and an opacity group below 1 establish stacking contexts. Each context paints its owner, negative levels, normal flow, positioned auto and zero-level participants, then positive levels. Ties follow tree order. Ordinary wrappers preserve descendant participation in the enclosing context and keep their overflow clips. Hit testing walks this paint order in reverse.

For a prepared SVG, register `App::new().icon("marker", svg_file!("marker.svg"))` and use `<img src="marker" alt="Trail marker"/>` in the template. This is Silvan's supported spelling for an embedded SVG element. The viewBox supplies intrinsic dimensions, CSS sizes each instance, and `currentColor` uses the instance's text color. Both gallery images share the prepared geometry. [Vector gallery](../examples/vector_gallery/component.rs)

The [integration fixtures](../tests/css_layout.rs) exercise cascade resolution, layout, measurement, gallery interaction and scrolling. With the `headless` feature, they also check rendered pixels at a scroll clip. Compiler tests cover strict diagnostics. The [window style tests](../tests/window_styles.rs) check adjacent matching across keyed edits, independent color schemes and replacement of the final author sheet.

## Canvas and effects

A `canvas` element uses its width and height attributes for intrinsic measurement and clips its retained drawing to the CSS content box. CSS `opacity` accepts a number or percentage and composites the element and descendants as one group. With the `animations` feature, each comma-separated transition specifies `opacity`, `color`, `background-color`, `border-color` or `transform`, a duration in ms or s, and optional `linear`, `ease` (default) or `ease-in-out`. For example, `transition: color 120ms linear, transform 200ms ease`. Colors interpolate in premultiplied linear light. Matching transform functions interpolate their arguments, including percentage translation against the current box. Different function lists use 2D matrix decomposition. The starting style applies immediately. Retargeting starts from the last sampled value. The final tick publishes the target and releases the animation clock. Canvas drawings also support affine transforms, gradient paints and path clips. See the [canvas guide](canvas.md).

## V1 target

The broader V1 acceptance scope comes from §5 of the [architecture specification](../silvan_technical_architecture.docx).

| Area | V1 target | Deferred |
| --- | --- | --- |
| Selectors | Type, class, ID, universal, attribute presence/equality, child and descendant combinators, hover, active, focus, disabled and checked states | General sibling combinator (`~`), `:has()`, complex functional and structural pseudo-classes |
| Cascade | Default and author rules, inline declarations, specificity, source order, inheritance, `!important`, custom properties and `var()` fallback | Cascade layers, shadow DOM and complex at-rules |
| Sizing | Width, height, min/max, margin, padding, box sizing and gap. Units include px, %, em, rem, vw and vh, plus auto and unitless values where valid | General math expressions, logical properties and advanced intrinsic sizes |
| Box layout | Block, flex, basic grid with explicit tracks, fr and gaps, `display: none`, relative and absolute positioning with inset offsets | Floats, CSS table layout, sticky/fixed positioning, subgrid and advanced auto-placement |
| Text | Family, size, weight, style, line height, color, alignment, basic wrapping, white space and text overflow | Vertical writing, full typography and complex inline formatting |
| Appearance | Solid, linear-gradient and image backgrounds, solid borders, radius, basic box shadow and opacity | Multiple background layers, border images, filters and blend modes |
| Overflow and transforms | Visible, hidden, auto and scroll overflow, translate, rotate, scale, z-index and basic stacking contexts | 3D transforms, scroll snap and advanced overflow |
| Responsive styles and motion | Min/max viewport width/height queries and transitions on selected interpolable properties | Container queries, keyframes and complex media conditions |

Use the same typed property registry and validation policy for compiled stylesheets and runtime loading. In strict mode, unsupported selectors, properties, values and at-rules produce diagnostics. A development-only permissive mode may warn and skip them.
