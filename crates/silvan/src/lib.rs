//! Application-facing crate for the Silvan retained-mode GUI toolkit.
//!
//! Start with [prelude] and supply [App::font] or [App::font_registry] before
//! mounting. [App::mount] builds an [InputView] without opening a window. With
//! `desktop`, `App::run` drives it on the UI thread. For independent documents
//! use `App::windows` and send worker results through each window's handle.
//!
//! # Bindings and lifetime
//!
//! Clone a [Signal] to share its value between a binding and a handler.
//! [Document::try_flush] batches changes and reports rejected loops. A hosted view refreshes after input.
//! For direct edits to a mounted view call [InputView::try_refresh] to reconcile
//! controls and layout. Removing a subtree releases its bindings and handlers.
//! Resolve fresh IDs when remounting.
//!
//! ```
//! use silvan::prelude::*;
//! let count = signal(1);
//! let other = count.clone();
//! other.update(|value| *value += 1);
//! assert_eq!(count.get(), 2);
//! ```
//!
//! # Input and output
//!
//! [InputView::handle] routes [InputEvent]s through capture, target and bubble.
//! Use [Document::listen] for capture or cancellation and [DomEvent] for the
//! value supplied by an input event. Label controls with a matching `for` and
//! `id`. With `accessibility`, `InputView::accessibility_tree` takes the window
//! scale for physical bounds. The desktop adapter forwards actions to the view.
//! Password masking covers display and accessibility. Application callbacks
//! still receive the real text.
//!
//! [InputView::scene] produces a [DisplayList] in logical pixels. With `headless`,
//! pass it to `OffscreenRenderer::new` and reuse the renderer via `set_scene`.
//! Render at the physical target dimensions and matching scale. Select
//! `raster-text` or `slug` for text when disabling defaults.

mod app;
mod keys;
pub use silvan_core::EditorTransfer;
pub use silvan_core::devices;
pub use silvan_core::dock;
pub use silvan_core::properties;
#[cfg(feature = "macros")]
mod property_grid;
#[cfg(feature = "macros")]
pub use property_grid::{property_grid, property_grid_with};
#[cfg(feature = "macros")]
mod workspace;
pub use app::App;
#[cfg(feature = "desktop")]
pub use app::{WindowOpener, Windows};
pub use keys::validate_keys;
pub use silvan_core::{DispatchOutcome, EventName, ListenerId, ListenerPhase, Redraw};
pub use silvan_schema::error::{
    BoxError, CollectionError, CssDiagnostic, DuplicateKey, Error, KeyConflict, RequestError,
    SetupError, StylesheetError, ValidationError,
};
#[cfg(feature = "devtools")]
pub use silvan_schema::profile::Counter;
#[cfg(all(feature = "devtools", feature = "desktop"))]
pub use silvan_wgpu::{DeviceSnapshot, SurfaceProfile};
#[cfg(all(feature = "devtools", feature = "desktop"))]
pub use silvan_winit::{Presentation, RedrawState, WindowResources};
#[cfg(feature = "macros")]
pub use workspace::workspace;
#[cfg(feature = "hot-reload")]
mod hot_reload;
#[cfg(feature = "hot-reload")]
pub use hot_reload::StylesheetFile;
/// Error result returned by desktop applications.
pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Common imports for building a retained application.
///
/// The following example needs only `macros`. Desktop window handles and
/// file dialogs require `desktop`. Renderer types live at the crate root.
///
#[cfg_attr(
    feature = "macros",
    doc = r#"
```
use silvan::prelude::*;
let enabled = signal(false);
let visible = enabled.clone();
let mut doc = Document::new();
let id = doc.mount(html! {
    <input type="checkbox" checked={move || visible.get()}/>
});
assert!(!doc.is_checked(id));
enabled.set(true);
doc.flush();
assert!(doc.is_checked(id));
assert!(doc.unmount(id));
assert!(doc.node(id).is_none());
```
"#
)]
pub mod prelude {
    pub use crate::ColorScheme;
    pub use crate::{
        App, Color, Document, Font, FontRegistry, FontStyle, Signal, TextRenderMode, View, signal,
    };
    #[cfg(feature = "desktop")]
    pub use crate::{
        FileDialog, FileSelection, FrameLatency, InputWindowEvent, WindowAction, WindowHandle,
    };
    #[cfg(feature = "macros")]
    pub use crate::{component, css, css_file, html, html_file};
    #[cfg(all(feature = "macros", feature = "svg"))]
    pub use crate::{svg, svg_file};
}

