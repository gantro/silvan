# silvan-core

## Documents and interaction

This crate manages the retained tree, reactive bindings, CSS cascade, Taffy layout, input dispatch and painting. It emits display lists independently of the window system and GPU backend.

For custom hosts, route input through `InputView` and render its scene at the display scale. For document logic alone, use `Document` and call `flush` after updating signals.

Part of the [Silvan GUI toolkit](https://docs.rs/silvan/0.5.0/silvan/). Requires Rust 1.95 or newer. Licensed under MIT.
