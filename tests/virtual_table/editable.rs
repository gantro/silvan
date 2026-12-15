use super::*;
use silvan::{NodeId, TableViewport, VirtualTable};

fn tasks(keys: Vec<u64>, builds: Rc<Cell<usize>>) -> (View, VirtualTable) {
    virtual_table(
        "Tasks",
        keys,
        vec![
            TableColumn::new("Name", 100.),
            TableColumn::new("Timeline", 480.),
        ],
        24.,
        1,
        |_, a, b| a.cmp(&b),
        move |key, column| {
            builds.set(builds.get() + 1);
            let label = format!("Task {key}/{column}");
            html! { <td id={format!("cell-{key}-{column}")} aria-label={label}>{key}</td> }
        },
    )
    .unwrap()
}

fn cell(v: &InputView<'_>, key: u64, column: usize) -> NodeId {
    v.document
        .find_id(v.root, &format!("cell-{key}-{column}"))
        .unwrap()
}

fn body(v: &InputView<'_>) -> NodeId {
    v.document
        .subtree(v.root)
        .into_iter()
        .find(|&id| v.document.node(id).unwrap().tag() == Some("tbody"))
        .unwrap()
}

fn scroll(v: &mut InputView<'_>, delta: [f32; 2]) {
    assert!(
        v.handle(InputEvent::Scroll {
            position: [30., 46.],
            delta
        })
        .unwrap()
    );
}

fn drag(v: &mut InputView<'_>, pointer: Pointer, start: [f32; 2], end: [f32; 2]) {
    for (phase, position) in [
        (PointerPhase::Down, start),
        (PointerPhase::Move, end),
        (PointerPhase::Up, end),
    ] {
        v.handle(InputEvent::Pointer {
            pointer,
            phase,
            position,
        })
        .unwrap();
    }
}

#[test]
fn nested_and_transformed_tables_keep_native_wheel_routing() {
    let (grid, table) = tasks((1..=20).collect(), Rc::default());
    let mut v = app()
        .mount(|| {
            html! {
                <main style="height:100%;overflow:auto">
                    <section style="height:90px">
                        child { grid }
                    </section>
                    <div style="height:240px"/>
                </main>
            }
        })
        .unwrap();
    assert_eq!(v.table_wheel_target([30., 46.]), None);
    let limit = v.layout.scroll_limit(body(&v)).unwrap()[1];
    scroll(&mut v, [0., limit + 12.]);
    assert_eq!(table.viewport().offset[1], limit);
    assert_eq!(v.layout.scroll_offset(v.root).unwrap()[1], 12.);

    let (grid, table) = tasks((1..=20).collect(), Rc::default());
    let mut v = app()
        .stylesheet(css!("table{transform-origin:0 0;transform:scale(0.5)}"))
        .mount(|| grid)
        .unwrap();
    let position = [15., 25.];
    assert_eq!(v.table_wheel_target(position), None);
    v.handle(InputEvent::Scroll {
        position,
        delta: [0., 12.],
    })
    .unwrap();
    assert_eq!(table.viewport().offset[1], 24.);
}

