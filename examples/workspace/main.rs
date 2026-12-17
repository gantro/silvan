//! Two independent models and a 12-panel dock. Supply --layout PATH to persist
//! layout text across runs. Model saves in this example use an in-memory store.
mod bench;
mod native;
use silvan::{
    EditorTransfer, InputEvent, InputView, Modifiers, NodeId, Pointer, PointerPhase, Rect, dock::*,
    prelude::*, workspace,
};
use std::{cell::RefCell, rc::Rc};

const W: u32 = 1080;
const H: u32 = 640;
const A: PanelId = PanelId(11);
const B: PanelId = PanelId(12);
const TITLES: [&str; 12] = [
    "A Plan",
    "B Plan",
    "A Side",
    "B Side",
    "A End",
    "B End",
    "A Iso",
    "B Iso",
    "Assembly",
    "Layers",
    "Inspector A",
    "Inspector B",
];

fn layout() -> DockLayout {
    let split = |axis, ratio, first, second| DockNode::Split {
        axis,
        ratio,
        first,
        second,
    };
    DockLayout::new(vec![
        split(Axis::Horizontal, 0.16, 1, 2),
        split(Axis::Vertical, 0.55, 3, 4),
        split(Axis::Horizontal, 0.73, 5, 6),
        DockNode::tabs([PanelId(9)]),
        DockNode::tabs([PanelId(10)]),
        DockNode::tabs((1..=8).map(PanelId).collect::<Vec<_>>()),
        split(Axis::Vertical, 0.5, 7, 8),
        DockNode::tabs([A]),
        DockNode::tabs([B]),
    ])
}
fn app() -> silvan::Result<App<'static>> {
    Ok(App::new()
        .title("Silvan workspace")
        .size(W, H)
        .font(Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?)
        .stylesheet(css!(
            "main {height:100%;background:#edf2f4;color:#173944;display:flex;flex-direction:column}
             header {display:flex;gap:5px;padding:8px;height:50px}
             button {font-size:13px;padding:5px 9px}
             .area {flex:1;min-height:0}
             [role=tab][aria-selected=true] {background:#156470;color:white}
             .panel {background:#f8fafb;height:100%;padding:12px}
             .drawing {background:#173944;height:100%;color:white;padding:24px}
             .drawing h2 {font-size:24px;margin-bottom:14px}
             .drawing p {color:#b7d7dc}
             .part {width:70%;height:42%;background:#3a6a79;border:3px solid #9ee5cd;margin:26px}
             .hole {width:30%;height:40%;background:#173944;border:2px solid #9ee5cd;margin:24px}
             input {width:100%} p {margin:10px 0;font-size:14px}
             footer {height:32px;padding:6px 10px;font-size:14px}
             dialog {top:120px;left:240px;width:520px}"
        )))
}
fn field(v: &InputView<'_>, panel: PanelId) -> NodeId {
    v.document
        .find_id(v.root, &format!("draft{}", panel.0))
        .unwrap()
}
fn document(panel: PanelId) -> DocumentId {
    DocumentId(if panel.0 % 2 == 1 { 101 } else { 202 })
}
fn camera(panel: PanelId) -> ViewId {
    ViewId(1000 + panel.0)
}

#[derive(Clone)]
struct Studio {
    dock: Dock,
    docs: Rc<RefCell<Documents<String>>>,
    revision: Signal<u64>,
    status: Signal<String>,
    host: Rc<RefCell<Option<WindowHandle<native::Message>>>>,
    peer: Option<WindowHandle<native::Message>>,
}
impl Studio {
    fn new() -> Self {
        let panels = TITLES
            .iter()
            .enumerate()
            .map(|(i, t)| {
                Panel::new(
                    PanelId(i as u64 + 1),
                    *t,
                    if i < 8 {
                        [348., 120.]
                    } else if i >= 10 {
                        [170., 125.]
                    } else {
                        [105., 75.]
                    },
                )
            })
            .collect();
        let mut docs = Documents::default();
        docs.open(document(A), "Mounting plate".to_string());
        docs.open(document(B), "Valve cover".to_string());
        for n in 1..=8 {
            let panel = PanelId(n);
            let mut state = ViewState::new(document(panel));
            state.tool = if n % 2 == 1 { "Sketch" } else { "Measure" }.into();
            state.zoom = 1. + n as f64 / 10.;
            docs.attach(camera(panel), state);
        }
        Self {
            dock: Dock::new(panels, layout()).unwrap(),
            docs: Rc::new(RefCell::new(docs)),
            revision: signal(0),
            status: signal(
                "Drag tabs or dividers. Alt + arrows moves a tab. Shift + arrows resizes by 1 px."
                    .into(),
            ),
            host: Default::default(),
            peer: None,
        }
    }
    fn changed(&self) {
        self.revision.update(|n| *n += 1);
        if let Some(parent) = &self.peer {
            parent.send(native::Message::Refresh);
        }
    }
    fn value(&self, panel: PanelId) -> String {
        self.revision.get();
        self.docs
            .borrow()
            .value(document(panel))
            .cloned()
            .unwrap_or_default()
    }
    fn button(&self, label: &'static str, action: native::Action) -> View {
        let host = self.host.clone();
        html! {<button on:click={move |_|if let Some(h)=host.borrow().as_ref(){h.send(native::Message::Action(action));}}>{label}</button>}
    }
    fn inspector(&self, panel: PanelId, floating: bool) -> View {
        use native::Action;
        let [value, write, undo, dirty] = std::array::from_fn(|_| self.clone());
        let name = format!("draft{}", panel.0);
        let label = if panel == A {
            "Part name A"
        } else {
            "Part name B"
        };
        let control = if floating {
            self.button("Dock inspector", Action::Return)
        } else {
            self.button("Float inspector", Action::Float(panel))
        };
        html! {
            <div class="panel">
                <p>{label}</p>
                <input id={name} aria-label={label} value={move ||value.value(panel)}
                    on:input={move |e|{
                        write.docs.borrow_mut().edit(document(panel),e.value().unwrap_or_default().into());
                        write.changed();
                    }}/>
                <p>{move ||{
                    dirty.revision.get();
                    if dirty.docs.borrow().dirty(document(panel)){"Unsaved changes"}else{"Saved"}
                }}</p>
                <button on:click={move |_|{undo.docs.borrow_mut().undo(document(panel));undo.changed();}}>"Undo"</button>
                child { control }
            </div>
        }
    }
    fn body(&self, panel: PanelId) -> View {
        match panel.0 {
            11 | 12 => self.inspector(panel, false),
            9 => html! {<div class="panel"><p>"A   Mount"</p><p>"B   Cover"</p></div>},
            10 => html! {<div class="panel"><p>"01   Outline"</p><p>"02   Bores"</p></div>},
            _ => {
                let [model, status, zoom, change] = std::array::from_fn(|_| self.clone());
                html! {
                    <div class="drawing"><h2>{move ||model.value(panel)}</h2>
                        <p>{move ||{
                            status.revision.get();
                            let docs=status.docs.borrow();
                            let s=docs.view(camera(panel)).unwrap();
                            format!("{}   ·   {:.0}%   ·   {}",TITLES[panel.0 as usize-1],s.zoom*100.,s.tool)
                        }}</p>
                        <div class="part" style={move ||{
                            zoom.revision.get();
                            let z=zoom.docs.borrow().view(camera(panel)).unwrap().zoom;
                            format!("width:{}%",z*38.)
                        }}><div class="hole"></div></div>
                        <button on:click={move |_|{
                            let mut docs=change.docs.borrow_mut();
                            let mut s=docs.view(camera(panel)).unwrap().clone();
                            s.zoom=if s.zoom>=2.{1.}else{s.zoom+0.1};
                            docs.update_view(camera(panel),s);
                            change.changed();
                        }}>"Zoom"</button>
                    </div>
                }
            }
        }
    }
    fn root(&self) -> View {
        use native::Action::*;
        let body = self.clone();
        let dock = workspace(&self.dock, move |id| body.body(id));
        let status = self.status.clone();
        let split = self.button("Split view", Split);
        let hide = self.button("Hide layers", Hide);
        let reopen = self.button("Reopen", Reopen);
        let reset = self.button("Reset", Reset);
        let save = self.button("Save layout", SaveLayout);
        let load = self.button("Restore layout", Load);
        let cancel = self.button("Cancel", Cancel);
        let discard = self.button("Discard changes", Discard);
        let persist = self.button("Save and close", Save);
        html! {
            <main>
                <header>child { split } child { hide } child { reopen }
                    child { save } child { load } child { reset }</header>
                <div class="area">child { dock }</div>
                <footer role="status">{move ||status.get()}</footer>
                <dialog id="close" aria-label="Unsaved documents"><h2>"Save changes before closing?"</h2>
                    <p>"This example keeps document saves in memory."</p>
                    child { persist } child { discard } child { cancel }
                </dialog>
            </main>
        }
    }
}
fn main() -> silvan::Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    if args.iter().any(|a| a == "--bench") {
        return bench::run();
    }
    let cycles = if args.iter().any(|a| a == "--native") {
        100
    } else if args
        .iter()
        .any(|a| a == "--smoke" || a == "--monitor-smoke")
    {
        2
    } else {
        0
    };
    let path = args
        .windows(2)
        .find(|p| p[0] == "--layout")
        .map(|p| p[1].clone());
    native::run(cycles, path)
}
