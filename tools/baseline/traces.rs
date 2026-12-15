//! A downstream 0.4.1 application. Visual updates include building the display list.
#[path = "examples/gantt/planner.rs"]
mod planner;
use silvan::{canvas::*, prelude::*, *};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    cell::RefCell,
    hint::black_box,
    rc::Rc,
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};

struct Heap;
#[global_allocator]
static ALLOCATOR: Heap = Heap;
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static LIVE: AtomicUsize = AtomicUsize::new(0);
static HIGH: AtomicUsize = AtomicUsize::new(0);

fn record(p: *mut u8, size: usize) -> *mut u8 {
    if !p.is_null() {
        ALLOCS.fetch_add(1, Relaxed);
        let current = LIVE.fetch_add(size, Relaxed).wrapping_add(size);
        HIGH.fetch_max(current, Relaxed);
    }
    p
}

// SAFETY: forward the original pointer, layout and size unchanged to System.
// Accounting uses only atomics and never calls the allocator recursively.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        record(unsafe { System.alloc(layout) }, layout.size())
    }
    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        record(unsafe { System.alloc_zeroed(layout) }, layout.size())
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, size) };
        record(p, size.wrapping_sub(layout.size()))
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(ptr, layout) };
    }
}

const WORK: [Counter; 5] = [
    Counter::NodesVisited,
    Counter::NodesRestyled,
    Counter::ParagraphsShaped,
    Counter::ParagraphsReflowed,
    Counter::LayoutPasses,
];

fn measure<T>(name: &str, action: impl FnOnce() -> T) -> T {
    let counts = WORK.map(Counter::read);
    let allocations = ALLOCS.load(Relaxed);
    let live = LIVE.load(Relaxed) as i64;
    HIGH.store(live as usize, Relaxed);
    let start = Instant::now();
    let result = black_box(action());
    let ns = start.elapsed().as_nanos();
    let delta = LIVE.load(Relaxed) as i64 - live;
    let peak = HIGH.load(Relaxed) as i64 - live;
    let allocated = ALLOCS.load(Relaxed) - allocations;
    let [visited, restyled, shaped, reflowed, passes] =
        std::array::from_fn(|i| WORK[i].read() - counts[i]);
    println!(
        "sample\t{name}\t{ns}\t{allocated}\t{delta}\t{peak}\t{visited}\t{restyled}\t{shaped}\t{reflowed}\t{passes}"
    );
    result
}

const PAPER: Color = Color([255; 4]);
fn app(w: u32, h: u32) -> App<'static> {
    App::new().size(w, h).font(
        Font::from_bytes(include_bytes!("assets/fonts/InterVariable.ttf").to_vec(), 0).unwrap(),
    )
}
fn node(v: &InputView<'_>, id: &str) -> NodeId {
    v.document
        .find_id(v.root, id)
        .unwrap_or_else(|| panic!("missing {id}"))
}
fn paint(v: &InputView<'_>) {
    black_box(v.scene(PAPER));
}

fn contains_parts(commands: &[PaintCommand], camera: Affine) -> bool {
    commands.iter().any(|cmd| match cmd {
        PaintCommand::Group(CanvasGroup::Transform(transform), children)
            if children.len() == 10_000 =>
        {
            *transform == camera
        }
        PaintCommand::Group(_, children) => contains_parts(children, camera),
        _ => false,
    })
}

fn parts() {
    let (mut view, id, camera, path, origins) = measure("parts.startup", || {
        let mut v = app(800, 600)
            .mount(|| html! {<canvas width="800" height="600"/>})
            .unwrap();
        let id = v.root;
        let outline = BezPath::from_svg("M0 0H8V8H0Z").unwrap();
        let path = fill_path(&outline, FillRule::NonZero).unwrap();
        let mut parts = Canvas::new();
        let mut origins = Vec::with_capacity(10_000);
        for key in 0..10_000 {
            let x = (key % 100) as f32 * 10.;
            let y = (key / 100) as f32 * 10.;
            origins.push([x, y]);
            parts.fill_rect(Rect::new(x, y, 8., 8.), Color([9, 95, 138, 255]));
        }
        let commands = parts.finish();
        let camera = signal([0f32; 2]);
        let offset = camera.clone();
        v.document
            .bind_canvas(id, move || {
                let [x, y] = offset.get();
                let mut scene = Canvas::new();
                scene.draw(Affine::translate((x as f64, y as f64)), commands.clone());
                scene.finish()
            })
            .unwrap();
        v.refresh().unwrap();
        paint(&v);
        (v, id, camera, path, origins)
    });
    let mut checksum = 0;
    for step in 0..65 {
        let expected = (step * 7919 + 23) % 10_000;
        let [x, y] = origins[expected];
        let pan = || {
            camera.set([396. - x, 296. - y]);
            view.refresh().unwrap();
            paint(&view);
        };
        measure(
            if step == 0 {
                "parts.pan_prime"
            } else {
                "parts.pan"
            },
            pan,
        );
        let transform = Affine::translate(((396. - x) as f64, (296. - y) as f64));
        assert!(contains_parts(&view.scene(PAPER).commands, transform));
        let picked = measure(
            if step == 0 {
                "parts.pick_prime"
            } else {
                "parts.pick"
            },
            || {
                let [x, y] = view.layout.canvas_point(id, [400., 300.]).unwrap();
                let [dx, dy] = camera.get();
                let p = Point::new((x - dx) as f64, (y - dy) as f64);
                origins.iter().rposition(|&[a, b]| {
                    hit_test(&path, Affine::translate((a as f64, b as f64)), p)
                })
            },
        );
        assert_eq!(picked, Some(expected));
        checksum += picked.unwrap();
    }
    println!("state\tparts.pick_sum\t{checksum}");
}