#[cfg(feature = "macros")]
mod commands;
#[cfg(feature = "macros")]
pub use commands::{MenuItem, Toolbar, command_menu, command_palette, command_toolbar};
#[cfg(feature = "macros")]
mod tree;
#[cfg(feature = "macros")]
mod virtual_list;
pub use silvan_core::{
    Command, CommandError, CommandId, CommandResult, CommandScope, Commands, KeyInput,
    KeyModifiers, Shortcut,
};
pub use silvan_core::{Tree, TreeItem, TreeSnapshot};
#[cfg(feature = "macros")]
pub use tree::tree;
#[cfg(feature = "macros")]
mod explorer;
#[cfg(feature = "macros")]
pub use explorer::explorer;
pub use silvan_core::{
    ChildState, Explorer, ExplorerLoad, ExplorerMatches, ExplorerMove, ExplorerRow, ExplorerSearch,
};
#[cfg(feature = "macros")]
mod virtual_table;
pub use silvan_core::{RowWindow, VirtualList};
#[cfg(feature = "macros")]
pub use silvan_macros::component;
#[cfg(feature = "macros")]
pub use virtual_list::virtual_list;
#[cfg(feature = "macros")]
pub use virtual_table::{TableColumn, virtual_table};

pub use silvan_core::{
    ClickEvent, CustomElement, Document, DomEvent, EventData, InputEvent, InputView,
    MeasureConstraints, MeasureSpace, Modifiers, MouseButton, Node, NodeId, Phase, Pointer,
    PointerAction, PointerInput, PointerPhase, PointerSampling, Signal, SortDirection,
    TablePosition, TableViewport, ValidatedInput, ValueFormat, View, VirtualTable, signal,
};

#[cfg(feature = "macros")]
#[doc(hidden)]
pub mod __private {
    pub use silvan_core::{Binding, View};
    pub use silvan_macros::{
        expand_css, expand_css_file, expand_html, expand_html_file, expand_svg, expand_svg_file,
    };
    pub use silvan_schema::css;
    pub use silvan_schema::template::*;
    pub use silvan_schema::{IconLayer, PathEl, Point, canvas};

    // Generated code calls this on &expr. A bool matches directly. For any
    // other ToString value, method lookup borrows once more. This keeps
    // borrowed expressions usable without requiring Any or a 'static value.
    pub trait BooleanAttribute {
        fn silvan_boolean_attribute(self) -> Option<String>;
    }
    impl BooleanAttribute for &bool {
        fn silvan_boolean_attribute(self) -> Option<String> {
            self.then(String::new)
        }
    }
    impl<T: ToString + ?Sized> BooleanAttribute for &&T {
        fn silvan_boolean_attribute(self) -> Option<String> {
            Some((*self).to_string())
        }
    }
}

/// Compile a literal stylesheet on the build host.
#[cfg(feature = "macros")]
#[macro_export]
macro_rules! css { ($source:literal) => { $crate::__private::expand_css!([$crate] $source) }; }

/// Compile a CSS file relative to the invoking Rust source and track changes to that file.
#[cfg(feature = "macros")]
#[macro_export]
macro_rules! css_file { ($path:literal) => { $crate::__private::expand_css_file!([$crate] $path) }; }

#[cfg(feature = "runtime-css")]
pub use silvan_compiler::compile_css;
pub use silvan_core::{Cascade, ComputedStyle, Interaction, LayoutTree};
pub use silvan_schema::css::{ColorScheme, State, Stylesheet};
pub use silvan_schema::css::{Property, Unit, Value};
/// Built-in form control sizes, colors and focus indicators, for the default cascade origin.
#[cfg(feature = "macros")]
pub fn control_stylesheet() -> &'static Stylesheet {
    css_file!("controls.css")
}
#[cfg(feature = "accessibility")]
pub use silvan_core::accesskit;

