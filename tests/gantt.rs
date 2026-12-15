#[path = "../examples/gantt/planner.rs"]
mod planner;

use PointerPhase::{Cancel, Down, Move, Up};
use silvan::{
    InputEvent, InputView, Modifiers, NodeId, Pointer, PointerPhase, VirtualTable, accesskit::Role,
};

fn mount() -> (InputView<'static>, VirtualTable) {
    let (view, table) = planner::build().unwrap();
    (planner::app().unwrap().mount(|| view).unwrap(), table)
}

fn id(v: &InputView<'_>, name: &str) -> NodeId {
    v.document
        .find_id(v.root, name)
        .unwrap_or_else(|| panic!("missing {name}"))
}

fn key(v: &mut InputView<'_>, key: &str, shift: bool, shortcut: bool) {
    v.handle(InputEvent::Key {
        key: key.into(),
        pressed: true,
        repeat: false,
        text: None,
        modifiers: Modifiers {
            shift,
            shortcut,
            ..Default::default()
        },
    })
    .unwrap();
}

fn enter(v: &mut InputView<'_>, name: &str, text: &str) {
    v.focus_node(id(v, name)).unwrap();
    key(v, "a", false, true);
    v.handle(InputEvent::Commit(text.into())).unwrap();
    assert_eq!(value(v, name), text);
}

fn value<'a>(v: &'a InputView<'_>, name: &str) -> &'a str {
    v.editor(id(v, name)).unwrap().value()
}

fn pointer(v: &mut InputView<'_>, phase: PointerPhase, position: [f32; 2]) {
    v.handle(InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position,
    })
    .unwrap();
}

fn click(v: &mut InputView<'_>, name: &str) {
    let r = v.layout.bounds(id(v, name)).unwrap();
    let p = [r.x + r.width / 2., r.y + r.height / 2.];
    pointer(v, Down, p);
    pointer(v, Up, p);
}

fn label<'a>(v: &'a InputView<'_>) -> &'a str {
    v.document
        .node(id(v, "bar-1"))
        .unwrap()
        .attribute("aria-label")
        .unwrap()
}

fn error<'a>(v: &'a InputView<'_>) -> &'a str {
    let child = v.document.node(id(v, "error")).unwrap().children()[0];
    v.document.node(child).unwrap().text().unwrap()
}

fn undo_disabled(v: &InputView<'_>) -> bool {
    v.document
        .node(id(v, "undo"))
        .unwrap()
        .attribute("disabled")
        .is_some()
}

const ORIGINAL: &str = "Draft the outline, 2026-06-02 to 2026-06-08, open";
const MOVED: &str = "Draft the outline, 2026-06-05 to 2026-06-11, open";

#[test]
fn primary_buttons_lose_the_press_border_on_release_but_keep_keyboard_focus() {
    use silvan::{Color, Property};
    let (mut v, _) = mount();
    for name in ["add", "apply"] {
        let button = id(&v, name);
        let r = v.layout.bounds(button).unwrap();
        let p = [r.x + r.width / 2., r.y + r.height / 2.];
        let border = |v: &InputView<'_>| {
            v.layout
                .style(button)
                .unwrap()
                .get(&Property::BorderColor)
                .unwrap()
                .color()
                .unwrap()
        };
        let normal = Color([54, 78, 187, 255]);
        let highlight = Color([226, 150, 36, 255]);
        pointer(&mut v, Move, p);
        assert_eq!(border(&v), normal);
        pointer(&mut v, Down, p);
        assert_eq!(border(&v), highlight);
        pointer(&mut v, Up, p);
        assert_eq!(v.focused(), Some(button));
        assert_eq!(border(&v), normal);
        assert!(
            v.layout
                .style(button)
                .unwrap()
                .get(&Property::OutlineWidth)
                .is_none()
        );
        key(&mut v, "ArrowRight", false, false);
        assert_eq!(border(&v), highlight);
        assert!(
            v.layout
                .style(button)
                .unwrap()
                .get(&Property::OutlineWidth)
                .is_some()
        );
    }
}

