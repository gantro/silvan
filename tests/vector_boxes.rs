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
