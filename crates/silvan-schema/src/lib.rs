//! Contracts shared by the compiler, document runtime and renderer.
//!
//! Keep IDs, geometry, typed CSS, templates and ordered paint data independent
//! of document instances, native windows and graphics devices.

use slotmap::DefaultKey;
use std::sync::Arc;
pub mod canvas;
pub mod css;
pub mod error;
mod events;
pub use events::EventName;
pub mod profile;
pub mod template;
#[doc(hidden)]
pub use kurbo::{BezPath, PathEl, Point};
mod text;
pub use text::{
    FaceId, FillRule, GlyphBitmap, GlyphRun, IconLayer, Outline, PositionedGlyph, TextRenderMode,
};

/// A document-scoped arena key. Removing a node invalidates its generation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
pub struct NodeId {
    document: u64,
    key: DefaultKey,
}

impl NodeId {
    #[doc(hidden)]
    pub fn from_key(document: u64, key: DefaultKey) -> Self {
        Self { document, key }
    }

    #[doc(hidden)]
    pub fn key_for(self, document: u64) -> Option<DefaultKey> {
        (self.document == document).then_some(self.key)
    }
}

/// An axis-aligned rectangle in logical pixels, relative to the top left.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn is_empty(self) -> bool {
        self.width <= 0.0
            || self.height <= 0.0
            || !(self.x + self.width).is_finite()
            || !(self.y + self.height).is_finite()
    }

    pub fn intersect(self, other: Self) -> Self {
        if self.is_empty() || other.is_empty() {
            return Self::default();
        }
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        Self::new(
            x,
            y,
            ((self.x + self.width).min(other.x + other.width) - x).max(0.0),
            ((self.y + self.height).min(other.y + other.height) - y).max(0.0),
        )
    }
}

/// Straight-alpha sRGB color in RGBA order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color(pub [u8; 4]);

/// Tightly packed, top-to-bottom rows of straight-alpha sRGB RGBA8 texels.
#[derive(Debug)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl Image {
    pub fn from_rgba8(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, &'static str> {
        let len = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4));
        if width == 0 || height == 0 || len != Some(pixels.len()) {
            return Err("RGBA8 image requires nonzero dimensions and four bytes per pixel");
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// Source of a CSS background tile. Gradient coordinates are local to one tile.
#[derive(Clone, Debug)]
pub enum BackgroundSource {
    Image(Arc<Image>),
    Gradient(canvas::LinearGradient),
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub enum EdgeStyle {
    Solid,
    Dashed,
    Dotted,
    Wavy,
}

#[derive(Clone, Debug)]
pub enum PaintCommand {
    DrawGlyphRun {
        run: Arc<GlyphRun>,
        baseline: [f32; 2],
        color: Color,
        mode: TextRenderMode,
    },
    /// Map the path's coordinate box to the destination rectangle.
    FillPath(Rect, Outline, Color),
    FillRect(Rect, Color),
    /// Sides run clockwise from top, corners clockwise from top left.
    BoxEdges {
        rect: Rect,
        radii: [[f32; 2]; 4],
        widths: [f32; 4],
        colors: [Color; 4],
        styles: [EdgeStyle; 4],
    },

    /// Fill the border box outside its rounded inner edge. The enclosing rounded clip supplies the outer edge.
    RoundedBorder {
        rect: Rect,
        radius: f32,
        width: f32,
        color: Color,
    },
    /// Outer rounded shadow, in logical pixels, with the border box knocked out.
    BoxShadow {
        rect: Rect,
        radius: f32,
        offset: [f32; 2],
        blur: f32,
        color: Color,
    },
    /// Outer shadow of a box with independently sized elliptical corners (TL, TR, BR, BL).
    CornerShadow {
        rect: Rect,
        radii: [[f32; 2]; 4],
        offset: [f32; 2],
        blur: f32,
        color: Color,
    },
    /// Shape to blur and edge that clips (inset) or knocks out (outer) the result.
    SpreadShadow {
        edge: Rect,
        edge_radii: [[f32; 2]; 4],
        shape: Rect,
        shape_radii: [[f32; 2]; 4],
        blur: f32,
        inset: bool,
        color: Color,
    },
    GlyphShadow {
        run: Arc<GlyphRun>,
        baseline: [f32; 2],
        mode: TextRenderMode,
        color: Color,
        blur: f32,
    },
    /// A straight segment one device pixel wide after all transforms.
    Hairline {
        from: [f32; 2],
        to: [f32; 2],
        color: Color,
    },
    DrawImage(Rect, Arc<Image>),
    Background {
        area: Rect,
        tile: Rect,
        period: [f32; 2],
        source: BackgroundSource,
    },
    PaintRect(Rect, canvas::Paint),
    PaintPath(Outline, canvas::Paint),
    DrawTexture(Rect, canvas::ExternalTextureId),
    Group(canvas::CanvasGroup, Arc<[PaintCommand]>),
    PushClip(Rect),
    PopClip,
}

/// Commands paint back to front. Each push narrows the current clip until its matching pop.
#[derive(Clone, Debug)]
pub struct DisplayList {
    pub clear: Color,
    pub commands: Vec<PaintCommand>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn image_dimensions_must_match_rgba_bytes() {
        assert!(Image::from_rgba8(0, 1, vec![]).is_err());
        assert!(Image::from_rgba8(1, 2, vec![0; 4]).is_err());
        assert!(Image::from_rgba8(u32::MAX, u32::MAX, vec![]).is_err());
        assert!(Image::from_rgba8(1, 2, vec![0; 8]).is_ok());
    }
}
