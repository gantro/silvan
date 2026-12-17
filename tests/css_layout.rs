use silvan::{
    Cascade, Color, Document, Font, Interaction, LayoutTree, NodeId, Property, Stylesheet,
    TextRenderMode, css, html, signal,
};

fn layout<'a>(defaults: &[&'a Stylesheet], authors: &[&'a Stylesheet]) -> LayoutTree<'a> {
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )
    .unwrap();
    LayoutTree::new(Cascade::new(defaults, authors), font)
}
fn update(tree: &mut LayoutTree, doc: &Document, id: NodeId, viewport: [f32; 2]) -> bool {
    tree.update(doc, id, viewport, Interaction::default())
        .unwrap()
}
fn child(doc: &Document, id: NodeId, n: usize) -> NodeId {
    doc.node(id).unwrap().children()[n]
}
fn near(actual: f32, expected: f32) {
    assert!(
        (actual - expected).abs() < 0.05,
        "expected {expected}, got {actual}"
    );
}

#[test]
fn text_fragments_follow_inherited_style_and_reflow_on_resize() {
    let mut doc = Document::new();
    let wide = signal(false);
    let class = wide.clone();
    let text = wide.clone();
    let root = doc.mount(html! {
        <main class={move || if class.get() { "wide" } else { "" }}>
            {move || if text.get() { "Wide word" } else { "Ink" }}
        </main>
    });
    let mut tree = layout(
        &[],
        &[css!(
            "main { display:flex; color:red; font-size:12px }
         .wide { display:grid; color:blue; font-size:24px }"
        )],
    );
    update(&mut tree, &doc, root, [160., 80.]);
    let id = child(&doc, root, 0);
    assert_eq!(tree.style(id).unwrap().color(), Color([255, 0, 0, 255]));
    let small = tree.bounds(id).unwrap();
    wide.set(true);
    doc.flush();
    update(&mut tree, &doc, root, [320., 100.]);
    assert_eq!(tree.style(id).unwrap().color(), Color([0, 0, 255, 255]));
    let large = tree.bounds(id).unwrap();
    assert!(large.width > small.width && large.height > small.height);
    wide.set(false);
    doc.flush();
    update(&mut tree, &doc, root, [160., 80.]);
    assert_eq!(tree.bounds(id), Some(small));
}

#[test]
fn file_and_inline_templates_preserve_word_boundaries_and_ignore_block_indentation() {
    let file = silvan::html_file!(
        "../crates/silvan-compiler/tests/fixtures/inline_separators.html",
        word = "Second"
    );
    let inline = html! {
        <main>
            <p id="words"><span>"First"</span>" "<em>{"Second"}</em></p>
            <p id="bound"><span>"First"</span>" "{"Second"}" "<span>"Third"</span></p>
            <p id="joined"><span>"First"</span><span>"Second"</span></p>
            <p id="nbsp"><span>"First"</span>"\u{a0}"<span>"Second"</span></p>
        </main>
    };
    let measure = |view| {
        let mut doc = Document::new();
        let root = doc.mount(view);
        let id = |s| doc.find_id(root, s).unwrap();
        let content = |node| {
            doc.subtree(node)
                .iter()
                .filter_map(|i| doc.node(*i)?.text())
                .collect::<String>()
        };
        assert_eq!(content(id("words")), "First Second");
        assert_eq!(content(id("bound")), "First Second Third");
        assert_eq!(content(id("joined")), "FirstSecond");
        assert_eq!(content(id("nbsp")), "First\u{a0}Second");
        let mut tree = layout(&[], &[]);
        update(&mut tree, &doc, root, [60., 400.]);
        let rects = ["words", "bound", "joined", "nbsp"].map(|s| tree.bounds(id(s)).unwrap());
        assert!(rects[0].height > rects[2].height);
        near(rects[2].height, rects[3].height);
        assert_eq!(rects[0].y, 0.);
        near(rects[1].y, rects[0].height);
        rects
    };
    assert_eq!(measure(file), measure(inline));
}

#[test]
fn origins_specificity_source_order_and_inline_importance() {
    let defaults = css!("#sample { color: blue; background: blue !important; }");
    let author = css!(
        r#"
        * { color: black; }
        main .sample { color: red; }
        #sample { color: blue; background-color: green !important; }
        main > [kind="chip"].sample { color: green !important; }
        main > [kind].sample { color: red !important; }
    "#
    );
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><p id="sample" class="x sample" kind="chip" style="color: white">"Ink"</p></main>});
    let p = child(&doc, root, 0);
    let mut tree = layout(&[defaults], &[author]);
    update(&mut tree, &doc, root, [300., 160.]);
    let style = tree.style(p).unwrap();
    assert_eq!(style.color(), Color([255, 0, 0, 255]));
    assert_eq!(
        tree.style(child(&doc, p, 0)).unwrap().color(),
        style.color()
    );
    assert_eq!(
        style.get(&Property::BackgroundColor).unwrap().color(),
        Some(Color([0, 0, 255, 255]))
    );
    let second=doc.mount(html!{<main><p id="sample" class="sample" kind="chip" style="color: white !important"/></main>});
    update(&mut tree, &doc, second, [300., 160.]);
    assert_eq!(
        tree.style(child(&doc, second, 0)).unwrap().color(),
        Color([255; 4])
    );
    assert!(tree.bounds(p).is_none());
}

#[test]
fn inherited_variables_fallback_cycles_and_relative_units() {
    let css = css!(
        r#"
        main { font-size: 20px; --base: 2em; --pad: var(--base); --ink: #abc; }
        p { --base: 9em; --a: var(--b); --b: var(--a); color: var(--a,var(--ink)); font-size: 150%;
            padding: var(--pad) 1rem; height: 10vh; width: 50vw; box-sizing: content-box; }
    "#
    );
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><p/></main>});
    let p = child(&doc, root, 0);
    let mut tree = layout(&[], &[css]);
    update(&mut tree, &doc, root, [400., 200.]);
    let s = tree.style(p).unwrap();
    assert_eq!(s.color(), Color([170, 187, 204, 255]));
    near(s.font_size(), 30.);
    let b = tree.bounds(p).unwrap();
    near(b.width, 240.);
    near(b.height, 140.);
}

#[test]
fn pseudo_classes_and_combinators_work_across_fragments() {
    let css = css!(
        r#"
        main > article > button[checked] { color: blue; }
        [disabled]:disabled {color: red;}
        article:hover button:focus {background: green;}
        button:active {color: white !important;}
    "#
    );
    let mut doc = Document::new();
    let root=doc.mount(html!{<main>if true {html!{<article><button checked="">"Tap"</button><button disabled=""/></article>}}</main>});
    let article = child(&doc, child(&doc, root, 0), 0);
    let btn = child(&doc, article, 0);
    let label = child(&doc, btn, 0);
    let mut tree = layout(&[], &[css]);
    update(&mut tree, &doc, root, [200., 200.]);
    assert_eq!(tree.style(btn).unwrap().color(), Color([0, 0, 255, 255]));
    assert_eq!(
        tree.style(child(&doc, article, 1)).unwrap().color(),
        Color([255, 0, 0, 255])
    );
    let interaction = Interaction {
        hovered: Some(label),
        focused: Some(btn),
        active: Some(btn),
    };
    assert!(
        !tree.update(&doc, root, [200., 200.], interaction).unwrap(),
        "paint-only state must reuse layout"
    );
    let b = tree.style(btn).unwrap();
    assert_eq!(b.color(), Color([255; 4]));
    assert_eq!(
        b.get(&Property::BackgroundColor).unwrap().color(),
        Some(Color([0, 128, 0, 255]))
    );
}

#[test]
fn block_flex_grid_media_and_position_update_on_resize() {
    let css = css!(
        r#"
        main { padding: 10px; position: relative; }
        .row { display:flex; gap:10px; } .row > div { flex:1 1 0px; height:25px; }
        .row > .double {flex-grow:2;} .grid { display:grid; grid-template-columns:50px 1fr 2fr; gap:5px; }
        .grid > div {height:20px;} aside {position:absolute;top:3px;right:7px;width:8px;height:9px;}
        @media (max-width: 250px) and (min-height: 100px) {.row {display:none;} .grid {grid-template-columns:1fr 1fr 1fr;}}
    "#
    );
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><div class="row"><div/><div class="double"/></div><div class="grid"><div/><div/><div/></div><aside/></main>});
    let row = child(&doc, root, 0);
    let grid = child(&doc, root, 1);
    let aside = child(&doc, root, 2);
    let mut tree = layout(&[], &[css]);
    update(&mut tree, &doc, root, [330., 200.]);
    near(tree.bounds(child(&doc, row, 0)).unwrap().width, 100.);
    near(tree.bounds(child(&doc, row, 1)).unwrap().x, 120.);
    near(
        tree.bounds(child(&doc, grid, 2)).unwrap().width,
        250. / 3. * 2.,
    );
    near(tree.bounds(grid).unwrap().y, 35.);
    near(tree.bounds(aside).unwrap().x, 315.);
    near(tree.bounds(aside).unwrap().y, 3.);
    update(&mut tree, &doc, root, [240., 200.]);
    assert!(tree.bounds(row).is_none());
    near(tree.bounds(grid).unwrap().y, 10.);
    near(tree.bounds(child(&doc, grid, 0)).unwrap().width, 70.);
}

#[test]
fn intrinsic_shaping_wraps_at_the_same_width_used_for_paint() {
    let sheet = css!(
        "main {font-size:20px; line-height:1.5;} p {width:80px;} .nowrap {white-space:nowrap;}"
    );
    let mut doc = Document::new();
    let root = doc.mount(
        html! {<main><p>"Hello hello hello"</p><p class="nowrap">"Hello hello hello"</p></main>},
    );
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [300., 300.]);
    near(tree.bounds(child(&doc, root, 0)).unwrap().height, 90.);
    near(tree.bounds(child(&doc, root, 1)).unwrap().height, 30.);
    let scene = tree.display_list(Color([0; 4]), TextRenderMode::Raster);
    let lines: Vec<_> = scene
        .commands
        .iter()
        .filter_map(|c| match c {
            silvan::PaintCommand::DrawGlyphRun { baseline, .. } => Some(baseline[1]),
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 6);
    near(lines[1] - lines[0], 30.);
    near(lines[2] - lines[1], 30.);
    near(lines[5], lines[3]);
}

#[test]
fn scroll_clamps_chains_preserves_offsets_and_clips_hit_testing() {
    let css = css!(
        "main {height:100%; overflow:auto;} section {height:60px;overflow:auto;} p {height:40px;} footer {height:150px;} .short {height:10px;}"
    );
    let short = signal(false);
    let read = short.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section><p/><p/><p class={move || if read.get() {"short"}else{"tall"}}/></section><footer/></main>});
    let inner = child(&doc, root, 0);
    let last = child(&doc, inner, 2);
    let footer = child(&doc, root, 1);
    let mut tree = layout(&[], &[css]);
    update(&mut tree, &doc, root, [200., 100.]);
    near(tree.scroll_limit(inner).unwrap()[1], 60.);
    assert_eq!(tree.hit_test([10., 82.]), Some(footer));
    assert!(tree.scroll_at([10., 10.], [0., 50.]));
    assert_eq!(tree.scroll_offset(root), Some([0., 0.]));
    assert_eq!(tree.hit_test([10., 35.]), Some(last));
    assert!(tree.scroll_at([10., 35.], [0., 30.]));
    near(tree.scroll_offset(root).unwrap()[1], 20.);
    assert_eq!(tree.scroll_offset(inner), Some([0., 60.]));
    update(&mut tree, &doc, root, [225., 100.]);
    near(tree.scroll_offset(inner).unwrap()[1], 60.);
    short.set(true);
    doc.flush();
    update(&mut tree, &doc, root, [225., 100.]);
    near(tree.scroll_offset(inner).unwrap()[1], 30.);
    assert!(!tree.scroll_at([500., 500.], [0., 20.]));
    tree.scroll_at([10., 10.], [0., -1000.]);
    assert_eq!(tree.scroll_offset(root), Some([0.; 2]));
    assert_eq!(tree.scroll_offset(inner), Some([0.; 2]));
}

#[test]
fn image_intrinsic_size_and_css_constraints_feed_the_painted_box() {
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><img src="mark"/></main>});
    let image = child(&doc, root, 0);
    let sheet = css!("main {display:flex;} img {width:50%; max-width:80px; min-width:30px;}");
    let mut tree = layout(&[], &[sheet]);
    tree.set_image(
        "mark",
        Some(std::sync::Arc::new(
            silvan::Image::from_rgba8(12, 8, vec![255; 12 * 8 * 4]).unwrap(),
        )),
    );
    for (w, expected) in [(240., 80.), (120., 60.), (40., 30.)] {
        update(&mut tree, &doc, root, [w, 100.]);
        let rect = tree.bounds(image).unwrap();
        near(rect.width, expected);
        near(rect.height, expected * 2. / 3.);
        let scene = tree.display_list(Color([0; 4]), TextRenderMode::Raster);
        assert!(
            scene
                .commands
                .iter()
                .any(|c| matches!(c,silvan::PaintCommand::DrawImage(r,_) if *r==rect))
        );
    }
}