#[test]
fn editor_validates_before_committing() {
    let (mut v, table) = mount();
    assert_eq!(table.row_count(), 1);
    assert_eq!(table.selected(), Some(1));
    assert_eq!(label(&v), ORIGINAL);
    enter(&mut v, "name", "Review");
    click(&mut v, "done");
    for invalid in ["2026-06-31", "2026-07-00", "2026-08-01", "2026-6-12"] {
        enter(&mut v, "start", invalid);
        key(&mut v, "Enter", false, false);
        assert_eq!(value(&v, "start"), invalid);
        assert!(error(&v).contains("real dates"));
        assert_eq!(label(&v), ORIGINAL);
        click(&mut v, "apply");
        assert!(error(&v).contains("real dates"), "{}", error(&v));
        assert!(v.layout.bounds(id(&v, "error")).unwrap().height > 0.);
        assert_eq!(label(&v), ORIGINAL);
        assert!(undo_disabled(&v));
    }
    enter(&mut v, "start", "2026-06-30");
    key(&mut v, "Enter", false, false);
    assert_eq!(error(&v), "");
    assert_eq!(label(&v), ORIGINAL);
    click(&mut v, "apply");
    assert!(error(&v).contains("on or after"));
    assert_eq!(label(&v), ORIGINAL);
    enter(&mut v, "finish", "2026-07-01");
    click(&mut v, "apply");
    assert_eq!(error(&v), "");
    assert_eq!(label(&v), "Review, 2026-06-30 to 2026-07-01, complete");
    click(&mut v, "undo");
    assert_eq!(label(&v), ORIGINAL);
    assert_eq!(value(&v, "start"), "2026-06-02");
    assert!(!v.document.is_checked(id(&v, "done")));
    assert!(undo_disabled(&v));
}

fn drag_preview(v: &mut InputView<'_>) -> [f32; 2] {
    let r = v.layout.bounds(id(v, "bar-1")).unwrap();
    let p = |delta| [r.x + 25. + delta, r.y + r.height * 0.5];
    pointer(v, Down, p(0.));
    for dx in [10., 20., 30.] {
        pointer(v, Move, p(dx));
    }
    assert_eq!(label(v), MOVED);
    assert_eq!(value(v, "start"), "2026-06-02");
    assert!(undo_disabled(v));
    p(30.)
}

#[cfg(feature = "devtools")]
#[test]
#[ignore = "process-wide counters, run this profile alone"]
fn drag_profile() {
    use silvan_schema::profile::Counter::{LayoutPasses, NodesRestyled};
    let (mut v, _) = mount();
    let r = v.layout.bounds(id(&v, "bar-1")).unwrap();
    let p = |dx| [r.x + 25. + dx, r.y + r.height / 2.];
    pointer(&mut v, Down, p(0.));
    // Warm the view, then move one pixel per event out and back.
    pointer(&mut v, Move, p(1.));
    pointer(&mut v, Move, p(0.));
    let before = NodesRestyled.read();
    let layouts = LayoutPasses.read();
    let mut samples = [0u128; 240];
    for (time, dx) in samples.iter_mut().zip((1..=120).chain((0..120).rev())) {
        let now = std::time::Instant::now();
        pointer(&mut v, Move, p(dx as f32));
        std::hint::black_box(v.scene(silvan::Color([255; 4])));
        *time = now.elapsed().as_micros();
    }
    samples.sort();
    let restyled = NodesRestyled.read() - before;
    eprintln!(
        "240 moves and scenes, median {} us, p95 {} us, {} nodes restyled, {} layout passes",
        samples[120],
        samples[227],
        restyled,
        LayoutPasses.read() - layouts
    );
    pointer(&mut v, Up, p(0.));
    // Only a change to the rounded date should invalidate the label.
    assert!(restyled <= 24, "restyled {restyled} nodes");
}

