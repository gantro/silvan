//! Pick through a stack of machined parts or drag in either direction.
//! The model is far from zero. Record and submit only local coordinates.
use silvan::{
    App, Color, DomEvent, EventData, FillRule, Font, InputEvent, InputWindowEvent, Pointer,
    PointerPhase, PointerSampling, Rect, Signal, WindowAction, canvas::*, css, html, signal,
};

const ORIGIN: [f64; 2] = [1e9, -1e9];
const CENTER: [f32; 2] = [400., 224.];
const NAMES: [&str; 6] = [
    "Backplate",
    "Hub",
    "West boss",
    "East boss",
    "South boss",
    "North boss",
];
const GOLD: Color = Color([255, 197, 91, 255]);

fn initial() -> Camera {
    Camera::from_transform(
        Affine::translate((400., 224.))
            * Affine::scale(1000.)
            * Affine::translate((-ORIGIN[0], -ORIGIN[1])),
    )
    .unwrap()
}

#[derive(Clone)]
struct Drawing {
    parts: CanvasLayer,
    marks: Vec<CanvasLayer>,
    camera: Signal<Camera>,
    selected: Signal<Vec<u64>>,
    drag: Signal<Option<([f32; 2], [f32; 2])>>,
}
fn window(a: [f32; 2], b: [f32; 2]) -> Rect {
    Rect::new(
        a[0].min(b[0]),
        a[1].min(b[1]),
        (a[0] - b[0]).abs(),
        (a[1] - b[1]).abs(),
    )
}
impl Drawing {
    fn new() -> Self {
        let mut parts = Canvas::new();
        let mut marks = vec![];
        for (k, (x, y, r, hole)) in [
            (0., 0., 0.17, 0.028),
            (0., 0., 0.091, 0.035),
            (-0.16, 0., 0.056, 0.018),
            (0.16, 0., 0.056, 0.018),
            (0., 0.16, 0.056, 0.018),
            (0., -0.16, 0.056, 0.018),
        ]
        .into_iter()
        .enumerate()
        {
            let model = [ORIGIN[0] + x, ORIGIN[1] + y];
            let local = (model[0] - ORIGIN[0], model[1] - ORIGIN[1]);
            let mut path = Circle::new(local, r).to_path(0.00001);
            path.extend(Circle::new(local, hole).path_elements(0.00001));
            let color = match k {
                0 => [49, 86, 117, 255],
                1 => [36, 161, 156, 255],
                _ => [106, 155, 199, 255],
            };
            parts.fill_region(
                k as u64,
                &fill_path(&path, FillRule::EvenOdd).unwrap(),
                Color(color),
            );
            parts.fill(
                &stroke_path(&path, &Stroke::new(0.001), 0.00001).unwrap(),
                Color([185, 222, 234, 255]),
            );
            let mut mark = Canvas::new();
            mark.fill(
                &stroke_path(&path, &Stroke::new(0.004), 0.00001).unwrap(),
                GOLD,
            );
            marks.push(mark.retain());
        }
        Self {
            parts: parts.retain(),
            marks,
            camera: signal(initial()),
            selected: signal(Vec::new()),
            drag: signal(None),
        }
    }
    fn transform(&self) -> Affine {
        self.camera.get().rebased_transform(ORIGIN).unwrap()
    }
    fn paint(&self) -> Canvas {
        let mut c = Canvas::new();
        c.fill_rect(Rect::new(0., 0., 800., 448.), Color([13, 32, 48, 255]));
        let grid = Color([38, 57, 74, 255]);
        for x in (0..800).step_by(32) {
            c.hairline([x as f32, 0.], [x as f32, 448.], grid);
        }
        for y in (0..448).step_by(32) {
            c.hairline([0., y as f32], [800., y as f32], grid);
        }
        let t = self.transform();
        c.draw_layer(t, &self.parts);
        for k in self.selected.get() {
            c.draw_layer(t, &self.marks[k as usize]);
        }
        if let Some((a, b)) = self.drag.get() {
            let r = window(a, b);
            if !r.is_empty() {
                c.fill_rect(
                    r,
                    if a[0] <= b[0] {
                        Color([80, 162, 255, 70])
                    } else {
                        Color([50, 236, 172, 70])
                    },
                );
                let (x, y) = (r.x + r.width, r.y + r.height);
                for (p, q) in [
                    ([r.x, r.y], [x, r.y]),
                    ([x, r.y], [x, y]),
                    ([x, y], [r.x, y]),
                    ([r.x, y], [r.x, r.y]),
                ] {
                    c.hairline(p, q, GOLD);
                }
            }
        }
        c
    }
    fn zoom(&self, anchor: [f32; 2], factor: f64) {
        let z = self.camera.get().transform().as_coeffs()[0];
        self.camera.update(|c| {
            c.zoom_at(anchor, (z * factor).clamp(100., 10000.) / z);
        });
    }
    fn event(&self, e: &mut DomEvent) {
        if let EventData::Key { key, .. } = &e.data {
            let delta = match key.as_str() {
                "ArrowLeft" => [-16., 0.],
                "ArrowRight" => [16., 0.],
                "ArrowUp" => [0., -16.],
                "ArrowDown" => [0., 16.],
                "Enter" | " " => {
                    let next = self
                        .selected
                        .get()
                        .first()
                        .map_or(0, |k| (k + 1) % NAMES.len() as u64);
                    self.selected.set(vec![next]);
                    [0.; 2]
                }
                "Home" => {
                    self.camera.set(initial());
                    [0.; 2]
                }
                "+" | "=" => {
                    self.zoom(CENTER, 1.25);
                    [0.; 2]
                }
                "-" => {
                    self.zoom(CENTER, 0.8);
                    [0.; 2]
                }
                _ => return,
            };
            if delta != [0.; 2] {
                self.camera.update(|c| {
                    c.pan(delta);
                });
            }
            e.prevent_default();
            return;
        }
        if e.kind == "pointercancel" {
            self.drag.set(None);
            return;
        }
        let Some(p) = e.canvas_position() else {
            return;
        };
        match e.kind {
            "wheel" if self.drag.get().is_none() => {
                let dy = e.wheel_delta().unwrap()[1];
                self.zoom(p, 2_f64.powf(-f64::from(dy) / 100.));
                e.prevent_default();
            }
            "pointerdown" => {
                e.claim_pointer(PointerSampling::LatestPerFrame);
                self.drag.set(Some((p, p)));
            }
            "pointermove" => {
                if let Some((a, _)) = self.drag.get() {
                    self.drag.set(Some((a, p)));
                }
            }
            "pointerup" => {
                if let Some((a, _)) = self.drag.get() {
                    self.drag.set(None);
                    let h = self.parts.hits();
                    let r = window(a, p);
                    self.selected.set(if r.width.max(r.height) < 3. {
                        let keys = h.pick_all(self.transform(), p, 3.);
                        let old = self.selected.get();
                        let next = keys
                            .iter()
                            .position(|k| Some(k) == old.first())
                            .map_or(0, |i| i + 1);
                        keys.get(next)
                            .or(keys.first())
                            .copied()
                            .into_iter()
                            .collect()
                    } else {
                        h.query_rect(self.transform(), r, Marquee::from_drag(a[0], p[0]))
                    });
                }
            }
            _ => {}
        }
    }
}