#[test]
fn horizontal_scroll_hidden_overflow_and_paint_order_share_hit_geometry() {
    let sheet = css!(
        r#"main {position:relative;} section {width:50px;height:30px;overflow-x:scroll;}
        .wide {width:100px;height:12px;} .overlay {position:absolute;left:10px;top:4px;width:10px;height:10px;z-index:2;}
        .under {position:absolute;left:10px;top:4px;width:10px;height:10px;z-index:1;}"#
    );
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section><div class="wide"/></section><div class="overlay"/><div class="under"/></main>});
    let section = child(&doc, root, 0);
    let wide = child(&doc, section, 0);
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [100., 40.]);
    assert_eq!(tree.hit_test([14., 7.]), Some(child(&doc, root, 1)));
    assert_ne!(tree.hit_test([65., 7.]), Some(wide));
    assert!(tree.scroll_at([3., 7.], [1000., 0.]));
    near(tree.bounds(wide).unwrap().x, -50.);
    assert_eq!(tree.scroll_offset(section), Some([50., 0.]));
    assert!(!tree.scroll_at([3., 7.], [1000., 0.]));
}

#[cfg(feature = "headless")]
#[test]
fn scroll_moves_offscreen_pixels_inside_the_clip_only()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><section><p/><p class="next"/></section></main>});
    let sheet = css!(
        "main {background:white;height:24px;padding:2px;} section {width:12px;height:10px;overflow:hidden auto;} p {height:10px;background:red;} .next {background:blue;}"
    );
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [24., 24.]);
    let clear = Color([255; 4]);
    let mut gpu =
        silvan::OffscreenRenderer::new(&tree.display_list(clear, TextRenderMode::Raster))?;
    for (step, expected) in [(0, [255, 0, 0, 255]), (1, [0, 0, 255, 255])] {
        if step == 1 {
            assert!(tree.scroll_at([5., 5.], [0., 10.]));
            gpu.set_scene(&tree.display_list(clear, TextRenderMode::Raster))?;
        }
        let pixels = gpu.render(24, 24, 1.)?;
        let pixel = |x: usize, y: usize| &pixels[(y * 24 + x) * 4..(y * 24 + x + 1) * 4];
        assert_eq!(pixel(5, 5), expected);
        assert_eq!(pixel(5, 13), [255; 4]);
        assert_eq!(pixel(16, 5), [255; 4]);
    }
    Ok(())
}
#[path = "../examples/gallery/gallery.rs"]
mod gallery;

#[test]
fn dynamic_inline_styles_relayout_only_when_geometry_changes() {
    let source = signal(String::from("width: 30px; color: red"));
    let read = source.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><p style={move || read.get()}>"Ink"</p></main>});
    let p = child(&doc, root, 0);
    let mut tree = layout(&[], &[]);
    update(&mut tree, &doc, root, [150., 100.]);
    source.set("width:30px; color:blue".into());
    assert_eq!(doc.flush(), [p]);
    assert!(!update(&mut tree, &doc, root, [150., 100.]));
    assert_eq!(tree.style(p).unwrap().color(), Color([0, 0, 255, 255]));
    source.set("width: 50%".into());
    doc.flush();
    assert!(update(&mut tree, &doc, root, [150., 100.]));
    near(tree.bounds(p).unwrap().width, 75.);
    source.set("unknown-property: value".into());
    doc.flush();
    assert!(
        tree.update(&doc, root, [150., 100.], Interaction::default())
            .unwrap_err()
            .contains("unknown-property")
    );
    source.set("width: 6px".into());
    doc.flush();
    update(&mut tree, &doc, root, [150., 100.]);
    near(tree.bounds(p).unwrap().width, 6.);
}

#[test]
fn gallery_panel_toggle_reflows_cards_without_a_window_resize() {
    let mut g = gallery::Gallery::new([780., 1050.]).unwrap();
    let toggle = g.doc.find_id(g.root, "resize-panel").unwrap();
    let panel = g.doc.find_id(g.root, "sources").unwrap();
    let first = child(&g.doc, panel, 0);
    let third = child(&g.doc, panel, 2);
    for compact in [false, true, false] {
        let a = g.layout.bounds(first).unwrap();
        let c = g.layout.bounds(third).unwrap();
        if compact {
            near(g.layout.bounds(panel).unwrap().width, 499.);
            near(a.width, 244.5);
            near(c.x, a.x);
            near(c.y, a.y + a.height + 10.);
        } else {
            near(c.y, a.y);
            assert!(c.x > a.x);
        }
        let b = g.layout.bounds(toggle).unwrap();
        assert_eq!(
            g.button(g.layout.hit_test([b.x + 4., b.y + 4.])),
            Some(toggle)
        );
        g.doc.click(toggle);
        g.update().unwrap();
    }
}

#[test]
fn gallery_reverses_the_mounted_swatches_and_preserves_scroll_on_restyle() {
    let mut g = gallery::Gallery::new([780., 600.]).unwrap();
    let article = child(&g.doc, g.root, 1);
    let section = child(&g.doc, article, 0);
    let button = child(&g.doc, child(&g.doc, section, 0), 1);
    let strip = child(&g.doc, section, 2);
    let moss = child(&g.doc, strip, 0);
    let before = g.layout.bounds(moss).unwrap();
    let b = g.layout.bounds(button).unwrap();
    let target = g.layout.hit_test([b.x + b.width / 2., b.y + b.height / 2.]);
    assert_eq!(g.button(target), Some(button));
    g.doc.click(button);
    g.update().unwrap();
    assert_eq!(
        g.doc.node(child(&g.doc, button, 0)).unwrap().text(),
        Some("Restore order")
    );
    assert!(g.layout.bounds(moss).unwrap().x > before.x);
    assert!(g.layout.scroll_at([40., 80.], [0., 100.]));
    g.viewport = [400., 600.];
    g.update().unwrap();
    assert_eq!(g.layout.scroll_offset(g.root), Some([0., 100.]));
    assert!(!g.scene().commands.is_empty());
}

#[test]
fn calc_uses_the_containing_content_size_across_resize_and_style_changes() {
    let sheet = css!(
        "section{width:50%;height:80px;padding:5px} .sized{width:calc(50% - 12px);height:calc(25% + 2px)}"
    );
    let mut doc = Document::new();
    let inline = signal("");
    let binding = inline.clone();
    let root=doc.mount(html!{<main><section><div id="child" class="sized" style={move || binding.get()}/></section></main>});
    let child = doc.find_id(root, "child").unwrap();
    let mut tree = layout(&[], &[sheet]);
    for (width, expected) in [(400., 88.), (600., 138.), (20., 0.)] {
        assert!(update(&mut tree, &doc, root, [width, 100.]));
        let r = tree.bounds(child).unwrap();
        near(r.width, expected);
        near(r.height, 22.);
        assert!(!update(&mut tree, &doc, root, [width, 100.]));
    }
    inline.set("width:calc(50% + 4px)");
    doc.flush();
    assert!(update(&mut tree, &doc, root, [20., 100.]));
    near(tree.bounds(child).unwrap().width, 9.);
}

#[cfg(feature = "animations")]
#[test]
fn color_reaches_inheriting_text_and_transform_functions_use_box_coordinates() {
    let moving = signal(false);
    let class = moving.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{<main class={move || if class.get() {"on"}else{""}}><p><span>"Ink"</span></p><div id="tile"/></main>});
    let tile = doc.find_id(root, "tile").unwrap();
    let sheet = css!(
        "main {color:black;background-color:#00f0;transition:color 100ms linear,background-color 100ms linear}
        main.on {color:white;background-color:red}
        #tile {width:60px;height:20px;transition:transform 100ms linear}
        .on #tile {transform:translateX(50%) rotate(180deg) scale(2)}"
    );
    let mut tree = layout(&[], &[sheet]);
    let ms = std::time::Duration::from_millis;
    tree.update_at(&doc, root, [250., 150.], Interaction::default(), ms(0))
        .unwrap();
    let initial = tree.bounds(tile).unwrap();
    moving.set(true);
    doc.flush();
    assert!(
        !tree
            .update_at(&doc, root, [250., 150.], Interaction::default(), ms(10))
            .unwrap()
    );
    assert!(tree.advance_animations_at(ms(60)));
    let mid = tree.bounds(tile).unwrap();
    near(mid.width, 30.);
    near(mid.height, 90.);
    near(
        mid.x + mid.width * 0.5,
        initial.x + initial.width * 0.5 + 15.,
    );
    let commands = tree
        .display_list(Color([0; 4]), TextRenderMode::Slug)
        .commands;
    assert!(commands.iter().any(|cmd| matches!(
        cmd,
        silvan::PaintCommand::FillRect(_, Color([255, 0, 0, 128]))
    )));
    let ink = commands
        .into_iter()
        .find_map(|cmd| match cmd {
            silvan::PaintCommand::DrawGlyphRun { color, .. } => Some(color),
            _ => None,
        })
        .unwrap();
    assert_eq!(ink, Color([128, 128, 128, 255]));
}

#[cfg(feature = "runtime-css")]
#[test]
fn runtime_and_compiled_css_accept_the_same_box_effects() {
    let valid = "section{width:calc(50% - 12px);box-shadow:2px -1px 3px;transition:color 1s,transform 120ms linear}";
    let compiled = css!(
        "section{width:calc(50% - 12px);box-shadow:2px -1px 3px;transition:color 1s,transform 120ms linear}"
    );
    let runtime = silvan::compile_css(valid).unwrap();
    for (a, b) in compiled.rules[0]
        .declarations
        .iter()
        .zip(&runtime.rules[0].declarations)
    {
        assert_eq!(a.property, b.property);
        assert_eq!(a.value, b.value);
    }
    let modern = css!("section {--Ink:hsla(.5turn,100%,50%,50%);color:var(--Ink);
        background:rgb(10% 0 1 / .5) linear-gradient(currentColor,white) right bottom / contain round;
        flex:12px;overflow:clip auto}");
    let runtime = silvan::compile_css("section {--Ink:hsla(.5turn,100%,50%,50%);color:var(--Ink);
        background:rgb(10% 0 1 / .5) linear-gradient(currentColor,white) right bottom / contain round;
        flex:12px;overflow:clip auto}").unwrap();
    assert_eq!(
        modern.rules[0].declarations.len(),
        runtime.rules[0].declarations.len()
    );
    for (a, b) in modern.rules[0]
        .declarations
        .iter()
        .zip(&runtime.rules[0].declarations)
    {
        assert_eq!(a.property, b.property);
        assert_eq!(a.value, b.value);
    }
    for property in [
        "background:red blue",
        "background:url(icon) center / -1px",
        "background-position:right left",
        "background-repeat:repeat-x space",
        "flex:2 -1 10px",
        "overflow:hidden clip auto",
        "width:calc(50% * 2px)",
        "box-shadow:inset 0 1px 10% red",
        "transition:width 1s",
    ] {
        let error = silvan::compile_css(&format!("section {{\n  {property}\n}}")).unwrap_err();
        assert_eq!(error.line, 2, "{error}");
        assert!(error.column >= 3, "{error}");
    }
}

