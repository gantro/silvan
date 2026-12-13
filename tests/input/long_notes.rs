use super::*;
use silvan::{Color, FontRegistry, FontStyle, GlyphRun, PaintCommand};
use std::sync::Arc;

fn fonts() -> FontRegistry {
    let mut fonts = FontRegistry::new(
        "Inter",
        Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )
        .unwrap(),
    );
    fonts.register(
        "Noto Sans Hebrew",
        400,
        FontStyle::Normal,
        Font::from_bytes(
            include_bytes!("../../assets/fonts/NotoSansHebrew.ttf").to_vec(),
            0,
        )
        .unwrap(),
    );
    fonts
}

fn note(
    text: &str,
    fonts: Rc<RefCell<FontRegistry>>,
    class: silvan::Signal<&'static str>,
) -> InputView<'static> {
    let mut doc = Document::new();
    let text = text.to_owned();
    let root = doc.mount(html! {<textarea value={text} class={move ||class.get()}/>});
    let css = css!(
        r#"
        textarea { width:100%; height:100px; box-sizing:border-box; font-size:19px;
            padding:4px; font-family:Inter,'Noto Sans Hebrew'; }
        .center { text-align:center; color:navy }
        .rtl { direction:rtl; letter-spacing:1px; font-size:21px }
        textarea::selection { background: navy; color:white }
    "#
    );
    let layout =
        LayoutTree::with_shared_fonts(Cascade::new(&[control_stylesheet()], &[css]), fonts);
    let mut view = InputView::new(doc, root, layout, [214., 160.], TextRenderMode::Raster).unwrap();
    view.focus_node(root).unwrap();
    view
}

