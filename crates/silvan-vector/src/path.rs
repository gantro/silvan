//! Build immutable filled or expanded stroke geometry once and instance it many times.
pub use kurbo::{Affine, BezPath, Cap, Circle, Join, Point, Shape, Stroke};
use kurbo::{ParamCurveNearest, PathEl, StrokeOpts};
use silvan_schema::{FillRule, Outline, Rect};

fn outline(path: BezPath, rule: FillRule) -> Result<Outline, &'static str> {
    let b = path.bounding_box();
    Outline::new(
        path,
        Rect::new(
            b.x0 as f32,
            b.y0 as f32,
            b.width() as f32,
            b.height() as f32,
        ),
        rule,
    )
}
/// Fill implicitly closes every open subpath, leaving the original stroke centerline intact.
pub fn fill_path(source: &BezPath, rule: FillRule) -> Result<Outline, &'static str> {
    if !source.is_finite() {
        return Err("path coordinates must be finite");
    }
    outline(closed_contours(source), rule)
}
pub(crate) fn closed_contours(source: &BezPath) -> BezPath {
    let mut path = BezPath::new();
    let mut open = false;
    for el in source.iter() {
        if open && matches!(el, PathEl::MoveTo(_)) {
            path.close_path();
        }
        open = !matches!(el, PathEl::ClosePath);
        path.push(el);
    }
    if open {
        path.close_path();
    }
    path
}
pub fn stroke_path(
    source: &BezPath,
    style: &Stroke,
    tolerance: f64,
) -> Result<Outline, &'static str> {
    if !source.is_finite()
        || !style.is_finite()
        || style.width <= 0.
        || !tolerance.is_finite()
        || tolerance <= 0.
    {
        return Err("stroke requires finite geometry, positive width and positive tolerance");
    }
    if style.dash_pattern.iter().any(|&v| v <= 0.) {
        return Err("dash lengths must be positive");
    }
    outline(
        kurbo::stroke(source.iter(), style, &StrokeOpts::default(), tolerance),
        FillRule::NonZero,
    )
}
pub fn hit_test(path: &Outline, transform: Affine, point: Point) -> bool {
    let Some(inverse) = checked_inverse(transform) else {
        return false;
    };
    let local = inverse * point;
    let b = path.control_box();
    if !local.is_finite() || local.x < b.x0 || local.x > b.x1 || local.y < b.y0 || local.y > b.y1 {
        return false;
    }
    let winding = path.curves().winding(local);
    match path.rule() {
        FillRule::NonZero => winding != 0,
        FillRule::EvenOdd => winding % 2 != 0,
    }
}

/// Reject singular matrices and inverses that cannot be represented.
pub fn checked_inverse(transform: Affine) -> Option<Affine> {
    let determinant = transform.determinant();
    if !transform.is_finite() || !determinant.is_finite() || determinant == 0. {
        return None;
    }
    let inverse = transform.inverse();
    inverse.is_finite().then_some(inverse)
}

/// Test an expanded stroke or fill, measuring optional edge slop in output
/// coordinates even under non-uniform scaling and shear.
pub fn hit_test_with_tolerance(
    path: &Outline,
    transform: Affine,
    point: Point,
    tolerance: f64,
) -> bool {
    if !point.is_finite() || !tolerance.is_finite() || tolerance < 0. {
        return false;
    }
    if hit_test(path, transform, point) {
        return true;
    }
    tolerance > 0.
        && checked_inverse(transform).is_some()
        && path
            .curves()
            .segments()
            .any(|seg| (transform * seg).nearest(point, 0.001).distance_sq <= tolerance * tolerance)
}
