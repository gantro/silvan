# silvan-text

## Text layout and editing

Silvan uses this crate for font selection, bidirectional shaping, paragraph layout, cursor movement and editing. Raster and outline providers share positioned glyphs so changing the provider preserves line breaks and caret positions.

Supply an explicit primary font through `silvan::App`. Enable `system-fonts` and call `FontRegistry::discover_system_fonts` to add installed fallback faces.

Part of the [Silvan GUI toolkit](https://docs.rs/silvan/0.5.0/silvan/). Requires Rust 1.95 or newer. Licensed under MIT.
