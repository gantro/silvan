//! B6. Time complete input to scene CPU work. Check the results outside the clock.
use super::*;
use silvan::{
    Affine, CanvasGroup, Counter, PaintCommand, Pointer, PointerPhase, Rect,
    canvas::{Canvas, Point},
    property_grid,
};
use std::{
    hint::black_box,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};
const WHITE: Color = Color([255; 4]);
const WARM: usize = 32;
const SAMPLES: usize = 256;

pub fn run() -> silvan::Result<()> {
    for comma in [false, true] {
        edits(comma)?;
    }
    for size in [0, 1000, 10000, 100000] {
        for access in [false, true] {
            pan(size, access)?;
        }
    }
    Ok(())
}

fn edits(comma: bool) -> silvan::Result<()> {
    let keys: Vec<_> = (1000..1100).collect();
    let a = Sheet::new(comma, &keys);
    let b = Sheet::new(comma, &[1000]);
    let grid = &a.grid;
    let (ui, _, commands) = root(&a, &b);
    let mut v = app()?.mount(|| ui)?;
    navigation::setup(&mut v, &a, &b, commands)?;
    let n = find(&v, "data-property-input", "1");
    v.focus_node(n)?;
    assert_eq!(grid.len(), COUNT);
    assert_eq!(grid.selected(), keys);
    assert_eq!(grid.state(WIDTH), PropertyValue::Mixed);
    let f = grid.field(WIDTH).unwrap();
    let values = || {
        keys.iter()
            .map(|&k| grid.value(k, WIDTH).unwrap())
            .collect::<Vec<_>>()
    };
    let original = values();
    assert!(original.windows(2).all(|w| w[0] != w[1]));
    let mut edit = vec![];
    let mut apply = vec![];
    let mut rejected = vec![];
    let mut trace = vec![];
    for i in 0..WARM + SAMPLES {
        let mm = 25 + (i * 17 + 0x0600) % 30;
        let text = format!("{mm}{}25 mm", if comma { ',' } else { '.' });
        let expected = mm as f64 + 0.25;
        let old = grid.history_depth();
        let revision = grid.revision();
        replace(&mut v, "10 mm")?;
        v.handle(InputEvent::Key {
            key: "ArrowLeft".into(),
            pressed: true,
            repeat: false,
            text: None,
            modifiers: Modifiers {
                shift: true,
                ..Default::default()
            },
        })?;
        let check = |v: &InputView<'_>| {
            let e = v.editor(n).unwrap();
            assert_eq!((e.anchor(), e.caret()), (5, 4));
        };
        check(&v);
        v.handle(InputEvent::Preedit("試".into(), Some((0, 3))))?;
        let _ = black_box(v.scene(WHITE));
        check(&v);
        assert!(v.editor(n).unwrap().composing() && v.ime_area().is_some());
        press(&mut v, "Escape", false)?;
        check(&v);
        assert!(!v.editor(n).unwrap().composing());
        press(&mut v, "a", true)?;
        let invalid = i.is_multiple_of(2);
        let draft = if invalid {
            format!("{text} + 1 deg")
        } else {
            text.clone()
        };
        let event = InputEvent::Commit(draft.clone());
        let t = Instant::now();
        v.handle(event)?;
        let scene = black_box(v.scene(WHITE));
        let edit_ns = t.elapsed().as_nanos();
        assert!(!scene.commands.is_empty());
        assert_eq!(f.draft(), draft);
        assert_eq!(f.error().is_some(), invalid);
        assert_eq!(
            v.document.node(n).unwrap().attribute("aria-invalid"),
            invalid.then_some("true")
        );
        assert_eq!(grid.revision(), revision);
        if invalid {
            replace(&mut v, &text)?;
        }
        a.locked.set(true);
        v.refresh()?;
        let t = Instant::now();
        press(&mut v, "Enter", false)?;
        let scene = black_box(v.scene(WHITE));
        let reject_ns = t.elapsed().as_nanos();
        assert!(!scene.commands.is_empty());
        assert!(f.error().unwrap().contains("1002"));
        assert_eq!(grid.history_depth(), old);
        assert_eq!(values(), original);
        assert_eq!(grid.revision(), revision);
        assert_eq!(f.draft(), text);
        a.locked.set(false);
        v.refresh()?;
        let t = Instant::now();
        press(&mut v, "Enter", false)?;
        let scene = black_box(v.scene(WHITE));
        let apply_ns = t.elapsed().as_nanos();
        assert!(!scene.commands.is_empty());
        assert_eq!(grid.history_depth(), (1, 0));
        assert_eq!(grid.revision(), revision + 1);
        assert_eq!(values(), vec![expected; 100]);
        assert_eq!(v.focused(), Some(n));
        assert!(f.error().is_none());
        press(&mut v, "z", true)?;
        assert_eq!(values(), original);
        assert_eq!(grid.history_depth(), (0, 1));
        assert_eq!(grid.revision(), revision + 2);
        assert_eq!(b.grid.revision(), 0);
        if i >= WARM {
            edit.push(edit_ns);
            apply.push(apply_ns);
            rejected.push(reject_ns);
            trace.push([mm, usize::from(invalid)]);
        }
    }
    let tag = if comma { "comma" } else { "point" };
    println!("edit.{tag}\t{edit:?}");
    println!("apply.{tag}\t{apply:?}");
    println!("reject.{tag}\t{rejected:?}");
    println!("trace.{tag}\t{trace:?}");
    println!(
        "checks.{tag}\t[{}, {}, {}, {}]",
        grid.len(),
        keys.len(),
        grid.revision(),
        b.grid.revision()
    );
    Ok(())
}