#[test]
fn css_color_functions_and_nested_substitution_follow_the_element() {
    use silvan_schema::css::Value;
    let sheet = css!(
        r#"
        main { --cycle: var(--cycle); --channel: var(--cycle, 100%); --image: url(TileCase); color: navy }
        main.hot { color: hsl(.5turn 100% 50% / 50%) }
        p { color: currentColor; border: 1px solid currentColor; background: currentColor;
            background-image: var(--image); box-shadow: 0 2px currentColor }
        span { color: rgb(var(--channel) 0 50% / 200%); border-color: currentColor }
        aside { background: linear-gradient(currentColor, rgba(300,-4,0,.5)) }
    "#
    );
    let hot = signal(false);
    let class = hot.clone();
    let mut doc = Document::new();
    let root = doc.mount(
        html! {<main class={move || if class.get() {"hot"} else {""}}><p/><span/><aside/></main>},
    );
    let mut tree = layout(&[], &[sheet]);
    for (active, ink) in [
        (false, Color([0, 0, 128, 255])),
        (true, Color([0, 255, 255, 128])),
    ] {
        hot.set(active);
        doc.flush();
        update(&mut tree, &doc, root, [200., 100.]);
        let p = tree.style(child(&doc, root, 0)).unwrap();
        assert_eq!(p.color(), ink);
        assert_eq!(
            p.get(&Property::BackgroundColor)
                .unwrap()
                .used_color(p.color()),
            Some(ink)
        );
        assert_eq!(
            p.get(&Property::BackgroundImage),
            Some(&Value::Image("TileCase".into()))
        );
        let span = tree.style(child(&doc, root, 1)).unwrap();
        assert_eq!(
            p.get(&Property::BorderTopColor),
            span.get(&Property::BorderTopColor)
        );
        assert_eq!(span.color(), Color([255, 0, 128, 255]));
        assert_eq!(
            p.get(&Property::BoxShadow)
                .unwrap()
                .outer_shadow()
                .unwrap()
                .color,
            None
        );
        let Some(Value::GradientWithCurrentColor { stops, .. }) = tree
            .style(child(&doc, root, 2))
            .unwrap()
            .get(&Property::BackgroundImage)
        else {
            panic!("expected gradient")
        };
        assert_eq!(stops[0].color, None);
        assert_eq!(stops[1].color, Some(Color([255, 0, 0, 128])));
    }
    for source in [
        "color:rgb(10%,0,0)",
        "color:hsl(0,20,20)",
        "color:rgb(1,2,3 / .5)",
    ] {
        assert!(
            silvan_schema::css::inline_style(source).is_err(),
            "{source}"
        );
    }
}

#[test]
fn variable_tokens_keep_calc_whitespace_and_invalid_substitution_unsets_the_winner() {
    let sheet = css!(
        "main { --n:4; --calculation:calc(50% - var(--offset, 2px)); color:navy }
        section { width:var(--calculation); color:red; color:rgb(var(--n)px 0 0) }"
    );
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><section/></main>});
    let section = child(&doc, root, 0);
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [100., 40.]);
    near(tree.bounds(section).unwrap().width, 48.);
    assert_eq!(
        tree.style(section).unwrap().color(),
        Color([0, 0, 128, 255])
    );
    // A number and adjacent identifier stay separate tokens after substitution.
    let mut invalid = layout(
        &[],
        &[css!("section {--n:4; width:10px; width:var(--n)px}")],
    );
    update(&mut invalid, &doc, root, [100., 40.]);
    near(invalid.bounds(section).unwrap().width, 100.);
}

#[test]
fn flex_basis_and_omitted_zero_in_indefinite_columns() {
    let sheet=css!("section {display:flex;flex-direction:column} section div {flex:0;min-height:0}
        #percent {flex:0 1 0%} i {display:block;height:30px}
        aside {display:flex;flex-wrap:wrap;width:25px} b {display:block;flex:12px} #second {flex-grow:0;flex-shrink:0;flex-basis:20px}");
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section><div id="zero"><i/></div></section><section><div id="percent"><i/></div></section><aside><b/><b id="second"/></aside></main>});
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [150., 150.]);
    let bounds = |key| tree.bounds(doc.find_id(root, key).unwrap()).unwrap();
    near(bounds("zero").height, 0.);
    near(bounds("percent").height, 30.);
    near(bounds("second").width, 20.);
    let first = child(&doc, child(&doc, root, 2), 0);
    near(tree.bounds(first).unwrap().width, 25.);
    assert_eq!(
        tree.style(first).unwrap().get(&Property::FlexBasis),
        Some(&silvan_schema::css::Value::Length(
            12.,
            silvan_schema::css::Unit::Px
        ))
    );
}

#[test]
fn overflow_axes_compute_before_inheritance_and_classic_gutters_follow_content() {
    let sheet = css!(
        "main {width:150px} section {width:50px;height:30px;overflow:hidden auto}
        section div {height:65px} .small div {height:8px}
        #clip {height:20px;overflow:clip visible} #clip b {display:block;height:40px}
        aside {height:20px;overflow:clip scroll} footer {overflow:inherit;height:2px}"
    );
    let small = signal(false);
    let toggle = small.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section class={move || if toggle.get() {"small"}else{""}}><div/></section><article id="clip"><b/></article><aside><footer/></aside></main>});
    let section = child(&doc, root, 0);
    let content = child(&doc, section, 0);
    let clip = child(&doc, root, 1);
    let aside = child(&doc, root, 2);
    let mut tree = layout(&[], &[sheet]);
    tree.set_scrollbar_metrics(8., false);
    update(&mut tree, &doc, root, [150., 140.]);
    near(tree.bounds(content).unwrap().width, 42.);
    for node in [aside, child(&doc, aside, 0)] {
        assert_eq!(
            tree.style(node)
                .unwrap()
                .get(&Property::OverflowX)
                .unwrap()
                .word(),
            Some("hidden")
        );
    }
    assert!(!tree.scroll_to(clip, [0., 12.]));
    assert_eq!(tree.scroll_limit(clip), Some([0., 0.]));
    small.set(true);
    doc.flush();
    update(&mut tree, &doc, root, [150., 140.]);
    near(tree.bounds(content).unwrap().width, 50.);
    near(tree.bounds(child(&doc, aside, 0)).unwrap().width, 142.);
    tree.set_scrollbar_metrics(8., true);
    update(&mut tree, &doc, root, [150., 140.]);
    near(tree.bounds(child(&doc, aside, 0)).unwrap().width, 150.);
}

#[test]
fn preserved_lines_emergency_wrap_spacing_and_relative_fonts_share_measurement() {
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><div id="pre">"  a\n  b"</div><div id="one">"a b"</div>
        <div id="long">"unbreakablefilename"</div><div id="plain">"unbreakablefilename"</div><div id="spaced">"a b"</div></main>});
    let sheet=css!("main {font:normal 400 16px / 1.5 sans-serif}  #pre{white-space:pre} #one{white-space:nowrap}
        #long,#plain{width:40px} #long{overflow-wrap:anywhere} #spaced{letter-spacing:2px;word-spacing:4px;font-weight:bolder}");
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [300., 240.]);
    let b = |n| tree.bounds(doc.find_id(root, n).unwrap()).unwrap();
    let weight = tree
        .style(doc.find_id(root, "spaced").unwrap())
        .unwrap()
        .get(&Property::FontWeight)
        .and_then(|v| v.number());
    assert_eq!(weight, Some(700.));
    near(b("pre").height, 48.);
    near(b("one").height, 24.);
    assert!(b("long").height > b("plain").height);
    assert!(
        tree.bounds(child(&doc, doc.find_id(root, "spaced").unwrap(), 0))
            .unwrap()
            .width
            > tree
                .bounds(child(&doc, doc.find_id(root, "one").unwrap(), 0))
                .unwrap()
                .width
                + 6.
    );
}

#[test]
fn logical_properties_follow_cascade_and_responsive_math_uses_the_layout_basis() {
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section id="box"/><aside id="rtl"/><article><b id="badge">"B"</b><i id="label">"label"</i></article><footer><b id="last"/><i id="first"/></footer></main>});
    let sheet=css!("main{width:200px} section,aside{block-size:10px;inline-size:clamp(30px,calc(50% - 5px + 1px),120px);margin-inline-start:20px;margin-left:3px}
        aside{direction:rtl;margin-inline-end:7px} article b, article i{display:inline-flex} footer{display:flex;flex-flow:row wrap;align-content:normal;gap:normal} footer b,footer i{width:12px;height:8px} footer i{order:-1}");
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [240., 160.]);
    let b = |s| tree.bounds(doc.find_id(root, s).unwrap()).unwrap();
    near(b("box").width, 96.);
    near(b("box").x, 3.);
    near(b("rtl").x, 7.);
    assert!(b("label").x >= b("badge").x + b("badge").width - 0.01);
    near(b("label").y, b("badge").y);
    assert!(b("first").x < b("last").x);
}

#[test]
fn p1_grammars_reject_invalid_declarations_and_expand_per_longhand() {
    use silvan_schema::css::{Property as P, inline_style};
    for css in [
        "border-width:thin medium thick 0",
        "border-style:dashed dotted none solid",
        "border-radius:80% 1em / 3px 50%",
        "outline:medium dotted currentColor",
        "font:italic bolder large/1.2 monospace, serif",
        "text-decoration:underline line-through wavy currentColor 10%",
        "width:max-content",
        "width:calc(-1px)",
        "aspect-ratio:16 / 0",
        "grid-template-columns:min-content max-content 1fr",
        "gap:normal",
        "aspect-ratio:auto 16 / 9",
        "padding-inline:calc(1em + 3%) max(1px,2vw)",
        "transform-origin:right bottom",
        "object-position:bottom 2em right 10%",
        "transform:matrix(1,0,0,1,2,3) skew(10deg, -3deg)",
    ] {
        let ds = inline_style(css).unwrap_or_else(|e| panic!("{css}: {e}"));
        assert!(ds[0].property.expand(&ds[0].value).is_some());
    }
    for css in [
        "outline-offset:5%",
        "border-radius:-1px",
        "border-width:1px 2px 3px 4px 5px",
        "border-left:solid dashed",
        "visibility:collapse",
        "pointer-events:painted",
        "cursor:url(foo)",
        "font:italic 12px",
        "text-decoration:underline underline",
        "width:clamp(2px,50%)",
        "height:calc(1s + 2px)",
        "margin:calc(1px+2px)",
        "flex-flow:row row",
        "order:1.5",
        "object-fit:fit",
        "object-position:right left",
        "transform:matrix(1,2)",
        "transform-origin:0 0 1em",
    ] {
        assert!(inline_style(css).is_err(), "{css}");
    }
    let d = inline_style("border-left:dashed 2px red")
        .unwrap()
        .remove(0);
    let props: Vec<_> = d
        .property
        .expand(&d.value)
        .unwrap()
        .into_iter()
        .map(|(p, _)| p)
        .collect();
    assert_eq!(
        props,
        [P::BorderLeftWidth, P::BorderLeftStyle, P::BorderLeftColor]
    );
}
#[test]
fn ratio_grid_intrinsics_and_math_in_padding_resolve_on_resize() {
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><div id="ratio"/><section><b id="a">"Word"</b><b id="b"/></section><footer id="pad"><i id="child"/></footer></main>});
    let sheet=css!("main{width:100%} #ratio{width:min(50%,100px);aspect-ratio:2 / 1} section{display:grid;width:150px;grid-template-columns:min-content 1fr}
        footer{width:100%;box-sizing:border-box;padding-inline-start:calc(10% + 2px)} i{display:block;width:max(calc(50% - 2px),1px);height:2px}");
    let mut t = layout(&[], &[sheet]);
    for w in [160., 240.] {
        update(&mut t, &doc, root, [w, 140.]);
        let b = |n| t.bounds(doc.find_id(root, n).unwrap()).unwrap();
        near(b("ratio").height, (w * 0.5f32).min(100.) * 0.5);
        assert!(b("a").width > 10. && b("a").width < 75.);
        near(b("b").x, b("a").width);
        let left = w * 0.1 + 2.;
        near(b("child").x, left);
        near(b("child").width, (w - left) * 0.5 - 2.);
    }
}

#[test]
fn flex_auto_minimum_respects_emergency_wrap_and_zero_minimum() {
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>
    <section><p id="auto">"averylongfilename.ext"</p><b/></section>
    <section><p id="zero">"averylongfilename.ext"</p><b/></section>
    <section><p id="any">"averylongfilename.ext"</p><b/></section></main>});
    let sheet = css!("section{display:flex;width:85px} b{flex:0 0 25px} p{flex:1 1 auto;overflow-wrap:break-word}
        #zero{min-width:0} #any{overflow-wrap:anywhere}");
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [280., 240.]);
    let b = |n| t.bounds(doc.find_id(root, n).unwrap()).unwrap();
    assert!(b("auto").width > 85.);
    for name in ["zero", "any"] {
        near(b(name).width, 60.);
        assert!(b(name).height > b("auto").height);
    }
}

#[test]
fn preserved_tabs_terminal_breaks_and_inherited_line_height() {
    let mut doc = Document::new();
    let root = doc.mount(html!{<main><section><p id="pre">"a\tb\n"</p><p id="wrap">"a\tb"</p><p id="collapse">" a   b  \n "</p><p id="plain">"a b"</p></section>
        <aside><p id="multiple">"a"</p></aside></main>});
    let sheet=css!("section{font-size:16px;line-height:150%} aside{font-size:16px;line-height:1.5}
        p{font-size:20px} #pre{white-space:pre} #wrap{white-space:pre-wrap} #collapse{white-space:pre-line}");
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [280., 220.]);
    let id = |name| doc.find_id(root, name).unwrap();
    let bounds = |name| tree.bounds(id(name)).unwrap();
    let text = |name| tree.bounds(child(&doc, id(name), 0)).unwrap().width;
    near(bounds("multiple").height, 30.);
    for n in ["pre", "wrap", "collapse", "plain"] {
        near(bounds(n).height, 24.);
    }
    near(text("pre"), text("wrap"));
    near(text("plain"), text("collapse"));
    assert!(text("pre") > text("plain"));
}

