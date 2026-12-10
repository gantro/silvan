//! Window-independent retained document runtime.
//!
//! Style resolution, layout, event dispatch and widgets operate on per-instance
//! state. Painting emits ordered commands using shared schema types.

mod document;
mod reactive;
pub use document::{Binding, ClickEvent, Document, Node, View};
pub use reactive::{Signal, signal};
pub use silvan_schema::NodeId;
