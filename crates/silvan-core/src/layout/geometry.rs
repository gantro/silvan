use crate::ComputedStyle;
use kurbo::{Affine, PathEl, Point, RoundedRect, Shape};
use silvan_schema::{
    Rect,
    canvas::{ClipShape, LinearGradient},
    css::{Property, Unit, Value},
};
use std::sync::Arc;

pub(super) fn length(v: &Value, extent: f32) -> f32 {
    match v {
        Value::Length(n, Unit::Percent) => n * extent,
        Value::Length(n, Unit::Px) => *n,
        Value::Calc { percent, px } => percent * extent + px,
        _ => 0.,
    }
}
pub(super) fn transform(style: &ComputedStyle, r: Rect) -> Affine {
    let Some(Value::List(ops)) = style.get(&Property::Transform) else {
        return Affine::IDENTITY;
    };
    around_center(transform_list(ops, r), r)
}
pub(crate) fn transform_list(ops: &[Value], r: Rect) -> Affine {
    let mut m = Affine::IDENTITY;
    for op in ops {
        m *= match op {
            Value::Translate(v) => Affine::translate((
                f64::from(length(&v[0], r.width)),
                f64::from(length(&v[1], r.height)),
            )),
            Value::Rotate(a) => Affine::rotate(f64::from(*a)),
            Value::Scale([x, y]) => Affine::scale_non_uniform(f64::from(*x), f64::from(*y)),
            _ => continue,
        };
    }
    m
}
pub(crate) fn around_center(m: Affine, r: Rect) -> Affine {
    let center = kurbo_rect(r).center().to_vec2();
    Affine::translate(center) * m * Affine::translate(-center)
}
pub(super) fn gradient(
    style: &ComputedStyle,
    r: Rect,
    current: silvan_schema::Color,
) -> Option<LinearGradient> {
    let (radians, stops) = match style.get(&Property::BackgroundImage)? {
        Value::Gradient { radians, stops } => (radians, stops.clone()),
        Value::GradientWithCurrentColor { radians, stops } => (
            radians,
            stops
                .iter()
                .map(|s| silvan_schema::canvas::ColorStop {
                    offset: s.offset,
                    color: s.color.unwrap_or(current),
                })
                .collect(),
        ),
        _ => return None,
    };
    let (dx, cos) = radians.sin_cos();
    let dy = -cos;
    let len = (dx.abs() * r.width + dy.abs() * r.height) * 0.5;
    let (x, y) = (r.x + r.width * 0.5, r.y + r.height * 0.5);
    LinearGradient::new(
        [x - dx * len, y - dy * len],
        [x + dx * len, y + dy * len],
        stops,
    )
    .ok()
    .map(LinearGradient::with_srgb_interpolation)
}
fn kurbo_rect(r: Rect) -> kurbo::Rect {
    kurbo::Rect::from_origin_size(
        (f64::from(r.x), f64::from(r.y)),
        (f64::from(r.width), f64::from(r.height)),
    )
}
fn from_kurbo(r: kurbo::Rect) -> Rect {
    Rect::new(
        r.x0 as f32,
        r.y0 as f32,
        r.width() as f32,
        r.height() as f32,
    )
}
pub(super) fn mapped(r: Rect, m: Affine) -> Rect {
    if m == Affine::IDENTITY {
        return r;
    }
    if r.is_empty() || !m.is_finite() || m.determinant() == 0. {
        return Rect::default();
    }
    from_kurbo(m.transform_rect_bbox(kurbo_rect(r)))
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Region {
    pub rect: Rect,
    pub radius: f32,
}
impl Region {
    pub fn new(rect: Rect, radius: f32) -> Self {
        Self {
            rect,
            radius: radius.min(rect.width * 0.5).min(rect.height * 0.5).max(0.),
        }
    }
    pub fn for_style(rect: Rect, style: &ComputedStyle) -> Self {
        Self::new(
            rect,
            style
                .get(&Property::BorderRadius)
                .map_or(0., |v| length(v, 0.)),
        )
    }
    pub fn clip(self) -> ClipShape {
        if self.radius > 0. {
            ClipShape::Rounded(self.rect, self.radius)
        } else {
            ClipShape::Rect(self.rect)
        }
    }
    pub fn contains(self, p: Point) -> bool {
        let r = kurbo_rect(self.rect);
        if !r.contains(p) {
            return false;
        }
        let k = f64::from(self.radius);
        let dx = p.x - p.x.clamp(r.x0 + k, r.x1 - k);
        let dy = p.y - p.y.clamp(r.y0 + k, r.y1 - k);
        dx * dx + dy * dy <= k * k
    }
    fn polygon(self, m: Affine) -> Vec<Point> {
        let r = kurbo_rect(self.rect);
        if self.radius == 0. {
            return vec![
                m * Point::new(r.x0, r.y0),
                m * Point::new(r.x1, r.y0),
                m * Point::new(r.x1, r.y1),
                m * Point::new(r.x0, r.y1),
            ];
        }
        let path = m * RoundedRect::from_rect(r, f64::from(self.radius)).to_path(0.01);
        let mut polygon = vec![];
        kurbo::flatten(path, 0.01, |el| {
            if let PathEl::MoveTo(p) | PathEl::LineTo(p) = el {
                polygon.push(p)
            }
        });
        polygon
    }
}
struct Mask {
    region: Region,
    inverse: Affine,
    polygon: Vec<Point>,
    parent: Option<Arc<Mask>>,
}
#[derive(Clone)]
pub(super) struct Space {
    pub world: Affine,
    pub clip_bounds: Rect,
    masks: Option<Arc<Mask>>,
}
impl Space {
    pub fn viewport(r: Rect) -> Self {
        Self {
            world: Affine::IDENTITY,
            clip_bounds: r,
            masks: None,
        }
    }
    pub fn transformed(&self, m: Affine) -> Self {
        Self {
            world: self.world * m,
            ..self.clone()
        }
    }
    pub fn clipped(&self, region: Region) -> Self {
        let mut next = self.clone();
        next.clip_bounds = next.clip_bounds.intersect(mapped(region.rect, self.world));
        let [a, b, c, d, _, _] = self.world.as_coeffs();
        if !next.clip_bounds.is_empty()
            && (region.radius > 0. || !((b == 0. && c == 0.) || (a == 0. && d == 0.)))
        {
            next.masks = Some(Arc::new(Mask {
                region,
                inverse: self.world.inverse(),
                polygon: region.polygon(self.world),
                parent: self.masks.clone(),
            }));
        }
        next
    }
    pub fn local(&self, point: [f32; 2]) -> Option<Point> {
        let p = self.world.inverse() * Point::new(point[0].into(), point[1].into());
        p.is_finite().then_some(p)
    }
    pub fn hit(&self, region: Region, p: [f32; 2]) -> bool {
        let point = Point::new(p[0].into(), p[1].into());
        kurbo_rect(self.clip_bounds).contains(point)
            && self.local(p).is_some_and(|p| region.contains(p))
            && std::iter::successors(self.masks.as_deref(), |m| m.parent.as_deref())
                .all(|m| m.region.contains(m.inverse * point))
    }
    pub fn visible(&self, region: Region) -> Rect {
        self.visible_in(region, Affine::IDENTITY)
    }
    // A text run keeps character offsets along its own baseline for AccessKit.
    pub fn visible_in(&self, region: Region, to_output: Affine) -> Rect {
        let bounds = mapped(region.rect, self.world);
        let clipped = bounds.intersect(self.clip_bounds);
        if clipped.is_empty()
            || (self.masks.is_none()
                && self.world == Affine::IDENTITY
                && (region.radius == 0. || bounds == clipped))
        {
            return mapped(clipped, to_output);
        }
        let mut poly = region.polygon(self.world);
        intersect_polygon(
            &mut poly,
            &Region::new(self.clip_bounds, 0.).polygon(Affine::IDENTITY),
        );
        for m in std::iter::successors(self.masks.as_deref(), |m| m.parent.as_deref()) {
            intersect_polygon(&mut poly, &m.polygon);
        }
        let Some(&p) = poly.first() else {
            return Rect::default();
        };
        let p = to_output * p;
        from_kurbo(
            poly.iter()
                .fold(kurbo::Rect::from_points(p, p), |r, &point| {
                    r.union_pt(to_output * point)
                }),
        )
    }
}

// Clip a convex subject against each oriented half-plane of a convex window.
// Reflections reverse winding. Work in window coordinates for nested transformed clips.
fn intersect_polygon(subject: &mut Vec<Point>, window: &[Point]) {
    let edges = window.iter().zip(window.iter().cycle().skip(1));
    let sign = edges
        .clone()
        .map(|(a, b)| a.to_vec2().cross(b.to_vec2()))
        .sum::<f64>()
        .signum();
    let mut scratch = vec![];
    for (&a, &b) in edges {
        let Some(&last) = subject.last() else { return };
        let side = |p: Point| (b - a).cross(p - a) * sign;
        let mut prev = last;
        let mut d = side(prev);
        scratch.clear();
        for &p in subject.iter() {
            let e = side(p);
            if (e >= 0.) != (d >= 0.) {
                scratch.push(prev.lerp(p, d / (d - e)));
            }
            if e >= 0. {
                scratch.push(p)
            }
            prev = p;
            d = e;
        }
        std::mem::swap(subject, &mut scratch);
    }
}
