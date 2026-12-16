//! B2/B3 adapter for the frozen 0.5.0 consumer.
use super::*;
use silvan::{Explorer, InputEvent, Pointer, PointerPhase, accesskit::Role, explorer};
use std::{collections::HashMap, sync::mpsc};

const WARM: usize = 32;
const SAMPLES: usize = 256;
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
fn scene_grid(commands: &[PaintCommand]) -> Option<&[PaintCommand]> {
    commands.iter().find_map(|cmd| match cmd {
        PaintCommand::Group(CanvasGroup::Instance { .. }, children) if children.len() == 10_000 => {
            Some(&**children)
        }
        PaintCommand::Group(_, children) => scene_grid(children),
        _ => None,
    })
}

fn pan(size: u64, access: bool) {
    let model = model(size);
    let sidebar = explorer("Assembly", &model);
    let mut v = app(1200)
        .mount(|| {
            html! {
                <main style="display:flex;width:1200px;height:720px">
                    <aside style="width:400px;height:720px;overflow:auto">child {sidebar}</aside>
                    <canvas id="drawing" width="800" height="720"/>
                </main>
            }
        })
        .unwrap();
    let id = v.document.find_id(v.root, "drawing").unwrap();
    let root = v
        .document
        .subtree(v.root)
        .into_iter()
        .find(|&n| v.document.node(n).unwrap().attribute("role") == Some("tree"))
        .unwrap();
    let mut c = Canvas::new();
    for k in 0..10_000 {
        c.fill_rect(
            Rect::new((k % 100) as f32 * 10., (k / 100) as f32 * 10., 8., 8.),
            Color([11, 22, 33, 255]),
        );
    }
    let layer = c.retain();
    let camera = signal(0.);
    let dx = camera.clone();
    v.document
        .bind_canvas(id, move || {
            let mut c = Canvas::new();
            c.draw_layer(Affine::translate((dx.get(), 0.)), &layer);
            c.finish()
        })
        .unwrap();
    v.try_refresh().unwrap();
    if access {
        v.handle(InputEvent::Pointer {
            pointer: Pointer::Mouse,
            phase: PointerPhase::Move,
            position: [120., 54.],
        })
        .unwrap();
        assert!(!v.publish_accessibility(1.).nodes.is_empty());
    }
    let rows = ids(&v, root);
    assert_eq!(rows.len(), 33);
    let b = v.layout.bounds(id).unwrap();
    assert!((b.x - 400.).abs() < 0.01 && (b.width - 800.).abs() < 0.01 && b.height == 720.);
    let mut previous = placement(&v.scene(WHITE).commands).unwrap();
    let mut samples = vec![];
    let before = Counter::ProjectedNodes.read();
    for i in 1..=WARM + SAMPLES {
        let d = (100 - (i % 200).abs_diff(100)) as f64;
        let t = Instant::now();
        camera.set(-d);
        v.try_refresh().unwrap();
        if access && v.accessibility_dirty(1.) {
            black_box(v.publish_accessibility(1.));
        }
        let scene = black_box(v.scene(WHITE));
        let elapsed = t.elapsed().as_nanos();
        let transform = placement(&scene.commands).unwrap();
        assert_ne!(transform, previous);
        previous = transform;
        assert_eq!(transform, Affine::translate((-d, 0.)));
        // A fixed screen-space x can land in a gap. Choose one of ten
        // known probe points to keep it four pixels inside the next cell.
        let x = 204. + (10. - d % 10.) % 10.;
        let cell = ((x + d) / 10.).floor() as usize;
        let grid = scene_grid(&scene.commands).unwrap();
        let PaintCommand::PaintRect(rect, _) = grid[1200 + cell] else {
            panic!()
        };
        assert_eq!(rect, Rect::new(cell as f32 * 10., 120., 8., 8.));
        assert_eq!(
            transform * Point::new(rect.x as f64 + 4., 124.),
            Point::new(x, 124.)
        );
        assert_eq!(ids(&v, root), rows);
        assert_eq!(v.layout.scroll_offset(root).unwrap()[1], 0.);
        if i > WARM {
            samples.push(elapsed);
        }
    }
    let projection = Counter::ProjectedNodes.read() - before;
    assert_eq!(projection, 0);
    let name = if access { "pan_access" } else { "pan" };
    println!("series\t{name}.{size}\t{samples:?}");
}

struct Fixture {
    view: InputView<'static>,
    model: Explorer,
    peak: [usize; 2],
    access: bool,
    size: u64,
    times: HashMap<&'static str, Vec<u128>>,
}