/// Compile one element tree into a shared template with per-instance bindings.
/// Use quoted strings for literals, braces for reactive values and `on:click` for callbacks.
/// A Rust `bool` bound to `checked`, `selected`, `readonly` or `disabled` sets
/// presence. Strings (including `"false"`) always supply a present attribute.
///
/// ```
/// use silvan::{Document, html, signal};
/// let count = signal(0);
/// let label = count.clone();
/// let mut doc = Document::new();
/// let button = doc.mount(html! {
///     <button on:click={move |_| count.update(|n| *n += 1)}>{move || label.get()}</button>
/// });
/// let text = doc.node(button).unwrap().children()[0];
/// assert_eq!(doc.click(button), [text]);
/// assert_eq!(doc.node(text).unwrap().text(), Some("1"));
/// ```
///
/// Use `child { panel }` for an owned [View] or `child { panel() }` to build one.
/// The expression runs once when you construct the parent view. Bindings inside
/// the child still update in place. Its fragment adds no element or layout box.
/// Plain `{panel()}` requests text and requires a result that implements `ToString`.
///
/// ```
/// use silvan::{Document, View, html};
/// fn toolbar() -> View {
///     html! { <nav id="tools"/> }
/// }
/// let inspector = html! { <aside id="properties"/> };
/// let mut doc = Document::new();
/// let root = doc.mount(html! {
///     <main>child { toolbar() } child { inspector }</main>
/// });
/// assert!(doc.find_id(root, "tools").is_some());
/// assert!(doc.find_id(root, "properties").is_some());
/// ```
///
/// In child position, `if condition { view }` mounts a child while the condition is true.
/// `for key in keys { view }` retains a child per unique key. The body returns a `View` and
/// runs only when a new child is needed. Both forms own a stable fragment in the document.
/// [Document::try_mount] and [Document::try_flush] report [KeyConflict] for
/// duplicate keys. The old branch remains live on rejection. Use [validate_keys]
/// to check a proposed order before updating the signal.
///
/// ```
/// use silvan::{html, signal};
/// let visible = signal(true);
/// let rows = signal(vec![1, 2]);
/// let view = html! {
///     <section>
///         if visible.get() { html! { <h1>"Rows"</h1> } }
///         for id in rows.get() { html! { <p>{id}</p> } }
///     </section>
/// };
/// ```
///
/// # Mounting an inspector panel
///
/// Use `if` when a panel can be hidden and shown again. Construct a fresh view
/// inside the block on each mount. Keep state that should survive hiding the
/// panel outside the block. Each new mount gets fresh node IDs and handlers.
///
/// ```
/// use silvan::prelude::*;
///
/// fn panel(visible: Signal<bool>) -> View {
///     html! {
///         <aside id="inspector">
///             <button id="hide" on:click={move |_| visible.set(false)}>"Hide"</button>
///         </aside>
///     }
/// }
///
/// let visible = signal(true);
/// let show = visible.clone();
/// let is_visible = visible.clone();
/// let mut doc = Document::new();
/// let root = doc.mount(html! {
///     <main>
///         <button id="show" on:click={move |_| show.set(true)}>"Inspect"</button>
///         if is_visible.get() { panel(visible.clone()) }
///     </main>
/// });
/// let first = doc.find_id(root, "inspector").unwrap();
/// doc.click(doc.find_id(root, "hide").unwrap());
/// assert!(doc.node(first).is_none());
/// assert!(doc.find_id(root, "inspector").is_none());
/// doc.click(doc.find_id(root, "show").unwrap());
/// assert_ne!(doc.find_id(root, "inspector").unwrap(), first);
/// ```
///
/// The panel itself can also use [`html_file!`]. Keep the Rust `if` in the inline parent.
#[cfg(feature = "macros")]
#[macro_export]
macro_rules! html {
    ($($markup:tt)*) => { $crate::__private::expand_html!([$crate] $($markup)*) };
}

/// Compile a source-relative HTML file with named Rust slot expressions.
///
/// Put `{child:panel}` in a text node of its own to insert an owned [View].
/// For example, given `<main>{child:panel}</main>` in `shell.html`, write
/// `html_file!("shell.html", panel = inspector)`. The expression runs once
/// per occurrence when constructing the parent. Ordinary `{panel}` binds text.
/// As in [`html!`], removing the parent also removes the child and its bindings.
///
/// For the [`html!`] inspector, put this in `inspector.html` beside the Rust file.
/// Write literal text without Rust quotes and use a quoted `on-click` slot in
/// place of the inline `on:click={...}` expression.
///
/// ```html
/// <aside id="inspector">
///     <button id="hide" on-click="{hide}">Hide</button>
/// </aside>
/// ```
///
/// The body of `panel` becomes
/// `html_file!("inspector.html", hide = move |_| visible.set(false))`.
#[cfg(feature = "macros")]
#[macro_export]
macro_rules! html_file {
    ($path:literal $(, $name:ident = $binding:expr)* $(,)?) => {
        $crate::__private::expand_html_file!([$crate] $path $(, $name = $binding)*)
    };
}

