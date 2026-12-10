//! Compile markup, CSS and SVG into reusable descriptions and source diagnostics.
//!
//! This library can also be selected explicitly for runtime asset loading.

mod html;
pub use html::{Html, SlotExpression};
