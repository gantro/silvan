#[path = "../examples/multilingual/component.rs"]
mod example;
use silvan::prelude::*;
use silvan::{
    DisplayList, InputEvent, Modifiers, OffscreenRenderer, PaintCommand, Pointer, PointerPhase,
    accesskit::{
        Action, ActionData, ActionRequest, Role, TextDirection, TextPosition, TextSelection, TreeId,
    },
};

fn preview(scene: &DisplayList, y: f32) -> Vec<(Vec<u32>, f32, f32, bool)> {
    scene
        .commands
        .iter()
        .filter_map(|c| match c {
            PaintCommand::DrawGlyphRun { run, baseline, .. } if baseline[1] >= y => Some((
                run.glyphs.iter().map(|g| g.cluster).collect(),
                baseline[0],
                baseline[1],
                run.rtl,
            )),
            _ => None,
        })
        .collect()
}
#[test]
fn providers_share_wrapped_styled_clusters_and_reflow_retains_shaping() -> silvan::Result<()> {
    let mut view = example::app(TextRenderMode::Raster, 300)?
        .stylesheet(css!("#draft,#preview{letter-spacing:1px;word-spacing:2px}"))
        .mount(example::component)?;
    let id = view.document.find_id(view.root, "preview").unwrap();
    let top = view.layout.bounds(id).unwrap().y;
    let snapshot = |mode| view.layout.display_list(example::PAPER, mode);
    let raster = snapshot(TextRenderMode::Raster);
    let slug = snapshot(TextRenderMode::Slug);
    let wrapped = preview(&raster, top);
    assert_eq!(wrapped, preview(&slug, top));
    assert!(wrapped.iter().any(|r| r.3) && wrapped.last().unwrap().2 > wrapped[0].2);
    let hebrew = example::TEXT.find("שלום").unwrap() as u32;
    let rtl_glyphs = |s: &DisplayList| {
        s.commands
            .iter()
            .find_map(|c| match c {
                PaintCommand::DrawGlyphRun { run, color, .. }
                    if run.rtl && run.glyphs.iter().any(|g| g.cluster == hebrew) =>
                {
                    assert_eq!(*color, Color([28, 113, 96, 255]));
                    Some(run.clone())
                }
                _ => None,
            })
            .unwrap()
    };
    let rtl = rtl_glyphs(&raster);
    assert!(rtl.glyphs.iter().all(|g| g.id != 0));
    let ltr = raster
        .commands
        .iter()
        .find_map(|c| match c {
            PaintCommand::DrawGlyphRun { run, baseline, .. } if baseline[1] >= top && !run.rtl => {
                Some(run)
            }
            _ => None,
        })
        .unwrap();
    assert_ne!(ltr.face, rtl.face);
    let combined = example::TEXT.find('e').unwrap() as u32;
    assert!(ltr.glyphs.iter().any(|g| g.cluster == combined));
    assert!(!ltr.glyphs.iter().any(|g| g.cluster == combined + 1));
    let mut gpu = OffscreenRenderer::new(&raster)?;
    for scale in [1u32, 2] {
        for scene in [&raster, &slug] {
            gpu.set_scene_at_scale(scene, scale as f32)?;
            let pixels = gpu.render(300 * scale, 460 * scale, scale as f32)?;
            assert!(
                pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .any(|p| p[0] < 70 && p[1] > 80 && p[1] > p[0] + 35)
            );
        }
    }
    // The editable draft and the formatted preview use the same available width.
    let draft = view.document.find_id(view.root, "draft").unwrap();
    let rows = |scene: &DisplayList, area: silvan::Rect| {
        let mut lines: Vec<Vec<u32>> = vec![];
        let mut last = None;
        for c in &scene.commands {
            if let PaintCommand::DrawGlyphRun { run, baseline, .. } = c
                && (area.y..area.y + area.height).contains(&baseline[1])
            {
                if last != Some(baseline[1]) {
                    lines.push(vec![]);
                    last = Some(baseline[1]);
                }
                lines
                    .last_mut()
                    .unwrap()
                    .extend(run.glyphs.iter().map(|g| g.cluster));
            }
        }
        lines
    };
    let scene = view.scene(example::PAPER);
    assert_eq!(
        rows(&scene, view.layout.bounds(draft).unwrap()),
        rows(&scene, view.layout.bounds(id).unwrap())
    );
    let narrow_height = view.layout.bounds(id).unwrap().height;
    view.handle(InputEvent::Resize([850., 460.]))?;
    assert!(view.layout.bounds(id).unwrap().height < narrow_height);
    let wide = view
        .layout
        .display_list(example::PAPER, TextRenderMode::Slug);
    assert!(std::sync::Arc::ptr_eq(&rtl, &rtl_glyphs(&wide)));
    Ok(())
}

