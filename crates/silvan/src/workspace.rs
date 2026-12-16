use crate::{
    EventData, PointerSampling, Rect, View,
    dock::{Axis, Dock, PanelId},
    html,
};

fn position(dock: &Dock, r: Option<Rect>) -> String {
    let Some(r) = r.filter(|r| !r.is_empty()) else {
        return "display:none".into();
    };
    let origin = dock.bounds();
    format!(
        "position:absolute;left:{}px;top:{}px;width:{}px;height:{}px;overflow:clip",
        r.x - origin.x,
        r.y - origin.y,
        r.width,
        r.height
    )
}

/// Mount a dock in a sized container. Tab and body keys are panel identities,
/// independent of the current group, order or activation. Only detach and close
/// retire a panel. The host supplies the body for each new mount.
pub fn workspace(dock: &Dock, panel: impl Fn(PanelId) -> View + 'static) -> View {
    let [tabs, buttons, panels, bodies, nodes, splitters, preview] =
        std::array::from_fn(|_| dock.clone());
    html!{
        <div class="silvan-dock" style="position:relative;width:100%;height:100%;overflow:clip">
            for id in panels.layout().docked() { body(&bodies,id,panel(id)) }
            for id in tabs.layout().docked() { tab(&buttons,id) }
            for node in nodes.frame().dividers.into_iter().map(|(i,_)|i).collect::<Vec<_>>() { divider(&splitters,node) }
            <div aria-hidden="true" style={move || format!("{};pointer-events:none;background:rgba(55,135,220,0.22);border:2px solid #2477bf",position(&preview,preview.preview()))}></div>
        </div>
    }.with_dock(dock.clone())
}
fn body(dock: &Dock, id: PanelId, panel: View) -> View {
    let label = dock.title(id).unwrap_or_default();
    let d = dock.clone();
    html! {
        <section data-dock-panel={id.0} aria-label={label}
            style={move ||position(&d,d.placement(id).and_then(|p|p.content))}>
            child { panel }
        </section>
    }
}
fn tab(dock: &Dock, id: PanelId) -> View {
    let title = dock.title(id).unwrap_or_default();
    let [active, place, press, motion, release, cancel, click, keys] =
        std::array::from_fn(|_| dock.clone());
    html! {
        <button role="tab" data-dock-tab={id.0}
            aria-selected={move || active.placement(id).is_some_and(|p|p.content.is_some())}
            style={move ||format!("{};padding:2px;font-size:13px",position(&place,place.placement(id).map(|p|p.tab)))}
            on:pointerdown={move |e| {
                e.claim_pointer(PointerSampling::LatestPerFrame);
                press.begin_move(id,e.position().unwrap());
            }}
            on:pointermove={move |e|motion.drag(e.position().unwrap())}
            on:pointerup={move |e|{release.release(e.position().unwrap());e.prevent_default();}}
            on:pointercancel={move |_|cancel.cancel()}
            on:click={move |_|{let _=click.activate(id);}}
            on:keydown={move |e|if let EventData::Key{key,modifiers,..}=&e.data
                && !modifiers.shortcut && keys.navigate(id,key,modifiers.alt){e.prevent_default();}}>
            {title}
        </button>
    }
}
fn divider(dock: &Dock, node: usize) -> View {
    let [place, press, motion, release, cancel, keys, label, value] =
        std::array::from_fn(|_| dock.clone());
    html! {
        <button role="separator" data-dock-divider={node}
            aria-label={move || if label.divider(node).is_some_and(|d|d.axis==Axis::Horizontal){"Resize columns"}else{"Resize rows"}}
            aria-valuenow={move ||value.divider(node).map_or(0.,|d|if d.axis==Axis::Horizontal{d.bounds.x-d.parent.x}else{d.bounds.y-d.parent.y})}
            style={move ||place.divider(node).map(|d|format!("{};cursor:{};padding:0;border:0px;background:#8497a0",
                position(&place,Some(d.bounds)),if d.axis==Axis::Horizontal{"ew-resize"}else{"ns-resize"})).unwrap_or_else(||"display:none".into())}
            on:pointerdown={move |e|{
                e.claim_pointer(PointerSampling::LatestPerFrame);
                press.begin_resize(node,e.position().unwrap());
            }}
            on:pointermove={move |e|motion.drag(e.position().unwrap())}
            on:pointerup={move |e|{release.release(e.position().unwrap());e.prevent_default();}}
            on:pointercancel={move |_|cancel.cancel()}
            on:keydown={move |e|if let EventData::Key{key,modifiers,..}=&e.data && let Some(d)=keys.divider(node){
                let sign=match(d.axis,key.as_str()){
                    (Axis::Horizontal,"ArrowLeft")|(Axis::Vertical,"ArrowUp")=> -1.,
                    (Axis::Horizontal,"ArrowRight")|(Axis::Vertical,"ArrowDown")=>1.,
                    _=>return,
                };
                keys.resize(node,sign*if modifiers.shift{1.}else{10.});
                e.prevent_default();
            }}></button>
    }
}
