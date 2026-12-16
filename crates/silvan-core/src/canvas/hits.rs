use super::{Affine, CanvasGroup, ClipShape, Paint};
use crate::layout::geometry::{Region, kurbo_rect};
use kurbo::{Point, Rect};
use silvan_vector::coverage::Coverage;
use silvan_vector::path::{checked_inverse, hit_test_with_tolerance};
use std::sync::{Arc, OnceLock};

#[derive(Default)]
pub struct HitRegions {
    entries: Vec<Hit>,
    blocks: OnceLock<Box<[Option<Rect>]>>,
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
        let query = Query::point(position, tolerance, false)?;
        self.walk(drawing_to_window, query, &mut Vec::new(), &mut Some)
    }

    /// All hits at the requested tolerance for cycling, front to back. Each matching occurrence is
    /// returned, so two instances of one recording may repeat a key.
    pub fn pick_all(&self, transform: Affine, position: [f32; 2], tolerance: f32) -> Vec<u64> {
        self.collect(transform, Query::point(position, tolerance, false))
    }

    /// Conservative control-box candidates in the same order. This may
    /// include holes and points outside curves. Point clips remain exact.
    pub fn pick_candidates(
        &self,
        transform: Affine,
        position: [f32; 2],
        tolerance: f32,
    ) -> Vec<u64> {
        self.collect(transform, Query::point(position, tolerance, true))
    }

    /// Query an axis-aligned window in logical pixels. Tests each instance
    /// independently against its recorded clips, ignoring paint occlusion.
    pub fn query_rect(
        &self,
        transform: Affine,
        rect: silvan_schema::Rect,
        policy: Marquee,
    ) -> Vec<u64> {
        self.collect(
            transform,
            (!rect.is_empty()).then(|| Query::Area(kurbo_rect(rect), policy)),
        )
    }
    fn collect(&self, transform: Affine, query: Option<Query>) -> Vec<u64> {
        let mut keys = Vec::new();
        if let Some(query) = query {
            self.walk(transform, query, &mut Vec::new(), &mut |key| {
                keys.push(key);
                None
            });
        }
        keys
    }

    /// Prewarm this recording's index. Returns the retained block allocation
    /// in bytes, excluding child recordings (which may be shared).
    pub fn prepare_index(&self) -> usize {
        self.index().map_or(0, std::mem::size_of_val)
    }
    fn index(&self) -> Option<&[Option<Rect>]> {
        if self.entries.len() < INDEX_THRESHOLD {
            return None;
        }
        Some(
            self.blocks
                .get_or_init(|| self.entries.chunks(BLOCK).map(block_bounds).collect()),
        )
    }

    fn walk<'a>(
        &'a self,
        transform: Affine,
        query: Query,
        clips: &mut Vec<(&'a ClipShape, Affine)>,
        visit: &mut impl FnMut(u64) -> Option<u64>,
    ) -> Option<u64> {
        let inverse = checked_inverse(transform)?;
        let local = query.local_bounds(inverse);
        let blocks = self.index();
        for (i, entries) in self.entries.chunks(BLOCK).enumerate().rev() {
            if blocks.is_some_and(|b| b[i].is_some_and(|r| disjoint(r, local))) {
                continue;
            }
            for hit in entries.iter().rev() {
                match hit {
                    Hit::Shape(key, shape) => {
                        if !disjoint(bounds(shape), local)
                            && query.matches(shape, transform, clips)
                            && let Some(key) = visit(*key)
                        {
                            return Some(key);
                        }
                    }
                    Hit::Group(group, children) => {
                        let next = match group {
                            CanvasGroup::Transform(m)
                            | CanvasGroup::Instance { transform: m, .. } => transform * *m,
                            CanvasGroup::Screen(anchor) => {
                                silvan_schema::canvas::screen_transform(transform, *anchor)
                            }
                            CanvasGroup::Clip(clip) => {
                                match query {
                                    Query::Point(p, _, _) if !contains(clip, transform, p, 0.) => {
                                        continue;
                                    }
                                    Query::Area(..) if disjoint(bounds(clip), local) => continue,
                                    Query::Area(..) => clips.push((clip, transform)),
                                    _ => {}
                                }
                                transform
                            }
                            CanvasGroup::Layer { .. } => transform,
                        };
                        let found = children.walk(next, query, clips, visit);
                        if matches!((query, group), (Query::Area(..), CanvasGroup::Clip(_))) {
                            clips.pop();
                        }
                        if found.is_some() {
                            return found;
                        }
                    }
                }
            }
        }
        None
    }
}

/// A crossing requires positive area. Tangency alone is not a crossing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marquee {
    /// Broad phase only. Conservative with respect to transformed clips and holes.
    Bounds,
    /// All visible fill inside the window, including coincident edges.
    Enclosed,
    /// Any visible fill inside the window.
    Crossing,
}
impl Marquee {
    /// Conventional CAD selection from the horizontal direction of a drag.
    pub fn from_drag(start_x: f32, end_x: f32) -> Self {
        if end_x < start_x {
            Self::Crossing
        } else {
            Self::Enclosed
        }
    }
}

