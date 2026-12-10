//! Window-independent retained document runtime.
//!
//! Style resolution, layout, event dispatch and widgets operate on per-instance
//! state. Painting emits ordered commands using shared schema types.

#[cfg(feature = "accessibility")]
pub use accesskit;
mod box_style;
mod cascade;
mod document;
mod events;
mod input;
mod layout;
pub use events::{DomEvent, EventData, Modifiers, Phase, Pointer, PointerPhase};
pub use input::{InputEvent, InputView};
mod paragraph;
mod reactive;
pub use cascade::{Cascade, ComputedStyle, Interaction};
pub use document::{Binding, ClickEvent, Document, Node, View};
pub use layout::LayoutTree;
pub use reactive::{Signal, signal};
pub use silvan_schema::{Color, NodeId};