fn scroll(v: &mut InputView<'_>, position: [f32; 2], dy: f32) {
    v.handle(InputEvent::Scroll {
        position,
        delta: [0., dy],
    })
    .unwrap();
    paint(v);
}

fn table() {
    let (mut v, table, values) = measure("table.startup", || {
        let values = Rc::new(RefCell::new(vec![String::new(); 1000]));
        let rows = values.clone();
        let (grid,table)=virtual_table("Parts",(0..1000).collect(),vec![TableColumn::new("Name",380.)],
            32.,2,|_,a,b| a.cmp(&b),move |id,_|{
                let draft=rows.borrow()[id as usize].clone();
                let data=rows.clone();
                html! {<td><input id={format!("row-{id}")} value={draft}
                    on:input={move |e| data.borrow_mut()[id as usize]=e.value().unwrap().to_owned()}/></td>}
            }).unwrap();
        let view = app(420, 320).mount(|| grid).unwrap();
        paint(&view);
        (view, table, values)
    });
    let first = node(&v, "row-0");
    measure("table.edit", || {
        v.focus_node(first).unwrap();
        v.handle(InputEvent::Commit("Housing".into())).unwrap();
        paint(&v);
    });
    assert_eq!(values.borrow()[0], "Housing");
    let body = table.viewport().body;
    let p = [body.x + 40., body.y + 50.];
    measure("table.scroll_prime", || {
        scroll(&mut v, p, 32.);
        scroll(&mut v, p, -32.)
    });
    for i in 1..=64 {
        measure("table.scroll", || {
            scroll(&mut v, p, if i <= 32 { 32. } else { -32. })
        });
        assert_eq!(table.viewport().offset[1], i.min(64 - i) as f32 * 32.);
        if i == 32 {
            assert!(v.document.node(first).is_none());
        }
    }
    let restored = node(&v, "row-0");
    assert_ne!(restored, first);
    let value = v.editor(restored).unwrap().value();
    assert_eq!(value, "Housing");
    println!("state\ttable.restored\t{value}");
}

fn pointer(v: &mut InputView<'_>, phase: PointerPhase, position: [f32; 2]) {
    v.handle(InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position,
    })
    .unwrap();
}

fn bar_x(commands: &[PaintCommand]) -> Option<f32> {
    commands.iter().find_map(|cmd| match cmd {
        PaintCommand::FillRect(r, Color([59, 85, 191, 255])) => Some(r.x),
        PaintCommand::Group(_, children) => bar_x(children),
        _ => None,
    })
}

fn gantt() {
    use PointerPhase::{Down, Move, Up};
    let (mut v, table) = measure("gantt.startup", || {
        let (root, table) = planner::build().unwrap();
        let mut v = planner::app().unwrap().mount(|| root).unwrap();
        v.layout.set_scrollbar_metrics(16., false);
        v.refresh().unwrap();
        paint(&v);
        (v, table)
    });
    let r = v.layout.bounds(node(&v, "bar-1")).unwrap();
    let p = |x: f32| [r.x + 23.5 + x, r.y + r.height / 2.];
    pointer(&mut v, Down, p(0.));
    for i in 0..=60 {
        measure(
            if i == 0 {
                "gantt.drag_prime"
            } else {
                "gantt.drag"
            },
            || {
                pointer(&mut v, Move, p(i as f32 * 0.5));
                paint(&v);
            },
        );
        assert_eq!(v.captured(), Some(node(&v, "bar-1")));
        assert_eq!(bar_x(&v.scene(PAPER).commands), Some(10. + i as f32 * 0.5));
        assert_eq!(v.editor(node(&v, "start")).unwrap().value(), "2026-06-02");
    }
    measure("gantt.release", || {
        pointer(&mut v, Up, p(30.));
        paint(&v);
    });
    assert!(v.captured().is_none());
    for (name, expected) in [("start", "2026-06-05"), ("finish", "2026-06-11")] {
        let date = v.editor(node(&v, name)).unwrap().value();
        assert_eq!(date, expected);
        println!("state\tgantt.{name}\t{date}");
    }
    for _ in 0..15 {
        let r = v.layout.bounds(node(&v, "add")).unwrap();
        let at = [r.x + r.width / 2., r.y + r.height / 2.];
        pointer(&mut v, Down, at);
        pointer(&mut v, Up, at);
    }
    let b = table.viewport().body;
    let bar = [b.x + 320., b.y + 65.];
    let limit = v
        .layout
        .scroll_limit(v.table_wheel_target(bar).unwrap())
        .unwrap()[1];
    assert!(limit > 0.);
    let mut y = limit;
    for burst in 0..=8 {
        for dy in [-3.5, -36., -72., -5000., 4., 36., 5000.] {
            measure(
                if burst == 0 {
                    "gantt.wheel_prime"
                } else {
                    "gantt.wheel"
                },
                || scroll(&mut v, bar, dy),
            );
            y = (y + dy).clamp(0., limit);
            assert_eq!(table.viewport().offset, [0., y]);
            assert_eq!(table.selected(), Some(16));
            for key in table.visible_keys() {
                let top = |kind| {
                    let rect = v.layout.bounds(node(&v, &format!("{kind}-{key}"))).unwrap();
                    rect.y + rect.height / 2.
                };
                assert_eq!(top("task"), top("bar"));
            }
        }
    }
    assert_eq!(table.viewport().offset[1], limit);
    println!("state\tgantt.selected\t{}", table.selected().unwrap());
}