#[test]
fn partial_scroll_updates_a_bound_overlay_without_rebuilding_cells() {
    let builds = Rc::new(Cell::new(0));
    let (grid, table) = tasks((1..=1_000).collect(), builds.clone());
    assert_eq!(table.viewport(), TableViewport::default());
    let observer = table.clone();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let samples = seen.clone();
    let mut v = app().size(260,120).mount(|| html! {
        <main style="height:100%;position:relative">
            child { grid }
            <div id="overlay" style={move || {
                let frame = observer.viewport();
                let y = frame.keys.iter().position(|&key| key == 3)
                    .map(|i| frame.body.y + (frame.rows.start + i) as f32 * 24. - frame.offset[1])
                    .unwrap_or(-100.);
                samples.borrow_mut().push(frame);
                format!("position:absolute;pointer-events:none;top:{y}px;left:10px;width:40px;height:1px;background:red")
            }}/>
        </main>
    }).unwrap();
    let overlay = v.document.find_id(v.root, "overlay").unwrap();
    assert_eq!(table.viewport().body, Rect::new(0., 24., 260., 96.));
    scroll(&mut v, [0., 49.]);
    let task = cell(&v, 3, 0);
    let mounted = builds.get();
    let samples = seen.borrow().len();
    for (y, top) in [(49., 23.), (54., 18.)] {
        if y == 54. {
            scroll(&mut v, [0., 5.]);
        }
        let snapshot = table.viewport();
        assert_eq!(snapshot.rows, 1..8);
        assert_eq!(snapshot.keys, (2..=8).collect::<Vec<_>>());
        assert_eq!(snapshot.offset, [0., y]);
        assert_eq!(table.window().rows, snapshot.rows);
        assert_eq!(table.window().before, 24.);
        assert_eq!(table.window().intersecting, 2..7);
        assert_eq!(table.window().fully_visible, 3..6);
        assert_eq!(table.mounted_keys(), snapshot.keys);
        assert_eq!(table.visible_keys(), snapshot.keys);
        assert_eq!(v.layout.bounds(task).unwrap().y, top);
        assert_eq!(v.layout.bounds(overlay).unwrap().y, top);
        assert_eq!(seen.borrow().last(), Some(&snapshot));
    }
    v.refresh().unwrap();
    assert_eq!(seen.borrow().len(), samples + 1);
    assert_eq!(cell(&v, 3, 0), task);
    assert_eq!(builds.get(), mounted);
}

#[test]
fn scrollbars_follow_overflow_when_rows_or_available_space_change() {
    fn tracks(commands: &[PaintCommand]) -> usize {
        commands
            .iter()
            .map(|command| match command {
                PaintCommand::FillRect(_, Color([190, 190, 190, 220])) => 1,
                PaintCommand::Group(_, children) => tracks(children),
                _ => 0,
            })
            .sum()
    }

    for overlay in [false, true] {
        let (grid, table) = tasks((1..=4).collect(), Rc::default());
        let mut v = app().size(580, 120).mount(|| grid).unwrap();
        v.layout.set_scrollbar_metrics(10., overlay);
        v.refresh().unwrap();
        let check = |v: &InputView<'_>, x: bool, y: bool| {
            assert_eq!(v.layout.scroll_limit(v.root).unwrap()[0] > 0., x);
            assert_eq!(v.layout.scroll_limit(body(v)).unwrap()[1] > 0., y);
            assert_eq!(
                tracks(&v.scene(Color([255; 4])).commands),
                x as usize + y as usize
            );
        };
        // Four rows and the header fit exactly. A fifth row needs a vertical
        // bar, which only pushes the tracks out of view with classic gutters.
        check(&v, false, false);
        assert_eq!(table.viewport().body, Rect::new(0., 24., 580., 96.));
        table.replace_keys((1..=5).collect()).unwrap();
        v.refresh().unwrap();
        check(&v, !overlay, true);
        scroll(&mut v, [100., 100.]);
        table.replace_keys((1..=4).collect()).unwrap();
        v.refresh().unwrap();
        check(&v, false, false);
        assert_eq!(table.viewport().offset, [0., 0.]);
        assert_eq!(table.viewport().body, Rect::new(0., 24., 580., 96.));

        v.handle(InputEvent::Resize([579., 150.])).unwrap();
        check(&v, true, false);
        v.handle(InputEvent::Resize([620., 119.])).unwrap();
        check(&v, false, true);
        v.handle(InputEvent::Resize([580., 120.])).unwrap();
        check(&v, false, false);
    }
}