/// Compile SVG shapes, strokes and paints to a shared icon with host-prepared Slug bands.
#[cfg(all(feature = "macros", feature = "svg"))]
#[macro_export]
macro_rules! svg { ($source:literal) => { $crate::__private::expand_svg!([$crate] $source) }; }

/// Compile an SVG file relative to the invoking Rust source and track it in Cargo.
#[cfg(all(feature = "macros", feature = "svg"))]
#[macro_export]
macro_rules! svg_file { ($path:literal) => { $crate::__private::expand_svg_file!([$crate] $path) }; }

/// Drawing and clipping payloads that occur in display lists in every configuration.
pub use silvan_schema::canvas::{
    Affine, CanvasGroup, ClipShape, ColorStop, ExternalTextureId, LinearGradient, Paint,
    RadialGradient,
};
pub use silvan_schema::css::{
    CssColorStop, CssShadow, Declaration, MathOp, Media, OuterShadow, PseudoElement, Rule,
    Selector, Test,
};
pub use silvan_schema::template::{
    DomTemplate, InlineStyle, SlotKind, TemplateAttribute, TemplateKind, TemplateNode, TemplateSlot,
};
pub use silvan_schema::{BackgroundSource, BezPath, EdgeStyle, FaceId, IconLayer, PathEl, Point};
pub use silvan_text::{
    editor::{Editor, Motion},
    paragraph::NumericSpacing,
};
/// GPU resources available to offscreen clients without the canvas recorder.
#[cfg(any(feature = "canvas", feature = "headless", feature = "desktop"))]
pub mod graphics {
    pub use silvan_schema::canvas::ExternalTextureId;
    pub use silvan_wgpu::{
        ExternalTextures, GpuSurface, RenderError, SurfaceSizeError, TextureAlpha, TextureError,
        TextureStatus, wgpu,
    };
}
#[cfg(any(feature = "canvas", feature = "headless", feature = "desktop"))]
pub use graphics::{
    ExternalTextures, GpuSurface, RenderError, SurfaceSizeError, TextureAlpha, TextureError,
    TextureStatus,
};
pub use silvan_schema::{Color, DisplayList, Image, PaintCommand, Rect};
pub use silvan_schema::{
    FillRule, GlyphBitmap, GlyphRun, Outline, PositionedGlyph, TextRenderMode,
};
pub use silvan_text::{Font, FontRegistry, FontRequest, FontStyle};
#[cfg(feature = "canvas")]
pub mod canvas {
    pub use crate::graphics::{
        ExternalTextures, GpuSurface, SurfaceSizeError, TextureAlpha, TextureError, TextureStatus,
        wgpu,
    };
    pub use silvan_core::canvas::*;
    pub use silvan_vector::path::{
        BezPath, Cap, Circle, Join, Point, Shape, Stroke, fill_path, hit_test,
        hit_test_with_tolerance, stroke_path,
    };
}
#[cfg(feature = "animations")]
pub use silvan_core::transition::{Easing, Transition};
#[cfg(feature = "svg")]
pub use silvan_vector::svg_icon;
#[cfg(all(feature = "headless", any(feature = "slug", feature = "raster-text")))]
pub use silvan_wgpu::GlyphCacheStats;
#[cfg(feature = "headless")]
pub use silvan_wgpu::{FrameProfile, InstanceUpload, OffscreenRenderer, ReadbackProfile};
#[cfg(feature = "desktop")]
pub use silvan_winit::{
    DesktopPointer, FileDialog, FileSelection, FrameLatency, InputWindowEvent, OpenRequest,
    OpenResult, SceneEvent, SendError, WindowAction, WindowHandle, WindowPlacement, event,
    run_input_window, run_input_window_with, run_window, run_window_with_scale,
};
#[cfg(all(feature = "canvas", feature = "desktop"))]
pub use silvan_winit::{run_input_window_with_textures, run_window_with_textures};
