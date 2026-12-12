#[path = "../examples/vector_gallery/component.rs"]
mod gallery;
use silvan::prelude::*;
use silvan::{
    DisplayList, InputEvent, Interaction, OffscreenRenderer, PaintCommand, Pointer, PointerPhase,
    accesskit::Role,
};

fn pixel(image: &[u8], width: u32, x: u32, y: u32) -> [u8; 4] {
    let i = ((y * width + x) * 4) as usize;
    image[i..i + 4].try_into().unwrap()
}
fn close(a: f32, b: f32) {
    assert!((a - b).abs() < 0.05, "{a} differs from {b}")
}
fn font() -> silvan::Result<Font> {
    Ok(Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?)
}

#[test]
fn gallery_measures_and_instances_one_compiled_icon_at_two_sizes_and_colors() -> silvan::Result<()>
{
    let view = gallery::app()?.mount(gallery::component)?;
    let mut icons = vec![];
    let asset = gallery::marker();
    assert_eq!(asset.layers().len(), 6);
    assert!(
        asset
            .layers()
            .iter()
            .all(|l| l.outline.slug_bands().is_some())
    );
    for c in view
        .layout
        .display_list(gallery::PAPER, TextRenderMode::Slug)
        .commands
    {
        if let PaintCommand::FillPath(_, icon, _) = &c {
            assert_eq!(icon, &asset);
            icons.push(c);
        }
    }
    assert_eq!(icons.len(), 2);
    let scene = DisplayList {
        clear: Color([0; 4]),
        commands: icons,
    };
    let mut gpu = OffscreenRenderer::new(&scene)?;
    let adapter = gpu.adapter_info();
    eprintln!(
        "Vector gallery readback on {} ({:?}) at 1x and 2x",
        adapter.name, adapter.backend
    );
    assert_eq!(gpu.glyph_cache_stats().slug_uploads, 6);
    assert_eq!(gpu.glyph_cache_stats().slug_hits, 6);
    for scale in [1, 2] {
        gpu.set_scene_at_scale(&scene, scale as f32)?;
        let width = 460 * scale;
        let data = gpu.render(width, 330 * scale, scale as f32)?;
        for (key, size, ink) in [
            ("small", 40., [25, 106, 105, 255]),
            ("large", 80., [153, 71, 40, 255]),
        ] {
            let r = view
                .layout
                .bounds(view.document.find_id(view.root, key).unwrap())
                .unwrap();
            close(r.width, size);
            close(r.height, size);
            let at = |x: f32, y: f32| {
                pixel(
                    &data,
                    width,
                    ((r.x + x * size / 40.) * scale as f32) as u32,
                    ((r.y + y * size / 40.) * scale as f32) as u32,
                )
            };
            assert_eq!(at(3., 18.), ink); // currentColor frame
            assert_eq!(at(6., 18.), [0; 4]); // even-odd hole
            let (sky, horizon) = (at(31., 9.), at(31., 23.));
            assert!(
                horizon[0] > sky[0] + 35 && sky[2] > horizon[2] + 12,
                "{sky:?} to {horizon:?}"
            );
            assert_eq!(at(26., 14.), [255, 245, 199, 255]); // sun
            assert_eq!(at(14., 23.), ink); // mountain
            assert_eq!(at(26., 28.), [52, 120, 135, 255]); // ellipse
            assert_eq!(at(20., 32.), ink); // expanded stroke
        }
    }
    assert_eq!(gpu.glyph_cache_stats().slug_uploads, 6);
    Ok(())
}

#[test]
fn css_gradients_images_rounded_borders_and_nested_opacity_reach_pixels() -> silvan::Result<()> {
    let bitmap = silvan::Image::from_rgba8(2, 1, vec![0, 255, 0, 255, 0, 0, 255, 255])?;
    let sheet = css!(
        r#"
        main {position:relative;}
        #tile {width:40px;height:32px;border-radius:10px;background:url("Tile") 0 0 / 100% 100% no-repeat border-box;border:3px solid red;}
        #bands {position:absolute;left:42px;top:0;width:60px;height:24px;
            background:linear-gradient(90deg,red 0%,red 50%,blue 50%,blue 100%);}
        #layer {opacity:0.5;width:30px;height:20px;}
        #layer div {opacity:50%;width:26px;height:16px;background:red;}
    "#
    );
    let view = App::new()
        .size(120, 60)
        .font(font()?)
        .image("Tile", std::sync::Arc::new(bitmap))
        .stylesheet(sheet)
        .mount(|| {
            html! {
                <main><div id="tile"/><div id="bands"/><div id="layer"><div/></div></main>
            }
        })?;
    let clear = Color([0; 4]);
    let mut gpu = OffscreenRenderer::new(&view.scene(clear))?;
    for scale in [1, 2] {
        let width = 120 * scale;
        let data = gpu.render(width, 60 * scale, scale as f32)?;
        let p = |x, y| pixel(&data, width, x * scale, y * scale);
        assert_eq!(p(0, 0), [0; 4]);
        assert_eq!(p(20, 1), [255, 0, 0, 255]);
        assert_eq!(p(8, 12), [0, 255, 0, 255]);
        assert_eq!(p(29, 12), [0, 0, 255, 255]);
        assert_eq!(p(44, 9), [255, 0, 0, 255]);
        assert_eq!(p(70, 9), [255, 0, 0, 255]);
        assert_eq!(p(72, 9), [0, 0, 255, 255]);
        assert_eq!(p(99, 9), [0, 0, 255, 255]);
        assert!(p(5, 38)[3].abs_diff(64) <= 1);
        assert!(
            (0..10 * scale)
                .any(|x| (0..10 * scale).any(|y| (1..255).contains(&pixel(&data, width, x, y)[3])))
        );
    }
    Ok(())
}

