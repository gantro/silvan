//! Window-independent retained document runtime.
//!
//! Style resolution, layout, event dispatch and widgets operate on per-instance
//! state. Painting emits ordered commands using shared schema types.
