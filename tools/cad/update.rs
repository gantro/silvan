//! B1 runs as an extra case in a temporary copy of the frozen client.
use super::*;
use silvan::{Document, InputEvent, OffscreenRenderer, Pointer, PointerPhase, Signal};
use std::{cell::RefCell, rc::Rc};
#[path = "replay.rs"]
mod replay;

const WARM: usize = 32;
const SAMPLES: usize = 256;
const WORK: [Counter; 5] = [
    Counter::DependencyInspections,
    Counter::DependencyAdds,
    Counter::DependencyRemovals,
    Counter::EffectEvaluations,
    Counter::EffectCleanupNs,
];

fn delta<const N: usize>(c: [Counter; N], start: [u64; N]) -> [u64; N] {
    std::array::from_fn(|i| c[i].read() - start[i])
}

fn fanout(size: usize) {
    let mut doc = Document::new();
    let source = signal(0);
    let left = signal(0);
    let right = signal(0);
    let log = Rc::new(RefCell::new(Vec::with_capacity(size)));
    let mut roots = vec![];
    for index in 0..size {
        let (s, a, b, calls) = (source.clone(), left.clone(), right.clone(), log.clone());
        roots.push(doc.mount(html! {<span>{move || {
            calls.borrow_mut().push(index);
            let value = s.get();
            assert_eq!(s.get(), value);
            value + if value % 2 == 0 { a.get() } else { b.get() }
        }}</span>}));
    }
    for live in [size, size / 2] {
        let mut times = Vec::new();
        let start = WORK.map(Counter::read);
        for tick in 1..=WARM + SAMPLES {
            log.borrow_mut().clear();
            let now = Instant::now();
            source.set(0);
            source.set(tick);
            doc.try_flush().unwrap();
            let ns = now.elapsed().as_nanos();
            assert!(log.borrow().iter().copied().eq(0..live));
            if tick > WARM {
                times.push(ns);
            }
            // Only the live branch is subscribed. Check the other source too.
            log.borrow_mut().clear();
            if tick % 2 == 0 {
                right.set(tick)
            } else {
                left.set(tick)
            }
            doc.try_flush().unwrap();
            assert!(log.borrow().is_empty());
        }
        let work = delta(WORK, start);
        assert_eq!(work[1], work[2]);
        assert_eq!(work[3] as usize, (WARM + SAMPLES) * live);
        // Hold the dependency set stable across updates, then queue a write
        // before unmount. Weak queued effects must never run after removal.
        for _ in 0..4 {
            log.borrow_mut().clear();
            left.set(0);
            left.set(1);
            doc.try_flush().unwrap();
            assert!(log.borrow().iter().copied().eq(0..live));
        }
        let start = WORK.map(Counter::read);
        source.set(2);
        let keep = if live == size { live / 2 } else { 0 };
        for id in roots.drain(keep..) {
            assert!(doc.unmount(id));
        }
        log.borrow_mut().clear();
        doc.try_flush().unwrap();
        assert!(log.borrow().iter().copied().eq(0..keep));
        let removal = delta(WORK, start);
        assert_eq!(removal[2] - removal[1], (2 * (live - keep)) as u64);
        println!("signal\t{size}\t{live}\t{work:?}\t{removal:?}\t{times:?}");
    }
}

fn pixels(gpu: &mut OffscreenRenderer, scene: &silvan::DisplayList, size: [u32; 2]) -> Vec<u8> {
    gpu.set_scene(scene).unwrap();
    gpu.render(size[0], size[1], 1.).unwrap()
}

