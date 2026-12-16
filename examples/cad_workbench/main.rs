//! M7 workbench. The property controller owns an in-memory overlay on immutable part data.
#[cfg(all(feature = "devtools", feature = "accessibility"))]
mod bench;
mod units;
use silvan::{
    Explorer, InputEvent, InputView, Modifiers, NodeId, TreeItem, dock::*, explorer, prelude::*,
    properties::*, property_grid_with, workspace,
};
use units::Unit;
const WIDTH: u64 = 1;
const THREE: [u64; 3] = [1000, 1002, 1004];
const COUNT: usize = 200;

fn app() -> silvan::Result<App<'static>> {
    Ok(App::new()
        .title("Silvan CAD workbench")
        .size(1080, 660)
        .font(Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?)
        .stylesheet(css!(
            "main {height:100%;background:#edf2f5;color:#173544}
        .sheet {display:flex;flex-direction:column;height:100%}
        header {padding:8px;display:flex;gap:6px;background:#d8e5ea}
        .body {display:flex;flex:1;min-height:0}
        .parts {width:22%;min-height:0}
        .drawing {flex:1;min-width:0;background:#163546;color:white;padding:18px}
        h2 {font-size:20px;margin-bottom:10px}
        .drawing p {color:#bbe0e2;margin-bottom:14px;font-size:14px}
        .plate {padding:14px;background:#246179;border:2px solid #7ed5d6;margin:0 0 12px}
        .inspector {width:46%;padding:8px;background:#fafcfd}
        .property-row {padding:5px 2px;font-size:14px}
        .property-category {background:#d8e5ea;margin-top:6px}
        .property-error {font-size:13px}
        input {font-size:14px}
        input[data-silvan-invalid]{border:1px solid #bc312b}
        button {font-size:13px;padding:6px 8px}
        [role=tab][aria-selected=true]{background:#166b70;color:white}
        footer {padding:8px 12px;font-size:14px}"
        )))
}

fn catalog(comma: bool) -> Vec<PropertySpec> {
    (1..=COUNT as u64)
        .map(|id| {
            let group = (id - 1) / 8;
            let category = if group == 0 {
                "Dimensions".into()
            } else {
                format!("Feature {group:02}")
            };
            let label = match id {
                1 => "Width".into(),
                2 => "Height".into(),
                3 => "Bore diameter".into(),
                4 => "Stock thickness".into(),
                5 => "Thread depth".into(),
                6 => "Edge radius".into(),
                7 => "Hole spacing".into(),
                8 => "Chamfer".into(),
                _ => format!("Distance {id:03}"),
            };
            let spec = PropertySpec::new(id, category, label, "mm", 10., Unit::Mm.format(comma, 3));
            if id == 4 { spec.read_only() } else { spec }
        })
        .collect()
}
fn select(parts: &Explorer, keys: &[u64]) {
    for (i, &key) in keys.iter().enumerate() {
        assert!(parts.select(
            key,
            Modifiers {
                shortcut: i != 0,
                ..Default::default()
            }
        ));
    }
}
#[derive(Clone)]
struct Sheet {
    parts: Explorer,
    grid: PropertyGrid,
    locked: Signal<bool>,
    status: Signal<String>,
    comma: bool,
}
impl Sheet {
    fn new(comma: bool, keys: &[u64]) -> Self {
        let parts = Explorer::new(
            (0..100)
                .map(|group| {
                    TreeItem::new(group, format!("Group {group:02}")).with_children(
                        (0..100)
                            .map(|index| {
                                let key = 1000 + group * 100 + index;
                                TreeItem::new(key, format!("Plate {key}"))
                            })
                            .collect(),
                    )
                })
                .collect(),
        )
        .unwrap();
        parts.set_expanded(0, true);
        select(&parts, keys);
        parts.reveal(0);
        let locked = signal(false);
        let lock = locked.clone();
        let grid = PropertyGrid::new(
            &parts,
            catalog(comma),
            8,
            |k, id| {
                if k < 1000 || id == 5 {
                    None
                } else if id == 1 {
                    Some(10. + (k - 1000) as f64 / 10.)
                } else {
                    Some(4. + id as f64)
                }
            },
            move |key, _, _| {
                if key == 1002 && lock.get() {
                    Err("Part is locked.".into())
                } else {
                    Ok(())
                }
            },
        )
        .unwrap();
        Self {
            parts,
            grid,
            locked,
            comma,
            status: signal(
                "Enter applies a draft. Escape cancels. Alt + arrows moves between cells.".into(),
            ),
        }
    }
    fn panel(&self) -> View {
        let parts = explorer("Assembly", &self.parts);
        let grid = property_grid_with(&self.grid, |spec, field| {
            if spec.id != 3 {
                return None;
            }
            let f = field.clone();
            Some(html!{<input aria-label="Bore diameter (mm)" style="width:100%;min-width:0"/>}.with_validation(field).map(|input|{
                html!{<div style="display:flex;align-items:center"><span>"Ø"</span><div style="flex:1;min-width:0">child{input}</div>
                <button aria-label="Set bore diameter to eight millimetres" on:click={move |_|{let _=f.set_value("8");}}>"8"</button></div>}
            }).unwrap())
        });
        let [undo, redo, unit, summary, items] = std::array::from_fn(|_| self.grid.clone());
        let [pick, visibility] = std::array::from_fn(|_| self.parts.clone());
        let [lock, lock_label] = std::array::from_fn(|_| self.locked.clone());
        let [notice, status] = std::array::from_fn(|_| self.status.clone());
        let comma = self.comma;
        let sheet = self.clone();
        html! {
            <div class="sheet">
                <header>
                    <button on:click={move |_|select(&pick,&THREE)}>"Select three"</button>
                    <button on:click={move |_|{undo.undo();}}>"Undo"</button>
                    <button on:click={move |_|{redo.redo();}}>"Redo"</button>
                    <button on:click={move |_|{
                        let old=unit.spec(WIDTH).unwrap().unit;
                        let index=Unit::ALL.iter().position(|u|u.name()==old).unwrap();
                        let next=Unit::ALL[(index+1)%Unit::ALL.len()];
                        notice.set(match unit.reformat(WIDTH,next.name(),next.format(comma,3)){
                            Ok(())=>format!("Width in {}",next.name()),Err(reason)=>reason
                        });
                    }}>"Change width units"</button>
                    <button on:click={move |_|lock.update(|n| *n = !*n)}>{move ||if lock_label.get(){"Unlock 1002"}else{"Lock 1002"}}</button>
                    <button on:click={move |_|for k in visibility.selected(){visibility.toggle_visibility(k);}}>"Toggle visibility"</button>
                </header>
                <div class="body">
                    <div class="parts">child{parts}</div>
                    <div class="drawing">
                        <h2>{move ||format!("{} selected",summary.selected().len())}</h2>
                        <p>"Plate widths in millimetres · first three selected parts"</p>
                        for key in items.selected().into_iter().take(3).collect::<Vec<_>>(){sheet.plate(key)}
                    </div>
                    <div class="inspector">child{grid}</div>
                </div>
                <footer role="status">{move ||status.get()}</footer>
            </div>
        }
    }
    fn plate(&self, key: u64) -> View {
        let [size, text] = std::array::from_fn(|_| self.grid.clone());
        let parts = self.parts.clone();
        let hidden = parts.clone();
        html! {
            <div class="plate" style={move ||{
                let w=size.value(key,WIDTH).unwrap_or(0.);
                let color=if hidden.row(key).is_some_and(|p|p.hidden){"transparent"}else{"#246179"};
                format!("width:{}%;background:{color}",(w*5.).clamp(48.,100.))
            }}>
                {move ||if parts.row(key).is_some_and(|p|p.hidden){format!("Plate {key} hidden")}
                    else if let Some(w)=text.value(key,WIDTH){format!("Plate {key}   {w:.3} mm")}else{"Group".into()}}
            </div>
        }
    }
}
fn root(a: &Sheet, b: &Sheet) -> (View, Dock) {
    let dock = Dock::new(
        vec![
            Panel::new(PanelId(1), "Assembly A", [650., 400.]),
            Panel::new(PanelId(2), "Assembly B", [650., 400.]),
        ],
        DockLayout::new(vec![DockNode::tabs([PanelId(1), PanelId(2)])]),
    )
    .unwrap();
    let (a, b) = (a.clone(), b.clone());
    let body = workspace(&dock, move |id| {
        if id == PanelId(1) {
            a.panel()
        } else {
            b.panel()
        }
    });
    (html! {<main>child{body}</main>}, dock)
}
fn find(v: &InputView<'_>, attr: &str, value: &str) -> NodeId {
    v.document
        .subtree(v.root)
        .into_iter()
        .find(|&id| {
            v.document.node(id).unwrap().attribute(attr) == Some(value)
                && v.layout.bounds(id).is_some()
        })
        .unwrap_or_else(|| panic!("Missing {attr}={value}"))
}
fn press(v: &mut InputView<'_>, key: &str, shortcut: bool) -> silvan::Result<()> {
    v.handle(InputEvent::Key {
        key: key.into(),
        pressed: true,
        repeat: false,
        text: None,
        modifiers: Modifiers {
            shortcut,
            ..Default::default()
        },
    })?;
    Ok(())
}
fn replace(v: &mut InputView<'_>, s: &str) -> silvan::Result<()> {
    press(v, "a", true)?;
    v.handle(InputEvent::Commit(s.into()))?;
    Ok(())
}
fn verify(v: &mut InputView<'_>, a: &Sheet, b: &Sheet) -> silvan::Result<()> {
    let g = &a.grid;
    let width = find(v, "data-property-input", "1");
    let values = || THREE.map(|k| g.value(k, WIDTH).unwrap());
    let original = values();
    assert_eq!(original, [10., 10.2, 10.4]);
    assert_eq!(g.selected(), THREE);
    assert_eq!(v.editor(width).unwrap().value(), "1 mm + 2 deg");
    v.focus_node(width)?;
    for bad in ["1 mm + 2 deg", "1/0", "NaN", "inf", "1e999"] {
        replace(v, bad)?;
        press(v, "Enter", false)?;
        assert!(g.field(WIDTH).unwrap().error().is_some());
        assert_eq!(g.history_depth(), (0, 0));
        assert_eq!(original, values());
    }
    a.locked.set(true);
    replace(v, "1/2 in + 2 mm")?;
    press(v, "Enter", false)?;
    assert!(g.field(WIDTH).unwrap().error().unwrap().contains("1002"));
    assert_eq!(original, values());
    assert_eq!(g.history_depth(), (0, 0));
    a.locked.set(false);
    press(v, "Enter", false)?;
    assert_eq!(values(), [14.7; 3]);
    press(v, "z", true)?;
    assert_eq!(values(), original);
    press(v, "y", true)?;
    assert_eq!(values(), [14.7; 3]);
    assert_eq!(g.revision(), 3);
    assert_eq!(v.focused(), Some(width));
    for unit in [Unit::Inch, Unit::Foot, Unit::M, Unit::Cm, Unit::Mm] {
        g.reformat(WIDTH, unit.name(), unit.format(a.comma, 3))?;
        v.refresh()?;
        assert_eq!(values(), [14.7; 3]);
    }
    assert_eq!(b.grid.revision(), 0);
    assert_eq!(b.grid.value(1000, WIDTH), Some(10.));
    assert!(!g.has_drafts());
    println!("Verified mixed edit, rollback, undo, redo, five unit changes and close recovery.");
    Ok(())
}

fn main() -> silvan::Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    if args.iter().any(|s| s == "--bench") {
        #[cfg(all(feature = "devtools", feature = "accessibility"))]
        return bench::run();
        #[cfg(not(all(feature = "devtools", feature = "accessibility")))]
        return Err("The benchmark requires devtools and accessibility.".into());
    }
    let smoke = args.iter().any(|s| s == "--smoke");
    let comma = args.iter().any(|s| s == "--comma");
    let (a, b) = (Sheet::new(comma, &THREE), Sheet::new(comma, &[1000]));
    let (ui, dock) = root(&a, &b);
    let mut windows = app()?.windows::<()>()?;
    let mut phase = 0;
    let success = std::rc::Rc::new(std::cell::Cell::new(false));
    let done = success.clone();
    let h = windows.open(
        |a| a,
        || ui,
        move |event, v, h| {
            match event {
                InputWindowEvent::Presented if smoke && phase == 0 => {
                    phase = 1;
                    let id = find(v, "data-property-input", "1");
                    v.focus_node(id)?;
                    replace(v, "1 mm + 2 deg")?;
                    press(v, "Enter", false)?;
                    a.grid.set_page(2);
                    a.parts.select(1001, Default::default());
                    dock.activate(PanelId(2)).map_err(|e| e.to_string())?;
                    v.refresh()?;
                    assert!(v.document.node(id).is_none());
                    h.request_close()?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(()) => {
                    if let Some((index, sheet)) = [&a, &b]
                        .into_iter()
                        .enumerate()
                        .find(|(_, s)| s.grid.has_drafts())
                    {
                        let text = "Close canceled. Apply the draft or press Escape to discard it.";
                        a.status.set(text.into());
                        b.status.set(text.into());
                        dock.activate(PanelId(index as u64 + 1))
                            .map_err(|e| e.to_string())?;
                        if let Some(id) = sheet.grid.reveal_draft() {
                            v.refresh()?;
                            let row = find(v, "data-property-row", &id.to_string());
                            if let Some(field) = v
                                .document
                                .subtree(row)
                                .into_iter()
                                .find(|&n| v.editor(n).is_some())
                            {
                                v.focus_node(field)?;
                            }
                        }
                        if smoke {
                            assert_eq!(phase, 1);
                            assert_eq!(v.focused(), Some(find(v, "data-property-input", "1")));
                            phase = 2;
                        }
                        return Ok(WindowAction::Refresh);
                    }
                    done.set(true);
                    return Ok(WindowAction::Close);
                }
                InputWindowEvent::Presented if smoke && phase == 2 => {
                    phase = 3;
                    verify(v, &a, &b)?;
                    h.request_close()?;
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    windows.on_close_requested(&h, || ())?;
    windows.run()?;
    if smoke {
        assert!(success.get())
    }
    Ok(())
}
