//! Exhaustive reference traversal. No use of Silvan's index, region
//! traversal or marquee implementation for expected results.
use super::*;

struct Random(u64);
impl Random {
    fn value(&mut self, limit: f64) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
        (self.0 >> 32) as f64 / 4294967296. * limit
    }
}
fn subset(exact: &[u64], broad: Vec<u64>) {
    let mut candidates = broad.into_iter();
    for k in exact {
        assert!(candidates.any(|b| b == *k), "omitted candidate {k}");
    }
}
fn inside(r: Rect, p: Point) -> bool {
    let x = p.x - f64::from(r.x);
    let y = p.y - f64::from(r.y);
    0. <= x && x < f64::from(r.width) && 0. <= y && y < f64::from(r.height)
}
fn point_cases(rng: &mut Random) {
    let mut part = Canvas::new();
    let mut shapes = vec![];
    for k in 0..144 {
        let x = f64::from(k % 12) * 12.;
        let y = f64::from(k / 12) * 12.;
        let t = Affine::translate((x, y));
        let r = Rect::new(x as f32, y as f32, 15., 14.);
        let path = match k % 3 {
            0 => Some(
                fill_path(
                    &(t * BezPath::from_svg("M0 0H17V17H0Z M3 3H14V14H3Z").unwrap()),
                    FillRule::EvenOdd,
                )
                .unwrap(),
            ),
            1 => Some(
                stroke_path(
                    &(t * BezPath::from_svg("M0 2L8 12L18 0").unwrap()),
                    &Stroke::new(1.3),
                    0.01,
                )
                .unwrap(),
            ),
            _ => None,
        };
        let key = k as u64;
        if let Some(p) = &path {
            part.fill_region(key, p, INK);
        } else {
            part.fill_rect_region(key, r, INK);
        }
        shapes.push((key, r, path));
    }
    let anchor = [51., 64.];
    let handle = Rect::new(-4., -4., 8., 8.);
    part.screen_space(anchor, |c| c.fill_rect_region(200, handle, INK));
    let cover = Rect::new(-2000., -2000., 4000., 4000.);
    part.layer(0., |c| c.fill_rect_region(201, cover, INK));
    part.fill_rect_region(202, cover, Color([0; 4]));
    part.transformed(Affine::scale(0.), |c| c.fill_rect_region(203, cover, INK));
    let layer = part.retain();
    let mask = fill_path(
        &BezPath::from_svg("M-3 -2H149V148H-3Z M78 25H92V55H78Z").unwrap(),
        FillRule::EvenOdd,
    )
    .unwrap();
    let poses = [
        (
            Affine::new([1., 0.2, -0.3, 1., 0., 0.]),
            Rect::new(-12., 0., 155., 147.),
        ),
        (
            Affine::new([-1.1, 0., 0.7, 0.55, 145., 8.]),
            Rect::new(2., 4., 135., 108.),
        ),
        (
            Affine::new([0.07, 1.2, -0.9, 0.1, 100., 4.]),
            Rect::new(51., 1., 0.125, 142.),
        ),
    ];
    let mut scene = Canvas::new();
    let inner = Affine::new([1., 0.125, -0.25, 1., 0., 0.]);
    for (outer, r) in poses {
        scene.transformed(outer, |c| {
            c.clipped(ClipShape::Rect(r), |c| {
                c.clipped(ClipShape::Path(mask.clone()), |c| {
                    c.draw_layer(inner, &layer)
                })
            })
        });
    }
    let h = scene.finish_with_hits().1;
    let mut totals = [0usize; 4];
    for i in 0..10_000 {
        let m = Affine::translate((rng.value(10.), rng.value(17.)))
            * Affine::new([
                if i % 2 == 0 { 1. } else { -1.5 },
                0.25,
                0.375,
                0.625,
                17.,
                -4.,
            ]);
        let (pose, clip) = poses[i % 3];
        let q = match i % 11 {
            0 => m * pose * Point::new(clip.x.into(), clip.y.into()),
            1 => m * pose * inner * Point::new(51., 64.),
            2 => m * pose * Point::new(f64::from(clip.x) + 0.0625, 25.),
            _ => m * pose * Point::new(rng.value(164.) - 8., rng.value(164.) - 8.),
        };
        let pos = [q.x as f32, q.y as f32];
        let p = Point::new(pos[0].into(), pos[1].into());
        let t = [0., 3., 6.][(i / 3) % 3];
        let mut expected = vec![];
        for (outer, r) in poses.into_iter().rev() {
            let s = m * outer;
            if !inside(r, s.inverse() * p) || !hit_test(&mask, s, p) {
                continue;
            }
            let world = s * inner;
            let a = world * Point::new(51., 64.);
            if inside(handle, Point::new(p.x - a.x, p.y - a.y)) {
                expected.push(200);
                totals[3] += 1;
            }
            let local = world.inverse() * p;
            for (k, r, path) in shapes.iter().rev() {
                if path.as_ref().map_or_else(
                    || inside(*r, local),
                    |path| hit_test_with_tolerance(path, world, p, t.into()),
                ) {
                    expected.push(*k);
                    totals[*k as usize % 3] += 1;
                }
            }
        }
        assert_eq!(h.pick(m, pos, t), expected.first().copied(), "front at {i}");
        assert_eq!(h.pick_all(m, pos, t), expected, "point {i}");
        subset(&expected, h.pick_candidates(m, pos, t));
    }
    assert!(totals.iter().all(|n| *n > 0));
    println!(
        "check\tpoint\t[10000,{},{},{},{}]",
        totals[0], totals[1], totals[2], totals[3]
    );
}