fn editor() {
    let (mut v, id, text) = measure("editor.startup", || {
        let text = "Field note.\n".repeat(1000);
        let draft = text.clone();
        let mut v = app(420, 320)
            .stylesheet(css!("textarea{font-size:19px;width:372px;height:110px}"))
            .mount(|| html! {<textarea value={draft}/>})
            .unwrap();
        let id = v.root;
        v.focus_node(id).unwrap();
        paint(&v);
        (v, id, text)
    });
    let caret = v.editor(id).unwrap().caret();
    for i in 0..=32 {
        measure(
            if i == 0 {
                "editor.insert_prime"
            } else {
                "editor.insert"
            },
            || {
                v.handle(InputEvent::Commit("x".into())).unwrap();
                paint(&v);
            },
        );
        assert_eq!(v.editor(id).unwrap().caret(), caret + 1);
        measure(
            if i == 0 {
                "editor.delete_prime"
            } else {
                "editor.delete"
            },
            || {
                v.handle(InputEvent::Key {
                    key: "Backspace".into(),
                    pressed: true,
                    repeat: false,
                    text: None,
                    modifiers: Modifiers::default(),
                })
                .unwrap();
                paint(&v);
            },
        );
        assert_eq!(v.editor(id).unwrap().value(), text);
        assert_eq!(v.editor(id).unwrap().caret(), caret);
    }
    println!("state\teditor.bytes\t{}", text.len());
}

fn documents() {
    let mut doc = Document::new();
    let mut retired = None;
    for i in 0..=100 {
        let id = measure(
            if i == 0 {
                "document.startup"
            } else {
                "document.open"
            },
            || {
                let title = signal(format!("Draft {i}"));
                let read = title.clone();
                doc.mount(html!{<main><button on:click={move |_| title.set("Saved".into())}>{move ||read.get()}</button></main>})
            },
        );
        assert_ne!(retired, Some(id));
        assert!(doc.node(id).is_some());
        let closed = measure(
            if i == 0 {
                "document.close_prime"
            } else {
                "document.close"
            },
            || doc.unmount(id),
        );
        assert!(closed && doc.node(id).is_none());
        retired = Some(id);
    }
    println!("state\tdocument.closed\t101");
}

fn windows() -> silvan::Result<()> {
    let start = Instant::now();
    let mut windows = app(420, 320).windows::<()>()?;
    let mut handles = Vec::new();
    for index in 0..2 {
        let mut last = None;
        let value = signal(0u64);
        let read = value.clone();
        handles.push(windows.open(
            |app| app.title(format!("Silvan baseline {index}")),
            || html! {<main>{move ||read.get()}</main>},
            move |event, _, handle| {
                if !matches!(event, InputWindowEvent::Presented) {
                    return Ok(WindowAction::Keep);
                }
                let frame = handle.last_presentation().unwrap();
                if let Some(prev) = last {
                    println!(
                        "interval\t{index}\t{}",
                        frame.at.duration_since(prev).as_nanos()
                    );
                } else {
                    let info = &frame.adapter;
                    println!(
                        "surface\t{index}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                        frame.at.duration_since(start).as_nanos(),
                        info.backend,
                        info.name,
                        info.driver,
                        info.driver_info,
                        frame.scale,
                        frame.physical_size[0],
                        frame.physical_size[1],
                        frame.frames
                    );
                }
                last = Some(frame.at);
                if frame.frames >= 25 {
                    return Ok(WindowAction::Close);
                }
                value.set(frame.frames);
                Ok(WindowAction::Refresh)
            },
        )?);
    }
    windows.run()?;
    for handle in handles {
        assert!(!handle.is_open() && !handle.send(()));
    }
    println!("state\twindows.closed\t2");
    Ok(())
}

fn main() -> silvan::Result<()> {
    if std::env::args().nth(1).as_deref() == Some("--desktop") {
        return windows();
    }
    parts();
    table();
    gantt();
    editor();
    documents();
    Ok(())
}
