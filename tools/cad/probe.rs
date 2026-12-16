//! Frozen 0.5.0 client. Each invocation owns one view at a time so the
//! process-wide devtools counters are attributable to the current workload.
mod contracts;

use silvan::{
    App, CanvasGroup, Color, Counter, FillRule, Font, InputView, NodeId, PaintCommand, Rect, Tree,
    TreeItem, canvas::*, html, signal, tree,
};
use std::{hint::black_box, time::Instant};

const WHITE: Color = Color([255; 4]);
const WORK: [Counter; 5] = [
    Counter::NodesVisited,
    Counter::NodesRestyled,
    Counter::ParagraphsShaped,
    Counter::ParagraphsReflowed,
    Counter::LayoutPasses,
];

fn app(width: u32) -> App<'static> {
    let font =
        Font::from_bytes(include_bytes!("assets/fonts/InterVariable.ttf").to_vec(), 0).unwrap();
    App::new().size(width, 720).font(font)
}

fn tree_model(hidden: u64) -> Tree {
    let count = hidden / 100;
    let mut groups = vec![
        TreeItem::new(0, "Working")
            .with_children(vec![TreeItem::new(1, "Base"), TreeItem::new(2, "Cap")]),
    ];
    for a in 0..100 {
        let leaves = (0..count)
            .map(|i| TreeItem::new(1000 + a * count + i, format!("Part {a}-{i}")))
            .collect();
        groups.push(TreeItem::new(10 + a, format!("Group {a}")).with_children(leaves));
    }
    let parts = Tree::new(groups).unwrap();
    assert!(parts.set_expanded(0, true));
    parts
}

fn row(view: &InputView<'_>, key: &str) -> NodeId {
    let doc = &view.document;
    doc.subtree(view.root)
        .into_iter()
        .find(|&id| doc.node(id).unwrap().attribute("data-tree-key") == Some(key))
        .unwrap()
}

fn selected(view: &InputView<'_>, rows: &[NodeId; 2]) -> u64 {
    let state =
        rows.map(|id| view.document.node(id).unwrap().attribute("aria-selected") == Some("true"));
    match state {
        [true, false] => 1,
        [false, true] => 2,
        _ => panic!("expected exactly one selected part"),
    }
}

// Take timestamps before inspecting the result or writing the trace.
// Mutate, refresh (including the normal flush) and scene are disjoint.
// A pick or explicit flush uses its own, shorter interval.
struct Sample {
    before: [u64; 5],
    start: Instant,
}

impl Sample {
    fn start() -> Self {
        Self {
            before: WORK.map(Counter::read),
            start: Instant::now(),
        }
    }

    fn finish(self, action: Instant, refresh: Instant, end: Instant) -> [u64; 8] {
        let [visited, restyled, shaped, reflowed, layouts] =
            std::array::from_fn(|i| WORK[i].read() - self.before[i]);
        [
            (action - self.start).as_nanos() as u64,
            (refresh - action).as_nanos() as u64,
            (end - refresh).as_nanos() as u64,
            visited,
            restyled,
            shaped,
            reflowed,
            layouts,
        ]
    }

    fn paint(self, view: &mut InputView<'_>) -> ([u64; 8], silvan::DisplayList) {
        let action = Instant::now();
        view.try_refresh().unwrap();
        let refresh = Instant::now();
        let scene = black_box(view.scene(WHITE));
        (self.finish(action, refresh, Instant::now()), scene)
    }
}

fn replay(name: &str, count: usize, mut op: impl FnMut(usize) -> (u64, u64, [u64; 8])) {
    for i in 0..4 {
        black_box(op(i));
    }
    let mut rows = Vec::with_capacity(count);
    for i in 0..count {
        rows.push(op(i));
    }
    for (i, (input, actual, metrics)) in rows.into_iter().enumerate() {
        println!("sample\t{name}\t{i}\t{input}\t{actual}\t{metrics:?}");
    }
}

fn mount(name: &str, view: &InputView<'_>, model: &Tree, start: Instant) {
    black_box(view.scene(WHITE));
    let elapsed = start.elapsed().as_nanos();
    let nodes = view.document.subtree(view.root).len();
    let order = model.snapshot().visible_keys;
    assert_eq!(
        order,
        [0, 1, 2].into_iter().chain(10..110).collect::<Vec<_>>()
    );
    println!("mount\t{name}\t{nodes}\t{}\t{elapsed}", order.len());
}

fn assembly(hidden: u64) {
    let parts = tree_model(hidden);
    let app = app(400);
    let start = Instant::now();
    let mut view = app.mount(|| tree("Assembly", &parts)).unwrap();
    mount(&format!("tree.{hidden}"), &view, &parts, start);
    let rows = [row(&view, "1"), row(&view, "2")];
    let branch_child = row(&view, "1000");
    replay(&format!("select.{hidden}"), 32, |i| {
        let key = 1 + (i % 2) as u64;
        let s = Sample::start();
        assert!(parts.select(Some(key)));
        let (work, _) = s.paint(&mut view);
        (key, selected(&view, &rows), work)
    });
    replay(&format!("toggle.{hidden}"), 16, |i| {
        let open = i % 2 == 0;
        let s = Sample::start();
        assert!(parts.set_expanded(10, open));
        let (work, _) = s.paint(&mut view);
        let visible = view.layout.bounds(branch_child).is_some();
        assert_eq!(parts.is_expanded(10), visible);
        assert_eq!(selected(&view, &rows), 2);
        (
            u64::from(open),
            parts.snapshot().visible_keys.len() as u64,
            work,
        )
    });
}