impl Fixture {
    fn new(size: u64, access: bool, cold: bool) -> Self {
        let t = Instant::now();
        let parts = model(size);
        let build = t.elapsed().as_nanos();
        let application = app(400);
        let t = Instant::now();
        let v = application.mount(|| explorer("Assembly", &parts)).unwrap();
        black_box(v.scene(WHITE));
        let mount = t.elapsed().as_nanos();
        let mut fixture = Self {
            view: v,
            model: parts,
            peak: [0; 2],
            access,
            size,
            times: HashMap::new(),
        };
        fixture.check(0.);
        if cold {
            let (model, index) = fixture.model.storage_bytes();
            println!("cold\t{size}\t[{build},{mount},{model},{index}]");
        }
        if access {
            fixture.view.publish_accessibility(1.);
        }
        fixture
    }
    fn check(&mut self, y: f32) {
        let v = &self.view;
        let rows = ids(v, v.root);
        let nodes = v.document.subtree(v.root).len();
        self.peak[0] = self.peak[0].max(rows.len());
        self.peak[1] = self.peak[1].max(nodes);
        assert!(rows.len() <= 38 && nodes <= 512);
        assert_eq!(v.layout.scroll_offset(v.root).unwrap()[1], y);
        let begin = (y / 24.).floor() as usize;
        let end = ((y + 720.) / 24.).ceil() as usize;
        let range = begin.saturating_sub(3)..(end + 3).min(self.model.visible_count());
        assert_eq!(range.len(), rows.len());
        for ((key, id), index) in rows.iter().zip(range) {
            assert_eq!(self.model.key_at(index), Some(*key));
            let r = v.layout.bounds(*id).unwrap();
            assert!(
                (r.height - 24.).abs() < 0.01 && (r.y - (index as f32 * 24. - y)).abs() < 0.01,
                "{r:?} at {index}, offset {y}"
            );
        }
    }
    fn measure(&mut self, name: &'static str, i: usize, t: Instant, refresh: bool) -> u128 {
        let v = &mut self.view;
        if refresh {
            v.try_refresh().unwrap();
        }
        let tree = (self.access && v.accessibility_dirty(1.)).then(|| v.publish_accessibility(1.));
        let scene = black_box(v.scene(WHITE));
        let ns = t.elapsed().as_nanos();
        assert!(!scene.commands.is_empty());
        if i >= WARM {
            self.times.entry(name).or_default().push(ns);
        }
        if self.access {
            let tree = tree.expect("missing semantic publication");
            let mut count = 0;
            for (_, node) in &tree.nodes {
                if node.role() != Role::TreeItem {
                    continue;
                }
                count += 1;
                let name = node.label().unwrap();
                let (level, pos, size) = match name {
                    "Working" => (0, 0, self.size / 100 + 1),
                    "Base" => (1, 0, 2),
                    "Cap" => (1, 1, 2),
                    _ if name.starts_with("Group ") => (
                        0,
                        name[6..].parse::<u64>().unwrap() + 1,
                        self.size / 100 + 1,
                    ),
                    _ => (
                        1,
                        name.split('-').next_back().unwrap().parse().unwrap(),
                        100,
                    ),
                };
                assert_eq!(
                    (node.level(), node.position_in_set(), node.size_of_set()),
                    (Some(level), Some(pos as usize), Some(size as usize))
                );
                assert_eq!(
                    node.is_selected(),
                    Some(
                        matches!(name, "Base" | "Cap")
                            && self.model.is_selected(if name == "Base" { 1 } else { 2 })
                    )
                );
                if name == "Group 0" {
                    assert_eq!(
                        node.is_expanded(),
                        Some(self.model.row(10).unwrap().expanded)
                    );
                }
            }
            assert!(count >= 30);
            let focused = &tree
                .nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .unwrap()
                .1;
            let label = if v.focused() == Some(v.root) {
                "Assembly"
            } else if self.model.cursor() == Some(1) {
                "Base"
            } else {
                "Cap"
            };
            assert_eq!(focused.label(), Some(label));
        }
        ns
    }

