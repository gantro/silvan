# silvan-macros

## Component and asset macros

The `#[component]` attribute generates a properties struct. The `html!`, `css!` and `svg!` macros compile inline assets. Their `_file!` variants resolve paths relative to the calling Rust source file and track changes through Cargo.

Import macros from `silvan::prelude` with the `macros` feature enabled. SVG macros also require `svg`. Generated code uses the matching Silvan runtime.

Part of the [Silvan GUI toolkit](https://docs.rs/silvan/0.5.0/silvan/). Requires Rust 1.95 or newer. Licensed under MIT.
