# silvan-vector

## Vector graphics

Silvan uses this crate to turn CPU paths into geometry that the GPU can draw. It expands strokes, prepares curves and encodes outlines for the Slug renderer. The `svg` feature adds SVG parsing and preparation.

For application drawings, enable `canvas` on `silvan`. For compiled icons, enable `svg` and `macros` and use `svg!` or `svg_file!`.

Part of the [Silvan GUI toolkit](https://docs.rs/silvan/0.5.0/silvan/). Requires Rust 1.95 or newer. Licensed under MIT.