#[test]
fn viewport_tracks_both_scroll_axes_touch_scrollbars_reveal_sort_and_resize() {
    let (grid, table) = tasks((1..=1_000).collect(), Rc::default());
    let mut v = app().size(260, 120).mount(|| grid).unwrap();
    let body = body(&v);
    let check = |v: &InputView<'_>| {
        let frame = table.viewport();
        assert_eq!(
            frame.offset,
            [
                v.layout.scroll_offset(v.root).unwrap()[0],
                v.layout.scroll_offset(body).unwrap()[1]
            ]
        );
        assert_eq!(frame.rows, table.window().rows);
        assert_eq!(frame.keys, table.visible_keys());
        frame
    };
    scroll(&mut v, [150., 49.5]);
    assert_eq!(check(&v).offset, [150., 49.5]);
    drag(&mut v, Pointer::Touch(4), [40., 80.], [25., 63.]);
    assert!(check(&v).offset[1] > 49.5);
    v.layout.set_scrollbar_metrics(10., false);
    v.refresh().unwrap();
    let before = check(&v);
    drag(&mut v, Pointer::Mouse, [110., 115.], [160., 115.]);
    assert!(check(&v).offset[0] > before.offset[0]);
    scroll(&mut v, [600., 0.]);
    let right = check(&v);
    assert_eq!(right.body, Rect::new(0., 24., 250., 86.));
    drag(&mut v, Pointer::Mouse, [255., 29.], [255., 65.]);
    assert!(check(&v).offset[1] > 1_000.);
    v.focus_node(v.root).unwrap();
    key(&mut v, "End", true);
    assert_eq!(table.active().record, Some(1_000));
    assert_eq!(check(&v).keys.last(), Some(&1_000));
    table.sort_by_column(1).unwrap();
    table.sort_by_column(1).unwrap();
    v.refresh().unwrap();
    assert_eq!(check(&v).keys.first(), Some(&1_000));
    assert_eq!(check(&v).offset[1], 0.);
    v.handle(InputEvent::Resize([340., 192.])).unwrap();
    let after = check(&v);
    assert!(after.body.width > before.body.width);
    assert!(after.body.height > before.body.height);
    assert!(after.keys.len() > before.keys.len());
}

fn check_grid(v: &InputView<'_>, rows: usize, role: Role, row: usize, column: usize) {
    let tree = v.accessibility_tree(1.);
    let grid = &tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Grid)
        .unwrap()
        .1;
    assert_eq!(grid.row_count(), Some(rows + 1));
    let active = grid.active_descendant().unwrap();
    let n = &tree.nodes.iter().find(|(id, _)| *id == active).unwrap().1;
    assert_eq!(
        (n.role(), n.row_index(), n.column_index()),
        (role, Some(row), Some(column))
    );
}

