use super::*;

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn compare(a: &[u8], b: &[u8], width: usize) -> usize {
    assert_eq!(a.len(), b.len());
    assert!(a.as_chunks::<4>().0.iter().filter(|p| p[3] > 127).count() > 100);
    let mut max = 0;
    for (i, (p, q)) in a
        .as_chunks::<4>()
        .0
        .iter()
        .zip(b.as_chunks::<4>().0)
        .enumerate()
    {
        if p == q {
            continue;
        }
        for (needle, other) in [(p, b), (q, a)] {
            let around = [i - 1, i + 1, i - width, i + width];
            assert!(
                around.iter().any(|j| &other[4 * j..4 * j + 4] == needle),
                "pixel {i}: {p:?} {q:?}"
            );
        }
        max = 1;
    }
    max
}

fn pixels(gpu: &mut OffscreenRenderer, origin: f64, scale: f64, dpi: f64) -> (Vec<u8>, usize) {
    let base = Affine::translate((64., 48.)) * Affine::scale(scale);
    let camera = Camera::from_transform(base * Affine::translate((-origin, origin))).unwrap();
    let t = camera.rebased_transform([origin, -origin]).unwrap();
    let mut parts = Canvas::new();
    let mut probes = vec![];
    // Absolute model coordinates first. Only the difference is stored in f32.
    for (key, x, y, w) in [
        (1, -28. / scale, -8. / scale, 16. / scale),
        (2, 12. / scale, 2. / scale, 16. / scale),
        (3, 0., -0.001, 0.001),
        (4, 0.002, -0.001, 0.001),
    ] {
        let world = [origin + x, -origin + y];
        let local = Rect::new(
            (world[0] - origin) as f32,
            (world[1] + origin) as f32,
            w as f32,
            w as f32,
        );
        parts.fill_rect_region(key, local, INK);
        if key <= 2 || 0.002 * scale * dpi >= 2. {
            let point = camera
                .model_to_drawing_f64([world[0] + w / 2., world[1] + w / 2.])
                .unwrap();
            probes.push((point.map(|v| v as f32), key));
        }
    }
    let layer = parts.retain();
    for &(p, key) in &probes {
        assert_eq!(layer.hits().pick(t, p, 0.), Some(key));
    }
    let mut scene = Canvas::new();
    scene.draw_layer(t, &layer);
    let display = scene.display_list(Color([0; 4]));
    gpu.set_scene_at_scale(&display, dpi as f32).unwrap();
    let bytes = gpu
        .render((128. * dpi) as u32, (96. * dpi) as u32, dpi as f32)
        .unwrap();
    (bytes, probes.len())
}

fn recovery() {
    let mut c = Canvas::new();
    c.fill_rect_region(3, Rect::new(0., 0., 28., 28.), INK);
    c.clipped(ClipShape::Rect(Rect::new(5., 5., 6., 8.)), |c| {
        c.fill_rect_region(4, Rect::new(1., 1., 24., 24.), Color([255, 0, 0, 255]))
    });
    let layer = c.retain();
    let m = Affine::translate((1., 2.));
    let mut scene = Canvas::new();
    scene.draw_layer(m, &layer);
    let scene = scene.display_list(Color([0; 4]));
    let mut first = None;
    for _ in 0..2 {
        let mut gpu = OffscreenRenderer::new(&scene).unwrap();
        let data = gpu.render(32, 32, 1.).unwrap();
        for (x, k) in [(7, 4), (12, 3)] {
            let pos = [x as f32, 8.];
            assert_eq!(layer.hits().pick(m, pos, 3.), Some(k));
            assert_eq!(data[(8 * 32 + x) * 4] == 255, k == 4);
        }
        if let Some(old) = first {
            assert_eq!(old, data);
        }
        first = Some(data);
    }
    println!("check\trecovery\t2");
}

pub fn run() {
    let empty = Canvas::new().display_list(Color([0; 4]));
    let mut gpu = OffscreenRenderer::new(&empty).unwrap();
    let info = gpu.adapter_info();
    println!(
        "adapter\t{:?}\t{} {} {}",
        info.backend, info.name, info.driver, info.driver_info
    );
    let mut cases = 0;
    let mut keys = 0;
    let mut max_px = 0;
    let mut error = 0f64;
    let mut drift = 0f64;
    for scale in [0.001, 0.01, 0.1, 1., 10., 100., 1000.] {
        for dpi in [1., 1.5, 2.] {
            let centered = pixels(&mut gpu, 0., scale, dpi).0;
            for origin in [0., 1e9, -1e9] {
                let (rebased, checked) = pixels(&mut gpu, origin, scale, dpi);
                max_px = max_px.max(compare(&centered, &rebased, (128. * dpi) as usize));
                keys += checked;
                let mut camera = Camera::from_transform(
                    Affine::translate((64., 48.))
                        * Affine::scale(scale)
                        * Affine::translate((-origin, origin)),
                )
                .unwrap();
                for (x, y) in [
                    (0.001, 0.001),
                    (0., 0.),
                    (29.75 / scale, -37.4 / scale),
                    (-61.25 / scale, 41.25 / scale),
                ] {
                    let p = [origin + x, -origin + y];
                    let q = camera.model_to_drawing_f64(p).unwrap();
                    let back = camera.drawing_to_model_f64(q).unwrap();
                    error = error.max(distance(p, back) * scale);
                    error = error.max(distance(camera.model_to_drawing_f64(back).unwrap(), q));
                }
                let feature = [origin + 0.001, -origin - 0.001];
                let anchor = camera.model_to_drawing_f64(feature).unwrap();
                for _ in 0..1000 {
                    for factor in [1.1, 1. / 1.1] {
                        assert!(camera.zoom_at_f64(anchor, factor));
                        drift = drift.max(
                            dpi * distance(anchor, camera.model_to_drawing_f64(feature).unwrap()),
                        );
                    }
                }
                let previous = camera;
                for m in [
                    Affine::scale(0.),
                    Affine::scale(f64::NAN),
                    Affine::scale(1e-300),
                    Affine::scale(f64::INFINITY),
                ] {
                    assert!(!camera.set_transform(m));
                    assert_eq!(camera, previous);
                }
                cases += 1;
            }
        }
    }
    assert!(
        error <= 0.01 && drift <= 0.25,
        "error {error}, drift {drift}"
    );
    println!("check\tprecision\t[{cases},{keys},{error},{drift},{max_px}]");
    drop(gpu);
    recovery();
}
