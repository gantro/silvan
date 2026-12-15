use silvan::{
    App, Color, CustomElement, Font, InputEvent, InputView, MeasureConstraints, Modifiers,
    PaintCommand, Pointer, PointerPhase, Rect, TableColumn, TablePosition, View,
    accesskit::{Action, ActionRequest, Role, TreeId},
    component, css, html, virtual_table,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

#[path = "virtual_table/editable.rs"]
mod editable;

fn app() -> App<'static> {
    App::new().size(240, 96).font(
        Font::from_bytes(
            include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )
        .unwrap(),
    )
}
fn key(v: &mut InputView<'_>, name: &str, shortcut: bool) {
    v.handle(InputEvent::Key {
        key: name.into(),
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            shortcut,
            ..Default::default()
        },
        text: None,
    })
    .unwrap();
}
#[derive(Clone, Default)]
struct Record {
    value: Rc<Cell<u32>>,
    alive: Rc<Cell<i32>>,
    measures: Rc<Cell<u32>>,
    pointer: Rc<Cell<Option<[f32; 2]>>>,
}
struct Meter(Record);
impl Drop for Meter {
    fn drop(&mut self) {
        self.0.alive.set(self.0.alive.get() - 1);
    }
}
impl CustomElement for Meter {
    fn revision(&self) -> u64 {
        self.0.value.get().into()
    }
    fn measure(&self, c: MeasureConstraints) -> [f32; 2] {
        self.0.measures.set(self.0.measures.get() + 1);
        [
            c.known[0].unwrap_or(18. + 10. * self.0.value.get() as f32),
            c.known[1].unwrap_or(16.),
        ]
    }
    fn baseline(&self, _: [f32; 2]) -> Option<f32> {
        Some(12.)
    }
    fn pointer(&self, _: Pointer, phase: PointerPhase, p: [f32; 2]) {
        if phase == PointerPhase::Down {
            self.0.pointer.set(Some(p));
        }
    }
    fn interactive(&self) -> bool {
        true
    }
    fn activate(&self) {
        self.0.value.set(self.0.value.get() + 1);
    }
    fn paint(&self, [w, h]: [f32; 2], out: &mut Vec<PaintCommand>) {
        out.push(PaintCommand::FillRect(
            Rect::new(0., 0., w, h),
            Color([12, 80, 31, 255]),
        ));
    }
}
#[component]
fn meter_cell(key: u64, state: Record) -> View {
    state.alive.set(state.alive.get() + 1);
    html! {<td id={format!("meter-{key}")} aria-label={format!("Meter {key}")}/>}
        .with_custom_element(Meter(state))
        .expect("empty custom leaf")
}
#[test]
fn virtual_grid_navigates_sorts_and_restores_record_state() {
    let records = Rc::new((0..1_000).map(|_| Record::default()).collect::<Vec<_>>());
    let mounted = records.clone();
    let (grid, model) = virtual_table(
        "Index",
        (0..1000).collect(),
        vec![
            TableColumn::new("Note", 100.),
            TableColumn::new("Rating", 100.),
        ],
        24.,
        1,
        |_, a, b| a.cmp(&b),
        move |id, col| {
            if col == 0 {
                html! {<td>{id}</td>}
            } else {
                meter_cell(MeterCellProps {
                    key: id,
                    state: mounted[id as usize].clone(),
                })
            }
        },
    )
    .unwrap();
    let mut v = app().mount(|| grid).unwrap();
    let tree = v.accessibility_tree(1.);
    let (_, grid) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Grid)
        .unwrap();
    assert_eq!(
        (grid.row_count(), grid.column_count()),
        (Some(1001), Some(2))
    );
    let header = grid.active_descendant().unwrap();
    assert_eq!(
        tree.nodes
            .iter()
            .find(|(id, _)| *id == header)
            .unwrap()
            .1
            .role(),
        Role::ColumnHeader
    );
    key(&mut v, "Tab", false);
    key(&mut v, "ArrowRight", false);
    key(&mut v, "ArrowDown", false);
    key(&mut v, "Enter", false);
    assert_eq!(records[0].value.get(), 1);
    let old = v.document.find_id(v.root, "meter-0").unwrap();
    assert_eq!(model.selected(), Some(0));
    key(&mut v, "ArrowUp", false);
    key(&mut v, "Enter", false);
    assert_eq!(model.sort(), Some((1, silvan::SortDirection::Ascending)));
    assert_eq!(Some(old), v.document.find_id(v.root, "meter-0"));
    key(&mut v, "Enter", false);
    assert_eq!(model.row_index(0), Some(999));
    assert_eq!(model.selected(), Some(0));
    assert_eq!(records[0].alive.get(), 0);
    key(&mut v, "End", true);
    assert_eq!(
        model.active(),
        TablePosition {
            record: Some(0),
            column: 1
        }
    );
    let new = v.document.find_id(v.root, "meter-0").unwrap();
    assert_ne!(old, new);
    assert_eq!(records[0].value.get(), 1);
    assert_eq!(records[0].alive.get(), 1);
    let tree = v.accessibility_tree(1.);
    let (_, grid) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Grid)
        .unwrap();
    let cell = grid.active_descendant().unwrap();
    let n = &tree.nodes.iter().find(|(id, _)| *id == cell).unwrap().1;
    assert_eq!(n.role(), Role::GridCell);
    assert_eq!((n.row_index(), n.column_index()), (Some(1000), Some(1)));
    assert_eq!(n.label(), Some("Meter 0"));
    let (row_id, row) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Row && node.children().contains(&cell))
        .unwrap();
    assert_eq!(row.row_index(), Some(1000));
    assert_eq!(row.is_selected(), Some(true));
    assert!(tree.nodes.iter().any(|(id, n)| n.role() == Role::RowGroup
        && grid.children().contains(id)
        && n.children().contains(row_id)));
    assert!(
        v.accessibility_action(&ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: cell,
            data: None
        })
        .unwrap()
    );
    assert_eq!(records[0].value.get(), 2);
    let area = v.layout.bounds(new).unwrap();
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        v.handle(InputEvent::Pointer {
            pointer: Pointer::Mouse,
            phase,
            position: [area.x + 7., area.y + 8.],
        })
        .unwrap();
    }
    assert_eq!(records[0].pointer.get(), Some([7., 8.]));
    assert_eq!(records[0].value.get(), 3);
    // Wheel scrolling can evict the active record without changing its logical selection.
    v.handle(InputEvent::Scroll {
        position: [12., 60.],
        delta: [0., -5000.],
    })
    .unwrap();
    assert_eq!(records[0].alive.get(), 0);
    assert_eq!(model.selected(), Some(0));
    assert!(
        !v.accessibility_action(&ActionRequest {
            action: Action::Click,
            target_tree: TreeId::ROOT,
            target_node: cell,
            data: None
        })
        .unwrap()
    );
    v.handle(InputEvent::Scroll {
        position: [12., 60.],
        delta: [0., 5000.],
    })
    .unwrap();
    assert_eq!(records[0].alive.get(), 1);
    assert_eq!(records[0].value.get(), 3);
    assert_ne!(v.document.find_id(v.root, "meter-0"), Some(new));
    key(&mut v, "Home", true);
    key(&mut v, "ArrowDown", false);
    assert_eq!(model.active().record, Some(999));
    key(&mut v, "PageDown", false);
    assert_eq!(model.active().record, Some(996));
    key(&mut v, "PageUp", false);
    key(&mut v, "ArrowRight", false);
    key(&mut v, " ", false);
    assert_eq!(records[999].value.get(), 1);
    assert!(model.window().rows.len() <= 5);
    assert!(v.document.subtree(v.root).len() < 55);
    drop(v);
    assert!(records.iter().all(|s| s.alive.get() == 0));
}