#[test]
fn transformed_containing_block_changes_only_relayout_on_entry_and_exit() {
    let class = signal("plain");
    let read = class.clone();
    let mut doc = Document::new();
    let root =
        doc.mount(html! {<main><section class={move ||read.get()}><i id="abs"/></section></main>});
    let css=css!("main{position:relative} section{margin-left:40px;width:40px;height:30px;transform-origin:0 0}
        i{position:absolute;left:3px;top:6px;width:12px;height:4px} .identity{transform:matrix(1,0,0,1,0,0)}
        .shear{transform:matrix(1,0,0,1,2,0) skewX(45deg)}");
    let mut t = layout(&[], &[css]);
    let abs = doc.find_id(root, "abs").unwrap();
    for (name, x, width, dirty) in [
        ("plain", 3., 12., true),
        ("identity", 43., 12., true),
        ("shear", 51., 16., false),
        ("plain", 3., 12., true),
    ] {
        class.set(name);
        doc.flush();
        assert_eq!(update(&mut t, &doc, root, [140., 80.]), dirty, "{name}");
        let r = t.bounds(abs).unwrap();
        near(r.x, x);
        near(r.width, width);
    }
}

#[test]
fn grid_auto_repeat_follows_panel_width_and_collapses_only_empty_fit_tracks() {
    let sheet = silvan::css_file!("fixtures/grid_auto_repeat.css");
    let viewport = [640., 160.];
    for (class, rtl, fill) in [
        ("", false, false),
        ("fill", false, true),
        ("rtl", true, false),
        ("fill rtl", true, true),
    ] {
        let sidebar = signal("");
        let side = sidebar.clone();
        let third = signal(true);
        let shown = third.clone();
        let mut doc = Document::new();
        let root = doc.mount(
            html! {<main><aside class={side.get()}/><section class={class}>
                <button id="a"/><button id="b"/>if shown.get() {html!{<button id="c"/>}}
            </section></main>},
        );
        let grid = child(&doc, root, 1);
        let [a, b, c] = ["a", "b", "c"].map(|s| doc.find_id(root, s).unwrap());
        let mut t = layout(&[], &[sheet]);
        for (side, show, width, column) in [
            ("", true, 499., 244.5),
            ("narrow", true, 500., 160.),
            ("narrow", false, 500., if fill { 160. } else { 245. }),
            ("", false, 499., 244.5),
            ("narrow", true, 500., 160.),
        ] {
            sidebar.set(side);
            third.set(show);
            doc.flush();
            update(&mut t, &doc, root, viewport);
            let panel = t.bounds(grid).unwrap();
            near(panel.width, width);
            let cards = [Some(a), Some(b), doc.find_id(root, "c")];
            assert_eq!(cards[2].is_some(), show);
            if !show {
                assert!(t.bounds(c).is_none());
            }
            for (i, card) in cards.into_iter().flatten().enumerate() {
                let rect = t.bounds(card).unwrap();
                let wrapped = i == 2 && width < 500.;
                let start = if wrapped {
                    0.
                } else {
                    i as f32 * (column + 10.)
                };
                near(rect.width, column);
                near(
                    rect.x - panel.x,
                    if rtl { width - column - start } else { start },
                );
                near(rect.y - panel.y, if wrapped { 42. } else { 0. });
                assert_eq!(t.hit_test([rect.x + 2., rect.y + 2.]), Some(card));
            }
            assert!(!update(&mut t, &doc, root, viewport));
        }
    }
}

#[test]
fn grid_auto_repeat_is_bounded_and_uses_the_content_box() {
    let sheet = css!("section {display:grid}
        #wide {width:4096px;grid-template-columns:repeat(auto-fill,minmax(1px,1fr))}
        #gaps {width:3071px;gap:1px;grid-template-columns:repeat(auto-fill,minmax(.25px,1fr))}
        #fit {width:4096px;grid-template-columns:repeat(auto-fit,minmax(1px,1fr))}
        #limit {width:4096px;gap:0.125px;grid-template-columns:repeat(auto-fit,minmax(1px,1fr))}
        #limit > div {grid-row:1;grid-column:1024}
        #limit > .end {grid-column:-2 / -1}
        #box {width:524px;box-sizing:border-box;padding:10px;border:2px solid red;gap:2%;font-size:16px;
            --card:10em;grid-template-columns:repeat(auto-fill,minmax(var(--card),2fr))}
        #narrow {width:120px;grid-template-columns:repeat(auto-fit,minmax(160px,1fr))}
        #intrinsic {width:max-content;grid-template-columns:repeat(auto-fill,minmax(160px,1fr))}
        #last {grid-column:-2 / -1}");
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>
        <section id="wide"><div id="last"/></section>
        <section id="gaps"><div/></section>
        <section id="fit"><div/><div/></section>
        <section id="limit"><div/><div class="end"/></section>
        <section id="box"><div/><div/></section>
        <section id="narrow"><div/></section>
        <section id="intrinsic"><div/></section>
    </main>});
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [5000., 260.]);
    let rect = |name, index| {
        tree.bounds(child(&doc, doc.find_id(root, name).unwrap(), index))
            .unwrap()
    };
    near(rect("wide", 0).width, 4.);
    near(rect("wide", 0).x, 4092.);
    near(rect("gaps", 0).width, 2.);
    near(rect("fit", 0).width, 2048.);
    // After clamping, column 1024 and the last column are the same track.
    near(rect("limit", 0).width, 4096.);
    assert_eq!(rect("limit", 0), rect("limit", 1));
    near(rect("box", 0).width, 160.);
    near(rect("box", 1).x, 182.);
    near(rect("narrow", 0).width, 160.);
    near(rect("intrinsic", 0).width, 160.);
    near(
        tree.bounds(doc.find_id(root, "intrinsic").unwrap())
            .unwrap()
            .width,
        160.,
    );
}

#[test]
fn capped_auto_fit_preserves_the_fractional_track_minimum() {
    let sheet = css!("section{display:grid; width:4096px; grid-template-columns:repeat(auto-fit,minmax(1px,0.0001fr))}
        .one{grid-template-columns:minmax(1px,0.0001fr)}
        .gap{gap:2px}
        .calculated{gap:calc(1px + 0.0244140625%)}
        .rtl{direction:rtl}
        .end{grid-column:-2 / -1}
        .last{grid-column:1024}
        div{grid-row:1}");
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>
        <section class="one"><div/></section>
        <section><div/></section>
        <section class="gap"><div/><div class="end"/><div class="last"/></section>
        <section class="rtl gap"><div/><div class="end"/><div class="last"/></section>
        <section class="calculated"><div/><div class="end"/><div class="last"/></section>
    </main>});
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [4096., 160.]);
    let rect = |row, i| tree.bounds(child(&doc, child(&doc, root, row), i)).unwrap();
    near(rect(0, 0).width, 1.);
    near(rect(1, 0).width, rect(0, 0).width);
    for row in [2, 3, 4] {
        near(rect(row, 0).width, 1.);
        near(rect(row, 1).width, 1.);
        assert_eq!(rect(row, 1), rect(row, 2));
        near(
            rect(row, 1).x - rect(row, 0).x,
            if row == 3 { -3. } else { 3. },
        );
    }
}

#[test]
fn grid_auto_repeat_rejects_unsupported_forms_and_invalid_substitution() {
    use silvan_schema::css::inline_style;
    for bad in [
        "grid-template-rows:repeat(auto-fill,minmax(10px,1fr))",
        "grid-auto-columns:repeat(auto-fit,minmax(10px,1fr))",
        "grid-template-columns:repeat(auto-fit,1fr)",
        "grid-template-columns:repeat(auto-fit,10px)",
        "grid-template-columns:repeat(auto-fit,minmax(auto,1fr))",
        "grid-template-columns:repeat(auto-fill,minmax(20%,1fr))",
        "grid-template-columns:repeat(auto-fill,minmax(0px,1fr))",
        "grid-template-columns:repeat(auto-fit,minmax(-1px,1fr))",
        "grid-template-columns:repeat(auto-fit,minmax(10px,10px))",
        "grid-template-columns:repeat(auto-fit,minmax(10px,0fr))",
        "grid-template-columns:repeat(auto-fit,minmax(10px,-2fr))",
        "grid-template-columns:repeat(auto-fill,minmax(10px,1fr) 1px)",
        "grid-template-columns:1px repeat(auto-fit,minmax(10px,1fr))",
        "grid-template-columns:repeat(auto-fit,minmax(10px,1fr)) repeat(auto-fill,minmax(10px,1fr))",
        "grid-template-columns:repeat(2,repeat(auto-fill,minmax(10px,1fr)))",
        "grid-template-columns:repeat(1025,1px)",
    ] {
        let error = inline_style(bad).unwrap_err();
        assert!(error.starts_with("1:"), "{bad}: {error}");
        #[cfg(feature = "runtime-css")]
        assert!(
            silvan::compile_css(&format!("main{{\n{bad}}}"))
                .unwrap_err()
                .line
                == 2,
            "{bad}"
        );
    }
    let sheet = css!(
        "main{--min:0px;grid-template-columns:20px;grid-template-columns:repeat(auto-fill,minmax(var(--min),1fr))}"
    );
    let mut doc = Document::new();
    let root = doc.mount(html! {<main/>});
    let mut tree = layout(&[], &[sheet]);
    update(&mut tree, &doc, root, [200., 100.]);
    assert!(
        tree.style(root)
            .unwrap()
            .get(&Property::GridTemplateColumns)
            .is_none()
    );
}

#[cfg(feature = "runtime-css")]
#[test]
fn grid_auto_repeat_macro_file_and_runtime_are_equivalent() {
    let runtime = silvan::compile_css(include_str!("fixtures/grid_auto_repeat.css")).unwrap();
    let file = silvan::css_file!("fixtures/grid_auto_repeat.css");
    let inline = css!("main{display:flex;width:600px}aside{width:101px;flex-shrink:0}aside.narrow{width:100px}
        section{display:grid;flex:1 1 0px;min-width:0;gap:10px;grid-auto-rows:32px;grid-template-columns:repeat(auto-fit,minmax(160px,1fr))}
        section.fill{grid-template-columns:repeat(auto-fill,minmax(160px,1fr))}section.rtl{direction:rtl}");
    assert_eq!(runtime.rules, file.rules);
    assert_eq!(runtime.rules, inline.rules);
}

#[test]
fn grid_lines_repeats_minmax_and_self_alignment_use_explicit_tracks() {
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><div id="area"/><div id="end"/></main>});
    let sheet=css!("main{display:grid;width:140px;grid-template-columns:20px repeat(2,minmax(25px,1fr));grid-template-rows:repeat(2,20px);justify-items:center}
        #area{grid-column:2 / span 2;grid-row:1/3;justify-self:stretch} #end{grid-column:-4;grid-row:2;width:10px}");
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [160., 100.]);
    let b = |id| t.bounds(doc.find_id(root, id).unwrap()).unwrap();
    near(b("area").x, 20.);
    near(b("area").width, 120.);
    near(b("area").height, 40.);
    near(b("end").x, 5.);
    near(b("end").y, 20.);
    for css in [
        "grid-row:0",
        "grid-column:span",
        "grid-row:1025",
        "grid-column:span -2",
        "grid-column:1 / 2 / 3",
        "grid-template-columns:minmax(1fr,5px)",
        "grid-template-rows:repeat(0,1fr)",
    ] {
        assert!(silvan_schema::css::inline_style(css).is_err(), "{css}");
    }
}

#[test]
fn sticky_header_clamps_and_fixed_overlays_choose_viewport_or_transform() {
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section id="scroll"><article><header id="pin"/></article><aside/><b id="overlay"/></section><footer><i id="local"/></footer></main>});
    let sheet = css!(
        "section{width:70px;height:45px;overflow:auto;position:relative} article{height:75px}
        header{height:12px;position:sticky;top:calc(1px + 1px);z-index:2} aside{height:90px}
        b,i{display:block;position:fixed;right:3px;top:4px;width:10px;height:8px}
        footer{width:54px;height:25px;transform:translateX(10px)}"
    );
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [150., 110.]);
    let id = |s| doc.find_id(root, s).unwrap();
    near(t.bounds(id("overlay")).unwrap().x, 137.);
    near(t.bounds(id("local")).unwrap().x, 51.);
    assert!(t.scroll_to(id("scroll"), [0., 31.]));
    near(t.bounds(id("pin")).unwrap().y, 2.);
    assert_eq!(t.hit_test([5., 5.]), Some(id("pin")));
    assert_eq!(t.hit_test([140., 6.]), Some(id("overlay")));
    assert!(t.scroll_to(id("scroll"), [0., 70.]));
    near(t.bounds(id("pin")).unwrap().y, -7.);
    near(t.bounds(id("overlay")).unwrap().y, 4.);
}