// Match the B2 explorer shape, camera, stationary pointer and retained grid.
fn group(g: u64) -> u64 {
    if g < 990 { 10 + g } else { 110_000 + g }
}
fn model(hidden: u64) -> Explorer {
    let groups = if hidden == 100_000 { 1000 } else { 100 };
    let count = hidden / groups;
    let mut items = vec![
        TreeItem::new(0, "Working")
            .with_children(vec![TreeItem::new(1, "Base"), TreeItem::new(2, "Cap")]),
    ];
    for a in 0..groups {
        let leaves = (0..count)
            .map(|i| TreeItem::new(1000 + a * count + i, format!("Part {a}-{i}")))
            .collect();
        items.push(TreeItem::new(group(a), format!("Group {a}")).with_children(leaves));
    }
    let parts = Explorer::new(items).unwrap();
    assert!(parts.set_expanded(0, true));
    parts
}

fn ids(v: &InputView<'_>, root: NodeId) -> Vec<(u64, NodeId)> {
    v.document
        .subtree(root)
        .into_iter()
        .filter_map(|id| {
            let key = v
                .document
                .node(id)?
                .attribute("data-explorer-key")?
                .parse()
                .ok()?;
            Some((key, id))
        })
        .collect()
}
fn scene_grid(commands: &[PaintCommand]) -> Option<(Affine, &[PaintCommand])> {
    commands.iter().find_map(|cmd| match cmd {
        PaintCommand::Group(CanvasGroup::Instance { transform, .. }, children)
            if children.len() == 10_000 =>
        {
            Some((*transform, &**children))
        }
        PaintCommand::Group(_, children) => scene_grid(children),
        _ => None,
    })
}

