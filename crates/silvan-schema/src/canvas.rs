//! Device-independent paints and scoped canvas commands.
use crate::{Color, Outline, Rect};
pub use kurbo::Affine;
use std::{
    hash::{Hash, Hasher},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorStop {
    pub offset: f32,
    pub color: Color,
}
fn validate_stops(stops: &[ColorStop]) -> Result<(), &'static str> {
    if stops.len() < 2
        || stops.iter().any(|s| !(0.0..=1.0).contains(&s.offset))
        || stops.windows(2).any(|s| s[0].offset > s[1].offset)
    {
        return Err("a gradient needs at least two ordered stops in [0, 1]");
    }
    Ok(())
}
#[derive(Clone, Debug)]
struct GradientData {
    projection: [f32; 3],
    stops: Vec<ColorStop>,
    srgb_interpolation: bool,
}
/// A clamped linear gradient in the local coordinate system of its draw.
#[derive(Clone, Debug)]
pub struct LinearGradient(Arc<GradientData>);
impl LinearGradient {
    pub fn new(
        start: [f32; 2],
        end: [f32; 2],
        stops: Vec<ColorStop>,
    ) -> Result<Self, &'static str> {
        let [dx, dy] = [end[0] - start[0], end[1] - start[1]];
        let len = dx * dx + dy * dy;
        let projection = [dx / len, dy / len, -(dx * start[0] + dy * start[1]) / len];
        if !len.is_finite() || !projection.iter().all(|p| p.is_finite()) {
            return Err("gradient endpoints must be distinct and finite");
        }
        Self::from_projection(projection, stops)
    }

    /// Construct a local-space gradient from its affine parameter t = ax + by + c.
    pub fn from_projection(
        projection: [f32; 3],
        stops: Vec<ColorStop>,
    ) -> Result<Self, &'static str> {
        if !projection.iter().all(|v| v.is_finite()) {
            return Err("nonfinite gradient projection");
        }
        validate_stops(&stops)?;
        Ok(Self(Arc::new(GradientData {
            projection,
            stops,
            srgb_interpolation: false,
        })))
    }
    /// Interpolate legacy CSS colors in premultiplied gamma-encoded sRGB.
    pub fn with_srgb_interpolation(mut self) -> Self {
        Arc::make_mut(&mut self.0).srgb_interpolation = true;
        self
    }
    pub fn srgb_interpolation(&self) -> bool {
        self.0.srgb_interpolation
    }
    pub fn stops(&self) -> &[ColorStop] {
        &self.0.stops
    }
    pub fn projection(&self) -> [f32; 3] {
        self.0.projection
    }
}
impl PartialEq for LinearGradient {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}
impl Eq for LinearGradient {}
impl Hash for LinearGradient {
    fn hash<H: Hasher>(&self, state: &mut H) {
        Arc::as_ptr(&self.0).hash(state)
    }
}
/// Circular, clamped gradient in local drawing coordinates.
#[derive(Clone, Debug)]
pub struct RadialGradient {
    center: [f32; 2],
    radius: f32,
    stops: Arc<[ColorStop]>,
}
impl RadialGradient {
    pub fn new(center: [f32; 2], radius: f32, stops: Vec<ColorStop>) -> Result<Self, &'static str> {
        if !center.iter().all(|c| c.is_finite())
            || !radius.is_finite()
            || radius <= 0.
            || !radius.recip().is_finite()
        {
            return Err("a radial gradient needs a finite center and positive finite radius");
        }
        validate_stops(&stops)?;
        Ok(Self {
            center,
            radius,
            stops: stops.into(),
        })
    }
    pub fn center(&self) -> [f32; 2] {
        self.center
    }
    pub fn radius(&self) -> f32 {
        self.radius
    }
    pub fn stops(&self) -> &[ColorStop] {
        &self.stops
    }
}
impl From<RadialGradient> for Paint {
    fn from(value: RadialGradient) -> Self {
        Self::Radial(value)
    }
}

#[derive(Clone, Debug)]
pub enum Paint {
    Solid(Color),
    Linear(LinearGradient),
    Radial(RadialGradient),
}
impl From<Color> for Paint {
    fn from(v: Color) -> Self {
        Self::Solid(v)
    }
}
impl From<LinearGradient> for Paint {
    fn from(v: LinearGradient) -> Self {
        Self::Linear(v)
    }
}
#[derive(Clone, Debug)]
pub enum ClipShape {
    Rect(Rect),
    Rounded(Rect, f32),
    Corners(Rect, [[f32; 2]; 4]),
    Path(Outline),
}
#[derive(Clone, Debug)]
pub enum CanvasGroup {
    Transform(Affine),
    /// Immutable recording with a conservative local extent, if known.
    Instance {
        transform: Affine,
        bounds: Option<Rect>,
    },
    /// Child units are logical window pixels around the transformed anchor.
    Screen([f32; 2]),
    Clip(ClipShape),
    Layer {
        opacity: f32,
    },
}
/// Preserve the anchor through camera, canvas fit and CSS transforms.
pub fn screen_transform(parent: Affine, anchor: [f32; 2]) -> Affine {
    let p = parent * kurbo::Point::new(anchor[0].into(), anchor[1].into());
    Affine::translate(p.to_vec2())
}

/// Portable identity of an application-produced GPU texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ExternalTextureId(u64);
impl ExternalTextureId {
    pub fn new() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Self(
            NEXT.try_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("texture IDs exhausted"),
        )
    }
}
impl Default for ExternalTextureId {
    fn default() -> Self {
        Self::new()
    }
}
