use kurbo::{Affine, BezPath, PathSeg};
use silvan_schema::Outline;

pub struct RasterMask {
    pub size: [u32; 2],
    pub bearing: [f32; 2],
    pub coverage: Vec<u8>,
}

/// Unhinted grayscale coverage. Eight horizontal subscanlines integrate the
/// covered width of each pixel using the nonzero winding rule.
pub fn rasterize(outline: &Outline, ppem: f32, phase: [u8; 2]) -> Result<RasterMask, &'static str> {
    if !ppem.is_finite() || ppem <= 0.0 || phase.iter().any(|&v| v >= 4) {
        return Err("invalid raster size or quarter-pixel phase");
    }
    let frac = phase.map(|v| f32::from(v) * 0.25);
    let b = outline.bounds();
    let left = (b.x * ppem + frac[0]).floor();
    let top = (b.y * ppem + frac[1]).floor();
    let width = ((b.x + b.width) * ppem + frac[0]).ceil() - left;
    let height = ((b.y + b.height) * ppem + frac[1]).ceil() - top;
    if !(1.0..=2048.0).contains(&width) || !(1.0..=2048.0).contains(&height) {
        return Err("raster glyph exceeds bitmap limits; use the Slug provider");
    }
    let (w, h) = (width as usize, height as usize);
    let transform = Affine::translate(((frac[0] - left) as f64, (frac[1] - top) as f64))
        * Affine::scale(ppem as f64);
    let mut flat = BezPath::new();
    kurbo::flatten((transform * outline.curves()).iter(), 1.0 / 32.0, |el| {
        flat.push(el)
    });
    let edges: Vec<_> = flat
        .segments()
        .filter_map(|s| match s {
            PathSeg::Line(l) if l.p0.y != l.p1.y => Some(l),
            _ => None,
        })
        .collect();
    let mut coverage = Vec::with_capacity(w * h);
    let mut crossings = Vec::new();
    let mut row = vec![0.0_f64; w];
    for y in 0..h {
        row.fill(0.0);
        for sample in 0..8 {
            let scan = y as f64 + (sample as f64 + 0.5) / 8.0;
            crossings.clear();
            for edge in &edges {
                let (a, b) = (edge.p0, edge.p1);
                if scan >= a.y.min(b.y) && scan < a.y.max(b.y) {
                    crossings.push((
                        a.x + (scan - a.y) * (b.x - a.x) / (b.y - a.y),
                        if b.y > a.y { 1 } else { -1 },
                    ));
                }
            }
            crossings.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            let mut winding = 0;
            let mut start = 0.0_f64;
            for &(end, direction) in &crossings {
                if winding != 0 {
                    let first = (start as usize).min(w);
                    let last = (end.ceil() as usize).min(w);
                    for (i, value) in row[first..last].iter_mut().enumerate() {
                        let x = (first + i) as f64;
                        *value += (end.min(x + 1.0) - start.max(x)).max(0.0);
                    }
                }
                start = end;
                winding += direction;
            }
        }
        coverage.extend(row.iter().map(|v| (v * 255.0 / 8.0).round() as u8));
    }
    Ok(RasterMask {
        size: [w as u32, h as u32],
        bearing: [left, top],
        coverage,
    })
}