fn runs(view: &InputView<'_>) -> Vec<Arc<GlyphRun>> {
    view.scene(Color([255; 4]))
        .commands
        .iter()
        .filter_map(|c| match c {
            PaintCommand::DrawGlyphRun { run, .. } => Some(run.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn retains_the_unchanged_ends_and_releases_deleted_runs() {
    let class = signal("");
    let registry = Rc::new(RefCell::new(fonts()));
    let mut v = note("alpha\nbeta\ngamma", registry.clone(), class.clone());
    let initial = runs(&v);
    assert_eq!(initial.len(), 3);
    let retired = Arc::downgrade(&initial[1]);
    let (first, last) = (initial[0].clone(), initial[2].clone());
    drop(initial);
    key(&mut v, "ArrowUp");
    key(&mut v, "Home");
    key(&mut v, "ArrowRight");
    key(&mut v, "Enter");
    let split = runs(&v);
    assert_eq!(split.len(), 4);
    assert!(retired.upgrade().is_none());
    assert!(Arc::ptr_eq(&first, &split[0]) && Arc::ptr_eq(&last, &split[3]));
    key(&mut v, "Backspace");
    let joined = runs(&v);
    assert!(Arc::ptr_eq(&first, &joined[0]) && Arc::ptr_eq(&last, &joined[2]));
    assert_eq!(v.editor(v.root).unwrap().value(), "alpha\nbeta\ngamma");
    class.set("center");
    v.handle(InputEvent::Resize([180., 160.])).unwrap();
    assert!(Arc::ptr_eq(&joined[1], &runs(&v)[1]));
    class.set("rtl");
    v.refresh().unwrap();
    let rtl = runs(&v);
    assert!(!Arc::ptr_eq(&joined[1], &rtl[1]));
    *registry.borrow_mut() = fonts();
    v.refresh().unwrap();
    assert_ne!(rtl[0].face, runs(&v)[0].face);
}

fn compare(a: &InputView<'_>, b: &InputView<'_>) {
    let (left, right) = (a.editor(a.root).unwrap(), b.editor(b.root).unwrap());
    assert_eq!(left.value(), right.value());
    assert_eq!(
        (left.anchor(), left.caret()),
        (right.anchor(), right.caret())
    );
    assert_eq!(a.ime_area(), b.ime_area());
    let (l, r) = (a.scene(Color([255; 4])), b.scene(Color([255; 4])));
    assert_eq!(l.commands.len(), r.commands.len());
    for (x, y) in l.commands.iter().zip(&r.commands) {
        match (x, y) {
            (
                PaintCommand::DrawGlyphRun {
                    run: a,
                    baseline: p,
                    color: c,
                    ..
                },
                PaintCommand::DrawGlyphRun {
                    run: b,
                    baseline: q,
                    color: d,
                    ..
                },
            ) => {
                assert_eq!((p, c, a.rtl, a.size), (q, d, b.rtl, b.size));
                let glyphs = |run: &GlyphRun| {
                    run.glyphs
                        .iter()
                        .map(|g| (g.id, g.cluster, g.origin, g.advance))
                        .collect::<Vec<_>>()
                };
                assert_eq!(glyphs(a), glyphs(b));
            }
            _ => assert_eq!(format!("{x:?}"), format!("{y:?}")),
        }
    }
    #[cfg(feature = "accessibility")]
    for scale in [1., 2.] {
        assert_eq!(a.accessibility_tree(scale), b.accessibility_tree(scale));
    }
}

#[test]
fn pasted_wrapped_paragraph_survives_edits_hit_tests_and_undo() {
    let class = signal("");
    let cold = Rc::new(RefCell::new(fonts()));
    let mut retained = note("start\n", Rc::new(RefCell::new(fonts())), class.clone());
    let mut fresh = note("start\n", cold.clone(), class);
    let (copies, pairs) = if cfg!(debug_assertions) {
        (96, 4)
    } else {
        (384, 16)
    };
    let text = "Field notes with é and שלום. ".repeat(copies);
    let paste = InputEvent::Key {
        key: "v".into(),
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            shortcut: true,
            ..Default::default()
        },
        text: Some(text.clone()),
    };
    for v in [&mut retained, &mut fresh] {
        v.handle(paste.clone()).unwrap();
        assert!(v.editor(v.root).unwrap().value().ends_with(&text));
    }
    // Drop the comparison view's shaping cache at each checkpoint while
    // keeping its selection, scroll and history identical to the live view.
    let check = |a: &InputView<'_>, b: &mut InputView<'_>| {
        *cold.borrow_mut() = fonts();
        b.refresh().unwrap();
        compare(a, b);
    };
    check(&retained, &mut fresh);
    let retired = Arc::downgrade(runs(&retained).last().unwrap());
    for v in [&mut retained, &mut fresh] {
        for (phase, position) in [
            (PointerPhase::Down, [38., 24.]),
            (PointerPhase::Move, [130., 54.]),
            (PointerPhase::Up, [130., 54.]),
        ] {
            assert_eq!(v.layout.hit_test(position), Some(v.root));
            pointer(v, Pointer::Mouse, phase, position);
        }
    }
    let selection = retained.editor(retained.root).unwrap().selection();
    assert!(!selection.is_empty() && selection.start > text.len() / 2);
    check(&retained, &mut fresh);
    for v in [&mut retained, &mut fresh] {
        v.handle(InputEvent::Commit("edit".into())).unwrap();
    }
    assert!(retired.upgrade().is_none());
    check(&retained, &mut fresh);
    for v in [&mut retained, &mut fresh] {
        assert!(v.undo(v.root).unwrap());
        assert_eq!(v.editor(v.root).unwrap().selection(), selection);
        assert!(v.undo(v.root).unwrap());
        assert_eq!(v.editor(v.root).unwrap().value(), "start\n");
        assert!(v.redo(v.root).unwrap());
    }
    check(&retained, &mut fresh);
    for _ in 0..pairs {
        for v in [&mut retained, &mut fresh] {
            v.handle(InputEvent::Commit("x".into())).unwrap();
            key(v, "Backspace");
        }
    }
    assert!(
        retained
            .editor(retained.root)
            .unwrap()
            .value()
            .ends_with(&text)
    );
    check(&retained, &mut fresh);
}

#[cfg(feature = "accessibility")]
#[test]
fn incremental_edits_match_fresh_layout_including_scrolled_hit_tests() {
    use silvan::accesskit::Role;
    let initial = "start\n\nsame\nsame\nשלום with a long wrapped line and emoji 👩‍💻\nfinish";
    let class = signal("");
    let cold_fonts = Rc::new(RefCell::new(fonts()));
    let mut retained = note(initial, Rc::new(RefCell::new(fonts())), class.clone());
    let mut fresh = note(initial, cold_fonts.clone(), class.clone());
    let step = |a: &mut InputView<'_>, b: &mut InputView<'_>, event: InputEvent| {
        a.handle(event.clone()).unwrap();
        // Replacing the registry forces fresh shaping, wrapping and stops
        // without disturbing selection, composition, history or semantic IDs.
        *cold_fonts.borrow_mut() = fonts();
        b.handle(event).unwrap();
        compare(a, b);
    };
    let key = |key: &str, shift, shortcut| InputEvent::Key {
        key: key.into(),
        pressed: true,
        repeat: false,
        text: None,
        modifiers: Modifiers {
            shift,
            shortcut,
            alt: false,
        },
    };
    for scale in [1., 2.] {
        let tree = retained.accessibility_tree(scale);
        let run = &tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::TextRun && n.value() == Some("finish"))
            .unwrap()
            .1;
        let r = run.bounds().unwrap();
        let point = [
            ((r.x0 + f64::from(run.character_positions().unwrap()[2])) / scale) as f32,
            ((r.y0 + r.y1) / (2. * scale)) as f32,
        ];
        assert_eq!(retained.layout.hit_test(point), Some(retained.root));
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            step(
                &mut retained,
                &mut fresh,
                InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase,
                    position: point,
                },
            );
        }
        assert_eq!(
            retained.editor(retained.root).unwrap().caret(),
            initial.len() - 4
        );
        assert!((retained.ime_area().unwrap().x - point[0]).abs() < 0.1);
    }
    let mut apply = |event| step(&mut retained, &mut fresh, event);
    apply(key("End", false, false));
    apply(InputEvent::Commit("🌱".into()));
    apply(key("ArrowUp", false, false));
    apply(key("ArrowLeft", true, false));
    apply(InputEvent::Preedit("é🌱".into(), Some((0, 3))));
    apply(InputEvent::CancelIme);
    apply(InputEvent::Preedit("שלום".into(), Some((2, 4))));
    apply(InputEvent::Commit("שלום".into()));
    apply(key("Enter", false, false));
    apply(key("Backspace", false, false));
    apply(key("z", false, true));
    apply(key("Z", true, true));
    apply(InputEvent::Resize([140., 160.]));
    class.set("center");
    apply(InputEvent::Resize([300., 160.]));
    class.set("rtl");
    apply(key("a", false, true));
    apply(key("ArrowLeft", false, false));
    apply(InputEvent::Commit("ראש\n\n".into()));
    apply(key("z", false, true));
    apply(key("y", false, true));
    apply(key("a", false, true));
    apply(key("Delete", false, false));
    apply(key("z", false, true));
    let editor = retained.editor(retained.root).unwrap();
    assert!(editor.value().starts_with("ראש\n\n"));
    assert!(editor.value().ends_with("finish🌱"));
    assert_eq!(editor.selected_text(), editor.value());
    for scale in [1., 2.] {
        let tree = retained.accessibility_tree(scale);
        let field = &tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .unwrap()
            .1;
        let selection = field.text_selection().unwrap();
        let mut raw = String::new();
        for run in field.children() {
            let node = &tree.nodes.iter().find(|(id, _)| id == run).unwrap().1;
            let text = node.value().unwrap();
            assert_eq!(
                node.character_lengths()
                    .iter()
                    .map(|&n| n as usize)
                    .sum::<usize>(),
                text.len()
            );
            for (position, byte) in [
                (selection.anchor, editor.anchor()),
                (selection.focus, editor.caret()),
            ] {
                if position.node == *run {
                    let offset: usize = node.character_lengths()[..position.character_index]
                        .iter()
                        .map(|&n| n as usize)
                        .sum();
                    assert_eq!(raw.len() + offset, byte);
                }
            }
            raw.push_str(text);
        }
        assert_eq!(raw, editor.value());
    }
}