#[test]
fn transformed_control_shares_scroll_clip_paint_input_ime_and_accessibility() -> silvan::Result<()>
{
    let rotated = signal(false);
    let read = rotated.clone();
    let sheet = css!(
        r#"
        #port {position:relative;width:100px;height:70px;overflow:auto;border-radius:10px;transform:translate(20px,10px);}
        #field,#under {position:absolute; box-sizing:border-box;}
        #under {left:0;top:0;width:110px;height:75px;background:blue;z-index:1;}
        #field {left:54px;top:18px;width:70px;height:26px;background:red;border:none;z-index:2;}
        #field.turned {transform:rotate(30deg) scale(1,1.1);}
    "#
    );
    let mut view=App::new()
        .size(180,110)
        .font(font()?)
        .text_mode(TextRenderMode::Slug)
        .stylesheet(sheet)
        .mount(||html!{
            <main><section id="port">
                <input id="field" aria-label="Trail" class={move || if read.get() {"turned"}else{"plain"}} value="abcd"/>
                <div id="under"/>
            </section></main>
        })?;
    let id = |name| view.document.find_id(view.root, name).unwrap();
    let (field, under, port) = (id("field"), id("under"), id("port"));
    // Focus first, so any scroll-into-view and focus styling have already settled.
    view.focus_node(field)?;
    let original = view.ime_area().unwrap();
    let base = view.layout.bounds(field).unwrap();
    rotated.set(true);
    view.document.flush();
    assert!(!view.layout.update(
        &view.document,
        view.root,
        [180., 110.],
        Interaction {
            focused: Some(field),
            ..Default::default()
        }
    )?);
    view.refresh()?;
    let center = [base.x + base.width / 2., base.y + base.height / 2.];
    let map = |x: f32, y: f32| {
        let (sin, cos) = 30f32.to_radians().sin_cos();
        let (dx, dy) = (x - center[0], (y - center[1]) * 1.1);
        [
            center[0] + cos * dx - sin * dy,
            center[1] + sin * dx + cos * dy,
        ]
    };
    let corners = [
        map(original.x, original.y),
        map(original.x + original.width, original.y),
        map(original.x, original.y + original.height),
        map(original.x + original.width, original.y + original.height),
    ];
    let min = |axis: usize| {
        corners
            .iter()
            .map(|p| p[axis])
            .fold(f32::INFINITY, f32::min)
    };
    let max = |axis: usize| {
        corners
            .iter()
            .map(|p| p[axis])
            .fold(f32::NEG_INFINITY, f32::max)
    };
    let caret = view.ime_area().unwrap();
    close(caret.x, min(0));
    close(caret.y, min(1));
    close(caret.width, max(0) - min(0));
    close(caret.height, max(1) - min(1));
    let window = view.layout.bounds(port).unwrap();
    let left = map(base.x + 9., base.y + base.height / 2.);
    let right = map(base.x + 43., base.y + base.height / 2.);
    let css = |phase, p| InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position: p,
    };
    // Use the box-only display list so glyphs and the caret cannot obscure color probes.
    let scene = view
        .layout
        .display_list(Color([0; 4]), TextRenderMode::Slug);
    let mut gpu = OffscreenRenderer::new(&scene)?;
    for scale in [1, 2] {
        let width = 180 * scale;
        let data = gpu.render(width, 110 * scale, scale as f32)?;
        // Winit delivers the physical resize divided by the new scale.
        view.handle(InputEvent::Resize([(width / scale) as f32, 110.]))?;
        let ax = view.accessibility_tree(f64::from(scale));
        let field_ax = ax
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::TextInput)
            .unwrap();
        let r = field_ax.1.bounds().unwrap();
        let visible = view.layout.visible_bounds(field).unwrap();
        close(r.x0 as f32, visible.x * scale as f32);
        close(r.y1 as f32, (visible.y + visible.height) * scale as f32);
        assert!(visible.x + visible.width <= window.x + window.width + 0.01);
        let parent = ax
            .nodes
            .iter()
            .find(|(_, n)| n.children().contains(&field_ax.0))
            .unwrap();
        assert_eq!(parent.1.children().last(), Some(&field_ax.0));
        let text = ax
            .nodes
            .iter()
            .find(|(id, _)| field_ax.1.children().contains(id))
            .unwrap();
        let bounds = text.1.bounds().unwrap();
        let transform = *text.1.transform().unwrap();
        let offsets = text.1.character_positions().unwrap();
        // Ask the rotated text run where the second character starts in physical pixels.
        let pos = transform
            * silvan::accesskit::Point::new(
                bounds.x0 + f64::from(offsets[1]),
                (bounds.y0 + bounds.y1) * 0.5,
            );
        let pointer = [
            (pos.x / f64::from(scale)) as f32,
            (pos.y / f64::from(scale)) as f32,
        ];
        view.handle(css(PointerPhase::Down, pointer))?;
        view.handle(css(PointerPhase::Up, pointer))?;
        assert_eq!(view.editor(field).unwrap().caret(), 1);
        let ime = view.ime_area().unwrap();
        assert!(
            (ime.x..ime.x + ime.width).contains(&pointer[0])
                && (ime.y..ime.y + ime.height).contains(&pointer[1])
        );
        let mut probes = [0; 2];
        for y in (0..110 * scale).step_by(2) {
            for x in (0..180 * scale).step_by(2) {
                let p = [
                    (x as f32 + 0.5) / scale as f32,
                    (y as f32 + 0.5) / scale as f32,
                ];
                let hit = view.layout.hit_test(p);
                match pixel(&data, width, x, y) {
                    [255, 0, 0, 255] => {
                        assert_eq!(hit, Some(field), "{p:?}");
                        probes[0] += 1;
                    }
                    [0, 0, 255, 255] => {
                        assert_eq!(hit, Some(under), "{p:?}");
                        probes[1] += 1;
                    }
                    [0, 0, 0, 0] => {
                        assert!(!matches!(hit,Some(id) if id==field || id==under), "{p:?}")
                    }
                    _ => {}
                }
            }
        }
        assert!(probes.iter().all(|&count| count > 30));
        for (point, end) in [(left, false), (right, true)] {
            view.handle(css(PointerPhase::Down, point))?;
            view.handle(css(PointerPhase::Up, point))?;
            assert_eq!(view.focused(), Some(field));
            let index = view.editor(field).unwrap().caret();
            if end {
                assert_eq!(index, 4)
            } else {
                assert_eq!(index, 0)
            }
        }
    }
    let previous = view.layout.scroll_offset(port).unwrap();
    assert!(view.layout.scroll_at(center, [-30., 0.]));
    assert!(view.layout.scroll_offset(port).unwrap()[0] < previous[0]);
    assert_ne!(
        view.layout
            .hit_test([window.x + window.width + 2., center[1]]),
        Some(field)
    );
    let outside = [window.x + window.width + 2., center[1]];
    view.handle(css(PointerPhase::Down, outside))?;
    assert_ne!(view.captured(), Some(field));
    view.handle(css(PointerPhase::Up, outside))?;
    Ok(())
}