#[test]
fn bidi_pointer_keyboard_ime_and_accessible_selection_agree() -> silvan::Result<()> {
    for mode in [TextRenderMode::Raster, TextRenderMode::Slug] {
        for scale in [1., 2.] {
            let mut v = example::app(mode, 300)?
                .stylesheet(css!("#draft,#preview{letter-spacing:1px;word-spacing:2px} #draft{padding:4px 3px 2px 14px;border-left:5px solid navy}"))
                .mount(example::component)?;
            let draft = v.document.find_id(v.root, "draft").unwrap();
            v.focus_node(draft)?;
            let tree = v.accessibility_tree(scale);
            let (field_id, field) = tree
                .nodes
                .iter()
                .find(|(_, n)| n.role() == Role::MultilineTextInput)
                .unwrap();
            let (run_id, run) = field
                .children()
                .iter()
                .find_map(|id| {
                    tree.nodes
                        .iter()
                        .find(|(n, _)| n == id)
                        .filter(|(_, n)| n.value().unwrap_or("").contains("שלום"))
                })
                .unwrap();
            assert_eq!(run.text_direction(), Some(TextDirection::RightToLeft));
            let rect = run.bounds().unwrap();
            let positions = run.character_positions().unwrap();
            // Internal Hebrew boundaries avoid dual caret positions at bidi transitions.
            let hit = |i: usize| {
                [
                    (rect.x1 - f64::from(positions[i])) as f32 / scale as f32,
                    ((rect.y0 + rect.y1) / 2. / scale) as f32,
                ]
            };
            let position = hit(1);
            for phase in [PointerPhase::Down, PointerPhase::Up] {
                v.handle(InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase,
                    position,
                })?;
            }
            let expected = example::TEXT.find(run.value().unwrap()).unwrap()
                + usize::from(run.character_lengths()[0]);
            assert_eq!(v.editor(draft).unwrap().caret(), expected);
            let ime = v.ime_area().unwrap();
            assert!((ime.x - position[0]).abs() < 0.1);
            v.handle(InputEvent::Key {
                key: "ArrowLeft".into(),
                pressed: true,
                repeat: false,
                modifiers: Modifiers {
                    shift: true,
                    ..Default::default()
                },
                text: None,
            })?;
            let next = hit(2);
            assert!((v.ime_area().unwrap().x - next[0]).abs() < 0.1);
            let updated = v.accessibility_tree(scale);
            let selection = updated
                .nodes
                .iter()
                .find(|(id, _)| id == field_id)
                .unwrap()
                .1
                .text_selection()
                .unwrap();
            assert_eq!(
                selection.anchor,
                TextPosition {
                    node: *run_id,
                    character_index: 1
                }
            );
            assert_eq!(
                selection.focus,
                TextPosition {
                    node: *run_id,
                    character_index: 2
                }
            );
            let reverse = TextSelection {
                anchor: selection.focus,
                focus: selection.anchor,
            };
            assert!(v.accessibility_action(&ActionRequest {
                target_tree: TreeId::ROOT,
                target_node: *field_id,
                action: Action::SetTextSelection,
                data: Some(ActionData::SetTextSelection(reverse))
            })?);
            assert_eq!(v.editor(draft).unwrap().caret(), expected);
            v.handle(InputEvent::Preedit("ש".into(), Some((0, 2))))?;
            assert!(v.ime_area().is_some());
            v.handle(InputEvent::CancelIme)?;
            assert!((v.ime_area().unwrap().x - position[0]).abs() < 0.1);
            for (phase, point) in [
                (PointerPhase::Down, position),
                (PointerPhase::Move, next),
                (PointerPhase::Up, next),
            ] {
                v.handle(InputEvent::Pointer {
                    pointer: Pointer::Mouse,
                    phase,
                    position: point,
                })?;
            }
            let end = expected + usize::from(run.character_lengths()[1]);
            assert_eq!(
                v.editor(draft).unwrap().selected_text(),
                &example::TEXT[expected..end]
            );
        }
    }
    Ok(())
}

#[test]
fn headings_and_single_line_ellipsis_share_layout_and_semantics() -> silvan::Result<()> {
    let v=App::new().font_registry(example::fonts()?).stylesheet(css!(
        "p { width:85px;letter-spacing:1px;word-spacing:2px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis; }"
    )).mount(||html!{<main><h1>"A"</h1><h2>"B"</h2><h3>"C"</h3><h4>"D"</h4><h5>"E"</h5><h6>"F"</h6><p id="cut">"Supercalifragilisticexpialidocious"</p></main>})?;
    let levels: Vec<_> = v
        .accessibility_tree(1.)
        .nodes
        .into_iter()
        .filter(|(_, n)| n.role() == Role::Heading)
        .map(|(_, n)| n.level().unwrap())
        .collect();
    assert_eq!(levels, [0, 1, 2, 3, 4, 5]);
    let p = v.document.find_id(v.root, "cut").unwrap();
    let rect = v.layout.bounds(p).unwrap();
    let scene = v.scene(example::PAPER);
    let runs: Vec<_> = scene
        .commands
        .iter()
        .filter_map(|c| match c {
            PaintCommand::DrawGlyphRun { run, baseline, .. } if baseline[1] >= rect.y => {
                Some((run, baseline))
            }
            _ => None,
        })
        .collect();
    assert_eq!(runs.len(), 2);
    assert!(runs[0].0.glyphs.len() < 15 && !runs[0].0.glyphs.is_empty());
    let mark = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?
    .shape("…", 16.)?;
    assert_eq!(runs[1].0.glyphs[0].id, mark.glyphs[0].id);
    assert!(runs[1].1[0] + runs[1].0.advance[0] <= rect.x + rect.width);
    Ok(())
}

