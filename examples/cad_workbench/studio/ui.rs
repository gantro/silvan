use super::*;
use silvan::{
    Command, CommandId, CommandScope, Commands, EventData, MenuItem, PointerSampling, canvas::*,
    command_menu, property_grid,
};

pub const INSPECTOR: PanelId = PanelId(2);
const PLAN: PanelId = PanelId(3);
const DETAIL: PanelId = PanelId(5);
pub const PAPER: Color = Color([12, 32, 47, 255]);
pub const INK: Color = Color([83, 159, 183, 255]);
pub const AMBER: Color = Color([255, 177, 44, 255]);

fn dock() -> Dock {
    let split = |axis, ratio, first, second| DockNode::Split {
        axis,
        ratio,
        first,
        second,
    };
    Dock::new(
        ["Assembly", "Properties", "Plan", "Solid", "Detail"]
            .into_iter()
            .enumerate()
            .map(|(i, title)| Panel::new(PanelId(i as u64 + 1), title, [125., 100.]))
            .collect(),
        DockLayout::new(vec![
            split(Axis::Horizontal, 0.225, 1, 2),
            split(Axis::Vertical, 0.32, 3, 4),
            split(Axis::Horizontal, 0.5, 5, 6),
            DockNode::tabs([PanelId(1)]),
            DockNode::tabs([INSPECTOR]),
            DockNode::tabs([PLAN, DETAIL]),
            DockNode::tabs([PanelId(4)]),
        ]),
    )
    .unwrap()
}

pub fn drawing(sheet: &Sheet) -> CanvasLayer {
    let mut c = Canvas::new();
    for i in 0..10_000 {
        let width = sheet.grid.value(i + 1000, WIDTH).unwrap();
        let w = if width == 10. + i as f64 / 10. {
            8.
        } else {
            (width as f32 * 0.6).clamp(1., 9.)
        };
        c.fill_rect_region(
            i + 1000,
            Rect::new((i % 100) as f32 * 10., (i / 100) as f32 * 10., w, 8.),
            INK,
        );
    }
    c.retain()
}

#[derive(Clone)]
pub struct Studio {
    pub sheet: Sheet,
    pub dock: Dock,
    pub boxes: boxes::Boxes,
    pub image: Signal<Option<ExternalTextureId>>,
    pub handle: Signal<f32>,
    pub receipt: Signal<usize>,
    pub recorded: Rc<Cell<usize>>,
    pub hover: Signal<Option<u64>>,
    pub host: Rc<RefCell<Option<WindowHandle<Message>>>>,
    pub highlight: Rc<RefCell<Vec<u64>>>,
    pub layer: Signal<CanvasLayer>,
    pub origin: Rc<Cell<Option<[f32; 2]>>>,
    pub drag: Rc<Cell<Option<f32>>>,
}