#[test]
fn nested_stacking_contexts_change_pixels_and_clicks_together() -> silvan::Result<()> {
    let sheet=css!("main {position:relative} button {position:absolute;left:0;top:0;width:30px;height:24px;border:none;padding:0}
        #front {z-index:5;background:red} #back {z-index:2;background:blue}
        .level {position:relative;z-index:0} .matrix {transform:translateX(0px)} .group {opacity:0.8}");
    for wrapper in [
        None,
        Some("plain"),
        Some("level"),
        Some("matrix"),
        Some("group"),
    ] {
        let clicked = signal("");
        let (front, back) = (clicked.clone(), clicked.clone());
        let mut view=App::new().size(60,40).font(font()?).stylesheet(sheet).mount(||{
            if let Some(class)=wrapper {
                html!{<main><div class={class}><button id="front" on:click={move |_| front.set("front")}/></div>
                    <button id="back" on:click={move |_| back.set("back")}/></main>}
            }else{
                html!{<main><button id="front" on:click={move |_| front.set("front")}/>
                    <button id="back" on:click={move |_| back.set("back")}/></main>}
            }
        })?;
        let (expected, ink) = if matches!(wrapper, None | Some("plain")) {
            ("front", [255, 0, 0, 255])
        } else {
            ("back", [0, 0, 255, 255])
        };
        let scene = view
            .layout
            .display_list(Color([0; 4]), TextRenderMode::Slug);
        let mut gpu = OffscreenRenderer::new(&scene)?;
        assert_eq!(
            pixel(&gpu.render(60, 40, 1.)?, 60, 10, 10),
            ink,
            "{wrapper:?}"
        );
        assert_eq!(
            view.layout.hit_test([10., 10.]),
            view.document.find_id(view.root, expected)
        );
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            view.handle(InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase,
                position: [10., 10.],
            })?;
        }
        assert_eq!(clicked.get(), expected);
    }
    Ok(())
}

#[test]
fn outer_shadow_keeps_ancestor_clips_and_excludes_the_owner_and_hit_region() -> silvan::Result<()> {
    let view=App::new().size(60,40).font(font()?).stylesheet(css!("main {width:60px;height:40px}
        section {position:relative;overflow:hidden;width:30px;height:32px}
        #tile {position:absolute;left:8px;top:5px;width:16px;height:16px;border:none;padding:0;border-radius:3px;
               z-index:4;background:transparent;box-shadow:10px 2px 3px red} aside{position:absolute;z-index:2;left:50px;top:0;width:5px;height:5px;background:blue}"))
        .mount(||html!{<main><section><div id="tile"/></section><aside/></main>})?;
    let id = view.document.find_id(view.root, "tile").unwrap();
    let scene = view
        .layout
        .display_list(Color([0; 4]), TextRenderMode::Slug);
    let mut gpu = OffscreenRenderer::new(&scene)?;
    for scale in [1, 2] {
        let width = 60 * scale;
        let frame = gpu.render(width, 40 * scale, scale as f32)?;
        let at = |x, y| pixel(&frame, width, x * scale, y * scale);
        assert_eq!(at(21, 12), [0; 4]); // transparent owner knocks out shadow
        assert_eq!(at(27, 13), [255, 0, 0, 255]);
        assert!((1..255).contains(&at(27, 22)[3]));
        assert_eq!(at(30, 13), [0; 4]);
        assert_eq!(view.layout.hit_test([21., 12.]), Some(id));
        assert_ne!(view.layout.hit_test([27., 13.]), Some(id));
    }
    Ok(())
}

#[cfg(feature = "animations")]
#[test]
fn moving_editor_samples_paint_pointer_ime_and_accessibility_on_one_clock() -> silvan::Result<()> {
    let moving = signal(false);
    let class = moving.clone();
    let mut view=App::new().size(128,48).font(font()?).stylesheet(css!("
        main {width:90px;height:40px;overflow:hidden;position:relative}
        input {position:absolute;left:4px;top:4px;width:60px;height:28px;box-sizing:border-box;border:none;
               color:black;background-color:red;transition:transform 100ms linear, background-color 100ms linear,color 100ms linear}
        input.away {transform:translateX(80px);background-color:blue;color:white}"))
        .mount(||html!{<main><input id="edit" value="abc" class={move || if class.get() {"away"} else {""}}/></main>})?;
    let edit = view.document.find_id(view.root, "edit").unwrap();
    view.focus_node(edit)?;
    let start = view.layout.bounds(edit).unwrap();
    let caret = view.ime_area().unwrap();
    // Leave room for mount/focus's real-clock refreshes before switching to this clock.
    let ms = |n| std::time::Duration::from_secs(1000) + std::time::Duration::from_millis(n);
    let state = Interaction {
        focused: Some(edit),
        ..Default::default()
    };
    moving.set(true);
    view.document.flush();
    assert!(
        !view
            .layout
            .update_at(&view.document, view.root, [128., 48.], state, ms(0))?
    );
    assert!(view.advance_animations_at(ms(50))?);
    let midpoint = view.layout.bounds(edit).unwrap();
    close(midpoint.x, start.x + 40.);
    close(view.ime_area().unwrap().x, caret.x + 40.);
    let scene = view
        .layout
        .display_list(Color([0; 4]), TextRenderMode::Slug);
    let mut gpu = OffscreenRenderer::new(&scene)?;
    for scale in [1, 2] {
        let width = 128 * scale;
        let frame = gpu.render(width, 48 * scale, scale as f32)?;
        assert_eq!(
            pixel(&frame, width, 56 * scale, 15 * scale),
            [128, 0, 128, 255]
        );
        assert_eq!(pixel(&frame, width, 91 * scale, 15 * scale), [0; 4]);
        let tree = view.accessibility_tree(f64::from(scale));
        let node = &tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::TextInput)
            .unwrap()
            .1;
        let b = node.bounds().unwrap();
        close(b.x0 as f32, midpoint.x * scale as f32);
        close(b.x1 as f32, 90. * scale as f32);
        let ime = view.ime_area().unwrap();
        assert_eq!(
            view.layout
                .hit_test([ime.x + 0.5, ime.y + ime.height * 0.5]),
            Some(edit)
        );
        assert_ne!(view.layout.hit_test([91., 15.]), Some(edit));
        let run = &tree
            .nodes
            .iter()
            .find(|(id, _)| node.children().contains(id))
            .unwrap()
            .1;
        let bounds = run.bounds().unwrap();
        let point = *run.transform().unwrap()
            * silvan::accesskit::Point::new(
                bounds.x0 + f64::from(run.character_positions().unwrap()[1]),
                (bounds.y0 + bounds.y1) * 0.5,
            );
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            view.handle(InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase,
                position: [
                    (point.x / f64::from(scale)) as f32,
                    (point.y / f64::from(scale)) as f32,
                ],
            })?;
        }
        assert_eq!(view.editor(edit).unwrap().caret(), 1);
    }
    moving.set(false);
    view.document.flush();
    assert!(
        !view
            .layout
            .update_at(&view.document, view.root, [128., 48.], state, ms(75))?
    );
    close(view.layout.bounds(edit).unwrap().x, start.x + 60.);
    assert!(view.advance_animations_at(ms(125))?);
    close(view.layout.bounds(edit).unwrap().x, start.x + 20.);
    gpu.set_scene(
        &view
            .layout
            .display_list(Color([0; 4]), TextRenderMode::Slug),
    )?;
    let p = pixel(&gpu.render(128, 48, 1.)?, 128, 48, 15);
    assert!(p[0].abs_diff(192) <= 1 && p[2].abs_diff(64) <= 1, "{p:?}");
    assert!(view.advance_animations_at(ms(150))?);
    assert_eq!(view.layout.bounds(edit).unwrap(), start);
    assert!(!view.advance_animations_at(ms(151))?);
    Ok(())
}

