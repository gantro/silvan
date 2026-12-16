//! Downstream B4 workload. Only the facade is in the dependency graph of this client.
use silvan::{Color, FillRule, OffscreenRenderer, Rect, canvas::*};
use std::{hint::black_box, time::Instant};
mod oracle;
mod precision;

const ID: Affine = Affine::IDENTITY;
const INK: Color = Color([40, 155, 200, 255]);
const WARM: usize = 32;
const SAMPLES: usize = 256;

fn disk(x: f64, y: f64) -> silvan::Outline {
    fill_path(&Circle::new((x, y), 4.).to_path(0.01), FillRule::NonZero).unwrap()
}

fn measure<T: PartialEq + std::fmt::Debug>(name: &str, mut op: impl FnMut(usize) -> (T, u128, T)) {
    let mut ns = vec![];
    for i in 0..WARM + SAMPLES {
        let (value, elapsed, expected) = op(i);
        assert_eq!(value, expected, "{name} step {i}");
        if i >= WARM {
            ns.push(elapsed);
        }
    }
    println!("series\t{name}\t{ns:?}");
}

fn grid(cols: usize) {
    let size = cols * 100;
    let center = |i: usize| [(i % cols * 16 + 8) as f32, (i / cols * 16 + 8) as f32];
    let mut c = Canvas::new();
    for i in 0..size {
        let [x, y] = center(i);
        c.fill_region(i as u64, &disk(x.into(), y.into()), INK);
    }
    let layer = c.retain();
    let h = layer.hits();
    let start = Instant::now();
    let bytes = black_box(h.prepare_index());
    let build = start.elapsed().as_nanos();
    assert!(bytes > 0);
    println!("build\t{size}\t[{build},{bytes}]");
    for tolerance in [0., 3., 6.] {
        for (case, delta) in [
            ("center", [0., 0.]),
            (
                "edge",
                if tolerance == 6. {
                    [6.8, 6.8]
                } else {
                    [3.75 + tolerance, 0.]
                },
            ),
            ("miss", [8., 8.]),
        ] {
            measure(&format!("pick.{size}.{tolerance}.{case}"), |i| {
                let k = (i * 7919 + 23) % size;
                let [x, y] = center(k);
                let position = [x + delta[0], y + delta[1]];
                let start = Instant::now();
                let value = black_box(h.pick(ID, black_box(position), tolerance));
                let ns = start.elapsed().as_nanos();
                (value, ns, (case != "miss").then_some(k as u64))
            });
        }
    }
    for i in 0..1000 {
        let m = Affine::translate((i as f64, -3.));
        let mut parent = Canvas::new();
        parent.draw_layer(m, &layer);
        let map = parent.finish_with_hits().1;
        assert_eq!(map.pick(ID, [8. + i as f32, 5.], 3.), Some(0));
    }
    assert_eq!(h.prepare_index(), bytes);
    println!("check\tpans.{size}\t1000");
    if cols != 1000 {
        return;
    }
    for (mode, name) in [
        (Marquee::Crossing, "crossing"),
        (Marquee::Enclosed, "enclosed"),
    ] {
        measure(name, |i| {
            let x = i * 73 % (cols - 9);
            let y = i * 43 % 91;
            let trim = if i % 2 == 0 { 0. } else { 5. };
            let w = 160. - 2. * trim;
            let r = Rect::new((16 * x) as f32 + trim, (16 * y) as f32 + trim, w, w);
            let start = Instant::now();
            let value = black_box(h.query_rect(ID, r, mode));
            let ns = start.elapsed().as_nanos();
            let n = usize::from(trim > 0. && mode == Marquee::Enclosed);
            let expected = (n..10 - n)
                .rev()
                .flat_map(|j| {
                    (n..10 - n)
                        .rev()
                        .map(move |k| ((y + j) * cols + x + k) as u64)
                })
                .collect();
            (value, ns, expected)
        });
    }
}
fn overlap() {
    let mut c = Canvas::new();
    let circle = disk(0., 0.);
    for i in 0..10000 {
        c.fill_region(i, &circle, INK);
    }
    let h = c.finish_with_hits().1;
    h.prepare_index();
    let all: Vec<_> = (0..10000).rev().collect();
    measure("overlap.first", |_| {
        let start = Instant::now();
        let value = black_box(h.pick(ID, [0.; 2], 3.));
        (value, start.elapsed().as_nanos(), Some(9999))
    });
    measure("overlap.all", |_| {
        let start = Instant::now();
        let value = black_box(h.pick_all(ID, [0.; 2], 3.));
        (value, start.elapsed().as_nanos(), all.clone())
    });
    measure("overlap.miss", |_| {
        let start = Instant::now();
        let value = black_box(h.pick(ID, [6.5; 2], 3.));
        (value, start.elapsed().as_nanos(), None)
    });
}

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_default();
    if mode.is_empty() || mode == "grid" {
        grid(100);
        grid(1000);
        overlap();
    }
    if mode.is_empty() || mode == "oracle" {
        oracle::run();
    }
    if mode.is_empty() || mode == "precision" {
        precision::run();
    }
}
