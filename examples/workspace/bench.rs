use super::*;
use std::time::Instant;

fn find(v: &InputView<'_>, attr: &str, value: &str) -> NodeId {
    v.document
        .subtree(v.root)
        .into_iter()
        .find(|&n| v.document.node(n).unwrap().attribute(attr) == Some(value))
        .unwrap()
}
fn pointer(v: &mut InputView<'_>, phase: PointerPhase, x: f32) {
    v.handle(InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position: [x, 190.],
    })
    .unwrap();
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.05, "{a} != {b}")
}
fn verify(v: &InputView<'_>, dock: &Dock, split: NodeId, x: f32) {
    let bar = v.layout.bounds(split).unwrap();
    close(bar.x, x - 3.);
    close(bar.width, DIVIDER);
    assert_eq!(v.layout.hit_test([x, 190.]), Some(split));
    let right = dock.placement(A).unwrap().content.unwrap();
    close(right.x, bar.x + bar.width);
    close(right.x + right.width, W as f32);
    let left = dock.placement(PanelId(1)).unwrap().content.unwrap();
    close(left.x + left.width, bar.x);
    for (id, placement) in &dock.frame().panels {
        let n = find(v, "data-dock-panel", &id.0.to_string());
        let actual = v.layout.bounds(n);
        if let Some(expected) = placement.content {
            let r = actual.unwrap();
            close(r.width, expected.width);
            close(r.height, expected.height);
            close(r.x, expected.x);
            close(r.y, expected.y);
            let clip = v.layout.visible_bounds(n).unwrap();
            close(clip.width, r.width);
            close(clip.height, r.height);
        } else {
            assert!(actual.is_none());
        }
    }
    for p in [A, B] {
        let r = v.layout.visible_bounds(field(v, p)).unwrap();
        assert!(r.x >= right.x && r.x + r.width <= W as f32 + 0.05);
    }
}
pub fn run() -> silvan::Result<()> {
    let studio = Studio::new();
    let dock = &studio.dock;
    let app = app()?;
    let mut v = app.clone().mount(|| studio.root())?;
    let split = find(&v, "data-dock-divider", "2");
    let start = v.layout.bounds(split).unwrap().x + 3.;
    let saved = dock.snapshot();
    let mut drag = vec![];
    let mut up = vec![];
    let mut restore = vec![];
    let mut trace = vec![];
    for i in 0..288 {
        let origin = v.layout.bounds(split).unwrap().x + 3.;
        pointer(&mut v, PointerPhase::Down, origin);
        let x = 630. + ((i * 71 + 0x600) % 238) as f32;
        let t = Instant::now();
        pointer(&mut v, PointerPhase::Move, x);
        let scene = v.scene(Color([255; 4]));
        let ns = t.elapsed().as_nanos();
        assert!(!scene.commands.is_empty());
        assert_eq!(v.captured(), Some(split));
        verify(&v, dock, split, x);
        let release = x + 5.;
        let end = Instant::now();
        pointer(&mut v, PointerPhase::Up, release);
        let final_scene = v.scene(Color([255; 4]));
        let release_ns = end.elapsed().as_nanos();
        assert!(!final_scene.commands.is_empty());
        assert_eq!(v.captured(), None);
        verify(&v, dock, split, release);
        if i >= 32 {
            drag.push(ns);
            up.push(release_ns);
            trace.push([x as u32, release as u32]);
        }
    }
    drop(v);
    for i in 0..288 {
        assert!(dock.resize(2, 5.) || dock.resize(2, -5.));
        let t = Instant::now();
        assert!(!dock.restore(&saved, &[]).unwrap());
        let restored = app.clone().mount(|| studio.root())?;
        let scene = restored.scene(Color([255; 4]));
        let ns = t.elapsed().as_nanos();
        assert!(!scene.commands.is_empty());
        assert_eq!(dock.snapshot(), saved);
        assert_eq!(dock.frame().panels.len(), 12);
        verify(
            &restored,
            dock,
            find(&restored, "data-dock-divider", "2"),
            start,
        );
        if i >= 32 {
            restore.push(ns);
        }
    }
    println!("split_ns\t{drag:?}");
    println!("release_ns\t{up:?}");
    println!("restore_ns\t{restore:?}");
    println!("trace\t{trace:?}");
    println!("checks\t[12,8,288,288]");
    #[cfg(feature = "headless")]
    scales(&studio, app)?;
    Ok(())
}