#[test]
fn currentcolor_repaints_gradients_borders_and_outer_shadows_after_parent_edit()
-> silvan::Result<()> {
    let active = signal(false);
    let hot = active.clone();
    let mut view = App::new()
        .size(24, 12)
        .font(font()?)
        .stylesheet(css!(
            "main {color:navy} main.hot {color:rgb(255 0 0)}
            div {width:8px;height:6px;box-sizing:content-box;border:1px solid currentColor;
                 background:linear-gradient(to right,currentColor,currentColor);
                 box-shadow:12px 0 currentColor}"
        ))
        .mount(|| html! {<main class={move || if hot.get() {"hot"} else {""}}><div/></main>})?;
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    for (state, ink) in [(false, [0, 0, 128, 255]), (true, [255, 0, 0, 255])] {
        active.set(state);
        view.document.flush();
        view.refresh()?;
        gpu.set_scene(&view.scene(Color([0; 4])))?;
        let frame = gpu.render(24, 12, 1.)?;
        for x in [0, 4, 16] {
            assert_eq!(pixel(&frame, 24, x, 3), ink);
        }
    }
    Ok(())
}

#[test]
fn css_gradients_sample_srgb_with_premultiplied_alpha() -> silvan::Result<()> {
    let view = App::new()
        .size(9, 3)
        .font(font()?)
        .stylesheet(css!(
            "
        div { width:9px;height:1px }
        #gray { background:linear-gradient(to right, black, white) }
        #alpha { background:linear-gradient(to right, #00f0, red) }
        #hard { background:linear-gradient(to right, red 50%, blue 50%) }
    "
        ))
        .mount(|| html! {<main><div id="gray"/><div id="alpha"/><div id="hard"/></main>})?;
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    let frame = gpu.render(9, 3, 1.)?;
    // The sRGB midpoint is 127.5 in RGBA8. GPU conversion can round either
    // way, but the result must still be neutral and fully opaque.
    let gray = pixel(&frame, 9, 4, 0);
    assert!(
        matches!(gray, [127, 127, 127, 255] | [128, 128, 128, 255]),
        "{gray:?}"
    );
    let alpha = pixel(&frame, 9, 4, 1);
    assert!(
        alpha[0].abs_diff(188) <= 1 && alpha[1..3] == [0, 0] && alpha[3].abs_diff(128) <= 1,
        "{alpha:?}"
    );
    assert_eq!(pixel(&frame, 9, 3, 2), [255, 0, 0, 255]);
    assert_eq!(pixel(&frame, 9, 5, 2), [0, 0, 255, 255]);
    Ok(())
}