#[test]
fn measured_cells_map_transformed_content_coordinates_and_instances_are_independent() {
    let (a, b) = (Record::default(), Record::default());
    let first = a.clone();
    let second = b.clone();
    let clicks = Rc::new(RefCell::new(Vec::new()));
    let event_owner = Rc::downgrade(&clicks);
    let mut v = app()
        .stylesheet(css!(
            "main{display:flex;align-items:start} td{padding:2px;transform:scale(1.5)}"
        ))
        .mount(|| {
            html! {
                <main>
                    child { meter_cell(MeterCellProps { key: 7, state: first }) }
                    child { meter_cell(MeterCellProps { key: 8, state: second }) }
                </main>
            }
        })
        .unwrap();
    let id = v.document.find_id(v.root, "meter-7").unwrap();
    let other = v.document.find_id(v.root, "meter-8").unwrap();
    v.document
        .listen(id, "click", false, move |_| clicks.borrow_mut().push(1));
    let r = v.layout.bounds(id).unwrap();
    let old_width = v.layout.bounds(other).unwrap().width;
    let measures = a.measures.get();
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        v.handle(InputEvent::Pointer {
            pointer: Pointer::Mouse,
            phase,
            position: [r.x + 9., r.y + 12.],
        })
        .unwrap();
        assert!(!v.can_coalesce_mouse_moves());
    }
    assert_eq!(a.pointer.get(), Some([4., 6.]));
    assert_eq!(a.value.get(), 1);
    assert!(a.measures.get() > measures);
    assert!((v.layout.bounds(id).unwrap().width - r.width - 15.).abs() < 0.001);
    assert_eq!(b.value.get(), 0);
    assert_eq!(v.layout.bounds(other).unwrap().width, old_width);
    // A custom measurement revision can change without input or DOM edits.
    let measures = a.measures.get();
    v.refresh().unwrap();
    assert_eq!(a.measures.get(), measures);
    a.value.set(2);
    v.refresh().unwrap();
    assert!(a.measures.get() > measures);
    assert!((v.layout.bounds(id).unwrap().width - r.width - 30.).abs() < 0.001);
    assert!(v.document.unmount(id));
    v.refresh().unwrap();
    assert_eq!(a.alive.get(), 0);
    assert_eq!(b.alive.get(), 1);
    assert!(event_owner.upgrade().is_none());
    assert!(v.document.unmount(v.root));
    assert_eq!(b.alive.get(), 0);
}