fn placement(commands: &[PaintCommand]) -> Option<Affine> {
    commands.iter().find_map(|cmd| match cmd {
        PaintCommand::Group(CanvasGroup::Instance { transform, .. }, children)
            if children.len() == 10_000 =>
        {
            Some(*transform)
        }
        PaintCommand::Group(_, children) => placement(children),
        _ => None,
    })
}

fn panes(hidden: u64) {
    let parts = tree_model(hidden);
    let sidebar = tree("Assembly", &parts);
    let app = app(1200);
    let start = Instant::now();
    let mut view = app
        .mount(|| {
            html! {
                <main style="display:flex;width:1200px;height:720px">
                    <aside style="width:400px;height:720px;overflow:auto">child { sidebar }</aside>
                    <canvas id="drawing" width="800" height="720"/>
                </main>
            }
        })
        .unwrap();
    let id = view.document.find_id(view.root, "drawing").unwrap();
    let mut drawing = Canvas::new();
    for k in 0..10_000 {
        let x = (k % 100) as f32 * 10.;
        let y = (k / 100) as f32 * 10.;
        drawing.fill_rect(Rect::new(x, y, 8., 8.), Color([11, 22, 33, 255]));
    }
    let layer = drawing.retain();
    let camera = signal(0.0_f64);
    let dx = camera.clone();
    view.document
        .bind_canvas(id, move || {
            let mut c = Canvas::new();
            c.draw_layer(Affine::translate((dx.get(), 0.)), &layer);
            c.finish()
        })
        .unwrap();
    view.try_refresh().unwrap();
    mount(&format!("panes.{hidden}"), &view, &parts, start);
    let bounds = view.layout.bounds(id).unwrap();
    assert!((bounds.x - 400.).abs() < 0.01 && (bounds.width - 800.).abs() < 0.01);
    let rows = [row(&view, "1"), row(&view, "2")];
    replay(&format!("pan.{hidden}"), 32, |i| {
        let s = Sample::start();
        camera.set(-(i as f64));
        let (work, scene) = s.paint(&mut view);
        let actual = placement(&scene.commands).unwrap();
        assert_eq!(actual, Affine::translate((-(i as f64), 0.)));
        (i as u64, (-actual.as_coeffs()[4]) as u64, work)
    });
    assert!(parts.select(Some(2)));
    view.try_refresh().unwrap();
    replay(&format!("flush.{hidden}"), 16, |i| {
        let key = 1 + (i % 2) as u64;
        let s = Sample::start();
        assert!(parts.select(Some(key)));
        let action = Instant::now();
        let changes = view.document.try_flush().unwrap();
        let end = Instant::now();
        let work = s.finish(action, end, end);
        assert!(rows.iter().all(|r| changes.contains(r)));
        (key, selected(&view, &rows), work)
    });
    view.try_refresh().unwrap();
}

fn picking(curved: bool) {
    let mut canvas = Canvas::new();
    for k in 0..10_000 {
        let x = (k % 100) as f64 * 16. + 8.;
        let y = (k / 100) as f64 * 16. + 8.;
        let p = if curved {
            Circle::new((x, y), 4.).to_path(0.01)
        } else {
            Affine::translate((x, y)) * BezPath::from_svg("M-4 -4H4V4H-4Z").unwrap()
        };
        canvas.fill_region(k, &fill_path(&p, FillRule::NonZero).unwrap(), WHITE);
    }
    let (_, hits) = canvas.finish_with_hits();
    for tol in [0., 3.] {
        let shape = if curved { "circle" } else { "square" };
        replay(&format!("{shape}.{tol}"), 64, |i| {
            let k = ((i * 7919 + 23) % 10_000) as u64;
            let pos = [(k % 100) as f32 * 16. + 8., (k / 100) as f32 * 16. + 8.];
            let s = Sample::start();
            let hit = black_box(hits.pick(Affine::IDENTITY, black_box(pos), tol));
            let end = Instant::now();
            (k, hit.unwrap(), s.finish(end, end, end))
        });
    }
}

fn main() -> silvan::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("tree") => {
            assembly(1_000);
            assembly(10_000);
        }
        Some("panes") => {
            panes(0);
            panes(1_000);
            panes(10_000);
        }
        Some("pick") => {
            picking(false);
            picking(true);
        }
        Some("editor") => contracts::editor()?,
        Some("producer") => contracts::producer()?,
        _ => panic!("select tree, panes, pick, editor or producer"),
    }
    Ok(())
}
