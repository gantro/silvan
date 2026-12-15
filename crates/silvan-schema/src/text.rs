use crate::Rect;
use kurbo::BezPath;
use std::{
    hash::{Hash, Hasher},
    sync::Arc,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FillRule {
    NonZero,
    EvenOdd,
}

#[derive(Debug)]
struct PathData {
    layers: Box<[IconLayer]>,
    curves: BezPath,
    control_box: kurbo::Rect,
    bounds: Rect,
    rule: FillRule,
    bands: Option<&'static [[f32; 4]]>,
}

/// One host-prepared SVG fill or expanded stroke, in viewBox coordinates.
#[derive(Clone, Debug)]
pub struct IconLayer {
    pub outline: Outline,
    /// An absent paint takes the instance's current color.
    pub paint: Option<crate::canvas::Paint>,
}

/// Immutable path identity. Clones share geometry, its coordinate box and its fill rule.
#[derive(Clone, Debug)]
pub struct Outline(Arc<PathData>);

impl Outline {
    pub fn new(curves: BezPath, bounds: Rect, rule: FillRule) -> Result<Self, &'static str> {
        if bounds.is_empty() || !curves.is_finite() {
            return Err("path requires finite coordinates and a positive coordinate box");
        }
        Ok(Self(Arc::new(PathData {
            control_box: curves.control_box(),
            curves,
            bounds,
            rule,
            bands: None,
            layers: Box::default(),
        })))
    }
    /// Construct geometry validated and encoded by the host compiler.
    #[doc(hidden)]
    pub fn from_compiled(
        elements: &[kurbo::PathEl],
        bounds: Rect,
        rule: FillRule,
        bands: &'static [[f32; 4]],
    ) -> Self {
        assert!(!bands.is_empty(), "compiled paths require a Slug header");
        let curves = BezPath::from_vec(elements.to_vec());
        Self(Arc::new(PathData {
            control_box: curves.control_box(),
            curves,
            bounds,
            rule,
            bands: Some(bands),
            layers: Box::default(),
        }))
    }

    #[doc(hidden)]
    pub fn from_layers(bounds: Rect, layers: Vec<IconLayer>) -> Self {
        Self(Arc::new(PathData {
            control_box: kurbo::Rect::ZERO,
            curves: BezPath::new(),
            rule: FillRule::NonZero,
            bounds,
            layers: layers.into(),
            bands: None,
        }))
    }
    pub fn layers(&self) -> &[IconLayer] {
        &self.0.layers
    }

    /// Host-encoded Slug geometry, when this outline came from a compiled asset.
    pub fn slug_bands(&self) -> Option<&'static [[f32; 4]]> {
        self.0.bands
    }
    /// Conservative double-precision bounds of the curve control points.
    /// The coordinate box supplied to the constructor may be a different viewport.
    pub fn control_box(&self) -> kurbo::Rect {
        self.0.control_box
    }
    pub fn curves(&self) -> &BezPath {
        &self.0.curves
    }
    pub fn bounds(&self) -> Rect {
        self.0.bounds
    }
    pub fn rule(&self) -> FillRule {
        self.0.rule
    }
}
impl PartialEq for Outline {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for Outline {}
impl Hash for Outline {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextRenderMode {
    /// Use the available outline provider. With both enabled, apply the
    /// qualified size and orientation policy during device preparation.
    Auto,
    Raster,
    Slug,
}

/// A decoded straight-alpha sRGB strike and its baseline-relative box in ems.
#[derive(Clone, Debug)]
pub struct GlyphBitmap(Arc<(crate::Image, Rect)>);
impl GlyphBitmap {
    pub fn new(image: crate::Image, bounds: Rect) -> Self {
        Self(Arc::new((image, bounds)))
    }
    pub fn image(&self) -> &crate::Image {
        &self.0.0
    }
    pub fn bounds(&self) -> Rect {
        self.0.1
    }
}
impl PartialEq for GlyphBitmap {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for GlyphBitmap {}
impl Hash for GlyphBitmap {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state);
    }
}

#[derive(Debug, Clone)]
pub struct PositionedGlyph {
    pub id: u32,
    /// UTF-8 byte offset into the shaped source.
    pub cluster: u32,
    /// Logical origin relative to the run baseline, with y increasing downwards.
    pub origin: [f32; 2],
    pub advance: [f32; 2],
    /// Unscaled geometry in em units. Spacing glyphs have no ink.
    pub outline: Option<Outline>,
    /// Embedded strike in its original colors, positioned from the same origin.
    pub bitmap: Option<GlyphBitmap>,
}

/// Identity of the registered font face, shared by all its variation instances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FaceId(pub u64);

#[derive(Debug, Clone)]
pub struct GlyphRun {
    pub face: FaceId,
    pub rtl: bool,
    pub glyphs: Vec<PositionedGlyph>,
    pub size: f32,
    pub advance: [f32; 2],
    pub ascent: f32,
    pub descent: f32,
}