#[test]
fn cascade_selects_registered_faces_by_family_style_and_weight() -> silvan::Result<()> {
    let face = || {
        Font::from_bytes(
            include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )
    };
    let mut fonts = FontRegistry::new("Inter", face()?);
    let italic = fonts.register("Second Face", 400, FontStyle::Italic, face()?);
    let bold = fonts.register("Second Face", 700, FontStyle::Normal, face()?);
    let v=App::new().font_registry(fonts).stylesheet(css!(r#"
        main { --families: Missing, "Second Face", Inter; font-family: var(--families); }
        .first { font-style: italic; }
        .second { font-weight: 700; }
    "#)).mount(||html!{<main><p><span class="first">"One"</span>" "<span class="second">"Two"</span></p></main>})?;
    let scene = v.scene(example::PAPER);
    let ids: Vec<_> = scene
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            PaintCommand::DrawGlyphRun { run, .. } => Some(run.face),
            _ => None,
        })
        .collect();
    assert_eq!(ids, [italic, bold]);
    Ok(())
}

#[test]
fn ellipsis_marks_only_a_line_that_overflows_after_wrapping() -> silvan::Result<()> {
    let view = App::new()
        .font_registry(example::fonts()?)
        .stylesheet(css!("p{width:65px;overflow:hidden;text-overflow:ellipsis}"))
        .mount(|| html! {<p>"short Supercalifragilisticexpialidocious end"</p>})?;
    let mark = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?
    .shape("…", 16.)?
    .glyphs[0]
        .id;
    let scene = view.scene(example::PAPER);
    let mut rows = Vec::new();
    let mut marked = Vec::new();
    for cmd in scene.commands.iter() {
        if let PaintCommand::DrawGlyphRun { run, baseline, .. } = cmd {
            if rows.last() != Some(&baseline[1]) {
                rows.push(baseline[1]);
            }
            if run.glyphs.len() == 1 && run.glyphs[0].id == mark {
                marked.push(baseline[1]);
            }
        }
    }
    assert_eq!(rows.len(), 3);
    assert_eq!(marked, [rows[1]]);
    Ok(())
}

#[test]
fn p4_tab_stops_numeric_features_and_fallback_share_positioned_runs() -> silvan::Result<()> {
    let sheet = css!(
        "main{white-space:pre;font-size:18px;font-variant-numeric:tabular-nums;tab-size:48px}
        #off{tab-size:0} #spaces{tab-size:4} #prop{font-variant-numeric:proportional-nums}"
    );
    let v=App::new().size(240,200).font_registry(example::fonts()?).stylesheet(sheet)
        .mount(||html!{<main><div>"0123456789"</div><div>"1\t2"</div><div id="off">"1\t2"</div>
            <div id="spaces">"\t3"</div><div id="prop">"18"</div><div>"אב"</div><div>"    3"</div><div style="tab-size:13px">"1\t2"</div></main>})?;
    let mut first = None;
    for mode in [TextRenderMode::Raster, TextRenderMode::Slug] {
        let scene = v.layout.display_list(example::PAPER, mode);
        let runs: Vec<_> = scene
            .commands
            .iter()
            .filter_map(|c| match c {
                PaintCommand::DrawGlyphRun { run, baseline, .. } => Some((run, baseline[0])),
                _ => None,
            })
            .collect();
        assert_eq!(runs.len(), 11);
        let digit = runs[0].0.glyphs[0].advance[0];
        assert_eq!(runs[0].0.glyphs.len(), 10);
        assert!(
            runs[0]
                .0
                .glyphs
                .iter()
                .all(|g| (g.advance[0] - digit).abs() < 0.01)
        );
        assert!((runs[2].1 - 48.).abs() < 0.01);
        assert!((runs[4].1 - digit).abs() < 0.01);
        assert!((runs[5].1 - runs[8].1).abs() < 0.01 && runs[5].1 > 0.);
        assert!((runs[10].1 - 26.).abs() < 0.01);
        let prop = &runs[6].0.glyphs;
        assert!((prop[0].advance[0] - prop[1].advance[0]).abs() > 0.1);
        assert!(runs[7].0.rtl && runs[7].0.advance[0] > 0.);
        let geometry = preview(&scene, 0.);
        if let Some(prev) = first.replace(geometry.clone()) {
            assert_eq!(prev, geometry);
        }
        let mut gpu = OffscreenRenderer::new(&scene)?;
        let pixels = gpu.render(240, 200, 1.)?;
        assert!(pixels.as_chunks::<4>().0.iter().any(|p| p[0] < 150));
    }
    Ok(())
}
