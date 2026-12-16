//! Classify the positive-area intersection of filled contours and clips.
//! Sweep vertical sections between changes in edge order. One interior
//! section per interval suffices even for disconnected or self-crossing fills.
use kurbo::{Affine, ParamCurve, ParamCurveExtrema, PathSeg, Point, Rect, common::solve_quadratic};
use silvan_schema::{FillRule, Outline};

#[derive(Default)]
pub struct Coverage {
    rules: Vec<FillRule>,
    edges: Vec<Edge>,
}

struct Edge {
    shape: usize,
    delta: i32,
    curve: Curve,
}

// Homogeneous Béziers permit exact elliptical corners as well as the
// ordinary lines, quadratics and cubics from a painted path.
#[derive(Clone, Copy, PartialEq)]
struct Curve {
    p: [Point; 4],
    w: [f64; 4],
    n: usize,
}
impl Curve {
    fn new(points: &[Point]) -> Self {
        let mut p = [Point::ORIGIN; 4];
        p[..points.len()].copy_from_slice(points);
        Self {
            p,
            w: [1.; 4],
            n: points.len() - 1,
        }
    }
    fn xy(&self, i: usize) -> Point {
        Point::new(self.p[i].x / self.w[i], self.p[i].y / self.w[i])
    }
    fn left(&self) -> Point {
        self.xy(0)
    }
    fn right(&self) -> Point {
        self.xy(self.n)
    }

    // de Casteljau subdivision, retaining the common endpoint exactly.
    fn split(self, t: f64) -> (Self, Self) {
        let mut a = self;
        let mut b = self;
        let mut c = self;
        for j in 1..=self.n {
            for i in 0..=self.n - j {
                c.p[i] = c.p[i].lerp(c.p[i + 1], t);
                c.w[i] = c.w[i] * (1. - t) + c.w[i + 1] * t;
            }
            a.p[j] = c.p[0];
            a.w[j] = c.w[0];
            b.p[self.n - j] = c.p[self.n - j];
            b.w[self.n - j] = c.w[self.n - j];
        }
        (a, b)
    }
    // Every stored curve runs left to right. Bisect the monotone x
    // polynomial, including near vertical tangents and repeated roots.
    fn parameter(&self, x: f64) -> f64 {
        let a = self.left().x;
        let b = self.right().x;
        if x <= a {
            return 0.;
        }
        if x >= b {
            return 1.;
        }
        if self.n == 1 {
            return (x - a) / (b - a);
        }
        let [p, q, r, s] = std::array::from_fn(|i| self.p[i].x - x * self.w[i]);
        let (mut lo, mut hi) = (0., 1.);
        for _ in 0..54 {
            let t = (lo + hi) * 0.5;
            let u = 1. - t;
            let dx = if self.n == 2 {
                u * u * p + 2. * u * t * q + t * t * r
            } else {
                u * u * u * p + 3. * u * t * (u * q + t * r) + t * t * t * s
            };
            if dx < 0. {
                lo = t;
            } else if dx > 0. {
                hi = t;
            } else {
                return t;
            }
        }
        (lo + hi) * 0.5
    }
    fn cut(self, x: f64) -> (Self, Self) {
        self.split(self.parameter(x))
    }
    fn restrict(mut self, lo: f64, hi: f64) -> Self {
        if lo > self.left().x {
            self = self.cut(lo).1;
        }
        if hi < self.right().x {
            self = self.cut(hi).0;
        }
        self
    }
    fn deviation(&self) -> f64 {
        let a = self.left();
        let d = self.right() - a;
        if d.x <= 0. {
            return 0.;
        }
        (1..self.n)
            .map(|i| ((self.xy(i) - a).cross(d) / d.x).abs())
            .fold(0., f64::max)
    }

