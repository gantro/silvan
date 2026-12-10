//! Compile markup, CSS and SVG into reusable descriptions and source diagnostics.
//!
//! This library can also be selected explicitly for runtime asset loading.

mod css;
mod html;
pub use css::compile_css;
pub use html::{Html, SlotExpression, compile_html_file};

/// Compile SVG layers and encode their Slug bands on the build host.
pub use silvan_vector::{PreparedSvg, prepare_svg as compile_svg};