#[test]
fn replace_reapplies_sort_keeps_identity_and_restores_header_navigation() {
    let (grid, table) = tasks(vec![1, 3, 4], Rc::default());
    let mut v = app().size(260, 120).mount(|| grid).unwrap();
    key(&mut v, "Tab", false);
    key(&mut v, "ArrowRight", false);
    key(&mut v, "Enter", false);
    let position = TablePosition {
        record: Some(3),
        column: 1,
    };
    assert!(table.select(position));
    v.refresh().unwrap();
    let original = cell(&v, 3, 1);
    table.replace_keys(vec![4, 3, 2, 1]).unwrap();
    v.refresh().unwrap();
    assert_eq!(table.visible_keys(), [1, 2, 3, 4]);
    assert_eq!(table.sort(), Some((1, silvan::SortDirection::Ascending)));
    assert_eq!(cell(&v, 3, 1), original);
    assert_eq!(table.selected(), Some(3));
    assert_eq!(table.active(), position);
    check_grid(&v, 4, Role::GridCell, 3, 1);

    table.sort_by_column(1).unwrap();
    table.replace_keys(vec![2, 4, 3]).unwrap();
    v.refresh().unwrap();
    assert_eq!(table.viewport().keys, [4, 3, 2]);
    assert_eq!(table.sort(), Some((1, silvan::SortDirection::Descending)));
    assert_eq!(table.row_index(3), Some(1));
    assert_eq!(cell(&v, 3, 1), original);
    check_grid(&v, 3, Role::GridCell, 2, 1);

    let prior = table.viewport();
    let order = v.document.subtree(v.root);
    assert_eq!(
        table.replace_keys(vec![5, 1, 2, 5]),
        Err(silvan::CollectionError::DuplicateKey(
            silvan::DuplicateKey {
                key: 5,
                first_index: 0,
                duplicate_index: 3
            }
        ))
    );
    assert_eq!(table.viewport(), prior);
    assert_eq!(table.visible_keys(), [4, 3, 2]);
    assert_eq!(table.row_index(5), None);
    assert_eq!(table.active(), position);
    assert_eq!(table.selected(), Some(3));
    assert_eq!(table.sort(), Some((1, silvan::SortDirection::Descending)));
    v.refresh().unwrap();
    assert_eq!(v.document.subtree(v.root), order);
    assert_eq!(table.viewport(), prior);
    check_grid(&v, 3, Role::GridCell, 2, 1);

    table.replace_keys(vec![4, 2]).unwrap();
    v.refresh().unwrap();
    assert_eq!(table.selected(), None);
    assert_eq!(
        table.active(),
        TablePosition {
            record: None,
            column: 1
        }
    );
    assert_eq!(v.focused(), Some(v.root));
    assert!(v.document.node(original).is_none());
    check_grid(&v, 2, Role::ColumnHeader, 0, 1);
    table.replace_keys(vec![]).unwrap();
    assert!(table.visible_keys().is_empty());
    v.refresh().unwrap();
    assert_eq!(table.viewport().rows, 0..0);
    key(&mut v, "ArrowDown", false);
    check_grid(&v, 0, Role::ColumnHeader, 0, 1);
    key(&mut v, "ArrowLeft", false);
    key(&mut v, "Enter", false);
    check_grid(&v, 0, Role::ColumnHeader, 0, 0);
    table.replace_keys(vec![3, 1, 4, 2]).unwrap();
    v.refresh().unwrap();
    assert_ne!(cell(&v, 3, 1), original);
    assert_eq!(table.selected(), None);
    key(&mut v, "ArrowDown", false);
    assert_eq!(table.selected(), Some(1));
    check_grid(&v, 4, Role::GridCell, 1, 0);
}

#[test]
fn replacing_a_scrolled_window_clamps_before_reconciliation_and_keeps_overlap() {
    let builds = Rc::new(Cell::new(0));
    let (grid, table) = tasks((1..=100_000).collect(), builds.clone());
    let mut v = app().size(260, 120).mount(|| grid).unwrap();
    assert_eq!(builds.get(), 10);
    key(&mut v, "Tab", false);
    key(&mut v, "End", true);
    let bottom = cell(&v, 100_000, 1);
    assert_eq!(table.window().rows, 99_995..100_000);
    assert_eq!(builds.get(), 20);
    table.replace_keys(vec![99_999, 100_000]).unwrap();
    assert_eq!(table.visible_keys(), [99_999, 100_000]);
    v.refresh().unwrap();
    assert_eq!(table.viewport().offset[1], 0.);
    assert_eq!(table.viewport().rows, 0..2);
    assert_eq!(table.selected(), Some(100_000));
    assert_eq!(cell(&v, 100_000, 1), bottom);
    assert_eq!(builds.get(), 20);
    check_grid(&v, 2, Role::GridCell, 2, 1);
    key(&mut v, "Home", true);
    assert_eq!(table.selected(), Some(100_000));
    table.replace_keys((1..=100_000).collect()).unwrap();
    v.refresh().unwrap();
    assert_eq!(table.viewport().keys, [1, 2, 3, 4, 5]);
    assert_eq!(builds.get(), 30);
    assert_eq!(table.selected(), Some(100_000));
    assert!(v.document.subtree(v.root).len() < 55);
    table.replace_keys(vec![1, 2]).unwrap();
    v.refresh().unwrap();
    assert_eq!(table.selected(), None);
    assert_eq!(table.active(), TablePosition::default());
}

