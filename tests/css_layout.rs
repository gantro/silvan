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
        "box-shadow:inset 0 1px red",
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
            p.get(&Property::BorderColor),
            span.get(&Property::BorderColor)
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