// Real device targets at two scales, independent of the native monitor DPI.
#[cfg(feature = "headless")]
fn scales(studio: &Studio, app: App<'static>) -> silvan::Result<()> {
    let dock = &studio.dock;
    let mut source = app.clone().mount(|| studio.root())?;
    let areas = [
        WorkArea {
            monitor: 1,
            scale: 1.,
            bounds: Rect::new(0., 0., 1200., 700.),
        },
        WorkArea {
            monitor: 2,
            scale: 2.,
            bounds: Rect::new(-1200., 0., 1200., 700.),
        },
    ];
    let mut gpu = None;
    let mut trace = Vec::new();
    for i in 0..100 {
        let p = if i % 4 < 2 { A } else { B };
        let window = DockWindowId(500 + i as u64);
        let area = areas[i % 2];
        let id = field(&source, p);
        source.focus_node(id)?;
        if i == 0 || i == 2 {
            source.handle(InputEvent::Commit("*".into()))?;
        }
        source.handle(InputEvent::Key {
            key: "End".into(),
            modifiers: Default::default(),
            pressed: true,
            repeat: false,
            text: None,
        })?;
        source.handle(InputEvent::Key {
            key: "ArrowLeft".into(),
            modifiers: Modifiers {
                shift: true,
                ..Default::default()
            },
            pressed: true,
            repeat: false,
            text: None,
        })?;
        source.handle(InputEvent::Preedit("試".into(), None))?;
        let state = source.editor_transfer(id).unwrap();
        let request = dock
            .prepare_detach(
                p,
                window,
                area.monitor,
                Rect::new(area.bounds.x + 25., 50., 320., 230.),
                &areas,
            )
            .unwrap();
        let size = area.physical_size(request.destination.bounds);
        let mut dest = app
            .clone()
            .size(320, 230)
            .mount(|| studio.inspector(p, true))?;
        let target = field(&dest, p);
        dest.restore_editor(target, &state)?;
        dock.commit_detach(request).unwrap();
        source.refresh()?;
        assert!(source.document.node(id).is_none());
        assert_eq!(dock.owner(p), Some(DockOwner::Floating(window)));
        assert_eq!(dest.focused(), Some(target));
        assert_eq!(dest.editor(target).unwrap().selected_text(), "*");
        assert!(!dest.editor(target).unwrap().composing());
        let saved = dock.snapshot();
        assert!(!dock.restore(&saved, &areas).unwrap());
        assert_eq!(saved, dock.snapshot());
        let scene = dest.scene(Color([0; 4]));
        if gpu.is_none() {
            let renderer = silvan::OffscreenRenderer::new(&scene)?;
            let info = renderer.adapter_info();
            println!(
                "adapter\t{:?}\t{} {} {}",
                info.backend, info.name, info.driver, info.driver_info
            );
            gpu = Some(renderer);
        }
        let renderer = gpu.as_mut().unwrap();
        renderer.set_scene(&scene)?;
        let pixels = renderer.render(size[0], size[1], area.scale as f32)?;
        assert_eq!(pixels.len(), size[0] as usize * size[1] as usize * 4);
        let r = dest.layout.visible_bounds(target).unwrap();
        assert_eq!(dest.layout.hit_test([r.x + 4., r.y + 6.]), Some(target));
        let at = |x: f32, y: f32| {
            let [x, y] = [x, y].map(|a| (a * area.scale as f32) as usize);
            let offset = 4 * (y * size[0] as usize + x);
            &pixels[offset..offset + 4]
        };
        assert_eq!(at(r.x + 3., r.y + 4.)[3], 255);
        assert_ne!(at(r.x + 3., r.y + 4.), at(2., 2.));
        #[cfg(feature = "accessibility")]
        {
            let tree = dest.accessibility_tree(area.scale);
            let bounds = tree
                .nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .unwrap()
                .1
                .bounds()
                .unwrap();
            close(bounds.x0 as f32, r.x * area.scale as f32);
            close(bounds.y1 as f32, (r.y + r.height) * area.scale as f32);
        }
        let back = dest.editor_transfer(target).unwrap();
        drop(dest);
        dock.redock(window).unwrap();
        source.refresh()?;
        let live = field(&source, p);
        source.restore_editor(live, &back)?;
        assert_eq!(source.focused(), Some(live));
        let edit = source.editor(live).unwrap();
        assert_eq!(edit.value(), state.value());
        assert_eq!((edit.anchor(), edit.caret()), state.selection());
        assert!(dock.layout().floating.is_empty());
        trace.push([p.0, size[0] as u64, size[1] as u64]);
    }
    println!("scale_cycles\t{trace:?}");
    Ok(())
}
