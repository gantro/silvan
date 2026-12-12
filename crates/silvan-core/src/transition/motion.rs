use super::*;
use silvan_schema::css::Unit;

#[derive(Clone, PartialEq)]
pub(super) enum Motion {
    List(Vec<Value>),
    Matrix(Affine),
}

impl Motion {
    pub fn from_style(style: &ComputedStyle) -> Self {
        Self::List(match style.get(&Property::Transform) {
            Some(Value::List(v)) => v.clone(),
            _ => vec![],
        })
    }
    pub fn matrix(&self, r: Rect) -> Affine {
        match self {
            Self::List(v) => geometry::transform_list(v, r),
            Self::Matrix(m) => *m,
        }
    }
    pub fn interpolate(&self, other: &Self, t: f32, r: Rect) -> Self {
        if t == 0. {
            return self.clone();
        }
        if t == 1. {
            return other.clone();
        }
        if let (Self::List(a), Self::List(b)) = (self, other) {
            let list = (0..a.len().max(b.len()))
                .map(|i| interpolate_op(a.get(i), b.get(i), t, r))
                .collect::<Option<_>>();
            if let Some(ops) = list {
                return Self::List(ops);
            }
        }
        Self::Matrix(interpolate_matrix(
            self.matrix(r),
            other.matrix(r),
            f64::from(t),
        ))
    }
}
fn interpolate_op(a: Option<&Value>, b: Option<&Value>, t: f32, r: Rect) -> Option<Value> {
    let lerp = |x: f32, y: f32| x + (y - x) * t;
    let op = a.or(b)?;
    match op {
        Value::Rotate(_) => {
            let angle = |v: Option<&Value>| match v {
                Some(Value::Rotate(a)) => Some(*a),
                None => Some(0.),
                _ => None,
            };
            Some(Value::Rotate(lerp(angle(a)?, angle(b)?)))
        }
        Value::Skew(_) => {
            let skew = |v: Option<&Value>| match v {
                Some(Value::Skew(s)) => Some(*s),
                None => Some([0.; 2]),
                _ => None,
            };
            let (a, b) = (skew(a)?, skew(b)?);
            Some(Value::Skew([lerp(a[0], b[0]), lerp(a[1], b[1])]))
        }
        Value::Scale(_) => {
            let scale = |v: Option<&Value>| match v {
                Some(Value::Scale(s)) => Some(*s),
                None => Some([1.; 2]),
                _ => None,
            };
            let (a, b) = (scale(a)?, scale(b)?);
            Some(Value::Scale([lerp(a[0], b[0]), lerp(a[1], b[1])]))
        }
        Value::Translate(_) => {
            let terms = |v: Option<&Value>, i: usize| match v {
                Some(Value::Translate(pair)) => Some(match pair[i] {
                    Value::Length(n, Unit::Percent) => (n, 0.),
                    Value::Calc { percent, px } => (percent, px),
                    Value::Length(n, Unit::Px) => (0., n),
                    _ => (0., pair[i].resolve_length([r.width, r.height][i])),
                }),
                None => Some((0., 0.)),
                _ => None,
            };
            let component = |i| {
                let (a, b) = (terms(a, i)?, terms(b, i)?);
                Some(Value::Calc {
                    percent: lerp(a.0, b.0),
                    px: lerp(a.1, b.1),
                })
            };
            Some(Value::Translate(Box::new([component(0)?, component(1)?])))
        }
        _ => None,
    }
}
// Unlike coefficient interpolation, decomposition preserves a rotating box's
// size. Singular endpoints fall back to coefficient interpolation.
fn interpolate_matrix(a: Affine, b: Affine, t: f64) -> Affine {
    let decompose = |m: Affine| {
        let [a, b, c, d, x, y] = m.as_coeffs();
        let sx = a.hypot(b);
        if sx == 0. {
            return None;
        }
        Some([
            x,
            y,
            b.atan2(a),
            sx,
            (a * d - b * c) / sx,
            (a * c + b * d) / sx,
        ])
    };
    let mix = |a: f64, b: f64| a + (b - a) * t;
    if let (Some(a), Some(b)) = (decompose(a), decompose(b)) {
        let angle = a[2]
            + ((b[2] - a[2] + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU)
                - std::f64::consts::PI)
                * t;
        Affine::translate((mix(a[0], b[0]), mix(a[1], b[1])))
            * Affine::rotate(angle)
            * Affine::new([
                mix(a[3], b[3]),
                0.,
                mix(a[5], b[5]),
                mix(a[4], b[4]),
                0.,
                0.,
            ])
    } else {
        let (a, b) = (a.as_coeffs(), b.as_coeffs());
        Affine::new(std::array::from_fn(|i| mix(a[i], b[i])))
    }
}
