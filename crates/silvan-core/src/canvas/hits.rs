use super::{Affine, CanvasGroup, ClipShape, Paint};
use crate::layout::geometry::Region;
use kurbo::Point;
use silvan_vector::path::{checked_inverse, hit_test_with_tolerance};
use std::sync::{Arc, OnceLock};

#[derive(Default)]
pub struct HitRegions {
    entries: Vec<Hit>,
    blocks: OnceLock<Box<[Option<kurbo::Rect>]>>,
}
const BLOCK: usize = 16;
const INDEX_THRESHOLD: usize = 128;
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
            self.entries.push(Hit::Shape(key, shape));
        }
    }
    pub(super) fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub(super) fn group(&mut self, group: &CanvasGroup, children: Arc<Self>) {
        if !children.entries.is_empty()
            && !matches!(group, CanvasGroup::Layer { opacity } if !opacity.is_finite() || *opacity <= 0.)
        {
            self.entries.push(Hit::Group(group.clone(), children));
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
        let inverse = checked_inverse(transform)?;
        // Group bounds are in their own spaces. A mixed block must be searched
        // exactly, as must slop measured in window pixels under shear.
        if self.entries.len() < INDEX_THRESHOLD || tolerance != 0. {
            return Self::scan(&self.entries, transform, point, tolerance);
        }
        let p = inverse * point;
        let blocks = self
            .blocks
            .get_or_init(|| self.entries.chunks(BLOCK).map(block_bounds).collect());
        self.entries
            .chunks(BLOCK)
            .zip(blocks.iter())
            .rev()
            .find_map(|(hits, bounds)| {
                if bounds.is_some_and(|b| p.x < b.x0 || p.x > b.x1 || p.y < b.y0 || p.y > b.y1) {
                    return None;
                }
                Self::scan(hits, transform, point, tolerance)
            })
    }
    fn scan(entries: &[Hit], transform: Affine, point: Point, tolerance: f64) -> Option<u64> {
        entries.iter().rev().find_map(|hit| match hit {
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

// Index consecutive paint ranges. Reordering by coordinate would change
// which overlapping shape wins. Only immutable recordings can be queried.
fn block_bounds(hits: &[Hit]) -> Option<kurbo::Rect> {
    let mut bounds: Option<kurbo::Rect> = None;
    for hit in hits {
        let Hit::Shape(_, shape) = hit else {
            return None;
        };
        let rect = match shape {
            ClipShape::Path(p) => p.control_box(),
            ClipShape::Rect(r) | ClipShape::Rounded(r, _) | ClipShape::Corners(r, _) => {
                crate::layout::geometry::kurbo_rect(*r)
            }
        };
        if !rect.is_finite() {
            return None;
        }
        bounds = Some(bounds.map_or(rect, |b| b.union(rect)));
    }
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;
    use silvan_schema::{BezPath, Color, FillRule, Outline, Rect};

    #[test]
    fn index_preserves_exhaustive_order_holes_and_group_clips() {
        let mut canvas = crate::canvas::Canvas::new();
        let ink = Color([255; 4]);
        // The caller's viewport does not have to be the path's extent.
        let shape = Outline::new(
            BezPath::from_svg("M0 0H40V40H0Z M10 10H30V30H10Z").unwrap(),
            Rect::new(10., 10., 5., 5.),
            FillRule::EvenOdd,
        )
        .unwrap();
        for i in 0..257 {
            canvas.fill_rect_region(
                i,
                Rect::new((i % 16) as f32 * 5., (i / 16) as f32 * 4., 7., 7.),
                ink,
            );
        }
        canvas.fill_region(300, &shape, ink);
        canvas.clipped(ClipShape::Rect(Rect::new(35., 35., 3., 3.)), |c| {
            c.fill_region(301, &shape, ink)
        });
        let (_, hits) = canvas.finish_with_hits();
        assert!(hits.blocks.get().is_none());
        assert_eq!(hits.pick(Affine::IDENTITY, [36., 36.], 0.), Some(301));
        assert_eq!(hits.pick(Affine::IDENTITY, [39., 39.], 0.), Some(300));
        let blocks = hits.blocks.get().unwrap();
        assert_eq!(blocks.len(), 259_usize.div_ceil(BLOCK));
        assert!(blocks.last().unwrap().is_none());
        assert!(blocks[0].is_some());
        for t in [
            Affine::IDENTITY,
            Affine::new([-1.5, 0.25, 0.5, 2., 120., 15.]),
        ] {
            for i in 0..1500 {
                let point =
                    t * Point::new(f64::from(i * 71 % 103) - 10., f64::from(i * 31 % 89) - 8.);
                let p = [point.x as f32, point.y as f32];
                assert_eq!(
                    hits.pick(t, p, 0.),
                    HitRegions::scan(&hits.entries, t, point, 0.)
                );
            }
        }
        assert!(std::ptr::eq(blocks, hits.blocks.get().unwrap()));
        assert_eq!(hits.pick(Affine::scale(0.), [1., 1.], 0.), None);
        assert_eq!(hits.pick(Affine::IDENTITY, [-1., 0.], 1.5), Some(300));
    }
}