#[test]
fn adding_and_undoing_an_overflowing_task_restores_the_full_chart() {
    let (mut v, table) = mount();
    let full = table.viewport().body;
    v.layout.set_scrollbar_metrics(16., false);
    v.refresh().unwrap();
    assert_eq!(table.viewport().body, full);
    for _ in 1..4 {
        click(&mut v, "add");
    }
    assert_eq!(table.viewport().body, full);
    click(&mut v, "add");
    let scrolling = table.viewport();
    assert_eq!(scrolling.body.width, full.width - 16.);
    assert_eq!(scrolling.body.height, full.height);
    assert!(scrolling.offset[1] > 0.);
    click(&mut v, "undo");
    assert_eq!(table.viewport().body, full);
    assert_eq!(table.viewport().offset, [0., 0.]);
}

#[test]
fn overflow_wheel_keeps_the_task_and_bar_together_without_a_second_gutter() {
    let (mut v, table) = mount();
    v.layout.set_scrollbar_metrics(16., false);
    v.refresh().unwrap();
    let body = table.viewport().body;
    let name = [body.x + 32., body.y + 65.];
    let bar = [body.x + 320., body.y + 65.];
    assert_eq!(v.table_wheel_target(bar), None);
    for _ in 1..16 {
        click(&mut v, "add");
    }
    let scroller = v.table_wheel_target(bar).unwrap();
    assert_eq!(v.table_wheel_target(name), Some(scroller));
    let grid = v.document.node(scroller).unwrap().parent().unwrap();
    assert_eq!(v.layout.scroll_limit(grid).unwrap()[0], 0.);
    let limit = v.layout.scroll_limit(scroller).unwrap()[1];
    assert_eq!(table.viewport().offset[1], limit);
    let mut y = limit;
    for dy in [-3.5, -36., -72., -5000., 4., 36., 5000.] {
        assert!(
            v.handle(InputEvent::Scroll {
                position: bar,
                delta: [0., dy]
            })
            .unwrap()
        );
        y = (y + dy).clamp(0., limit);
        assert_eq!(table.viewport().offset, [0., y]);
        assert_eq!(table.selected(), Some(16));
        for key in table.visible_keys() {
            let task = v.layout.bounds(id(&v, &format!("task-{key}"))).unwrap();
            let timeline = v.layout.bounds(id(&v, &format!("bar-{key}"))).unwrap();
            assert_eq!(task.y, timeline.y);
        }
    }
    let seen = silvan::signal(Vec::new());
    let events = seen.clone();
    v.document.listen(grid, "wheel", true, move |e| {
        events.update(|log| log.push(e.wheel_delta().unwrap()[1]));
        e.prevent_default();
    });
    assert_eq!(v.table_wheel_target(name), None);
    for dy in [-36., -0.5, 10.] {
        v.handle(InputEvent::Scroll {
            position: name,
            delta: [0., dy],
        })
        .unwrap();
    }
    assert_eq!(seen.get(), [-36., -0.5, 10.]);
    assert_eq!(table.viewport().offset[1], limit);
}

