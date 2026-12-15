// Supplement to traces.rs. The paired measurements never include this file.
fn extra_profile() -> silvan::Result<()> {
    let mut fonts = FontRegistry::from(Font::from_bytes(
        include_bytes!("assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?);
    measure("startup.discover", || fonts.discover_system_fonts());
    let css_text =
        "main {display:flex;flex-direction:column;} .accent {color:#123456;} p {height:22px;}";
    measure("startup.css", || compile_css(css_text).unwrap());
    let accent = signal(false);
    let color = accent.clone();
    let word = signal("Before");
    let text = word.clone();
    let mut v = app(420, 320)
        .stylesheet(css!(
            "main {display:flex;flex-direction:column;} .accent {color:#123456;} p {height:22px;}"
        ))
        .mount(|| {
            html! {
                <main>
                    <input id="edit" value="Caret"/>
                    <p class={move || if color.get() {"accent"} else {"normal"}}>"Stable"</p>
                    <p>{move || text.get()}</p>
                    for i in 0..12u64 {html!{<p>{i}</p>}}
                </main>
            }
        })?;
    v.focus_node(node(&v, "edit"))?;
    let css_count = Counter::StylesheetsCompiled.read();
    for i in 0..32 {
        measure("resize", || {
            v.handle(InputEvent::Resize([420. + (i % 2) as f32, 320.]))
                .unwrap()
        });
    }
    assert_eq!(Counter::StylesheetsCompiled.read(), css_count);
    let caret = v.ime_area().unwrap();
    let stable = |v: &InputView<'_>| {
        v.scene(PAPER)
            .commands
            .into_iter()
            .find_map(|c| match c {
                PaintCommand::DrawGlyphRun { run, baseline, .. } if run.glyphs.len() == 6 => {
                    Some((run, baseline))
                }
                _ => None,
            })
            .unwrap()
    };
    let (glyphs, baseline) = stable(&v);
    for i in 0..32 {
        let passes = Counter::LayoutPasses.read();
        measure("color", || {
            accent.set(i % 2 == 0);
            v.refresh().unwrap();
            paint(&v)
        });
        assert_eq!(Counter::LayoutPasses.read(), passes);
        let shapes = Counter::ParagraphsShaped.read();
        measure("paragraph", || {
            word.set(if i % 2 == 0 { "Later" } else { "Before" });
            v.refresh().unwrap();
            paint(&v)
        });
        assert_eq!(Counter::ParagraphsShaped.read() - shapes, 1);
        let (after, b) = stable(&v);
        assert!(std::sync::Arc::ptr_eq(&glyphs, &after));
        assert_eq!(baseline, b);
        assert_eq!(v.ime_area(), Some(caret));
    }
    let raw = signal((0..1_000u64).collect::<Vec<_>>());
    let shared = signal(Rc::new(raw.get()));
    for _ in 0..32 {
        measure("signal.keys", || raw.get());
        measure("signal.shared", || shared.get());
    }
    let calls = Rc::new(std::cell::Cell::new(0));
    let created = calls.clone();
    let (grid, table) = virtual_table(
        "Parts",
        (0..1000).collect(),
        vec![TableColumn::new("Name", 380.)],
        32.,
        2,
        |_, a, b| a.cmp(&b),
        move |id, _| {
            created.set(created.get() + 1);
            html! {<td><input id={format!("row-{id}")}/></td>}
        },
    )?;
    let mut view = app(420, 320).mount(|| grid)?;
    let p = [40., 84.];
    let body = view.table_wheel_target(p).unwrap();
    view.scroll_table_to(body, 2.)?;
    let start = calls.get();
    let row = node(&view, "row-1");
    view.focus_node(row)?;
    view.handle(InputEvent::Commit("Housing".into()))?;
    let keys = table.mounted_keys();
    for i in 0..32 {
        measure("table.partial", || {
            scroll(&mut view, p, if i % 2 == 0 { 1. } else { -1. })
        });
        assert_eq!(calls.get(), start);
        assert_eq!(table.mounted_keys(), keys);
        assert_eq!(view.focused(), Some(row));
        assert_eq!(view.editor(row).unwrap().value(), "Housing");
        measure("table.hit", || view.layout.hit_test(p).unwrap());
        measure("table.keys", || table.mounted_keys());
        measure("table.access", || view.accessibility_tree(1.));
    }
    let old_count = calls.get();
    let restyled = Counter::NodesRestyled.read();
    scroll(&mut view, p, 32.);
    assert_eq!(calls.get() - old_count, 1);
    assert!(Counter::NodesRestyled.read() - restyled < keys.len() as u64);
    assert_eq!(view.editor(row).unwrap().value(), "Housing");
    for _ in 0..16 {
        measure("table.sort", || table.sort_by_column(0).unwrap());
        view.refresh()?;
    }
    let tree_model = Tree::new(
        (0..1000)
            .map(|key| TreeItem::new(key, format!("Part {key}")))
            .collect(),
    )?;
    let tree_view = app(420, 320).mount(|| tree("Parts", &tree_model))?;
    for _ in 0..16 {
        measure("tree.snapshot", || tree_model.snapshot());
        measure("tree.access", || tree_view.accessibility_tree(1.));
    }
    // The timed replay uses the original path loop. This separate experiment
    // uses equivalent keyed rectangles with the same camera and point sequence.
    let mut drawing = Canvas::new();
    let origins: Vec<_> = (0..10_000)
        .map(|i| [(i % 100) as f32 * 10., (i / 100) as f32 * 10.])
        .collect();
    for (key, &[x, y]) in origins.iter().enumerate() {
        drawing.fill_rect_region(key as u64, Rect::new(x, y, 8., 8.), PAPER);
    }
    let (_, hits) = drawing.finish_with_hits();
    for i in 0..=64 {
        let [x, y] = origins[(i * 7919 + 23) % 10_000];
        let transform = Affine::translate(((396. - x) as f64, (296. - y) as f64));
        for point in [[400., 300.], [405., 300.]] {
            let expected = measure(
                if i == 0 {
                    "linear.first"
                } else {
                    "linear.rect"
                },
                || {
                    let p = transform.inverse() * Point::new(point[0] as f64, point[1] as f64);
                    origins.iter().rposition(|&[left, top]| {
                        p.x >= left as f64
                            && p.x < (left + 8.) as f64
                            && p.y >= top as f64
                            && p.y < (top + 8.) as f64
                    })
                },
            );
            let got = measure(if i == 0 { "index.first" } else { "index.rect" }, || {
                hits.pick(transform, point, 0.)
            });
            assert_eq!(got, expected.map(|k| k as u64));
        }
    }
    // Identical retained content with and without an outer clip. Batch small
    // queries so that clock granularity does not dominate the comparison.
    let mut record = Canvas::new();
    for (key, &[x, y]) in origins.iter().enumerate() {
        record.fill_rect_region(key as u64, Rect::new(x, y, 8., 8.), PAPER);
    }
    let layer = record.retain();
    let mut plain = Canvas::new();
    plain.draw_layer(Affine::IDENTITY, &layer);
    let mut clipped = Canvas::new();
    clipped.clipped(ClipShape::Rect(Rect::new(0., 0., 500., 1000.)), |c| {
        c.draw_layer(Affine::IDENTITY, &layer)
    });
    let (_, plain) = plain.finish_with_hits();
    let (_, clipped) = clipped.finish_with_hits();
    for (key, regions) in [("layer.all", plain), ("layer.clip", clipped)] {
        for i in 0..=32 {
            let result = measure(if i == 0 { "layer.prime" } else { key }, || {
                std::array::from_fn::<_, 64, _>(|j| {
                    let [x, y] = origins[(j * 7919 + 23) % 10_000];
                    regions.pick(Affine::IDENTITY, [x + 4., y + 4.], 0.)
                })
            });
            for (j, hit) in result.into_iter().enumerate() {
                let id = (j * 7919 + 23) % 10_000;
                let [x, y] = origins[id];
                let expected = origins.iter().rposition(|&[a, b]| {
                    x + 4. >= a && x + 4. < a + 8. && y + 4. >= b && y + 4. < b + 8.
                });
                assert_eq!(
                    hit,
                    expected
                        .filter(|_| key == "layer.all" || x + 4. < 500.)
                        .map(|k| k as u64)
                );
            }
        }
    }
    Ok(())
}
