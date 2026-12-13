# silvan-winit

## Desktop integration

This crate hosts Silvan windows on Winit. It routes keyboard, pointer, clipboard and IME input, schedules redraws and connects native accessibility adapters when `accessibility` is enabled.

Use the `desktop` feature on `silvan` for `App::run` or `App::windows`. Both use the native event loop on the UI thread.

Part of the [Silvan GUI toolkit](https://docs.rs/silvan/0.4.0/silvan/). Requires Rust 1.95 or newer. Licensed under MIT.