    fn crossings(self, other: Self, events: &mut Vec<f64>) {
        let lo = self.left().x.max(other.left().x);
        let hi = self.right().x.min(other.right().x);
        if hi <= lo {
            return;
        }
        let range = |c: Self| {
            (0..=c.n)
                .map(|i| c.xy(i).y)
                .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| {
                    (a.min(v), b.max(v))
                })
        };
        let (a, b) = range(self);
        let (c, d) = range(other);
        if b <= c || d <= a {
            return;
        }
        let eps = 32. * f64::EPSILON * a.abs().max(b.abs()).max(c.abs()).max(d.abs()).max(1.);
        self.restrict(lo, hi)
            .isolate(other.restrict(lo, hi), eps, 0, events);
    }
    // Both curves span the same x interval. Their control hulls bound
    // vertical deviation from their chords. Refine only ambiguous spans.
    fn isolate(self, other: Self, eps: f64, depth: u8, events: &mut Vec<f64>) {
        // Parallel offsets and repeated contours can stay arbitrarily close
        // for their entire length. With a common x parameter, the Bernstein
        // coefficients of the y difference certify their relative order.
        if self.n == other.n
            && self.w == other.w
            && (0..=self.n).all(|i| self.p[i].x == other.p[i].x)
            && ((0..=self.n).all(|i| self.p[i].y <= other.p[i].y)
                || (0..=self.n).all(|i| self.p[i].y >= other.p[i].y))
        {
            return;
        }
        let a = self.left();
        let b = self.right();
        let l = a.y - other.left().y;
        let r = b.y - other.right().y;
        let error = self.deviation() + other.deviation();
        if l.min(r) > error || l.max(r) < -error {
            return;
        }
        let mid = a.x.midpoint(b.x);
        if error <= eps || depth >= 52 || mid <= a.x || mid >= b.x {
            if l * r < 0. {
                events.push(a.x + (b.x - a.x) * (l / (l - r)));
            } else if l.abs() <= eps {
                events.push(a.x);
            } else if r.abs() <= eps {
                events.push(b.x);
            }
            return;
        }
        let (a, b) = self.cut(mid);
        let (c, d) = other.cut(mid);
        a.isolate(c, eps, depth + 1, events);
        b.isolate(d, eps, depth + 1, events);
    }
}

impl Coverage {
    fn push(&mut self, mut curve: Curve) {
        let a = curve.left();
        let b = curve.right();
        if a.x == b.x || !a.is_finite() || !b.is_finite() {
            return;
        }
        let delta = if a.x < b.x {
            1
        } else {
            curve.p[..=curve.n].reverse();
            curve.w[..=curve.n].reverse();
            -1
        };
        self.edges.push(Edge {
            shape: self.rules.len() - 1,
            delta,
            curve,
        });
    }
    pub fn path(&mut self, path: &Outline, m: Affine) {
        self.rules.push(path.rule());
        for seg in path.curves().segments() {
            let seg = m * seg;
            for range in seg.extrema_ranges() {
                self.push(match seg.subsegment(range) {
                    PathSeg::Line(l) => Curve::new(&[l.p0, l.p1]),
                    PathSeg::Quad(q) => Curve::new(&[q.p0, q.p1, q.p2]),
                    PathSeg::Cubic(c) => Curve::new(&[c.p0, c.p1, c.p2, c.p3]),
                });
            }
        }
    }
    pub fn rect(&mut self, r: Rect, corners: [[f32; 2]; 4], m: Affine) {
        self.rules.push(FillRule::NonZero);
        if !r.is_finite() || r.width() <= 0. || r.height() <= 0. {
            return;
        }
        let pts = [
            (r.x0, r.y0, 1., 1.),
            (r.x1, r.y0, -1., 1.),
            (r.x1, r.y1, -1., -1.),
            (r.x0, r.y1, 1., -1.),
        ];
        let mut prev = m * Point::new(r.x0, r.y1 - f64::from(corners[3][1]));
        for (i, (x, y, sx, sy)) in pts.into_iter().enumerate() {
            let [rx, ry] = corners[i].map(f64::from);
            let mut a = m * Point::new(x, y + sy * ry);
            let mut b = m * Point::new(x + sx * rx, y);
            if i % 2 == 1 {
                std::mem::swap(&mut a, &mut b);
            }
            self.push(Curve::new(&[prev, a]));
            prev = b;
            if rx <= 0. || ry <= 0. {
                continue;
            }
            let p = m * Point::new(x, y);
            let w = std::f64::consts::FRAC_1_SQRT_2;
            let mut arc = Curve::new(&[a, Point::new(p.x * w, p.y * w), b]);
            arc.w[1] = w;
            // Roots of X'W - XW' for the rational quadratic.
            let u = w * (p.x - a.x);
            let v = b.x - a.x;
            let z = w * (b.x - p.x);
            if let Some(t) = solve_quadratic(u, v - 2. * u, u - v + z)
                .into_iter()
                .find(|t| *t > 0. && *t < 1.)
            {
                let (first, last) = arc.split(t);
                self.push(first);
                self.push(last);
            } else {
                self.push(arc);
            }
        }
    }

