use silvan::{
    App, Color, DomEvent, EventData, FillRule, Font, InputView, MouseButton, PointerSampling, Rect,
    Signal, TextRenderMode, Tree, TreeItem, ValidatedInput, View,
    canvas::{Affine, BezPath, Camera, Canvas, fill_path},
    css, html, signal, tree,
};

pub fn app() -> silvan::Result<App<'static>> {
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    Ok(App::new()
        .title("Part inspector")
        .size(784, 452)
        .font(font)
        .text_mode(TextRenderMode::Slug)
        .stylesheet(css!(
            "
            main { position:relative; height:100%; overflow:auto; color:#18364a; background:#f3f7fa; }
            #menu { position:absolute; z-index:2; width:162px; background:white; padding:6px; border:1px solid #348f87; }
            #menu button { display:block; width:146px; margin:0; }
            canvas { display:block; width:480px; height:220px; }
            section { padding:16px; width:448px; min-height:300px; }
            #details { position:absolute; left:496px; top:12px; width:232px; padding:12px; background:white; }
            #details h2 { font-size:18px; margin-bottom:8px; }
            #details button { margin:0 0 3px 0; }
            #details button[aria-selected=true] { background:#a6eddd; color:#102a3d; }
            #details button:focus-visible { outline:2px solid #226183; }
            .dimension { display:flex; align-items:center; margin-top:8px; }
            .dimension label { width:122px; font-size:14px; }
            .dimension input { width:100px; }
            .error { color:#922a23; font-size:13px; }
            #summary { font-size:14px; margin-top:14px; margin-bottom:8px; }
            #inspector { font-size:20px; margin-bottom:10px; }
            button { margin-right:10px; }
            p { width:420px; margin-top:16px; }
        "
        )))
}

use std::{cell::Cell, rc::Rc};

const NAMES: [&str; 2] = ["Base", "Cap"];
const CENTER: [f32; 2] = [240., 110.];
const INK: Color = Color([20, 42, 61, 255]);
const ACCENT: Color = Color([64, 218, 186, 255]);
// Last five-millimetre step below 2^24, where f32 stops representing every integer.
const MAX_DIMENSION: f32 = 16_777_215.;
type Parts = [Rect; 2];

// The assembly represents a marquee enclosing both parts. The tree's
// selected key is also the drawing and inspector's only selection state.
#[derive(Clone)]
pub struct Selection(pub Tree);
impl Selection {
    pub fn get(&self) -> Vec<usize> {
        match self.0.selected() {
            Some(0) => vec![0, 1],
            Some(1) => vec![0],
            Some(2) => vec![1],
            _ => vec![],
        }
    }
    fn set(&self, indices: Vec<usize>) {
        self.0.select(match indices.as_slice() {
            [] => None,
            [i] => Some(*i as u64 + 1),
            _ => Some(0),
        });
    }
}

#[derive(Clone, Copy)]
enum Drag {
    Edit {
        start: [f32; 2],
        before: Parts,
        selected: [bool; 2],
        resize: Option<usize>,
    },
    Marquee([f32; 2]),
    Pan([f32; 2], Camera),
}

#[derive(Clone)]
pub struct Viewport {
    pub camera: Signal<Camera>,
    pub parts: Signal<Parts>,
    pub selection: Selection,
    #[cfg(test)]
    pub inspector_updates: Rc<Cell<usize>>,
    dimensions: [[ValidatedInput; 2]; 2],
    pub hover: Signal<Option<usize>>,
    pub menu: Signal<Option<[f32; 2]>>,
    pub history: Signal<Vec<Parts>>,
    drag: Rc<Cell<Option<Drag>>>,
    marquee: Signal<Option<Rect>>,
}

fn part(key: u64) -> Option<usize> {
    match key {
        1 | 101 => Some(0),
        2 | 102 => Some(1),
        _ => None,
    }
}

impl Viewport {
    pub fn new() -> Self {
        let outline = Tree::new(vec![
            TreeItem::new(0, "Assembly")
                .with_children(vec![TreeItem::new(1, NAMES[0]), TreeItem::new(2, NAMES[1])]),
        ])
        .expect("unique part keys");
        outline.select(Some(2));
        Self {
            camera: signal(Camera::default()),
            parts: signal([100., 300.].map(|x| Rect::new(x, 65., 100., 90.))),
            selection: Selection(outline),
            #[cfg(test)]
            inspector_updates: Rc::default(),
            dimensions: std::array::from_fn(|_| {
                [
                    ValidatedInput::number(100., Some(40.), Some(f64::from(MAX_DIMENSION)), 5.)
                        .unwrap(),
                    ValidatedInput::number(90., Some(30.), Some(f64::from(MAX_DIMENSION)), 5.)
                        .unwrap(),
                ]
            }),
            hover: signal(None),
            menu: signal(None),
            history: signal(Vec::new()),
            drag: Rc::default(),
            marquee: signal(None),
        }
    }

    pub fn zoom_level(&self) -> f64 {
        self.camera.get().transform().determinant().abs().sqrt()
    }

    fn zoom(&self, anchor: [f32; 2], factor: f64) {
        let old = self.zoom_level();
        let ratio = (old * factor).clamp(0.25, 8.) / old;
        if ratio != 1. {
            self.camera.update(|camera| {
                camera.zoom_at(anchor, ratio);
            });
        }
    }

    fn inspector_text(&self) -> String {
        #[cfg(test)]
        self.inspector_updates.set(self.inspector_updates.get() + 1);
        format!("{}  ·  {:.0}%", self.name(), self.zoom_level() * 100.)
    }

    fn name(&self) -> &'static str {
        match self.selection.get().as_slice() {
            [] => "No selection",
            [i] => NAMES[*i],
            _ => "Both parts",
        }
    }

    fn cycle(&self) {
        let next = if self.selection.get() == [0] { 1 } else { 0 };
        self.selection.set(vec![next]);
    }

    fn start(&self, event: &mut DomEvent) {
        let Some(start) = event
            .canvas_position()
            .and_then(|p| self.camera.get().drawing_to_model(p))
        else {
            return;
        };
        self.menu.set(None);
        let drag =
            if let Some((key, i)) = event.canvas_hit().and_then(|key| Some((key, part(key)?))) {
                let selection = self.selection.get();
                if selection.contains(&i) {
                    self.selection.0.reveal(i as u64 + 1);
                } else {
                    self.selection.set(vec![i]);
                }
                Drag::Edit {
                    start,
                    before: self.parts.get(),
                    selected: [0, 1].map(|index| selection.contains(&index)),
                    resize: (key >= 100).then_some(i),
                }
            } else {
                Drag::Marquee(start)
            };
        self.drag.set(Some(drag));
        event.claim_pointer(PointerSampling::LatestPerFrame);
    }

    fn motion(&self, event: &DomEvent) {
        let hovered = event.canvas_hit().and_then(part);
        if self.hover.get() != hovered {
            self.hover.set(hovered);
        }
        let Some(drag) = self.drag.get() else { return };
        let Some(p) = event.canvas_position() else {
            return;
        };
        if let Drag::Pan(start, mut camera) = drag {
            if camera.pan([p[0] - start[0], p[1] - start[1]]) {
                self.camera.set(camera);
            }
            return;
        }
        let Some([x, y]) = self.camera.get().drawing_to_model(p) else {
            return;
        };
        match drag {
            Drag::Edit {
                start,
                before,
                resize,
                ..
            } => {
                // Absolute displacement keeps the edit independent of move sampling.
                let snap = |n: f32| (n / 5.).round() * 5.;
                let [dx, dy] = [snap(x - start[0]), snap(y - start[1])];
                let mut next = before;
                if let Some(i) = resize {
                    next[i].width = (before[i].width + dx).clamp(40., MAX_DIMENSION);
                    next[i].height = (before[i].height + dy).clamp(30., MAX_DIMENSION);
                } else {
                    for i in self.selection.get() {
                        next[i].x += dx;
                        next[i].y += dy;
                    }
                }
                if self.parts.get() != next {
                    self.set_parts(next);
                }
            }
            Drag::Marquee([a, b]) => self.marquee.set(Some(Rect::new(
                x.min(a),
                y.min(b),
                (x - a).abs(),
                (y - b).abs(),
            ))),
            Drag::Pan(..) => {}
        }
    }

    fn end(&self, event: &DomEvent) {
        self.motion(event);
        match self.drag.take() {
            Some(Drag::Edit { before, .. }) if before != self.parts.get() => {
                self.history.update(|h| h.push(before))
            }
            Some(Drag::Marquee(_)) => {
                if let Some(r) = self.marquee.get() {
                    let selected = self
                        .parts
                        .get()
                        .iter()
                        .enumerate()
                        .filter_map(|(i, p)| {
                            (r.width > 0.
                                && r.height > 0.
                                && p.x < r.x + r.width
                                && r.x < p.x + p.width
                                && p.y < r.y + r.height
                                && r.y < p.y + p.height)
                                .then_some(i)
                        })
                        .collect();
                    self.selection.set(selected);
                }
                self.marquee.set(None);
            }
            _ => {}
        }
    }

    fn cancel(&self) {
        match self.drag.take() {
            Some(Drag::Edit {
                before, selected, ..
            }) => {
                self.set_parts(before);
                self.selection
                    .set((0..2).filter(|&i| selected[i]).collect());
            }
            Some(Drag::Pan(_, before)) => self.camera.set(before),
            Some(Drag::Marquee(_)) => self.marquee.set(None),
            None => {}
        }
        self.hover.set(None);
    }

    fn auxiliary(&self, event: &mut DomEvent) {
        let Some(p) = event.canvas_position() else {
            return;
        };
        match (event.kind, event.button()) {
            ("auxdown", Some(MouseButton::Middle)) => {
                self.menu.set(None);
                self.drag.set(Some(Drag::Pan(p, self.camera.get())));
                event.claim_pointer(PointerSampling::LatestPerFrame);
            }
            ("auxup", Some(MouseButton::Middle)) => self.end(event),
            ("auxup", Some(MouseButton::Secondary)) if self.drag.get().is_none() => {
                if let Some(i) = event.canvas_hit().and_then(part) {
                    self.selection.set(vec![i]);
                }
                self.menu.set(Some(p));
            }
            _ => {}
        }
    }

    pub fn undo(&self) {
        if self.drag.get().is_none() {
            self.history.update(|h| {
                if let Some(parts) = h.pop() {
                    self.set_parts(parts);
                }
            });
            self.menu.set(None);
        }
    }

    fn nudge(&self, dx: f32) {
        let mut next = self.parts.get();
        for i in self.selection.get() {
            next[i].x += dx;
        }
        if next != self.parts.get() {
            let before = self.parts.get();
            self.history.update(|h| h.push(before));
            self.set_parts(next);
        }
        self.menu.set(None);
    }

    fn key(&self, event: &mut DomEvent) {
        let EventData::Key { key, modifiers, .. } = &event.data else {
            return;
        };
        if self.drag.get().is_some() {
            return;
        }
        match key.as_str() {
            "+" | "=" => self.zoom(CENTER, 2.),
            "-" => self.zoom(CENTER, 0.5),
            "0" => self.camera.update(Camera::reset),
            "f" | "F" => {
                let [a, b] = self.parts.get();
                let (x, y) = (a.x.min(b.x), a.y.min(b.y));
                let bounds = Rect::new(
                    x - 12.,
                    y - 12.,
                    (a.x + a.width).max(b.x + b.width) - x + 24.,
                    (a.y + a.height).max(b.y + b.height) - y + 24.,
                );
                self.camera.update(|c| {
                    c.fit(bounds, [480., 220.]);
                });
            }
            "ArrowRight" | "ArrowLeft" if modifiers.shift => {
                self.nudge(if key == "ArrowRight" { 5. } else { -5. })
            }
            "ArrowRight" | "ArrowLeft" => self.cycle(),
            "z" | "Z" if modifiers.shortcut => self.undo(),
            "F10" if modifiers.shift => self.menu.set(Some(CENTER)),
            "Escape" => self.menu.set(None),
            _ => return,
        }
        event.prevent_default();
    }

    fn menu_view(&self) -> View {
        let [place, shift, undo, dismiss] = std::array::from_fn(|_| self.clone());
        html! {
            <div id="menu" aria-label="Part actions" style={move || {
                let [x,y] = place.menu.get().unwrap_or(CENTER);
                format!("left:{}px;top:{}px",x.clamp(0.,306.),y.clamp(0.,94.))
            }}>
                <button id="nudge" on:click={move |_| shift.nudge(5.)}>"Move right 5"</button>
                <button on:click={move |_| undo.undo()}>"Undo edit"</button>
                <button on:click={move |_| dismiss.menu.set(None)}>"Dismiss"</button>
            </div>
        }
    }

    fn wheel(&self, e: &mut DomEvent) {
        if let (Some(p), Some([_, dy])) = (e.canvas_position(), e.wheel_delta())
            && dy != 0.
            && !e.modifiers().shift
            && self.drag.get().is_none()
        {
            e.prevent_default();
            self.zoom(p, 2_f64.powf(-f64::from(dy) / 36.));
        }
    }

    fn on(&self, handler: fn(&Self, &mut DomEvent)) -> impl FnMut(&mut DomEvent) + use<> {
        let model = self.clone();
        move |event| handler(&model, event)
    }

    fn set_parts(&self, next: Parts) {
        for (i, part) in next.iter().enumerate() {
            for (field, value) in self.dimensions[i].iter().zip([part.width, part.height]) {
                if field.number_value() != Some(f64::from(value)) {
                    field
                        .set_value(&value.to_string())
                        .expect("snapped part dimension");
                }
            }
        }
        self.parts.set(next);
    }

    fn describe(&self) -> String {
        let parts = self.parts.get();
        let names = self
            .selection
            .get()
            .into_iter()
            .map(|i| {
                let r = parts[i];
                format!(
                    "{} at {}, {}. {} by {} mm",
                    NAMES[i], r.x, r.y, r.width, r.height
                )
            })
            .collect::<Vec<_>>();
        if names.is_empty() {
            "No selection".into()
        } else {
            names.join(". ")
        }
    }

    fn dimension(&self, index: usize, axis: usize) -> View {
        let field = self.dimensions[index][axis].clone();
        let control = field.clone();
        let model = self.clone();
        let label = format!("{} {} (mm)", NAMES[index], ["width", "height"][axis]);
        let id = format!("dimension-{index}-{axis}");
        let field_id = id.clone();
        let input = html! {<input id={field_id} on:change={move |_|{
            let before=model.parts.get();
            let mut next=before;
            let value=control.number_value().unwrap() as f32;
            if axis==0 { next[index].width=value; }else{ next[index].height=value; }
            if next!=before{
                model.history.update(|h|h.push(before));
                model.set_parts(next);
            }
        }}/>}
        .with_validation(&field)
        .unwrap();
        html! {<div>
            <div class="dimension"><label for={id}>{label}</label>child { input }</div>
            <div class="error">{move ||field.error().unwrap_or_default()}</div>
        </div>}
    }

    pub fn root(&self) -> View {
        let outline = tree("Parts", &self.selection.0);
        let [summary, description, selected, fields] = std::array::from_fn(|_| self.clone());
        let [menu, panel, inspect, next, label, reset, undo, disabled] =
            std::array::from_fn(|_| self.clone());
        html! {
            <main on:pointermove={self.on(|m,e| m.motion(e))}>
                <canvas id="parts" width="480" height="220" tabindex="0" aria-label={move ||format!("Parts drawing. {}",description.describe())}
                    on:wheel={self.on(Self::wheel)}
                    on:keydown={self.on(Self::key)}
                    on:pointerdown={self.on(Self::start)}
                    on:pointerup={self.on(|m,e| m.end(e))}
                    on:pointercancel={self.on(|m,_| m.cancel())}
                    on:auxdown={self.on(Self::auxiliary)}
                    on:auxmove={self.on(|m,e| m.motion(e))}
                    on:auxup={self.on(Self::auxiliary)}
                    on:auxcancel={self.on(|m,_| m.cancel())}/>
                if menu.menu.get().is_some() { panel.menu_view() }
                <div id="details">
                    <h2>"Assembly explorer"</h2>
                    child { outline }
                    <div id="summary">{move ||summary.describe()}</div>
                    for i in selected.selection.get(){
                        let width=fields.dimension(i,0);
                        let height=fields.dimension(i,1);
                        html!{<div>child { width } child { height }</div>}
                    }
                </div>
                <section>
                    <div id="inspector">{move || inspect.inspector_text()}</div>
                    <button id="next" aria-label={move || format!("Next part, currently {}", label.name())}
                        on:click={move |_| next.cycle()}>"Next part"</button>
                    <button on:click={move |_| reset.camera.update(Camera::reset)}>"Reset zoom"</button>
                    <button id="undo" disabled={move || disabled.history.get().is_empty()} on:click={move |_| undo.undo()}>"Undo"</button>
                    <p>"Drag a part or its gold handle. Drag the background to select. Middle-drag to pan, scroll to zoom, or right-click for actions."</p>
                    <p>"Arrows select. Shift + arrow moves. F fits, 0 resets, + and - zoom. Escape cancels. Shift + F10 opens actions. Ctrl/Cmd + Z undoes."</p>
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
        // One reusable outline. Both painting and picking leave the bolt holes open.
        let shape =
            BezPath::from_svg("M0 0 H100 V90 H0 Z M10 10 H20 V20 H10 Z M80 10 H90 V20 H80 Z")
                .map_err(|_| "invalid part outline")?;
        let outline = fill_path(&shape, FillRule::EvenOdd)?;
        let layers = [1, 2].map(|key| {
            [Color([135, 170, 200, 255]), ACCENT].map(|ink| {
                let mut c = Canvas::new();
                c.fill_region(key, &outline, ink);
                c.retain()
            })
        });
        view.document.bind_interactive_canvas(id, 0., move || {
            let mut c = Canvas::new();
            c.fill_rect(Rect::new(0., 0., 480., 220.), INK);
            let zoom = model.zoom_level() as f32;
            c.transformed(model.camera.get().transform(), |c| {
                let selection = model.selection.get();
                let parts = model.parts.get();
                for (i, r) in parts.iter().copied().enumerate() {
                    let placement = Affine::translate((r.x.into(), r.y.into()))
                        * Affine::scale_non_uniform(
                            f64::from(r.width) / 100.,
                            f64::from(r.height) / 90.,
                        );
                    c.draw_layer(placement, &layers[i][usize::from(selection.contains(&i))]);
                    if model.hover.get() == Some(i) {
                        border(c, r, 2. / zoom, Color([230, 250, 255, 255]));
                    }
                }
                for i in selection {
                    let r = parts[i];
                    c.screen_space([r.x + r.width, r.y + r.height], |c| {
                        c.fill_rect_region(
                            i as u64 + 101,
                            Rect::new(-5.5, -5.5, 11., 11.),
                            Color([255, 192, 77, 255]),
                        );
                    });
                }
                if let Some(r) = model.marquee.get() {
                    c.fill_rect(r, Color([64, 218, 186, 46]));
                    border(c, r, 1. / zoom, ACCENT);
                }
            });
            c
        })
    }
}

fn border(c: &mut Canvas, r: Rect, w: f32, color: Color) {
    for x in [r.x, r.x + r.width - w] {
        c.fill_rect(Rect::new(x, r.y, w, r.height), color);
    }
    for y in [r.y, r.y + r.height - w] {
        c.fill_rect(Rect::new(r.x, y, r.width, w), color);
    }
}