#[path = "../examples/note_index/component.rs"]
mod note_index;

#[test]
fn note_index_keeps_mounted_identity_and_reveals_columns() {
    let (table, model) = note_index::note_index(note_index::NoteIndexProps { count: 6 }).unwrap();
    let mut view = app()
        .size(250, 240)
        .stylesheet(note_index::stylesheet())
        .mount(|| table)
        .unwrap();
    key(&mut view, "Tab", false);
    key(&mut view, "ArrowDown", false);
    key(&mut view, "End", false);
    key(&mut view, "Enter", false);
    assert_eq!(model.selected(), Some(1));
    assert!(view.layout.scroll_offset(view.root).unwrap()[0] > 0.);
    let labeled = |view: &InputView| {
        let tree = view.accessibility_tree(1.);
        tree.nodes
            .iter()
            .find(|(_, node)| node.label() == Some("Note 1: review 1/4"))
            .unwrap()
            .0
    };
    let semantic_id = labeled(&view);
    let row = view
        .document
        .subtree(view.root)
        .into_iter()
        .find(|&id| view.document.node(id).unwrap().attribute("data-record") == Some("1"))
        .unwrap();
    key(&mut view, "ArrowUp", false);
    key(&mut view, "ArrowLeft", false);
    key(&mut view, "Enter", false);
    assert_eq!(model.sort(), Some((1, silvan::SortDirection::Ascending)));
    assert_eq!(model.row_index(1), Some(2));
    assert_eq!(model.selected(), Some(1));
    assert_eq!(
        view.document.node(row).unwrap().attribute("data-record"),
        Some("1")
    );
    let tree = view.accessibility_tree(1.);
    assert!(
        tree.nodes
            .iter()
            .any(|(_, node)| node.role() == Role::ColumnHeader
                && node.column_index() == Some(1)
                && node.sort_direction() == Some(silvan::accesskit::SortDirection::Ascending))
    );
    assert!(model.select(TablePosition {
        record: Some(1),
        column: 2
    }));
    view.refresh().unwrap();
    assert_eq!(labeled(&view), semantic_id);
    key(&mut view, "Home", false);
    assert_eq!(view.layout.scroll_offset(view.root).unwrap()[0], 0.);
}

#[test]
fn table_validates_dimensions_and_accepts_empty_data() {
    let build = |keys, widths: Vec<f32>, height| {
        virtual_table(
            "Index",
            keys,
            widths
                .into_iter()
                .map(|w| TableColumn::new("A", w))
                .collect(),
            height,
            1,
            |_, a, b| a.cmp(&b),
            |_, _| html! {<td/>},
        )
    };
    assert!(matches!(
        build(vec![2, 2], vec![40.], 24.),
        Err(silvan::CollectionError::DuplicateKey(
            silvan::DuplicateKey {
                key: 2,
                first_index: 0,
                duplicate_index: 1
            }
        ))
    ));
    assert!(build(vec![], vec![], 24.).is_err());
    assert!(build(vec![], vec![f32::NAN], 24.).is_err());
    assert!(build(vec![], vec![40.], 0.).is_err());
    let (table, model) = build(vec![], vec![40.], 24.).unwrap();
    let mut view = app().mount(|| table).unwrap();
    key(&mut view, "Tab", false);
    key(&mut view, "End", true);
    key(&mut view, "Enter", false);
    assert_eq!(model.active().record, None);
    assert!(model.window().rows.is_empty());
    assert!(!model.select(TablePosition {
        record: Some(0),
        column: 0
    }));
    assert!(model.sort_by_column(1).is_err());
}