#[cfg(feature = "devtools")]
#[test]
#[ignore = "process-wide counters, run this profile alone"]
fn wheel_profile() {
    use silvan_schema::profile::Counter::{LayoutPasses, NodesRestyled, ParagraphsShaped};
    let (mut v, table) = mount();
    v.layout.set_scrollbar_metrics(16., false);
    for _ in 1..40 {
        click(&mut v, "add");
    }
    let body = table.viewport().body;
    let position = [body.x + 320., body.y + 75.];
    assert!(v.table_wheel_target(position).is_some());
    let scroll = |v: &mut InputView<'_>, dy| {
        assert!(
            v.handle(InputEvent::Scroll {
                position,
                delta: [0., dy]
            })
            .unwrap()
        );
        std::hint::black_box(v.scene(silvan::Color([255; 4])));
    };
    scroll(&mut v, -108.);
    let start = table.viewport().offset[1];
    for step in [36., 3.] {
        let mut samples = [0u128; 80];
        let (restyled, layouts, shaped) = (
            NodesRestyled.read(),
            LayoutPasses.read(),
            ParagraphsShaped.read(),
        );
        for (i, time) in samples.iter_mut().enumerate() {
            let now = std::time::Instant::now();
            scroll(&mut v, if i < 40 { -step } else { step });
            *time = now.elapsed().as_micros();
        }
        samples.sort_unstable();
        assert_eq!(table.viewport().offset[1], start);
        let passes = LayoutPasses.read() - layouts;
        let nodes = NodesRestyled.read() - restyled;
        eprintln!(
            "80 wheel events at {step}px, median {} us, p95 {} us, {nodes} nodes restyled, {passes} layouts, {} paragraphs shaped",
            samples[40],
            samples[75],
            ParagraphsShaped.read() - shaped
        );
        // At most one layout per scroll and only the body on a row change.
        assert!(passes <= samples.len() as u64);
        assert!(nodes <= passes * 64);
    }
}

fn painted_bar(v: &InputView<'_>) -> silvan::Rect {
    use silvan::{Color, PaintCommand, Rect};
    fn find(commands: &[PaintCommand]) -> Option<Rect> {
        commands.iter().find_map(|command| match command {
            PaintCommand::FillRect(rect, Color([59, 85, 191, 255])) => Some(*rect),
            PaintCommand::Group(_, children) => find(children),
            _ => None,
        })
    }
    find(&v.scene(Color([255; 4])).commands).expect("timeline bar")
}

#[test]
fn only_the_captured_mouse_drag_without_move_listeners_can_coalesce() {
    let (mut v, _) = mount();
    let r = v.layout.bounds(id(&v, "bar-1")).unwrap();
    let p = [r.x + 25., r.y + r.height / 2.];
    assert!(!v.can_coalesce_mouse_moves());
    pointer(&mut v, Down, p);
    assert!(v.can_coalesce_mouse_moves());
    pointer(&mut v, Up, p);
    assert!(!v.can_coalesce_mouse_moves());
    for phase in [Down, Cancel] {
        v.handle(InputEvent::Pointer {
            pointer: Pointer::Touch(1),
            phase,
            position: p,
        })
        .unwrap();
        assert!(!v.can_coalesce_mouse_moves());
    }

    let samples = std::rc::Rc::new(std::cell::Cell::new(0));
    let received = samples.clone();
    v.document.listen(v.root, "pointermove", true, move |_| {
        received.set(received.get() + 1)
    });
    pointer(&mut v, Down, p);
    assert_eq!(v.captured(), Some(id(&v, "bar-1")));
    assert!(!v.can_coalesce_mouse_moves());
    for dx in 1..=30 {
        pointer(&mut v, Move, [p[0] + dx as f32, p[1]]);
    }
    assert_eq!(samples.get(), 30);
    pointer(&mut v, Up, [p[0] + 30., p[1]]);
    assert_eq!(label(&v), MOVED);
}