#[test]
fn p2_transition_and_layer_grammar_rejects_invalid_components_as_a_whole() {
    for bad in [
        "transition:opacity -1s",
        "transition:none, color 1s",
        "transition:opacity 20ms ease ease-out",
        "transition-duration:1s,-2ms",
        "transition-timing-function:cubic-bezier(1.1,0,0,1)",
        "transition-property:top",
        "caret-color:12px",
        "user-select:contain",
        "background:red, url(tile)",
        "text-shadow: inset 0 2px red",
        "box-shadow:0 2px red, 1px blue",
        "text-shadow:red 0 0 -1px",
    ] {
        assert!(
            silvan_schema::css::inline_style(bad).is_err(),
            "accepted {bad}"
        );
    }
    for css in [
        "transition:linear 100ms opacity -25ms,step-end 0s color 50ms",
        "transition-timing-function:ease-in,ease-out,ease-in-out,cubic-bezier(0,-2,1,3)",
        "transition-property:all,transform",
        "background-image:linear-gradient(to top right,red -2em,blue 120%),none",
        "box-shadow:red 1em 0 2px -1px inset,0 0 blue",
        "user-select:auto;caret-color:currentColor",
    ] {
        assert!(silvan_schema::css::inline_style(css).is_ok(), "{css}");
    }
}

#[test]
fn reduced_motion_media_matches_its_boolean_and_value_forms() {
    let mut doc = Document::new();
    let root = doc.mount(html! {<main/>});
    let sheet = css!(
        "@media (prefers-reduced-motion: no-preference) {main{width:50px}}
        @media (prefers-reduced-motion: reduce) {main{width:70px}}
        @media (prefers-reduced-motion) and (min-width:100px) {main{height:25px}}"
    );
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [200., 80.]);
    near(t.bounds(root).unwrap().width, 50.);
    assert!(t.set_reduced_motion(true));
    update(&mut t, &doc, root, [200., 80.]);
    near(t.bounds(root).unwrap().width, 70.);
    near(t.bounds(root).unwrap().height, 25.);
}

#[cfg(any(feature = "canvas", feature = "animations"))]
#[test]
fn transition_list_matching_delays_reversal_and_reduced_motion_use_the_update_clock() {
    let state = signal(false);
    let read = state.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<main class={move ||if read.get(){"on"}else{""}}/>});
    let sheet=css!("main{width:10px;height:10px;transform:translateX(0px);background-color:black;
        transition-property:all,transform;transition-duration:100ms;transition-delay:30ms,-25ms;
        transition-timing-function:cubic-bezier(0,0,1,1)} main.on{background-color:white;transform:translateX(100px)}
        @media (prefers-reduced-motion:reduce){main{transition:none}}");
    let mut t = layout(&[], &[sheet]);
    let ms = std::time::Duration::from_millis;
    let refresh = |t: &mut LayoutTree<'_>, doc: &Document, time| {
        t.update_at(doc, root, [200., 50.], Interaction::default(), ms(time))
            .unwrap()
    };
    refresh(&mut t, &doc, 0);
    state.set(true);
    doc.flush();
    refresh(&mut t, &doc, 10);
    near(t.bounds(root).unwrap().x, 25.);
    fn fill(commands: &[silvan::PaintCommand]) -> Option<u8> {
        commands.iter().find_map(|cmd| match cmd {
            silvan::PaintCommand::Group(_, children) => fill(children),
            silvan::PaintCommand::FillRect(_, c) => Some(c.0[0]),
            _ => None,
        })
    }
    let color = |t: &LayoutTree<'_>| {
        fill(
            &t.display_list(Color([0; 4]), TextRenderMode::Raster)
                .commands,
        )
        .unwrap()
    };
    assert_eq!(color(&t), 0);
    assert!(t.animations_active());
    t.advance_animations_at(ms(60));
    near(t.bounds(root).unwrap().x, 75.);
    assert!(color(&t).abs_diff(51) <= 1);
    state.set(false);
    doc.flush();
    refresh(&mut t, &doc, 60);
    near(t.bounds(root).unwrap().x, 56.25);
    t.advance_animations_at(ms(117));
    near(t.bounds(root).unwrap().x, 0.);
    t.set_reduced_motion(true);
    state.set(true);
    doc.flush();
    refresh(&mut t, &doc, 120);
    near(t.bounds(root).unwrap().x, 100.);
    assert!(!t.animations_active());
    assert!(!t.advance_animations_at(ms(121)));
}

#[cfg(feature = "runtime-css")]
#[test]
fn p2_file_literal_and_runtime_compilers_emit_identical_values() {
    let runtime = silvan::compile_css(include_str!("fixtures/css_p2.css")).unwrap();
    let file = silvan::css_file!("fixtures/css_p2.css");
    let inline = css!(
        "@media (prefers-reduced-motion: no-preference) { section { grid-column: -2 / span 2; grid-template-rows: repeat(2, minmax(1em, 1fr)); background: linear-gradient(to top right, red -5px, currentColor 120%), url(Tile) center / contain no-repeat blue; box-shadow: inset navy 1em 0 1px, 0 1px 2px -1px; text-shadow: red 0 2px; transition: cubic-bezier(.2,0,.8,1) 100ms opacity -15ms, color 50ms step-end; } }"
    );
    for sheet in [file, inline] {
        let a = &sheet.rules[0];
        let b = &runtime.rules[0];
        assert_eq!(a.media, b.media);
        assert_eq!(a.declarations.len(), b.declarations.len());
        for (a, b) in a.declarations.iter().zip(&b.declarations) {
            assert_eq!(a.property, b.property);
            assert_eq!(a.value, b.value);
        }
    }
}

#[cfg(any(feature = "canvas", feature = "animations"))]
#[test]
fn easing_keywords_custom_curves_and_delayed_steps_sample_expected_positions() {
    let mut doc = Document::new();
    let on = signal(false);
    let read = on.clone();
    let root=doc.mount(html!{<main class={move ||if read.get(){"on"}else{""}}>
        <i id="fast"/><i id="slow"/><i id="smooth"/><i id="curve"/><i id="jump"/><i id="wait"/><i id="instant"/>
    </main>});
    let sheet=css!("i{display:block;width:5px;height:5px;transition:transform 100ms} .on i{transform:translateX(100px)}
        #fast{transition-timing-function:ease-out} #slow{transition-timing-function:ease-in}
        #smooth{transition-timing-function:ease-in-out} #curve{transition-timing-function:cubic-bezier(0,0,1,2)}
        #jump{transition:transform step-start 80ms 20ms} #wait{transition:transform 100ms step-end}
        #instant{transition:transform 0s linear 20ms}");
    let mut tree = layout(&[], &[sheet]);
    let ms = std::time::Duration::from_millis;
    tree.update_at(&doc, root, [180., 90.], Interaction::default(), ms(0))
        .unwrap();
    on.set(true);
    doc.flush();
    tree.update_at(&doc, root, [180., 90.], Interaction::default(), ms(10))
        .unwrap();
    let x = |tree: &LayoutTree<'_>, name| tree.bounds(doc.find_id(root, name).unwrap()).unwrap().x;
    for name in ["jump", "instant"] {
        near(x(&tree, name), 0.);
    }
    tree.advance_animations_at(ms(30));
    for name in ["jump", "instant"] {
        near(x(&tree, name), 100.);
    }
    tree.advance_animations_at(ms(60));
    for (name, want) in [
        ("fast", 68.46),
        ("slow", 31.54),
        ("smooth", 50.),
        ("curve", 87.5),
        ("wait", 0.),
    ] {
        near(x(&tree, name), want);
    }
    tree.advance_animations_at(ms(110));
    near(x(&tree, "wait"), 100.);
    assert!(!tree.advance_animations_at(ms(111)));
}

#[cfg(any(feature = "canvas", feature = "animations"))]
#[test]
fn interrupted_transition_to_a_third_target_gets_its_full_duration() {
    let state = signal("a");
    let read = state.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<div class={move ||read.get()}/>});
    let sheet=css!("div{width:10px;height:10px;transition:transform 100ms linear}
        .a{transform:translateX(0px)} .b{transform:translateX(80px)} .c{transform:translateX(40px)}");
    let mut tree = layout(&[], &[sheet]);
    let ms = std::time::Duration::from_millis;
    for (time, class, expected) in [(0, "a", 0.), (10, "b", 0.), (35, "c", 20.)] {
        state.set(class);
        doc.flush();
        tree.update_at(&doc, root, [140., 60.], Interaction::default(), ms(time))
            .unwrap();
        near(tree.bounds(root).unwrap().x, expected);
    }
    tree.advance_animations_at(ms(85));
    near(tree.bounds(root).unwrap().x, 30.);
    tree.advance_animations_at(ms(135));
    near(tree.bounds(root).unwrap().x, 40.);
    assert!(!tree.advance_animations_at(ms(136)));
}

#[test]
fn fixed_descendant_moves_between_hosts_and_leaves_no_geometry_under_display_none() {
    let state = signal("plain");
    let read = state.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section class={move ||read.get()}><div><b id="pinned">"hi"</b></div></section></main>});
    let fixed = doc.find_id(root, "pinned").unwrap();
    let sheet = css!(
        "section{width:60px;height:30px;overflow:hidden;margin-left:30px;text-decoration:underline}
        .local{transform:translateX(5px)} .hidden{display:none}
        b{position:fixed;right:2px;top:2px;width:10px;height:10px}"
    );
    let mut tree = layout(&[], &[sheet]);
    for (class, x) in [
        ("plain", Some(188.)),
        ("local", Some(83.)),
        ("hidden", None),
        ("plain", Some(188.)),
    ] {
        state.set(class);
        doc.flush();
        update(&mut tree, &doc, root, [200., 100.]);
        if let Some(x) = x {
            near(tree.bounds(fixed).unwrap().x, x);
            let hits = tree.hit_test([x + 1., 3.]).unwrap();
            assert!(doc.subtree(fixed).contains(&hits));
        } else {
            assert!(tree.bounds(fixed).is_none());
        }
    }
}

#[test]
fn transformed_overflow_respects_nested_clips_fixed_hosts_and_original_bounds() {
    let sheet = css!(
        "main{width:100px;height:50px;overflow:auto}
        div{width:40px;height:20px} #target{transform:translateX(120px)}
        #nested{transform:translateX(60px)} #nested div{transform:translateX(60px)}
        #fixed{position:fixed;left:0;top:0;transform:translateX(200px)}
        #clipped{overflow:clip} #clipped div{transform:translateX(300px)}
        #scaled{width:160px;transform:scale(.2)}
        #host{transform:translateX(30px)} #host div{position:fixed;left:90px;top:0}"
    );
    for body in [
        html! {<main><div id="target"/><div id="fixed"/></main>},
        html! {<main><div id="nested"><div/></div><div id="clipped"><div/></div></main>},
        html! {<main><div id="scaled"/></main>},
        html! {<main><div id="host"><div/></div></main>},
    ] {
        let mut doc = Document::new();
        let root = doc.mount(body);
        let mut t = layout(&[], &[sheet]);
        update(&mut t, &doc, root, [240., 120.]);
        near(t.scroll_limit(root).unwrap()[0], 60.);
        t.scroll_to(root, [100., 0.]);
        update(&mut t, &doc, root, [240., 120.]);
        near(t.scroll_offset(root).unwrap()[0], 60.);
        if let Some(target) = doc.find_id(root, "target") {
            assert_eq!(t.hit_test([75., 10.]), Some(target));
            near(t.visible_bounds(target).unwrap().width, 40.);
        }
    }
}

#[cfg(any(feature = "canvas", feature = "animations"))]
#[test]
fn transform_animation_updates_scroll_range_and_clamps_on_return() {
    use std::time::Duration;
    let mut doc = Document::new();
    let state = signal(false);
    let read = state.clone();
    let root = doc.mount(html! {<main><div class={move||if read.get(){"moved"}else{""}}/></main>});
    let sheet = css!(
        "main{width:100px;height:50px;overflow:auto}
        div{width:40px;height:20px;transform:translateX(0);transition:transform 1s linear}
        div.moved{transform:translateX(120px)}"
    );
    let mut t = layout(&[], &[sheet]);
    let ms = Duration::from_millis;
    for (time, moved) in [(0, false), (10, true)] {
        state.set(moved);
        doc.flush();
        let dirty = t
            .update_at(&doc, root, [240., 120.], Interaction::default(), ms(time))
            .unwrap();
        assert_eq!(dirty, !moved);
    }
    t.advance_animations_at(ms(760));
    near(t.scroll_limit(root).unwrap()[0], 30.);
    t.advance_animations_at(ms(1010));
    near(t.scroll_limit(root).unwrap()[0], 60.);
    t.scroll_to(root, [60., 0.]);
    state.set(false);
    doc.flush();
    t.update_at(&doc, root, [240., 120.], Interaction::default(), ms(1100))
        .unwrap();
    t.advance_animations_at(ms(2100));
    assert_eq!(t.scroll_offset(root), Some([0., 0.]));
}

