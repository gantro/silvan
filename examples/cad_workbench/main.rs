//! Workbench with an in-memory property overlay and opt-in viewport input.
#[cfg(all(feature = "devtools", feature = "accessibility"))]
mod bench;
mod controller;
mod navigation;
#[cfg(all(feature = "devtools", feature = "headless", feature = "accessibility"))]
mod studio;
mod units;
use controller::Message;
#[cfg(feature = "accessibility")]
mod input_replay;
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
        .drawing {flex:1;min-width:0;background:#163546;color:white;padding:12px;overflow:auto}
        .camera-tools {display:flex;gap:4px;margin:6px 0}
        .command-palette {width:290px;padding:6px;background:white;color:#173544}
        .command-palette input, .command-palette button {display:block;width:100%}
        .contrast, .contrast header, .contrast .inspector, .contrast .drawing, .contrast button, .contrast input, .contrast .property-category {background:black;color:white}
        .contrast .drawing p, .contrast .property-error {color:#ffff00}
        .contrast :focus-visible, .drawing :focus-visible {outline:3px solid #ffff00}
        :focus-visible {outline:3px solid #005fcc}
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
    nav: navigation::Navigation,
    contrast: Signal<bool>,
    parts: Explorer,
    grid: PropertyGrid,
    locked: Signal<bool>,
    status: Signal<String>,
    comma: bool,
}
impl Sheet {
    // Both close handlers bring the unresolved text back into keyboard reach.
    fn focus_draft(&self, v: &mut InputView<'_>) -> silvan::Result<()> {
        if let Some(draft) = self.grid.orphaned_drafts().first() {
            self.status
                .set("A part was removed. Copy the draft or discard it before closing.".into());
            v.refresh()?;
            let input = find(v, "data-orphaned-draft", &draft.property.to_string());
            v.focus_node(input)?;
        } else if let Some(id) = self.grid.reveal_draft() {
            self.status
                .set("Close canceled. Apply the draft or press Escape to discard it.".into());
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
        Ok(())
    }

    fn new(comma: bool, keys: &[u64]) -> Self {
        Self::from_snapshot(comma, keys, 100, Default::default())
    }
    fn from_snapshot(
        comma: bool,
        keys: &[u64],
        groups: u64,
        values: std::collections::BTreeMap<(u64, u64), f64>,
    ) -> Self {
        let parts = Explorer::new(
            (0..groups)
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
            move |k, id| {
                if k < 1000 || id == 5 {
                    None
                } else if let Some(&value) = values.get(&(k, id)) {
                    Some(value)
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
            nav: navigation::Navigation::new(),
            contrast: signal(false),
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
        let [undo, redo, unit, items] = std::array::from_fn(|_| self.grid.clone());
        let summary = self.clone();
        let plan = self.nav.view();
        let [contrast, mode] = std::array::from_fn(|_| self.contrast.clone());
        let [pick, visibility] = std::array::from_fn(|_| self.parts.clone());
        let [lock, lock_label] = std::array::from_fn(|_| self.locked.clone());
        let [notice, status] = std::array::from_fn(|_| self.status.clone());
        let comma = self.comma;
        let sheet = self.clone();
        html! {
            <div class={move ||if mode.get(){"sheet contrast"}else{"sheet"}}>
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
                    <button data-open="commands" command="show-popover" commandfor="palette">"Commands"</button>
                    <button data-command="72">"Inspect input"</button>
                    <button data-contrast="" on:click={move |_|contrast.update(|on| *on = !*on)}>"Contrast"</button>
                </header>
                <div class="body">
                    <div class="parts">child{parts}</div>
                    <div class="drawing">
                        <h2 role="status">{move ||summary.summary()}</h2>
                        child{plan}
                        <p>"Widths in mm · first three selected parts"</p>
                        for key in items.selected().into_iter().take(3).collect::<Vec<_>>(){sheet.plate(key)}
                    </div>
                    <div class="inspector">child{grid}</div>
                </div>
                <footer role="status">{move ||status.get()}</footer>
            </div>
        }
    }
    fn summary(&self) -> String {
        let keys = self.grid.selected();
        let hidden = keys
            .iter()
            .filter(|&&k| self.parts.row(k).is_some_and(|p| p.hidden))
            .count();
        let width = match self.grid.state(WIDTH) {
            PropertyValue::Mixed => "mixed widths".into(),
            PropertyValue::Uniform(n) => format!("{n:.3} mm"),
            PropertyValue::Unavailable => "width unavailable".into(),
        };
        format!("{} selected · {width} · {hidden} hidden", keys.len())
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
                {move ||{
                    let Some(row)=parts.row(key) else{return String::new()};
                    if row.hidden{format!("{} hidden",row.label)}
                    else if let Some(w)=text.value(key,WIDTH){format!("{}   {w:.3} mm",row.label)}else{row.label}
                }}
            </div>
        }
    }
}
fn root(a: &Sheet, b: &Sheet) -> (View, Dock, silvan::Commands) {
    let dock = Dock::new(
        vec![
            Panel::new(PanelId(1), "Assembly A", [650., 400.]),
            Panel::new(PanelId(2), "Assembly B", [650., 400.]),
        ],
        DockLayout::new(vec![DockNode::tabs([PanelId(1), PanelId(2)])]),
    )
    .unwrap();
    let commands = navigation::commands(a, b, &dock);
    let palette = silvan::command_palette("palette", &commands);
    let (a, b) = (a.clone(), b.clone());
    let body = workspace(&dock, move |id| {
        if id == PanelId(1) {
            a.panel()
        } else {
            b.panel()
        }
    });
    (
        html! {<main>child{body}child{palette}</main>},
        dock,
        commands,
    )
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

#[test]
fn close_can_focus_and_resolve_a_draft_after_part_removal() -> silvan::Result<()> {
    let a = Sheet::new(false, &[1000, 1002]);
    let b = Sheet::new(false, &[1000]);
    let (ui, dock, commands) = root(&a, &b);
    let mut v = app()?.mount(|| ui)?;
    navigation::setup(&mut v, &a, &b, commands)?;
    let width = find(&v, "data-property-input", "1");
    v.focus_node(width)?;
    replace(&mut v, "17 mm")?;
    a.parts.replace(vec![TreeItem::new(1000, "Plate 1000")])?;
    assert!(a.grid.has_drafts());
    dock.activate(PanelId(1)).unwrap();
    a.focus_draft(&mut v)?;
    let text = find(&v, "data-orphaned-draft", "1");
    assert_eq!(v.focused(), Some(text));
    assert_eq!(v.editor(text).unwrap().value(), "17 mm");
    press(&mut v, "Tab", false)?;
    assert_eq!(v.focused(), Some(find(&v, "data-discard-draft", "1")));
    press(&mut v, "Enter", false)?;
    assert!(!a.grid.has_drafts());
    assert_eq!(a.grid.value(1000, WIDTH), Some(10.));
    a.grid.reformat(WIDTH, "cm", Unit::Cm.format(false, 2))?;
    Ok(())
}

fn main() -> silvan::Result<()> {
    let args = std::env::args().collect::<Vec<_>>();
    if args.get(1).is_some_and(|s| {
        matches!(
            s.as_str(),
            "--studio"
                | "--recovery-smoke"
                | "--scenario"
                | "--endurance"
                | "--frames"
                | "--resize"
                | "--monitor-walk"
                | "--launch"
                | "--fatal"
                | "--recover"
                | "--export"
        )
    }) {
        #[cfg(all(feature = "devtools", feature = "headless", feature = "accessibility"))]
        return studio::run(&args[1..]);
        #[cfg(not(all(feature = "devtools", feature = "headless", feature = "accessibility")))]
        return Err(
            "Build with devtools, headless and accessibility for the integrated workbench.".into(),
        );
    }
    if args.iter().any(|s| s == "--bench") {
        #[cfg(all(feature = "devtools", feature = "accessibility"))]
        return bench::run();
        #[cfg(not(all(feature = "devtools", feature = "accessibility")))]
        return Err("The benchmark requires devtools and accessibility.".into());
    }
    let smoke = args.iter().any(|s| s == "--smoke");
    let input_smoke = args.iter().any(|s| s == "--input-smoke");
    let monitor_smoke = args.iter().any(|s| s == "--monitor-smoke");
    let mut initial_scale = 0.;
    let replay = args.iter().any(|s| s == "--input-replay");
    let comma = args.iter().any(|s| s == "--comma");
    #[cfg(not(feature = "accessibility"))]
    if input_smoke || replay {
        return Err("The input replay requires accessibility.".into());
    }
    let (a, b) = (
        Sheet::new(
            comma,
            if input_smoke || replay {
                &[1000]
            } else {
                &THREE
            },
        ),
        Sheet::new(comma, &[1000]),
    );
    let (ui, dock, commands) = root(&a, &b);
    #[cfg(feature = "accessibility")]
    if replay {
        let mut v = app()?.mount(|| ui)?;
        navigation::setup(&mut v, &a, &b, commands)?;
        return input_replay::run(&mut v, &a, &b);
    }
    let from_stdin = args.iter().any(|s| s == "--controller-stdin");
    if from_stdin && input_smoke {
        return Err("Input smoke uses its own controller stream.".into());
    }
    let mut windows = app()?.windows::<Message>()?;
    let mut phase = 0;
    let success = std::rc::Rc::new(std::cell::Cell::new(false));
    let done = success.clone();
    let h = windows.open(
        |a| a,
        || ui,
        move |event, v, h| {
            match event {
                InputWindowEvent::Presented if monitor_smoke => {
                    let scale = h.placement().unwrap().scale;
                    if phase == 0 {
                        let canvas = find(v, "class", "plan");
                        let r = v.layout.visible_bounds(canvas).unwrap();
                        for (step, dx) in [
                            (silvan::PointerPhase::Down, 0.),
                            (silvan::PointerPhase::Move, 18.),
                        ] {
                            v.handle_device(
                                silvan::devices::DeviceInput::Pen(silvan::devices::PenSample {
                                    id: 11,
                                    phase: step,
                                    position: [r.x + 50. + dx, r.y + 40.],
                                    pressure: Some(0.5),
                                    tilt: [None; 2],
                                }),
                                Modifiers::default(),
                            )?;
                        }
                        assert_eq!(v.captured(), Some(canvas));
                        assert!((a.nav.window_pan(v, canvas)[0] - 18.).abs() < 1e-4);
                        initial_scale = scale;
                        phase = 1;
                        a.status.set("Monitor probe armed".into());
                        return Ok(WindowAction::Refresh);
                    }
                    if phase == 1 && scale != initial_scale {
                        assert!(v.captured().is_none() && !a.nav.active());
                        assert_eq!(a.nav.pose.get(), Default::default());
                        v.focus_node(find(v, "data-property-input", "1"))?;
                        v.handle(InputEvent::Preedit("幅".into(), Some((0, 3))))?;
                        assert!(v.ime_area().is_some());
                        phase = 2;
                        a.status.set("Monitor probe composing".into());
                        return Ok(WindowAction::Refresh);
                    }
                    if phase == 2 && scale == initial_scale {
                        let width = find(v, "data-property-input", "1");
                        assert_eq!(v.focused(), Some(width));
                        assert!(v.editor(width).unwrap().composing());
                        let r = v.layout.visible_bounds(width).unwrap();
                        let caret = v.ime_area().unwrap();
                        assert!(
                            caret.x >= r.x
                                && caret.x <= r.x + r.width
                                && caret.y + caret.height >= r.y
                                && caret.y <= r.y + r.height
                        );
                        v.handle(InputEvent::CancelIme)?;
                        assert_eq!((a.grid.revision(), b.grid.revision()), (0, 0));
                        assert!(v.captured().is_none());
                        a.status.set("Monitor probe passed".into());
                        phase = 3;
                        return Ok(WindowAction::Refresh);
                    }
                }
                InputWindowEvent::Opened => {
                    navigation::setup(v, &a, &b, commands.clone())?;
                    if from_stdin {
                        let w = h.clone();
                        std::thread::spawn(move || controller::forward(std::io::stdin().lock(), w));
                    }
                    return Ok(WindowAction::Refresh);
                }
                #[cfg(feature = "accessibility")]
                InputWindowEvent::Presented if input_smoke => {
                    if phase == 0 {
                        input_replay::run(v, &a, &b)?;
                        let w = h.clone();
                        std::thread::spawn(move || {
                            controller::forward(controller::RECORDING.as_bytes(), w)
                        });
                        phase = 1;
                        return Ok(WindowAction::Refresh);
                    }
                    if phase == 3 {
                        done.set(true);
                        return Ok(WindowAction::Close);
                    }
                }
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
                InputWindowEvent::Message(Message::Packet(packet)) => {
                    if a.nav.trace {
                        println!("axis {packet:?}");
                    }
                    let changed = v.handle_six_axis(packet)?;
                    if input_smoke && a.nav.active() && a.nav.pose.get().rotation[2] > 0. {
                        phase = 2;
                    }
                    if changed {
                        return Ok(WindowAction::Refresh);
                    }
                }
                InputWindowEvent::Message(Message::End) => {
                    if input_smoke {
                        assert_eq!(phase, 2);
                        assert!(!v.device_capabilities().controller_connected);
                        assert!(v.captured().is_none() && !a.nav.active());
                        assert_eq!(a.nav.pose.get().rotation, [0.; 3]);
                        assert!((a.nav.pose.get().pan[0] - 8.).abs() < 1e-4);
                        assert_eq!(a.grid.revision(), 3);
                        phase = 3;
                        println!(
                            "Controller worker disconnected during orbit. No capture or extra edit."
                        );
                    }
                    v.handle_six_axis(silvan::devices::SixAxis::Disconnected)?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(Message::Close) => {
                    if let Some((index, sheet)) = [&a, &b]
                        .into_iter()
                        .enumerate()
                        .find(|(_, s)| s.grid.has_drafts())
                    {
                        dock.activate(PanelId(index as u64 + 1))
                            .map_err(|e| e.to_string())?;
                        sheet.focus_draft(v)?;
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
    windows.on_close_requested(&h, || Message::Close)?;
    windows.run()?;
    if smoke || input_smoke {
        assert!(success.get())
    }
    Ok(())
}