    fn operations(&mut self, n: usize) {
        let m = self.model.clone();
        let root = self.view.root;
        assert!(self.view.focus_explorer(root, 1).unwrap());
        for i in 0..n {
            let k = 1 + (i % 2) as u64;
            let t = Instant::now();
            assert!(m.select(k, Default::default()));
            self.measure("select", i, t, true);
            self.check(0.);
            assert_eq!(m.selected(), [k]);
            assert_eq!(m.anchor(), Some(k));
            assert_eq!(self.view.focused(), self.view.explorer_row(root, k));
        }
        for i in 0..n {
            for (name, open) in [("expand", true), ("collapse", false)] {
                let t = Instant::now();
                assert!(m.set_expanded(10, open));
                self.measure(name, i, t, true);
                self.check(0.);
                assert_eq!(
                    m.visible_count(),
                    3 + self.size as usize / 100 + usize::from(open) * 100
                );
                assert_eq!(self.view.explorer_row(root, 1000).is_some(), open);
                assert_eq!(m.selected(), [2]);
                assert_eq!(m.anchor(), Some(2));
                assert_eq!(self.view.focused(), self.view.explorer_row(root, 2));
            }
        }
        for g in 0..8 {
            m.set_expanded(group(g), true);
        }
        self.view.try_refresh().unwrap();
        let mut oracle = vec![0, 1, 2];
        for g in 0..self.size / 100 {
            oracle.push(group(g));
            if g < 8 {
                oracle.extend(1000 + 100 * g..1100 + 100 * g);
            }
        }
        assert_eq!(oracle.len(), m.visible_count());
        let limit = (m.visible_count() - 30) as f32 * 24.;
        for name in ["scroll", "fraction", "jump"] {
            for i in 0..n {
                let y = match name {
                    "scroll" => 24. * (80 + (i % 128).abs_diff(64)) as f32,
                    "fraction" => 24. * 80. + if i % 2 == 0 { 2.5 } else { 9.5 },
                    _ => {
                        if i % 2 == 0 {
                            limit
                        } else {
                            0.
                        }
                    }
                };
                let old = ids(&self.view, root);
                let t = Instant::now();
                assert!(self.view.layout.scroll_to(root, [0., y]));
                self.measure(name, i, t, true);
                self.check(y);
                let range = m.window().rows;
                for (index, k) in range.clone().zip(&oracle[range]) {
                    assert_eq!(m.key_at(index), Some(*k));
                }
                let focus = if y == 0. {
                    self.view.explorer_row(root, 2)
                } else {
                    Some(root)
                };
                assert_eq!(self.view.focused(), focus);
                if name == "fraction" && i > 0 {
                    assert_eq!(old, ids(&self.view, root));
                }
                assert_eq!(m.anchor(), Some(2));
                assert_eq!(m.selected(), [2]);
                let first = (y / 24.).floor() as usize;
                if (4..104).contains(&first) {
                    assert_eq!(m.key_at(first), Some(1000 + first as u64 - 4));
                }
                if y == limit {
                    assert_eq!(
                        m.key_at(m.visible_count() - 1),
                        Some(group(self.size / 100 - 1))
                    );
                }
            }
        }
        if self.access {
            return;
        }
        for i in 0..n {
            let k = if i % 2 == 0 { 999 + self.size } else { 0 };
            let t = Instant::now();
            assert!(self.view.focus_explorer(root, k).unwrap());
            self.measure("reveal", i, t, false);
            self.check(if k == 0 { 0. } else { limit + 2400. });
            assert_eq!(self.view.focused(), self.view.explorer_row(root, k));
            assert_eq!(m.selected(), [2]);
        }
        self.filter(n);
    }
    fn filter(&mut self, n: usize) {
        let (send, rx) = mpsc::channel::<silvan::ExplorerSearch>();
        let (tx, receive) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            for search in rx {
                tx.send(search.run()).unwrap();
            }
        });
        let g = self.size / 100 - 1;
        let single = format!("Part {g}-99");
        for i in 0..n {
            for (name, query, count, first) in [
                ("single", single.as_str(), 2, Some(group(g))),
                ("tenth", "0-", self.size / 10 + self.size / 1000, Some(10)),
                ("none", "Absent", 0, None),
            ] {
                let start = Instant::now();
                send.send(self.model.search(query)).unwrap();
                let dispatch = start.elapsed().as_nanos();
                let result = receive.recv().unwrap();
                let resume = Instant::now();
                assert!(self.model.apply_filter(result));
                let search_slice = resume.elapsed().as_nanos().max(dispatch);
                let ns = self.measure(name, i, start, true);
                if i >= WARM {
                    self.times
                        .entry("search_ui")
                        .or_default()
                        .push(search_slice);
                    self.times
                        .entry("filter_frame")
                        .or_default()
                        .push(ns - (resume - start).as_nanos());
                }
                self.check(0.);
                assert_eq!(self.model.visible_count(), count as usize);
                assert_eq!(self.model.key_at(0), first);
                assert_eq!(self.model.filter(), query);
                if let Some(k) = first {
                    assert!(self.view.explorer_row(self.view.root, k).is_some());
                }
                if name == "single" {
                    assert_eq!(self.model.key_at(1), Some(999 + self.size));
                }
                if name == "tenth" {
                    assert_eq!(self.model.key_at(1), Some(1000));
                }
                assert_eq!(self.model.selected(), [2]);
            }
        }
        drop(send);
        worker.join().unwrap();
    }
    fn emit(self) {
        let suffix = if self.access { "_access" } else { "" };
        println!("peak\t{}{suffix}\t{:?}", self.size, self.peak);
        for (name, samples) in self.times {
            println!("series\t{name}{suffix}.{}\t{samples:?}", self.size);
        }
    }
}
pub fn run() {
    let mode = std::env::args().nth(2).unwrap();
    if mode == "cold" {
        Fixture::new(100_000, false, true);
        return;
    }
    let scene = silvan::DisplayList {
        clear: WHITE,
        commands: vec![],
    };
    let gpu = silvan::OffscreenRenderer::new(&scene).unwrap();
    let info = gpu.adapter_info();
    println!(
        "adapter\t{:?}\t{} {} {}",
        info.backend, info.name, info.driver, info.driver_info
    );
    drop(gpu);
    let n = if mode == "smoke" {
        WARM + 8
    } else {
        WARM + SAMPLES
    };
    for size in [0, 1000, 10_000, 100_000] {
        for access in [false, true] {
            pan(size, access);
        }
        if size >= 10_000 {
            for access in [false, true] {
                let mut f = Fixture::new(size, access, !access);
                f.operations(n);
                f.emit();
            }
        }
    }
}
