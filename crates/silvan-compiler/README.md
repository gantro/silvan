# silvan-compiler

## Template and stylesheet compiler

Silvan’s macros use this crate to parse templates, validate CSS and prepare vector assets during compilation. The compiler works independently of the desktop event loop and GPU backend.

Use `html!`, `css!` and `svg!` through `silvan` for static assets. For stylesheets loaded at runtime, enable `runtime-css` and call `silvan::compile_css`.

Part of the [Silvan GUI toolkit](https://docs.rs/silvan/0.5.0/silvan/). Requires Rust 1.95 or newer. Licensed under MIT.
