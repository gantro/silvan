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
mod commands;
pub use commands::{
    Command, CommandError, CommandId, CommandResult, CommandScope, Commands, KeyInput,
    KeyModifiers, Shortcut,
};
mod custom;
pub mod devices;
pub use custom::{CustomElement, MeasureConstraints, MeasureSpace};
mod explorer;
mod table;
mod tree;
pub use explorer::{
    ChildState, Explorer, ExplorerLoad, ExplorerMatches, ExplorerMove, ExplorerRow, ExplorerSearch,
};
pub use tree::{Tree, TreeItem, TreeSnapshot};
mod validation;
pub use table::{SortDirection, TablePosition, TableViewport, VirtualTable};
pub use validation::{ValidatedInput, ValueFormat};
pub mod dock;
mod document;
mod events;
mod input;
mod layout;
pub mod properties;
#[cfg(any(feature = "animations", feature = "canvas"))]
pub mod transition;
pub use events::{
    DispatchOutcome, DomEvent, EventData, ListenerId, ListenerPhase, Modifiers, MouseButton, Phase,
    Pointer, PointerAction, PointerInput, PointerPhase, PointerSampling,
};
pub use input::{EditorTransfer, InputEvent, InputView};
/// Frame scheduling requested by one completed input dispatch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redraw {
    Unchanged,
    Requested,
}
mod virtual_list;
pub use virtual_list::{RowWindow, VirtualList};
mod paragraph;
mod reactive;
pub use cascade::{Cascade, ComputedStyle, Interaction};
pub use document::{Binding, ClickEvent, Document, Node, View};
pub use layout::LayoutTree;
pub use reactive::{Signal, signal};
pub use silvan_schema::error::{
    CollectionError, DuplicateKey, Error, KeyConflict, RequestError, SetupError, StylesheetError,
    ValidationError,
};
pub use silvan_schema::{
    Color, EventName, NodeId, Rect,
    css::{ColorScheme, Stylesheet},
};