#[cfg(all(feature = "headless", feature = "raster-text"))]
#[test]
fn cached_selection_and_preedit_pixels_match_a_fresh_layout() -> silvan::Result<()> {
    let registry = Rc::new(RefCell::new(fonts()));
    let mut v = note(
        "first\nsecond\nthird\nשלום some wrapped text with é\nlast",
        registry.clone(),
        signal(""),
    );
    v.handle(InputEvent::Commit("🌱\nmore".into()))?;
    v.handle(InputEvent::Resize([168., 160.]))?;
    v.handle(InputEvent::Preedit("שלום".into(), Some((2, 6))))?;
    let cached = v.scene(Color([255; 4]));
    *registry.borrow_mut() = fonts();
    v.refresh()?;
    let fresh = v.scene(Color([255; 4]));
    let mut gpu = silvan::OffscreenRenderer::new(&cached)?;
    for scale in [1, 2] {
        gpu.set_scene_at_scale(&cached, scale as f32)?;
        let actual = gpu.render(168 * scale, 160 * scale, scale as f32)?;
        gpu.set_scene_at_scale(&fresh, scale as f32)?;
        let expected = gpu.render(168 * scale, 160 * scale, scale as f32)?;
        assert!(
            actual == expected,
            "different selection or IME output at {scale}x"
        );
    }
    Ok(())
}