    pub fn matches(&self, window: Rect, enclosed: bool) -> bool {
        let mut events = vec![window.x0, window.x1];
        let borders = [window.y0, window.y1]
            .map(|y| Curve::new(&[Point::new(window.x0, y), Point::new(window.x1, y)]));
        for (i, edge) in self.edges.iter().enumerate() {
            let c = edge.curve;
            events.extend([c.left().x, c.right().x]);
            for border in borders {
                c.crossings(border, &mut events);
            }
            for other in &self.edges[..i] {
                c.crossings(other.curve, &mut events);
            }
        }
        events.sort_unstable_by(f64::total_cmp);
        let mut section = Vec::new();
        let mut counts = vec![0i32; self.rules.len()];
        let mut inside = false;
        for pair in events.windows(2) {
            let x = pair[0].midpoint(pair[1]);
            if x <= pair[0] || x >= pair[1] {
                continue;
            }
            let in_x = x >= window.x0 && x <= window.x1;
            if !enclosed && !in_x {
                continue;
            }
            section.clear();
            for e in &self.edges {
                let c = e.curve;
                if c.left().x < x && x < c.right().x {
                    let y = c.cut(x).0.right().y;
                    section.push((y, e.shape, e.delta));
                }
            }
            section.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            counts.fill(0);
            for spans in section.windows(2) {
                let (lo, i, delta) = spans[0];
                counts[i] += delta;
                let hi = spans[1].0;
                if hi <= lo
                    || !counts.iter().zip(&self.rules).all(|(&n, rule)| match rule {
                        FillRule::EvenOdd => n % 2 != 0,
                        FillRule::NonZero => n != 0,
                    })
                {
                    continue;
                }
                if enclosed && (!in_x || lo < window.y0 || hi > window.y1) {
                    return false;
                }
                if in_x && hi > window.y0 && lo < window.y1 {
                    if !enclosed {
                        return true;
                    }
                    inside = true;
                }
            }
        }
        inside
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::{BezPath, fill_path};

    #[test]
    fn clipped_quadratics_have_a_lens_between_two_crossings() {
        let mut c = Coverage::default();
        for s in ["M0 0 Q5 10 10 0 Z", "M0 9 Q5 -1 10 9 Z"] {
            let path = fill_path(&BezPath::from_svg(s).unwrap(), FillRule::NonZero).unwrap();
            c.path(&path, Affine::IDENTITY);
        }
        assert!(c.matches(Rect::new(3., 4., 7., 5.), true));
        assert!(c.matches(Rect::new(3., 4., 4., 5.), false));
        assert!(!c.matches(Rect::new(0., 0., 3., 10.), false));
        assert!(!c.matches(Rect::new(4., 4., 6., 5.), true));
    }

    #[test]
    fn sheared_ellipse_includes_only_the_rounded_area() {
        let mut c = Coverage::default();
        c.rect(
            Rect::new(-10., -5., 10., 5.),
            [[10., 5.]; 4],
            Affine::new([1., 0., 2., -1., 0., 0.]),
        );
        let strip = |x| Rect::new(x, -10., x + 0.01, 10.);
        // max x = sqrt(10² + (2 × 5)²).
        assert!(c.matches(strip(14.14), false));
        assert!(!c.matches(strip(14.15), false));
        assert!(c.matches(Rect::new(-14.15, -5., 14.15, 5.), true));
    }
}