#[test]
fn custom_baselines_and_paint_use_the_content_box() {
    struct Leaf(Rc<Cell<[f32; 2]>>);
    impl CustomElement for Leaf {
        fn measure(&self, _: MeasureConstraints) -> [f32; 2] {
            [20., 16.]
        }
        fn baseline(&self, size: [f32; 2]) -> Option<f32> {
            self.0.set(size);
            Some(10.)
        }
        fn paint(&self, [w, h]: [f32; 2], out: &mut Vec<PaintCommand>) {
            out.push(PaintCommand::FillRect(
                Rect::new(0., 0., w, h),
                Color([12, 80, 31, 255]),
            ));
        }
    }
    fn has_paint(commands: &[PaintCommand]) -> bool {
        commands.iter().any(|c| match c {
            PaintCommand::FillRect(rect, Color([12, 80, 31, 255])) => {
                *rect == Rect::new(0., 0., 20., 16.)
            }
            PaintCommand::Group(_, children) => has_paint(children),
            _ => false,
        })
    }
    let size = Rc::new(Cell::new([0., 0.]));
    let other = Rc::new(Cell::new([0., 0.]));
    let first = size.clone();
    let v = app()
        .stylesheet(css!(
            "main{display:flex;align-items:baseline} #padded{padding:5px}"
        ))
        .mount(|| {
            html! {<main>
                child { html!{<span id="padded"/>}.with_custom_element(Leaf(first)).expect("empty custom leaf") }
                child { html!{<span id="plain"/>}.with_custom_element(Leaf(other)).expect("empty custom leaf") }
            </main>}
        })
        .unwrap();
    let bounds = |name| {
        v.layout
            .bounds(v.document.find_id(v.root, name).unwrap())
            .unwrap()
    };
    assert_eq!(bounds("padded").y + 5., bounds("plain").y);
    assert_eq!(size.get(), [20., 16.]);
    assert!(has_paint(&v.scene(Color([0; 4])).commands));
}

#[test]
fn component_properties_support_a_named_generic_type() {
    #[component(NoteProps)]
    fn note<T>(key: T, #[cfg(any())] unused: u8) -> View
    where
        T: std::fmt::Display,
    {
        let label = key.to_string();
        html! { <td>{label}</td> }
    }
    let mut document = silvan::Document::new();
    let a = document.mount(note(NoteProps { key: 42_u64 }));
    let b = document.mount(note(NoteProps { key: "river" }));
    let text = |id| {
        let child = document.node(id).unwrap().children()[0];
        document.node(child).unwrap().text().unwrap()
    };
    assert_eq!((text(a), text(b)), ("42", "river"));
}

#[test]
fn tab_moves_between_independent_note_indexes() {
    let mut view = app()
        .size(530, 300)
        .stylesheet(note_index::stylesheet())
        .mount(|| {
            html! {
                <main style="display:grid;grid-template-rows:150px 150px">
                    for count in [4_usize, 8] {
                        note_index::note_index(note_index::NoteIndexProps { count }).unwrap().0
                    }
                </main>
            }
        })
        .unwrap();
    key(&mut view, "Tab", false);
    key(&mut view, "ArrowDown", false);
    key(&mut view, "End", false);
    key(&mut view, "Enter", false);
    let first = view.accessibility_tree(1.).focus;
    key(&mut view, "Tab", false);
    let tree = view.accessibility_tree(1.);
    let grids = tree
        .nodes
        .iter()
        .filter(|(_, n)| n.role() == Role::Grid)
        .collect::<Vec<_>>();
    assert_eq!(grids.len(), 2);
    assert_eq!((first, grids[0].1.row_count()), (grids[0].0, Some(5)));
    assert_eq!((tree.focus, grids[1].1.row_count()), (grids[1].0, Some(9)));
    for level in [0, 1] {
        let name = format!("Note 1: review {level}/4");
        assert_eq!(
            tree.nodes
                .iter()
                .filter(|(_, n)| n.label() == Some(name.as_str()))
                .count(),
            1
        );
    }
    assert_eq!(
        tree.nodes
            .iter()
            .find(|(id, _)| Some(*id) == grids[1].1.active_descendant())
            .unwrap()
            .1
            .role(),
        Role::ColumnHeader
    );
}
