//! Shared text shaping, paragraph layout and editing for raster and Slug glyphs.
//!
//! Both providers consume the same positioned glyph runs and logical metrics.

#[cfg(feature = "raster-text")]
mod bitmap;
pub mod editor;
mod shaping;
pub use shaping::Font;
mod registry;
pub use registry::{FontRegistry, FontRequest, FontStyle};
pub mod paragraph;
#[cfg(feature = "raster-text")]
mod raster;
#[cfg(feature = "raster-text")]
pub use raster::{RasterMask, rasterize};