#[test]
fn scroll_clearance_shorthands_validate_and_cascade_without_affecting_layout() {
    use silvan_schema::css::inline_style;
    for bad in [
        "scroll-margin:2%",
        "scroll-margin-inline:auto",
        "scroll-padding:-1px",
        "scroll-padding-top:1fr",
        "scroll-padding-block:1px 2px 3px",
        "scroll-margin:1px 2px 3px 4px 5px",
    ] {
        assert!(inline_style(bad).is_err(), "{bad}");
    }
    let sheet=css!("main{width:100px;height:50px;direction:rtl;overflow:auto;
        scroll-padding:10% auto 20% 0;scroll-padding-inline-start:12px;
        scroll-margin:1px -2px;scroll-margin-block:3px 4px;scroll-margin-left:8px;scroll-margin-inline-end:-2px}");
    let mut doc = Document::new();
    let root = doc.mount(html! {<main/>});
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [200., 100.]);
    let style = t.style(root).unwrap();
    for (p, value) in [
        (Property::ScrollPaddingRight, 12.),
        (Property::ScrollPaddingBottom, 10.),
        (Property::ScrollMarginLeft, -2.),
        (Property::ScrollMarginTop, 3.),
        (Property::ScrollMarginBottom, 4.),
    ] {
        near(style.get(&p).unwrap().resolve_length(50.), value);
    }
    near(t.bounds(root).unwrap().width, 100.);
    assert_eq!(t.scroll_limit(root), Some([0.; 2]));
}

#[cfg(any(feature = "animations", feature = "canvas"))]
#[test]
fn display_none_cancels_delayed_and_active_subtrees_without_restarting_on_show() {
    use std::time::Duration;
    let ms = Duration::from_millis;
    let sheet=css!("section,aside{width:10px;height:10px;transition:transform 1s linear}
        .move section,.both section,.both aside,.hide section,.invisible section,.self section{transform:translateX(80px)}
        .hide div,.self section,.both div{display:none}
        .invisible div{visibility:hidden}
        .delay section{transition-delay:1s;transform:translateX(80px)}");
    for (from, to, active) in [
        ("", "self", false),
        ("move", "hide", false),
        ("delay", "hide", false),
        ("move", "both", true),
        ("move", "invisible", true),
    ] {
        let mut doc = Document::new();
        let class = signal("");
        let read = class.clone();
        let root=doc.mount(html!{<main class={move||read.get()}><div><section id="item"/></div><aside id="sibling"/></main>});
        let item = doc.find_id(root, "item").unwrap();
        let mut t = layout(&[], &[sheet]);
        for (time, value) in [(0, ""), (10, from), (210, to)] {
            class.set(value);
            doc.flush();
            t.update_at(&doc, root, [120., 100.], Interaction::default(), ms(time))
                .unwrap();
        }
        assert_eq!(t.advance_animations_at(ms(500)), active, "{from} to {to}");
        if to == "both" {
            near(
                t.bounds(doc.find_id(root, "sibling").unwrap()).unwrap().x,
                23.2,
            );
        } else if to == "invisible" {
            near(t.bounds(item).unwrap().x, 39.2);
        } else {
            assert!(t.bounds(item).is_none());
            class.set("");
            doc.flush();
            t.update_at(&doc, root, [120., 100.], Interaction::default(), ms(510))
                .unwrap();
            near(t.bounds(item).unwrap().x, 0.);
            assert!(!t.advance_animations_at(ms(520)));
        }
    }
}

#[test]
fn inline_labels_keep_local_wrapping_edges_relative_offsets_and_atomic_transforms() {
    let sheet = css!(
        "p{width:65px;line-height:20px}span{display:inline}
        #nowrap{white-space:nowrap} #outer{white-space:nowrap} #normal{white-space:normal}
        section{width:240px;line-height:20px}
        #badge{padding:2px 12px;margin:0 5px;border:2px solid red;background:blue}
        #relative{position:relative;left:10px;top:2px;transform:translateX(50px)}
        #plain{transform:translateX(50px)}
        #atom,#flex{width:20px;height:10px;transform:translateX(12px)}
        #atom{display:inline-block} #flex{display:inline-flex}
        #tight{line-height:0} #mixed span{font-size:30px;line-height:40px}"
    );
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>
        <p><span id="nowrap">"alpha beta"</span></p>
        <p id="outer"><span id="normal">"alpha beta"</span></p>
        <section><span id="base">"alpha beta"</span><span id="baseafter">"!"</span></section>
        <section><span id="badge">"alpha beta"</span><span id="after">"!"</span></section>
        <section><span id="relative">"abc"</span><span id="tail">"!"</span></section>
        <section><span id="plain">"abc"</span></section>
        <section><span id="atom"/></section><section><span id="flex"/></section>
        <p id="tight">"abc"</p><p id="mixed">"a"<span>"b"</span></p>
    </main>});
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [300., 360.]);
    let id = |name| doc.find_id(root, name).unwrap();
    let r = |name| t.bounds(id(name)).unwrap();
    near(r("nowrap").height, 20.);
    near(r("normal").height, 40.);
    near(r("badge").x, 5.);
    near(r("badge").width, r("base").width + 28.);
    near(r("after").x, r("baseafter").x + 38.);
    near(r("after").y, r("baseafter").y + 20.);
    assert_eq!(t.hit_test([7., r("badge").y + 10.]), Some(id("badge")));
    near(r("plain").x, 0.);
    near(r("relative").x, 10.);
    near(r("relative").y, r("tail").y + 2.);
    near(r("tail").x, r("plain").width);
    near(r("atom").x, 12.);
    near(r("flex").x, 12.);
    near(r("tight").height, 0.);
    near(r("mixed").height, 40.);
    let scene = t.display_list(Color([0; 4]), TextRenderMode::Raster);
    let painted: Vec<_> = scene
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            silvan::PaintCommand::FillRect(rect, Color([0, 0, 255, 255])) => Some(*rect),
            _ => None,
        })
        .collect();
    assert_eq!(painted, [r("badge")]);
}

#[test]
fn inline_edges_change_breaks_and_follow_rtl_text_on_resize() {
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><p><span id="chip">"word"</span>" end"</p><section><span id="rtl">"שלום"</span></section></main>});
    let sheet = css!(
        "p,section{line-height:20px} #chip{padding-inline:10%} section{direction:rtl}
        #rtl{padding-inline-start:8px;margin-inline-start:6px}"
    );
    let mut t = layout(&[], &[sheet]);
    let chip = doc.find_id(root, "chip").unwrap();
    let rtl = doc.find_id(root, "rtl").unwrap();
    update(&mut t, &doc, root, [78., 160.]);
    let small = t.bounds(chip).unwrap().width;
    near(t.bounds(child(&doc, root, 0)).unwrap().height, 40.);
    let r = t.bounds(rtl).unwrap();
    near(r.x + r.width, 72.);
    update(&mut t, &doc, root, [178., 160.]);
    near(t.bounds(child(&doc, root, 0)).unwrap().height, 20.);
    near(t.bounds(chip).unwrap().width, small + 20.);
}

#[cfg(feature = "runtime-css")]
#[test]
fn p3_scroll_properties_match_in_literal_file_and_runtime_sheets() {
    let runtime = silvan::compile_css(include_str!("fixtures/css_p3.css")).unwrap();
    let file = silvan::css_file!("fixtures/css_p3.css");
    let inline = css!(
        "section { scroll-padding: auto 10% 2px 0; scroll-margin: -1em 0; scroll-padding-inline: 15% calc(25% - 2px); scroll-margin-block-end: 3px; }"
    );
    for sheet in [inline, file] {
        let expected = &runtime.rules[0].declarations;
        let actual = &sheet.rules[0].declarations;
        assert_eq!(actual.len(), expected.len());
        for (a, b) in actual.iter().zip(expected.iter()) {
            assert_eq!(a.property, b.property);
            assert_eq!(a.value, b.value);
        }
    }
}

#[test]
fn p4_display_resets_and_invalid_winner_restore_inline() {
    let css = css!(
        "div{display:block} #a{display:initial} #b{display:unset} #c{display:var(--bad)} #d{display:inline}"
    );
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><div id="a">"a"</div><div id="b">"b"</div><div id="c">"c"</div><div id="d">"d"</div></main>});
    let mut tree = layout(&[], &[css]);
    update(&mut tree, &doc, root, [200., 80.]);
    for n in doc.node(root).unwrap().children() {
        assert_eq!(
            tree.style(*n)
                .unwrap()
                .get(&Property::Display)
                .unwrap()
                .word(),
            Some("inline")
        );
        near(tree.bounds(*n).unwrap().y, 0.);
    }
}

#[test]
fn p4_control_states_are_semantic_and_attributes_remain_literal() {
    let value = signal("a");
    let read = value.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{<main>
        <div id="fake" checked="" disabled=""/><button checked="" id="button"/>
        <input id="check" type="checkbox" checked=""/><input id="radio" type="radio" checked=""/>
        <fieldset disabled=""><legend><input id="legend"/></legend><input id="field"/></fieldset>
        <select value={move||read.get()}><option id="first" value="a"/><option id="second" selected="" value="b"/></select>
    </main>});
    let sheet =
        css!("[checked],[disabled]{color:blue}:checked,:disabled{color:red;background-color:red}");
    let mut t = layout(&[], &[sheet]);
    let red = Color([255, 0, 0, 255]);
    for v in ["a", "b"] {
        value.set(v);
        doc.flush();
        update(&mut t, &doc, root, [240., 180.]);
        let ink = |name| t.style(doc.find_id(root, name).unwrap()).unwrap().color();
        for n in ["fake", "button"] {
            assert_eq!(ink(n), Color([0, 0, 255, 255]));
        }
        for n in ["check", "radio", "field"] {
            assert_eq!(ink(n), red);
        }
        assert!(
            t.style(doc.find_id(root, "legend").unwrap())
                .unwrap()
                .get(&Property::BackgroundColor)
                .is_none()
        );
        assert_eq!(ink("first") == red, v == "a");
        assert_eq!(ink("second") == red, v == "b");
    }
}

#[test]
fn p4_root_and_focus_within_follow_elements_across_fragments() {
    let mut doc = Document::new();
    let root=doc.mount(html!{<main id="app">if true {html!{<div id="one"><input id="a"/></div>}}<div id="two"><input id="b"/></div></main>});
    let sheet = css!(":root{--ink:red;width:140px} :focus-within{background-color:var(--ink)}");
    let mut t = layout(&[], &[sheet]);
    let id = |name| doc.find_id(root, name).unwrap();
    update(&mut t, &doc, root, [200., 90.]);
    near(t.bounds(id("app")).unwrap().width, 140.);
    for (focus, group) in [("a", "one"), ("b", "two")] {
        #[cfg(feature = "devtools")]
        let before = silvan_schema::profile::Counter::NodesRestyled.read();
        assert!(
            !t.update(
                &doc,
                root,
                [200., 90.],
                Interaction {
                    focused: Some(id(focus)),
                    ..Interaction::default()
                }
            )
            .unwrap()
        );
        #[cfg(feature = "devtools")]
        eprintln!(
            "restyled on focus: {}",
            silvan_schema::profile::Counter::NodesRestyled.read() - before
        );
        for name in ["one", "two", "app", "a", "b"] {
            let bg = t.style(id(name)).unwrap().get(&Property::BackgroundColor);
            assert_eq!(bg.is_some(), [group, "app", focus].contains(&name));
        }
    }
}

#[test]
fn p4_stable_gutters_hold_width_without_forcing_scrollbars() {
    let tall = signal(false);
    let read = tall.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{<main class={move||if read.get(){"tall"}else{""}}>
        <section><p/></section><section class="rtl"><p/></section><section class="both"><p/></section><section class="hidden"><p/></section>
    </main>});
    let css = css!(
        "section{width:100px;height:44px;overflow:auto;scrollbar-gutter:stable}
        .rtl{direction:rtl}.both{scrollbar-gutter:both-edges stable}.hidden{overflow:hidden}
        p{height:12px}.tall p{height:80px}"
    );
    let mut t = layout(&[], &[css]);
    for overlay in [false, true] {
        t.set_scrollbar_metrics(10., overlay);
        for on in [false, true, false] {
            tall.set(on);
            doc.flush();
            update(&mut t, &doc, root, [240., 200.]);
            for (i, (x, width)) in [(0., 90.), (10., 90.), (10., 80.), (0., 90.)]
                .into_iter()
                .enumerate()
            {
                let panel = child(&doc, root, i);
                let r = t.bounds(child(&doc, panel, 0)).unwrap();
                near(r.width, if overlay { 100. } else { width });
                near(r.x, if overlay { 0. } else { x });
                near(t.scroll_limit(panel).unwrap()[1], if on { 36. } else { 0. });
            }
        }
    }
    for bad in [
        "scrollbar-gutter:both-edges",
        "scrollbar-gutter:auto stable",
        "overscroll-behavior:contain none auto",
    ] {
        assert!(silvan_schema::css::inline_style(bad).is_err());
    }
}

