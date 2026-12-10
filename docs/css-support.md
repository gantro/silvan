# CSS support contract, v0.1

The workspace currently contains no CSS parser or layout implementation. This table records the V1 acceptance scope from §5 of the [architecture specification](../silvan_technical_architecture.docx). Record supported values, shorthands and passing fixtures here as each property lands.

| Area | V1 target | Deferred |
| --- | --- | --- |
| Selectors | Type, class, ID, universal, attribute presence/equality, child and descendant combinators, hover, active, focus, disabled and checked states | Sibling combinators, `:has()`, complex functional and structural pseudo-classes |
| Cascade | Default and author rules, inline declarations, specificity, source order, inheritance, `!important`, custom properties and `var()` fallback | Cascade layers, shadow DOM and complex at-rules |
| Sizing | Width, height, min/max, margin, padding, box sizing and gap. Units include px, %, em, rem, vw and vh, plus auto and unitless values where valid | Math functions, logical properties and advanced intrinsic sizes |
| Box layout | Block, flex, basic grid with explicit tracks, fr and gaps, `display: none`, relative and absolute positioning with inset offsets | Floats, CSS table layout, sticky/fixed positioning, subgrid and advanced auto-placement |
| Text | Family, size, weight, style, line height, color, alignment, basic wrapping, white space and text overflow | Vertical writing, full typography and complex inline formatting |
| Appearance | Solid, linear-gradient and image backgrounds, solid borders, radius, basic box shadow and opacity | Multiple background layers, border images, filters and blend modes |
| Overflow and transforms | Visible, hidden, auto and scroll overflow, translate, rotate, scale, z-index and basic stacking contexts | 3D transforms, scroll snap and advanced overflow |
| Responsive styles and motion | Min/max viewport width/height queries and transitions on selected interpolable properties | Container queries, keyframes and complex media conditions |

Use the same typed property registry and validation policy for compiled stylesheets and runtime loading. In strict mode, unsupported selectors, properties, values and at-rules produce diagnostics. A development-only permissive mode may warn and skip them.
