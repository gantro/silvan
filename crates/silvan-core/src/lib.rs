//! Window-independent retained document runtime.
//!
//! Style resolution, layout, event dispatch and widgets operate on per-instance
//! state. Painting emits ordered commands using shared schema types.

#[cfg(feature = "accessibility")]
pub use accesskit;
mod box_style;
#[cfg(feature = "canvas")]
pub mod canvas;
mod cascade;
mod custom;
pub use custom::{CustomElement, MeasureConstraints, MeasureSpace};
mod table;
mod validation;
pub use table::{TablePosition, TableViewport, VirtualTable};
pub use validation::ValidatedInput;
mod document;
mod events;
mod input;
mod layout;
#[cfg(any(feature = "animations", feature = "canvas"))]
pub mod transition;
pub use events::{DomEvent, EventData, Modifiers, MouseButton, Phase, Pointer, PointerPhase};
pub use input::{InputEvent, InputView};
mod virtual_list;
pub use virtual_list::{RowWindow, VirtualList};
mod paragraph;
mod reactive;
pub use cascade::{Cascade, ComputedStyle, Interaction};
pub use document::{Binding, ClickEvent, Document, Node, View};
pub use layout::LayoutTree;
pub use reactive::{Signal, signal};
pub use silvan_schema::{
    Color, NodeId,
    css::{ColorScheme, Stylesheet},
};