fn main() -> silvan::Result<()> {
    let smoke = std::env::args().any(|a| a == "--smoke");
    let drawing = Drawing::new();
    let status = drawing.clone();
    let root = html! {<main>
        <header>"Flange assembly · Click again to cycle overlapping parts"</header>
        <canvas id="part" width="800" height="448" tabindex="0" aria-label="Assembly. Enter cycles parts, arrows pan, plus and minus zoom, Home resets."/>
        <footer>{move ||{
            let names=status.selected.get().into_iter().map(|k|NAMES[k as usize]).collect::<Vec<_>>();
            format!("{}    ·    {:.0} px/unit    ·    Model origin (+10⁹, −10⁹)",if names.is_empty(){"No selection".into()}else{names.join(", ")},status.camera.get().transform().as_coeffs()[0])
        }}</footer>
        <p>"Drag right to enclose or left to cross · Wheel to zoom · Arrows to pan · Home to reset"</p>
    </main>};
    let mut windows=App::new().title("Silvan geometry selection").size(800,566)
        .font(Font::from_bytes(include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),0)?)
        .stylesheet(css!("main{height:100%;background:#10293b;color:#e2f3ff} canvas{display:block;width:800px;height:448px}
         header{font-size:18px;padding:12px 16px} footer{font-size:15px;color:#ffc55b;padding:9px 16px}
         p{font-size:14px;margin:0 16px}")).windows::<()>()?;
    let mut checked = false;
    windows.open(
        |a| a,
        || root,
        move |event, v, _| {
            let id = v.document.find_id(v.root, "part").unwrap();
            match event {
                InputWindowEvent::Opened => {
                    let scene = drawing.clone();
                    v.document
                        .bind_interactive_canvas(id, 3., move || scene.paint())?;
                    for name in [
                        "pointerdown",
                        "pointermove",
                        "pointerup",
                        "pointercancel",
                        "wheel",
                        "keydown",
                    ] {
                        let d = drawing.clone();
                        v.document.listen(id, name, false, move |e| d.event(e));
                    }
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Presented if smoke => {
                    if checked {
                        println!("Picking and marquee smoke passed.");
                        return Ok(WindowAction::Close);
                    }
                    let m = v.layout.canvas_to_window(id).unwrap();
                    for (a, b, expected) in [
                        ([455., 224.], [455., 224.], vec![1]),
                        ([455., 224.], [455., 224.], vec![0]),
                        ([300., 124.], [500., 324.], vec![1]),
                        ([500., 324.], [300., 124.], vec![1, 0]),
                    ] {
                        for (phase, p) in [(PointerPhase::Down, a), (PointerPhase::Up, b)] {
                            let q = m * Point::new(p[0], p[1]);
                            v.handle(InputEvent::Pointer {
                                pointer: Pointer::Mouse,
                                phase,
                                position: [q.x as f32, q.y as f32],
                            })?;
                        }
                        assert_eq!(drawing.selected.get(), expected);
                    }
                    checked = true;
                    return Ok(WindowAction::Refresh);
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    windows.run()
}
