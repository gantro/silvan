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
        main > article > button[checked]:checked { color: blue; }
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

#[cfg(feature = "runtime-html")]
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
        let mut fields = error.splitn(3, ':');
        assert_eq!(fields.next(), Some("2"), "{error}");
        assert!(
            fields.next().unwrap().parse::<u32>().unwrap() >= 3,
            "{error}"
        );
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
    assert!(!t.advance_animations_at(ms(121)));
}

#[cfg(feature = "runtime-html")]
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

#[cfg(feature = "runtime-html")]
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