fn pan() {
    let parts = tree_model(10_000);
    let sidebar = tree("Assembly", &parts);
    let width = signal("12.5");
    let read = width.clone();
    let mut view = app(1440).mount(|| html! {
        <main style="display:flex;width:1440px;height:720px">
            <aside id="tree" style="width:400px;height:720px;overflow:auto">child { sidebar }</aside>
            <canvas id="drawing" width="800" height="720"/>
            <aside id="panel" style="width:240px"><input id="width" value={read.get()} aria-label="Width"/>
                <canvas id="icon" width="40" height="40"/>
            </aside>
        </main>
    }).unwrap();
    let [outline, canvas, field, icon] =
        ["tree", "drawing", "width", "icon"].map(|s| view.document.find_id(view.root, s).unwrap());
    let slot = view.document.node(outline).unwrap().children()[0];
    let tree_root = view.document.node(slot).unwrap().children()[0];
    assert_eq!(view.document.subtree(tree_root).len(), 40414);
    let rows = [row(&view, "1"), row(&view, "2")];
    let mut grid = Canvas::new();
    for k in 0..10_000 {
        grid.fill_rect(
            Rect::new((k % 100) as f32 * 10., (k / 100) as f32 * 10., 8., 8.),
            Color([11, 22, 33, 255]),
        );
    }
    let layer = grid.retain();
    let x = signal(0.);
    let dx = x.clone();
    view.document
        .bind_canvas(canvas, move || {
            let mut drawing = Canvas::new();
            drawing.draw_layer(Affine::translate((dx.get(), 0.)), &layer);
            drawing.finish()
        })
        .unwrap();
    view.document
        .bind_canvas(icon, || {
            let mut drawing = Canvas::new();
            let path = Circle::new((16., 16.), 12.).to_path(0.01);
            drawing.fill_region(
                7,
                &fill_path(&path, FillRule::NonZero).unwrap(),
                Color([2, 80, 90, 255]),
            );
            drawing.finish()
        })
        .unwrap();
    assert!(view.focus_node(field).unwrap());
    view.handle(InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase: PointerPhase::Move,
        position: [1320., 12.],
    })
    .unwrap();
    assert!(view.ime_area().is_some());
    let caret = view.ime_area();
    let _ = view.publish_accessibility(1.);
    let size = [1440, 720];
    let scene = view.scene(WHITE);
    let mut gpu = OffscreenRenderer::new(&scene).unwrap();
    let info = gpu.adapter_info();
    println!(
        "adapter\t{:?}\t{}\t{} {}",
        info.backend, info.name, info.driver, info.driver_info
    );
    let initial = pixels(&mut gpu, &scene, size);
    let counters = [
        Counter::NodesVisited,
        Counter::NodesRestyled,
        Counter::ProjectedNodes,
        Counter::EditorScans,
        Counter::SemanticVisits,
        Counter::ParagraphsShaped,
        Counter::ParagraphsReflowed,
        Counter::LayoutPasses,
        Counter::PaintedNodes,
        Counter::RasterBytes,
        Counter::SlugBytes,
        Counter::CanvasPatches,
        Counter::InputRefreshNs,
        Counter::ProjectionNs,
    ];
    let start = counters.map(Counter::read);
    let mut times = vec![];
    let mut last = vec![];
    for tick in 1..=WARM + SAMPLES {
        let offset = -((tick % 200) as f64 - 100.).abs();
        let t = Instant::now();
        x.set(offset);
        view.try_refresh().unwrap();
        assert!(!view.accessibility_dirty(1.));
        let scene = view.scene(WHITE);
        let ns = t.elapsed().as_nanos();
        if tick > WARM {
            times.push(ns);
        }
        assert_eq!(
            placement(&scene.commands),
            Some(Affine::translate((offset, 0.)))
        );
        assert_eq!(view.focused(), Some(field));
        assert_eq!(view.ime_area(), caret);
        last = pixels(&mut gpu, &scene, size);
    }
    assert_ne!(initial, last, "drawing must move");
    let work = delta(counters, start);
    assert_eq!(work[..11], [0; 11]);
    assert_eq!(work[11], (WARM + SAMPLES) as u64);
    assert_eq!(work[13], 0);
    let snapshot = view.accessibility_tree(1.);
    let hit = view.layout.hit_test([1320., 12.]);
    let start = counters.map(Counter::read);
    view.force_full_refresh(true);
    view.try_refresh().unwrap();
    let full = pixels(&mut gpu, &view.scene(WHITE), size);
    assert!(full == last, "large tree pixel mismatch");
    assert_eq!(view.accessibility_tree(1.).nodes, snapshot.nodes);
    assert_eq!(view.layout.hit_test([1320., 12.]), hit);
    assert_eq!(view.ime_area(), caret);
    view.force_full_refresh(false);
    let reference = delta(counters, start);
    assert!(reference[2] > 10000 && reference[3] > 0 && reference[8] > 0);
    // A simultaneous edit must get past the drawing-only shortcut.
    width.set("17.5");
    x.set(-13.);
    let (mixed, trace) = Counter::trace(|| {
        view.try_refresh().unwrap();
        view.scene(WHITE)
    });
    let tree_work: u64 = view
        .document
        .subtree(outline)
        .into_iter()
        .map(|id| {
            [
                Counter::NodesRestyled,
                Counter::ProjectedNodes,
                Counter::PaintedNodes,
                Counter::SemanticVisits,
            ]
            .iter()
            .map(|&c| trace.get(&(id, c)).copied().unwrap_or(0))
            .sum::<u64>()
        })
        .sum();
    assert_eq!(tree_work, 0);
    assert_eq!(trace.get(&(field, Counter::PaintedNodes)), Some(&1));
    assert_eq!(trace.get(&(canvas, Counter::CanvasPatches)), Some(&1));
    let actual = pixels(&mut gpu, &mixed, size);
    view.force_full_refresh(true);
    view.try_refresh().unwrap();
    assert!(
        actual == pixels(&mut gpu, &view.scene(WHITE), size),
        "combined edit mismatch"
    );
    view.force_full_refresh(false);
    assert_eq!(view.editor(field).unwrap().value(), "17.5");
    assert!(view.accessibility_dirty(1.));
    assert_eq!(
        placement(&view.scene(WHITE).commands),
        Some(Affine::translate((-13., 0.)))
    );
    let mut selects = vec![];
    for tick in 0..WARM + SAMPLES {
        let key = 1 + tick as u64 % 2;
        let t = Instant::now();
        assert!(parts.select(Some(key)));
        view.try_refresh().unwrap();
        black_box(view.scene(WHITE));
        let ns = t.elapsed().as_nanos();
        if tick >= WARM {
            selects.push(ns);
        }
        assert_eq!(selected(&view, &rows), key);
        assert_eq!(view.focused(), Some(field));
    }
    println!("pan\t{work:?}\t{reference:?}\t{tree_work}\t{times:?}\t{selects:?}");
}

pub(super) fn run() {
    for size in [1000, 2000, 5000, 10000] {
        fanout(size);
    }
    pan();
    replay::run();
}
