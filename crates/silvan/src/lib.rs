//! Application-facing crate for the Silvan retained-mode GUI toolkit.
//!
//! Use the same display list with a desktop window or a headless renderer.

pub use silvan_schema::{Color, DisplayList, Image, PaintCommand, Rect};
pub use silvan_schema::{FillRule, GlyphRun, Outline, PositionedGlyph, TextRenderMode};
pub use silvan_text::Font;
#[cfg(feature = "svg")]
pub use silvan_vector::svg_icon;
#[cfg(all(feature = "headless", any(feature = "slug", feature = "raster-text")))]
pub use silvan_wgpu::GlyphCacheStats;
#[cfg(feature = "headless")]
pub use silvan_wgpu::OffscreenRenderer;
#[cfg(feature = "desktop")]
pub use silvan_winit::{SceneEvent, WindowAction, event, run_window};
