//! Shared text shaping, paragraph layout and editing for raster and Slug glyphs.
//!
//! Both providers consume the same positioned glyph runs and logical metrics.

pub mod editor;
mod shaping;
pub use shaping::Font;
#[cfg(feature = "raster-text")]
mod raster;
#[cfg(test)]
mod tests;
#[cfg(feature = "raster-text")]
pub use raster::{RasterMask, rasterize};
