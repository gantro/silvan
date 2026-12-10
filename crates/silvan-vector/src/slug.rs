use kurbo::{Affine, ParamCurve, ParamCurveExtrema, PathSeg, QuadBez};
use silvan_schema::{FillRule, Outline};

/// Slug geometry texture v1, RGBA32F. Texel zero stores band count and fill rule.
/// Each header stores (offset, count) for horizontal and vertical rays. Each
/// referenced monotone quadratic occupies two texels, in unit-box coordinates.
pub fn encode_slug(outline: &Outline) -> Result<Vec<[f32; 4]>, &'static str> {
    const BANDS: usize = 16;
    const MAX_CURVES: usize = 65_536;
    const MAX_TEXELS: usize = 1 << 20;
    let b = outline.bounds();
    let normalize = Affine::scale_non_uniform(1.0 / b.width as f64, 1.0 / b.height as f64)
        * Affine::translate((-f64::from(b.x), -f64::from(b.y)));
    let path = normalize * outline.curves();
    let mut curves = Vec::new();
    for segment in path.segments() {
        match segment {
            PathSeg::Line(l) => curves.push(QuadBez::new(l.p0, l.p0.midpoint(l.p1), l.p1)),
            PathSeg::Quad(q) => curves.push(q),
            PathSeg::Cubic(c) => {
                for (_, _, q) in c.to_quads(1.0 / 4096.0).take(MAX_CURVES + 1) {
                    curves.push(q);
                }
            }
        }
        if curves.len() > MAX_CURVES {
            return Err("path exceeds the Slug curve budget");
        }
    }
    let mut bands: [Vec<QuadBez>; BANDS * 2] = std::array::from_fn(|_| Vec::new());
    let mut texel_count = 1 + BANDS;
    for curve in curves {
        let mut t0 = 0.0;
        for t1 in curve.extrema().into_iter().chain([1.0]) {
            let q = curve.subsegment(t0..t1);
            t0 = t1;
            for (axis, a, b) in [(0, q.p0.y, q.p2.y), (1, q.p0.x, q.p2.x)] {
                if a == b || a.min(b) >= 1.0 || a.max(b) <= 0.0 {
                    continue;
                }
                let index = |v: f64| ((v * BANDS as f64).floor() as usize).min(BANDS - 1);
                let indices = index(a.min(b))..=index(a.max(b));
                texel_count += 2 * (indices.end() - indices.start() + 1);
                if texel_count > MAX_TEXELS {
                    return Err("path exceeds the Slug texture budget");
                }
                for i in indices {
                    bands[i * 2 + axis].push(q);
                }
            }
        }
    }
    let mut texels = vec![[0.0; 4]; 1 + BANDS];
    texels[0] = [
        BANDS as f32,
        if outline.rule() == FillRule::EvenOdd {
            1.0
        } else {
            0.0
        },
        0.0,
        0.0,
    ];
    for (i, band) in bands.iter().enumerate() {
        let offset = texels.len();
        let header = &mut texels[1 + i / 2];
        header[2 * (i % 2)] = offset as f32;
        header[2 * (i % 2) + 1] = band.len() as f32;
        for q in band {
            texels.push([q.p0.x as f32, q.p0.y as f32, q.p1.x as f32, q.p1.y as f32]);
            texels.push([q.p2.x as f32, q.p2.y as f32, 0.0, 0.0]);
        }
    }
    Ok(texels)
}