#[test]
fn removing_a_key_disconnects_handlers_and_effects_and_restoring_rebinds_once() {
    let clicks = Rc::new(Cell::new(0));
    let calls = Rc::new(Cell::new(0));
    let edit = silvan::signal("First");
    let (writes, reads, source) = (clicks.clone(), calls.clone(), edit.clone());
    let (grid, table) = virtual_table(
        "Tasks",
        vec![1],
        vec![TableColumn::new("Task", 100.)],
        24.,
        1,
        |_, a, b| a.cmp(&b),
        move |_, _| {
            let (handler, effect, source) = (writes.clone(), reads.clone(), source.clone());
            html! { <td id="title" on:click={move |_| handler.set(handler.get()+1)}>
                {move || { effect.set(effect.get()+1); source.get() }}
            </td> }
        },
    )
    .unwrap();
    let mut v = app().mount(|| grid).unwrap();
    let old = v.document.find_id(v.root, "title").unwrap();
    v.document.click(old);
    assert_eq!((clicks.get(), calls.get()), (1, 1));
    let mounted = (Rc::strong_count(&clicks), Rc::strong_count(&calls));
    table.replace_keys(vec![]).unwrap();
    v.refresh().unwrap();
    assert_eq!(
        (Rc::strong_count(&clicks), Rc::strong_count(&calls)),
        (mounted.0 - 1, mounted.1 - 1)
    );
    edit.set("Restored");
    v.document.click(old);
    assert_eq!((clicks.get(), calls.get()), (1, 1));
    table.replace_keys(vec![1]).unwrap();
    v.refresh().unwrap();
    let new = v.document.find_id(v.root, "title").unwrap();
    assert_ne!(new, old);
    let text = v.document.node(new).unwrap().children()[0];
    assert_eq!(v.document.node(text).unwrap().text(), Some("Restored"));
    v.document.click(new);
    assert_eq!((clicks.get(), calls.get()), (2, 2));
}

#[test]
fn invalid_extent_leaves_the_previous_order_intact() {
    let table = VirtualTable::new(vec![7], 1, f32::MAX, 0, |_, a, b| a.cmp(&b)).unwrap();
    assert!(table.replace_keys(vec![8, 9]).is_err());
    assert_eq!(table.row_count(), 1);
    assert_eq!(table.row_index(7), Some(0));
}

#[test]
fn pinned_names_share_paint_hit_and_accessible_bounds_with_the_header() {
    let (grid, table) = tasks((1..=1_000).collect(), Rc::default());
    let mut v = app().size(260, 120).mount(|| grid).unwrap();
    let name = cell(&v, 1, 0);
    let bar = cell(&v, 1, 1);
    let headings: Vec<_> = v
        .document
        .subtree(v.root)
        .into_iter()
        .filter(|&id| v.document.node(id).unwrap().tag() == Some("th"))
        .collect();
    assert!(!table.first_column_pinned());
    scroll(&mut v, [150., 0.]);
    assert_eq!(v.layout.bounds(name).unwrap().x, -150.);
    assert_eq!(v.layout.bounds(headings[0]).unwrap().x, -150.);
    table.set_first_column_pinned(true);
    v.refresh().unwrap();
    assert_eq!(table.viewport().offset, [150., 0.]);
    for (left, right, y) in [(headings[0], headings[1], 0.), (name, bar, 24.)] {
        assert_eq!(v.layout.bounds(left).unwrap().x, 0.);
        assert_eq!(v.layout.bounds(right).unwrap().x, -50.);
        assert_eq!(
            v.layout.visible_bounds(left),
            Some(Rect::new(0., y, 100., 24.))
        );
        assert_eq!(
            v.layout.visible_bounds(right),
            Some(Rect::new(100., y, 160., 24.))
        );
        assert_eq!(v.layout.hit_test([99., y + 20.]), Some(left));
        assert_eq!(v.layout.hit_test([100., y + 20.]), Some(right));
    }
    for scale in [1., 2.] {
        let tree = v.accessibility_tree(scale);
        for (role, row) in [(Role::ColumnHeader, 0), (Role::GridCell, 1)] {
            for (column, left, right) in [(0, 0., 100.), (1, 100., 260.)] {
                let node = &tree
                    .nodes
                    .iter()
                    .find(|(_, n)| {
                        n.role() == role
                            && n.row_index() == Some(row)
                            && n.column_index() == Some(column)
                    })
                    .unwrap()
                    .1;
                let bounds = node.bounds().unwrap();
                assert_eq!((bounds.x0, bounds.x1), (left * scale, right * scale));
            }
        }
    }
    drag(&mut v, Pointer::Mouse, [90., 42.], [90., 42.]);
    assert_eq!(
        table.active(),
        TablePosition {
            record: Some(1),
            column: 0
        }
    );
    key(&mut v, "ArrowRight", false);
    check_grid(&v, 1000, Role::GridCell, 1, 1);
    key(&mut v, "Home", false);
    assert_eq!(table.viewport().offset[0], 150.);
    key(&mut v, "End", true);
    assert_eq!(v.layout.bounds(cell(&v, 1000, 0)).unwrap().x, 0.);
    assert_eq!(v.layout.bounds(headings[0]).unwrap().x, 0.);
    assert_eq!(v.layout.bounds(cell(&v, 1000, 1)).unwrap().x, -50.);
    table.set_first_column_pinned(false);
    v.refresh().unwrap();
    assert_eq!(v.layout.bounds(cell(&v, 1000, 0)).unwrap().x, -150.);
}

