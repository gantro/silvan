use crate::ComputedStyle;
use kurbo::{Affine, PathEl, Point};
use silvan_schema::{
    Rect,
    canvas::{ClipShape, LinearGradient},
    css::{Property, Value},
};
use std::sync::Arc;

pub(super) fn length(v: &Value, extent: f32) -> f32 {
    v.resolve_length(extent)
}
pub(super) fn transform(style: &ComputedStyle, r: Rect) -> Affine {
    let Some(Value::List(ops)) = style.get(&Property::Transform) else {
        return Affine::IDENTITY;
    };
    around_origin(transform_list(ops, r), r, style)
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
            Value::Matrix(m) => Affine::new(m.map(f64::from)),
            Value::Skew([x, y]) => {
                Affine::new([1., f64::from(*y).tan(), f64::from(*x).tan(), 1., 0., 0.])
            }
            Value::Scale([x, y]) => Affine::scale_non_uniform(f64::from(*x), f64::from(*y)),
            _ => continue,
        };
    }
    m
}
pub(crate) fn around_origin(m: Affine, r: Rect, s: &ComputedStyle) -> Affine {
    let center = match s.get(&Property::TransformOrigin) {
        Some(Value::List(v)) => kurbo::Vec2::new(
            f64::from(r.x + length(&v[0], r.width)),
            f64::from(r.y + length(&v[1], r.height)),
        ),
        _ => kurbo_rect(r).center().to_vec2(),
    };
    Affine::translate(center) * m * Affine::translate(-center)
}
pub(super) fn gradient(
    value: &Value,
    r: Rect,
    current: silvan_schema::Color,
) -> Option<LinearGradient> {
    let (radians, mut stops) = match value {
        Value::Gradient { radians, stops } => (*radians, stops.clone()),
        Value::GradientWithCurrentColor { radians, stops } => (
            *radians,
            stops
                .iter()
                .map(|s| silvan_schema::canvas::ColorStop {
                    offset: s.offset,
                    color: s.color.unwrap_or(current),
                })
                .collect(),
        ),
        Value::Function(name, args) if name == "linear-gradient" => {
            let mut groups = args.split(|v| *v == Value::Comma).peekable();
            let dir = *groups.peek()?;
            let mut radians = std::f32::consts::PI;
            if dir.first().and_then(Value::word) == Some("to") {
                let mut x = 0.;
                let mut y = 0.;
                for side in &dir[1..] {
                    match side.word()? {
                        "left" => x = -1.,
                        "right" => x = 1.,
                        "top" => y = 1.,
                        "bottom" => y = -1.,
                        _ => return None,
                    }
                }
                radians = (x * r.height).atan2(y * r.width);
                groups.next();
            } else if let [Value::Angle(a)] = dir {
                radians = *a;
                groups.next();
            } else if let [Value::Number(0.)] = dir {
                radians = 0.;
                groups.next();
            }
            let len = radians.sin().abs() * r.width + radians.cos().abs() * r.height;
            if len <= 0. {
                return None;
            }
            let mut stops = groups
                .map(|g| {
                    Some((
                        g[0].used_color(current)?,
                        g.get(1).map(|v| v.resolve_length(len) / len),
                    ))
                })
                .collect::<Option<Vec<_>>>()?;
            stops.first_mut()?.1.get_or_insert(0.);
            stops.last_mut()?.1.get_or_insert(1.);
            let mut last = 0;
            for i in 1..stops.len() {
                if let Some(v) = stops[i].1 {
                    let start = stops[last].1?;
                    let end = v.max(start);
                    for (j, stop) in stops[last + 1..=i].iter_mut().enumerate() {
                        stop.1 = Some(start + (end - start) * (j + 1) as f32 / (i - last) as f32);
                    }
                    last = i;
                }
            }
            (
                radians,
                stops
                    .into_iter()
                    .map(|(color, pos)| silvan_schema::canvas::ColorStop {
                        color,
                        offset: pos.unwrap(),
                    })
                    .collect(),
            )
        }
        _ => return None,
    };
    let (dx, cos) = radians.sin_cos();
    let dy = -cos;
    let len = (dx.abs() * r.width + dy.abs() * r.height) * 0.5;
    let (x, y) = (r.x + r.width * 0.5, r.y + r.height * 0.5);
    let lo = stops.first()?.offset.min(0.);
    let hi = stops.last()?.offset.max(1.);
    if lo < 0. || hi > 1. {
        for s in &mut stops {
            s.offset = (s.offset - lo) / (hi - lo);
        }
    }
    LinearGradient::new(
        [x + dx * len * (2. * lo - 1.), y + dy * len * (2. * lo - 1.)],
        [x + dx * len * (2. * hi - 1.), y + dy * len * (2. * hi - 1.)],
        stops,
    )
    .ok()
    .map(LinearGradient::with_srgb_interpolation)
}
pub(super) fn object_rect(s: &ComputedStyle, area: Rect, natural: [f32; 2]) -> Rect {
    let [w, h] = natural;
    if w <= 0. || h <= 0. || area.is_empty() {
        return area;
    }
    let sx = area.width / w;
    let sy = area.height / h;
    let scale = match s.word(Property::ObjectFit) {
        Some("cover") => sx.max(sy),
        Some("contain") => sx.min(sy),
        Some("scale-down") => sx.min(sy).min(1.),
        Some("none") => 1.,
        _ => return area,
    };
    let (w, h) = (w * scale, h * scale);
    let free = [area.width - w, area.height - h];
    let offset = match s.get(&Property::ObjectPosition) {
        Some(Value::List(v)) => {
            std::array::from_fn(|i| super::background::position(Some(&v[i]), free[i]))
        }
        _ => free.map(|f| f * 0.5),
    };
    Rect::new(area.x + offset[0], area.y + offset[1], w, h)
}
pub(crate) fn kurbo_rect(r: Rect) -> kurbo::Rect {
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
pub(crate) struct Region {
    pub rect: Rect,
    pub radius: f32,
    pub corners: [[f32; 2]; 4],
}
impl Region {
    pub fn new(rect: Rect, radius: f32) -> Self {
        Self::with_corners(rect, [[radius; 2]; 4])
    }
    pub fn with_corners(rect: Rect, mut corners: [[f32; 2]; 4]) -> Self {
        let mut scale = 1f32;
        for (a, b, axis, extent) in [
            (0, 1, 0, rect.width),
            (3, 2, 0, rect.width),
            (0, 3, 1, rect.height),
            (1, 2, 1, rect.height),
        ] {
            let sum = corners[a][axis] + corners[b][axis];
            if sum > 0. {
                scale = scale.min(extent.max(0.) / sum);
            }
        }
        for r in &mut corners {
            if r.contains(&0.) {
                *r = [0.; 2];
            } else {
                *r = r.map(|n| n * scale);
            }
        }
        Self {
            rect,
            radius: corners.iter().flatten().copied().fold(0., f32::max),
            corners,
        }
    }
    pub fn for_style(rect: Rect, style: &ComputedStyle) -> Self {
        use Property::*;
        Self::with_corners(
            rect,
            [
                BorderTopLeftRadius,
                BorderTopRightRadius,
                BorderBottomRightRadius,
                BorderBottomLeftRadius,
            ]
            .map(|p| match style.get(&p) {
                Some(Value::List(v)) => [length(&v[0], rect.width), length(&v[1], rect.height)],
                _ => [0.; 2],
            }),
        )
    }
    pub fn inset(self, rect: Rect) -> Self {
        let [left, top, right, bottom] = [
            rect.x - self.rect.x,
            rect.y - self.rect.y,
            self.rect.x + self.rect.width - rect.x - rect.width,
            self.rect.y + self.rect.height - rect.y - rect.height,
        ];
        let edges = [[left, top], [right, top], [right, bottom], [left, bottom]];
        Self::with_corners(
            rect,
            std::array::from_fn(|i| {
                std::array::from_fn(|j| {
                    if self.corners[i][j] == 0. {
                        0.
                    } else {
                        (self.corners[i][j] - edges[i][j]).max(0.)
                    }
                })
            }),
        )
    }
    pub fn clip(self) -> ClipShape {
        if self.radius == 0. {
            ClipShape::Rect(self.rect)
        } else if self.corners == [[self.radius; 2]; 4] {
            ClipShape::Rounded(self.rect, self.radius)
        } else {
            ClipShape::Corners(self.rect, self.corners)
        }
    }
    pub fn contains(self, p: Point) -> bool {
        let r = kurbo_rect(self.rect);
        if !r.contains(p) {
            return false;
        }
        for (i, (x, y)) in [
            (p.x - r.x0, p.y - r.y0),
            (r.x1 - p.x, p.y - r.y0),
            (r.x1 - p.x, r.y1 - p.y),
            (p.x - r.x0, r.y1 - p.y),
        ]
        .into_iter()
        .enumerate()
        {
            let [rx, ry] = self.corners[i].map(f64::from);
            if x < rx && y < ry && (1. - x / rx).powi(2) + (1. - y / ry).powi(2) > 1. {
                return false;
            }
        }
        true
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
        let mut path = kurbo::BezPath::new();
        // A quarter ellipse uses the standard tangent-matched cubic approximation.
        let k = 0.5522847498307936;
        for (i, (x, y, sx, sy)) in [
            (r.x0, r.y0, 1., 1.),
            (r.x1, r.y0, -1., 1.),
            (r.x1, r.y1, -1., -1.),
            (r.x0, r.y1, 1., -1.),
        ]
        .into_iter()
        .enumerate()
        {
            let [rx, ry] = self.corners[i].map(f64::from);
            let (a, b) = ((x, y + sy * ry), (x + sx * rx, y));
            let (ca, cb) = ((x, y + sy * ry * (1. - k)), (x + sx * rx * (1. - k), y));
            if i % 2 == 0 {
                if i == 0 {
                    path.move_to(a)
                } else {
                    path.line_to(a)
                }
                path.curve_to(ca, cb, b);
            } else {
                path.line_to(b);
                path.curve_to(cb, ca, a);
            }
        }
        path.close_path();
        let path = m * path;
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
