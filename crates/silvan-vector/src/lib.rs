//! CPU-side paths, stroke expansion and Slug geometry encoding.
//!
//! Glyph outlines, prepared SVG assets and canvas paths share this geometry.

#[doc(hidden)]
pub mod coverage;
pub mod path;
mod slug;
pub use slug::encode_slug;
#[cfg(feature = "svg")]
mod svg;
#[cfg(feature = "svg")]
pub use svg::{PreparedSvg, prepare_svg, svg_icon};