#[test]
fn keyboard_reveal_reserves_the_pinned_track_for_narrow_columns() {
    let (grid, table) = virtual_table(
        "Tasks",
        vec![1],
        (0..5)
            .map(|i| TableColumn::new(format!("C{i}"), 80.))
            .collect(),
        24.,
        1,
        |_, a, b| a.cmp(&b),
        |key, column| html! { <td id={format!("cell-{key}-{column}")}/> },
    )
    .unwrap();
    table.set_first_column_pinned(true);
    let mut v = app().size(240, 120).mount(|| grid).unwrap();
    key(&mut v, "Tab", false);
    key(&mut v, "ArrowDown", false);
    key(&mut v, "End", false);
    assert_eq!(table.viewport().offset[0], 160.);
    assert_eq!(v.layout.visible_bounds(cell(&v, 1, 1)).unwrap().width, 0.);
    key(&mut v, "Home", false);
    assert_eq!(table.viewport().offset[0], 160.);
    key(&mut v, "ArrowRight", false);
    assert_eq!(table.viewport().offset[0], 0.);
    assert_eq!(
        v.layout.visible_bounds(cell(&v, 1, 1)),
        Some(Rect::new(80., 24., 80., 24.))
    );
    check_grid(&v, 1, Role::GridCell, 1, 1);
}

#[test]
fn pinned_column_clips_a_custom_bar_but_keeps_its_local_coordinates() {
    let record = Record::default();
    let state = record.clone();
    let (grid, table) = virtual_table(
        "Tasks",
        vec![1],
        vec![
            TableColumn::new("Name", 100.),
            TableColumn::new("Timeline", 480.),
        ],
        24.,
        1,
        |_, a, b| a.cmp(&b),
        move |key, column| {
            if column == 0 {
                html! { <td style="background:red"/> }
            } else {
                meter_cell(MeterCellProps {
                    key,
                    state: state.clone(),
                })
            }
        },
    )
    .unwrap();
    table.set_first_column_pinned(true);
    let mut v = app()
        .size(260, 120)
        .stylesheet(css!("#meter-1 { width:480px;height:24px }"))
        .mount(|| grid)
        .unwrap();
    scroll(&mut v, [150., 0.]);
    let bar = v.document.find_id(v.root, "meter-1").unwrap();
    assert_eq!(v.layout.bounds(bar), Some(Rect::new(-50., 24., 480., 24.)));
    assert_eq!(
        v.layout.visible_bounds(bar),
        Some(Rect::new(100., 24., 160., 24.))
    );
    #[cfg(all(feature = "headless", any(feature = "raster-text", feature = "slug")))]
    {
        let mut gpu = silvan::OffscreenRenderer::new(&v.scene(Color([255; 4]))).unwrap();
        for scale in [1, 2] {
            let pixels = gpu.render(260 * scale, 120 * scale, scale as f32).unwrap();
            let boundary = (36 * scale * 260 * scale + 100 * scale) as usize * 4;
            assert_eq!(pixels[boundary - 4..boundary], [255, 0, 0, 255]);
            assert_eq!(pixels[boundary..boundary + 4], [12, 80, 31, 255]);
        }
    }
    drag(&mut v, Pointer::Mouse, [90., 32.], [90., 32.]);
    assert_eq!(record.pointer.get(), None);
    drag(&mut v, Pointer::Mouse, [110., 32.], [110., 32.]);
    assert_eq!(record.pointer.get(), Some([160., 8.]));
    assert_eq!(record.value.get(), 1);
}