// Sutherland-Hodgman clipping of convex polygons gives an independent
// oracle for area queries, including negative determinants and tiny clips.
fn clip(mut poly: Vec<Point>, r: Rect) -> Vec<Point> {
    let x = f64::from(r.x);
    let y = f64::from(r.y);
    for (vertical, sign, k) in [
        (true, 1., x),
        (false, 1., y),
        (true, -1., x + f64::from(r.width)),
        (false, -1., y + f64::from(r.height)),
    ] {
        let distance = |p: Point| sign * ((if vertical { p.x } else { p.y }) - k);
        let Some(mut prev) = poly.last().copied() else {
            break;
        };
        let mut next = vec![];
        for v in poly {
            let (a, b) = (distance(prev), distance(v));
            if (a >= 0.) != (b >= 0.) {
                next.push(prev.lerp(v, a / (a - b)));
            }
            if b >= 0. {
                next.push(v);
            }
            prev = v;
        }
        poly = next;
    }
    poly
}

fn area_cases(rng: &mut Random) {
    let mut c = Canvas::new();
    let mut shapes = vec![];
    let boundary = Rect::new(0., 0., 96., 72.);
    c.clipped(ClipShape::Rect(boundary), |c| {
        for i in 0..144 {
            let x = (i % 12) as f32 * 8. - 1.;
            let y = (i / 12) as f32 * 6. - 0.5;
            let r = Rect::new(x, y, 9., 7.);
            let a = x as f64;
            let b = y as f64;
            let mut corners = vec![
                Point::new(a, b),
                Point::new(a + 9., b),
                Point::new(a + 9., b + 7.),
            ];
            if i % 2 == 0 {
                corners.push(Point::new(a, b + 7.));
                c.fill_rect_region(i, r, INK);
            } else {
                let mut path = BezPath::new();
                path.move_to(corners[0]);
                path.line_to(corners[1]);
                path.line_to(corners[2]);
                c.fill_region(i, &fill_path(&path, FillRule::NonZero).unwrap(), INK);
            }
            shapes.push((i, clip(corners, boundary)));
        }
    });
    let h = c.finish_with_hits().1;
    let mut totals = [0usize; 2];
    for i in 0..10000 {
        let m = Affine::new([if i % 2 == 0 { 1.25 } else { -1. }, 0.25, 0.375, 1., 0., 0.]);
        let center = m * Point::new(rng.value(100.), rng.value(75.));
        let w = rng.value(22.) as f32 + 0.1;
        let r = Rect::new(center.x as f32 - w / 2., center.y as f32 - w / 2., w, w);
        let mut crossing = vec![];
        let mut enclosed = vec![];
        for (key, poly) in shapes.iter().rev() {
            let points: Vec<_> = poly.iter().map(|&p| m * p).collect();
            if points.iter().all(|p| {
                p.x >= f64::from(r.x)
                    && p.y >= f64::from(r.y)
                    && p.x <= f64::from(r.x) + f64::from(r.width)
                    && p.y <= f64::from(r.y) + f64::from(r.height)
            }) {
                enclosed.push(*key);
            }
            let cut = clip(points, r);
            if cut.len() >= 3
                && cut[1..]
                    .windows(2)
                    .map(|s| (s[0] - cut[0]).cross(s[1] - cut[0]))
                    .sum::<f64>()
                    .abs()
                    > 1e-15
            {
                crossing.push(*key);
            }
        }
        for (j, (mode, expected)) in [(Marquee::Crossing, crossing), (Marquee::Enclosed, enclosed)]
            .into_iter()
            .enumerate()
        {
            assert_eq!(
                h.query_rect(m, r, mode),
                expected,
                "area {i}, {mode:?}, {r:?}"
            );
            subset(&expected, h.query_rect(m, r, Marquee::Bounds));
            totals[j] += expected.len();
        }
    }
    println!("check\tarea\t[10000,{},{}]", totals[0], totals[1]);
}

pub fn run() {
    let mut rng = Random(0x0600);
    point_cases(&mut rng);
    area_cases(&mut rng);
}