impl Studio {
    pub fn new(sheet: Sheet, registry: &mut ExternalTextures) -> Self {
        let boxes = boxes::Boxes::new(registry);
        Self {
            dock: dock(),
            image: signal(Some(boxes.surface.id())),
            boxes,
            handle: signal(60.),
            receipt: signal(0),
            recorded: Default::default(),
            hover: signal(None),
            host: Default::default(),
            highlight: Default::default(),
            layer: signal(drawing(&sheet)),
            sheet,
            origin: Default::default(),
            drag: Default::default(),
        }
    }
    pub fn split(&self) {
        if self.dock.layout().slot(PLAN).unwrap().group
            == self.dock.layout().slot(DETAIL).unwrap().group
        {
            let group = self.dock.layout().slot(PLAN).unwrap().group;
            self.dock
                .split(DETAIL, group, Axis::Vertical, 0.65)
                .unwrap();
        }
    }
    fn transform(&self) -> Affine {
        let p = self.sheet.nav.pose.get();
        Affine::translate((p.pan[0] as f64, p.pan[1] as f64))
            * Affine::scale(p.log_zoom.exp() as f64)
    }
    pub fn action(&self, key: &str) {
        self.sheet.nav.action(key);
        let pose = self.sheet.nav.pose.get();
        self.boxes.orbit(
            pose.rotation[2],
            0.95,
            self.sheet
                .grid
                .selected()
                .first()
                .copied()
                .unwrap_or(1000)
                .saturating_sub(1000),
        );
    }
    pub fn commands(&self) -> Commands {
        let cmds = Commands::new();
        for (i, label) in [
            "Fit",
            "Pan",
            "Zoom",
            "Orbit",
            "Select three",
            "Split",
            "Float inspector",
            "Save",
            "Recreate device",
            "Undo",
            "Redo",
        ]
        .into_iter()
        .enumerate()
        {
            let s = self.clone();
            cmds.register(
                Command::new(CommandId(i as u64 + 1), label, CommandScope::Document),
                move |_| match i {
                    0..=3 => s.action(["Home", "ArrowRight", "+", "]"][i]),
                    4 => {
                        s.sheet.parts.set_filter("");
                        select(&s.sheet.parts, &THREE);
                    }
                    5 => s.split(),
                    6 => {
                        s.host.borrow().as_ref().unwrap().send(Message::Float);
                    }
                    7 => {
                        s.host.borrow().as_ref().unwrap().send(Message::Save);
                    }
                    8 => {
                        if s.host.borrow().as_ref().unwrap().recreate_device()
                            && s.image.get().is_none()
                        {
                            s.image.set(Some(s.boxes.surface.id()));
                            s.sheet.status.set("Retrying depth view.".into());
                        }
                    }
                    9 => {
                        s.sheet.grid.undo();
                    }
                    _ => {
                        s.sheet.grid.redo();
                    }
                },
            )
            .unwrap();
        }
        cmds
    }
    fn plan(&self) -> View {
        let [start, motion, end, cancel, keys, wheel] = std::array::from_fn(|_| self.clone());
        let [down, drag, up, abort] = std::array::from_fn(|_| self.sheet.nav.clone());
        html! {<canvas id="plan" aria-label="Plan. Drag right to enclose or left to cross. Middle drag or arrow keys pan." tabindex="0" width="720" height="720"
        on:auxdown={move |e|if e.button()==Some(silvan::MouseButton::Middle){down.begin_pan(e);}}
        on:auxmove={move |e|drag.move_pan(e,false)}
        on:auxup={move |e|if e.button()==Some(silvan::MouseButton::Middle){up.move_pan(e,true);e.prevent_default();}}
        on:auxcancel={move |_|abort.cancel()}
        on:pointerdown={move |e|{start.origin.set(e.canvas_position());e.claim_pointer(PointerSampling::LatestPerFrame);}}
        on:pointermove={move |e|{if motion.hover.get()!=e.canvas_hit(){motion.hover.set(e.canvas_hit());}}}
        on:pointercancel={move |_|cancel.origin.set(None)}
        on:pointerup={move |e|{
            if let (Some([x,y]),Some([u,v]))=(end.origin.take(),e.canvas_position()){
                let hits=if (x-u).abs().max((y-v).abs())<2. { e.canvas_hit().into_iter().collect() } else {
                    end.layer.get().hits().query_rect(end.transform(),Rect::new(x.min(u),y.min(v),(x-u).abs(),(y-v).abs()),
                        if u<x{Marquee::Crossing}else{Marquee::Enclosed})
                };
                end.sheet.parts.set_filter("");
                end.sheet.parts.clear_selection();
                select(&end.sheet.parts,&hits);
            }
            e.prevent_default();
        }}
        on:wheel={move |e|if let Some([_,dy])=e.wheel_delta(){wheel.action(if dy<0.{"+"}else{"-"});e.prevent_default();}}
        on:keydown={move |e|if let EventData::Key{key,..}=&e.data && matches!(key.as_str(),"Home"|"ArrowLeft"|"ArrowRight"|"ArrowUp"|"ArrowDown"|"+"|"="|"-"|"["|"]"){keys.action(key);e.prevent_default();}}/>}
    }
    fn solid(&self) -> View {
        let [start, motion, end, cancel, keys] = std::array::from_fn(|_| self.clone());
        html! {<canvas id="solid" aria-label="Depth view. Drag the amber handle or use arrow keys." tabindex="0" width="720" height="720"
        on:pointerdown={move |e|{start.drag.set(Some(start.handle.get()));e.claim_pointer(PointerSampling::LatestPerFrame);}}
        on:pointermove={move |e|if motion.drag.get().is_some() && let Some([x,_])=e.canvas_position(){motion.handle.set(x.clamp(5.,715.));}}
        on:pointerup={move |e|{end.drag.set(None);e.prevent_default();}}
        on:pointercancel={move |_|if let Some(x)=cancel.drag.take(){cancel.handle.set(x);}}
        on:keydown={move |e|if let EventData::Key{key,..}=&e.data && matches!(key.as_str(),"ArrowLeft"|"ArrowRight"){
            keys.handle.update(|x|*x=(*x+if key=="ArrowRight"{5.}else{-5.}).clamp(5.,715.));e.prevent_default();}}/>}
    }
    pub fn root(&self, commands: &Commands) -> View {
        let s = self.clone();
        let body = workspace(&self.dock, move |id| match id.0 {
            1 => explorer("Parts", &s.sheet.parts),
            2 => property_grid(&s.sheet.grid),
            3 => s.plan(),
            4 => {
                let solid = s.solid();
                let info = s.sheet.clone();
                html! {<div style="position:relative;width:100%;height:100%">child{solid}
                    <span style="position:absolute;left:10px;top:10px;background:#0c202f;color:white;padding:5px;pointer-events:none">{move ||info.summary()}</span>
                </div>}
            }
            _ => {
                let summary = s.sheet.clone();
                html! {<div><h2>"Selection"</h2><p>{move ||summary.summary()}</p></div>}
            }
        });
        let menu = command_menu(
            "actions",
            "Edit",
            commands,
            (1..=11).map(|i| MenuItem::Command(CommandId(i))).collect(),
        );
        let [filter, query] = std::array::from_fn(|_| self.sheet.parts.clone());
        let (summary, status, hover) = (
            self.sheet.clone(),
            self.sheet.status.clone(),
            self.hover.clone(),
        );
        html! {<main class="sheet">
            <header>
                <button command="show-popover" commandfor="actions">"Edit"</button>
                <button data-command="1">"Fit"</button><button data-command="2">"Pan"</button>
                <button data-command="3">"Zoom"</button><button data-command="4">"Orbit"</button>
                <button data-command="5">"Select three"</button><button data-command="6">"Split"</button>
                <button data-command="7">"Float inspector"</button><button data-command="8">"Save"</button>
                <button data-command="9">"Recreate device"</button>
                <button data-command="10">"Undo"</button><button data-command="11">"Redo"</button>
                <input id="filter" aria-label="Filter assembly" value={move ||query.filter()} on:input={move |e|filter.set_filter(e.value().unwrap_or_default())}/>
            </header>
            <div style="flex:1;min-height:0">child{body}</div>
            <footer role="status">{move ||format!("{}    |    {}    |    {}",summary.summary(),hover.get().map(|k|format!("Plate {k}")).unwrap_or_default(),status.get())}</footer>
            child{menu}
        </main>}
    }
    pub fn bind(&self, v: &mut InputView<'_>, cmd: Commands) -> silvan::Result<()> {
        v.set_commands(cmd.clone())?;
        let s = self.clone();
        let mut revision = s.sheet.grid.revision();
        v.document
            .bind_interactive_canvas(find(v, "id", "plan"), 0., move || {
                let mut c = Canvas::new();
                let (undo, redo) = s.sheet.grid.history_depth();
                for (id, enabled) in [(CommandId(10), undo > 0), (CommandId(11), redo > 0)] {
                    if cmd.is_enabled(id) != enabled {
                        cmd.set_enabled(id, enabled).unwrap();
                    }
                }
                if revision != s.sheet.grid.revision() {
                    revision = s.sheet.grid.revision();
                    s.layer.set(drawing(&s.sheet));
                }
                let transform = s.transform();
                let keys = s.sheet.grid.selected();
                if *s.highlight.borrow() != keys {
                    s.highlight.replace(keys.clone());
                    let selected = keys.first().copied().unwrap_or(1000).saturating_sub(1000);
                    s.boxes
                        .orbit(s.sheet.nav.pose.get().rotation[2], 0.95, selected);
                }
                c.fill_rect(Rect::new(0., 0., 720., 720.), PAPER);
                c.clipped(ClipShape::Rect(Rect::new(0., 0., 720., 720.)), |c| {
                    c.draw_layer(transform, &s.layer.get());
                    c.transformed(transform, |c| {
                        for k in keys.into_iter().filter(|k| *k >= 1000) {
                            let i = k - 1000;
                            let (x, y) = ((i % 100) as f32 * 10., (i / 100) as f32 * 10.);
                            c.fill_rect(Rect::new(x + 1., y + 1., 5., 5.), AMBER);
                            c.hairline([x, y], [x + 8., y], Color([255; 4]));
                        }
                    });
                });
                c
            })?;
        let s = self.clone();
        v.document.bind_canvas(find(v, "id", "solid"), move || {
            let mut c = Canvas::new();
            let bounds = Rect::new(0., 0., 720., 720.);
            let x = s.handle.get();
            c.clipped(ClipShape::Rect(bounds), |c| {
                if let Some(image) = s.image.get() {
                    c.texture(bounds, image);
                } else {
                    c.fill_rect(bounds, PAPER);
                }
                c.hairline([0., 360.], [720., 360.], Color([255; 4]));
                c.hairline([x, 0.], [x, 720.], Color([255; 4]));
                c.fill_rect(Rect::new(x - 5., 355., 10., 10.), AMBER);
            });
            s.recorded.set(s.receipt.get());
            c.finish()
        })?;
        v.refresh()?;
        Ok(())
    }
}
