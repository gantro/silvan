use silvan::{
    App, Color, EventData, Font, InputView, Rect, Signal, TextRenderMode, View,
    canvas::{Affine, Canvas, Point},
    css, html, signal,
};

pub fn app() -> silvan::Result<App<'static>> {
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    Ok(App::new()
        .title("Part inspector")
        .size(520, 380)
        .font(font)
        .text_mode(TextRenderMode::Slug)
        .stylesheet(css!(
            "
            main { height:100%; overflow:auto; color:#18364a; background:#f3f7fa; }
            canvas { display:block; width:480px; height:220px; }
            section { padding:16px; min-height:260px; }
            #inspector { font-size:20px; margin-bottom:10px; }
            button { margin-right:10px; }
            p { width:420px; margin-top:16px; }
        "
        )))
}

const PARTS: [(&str, f32); 2] = [("Base", 100.), ("Cap", 300.)];
const CENTER: [f32; 2] = [240., 110.];

#[derive(Clone)]
pub struct Viewport {
    pub camera: Signal<Affine>,
    pub selected: Signal<usize>,
}

impl Viewport {
    pub fn new() -> Self {
        Self {
            camera: signal(Affine::IDENTITY),
            selected: signal(1),
        }
    }

    fn zoom(&self, anchor: [f32; 2], factor: f64) {
        let camera = self.camera.get();
        let old = camera.as_coeffs()[0];
        let ratio = (old * factor).clamp(0.25, 8.) / old;
        if ratio != 1. {
            // Scale around the cursor in drawing space, preserving its model point.
            let to_cursor = Affine::translate((anchor[0] as f64, anchor[1] as f64));
            self.camera
                .set(to_cursor * Affine::scale(ratio) * to_cursor.inverse() * camera);
        }
    }

    pub fn root(&self) -> View {
        let [wheel, keys, pick, inspect, next, label, reset] =
            std::array::from_fn(|_| self.clone());
        html! {
            <main>
                <canvas id="parts" width="480" height="220" tabindex="0" aria-label="Parts drawing"
                    on:wheel={move |e| {
                        if let (Some(p), Some([_, dy])) = (e.canvas_position(), e.wheel_delta())
                            && dy != 0. && !e.modifiers().shift
                        {
                            e.prevent_default();
                            wheel.zoom(p, 2_f64.powf(-f64::from(dy) / 36.));
                        }
                    }}
                    on:keydown={move |e| {
                        let EventData::Key { key, .. } = &e.data else { return };
                        match key.as_str() {
                            "+" | "=" => keys.zoom(CENTER, 2.),
                            "-" => keys.zoom(CENTER, 0.5),
                            "0" => keys.camera.set(Affine::IDENTITY),
                            _ => return,
                        }
                        e.prevent_default();
                    }}
                    on:pointerdown={move |e| {
                        if let Some([x,y]) = e.canvas_position() {
                            let p = pick.camera.get().inverse() * Point::new(x.into(), y.into());
                            if let Some(i) = PARTS.iter().position(|&(_, left)|
                                (left..left+100.).contains(&(p.x as f32)) && (65.0..155.0).contains(&p.y)
                            ) {
                                pick.selected.set(i);
                            }
                        }
                    }}/>
                <section>
                    <div id="inspector">{move || format!("{}  ·  {:.0}%", PARTS[inspect.selected.get()].0, inspect.camera.get().as_coeffs()[0] * 100.)}</div>
                    <button id="next" aria-label={move || format!("Next part, currently {}", PARTS[label.selected.get()].0)}
                        on:click={move |_| next.selected.update(|i| *i = (*i+1)%PARTS.len())}>"Next part"</button>
                    <button on:click={move |_| reset.camera.set(Affine::IDENTITY)}>"Reset zoom"</button>
                    <p>"Click a part to inspect it. Scroll over the drawing to zoom at the pointer. Hold Shift to scroll the page."</p>
                    <p>"Focus the drawing and press + or − to zoom at the center, or 0 to reset."</p>
                </section>
            </main>
        }
    }

    pub fn bind(&self, view: &mut InputView<'_>) -> Result<(), &'static str> {
        let id = view
            .document
            .find_id(view.root, "parts")
            .ok_or("missing drawing")?;
        let model = self.clone();
        view.document.bind_canvas(id, move || {
            let mut c = Canvas::new();
            c.fill_rect(Rect::new(0., 0., 480., 220.), Color([20, 42, 61, 255]));
            c.transformed(model.camera.get(), |c| {
                let selected = model.selected.get();
                for (i, &(_, x)) in PARTS.iter().enumerate() {
                    let ink = if i == selected {
                        Color([64, 218, 186, 255])
                    } else {
                        Color([135, 170, 200, 255])
                    };
                    c.fill_rect(Rect::new(x, 65., 100., 90.), ink);
                    for dx in [10., 80.] {
                        c.fill_rect(Rect::new(x + dx, 75., 10., 10.), Color([20, 42, 61, 255]));
                    }
                }
            });
            c.finish()
        })
    }
}