#[test]
fn drag_tracks_the_press_continuously_then_snaps_on_release() {
    let (mut v, _) = mount();
    let r = v.layout.bounds(id(&v, "bar-1")).unwrap();
    let p = |dx| [r.x + 23.5 + dx, r.y + r.height / 2.];
    let original = painted_bar(&v);
    assert_eq!(original.x, 10.);
    pointer(&mut v, Down, p(0.));
    for dx in [1., 2.5, 4., 6., 9., 12., 8., -3.5, 7.] {
        assert!(
            v.handle(InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase: Move,
                position: p(dx),
            })
            .unwrap(),
            "a paint-only move must request a frame"
        );
        let bar = painted_bar(&v);
        assert_eq!(bar.x, original.x + dx);
        assert_eq!(bar.width, original.width);
        assert_eq!(value(&v, "start"), "2026-06-02");
        assert!(undo_disabled(&v));
        let preview = if dx < 5. {
            ORIGINAL
        } else {
            "Draft the outline, 2026-06-03 to 2026-06-09, open"
        };
        assert_eq!(label(&v), preview);
    }
    pointer(&mut v, Up, p(7.));
    assert_eq!(painted_bar(&v).x, 20.);
    assert_eq!(value(&v, "start"), "2026-06-03");
    click(&mut v, "undo");
    assert_eq!(painted_bar(&v), original);
    assert!(undo_disabled(&v));
}

#[test]
fn one_drag_commits_once_and_the_keyboard_can_make_the_same_move() {
    let (mut v, table) = mount();
    let end = drag_preview(&mut v);
    pointer(&mut v, Up, end);
    assert_eq!(label(&v), MOVED);
    assert_eq!(value(&v, "start"), "2026-06-05");
    assert_eq!(value(&v, "finish"), "2026-06-11");
    assert!(!undo_disabled(&v));
    key(&mut v, "z", false, true);
    assert_eq!(label(&v), ORIGINAL);
    assert!(undo_disabled(&v));
    for _ in 0..3 {
        key(&mut v, "ArrowRight", true, false);
    }
    assert_eq!(label(&v), MOVED);
    assert_eq!(table.selected(), Some(1));
    key(&mut v, "ArrowLeft", true, false);
    assert_eq!(value(&v, "start"), "2026-06-04");
}

#[test]
fn cancel_or_escape_discards_the_preview_and_ignores_late_release() {
    let (mut v, _) = mount();
    let original = painted_bar(&v);
    for how in ["Escape", "cancel", "blur"] {
        let mut end = drag_preview(&mut v);
        end[0] += 2.5;
        pointer(&mut v, Move, end);
        assert_eq!(painted_bar(&v).x, original.x + 32.5);
        match how {
            "Escape" => key(&mut v, "Escape", false, false),
            "cancel" => pointer(&mut v, Cancel, end),
            _ => {
                v.handle(InputEvent::WindowBlur).unwrap();
            }
        }
        assert_eq!(label(&v), ORIGINAL, "{how}");
        assert_eq!(painted_bar(&v), original, "{how}");
        pointer(&mut v, Up, end);
        assert_eq!(label(&v), ORIGINAL);
        assert!(undo_disabled(&v));
    }
}

#[test]
fn blank_space_and_sub_day_drags_do_not_edit_and_bounds_preserve_duration() {
    let (mut v, _) = mount();
    let r = v.layout.bounds(id(&v, "bar-1")).unwrap();
    let p = |x| [r.x + x, r.y + r.height / 2.];
    for (start, end) in [(130., 160.), (40., 44.)] {
        pointer(&mut v, Down, p(start));
        pointer(&mut v, Move, p(end));
        pointer(&mut v, Up, p(end));
        assert!(undo_disabled(&v));
        assert_eq!(label(&v), ORIGINAL);
    }
    pointer(&mut v, Down, p(20.));
    pointer(&mut v, Move, p(-10.));
    assert_eq!(painted_bar(&v).x, 0.);
    pointer(&mut v, Up, p(-10.));
    assert_eq!(
        label(&v),
        "Draft the outline, 2026-06-01 to 2026-06-07, open"
    );
    pointer(&mut v, Down, p(5.));
    pointer(&mut v, Move, p(610.));
    assert_eq!(painted_bar(&v).x, 540.);
    pointer(&mut v, Up, p(610.));
    assert_eq!(
        label(&v),
        "Draft the outline, 2026-07-25 to 2026-07-31, open"
    );
}

