//! Renderer for window surfaces and offscreen targets.
//!
//! Consume ordered paint commands, prepare device-local resources and encode
//! batches while preserving painter order and clipping.

mod external;
#[cfg(any(feature = "slug", feature = "raster-text"))]
mod glyphs;
#[cfg(feature = "headless")]
mod offscreen;
mod renderer;
pub use external::{
    ExternalTextures, GpuSurface, SurfaceSizeError, TextureAlpha, TextureError, TextureStatus,
};
#[cfg(any(feature = "slug", feature = "raster-text"))]
pub use glyphs::GlyphCacheStats;
pub use wgpu;
mod surface;
#[cfg(feature = "devtools")]
mod timing;
#[cfg(feature = "devtools")]
pub use timing::{DeviceSnapshot, SurfaceProfile};

#[cfg(feature = "headless")]
pub use offscreen::{FrameProfile, InstanceUpload, OffscreenRenderer, ReadbackProfile};
pub use silvan_schema::DisplayList;
pub use surface::{FrameLatency, FrameStatus, SurfaceRenderer};
pub type RenderError = Box<dyn std::error::Error + Send + Sync>;