#[test]
fn initial_layout_checks_loops_in_lazy_cells() {
    let (grid, _) = virtual_table(
        "Nested",
        vec![1],
        vec![TableColumn::new("Item", 100.)],
        24.,
        1,
        |_, a, b| a.cmp(&b),
        |_, _| html! {<td>for key in [2, 1, 2] { html! {<span>{key}</span>} }</td>},
    )
    .unwrap();
    let Err(silvan::Error::KeyConflict(error)) = app().size(260, 120).mount(|| grid) else {
        panic!("the initial layout published a rejected row")
    };
    assert_eq!((error.first_index, error.duplicate_index), (0, 2));
}

#[test]
fn replacement_preserves_a_pinned_selected_key_at_a_fractional_offset() {
    let (grid, table) = tasks((1..=50).collect(), Rc::default());
    table.set_first_column_pinned(true);
    let mut v = app().size(260, 120).mount(|| grid).unwrap();
    assert!(table.select(TablePosition {
        record: Some(3),
        column: 0
    }));
    v.try_refresh().unwrap();
    scroll(&mut v, [100., 49.5]);
    let pinned = cell(&v, 3, 0);
    let rect = v.layout.bounds(pinned).unwrap();
    assert_eq!(rect.x, 0.);
    assert_eq!(table.viewport().offset, [100., 49.5]);
    let prior = table.window();
    assert!(table.replace_keys(vec![2, 1, 2]).is_err());
    assert_eq!(table.window(), prior);
    table.replace_keys((1..=60).collect()).unwrap();
    v.try_refresh().unwrap();
    assert!(table.first_column_pinned());
    assert_eq!(table.selected(), Some(3));
    assert_eq!(table.viewport().offset, [100., 49.5]);
    assert_eq!(cell(&v, 3, 0), pinned);
    assert_eq!(v.layout.bounds(pinned).unwrap(), rect);
}

#[test]
fn scroll_restyles_simultaneous_edits_and_order_sensitive_siblings() {
    for adjacent in [false, true] {
        let changed = silvan::signal(false);
        let read = changed.clone();
        let (grid, model) = virtual_table(
            "Records",
            (0..1000).collect(),
            vec![TableColumn::new("Name", 180.)],
            24.,
            1,
            |_, a, b| a.cmp(&b),
            move |id, _| {
                let read = read.clone();
                html! {
                    <td id={format!("cell-{id}-0")}
                        class={move || if id == 2 && read.get() { "wide" } else { "normal" }}>
                        <input id={format!("edit-{id}")}/>
                    </td>
                }
            },
        )
        .unwrap();
        let mut app = app().stylesheet(css!(".wide {padding-left:17px;}"));
        if adjacent {
            app = app.stylesheet(css!("tr[data-record='0'] + tr td {padding-left:11px;}"));
        }
        let mut v = app.mount(|| grid).unwrap();
        let gap = |v: &InputView<'_>, k| {
            v.layout
                .bounds(v.document.find_id(v.root, &format!("edit-{k}")).unwrap())
                .unwrap()
                .x
                - v.layout.bounds(cell(v, k, 0)).unwrap().x
        };
        let original = cell(&v, 2, 0);
        if adjacent {
            assert_eq!(gap(&v, 1), 11.);
        }
        changed.set(true);
        scroll(&mut v, [0., 48.]);
        assert_eq!(model.window().rows.start, 1);
        assert_eq!(cell(&v, 2, 0), original);
        assert_eq!(gap(&v, 2), 17.);
        assert_ne!(gap(&v, 1), 11.);
    }
}