#[test]
fn p4_scroll_chaining_is_per_axis_even_at_a_boundary() {
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><section><p/></section><footer/></main>});
    let sheet = css!(
        "main,section{overflow:auto;width:100px;height:60px}
        section{overscroll-behavior:contain auto}p,footer{width:200px;height:120px}"
    );
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [240., 180.]);
    let inner = child(&doc, root, 0);
    t.scroll_to(inner, [100., 60.]);
    assert!(t.scroll_at([15., 15.], [20., 20.]));
    assert_eq!(t.scroll_offset(root), Some([0., 20.]));
}

#[test]
fn p4_place_and_grid_area_expand_with_resets_and_contextual_stretch() {
    use silvan_schema::css::inline_style;
    for bad in [
        "grid-area:1 / / 2",
        "grid-area:1/2/3/4/5",
        "grid-area:menu",
        "place-items:auto",
        "place-self:center center start",
        "grid-template-columns:none 1fr",
    ] {
        assert!(inline_style(bad).is_err(), "{bad}");
    }
    let css=css!("section{display:grid;width:160px;height:60px;grid-template-columns:auto auto;grid-template-rows:30px 30px;place-content:start stretch;place-items:center}
        div{width:20px;height:10px} #a{grid-area:1/1/3/span 2;place-self:center end;justify-self:start}
        #b{grid-area:2/2/3/3;grid-area:2 / 2}
        footer{display:flex;width:180px;place-content:baseline;justify-content:stretch}
        aside{grid-template-columns:10px;grid-template-columns:none;place-content:baseline}");
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><section><div id="a"/><div id="b"/></section><footer><div/><div id="c"/></footer><aside id="reset"/></main>});
    let mut t = layout(&[], &[css]);
    update(&mut t, &doc, root, [240., 180.]);
    let id = |n| doc.find_id(root, n).unwrap();
    let word = |n, p| t.style(id(n)).unwrap().get(&p).unwrap().word();
    assert_eq!(word("b", Property::GridRowEnd), Some("auto"));
    assert_eq!(word("b", Property::GridColumnEnd), Some("auto"));
    assert_eq!(word("reset", Property::JustifyContent), Some("start"));
    assert_eq!(word("reset", Property::GridTemplateColumns), Some("none"));
    near(t.bounds(id("a")).unwrap().x, 0.);
    near(t.bounds(id("a")).unwrap().y, 25.);
    near(t.bounds(id("b")).unwrap().y, 40.);
    near(t.bounds(id("c")).unwrap().x, 20.);
    assert!(t.bounds(id("b")).unwrap().x > 90.);
}

#[test]
fn p4_math_font_relative_units_and_intrinsic_limits() {
    use silvan_schema::css::inline_style;
    for bad in [
        "width:calc(2px*3px)",
        "height:calc(2px/3px)",
        "width:calc(1px/0)",
        "width:calc(1px + 2)",
        "width:calc(2+ 2px)",
        "height:max(1,2px)",
    ] {
        assert!(inline_style(bad).is_err(), "{bad}");
    }
    let big = signal(false);
    let read = big.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<main class={move||if read.get(){"big"}else{""}}>
        <div id="half"/><div id="field"/><div id="line"/>
        <div id="min">"a window"</div><div id="max">"a window"</div><div id="fit">"a window"</div>
        <div id="word">"window"</div><div id="both">"a window"</div>
        <section><div id="content">"window"</div><div id="auto">"window"</div></section>
    </main>});
    let css = css!(
        "main{font-size:14px;line-height:20px;--gap:4px}
        .big{font-size:20px;line-height:28px}
        #half{width:calc((100% - 8px) / 2);height:calc(2 * var(--gap) + 3px * (4 / 2))}
        #field{width:8ch;height:2lh} #line{line-height:1.5lh;height:1lh}
        #min{width:1px;min-width:min-content}#max{width:300px;max-width:max-content}
        #fit{width:400px;max-width:fit-content}#word,#both{width:max-content}
        section{display:flex}section div{width:90px;flex:none}#content{flex-basis:content}"
    );
    let mut t = layout(&[], &[css]);
    let mut font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )
    .unwrap();
    for (w, b, size, line) in [
        (260., false, 14., 20.),
        (320., false, 14., 20.),
        (320., true, 20., 28.),
    ] {
        big.set(b);
        doc.flush();
        update(&mut t, &doc, root, [w, 500.]);
        let rect = |n| t.bounds(doc.find_id(root, n).unwrap()).unwrap();
        near(rect("half").width, (w - 8.) / 2.);
        near(rect("half").height, 14.);
        near(
            rect("field").width,
            font.shape("0", size).unwrap().advance[0] * 8.,
        );
        near(rect("field").height, 2. * line);
        near(rect("line").height, 1.5 * line);
        near(rect("min").width, rect("word").width);
        near(rect("max").width, rect("both").width);
        near(rect("fit").width, rect("both").width);
        near(rect("content").width, rect("word").width);
        near(rect("auto").width, 90.);
    }
}

#[test]
fn p4_keyed_implicit_grid_repeats_tracks_and_preserves_minimums() {
    use silvan_schema::css::inline_style;
    for bad in [
        "grid-auto-rows:none",
        "grid-auto-columns:repeat(2,1fr)",
        "grid-auto-flow:row dense",
        "grid-auto-flow:column row",
        "grid-auto-rows:minmax(1fr,auto)",
    ] {
        assert!(inline_style(bad).is_err(), "{bad}");
    }
    assert!(inline_style(&format!("grid-auto-rows:{}", "1px ".repeat(1025))).is_err());
    let keys = signal(vec![1, 2]);
    let read = keys.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>
        <section>for k in read.get(){ html!{<div id={format!("n{k}")}/>} }</section>
        <aside><div/><div id="span"/><div id="tail"/></aside>
        <footer><div id="long">"unbreakable"</div></footer>
    </main>});
    let css=css!("section,aside,footer{display:grid}
        section{grid-template-rows:8px;grid-auto-rows:12px minmax(calc(5% + 4px),20px);height:100px;align-content:start}
        aside{direction:rtl;width:200px;grid-auto-flow:column;grid-auto-columns:30px 40px;justify-content:start}
        #span{grid-column:span 2} footer{width:20px;grid-auto-columns:1fr}");
    let mut t = layout(&[], &[css]);
    update(&mut t, &doc, root, [240., 220.]);
    let existing = doc.find_id(root, "n2").unwrap();
    for list in [vec![1, 2, 3, 4], vec![2, 4, 3]] {
        keys.set(list.clone());
        doc.flush();
        update(&mut t, &doc, root, [240., 220.]);
        assert_eq!(doc.find_id(root, "n2"), Some(existing));
        for (k, y) in list.iter().zip([0., 8., 20., 40.]) {
            near(
                t.bounds(doc.find_id(root, &format!("n{k}")).unwrap())
                    .unwrap()
                    .y,
                y,
            );
        }
        let rect = |n| t.bounds(doc.find_id(root, n).unwrap()).unwrap();
        near(rect("span").width, 70.);
        near(rect("tail").x, 60.);
        assert!(rect("long").width > 20.);
    }
}

#[test]
#[ignore = "manual resize profile, run alone in release mode"]
fn p4_grid_resize_profile() {
    let keys = signal(Vec::<u32>::new());
    let read = keys.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>for k in read.get(){ html!{<div data-key={k}/>} }</main>});
    let css = css!("main{display:grid;grid-auto-rows:18px 22px;grid-auto-flow:row}");
    let mut t = layout(&[], &[css]);
    for rows in [16, 128, 512] {
        keys.set((0..rows).collect());
        doc.flush();
        update(&mut t, &doc, root, [320., 400.]);
        let start = std::time::Instant::now();
        for i in 0..64 {
            update(&mut t, &doc, root, [321. + i as f32, 400.]);
        }
        eprintln!(
            "{rows} rows: {:.1} us/resize",
            start.elapsed().as_secs_f64() * 1e6 / 64.
        );
    }
}

