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
        #tile {width:40px;height:32px;border-radius:10px;background-image:url("Tile");border:3px solid red;}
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
            [188, 0, 188, 255]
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
    assert_eq!(view.layout.bounds(edit).unwrap(), midpoint);
    assert!(view.advance_animations_at(ms(125))?);
    close(view.layout.bounds(edit).unwrap().x, start.x + 20.);
    gpu.set_scene(
        &view
            .layout
            .display_list(Color([0; 4]), TextRenderMode::Slug),
    )?;
    let p = pixel(&gpu.render(128, 48, 1.)?, 128, 48, 15);
    assert!(p[0].abs_diff(225) <= 1 && p[2].abs_diff(137) <= 1, "{p:?}");
    assert!(view.advance_animations_at(ms(175))?);
    assert_eq!(view.layout.bounds(edit).unwrap(), start);
    assert!(!view.advance_animations_at(ms(176))?);
    Ok(())
}