#[derive(Clone, Copy)]
enum Query {
    Point(Point, f64, bool),
    Area(Rect, Marquee),
}
impl Query {
    fn point([x, y]: [f32; 2], tolerance: f32, bounds_only: bool) -> Option<Self> {
        (x.is_finite() && y.is_finite() && tolerance.is_finite() && tolerance >= 0.).then_some(
            Self::Point(
                Point::new(x.into(), y.into()),
                tolerance.into(),
                bounds_only,
            ),
        )
    }
    fn local_bounds(self, inverse: Affine) -> Rect {
        let window = match self {
            Self::Point(p, 0., _) => {
                let q = inverse * p;
                return Rect::from_points(q, q);
            }
            Self::Point(p, t, _) => Rect::new(p.x - t, p.y - t, p.x + t, p.y + t),
            Self::Area(r, _) => r,
        };
        // Transform all four corners of the enclosing square. A single
        // inverse scale factor loses hits under non-uniform scale and shear.
        let r = inverse.transform_rect_bbox(window);
        let [a, b, c, d, e, f] = inverse.as_coeffs().map(f64::abs);
        let x = window.x0.abs().max(window.x1.abs());
        let y = window.y0.abs().max(window.y1.abs());
        let pad = 16. * f64::EPSILON * (a * x + c * y + e).max(b * x + d * y + f).max(1.);
        if !pad.is_finite() || !r.is_finite() {
            return Rect::new(-f64::MAX, -f64::MAX, f64::MAX, f64::MAX);
        }
        r.inflate(pad, pad)
    }
    fn matches(self, shape: &ClipShape, m: Affine, clips: &[(&ClipShape, Affine)]) -> bool {
        match self {
            Self::Point(p, t, broad) => broad || contains(shape, m, p, t),
            Self::Area(_, Marquee::Bounds) => true,
            Self::Area(r, policy) => {
                let mut fill = Coverage::default();
                for (shape, m) in std::iter::once((shape, m)).chain(clips.iter().copied()) {
                    let region = match shape {
                        ClipShape::Path(p) => {
                            fill.path(p, m);
                            continue;
                        }
                        ClipShape::Rect(r) => Region::new(*r, 0.),
                        ClipShape::Rounded(r, k) => Region::new(*r, *k),
                        ClipShape::Corners(r, c) => Region::with_corners(*r, *c),
                    };
                    fill.rect(kurbo_rect(region.rect), region.corners, m);
                }
                fill.matches(r, policy == Marquee::Enclosed)
            }
        }
    }
}

fn disjoint(a: Rect, b: Rect) -> bool {
    a.x1 < b.x0 || a.x0 > b.x1 || a.y1 < b.y0 || a.y0 > b.y1
}
fn bounds(shape: &ClipShape) -> Rect {
    match shape {
        ClipShape::Path(p) => p.control_box(),
        ClipShape::Rect(r) | ClipShape::Rounded(r, _) | ClipShape::Corners(r, _) => kurbo_rect(*r),
    }
}

// Index consecutive paint ranges. Reordering by coordinate would change
// which overlapping shape wins. Only immutable recordings can be queried.
fn block_bounds(hits: &[Hit]) -> Option<Rect> {
    let mut block: Option<Rect> = None;
    for hit in hits {
        let Hit::Shape(_, shape) = hit else {
            return None;
        };
        let rect = bounds(shape);
        if !rect.is_finite() {
            return None;
        }
        block = Some(block.map_or(rect, |b| b.union(rect)));
    }
    block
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
                let tolerance = [0., 3., 6.][i % 3];
                let i = i as i32;
                let point =
                    t * Point::new(f64::from(i * 71 % 103) - 10., f64::from(i * 31 % 89) - 8.);
                let p = [point.x as f32, point.y as f32];
                assert_eq!(
                    hits.pick(t, p, tolerance),
                    hits.entries.iter().rev().find_map(|h| match h {
                        Hit::Shape(k, s) => contains(s, t, point, tolerance.into()).then_some(*k),
                        Hit::Group(CanvasGroup::Clip(c), children) if contains(c, t, point, 0.) =>
                            children.pick(t, p, tolerance),
                        _ => None,
                    })
                );
            }
        }
        assert!(std::ptr::eq(blocks, hits.blocks.get().unwrap()));
        let pointer = blocks.as_ptr();
        for i in 0..1000 {
            let m = Affine::translate((f64::from(i), 0.));
            assert_eq!(hits.pick(m, [36. + i as f32, 36.], 3.), Some(301));
            assert_eq!(hits.index().unwrap().as_ptr(), pointer);
        }
        assert_eq!(hits.pick(Affine::scale(0.), [1., 1.], 0.), None);
        assert_eq!(hits.pick(Affine::IDENTITY, [-1., 0.], 1.5), Some(300));
    }
}