#[test]
#[ignore = "manual automatic grid resize profile, run alone in release mode"]
fn automatic_grid_resize_profile() {
    for (mode, sheet) in [
        ("fit", css!("main{display:grid;width:100%;grid-auto-rows:32px;gap:10px;grid-template-columns:repeat(auto-fit,minmax(160px,1fr))}
            .pixel{gap:0;grid-template-columns:repeat(auto-fit,minmax(1px,1fr))}
            .fine{gap:0;grid-template-columns:repeat(auto-fit,minmax(.25px,1fr))}")),
        ("fill", css!("main{display:grid;width:100%;grid-auto-rows:32px;gap:10px;grid-template-columns:repeat(auto-fill,minmax(160px,1fr))}
            .pixel{gap:0;grid-template-columns:repeat(auto-fill,minmax(1px,1fr))}
            .fine{gap:0;grid-template-columns:repeat(auto-fill,minmax(.25px,1fr))}")),
    ] {
        for (name, class, wide) in [
            ("gallery", "", 500.),
            ("wide-gallery", "", 3840.),
            ("boundary", "pixel", 1024.),
            ("pixel", "pixel", 3840.),
            ("fine", "fine", 3840.),
        ] {
            let mut doc = Document::new();
            let root = doc.mount(html! {<main class={class}><div/><div/><div/></main>});
            let mut tree = layout(&[], &[sheet]);
            let mut times = Vec::with_capacity(200);
            // Warm the retained tree for 32 resizes before measuring 200 more.
            for i in 0..232 {
                let width = if i % 2 == 0 { wide - 1. } else { wide };
                let start = std::time::Instant::now();
                update(&mut tree, &doc, root, [width, 120.]);
                let elapsed = start.elapsed();
                if i >= 32 {
                    times.push(elapsed.as_nanos());
                }
                near(tree.bounds(root).unwrap().width, width);
            }
            times.sort_unstable();
            let first = tree.bounds(child(&doc, root, 0)).unwrap().width;
            eprintln!(
                "{mode} {name} p50={} ns p95={} ns first_card={first} px",
                times[99], times[189]
            );
        }
    }
}

#[cfg(feature = "runtime-css")]
#[test]
fn p4_rejects_unsupported_control_and_text_styles() {
    for rule in [
        "input::placeholder{width:1px}",
        "::selection{font-size:12px}",
        "::selection{background:url(tile)}",
        "::before{color:red}",
        "input{color-scheme:only}",
        "main{color-scheme:dark normal}",
        "main{accent-color:blue red}",
        "main{font-variant-numeric:ordinal}",
        "main{tab-size:-1}",
        "main{tab-size:25%}",
    ] {
        assert!(silvan::compile_css(rule).is_err(), "{rule}");
    }
}

#[test]
fn p4_integer_grammar_survives_custom_properties() {
    use silvan_schema::css::inline_style;
    for bad in [
        "order:2.0",
        "z-index:-1e0",
        "grid-column:+2.0",
        "grid-row:span 2e0",
        "grid-area:1 / 2 / 3.0",
        "grid-row-end:2.00",
        "grid-template-columns:repeat(2.0,10px)",
        "grid-auto-rows:repeat(2,1px)",
    ] {
        assert!(inline_style(bad).is_err(), "{bad}");
    }
    for ok in [
        "order:-2",
        "z-index:+2",
        "grid-area:-2 / +1 / span +2",
        "grid-template-columns:repeat(+2,0.0 2fr)",
        "opacity:1e0",
        "flex:2.0 1e0 auto",
        "font-weight:400.0",
    ] {
        inline_style(ok).unwrap_or_else(|e| panic!("{ok} {e}"));
    }
    let sheet=css!("main{--decimal:2.0;--exp:2e0;--signed:+2;order:4;order:var(--decimal);
        z-index:var(--exp);grid-area:1 / var(--decimal);grid-template-rows:repeat(var(--exp),2px);flex-grow:var(--decimal)}
        section{z-index:var(--signed);order:calc(-1.5);grid-row:span var(--signed);grid-template-columns:repeat(var(--signed),1fr)}");
    let mut doc = Document::new();
    let root = doc.mount(html! {<main><section/></main>});
    let mut t = layout(&[], &[sheet]);
    update(&mut t, &doc, root, [120., 100.]);
    let m = t.style(root).unwrap();
    for p in [
        Property::Order,
        Property::ZIndex,
        Property::GridColumnStart,
        Property::GridRowStart,
        Property::GridTemplateRows,
    ] {
        assert!(m.get(&p).is_none(), "{p:?}");
    }
    near(m.get(&Property::FlexGrow).unwrap().number().unwrap(), 2.);
    let item = t.style(child(&doc, root, 0)).unwrap();
    near(item.get(&Property::Order).unwrap().number().unwrap(), -1.);
    near(item.get(&Property::ZIndex).unwrap().number().unwrap(), 2.);
    for p in [Property::GridRowStart, Property::GridTemplateColumns] {
        assert!(matches!(item.get(&p),Some(silvan::Value::List(xs)) if xs.len()==2));
    }
}

#[cfg(feature = "runtime-css")]
#[test]
fn p4_macro_file_and_runtime_support_the_same_grammar() {
    let runtime = silvan::compile_css(include_str!("fixtures/css_p4.css")).unwrap();
    let file = silvan::css_file!("fixtures/css_p4.css");
    let inline=css!(":root { --gap:4px; color-scheme:light dark; accent-color:#215599; }
section:focus-within { display:grid; grid-template-rows:none; place-items:center start; grid-auto-flow:column; grid-auto-columns:10ch 2fr; grid-auto-rows:2lh; scrollbar-gutter:stable both-edges; overscroll-behavior:contain none; }
input:checked { grid-area:+2 / 1 / span 2; border-inline-start:1px solid currentColor; border-end-start-radius:4px; min-width:min-content; width:calc((100% - 2 * var(--gap))/2); flex-basis:content; }
input::placeholder { color:gray; }
::selection { color:white; background:#112266; }
textarea { font-variant-numeric:tabular-nums; tab-size:4; }");
    for sheet in [file, inline] {
        assert_eq!(sheet.rules, runtime.rules);
    }
}

#[test]
fn p4_root_ignores_a_structural_template_parent() {
    use silvan_schema::template::{DomTemplate, TemplateKind, TemplateNode};
    static TREE: DomTemplate = DomTemplate {
        strings: &["main"],
        nodes: &[
            TemplateNode {
                kind: TemplateKind::Fragment,
                parent: None,
                first_child: Some(1),
                next_sibling: None,
                attributes: 0..0,
            },
            TemplateNode {
                kind: TemplateKind::Element(0),
                parent: Some(0),
                first_child: None,
                next_sibling: None,
                attributes: 0..0,
            },
        ],
        attributes: &[],
        inline_styles: &[],
        slots: &[],
    };
    let mut doc = Document::new();
    let root = doc.mount(silvan::View::from_template(&TREE, vec![]));
    let mut t = layout(&[], &[css!(":root{font-size:20px;width:5rem;color:blue}")]);
    update(&mut t, &doc, root, [200., 100.]);
    let main = child(&doc, root, 0);
    assert_eq!(t.style(main).unwrap().color(), Color([0, 0, 255, 255]));
    near(t.bounds(main).unwrap().width, 100.);
}

#[test]
fn p4_intrinsic_bounds_follow_content_and_reuse_layout_for_ink_changes() {
    let tall = signal(false);
    let read = tall.clone();
    let ink = signal(false);
    let color = ink.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<main class={move||if color.get(){"blue"}else{""}}>
        <div id="floor"><section class={move||if read.get(){"tall"}else{""}}/></div>
        <div id="ceiling"><section/></div>
        <div id="limit">"a longer phrase"</div>
        <div id="font"/>
    </main>});
    let css = css!(
        "main{font-variant-numeric:tabular-nums}.blue{color:blue}
        #floor{min-height:min-content;height:0;padding:3px}
        #ceiling{max-block-size:max-content;height:100px;padding:3px;box-sizing:border-box}
        section{height:20px}.tall{height:45px}
        #limit{width:200px;max-inline-size:fit-content}
        #font{font:16px sans-serif}"
    );
    let mut t = layout(&[], &[css]);
    for (on, h) in [(false, 26.), (true, 51.), (false, 26.)] {
        tall.set(on);
        doc.flush();
        update(&mut t, &doc, root, [80., 300.]);
        let rect = |n| t.bounds(doc.find_id(root, n).unwrap()).unwrap();
        near(rect("floor").height, h);
        near(rect("ceiling").height, 26.);
        near(rect("limit").width, 80.);
    }
    assert_eq!(
        t.style(doc.find_id(root, "font").unwrap())
            .unwrap()
            .get(&Property::FontVariantNumeric)
            .unwrap()
            .word(),
        Some("normal")
    );
    ink.set(true);
    doc.flush();
    assert!(!update(&mut t, &doc, root, [80., 300.]));
}

#[test]
fn retained_text_updates_preserve_inherited_variables_and_invalidate_sibling_selectors() {
    let text = signal("A");
    let label = text.clone();
    let order = signal(vec![1, 2]);
    let keys = order.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>
        <p>{label.get()}</p>
        for k in keys.get() { html!{<div id={format!("item{k}")}/>} }
        <section/>
    </main>});
    let css = css!(
        "main { --ink: blue; width: 80px }
        p, div, section { color: var(--ink); height: 1em }
        p { height: auto }
        div + div { --ink: red }
        section { --ink: green }"
    );
    let mut tree = layout(&[], &[css]);
    let viewport = [200., 240.];
    update(&mut tree, &doc, root, viewport);
    let p = child(&doc, root, 0);
    let section = child(&doc, root, 2);
    let first = doc.find_id(root, "item1").unwrap();
    let second = doc.find_id(root, "item2").unwrap();
    let blue = Color([0, 0, 255, 255]);
    let red = Color([255, 0, 0, 255]);
    assert_eq!(tree.style(first).unwrap().color(), blue);
    assert_eq!(tree.style(second).unwrap().color(), red);
    let height = tree.bounds(p).unwrap().height;
    text.set("A long phrase with enough words to wrap");
    doc.flush();
    assert!(update(&mut tree, &doc, root, viewport));
    assert!(tree.bounds(p).unwrap().height > height);
    assert_eq!(tree.style(p).unwrap().color(), blue);
    assert_eq!(
        tree.style(section).unwrap().color(),
        Color([0, 128, 0, 255])
    );
    order.set(vec![2, 1]);
    doc.flush();
    update(&mut tree, &doc, root, viewport);
    assert_eq!(tree.style(first).unwrap().color(), red);
    assert_eq!(tree.style(second).unwrap().color(), blue);
    doc.unmount(second);
    update(&mut tree, &doc, root, viewport);
    assert_eq!(tree.style(first).unwrap().color(), blue);
    assert!(tree.bounds(second).is_none());
}

#[test]
fn incremental_styles_match_full_cascade_across_views_and_input_changes() {
    let tone = signal("quiet");
    let weight = signal("plain");
    let (a, b) = (tone.clone(), weight.clone());
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <main>
            <section class={a.get()}>
                <div id="box" class={b.get()}><p id="note">"Reading"</p></div>
                <button id="action">"Next"</button>
            </section>
            <footer>"Static"</footer>
        </main>
    });
    let css = css!(
        "main { font-size: 20px; --ink: blue }
         .loud { --ink: red }
         .bold > p { width: 4rem }
         section p { color: var(--ink) }
         section:focus-within > div { padding: 2px }
         div:hover p { color: green }
         button:active { height: 42px }
         button:focus { color: red }"
    );
    let mut current = layout(&[], &[css]);
    let mut occasional = layout(&[], &[css]);
    let size = [320., 240.];
    let button = doc.find_id(root, "action").unwrap();
    let note = doc.find_id(root, "note").unwrap();
    let compare = |tree: &mut LayoutTree<'_>, doc: &Document, interaction| {
        let mut fresh = layout(&[], &[css]);
        fresh.update(doc, root, size, interaction).unwrap();
        tree.update(doc, root, size, interaction).unwrap();
        for id in doc.subtree(root) {
            assert_eq!(tree.style(id), fresh.style(id), "{id:?}");
            assert_eq!(tree.bounds(id), fresh.bounds(id), "{id:?}");
        }
    };
    compare(&mut current, &doc, Interaction::default());
    compare(&mut occasional, &doc, Interaction::default());
    tone.set("loud");
    weight.set("bold");
    assert_eq!(doc.flush().len(), 2);
    compare(&mut current, &doc, Interaction::default());
    near(current.bounds(note).unwrap().width, 80.);
    assert_eq!(
        current.style(note).unwrap().color(),
        Color([255, 0, 0, 255])
    );
    let active = Interaction {
        hovered: Some(note),
        focused: Some(button),
        active: Some(button),
    };
    compare(&mut current, &doc, active);
    compare(&mut occasional, &doc, active);
    compare(&mut current, &doc, Interaction::default());
    // The slower view falls behind the bounded journal. Its next projection
    // must account for every edit, including those no longer in the journal.
    weight.set("plain");
    doc.flush();
    for i in 0..67 {
        tone.set(if i % 2 == 0 { "quiet" } else { "loud" });
        doc.flush();
        update(&mut current, &doc, root, size);
    }
    compare(&mut occasional, &doc, Interaction::default());
    compare(&mut current, &doc, Interaction::default());
}

#[test]
fn keyed_child_changes_reconcile_siblings_and_retire_evicted_boxes() {
    let keys = signal(vec![1, 2]);
    let read = keys.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <main><section><div>
            for key in read.get() {
                html! { <p id={format!("row-{key}")}>{key}</p> }
            }
        </div></section><footer/></main>
    });
    let sheet = css!("section{color:blue} p{height:20px} p + p{height:30px;color:red}");
    let mut tree = layout(&[], &[sheet]);
    let viewport = [300., 200.];
    update(&mut tree, &doc, root, viewport);
    let first = doc.find_id(root, "row-1").unwrap();
    let second = doc.find_id(root, "row-2").unwrap();
    near(tree.bounds(second).unwrap().height, 30.);
    keys.set(vec![2, 3]);
    doc.flush();
    update(&mut tree, &doc, root, viewport);
    assert!(tree.style(first).is_none());
    assert!(tree.bounds(first).is_none());
    assert_eq!(doc.find_id(root, "row-2"), Some(second));
    near(tree.bounds(second).unwrap().height, 20.);
    assert_eq!(tree.style(second).unwrap().color(), Color([0, 0, 255, 255]));
    let third = doc.find_id(root, "row-3").unwrap();
    near(tree.bounds(third).unwrap().y, 20.);
    assert_eq!(tree.style(third).unwrap().color(), Color([255, 0, 0, 255]));
}

#[test]
fn adjacent_interaction_and_attribute_edits_cross_transparent_fragments() {
    let selected = signal("off");
    let read = selected.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <main><section>
            <button id="left" class={read.get()}/>
            child { html! { <div><p id="right">"Target"</p></div> } }
        </section><footer/></main>
    });
    let sheet = css!(
        "p { color: blue }
         .on + div p { color: red }
         section > button:hover + div > p { width: 47px }"
    );
    let mut tree = layout(&[], &[sheet]);
    let viewport = [300., 200.];
    update(&mut tree, &doc, root, viewport);
    let left = doc.find_id(root, "left").unwrap();
    let right = doc.find_id(root, "right").unwrap();
    selected.set("on");
    doc.flush();
    update(&mut tree, &doc, root, viewport);
    assert_eq!(tree.style(right).unwrap().color(), Color([255, 0, 0, 255]));
    tree.update(
        &doc,
        root,
        viewport,
        Interaction {
            hovered: Some(left),
            ..Interaction::default()
        },
    )
    .unwrap();
    near(tree.bounds(right).unwrap().width, 47.);
    selected.set("off");
    doc.flush();
    update(&mut tree, &doc, root, viewport);
    assert_eq!(tree.style(right).unwrap().color(), Color([0, 0, 255, 255]));
    near(tree.bounds(right).unwrap().width, 300.);
}

#[test]
fn p4_stable_text_wrap_does_not_change_when_a_scrollbar_appears() {
    let tall = signal(false);
    let read = tall.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{<section><div>"hello world"</div><footer class={move||if read.get(){"on"}else{""}}/></section>});
    let css = css!(
        "section{font-size:16px;line-height:20px;width:90px;height:42px;scrollbar-gutter:stable;overflow:auto}.on{height:48px}"
    );
    let mut t = layout(&[], &[css]);
    for overlay in [false, true] {
        t.set_scrollbar_metrics(14., overlay);
        for on in [false, true, false] {
            tall.set(on);
            doc.flush();
            update(&mut t, &doc, root, [160., 150.]);
            near(
                t.bounds(child(&doc, root, 0)).unwrap().height,
                if overlay { 20. } else { 40. },
            );
            assert_eq!(t.scroll_limit(root).unwrap()[1] > 0., on);
        }
    }
}