#[test]
fn task_survives_add_sort_eviction_and_remount() {
    let (mut v, table) = mount();
    enter(&mut v, "name", "Atlas");
    enter(&mut v, "start", "2026-07-02");
    enter(&mut v, "finish", "2026-07-06");
    click(&mut v, "done");
    click(&mut v, "apply");
    for _ in 0..16 {
        click(&mut v, "add");
    }
    assert_eq!(table.row_count(), 17);
    assert_eq!(table.selected(), Some(17));
    click(&mut v, "undo");
    assert_eq!(table.row_count(), 16);
    assert_eq!(table.selected(), Some(16));

    let scroll = |v: &mut InputView<'_>, dy| {
        let body = table.viewport().body;
        v.handle(InputEvent::Scroll {
            position: [body.x + 30., body.y + 30.],
            delta: [0., dy],
        })
        .unwrap();
    };
    scroll(&mut v, -2000.);
    click(&mut v, "task-1");
    assert_eq!(table.selected(), Some(1));
    key(&mut v, "ArrowUp", false, false);
    key(&mut v, "Enter", false, false);
    assert_eq!(table.sort(), Some((0, silvan::SortDirection::Ascending)));
    assert!(table.row_index(10) < table.row_index(2));
    key(&mut v, "ArrowDown", false, false);
    table.sort_by_column(0).unwrap();
    v.refresh().unwrap();
    assert_eq!(table.row_index(1), Some(15));
    assert_eq!(table.selected(), Some(1));
    let mounted = id(&v, "bar-1");
    scroll(&mut v, -2000.);
    assert!(v.document.node(mounted).is_none());
    assert!(!table.visible_keys().contains(&1));
    assert_eq!(table.selected(), Some(1));
    scroll(&mut v, 2000.);
    assert_ne!(id(&v, "bar-1"), mounted);
    assert_eq!(table.selected(), Some(1));
    assert_eq!(table.active().record, Some(1));
    assert_eq!(value(&v, "start"), "2026-07-02");
    assert_eq!(value(&v, "finish"), "2026-07-06");
    assert!(v.document.is_checked(id(&v, "done")));
    let expected = "Atlas, 2026-07-02 to 2026-07-06, complete";
    assert_eq!(label(&v), expected);
    let tree = v.accessibility_tree(1.);
    let (cell, bar) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::GridCell && node.label() == Some(expected))
        .unwrap();
    assert_eq!(bar.row_index(), Some(16));
    let (_, row) = tree
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Row && node.children().contains(cell))
        .unwrap();
    assert_eq!(row.is_selected(), Some(true));
}

#[cfg(all(feature = "headless", feature = "raster-text"))]
#[test]
fn paints_ten_logical_pixels_per_day() -> silvan::Result<()> {
    use silvan::{Color, OffscreenRenderer};
    let (mut v, _) = mount();
    let r = v.layout.bounds(id(&v, "bar-1")).unwrap();
    let mut gpu = OffscreenRenderer::new(&v.scene(Color([255; 4])))?;
    let p = |dx| [r.x + 25. + dx, r.y + r.height / 2.];
    for (phase, dx, left) in [
        (Down, 0., 10),
        (Move, 4., 14),
        (Move, 28., 38),
        (Up, 28., 40),
    ] {
        pointer(&mut v, phase, p(dx));
        gpu.set_scene(&v.scene(Color([255; 4])))?;
        for scale in [1, 2] {
            let (w, h) = (940 * scale, 556 * scale);
            let pixels = gpu.render(w, h, scale as f32)?;
            let y = (r.y + r.height / 2.) as u32;
            let blue = |x: u32| {
                let i = ((y * w + r.x as u32 + x) * scale * 4) as usize;
                pixels[i..i + 4] == [59, 85, 191, 255]
            };
            assert!(
                !blue(left - 1) && blue(left) && blue(left + 69) && !blue(left + 70),
                "{r:?}"
            );
        }
    }
    Ok(())
}
