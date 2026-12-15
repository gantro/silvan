use super::{Affine, CanvasGroup, ClipShape, Paint};
use crate::layout::geometry::Region;
use kurbo::Point;
use silvan_vector::path::{checked_inverse, hit_test_with_tolerance};
use std::sync::Arc;

#[derive(Default)]
pub struct HitRegions(Vec<Hit>);
enum Hit {
    Shape(u64, ClipShape),
    Group(CanvasGroup, Arc<HitRegions>),
}

fn contains(shape: &ClipShape, transform: Affine, point: Point, tolerance: f64) -> bool {
    let region = match shape {
        ClipShape::Path(path) => return hit_test_with_tolerance(path, transform, point, tolerance),
        ClipShape::Rect(r) => Region::new(*r, 0.),
        ClipShape::Rounded(r, radius) => Region::new(*r, *radius),
        ClipShape::Corners(r, corners) => Region::with_corners(*r, *corners),
    };
    checked_inverse(transform).is_some_and(|inverse| region.contains(inverse * point))
}

impl HitRegions {
    pub(super) fn record(&mut self, key: u64, shape: ClipShape, paint: &Paint) {
        let visible = match paint {
            Paint::Solid(c) => c.0[3] != 0,
            Paint::Radial(g) => g.stops().iter().any(|s| s.color.0[3] != 0),
            Paint::Linear(g) => g.stops().iter().any(|s| s.color.0[3] != 0),
        };
        if visible {
            self.0.push(Hit::Shape(key, shape));
        }
    }
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn group(&mut self, group: &CanvasGroup, children: Arc<Self>) {
        if !children.0.is_empty()
            && !matches!(group, CanvasGroup::Layer { opacity } if !opacity.is_finite() || *opacity <= 0.)
        {
            self.0.push(Hit::Group(group.clone(), children));
        }
    }
    /// Frontmost eligible key. The transform ends in logical window pixels.
    /// Tolerance expands outline edges in that space, never rectangles or clips.
    pub fn pick(
        &self,
        drawing_to_window: Affine,
        position: [f32; 2],
        tolerance: f32,
    ) -> Option<u64> {
        if !tolerance.is_finite() || tolerance < 0. || !position.iter().all(|v| v.is_finite()) {
            return None;
        }
        self.find(
            drawing_to_window,
            Point::new(position[0].into(), position[1].into()),
            tolerance.into(),
        )
    }
    fn find(&self, transform: Affine, point: Point, tolerance: f64) -> Option<u64> {
        checked_inverse(transform)?;
        self.0.iter().rev().find_map(|hit| match hit {
            Hit::Shape(key, shape) => contains(shape, transform, point, tolerance).then_some(*key),
            Hit::Group(group, children) => {
                let next = match group {
                    CanvasGroup::Transform(local)
                    | CanvasGroup::Instance {
                        transform: local, ..
                    } => transform * *local,
                    CanvasGroup::Screen(anchor) => {
                        silvan_schema::canvas::screen_transform(transform, *anchor)
                    }
                    CanvasGroup::Clip(clip) if !contains(clip, transform, point, 0.) => {
                        return None;
                    }
                    _ => transform,
                };
                children.find(next, point, tolerance)
            }
        })
    }
}
