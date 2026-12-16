# silvan-wgpu

## GPU renderer

This backend converts Silvan display lists into WGPU passes. It manages glyph and path atlases, texture uploads, clipping, compositing and reusable instance buffers.

For image export, enable `headless` on `silvan` and reuse an `OffscreenRenderer` between frames. With default features disabled, select `raster-text` or `slug` to render glyphs.

Part of the [Silvan GUI toolkit](https://docs.rs/silvan/0.5.0/silvan/). Requires Rust 1.95 or newer. Licensed under MIT.
