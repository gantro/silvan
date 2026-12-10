//! Renderer for window surfaces and offscreen targets.
//!
//! Consume ordered paint commands, prepare device-local resources and encode
//! batches while preserving painter order and clipping.

#[cfg(any(feature = "slug", feature = "raster-text"))]
mod glyphs;
#[cfg(feature = "headless")]
mod offscreen;
mod renderer;
#[cfg(any(feature = "slug", feature = "raster-text"))]
pub use glyphs::GlyphCacheStats;
mod surface;

#[cfg(feature = "headless")]
pub use offscreen::OffscreenRenderer;
pub use silvan_schema::DisplayList;
pub use surface::{FrameStatus, SurfaceRenderer};
pub type RenderError = Box<dyn std::error::Error + Send + Sync>;
