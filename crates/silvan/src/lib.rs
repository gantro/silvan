//! Application-facing crate for the Silvan retained-mode GUI toolkit.
//!
//! Use the same display list with a desktop window or a headless renderer.

pub use silvan_schema::{Color, DisplayList, Image, PaintCommand, Rect};
#[cfg(feature = "headless")]
pub use silvan_wgpu::OffscreenRenderer;
#[cfg(feature = "desktop")]
pub use silvan_winit::{SceneEvent, WindowAction, event, run_window};