#[test]
fn single_background_layer_sizes_tiles_positions_and_resets() -> silvan::Result<()> {
    let r = [255, 0, 0, 255];
    let g = [0, 255, 0, 255];
    let blue = [0, 0, 255, 255];
    let image = silvan::Image::from_rgba8(2, 1, [r, g].concat())?;
    let view=App::new().size(20,32).font(font()?).image("Tile",std::sync::Arc::new(image))
        .stylesheet(css!(r#"
          div {box-sizing:content-box;position:absolute;top:0;left:0;width:10px;height:4px;border:1px solid transparent;padding:1px}
          #natural { background-size:cover; background-position:center; background-repeat:no-repeat;
               background-clip:content-box; background-origin:content-box; background:blue url(Tile) }
          #single {top:8px;background:blue url(Tile) right bottom / 4px 2px no-repeat content-box}
          #missing {top:16px;background:blue url(NoSuchAsset) content-box}
          #contain {top:24px;background:blue url(Tile) center / contain no-repeat content-box}
          #cover {top:24px;left:15px;width:2px;background:blue url(Tile) right / cover no-repeat content-box}
        "#)).mount(||html!{<main><div id="natural"/><div id="single"/><div id="missing"/><div id="contain"/><div id="cover"/></main>})?;
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    for scale in [1, 2] {
        let width = 20 * scale;
        let data = gpu.render(width, 32 * scale, scale as f32)?;
        let at = |x, y| pixel(&data, width, x * scale, y * scale);
        assert_eq!(at(0, 0), g); // Border box is painted, but tiling starts at the padding edge.
        assert_eq!(at(1, 1), r);
        assert_eq!(at(2, 1), g);
        assert_eq!(at(1, 9), [0; 4]);
        assert_eq!(at(2, 10), blue);
        assert_eq!(at(8, 12), r);
        assert_eq!(at(11, 13), g);
        assert_eq!(at(2, 18), blue);
        assert_eq!(at(2, 26), blue);
        assert_eq!(at(3, 26), r);
        assert_eq!(at(17, 26), g);
    }
    Ok(())
}

#[test]
fn repeating_a_one_pixel_asset_uses_one_draw_across_the_viewport() -> silvan::Result<()> {
    let ink = [32, 64, 128, 255];
    let image = silvan::Image::from_rgba8(1, 1, ink.to_vec())?;
    let view = App::new()
        .size(128, 64)
        .font(font()?)
        .image("dot", std::sync::Arc::new(image))
        .stylesheet(css!(
            "main {width:128px;height:64px;background-image:url(dot)}"
        ))
        .mount(|| html! {<main/>})?;
    let scene = view.scene(Color([0; 4]));
    assert_eq!(
        scene
            .commands
            .iter()
            .filter(|c| matches!(c, PaintCommand::Background { .. }))
            .count(),
        1
    );
    let mut gpu = OffscreenRenderer::new(&scene)?;
    let pixels = gpu.render(128, 64, 1.)?;
    assert_eq!(gpu.last_frame.draw_calls, 1);
    assert!(pixels.as_chunks::<4>().0.iter().all(|p| *p == ink));
    Ok(())
}

#[test]
fn axis_repeats_preserve_gaps_rescale_tiles_and_honor_edge_offsets() -> silvan::Result<()> {
    let red = [255, 0, 0, 255];
    let white = [255; 4];
    let blue = [0, 0, 255, 255];
    let tile = silvan::Image::from_rgba8(3, 1, [red, white, blue].concat())?;
    let view = App::new()
        .size(11, 10)
        .font(font()?)
        .image("tile", std::sync::Arc::new(tile))
        .stylesheet(css!(
            "div { width:10px; height:2px; background:black url(tile) scroll repeat-x }
             #space { background-repeat:space no-repeat }
             #round { width:11px; background-repeat:round no-repeat; background-size:3px 1px }
             #edge { background-position:right 1px bottom 0; background-repeat:no-repeat }
             #containRound { background-size:contain; background-repeat:round no-repeat }"
        ))
        .mount(|| html! {<main><div/><div id="space"/><div id="round"/><div id="edge"/><div id="containRound"/></main>})?;
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    let frame = gpu.render(22, 20, 2.)?;
    let at = |x, y| pixel(&frame, 22, x, y);
    let black = [0, 0, 0, 255];
    assert_eq!(at(6, 0), red);
    assert_eq!(at(6, 2), black);
    assert_eq!(at(6, 4), black);
    assert_eq!(at(7, 4), red);
    assert_eq!(at(17, 8), red);
    assert_eq!(at(12, 14), red);
    assert_eq!(at(18, 14), black);
    assert_eq!(at(0, 19), red); // contain sets both sizes before horizontal rounding.
    Ok(())
}

#[test]
fn shadow_mask_matches_a_gaussian_convolution_at_two_scales() -> silvan::Result<()> {
    // Integrate the *filled* silhouette on a 1/16 CSS pixel grid. Row-prefix
    // sums make this independent reference inexpensive even in debug builds.
    let w = 22usize;
    let h = 16usize;
    let samples = 16usize;
    let mut peak = 0f64;
    for (radii, blur) in [
        ([[0, 0]; 4], 6),
        ([[6, 6]; 4], 6),
        ([[8, 8]; 4], 12),
        ([[4, 4]; 4], 2),
        ([[12, 8], [2, 6], [6, 1], [0, 0]], 6),
    ] {
        let axis = |i: usize| radii.map(|r| format!("{}px", r[i])).join(" ");
        let radius = format!("{} / {}", axis(0), axis(1));
        let style = format!(
            "position:absolute;left:2px;top:18px;width:{w}px;height:{h}px;border-radius:{radius};box-shadow:44px 0 {blur}px black"
        );
        let view = App::new()
            .size(96, 56)
            .font(font()?)
            .mount(|| html! {<main><div style={style}/></main>})?;
        let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
        let sigma = blur as f64 * 0.5;
        let density = |x: f64| {
            (-0.5 * (x / sigma).powi(2)).exp()
                / (sigma * (2. * std::f64::consts::PI).sqrt() * samples as f64)
        };
        let grid = |n: usize| (n as f64 + 0.5) / samples as f64;
        let inset = |y: f64, [rx, ry]: [usize; 2]| {
            if y >= ry as f64 {
                return 0.;
            }
            let t = 1. - y / ry as f64;
            rx as f64 * (1. - (1. - t * t).sqrt())
        };
        let rows: Vec<_> = (0..h * samples)
            .map(|j| {
                let y = grid(j);
                let left = inset(y, radii[0]).max(inset(h as f64 - y, radii[3]));
                let right = inset(y, radii[1]).max(inset(h as f64 - y, radii[2]));
                let index = |v: f64| ((v * samples as f64 - 0.5).ceil() as usize).min(w * samples);
                (index(left), index(w as f64 - right))
            })
            .collect();
        for scale in [1u32, 2] {
            let width = 96 * scale;
            let frame = gpu.render(width, 56 * scale, scale as f32)?;
            let center = |p: u32| (f64::from(p) + 0.5) / f64::from(scale);
            let mut worst = 0f64;
            let mut exceeded = false;
            for x in 26 * scale..width {
                let mut sum = vec![0.; w * samples + 1];
                for i in 0..w * samples {
                    sum[i + 1] = sum[i] + density(center(x) - 46. - grid(i));
                }
                for y in 0..56 * scale {
                    let expected = 255.
                        * rows
                            .iter()
                            .enumerate()
                            .map(|(j, &(lo, hi))| {
                                (sum[hi] - sum[lo]) * density(center(y) - 18. - grid(j))
                            })
                            .sum::<f64>();
                    let error = (f64::from(pixel(&frame, width, x, y)[3]) - expected).abs();
                    worst = worst.max(error);
                    exceeded |= error > 0.05 * expected + 1.; // One code value for RGBA8 quantization.
                }
            }
            eprintln!(
                "radius={radius}, blur={blur}, scale={scale}, maximum alpha error={worst:.2}/255"
            );
            peak = peak.max(worst);
            assert!(!exceeded, "Gaussian reference mismatch: peak {peak:.2}/255");
        }
    }
    Ok(())
}

#[test]
fn physical_divider_outline_and_asymmetric_percentage_corners() -> silvan::Result<()> {
    let view=App::new().size(60,48).font(font()?).stylesheet(css!("div{position:absolute;top:3px;left:3px;width:20px;height:16px;background:red;
        border-left:thick solid lime;outline:1px solid blue;outline-offset:1px} aside{position:absolute;left:30px;top:2px;width:24px;height:18px;overflow:hidden;border-radius:100% 0 0 0 / 100% 0 0 0} b{display:block;background:red;height:18px}
        p{position:absolute;left:2px;top:28px;width:28px;height:12px;background:blue;border-radius:100% / 200%}
        i{position:absolute;left:34px;top:28px;width:24px;height:8px;border-top:2px dashed red;border-bottom:2px dotted blue}"))
        .mount(||html!{<main><div/><aside id="corner"><b/></aside><p/><i id="dashes"/></main>})?;
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    for scale in [1, 2] {
        let width = 60 * scale;
        let frame = gpu.render(width, 48 * scale, scale as f32)?;
        let at = |x, y| pixel(&frame, width, x * scale, y * scale);
        assert_eq!(at(1, 9), [0, 0, 255, 255]);
        assert_eq!(at(5, 9), [0, 255, 0, 255]);
        assert_eq!(at(9, 9), [255, 0, 0, 255]);
        assert_eq!(at(31, 3), [0; 4]);
        assert_eq!(at(51, 7), [255, 0, 0, 255]);
        assert_eq!(at(2, 28), [0; 4]);
        assert_eq!(at(16, 28), [0, 0, 255, 255]);
        assert_eq!(at(3, 34), [0, 0, 255, 255]);
        assert_eq!(at(36, 28), [255, 0, 0, 255]);
        assert_eq!(at(42, 28), [0; 4]);
        let edges = view
            .layout
            .bounds(view.document.find_id(view.root, "dashes").unwrap())
            .unwrap();
        let bottom = (edges.y + edges.height - 1.) as u32;
        assert!(at(35, bottom)[2] > 120);
        assert_eq!(at(37, bottom), [0; 4]);
    }
    Ok(())
}

#[test]
fn replaced_image_fit_and_position_crop_at_the_content_edge() -> silvan::Result<()> {
    let r = [255, 0, 0, 255];
    let g = [0, 255, 0, 255];
    let b = [0, 0, 255, 255];
    let w = [255; 4];
    let image = silvan::Image::from_rgba8(4, 1, [r, g, b, w].concat())?;
    let view=App::new().size(28,10).font(font()?).image("strip",std::sync::Arc::new(image)).stylesheet(css!("img {position:absolute;width:8px;height:8px;top:0;background:black}
        #crop{object-fit:cover;object-position:right center} #letter{left:10px;object-fit:contain}
        #small{left:20px;object-fit:scale-down;object-position:left bottom}
        #natural,#ratio{height:auto;top:8px;aspect-ratio:auto 1/1} #ratio{left:10px;aspect-ratio:1/1}")).mount(||html!{<main><img id="crop" src="strip"/><img id="letter" src="strip"/><img id="small" src="strip"/><img id="natural" src="strip"/><img id="ratio" src="strip"/></main>})?;
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    for scale in [1, 2] {
        let height = |id| {
            view.layout
                .bounds(view.document.find_id(view.root, id).unwrap())
                .unwrap()
                .height
        };
        close(height("natural"), 2.);
        close(height("ratio"), 8.);
        let width = 28 * scale;
        let f = gpu.render(width, 10 * scale, scale as f32)?;
        let at = |x, y| pixel(&f, width, x * scale, y * scale);
        assert_eq!(at(1, 2), w);
        assert_eq!(at(8, 2), [0; 4]);
        assert_eq!(at(10, 0), [0, 0, 0, 255]);
        assert_eq!(at(10, 3), r);
        assert_eq!(at(17, 4), w);
        assert_eq!(at(20, 7), r);
        assert_eq!(at(23, 7), w);
        assert_eq!(at(24, 7), [0, 0, 0, 255]);
    }
    Ok(())
}

#[test]
fn top_left_rotation_and_transformed_containing_block_share_input_and_pixel_geometry()
-> silvan::Result<()> {
    let view=App::new().size(112,92).font(font()?).stylesheet(css!("main{width:112px;height:92px;position:relative}
        section{margin-left:45px;margin-top:10px;width:50px;height:60px;transform:matrix(1,0,0,1,0,0)}
        input{position:absolute;left:20px;top:12px;width:42px;height:18px;border:none;background:red;transform-origin:top left;transform:rotate(90deg) skewX(0deg)}"))
        .mount(||html!{<main><section id="parent"><input id="field" value="x"/></section></main>})?;
    let mut view = view;
    let field = view.document.find_id(view.root, "field").unwrap();
    let parent = view
        .layout
        .bounds(view.document.find_id(view.root, "parent").unwrap())
        .unwrap();
    let bounds = view.layout.bounds(field).unwrap();
    close(bounds.x, parent.x + 20. - 18.);
    close(bounds.y, parent.y + 12.);
    close(bounds.width, 18.);
    close(bounds.height, 42.);
    view.focus_node(field)?;
    let caret = view.ime_area().unwrap();
    assert_eq!(
        view.layout.hit_test([caret.x + 0.5, caret.y + 0.5]),
        Some(field)
    );
    let node = view
        .accessibility_tree(2.)
        .nodes
        .into_iter()
        .find(|(_, n)| n.role() == Role::TextInput)
        .unwrap()
        .1;
    close(node.bounds().unwrap().x0 as f32, bounds.x * 2.);
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    assert_eq!(
        pixel(
            &gpu.render(112, 92, 1.)?,
            112,
            (bounds.x + 2.) as u32,
            (bounds.y + 35.) as u32
        ),
        [255, 0, 0, 255]
    );
    Ok(())
}

#[test]
fn decoration_propagates_through_bidi_spans_in_both_text_providers() -> silvan::Result<()> {
    let view=App::new().size(160,42).font(font()?).stylesheet(css!("p{margin:0;color:black;font:16px / 24px sans-serif;text-decoration:underline line-through red solid 2px} span{color:blue;letter-spacing:1px}"))
        .mount(||html!{<main><p>"ab "<span>"אב"</span>" cd"<span id="atom" style="display:inline-block">"A"</span></p></main>})?;
    for mode in [TextRenderMode::Raster, TextRenderMode::Slug] {
        let list = view.layout.display_list(Color([0; 4]), mode);
        let decorations = list
            .commands
            .iter()
            .filter(|cmd| matches!(cmd, PaintCommand::FillRect(_, Color([255, 0, 0, 255]))))
            .count();
        assert!(decorations >= 6);
        let atom = view
            .layout
            .bounds(view.document.find_id(view.root, "atom").unwrap())
            .unwrap();
        assert!(!list.commands.iter().any(|c|matches!(c,PaintCommand::FillRect(r,Color([255,0,0,255])) if r.x>=atom.x && r.x<atom.x+atom.width)));
        let mut gpu = OffscreenRenderer::new(&list)?;
        let frame = gpu.render(160, 42, 1.)?;
        assert!(
            frame
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|c| **c == [255, 0, 0, 255])
                .count()
                > 30
        );
    }
    Ok(())
}

#[test]
fn layered_background_repeats_longhands_and_resolves_diagonal_and_length_stops()
-> silvan::Result<()> {
    let v=App::new().size(54,20).font(font()?).stylesheet(css!("div{position:absolute;width:24px;height:16px;
        background-image:linear-gradient(red,red),linear-gradient(blue,blue);
        background-size:6px 6px,100% 100%;background-position:right bottom,center;background-repeat:no-repeat}
        aside{position:absolute;left:28px;width:24px;height:16px;background:linear-gradient(to top right,black -4px,black 50%,white 50%,white 120%)}"))
        .mount(||html!{<main><div/><aside/></main>})?;
    let mut gpu = OffscreenRenderer::new(&v.scene(Color([0; 4])))?;
    for scale in [1, 2] {
        let w = 54 * scale;
        let f = gpu.render(w, 20 * scale, scale as f32)?;
        let at = |x, y| pixel(&f, w, x * scale, y * scale);
        assert_eq!(at(2, 2), [0, 0, 255, 255]);
        assert_eq!(at(21, 14), [255, 0, 0, 255]);
        assert_eq!(at(30, 13), [0, 0, 0, 255]);
        assert_eq!(at(49, 2), [255; 4]);
    }
    Ok(())
}
#[test]
fn inset_spread_and_shadow_layers_respect_the_box_edge_and_list_order() -> silvan::Result<()> {
    let v=App::new().size(56,32).font(font()?).stylesheet(css!("div{position:absolute;left:6px;top:6px;width:20px;height:16px;font-size:10px;background:white;
        box-shadow:inset red 0 0 0 2px,blue 2em 0 0 2px,lime 22px 0 0 3px}")).mount(||html!{<main><div/></main>})?;
    let mut gpu = OffscreenRenderer::new(&v.scene(Color([0; 4])))?;
    for scale in [1, 2] {
        let w = 56 * scale;
        let f = gpu.render(w, 32 * scale, scale as f32)?;
        let at = |x, y| pixel(&f, w, x * scale, y * scale);
        assert_eq!(at(6, 12), [255, 0, 0, 255]);
        assert_eq!(at(11, 13), [255; 4]);
        assert_eq!(at(35, 12), [0, 0, 255, 255]);
        assert_eq!(at(49, 12), [0, 255, 0, 255]);
    }
    Ok(())
}
#[test]
fn text_shadow_uses_the_selected_glyph_provider_mask_and_blurs_its_edges() -> silvan::Result<()> {
    let v = App::new()
        .size(80, 34)
        .font(font()?)
        .stylesheet(css!(
            "p{font:20px / 24px sans-serif;color:black;text-shadow:32px 0 3px red, 0 0 blue}"
        ))
        .mount(|| html! {<p>"H"</p>})?;
    for mode in [TextRenderMode::Raster, TextRenderMode::Slug] {
        let mut gpu = OffscreenRenderer::new(&v.layout.display_list(Color([0; 4]), mode))?;
        for scale in [1, 2] {
            let w = 80 * scale;
            let f = gpu.render(w, 34 * scale, scale as f32)?;
            let mut soft = 0;
            let mut ink = 0;
            for y in 0..34 * scale {
                for x in 26 * scale..56 * scale {
                    let c = pixel(&f, w, x, y);
                    if c[0] > 0 && c[2] == 0 {
                        ink += 1;
                        if (4..150).contains(&c[3]) {
                            soft += 1;
                        }
                    }
                }
            }
            assert!(ink > 40 && soft > 15, "{mode:?} {scale}: {ink}, {soft}");
        }
    }
    Ok(())
}

#[test]
fn text_shadow_lists_paint_each_layer_behind_the_whole_text_node() -> silvan::Result<()> {
    let view = App::new()
        .font(font()?)
        .stylesheet(css!("p{text-shadow:2px 0 red,4px 0 blue}"))
        .mount(|| html! {<p>"a b"</p>})?;
    let list = view.scene(Color([0; 4]));
    let sequence: Vec<_> = list
        .commands
        .iter()
        .filter_map(|cmd| match cmd {
            PaintCommand::GlyphShadow { color, .. } => Some(if color.0[2] == 255 { 0 } else { 1 }),
            PaintCommand::DrawGlyphRun { .. } => Some(2),
            _ => None,
        })
        .collect();
    assert!(
        sequence.len() >= 6
            && sequence.contains(&0)
            && sequence.contains(&1)
            && sequence.contains(&2)
    );
    assert!(sequence.is_sorted(), "{sequence:?}");
    Ok(())
}

#[test]
fn translucent_layers_use_their_rounded_clips_and_length_stops_extend_the_axis()
-> silvan::Result<()> {
    let view=App::new().size(50,24).font(font()?).stylesheet(css!("section{position:absolute;width:24px;height:24px;
        box-sizing:border-box;border:2px solid transparent;padding:4px;border-radius:8px;
        background:linear-gradient(#ff000080,#ff000080) content-box,linear-gradient(#0000ff80,#0000ff80) padding-box white;
        background-clip:content-box,padding-box,border-box}
        aside{position:absolute;left:28px;width:20px;height:8px;background:linear-gradient(to right,black -10px,white 30px)}"))
        .mount(||html!{<main><section/><aside/></main>})?;
    let mut gpu = OffscreenRenderer::new(&view.scene(Color([0; 4])))?;
    for scale in [1, 2] {
        let w = 50 * scale;
        let frame = gpu.render(w, 24 * scale, scale as f32)?;
        let at = |x, y| pixel(&frame, w, x * scale, y * scale);
        for (x, y, color) in [
            (0, 0, [0; 4]),
            (1, 12, [0; 4]),
            (3, 12, [187, 187, 255, 255]),
            (12, 12, [225, 136, 187, 255]),
        ] {
            let got = at(x, y);
            assert!(
                got.iter().zip(color).all(|(a, b)| a.abs_diff(b) <= 2),
                "{x} {y}: {got:?}"
            );
        }
        for x in [0, 9, 19] {
            let expected = ((x as f32 + 0.5 / scale as f32 + 10.) * 255. / 40.).round() as u8;
            let got = at(x + 28, 3);
            assert!(
                got[..3].iter().all(|v| v.abs_diff(expected) <= 2),
                "{scale} {x}: {got:?}"
            );
        }
    }
    Ok(())
}

#[test]
fn unblurred_text_shadow_reproduces_glyph_alpha_including_its_counter() -> silvan::Result<()> {
    let view = App::new()
        .size(68, 32)
        .font(font()?)
        .stylesheet(css!(
            "p{font:24px / 28px sans-serif;color:black;text-shadow:34px 0 red}"
        ))
        .mount(|| html! {<p>"O"</p>})?;
    for mode in [TextRenderMode::Raster, TextRenderMode::Slug] {
        let mut renderer = OffscreenRenderer::new(&view.layout.display_list(Color([0; 4]), mode))?;
        for scale in [1, 2] {
            let w = 68 * scale;
            let frame = renderer.render(w, 32 * scale, scale as f32)?;
            let mut ink = 0;
            let mut holes = 0;
            for y in 0..32 * scale {
                let mut row = Vec::new();
                for x in 0..30 * scale {
                    let alpha = pixel(&frame, w, x, y)[3];
                    let shadow = pixel(&frame, w, x + 34 * scale, y);
                    assert!(alpha.abs_diff(shadow[3]) <= 1, "{mode:?} at {x},{y}");
                    if alpha > 128 {
                        ink += 1;
                        assert!(shadow[0] > 0 && shadow[1] == 0 && shadow[2] == 0);
                    }
                    row.push(alpha);
                }
                if let (Some(left), Some(right)) = (
                    row.iter().position(|a| *a > 128),
                    row.iter().rposition(|a| *a > 128),
                ) {
                    holes += row[left..=right].iter().filter(|a| **a == 0).count();
                }
            }
            assert!(ink > 20 && holes > 5);
        }
    }
    Ok(())
}

#[test]
fn p4_logical_borders_match_physical_edges_and_corners() -> silvan::Result<()> {
    let rtl = signal(false);
    let read = rtl.clone();
    let sheet=css!("section{box-sizing:border-box;width:80px;height:40px;background:white}
        .rtl{direction:rtl}
        #a{border-inline:1px solid blue;border-inline-width:3px 5px;border-inline-color:red blue;
           border-block:2px solid green;border-block-end-width:4px;
           border-inline-start:3px solid red!important;border-left:5px solid blue;
           border-start-start-radius:14px 9px;border-end-end-radius:8px}
        #b{border:solid green;border-width:2px 5px 4px 3px;border-left-color:red;border-right-color:blue;
           border-radius:14px 0 8px 0 / 9px 0 8px 0}
        .rtl #b{border-left:5px solid blue;border-right:3px solid red;
           border-radius:0 14px 0 8px / 0 9px 0 8px}");
    let mut view=App::new().size(80,80).font(font()?).stylesheet(sheet)
        .mount(||html!{<main class={move||if read.get(){"rtl"}else{""}}><section id="a"><div/></section><section id="b"><div/></section></main>})?;
    for reversed in [false, true] {
        rtl.set(reversed);
        view.refresh()?;
        for name in ["a", "b"] {
            let id = view.document.find_id(view.root, name).unwrap();
            let inner = view
                .layout
                .bounds(view.document.node(id).unwrap().children()[0])
                .unwrap();
            close(inner.x, if reversed { 5. } else { 3. });
            close(inner.width, 72.);
        }
        let scene = view
            .layout
            .display_list(Color([0; 4]), TextRenderMode::Raster);
        let mut gpu = OffscreenRenderer::new(&scene)?;
        for scale in [1, 2] {
            gpu.set_scene_at_scale(&scene, scale as f32)?;
            let data = gpu.render(80 * scale, 80 * scale, scale as f32)?;
            let (logical, physical) = data.split_at(data.len() / 2);
            assert!(logical == physical, "RTL={reversed}, scale={scale}");
        }
    }
    Ok(())
}