fn pan(size: u64, access: bool) -> silvan::Result<()> {
    let parts = model(size);
    select(&parts, &[1, 2]);
    // Selection before the first layout requests scrolling to the last key.
    // B2 fixes the scroll origin at the first group.
    assert!(parts.reveal(0));
    let sidebar = explorer("Assembly", &parts);
    let grid = PropertyGrid::new(
        &parts,
        catalog(false),
        8,
        |k, _| Some(k as f64 + 1.),
        |_, _, _| Ok(()),
    )?;
    let inspector = property_grid(&grid);
    let mut v = app()?.size(1680, 720).mount(|| {
        html! {
            <main style="display:flex;flex-direction:row;width:1680px;height:720px">
                <aside style="width:400px;height:720px;overflow:auto">child{sidebar}</aside>
                <canvas id="drawing" width="800" height="720"/>
                <div style="width:480px;height:720px">child{inspector}</div>
            </main>
        }
    })?;
    let root = find(&v, "role", "tree");
    let id = find(&v, "id", "drawing");
    let field = find(&v, "data-property-input", "1");
    let mut canvas = Canvas::new();
    for k in 0..10000 {
        canvas.fill_rect(
            Rect::new((k % 100) as f32 * 10., (k / 100) as f32 * 10., 8., 8.),
            Color([11, 22, 33, 255]),
        );
    }
    let layer = canvas.retain();
    let camera = signal(0.);
    let dx = camera.clone();
    v.document.bind_canvas(id, move || {
        let mut c = Canvas::new();
        c.draw_layer(Affine::translate((dx.get(), 0.)), &layer);
        c.finish()
    })?;
    v.refresh()?;
    v.focus_node(field)?;
    replace(&mut v, "9 mm")?;
    let stale = grid.request_validation(WIDTH)?;
    grid.apply(2, 7.)?;
    replace(&mut v, "1/2 in + 2 mm")?;
    if access {
        v.handle(InputEvent::Pointer {
            pointer: Pointer::Mouse,
            phase: PointerPhase::Move,
            position: [120., 54.],
        })?;
        assert!(!v.publish_accessibility(1.).nodes.is_empty());
    }
    let rows = ids(&v, root);
    assert_eq!(rows.len(), 33);
    let b = v.layout.bounds(id).unwrap();
    assert!((b.x - 400.).abs() < 0.01 && (b.width - 800.).abs() < 0.01 && b.height == 720.);
    let scene = v.scene(WHITE);
    let mut previous = scene_grid(&scene.commands).unwrap().0;
    let (tx, rx) = mpsc::channel();
    let start = Instant::now();
    let request = grid.request_validation(WIDTH)?;
    thread::spawn(move || {
        thread::sleep(Duration::from_millis(500));
        let _ = tx.send((stale, request));
    });
    let before = Counter::ProjectedNodes.read();
    let mut samples = Vec::new();
    let mut i = 0_usize;
    let replies = loop {
        i += 1;
        let d = (100 - (i % 200).abs_diff(100)) as f64;
        let t = Instant::now();
        camera.set(-d);
        v.try_refresh()?;
        if access && v.accessibility_dirty(1.) {
            black_box(v.publish_accessibility(1.));
        }
        let scene = black_box(v.scene(WHITE));
        let ns = t.elapsed().as_nanos();
        let (transform, cells) = scene_grid(&scene.commands).unwrap();
        assert_ne!(previous, transform);
        previous = transform;
        assert_eq!(transform, Affine::translate((-d, 0.)));
        let x = 204. + (10. - d % 10.) % 10.;
        let cell = ((x + d) / 10.).floor() as usize;
        let PaintCommand::PaintRect(r, _) = cells[1200 + cell] else {
            panic!()
        };
        assert_eq!(r, Rect::new(cell as f32 * 10., 120., 8., 8.));
        assert_eq!(
            transform * Point::new(r.x as f64 + 4., 124.),
            Point::new(x, 124.)
        );
        assert_eq!(ids(&v, root), rows);
        assert_eq!(v.layout.scroll_offset(root).unwrap()[1], 0.);
        assert_eq!(grid.revision(), 1);
        if i > WARM && samples.len() < SAMPLES {
            samples.push(ns);
        }
        if let Ok(result) = rx.try_recv() {
            break result;
        }
        if i >= WARM + SAMPLES {
            thread::sleep(Duration::from_millis(1));
        }
        assert!(start.elapsed() < Duration::from_secs(5));
    };
    let projected = Counter::ProjectedNodes.read() - before;
    assert_eq!(projected, 0);
    assert_eq!(samples.len(), SAMPLES);
    assert_eq!(
        grid.finish_validation(replies.0, Ok(())),
        ValidationOutcome::Stale
    );
    assert_eq!(grid.revision(), 1);
    assert_eq!(
        grid.finish_validation(replies.1, Ok(())),
        ValidationOutcome::Applied
    );
    v.refresh()?;
    black_box(v.scene(WHITE));
    let elapsed = start.elapsed().as_nanos();
    assert_eq!(grid.state(WIDTH), PropertyValue::Uniform(14.7));
    let label = if access { "pan_access" } else { "pan" };
    println!("{label}.{size}\t{samples:?}");
    println!(
        "worker.{label}.{size}\t[{elapsed},{i},{projected},{},{}]",
        rows.len(),
        grid.revision()
    );
    Ok(())
}
