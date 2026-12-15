use super::*;
#[path = "layers.rs"]
mod layers;
#[path = "surfaces.rs"]
mod surfaces;
use silvan::{DisplayList, OffscreenRenderer, PaintCommand};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const CLEAR: Color = Color([0; 4]);
const RED: Color = Color([255, 0, 0, 255]);
const BLUE: Color = Color([0, 0, 255, 255]);
const WHITE: Color = Color([255; 4]);
fn pixel(data: &[u8], width: usize, x: usize, y: usize) -> [u8; 4] {
    data[(width * y + x) * 4..(width * y + x + 1) * 4]
        .try_into()
        .unwrap()
}
fn near(actual: [u8; 4], expected: [u8; 4]) {
    assert!(
        actual
            .into_iter()
            .zip(expected)
            .all(|(a, b)| a.abs_diff(b) <= 2),
        "{actual:?} differs from {expected:?}"
    );
}
fn gradient(start: [f32; 2], end: [f32; 2], stops: &[(f32, Color)]) -> LinearGradient {
    LinearGradient::new(
        start,
        end,
        stops
            .iter()
            .map(|&(offset, color)| ColorStop { offset, color })
            .collect(),
    )
    .unwrap()
}

#[test]
fn gradients_interpolate_premultiplied_linear_color_and_keep_hard_edges() -> Result {
    let mut c = Canvas::new();
    let paint = gradient(
        [2.5, 0.],
        [10.5, 0.],
        &[(0., Color([0, 0, 255, 0])), (1., RED)],
    );
    c.fill_rect(Rect::new(0., 0., 14., 4.), paint);
    let hard = gradient(
        [0.5, 0.],
        [12.5, 0.],
        &[(0., RED), (0.5, RED), (0.5, BLUE), (1., BLUE)],
    );
    c.transformed(Affine::translate((0., 4.)), |c| {
        c.fill_rect(Rect::new(0., 0., 14., 4.), hard)
    });
    let mut gpu = OffscreenRenderer::new(&c.display_list(CLEAR))?;
    let p = gpu.render(14, 8, 1.)?;
    near(pixel(&p, 14, 1, 1), [0; 4]);
    near(pixel(&p, 14, 6, 1), [188, 0, 0, 128]);
    near(pixel(&p, 14, 13, 1), RED.0);
    near(pixel(&p, 14, 5, 6), RED.0);
    near(pixel(&p, 14, 6, 6), BLUE.0);
    Ok(())
}

#[test]
fn transformed_path_samples_gradient_in_local_coordinates() -> Result {
    let path = fill_path(&BezPath::from_svg("M0 0 H10 V6 H0 Z")?, FillRule::NonZero)?;
    let ink = gradient([2.5, 0.], [8.5, 0.], &[(0., RED), (1., BLUE)]);
    let mut canvas = Canvas::new();
    let quarter_turn = Affine::new([0., 1., -1., 0., 10., 2.]);
    canvas.transformed(quarter_turn, |c| c.fill(&path, ink));
    let mut gpu = OffscreenRenderer::new(&canvas.display_list(CLEAR))?;
    let pixels = gpu.render(12, 14, 1.)?;
    near(pixel(&pixels, 12, 6, 4), RED.0);
    near(pixel(&pixels, 12, 6, 7), [188, 0, 188, 255]);
    near(pixel(&pixels, 12, 6, 10), BLUE.0);
    Ok(())
}

#[cfg(feature = "macros")]
#[test]
fn css_opacity_transitions_isolate_descendants_and_stop_scheduling() -> Result {
    use silvan::{
        Cascade, Document, Font, Interaction, LayoutTree, TextRenderMode, css, html, signal,
    };
    let dim = signal(false);
    let read = dim.clone();
    let mut doc = Document::new();
    let root = doc.mount(html! {
        <main><section class={move || if read.get() { "dim" } else { "" }}><span/><b/></section></main>
    });
    let styles = css!(
        "section { position:relative;width:12px;height:8px;transition:opacity 100ms linear;} .dim{opacity:50%} span,b{position:absolute;top:0;width:8px;height:8px;} span{left:0;background:red;} b{left:4px;background:blue;}"
    );
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut layout = LayoutTree::new(Cascade::new(&[], &[styles]), font);
    let ms = std::time::Duration::from_millis;
    layout.update_at(&doc, root, [12., 8.], Interaction::default(), ms(0))?;
    let mut gpu = OffscreenRenderer::new(&layout.display_list(CLEAR, TextRenderMode::Slug))?;
    dim.set(true);
    doc.flush();
    assert!(!layout.update_at(&doc, root, [12., 8.], Interaction::default(), ms(10))?);
    assert!(layout.advance_animations_at(ms(60)));
    gpu.set_scene(&layout.display_list(CLEAR, TextRenderMode::Slug))?;
    let p = gpu.render(12, 8, 1.)?;
    near(pixel(&p, 12, 1, 3), [225, 0, 0, 191]);
    near(pixel(&p, 12, 6, 3), [0, 0, 225, 191]);
    near(pixel(&p, 12, 10, 3), [0, 0, 225, 191]);
    dim.set(false);
    doc.flush();
    layout.update_at(&doc, root, [12., 8.], Interaction::default(), ms(60))?;
    assert!(layout.advance_animations_at(ms(85)));
    gpu.set_scene(&layout.display_list(CLEAR, TextRenderMode::Slug))?;
    near(pixel(&gpu.render(12, 8, 1.)?, 12, 6, 3), [0, 0, 240, 223]);
    assert!(layout.advance_animations_at(ms(110)));
    assert!(!layout.advance_animations_at(ms(111)));
    gpu.set_scene(&layout.display_list(CLEAR, TextRenderMode::Slug))?;
    near(pixel(&gpu.render(12, 8, 1.)?, 12, 6, 3), BLUE.0);
    Ok(())
}
#[test]
fn nested_layers_apply_opacity_once_and_preserve_clips_order_and_resize() -> Result {
    let mut c = Canvas::new();
    c.layer(0.5, |c| {
        c.fill_rect(Rect::new(1., 1., 6., 6.), RED);
        c.fill_rect(Rect::new(4., 1., 6., 6.), BLUE);
        c.layer(0.5, |c| c.fill_rect(Rect::new(11., 1., 2., 6.), WHITE));
    });
    c.clipped(ClipShape::Rect(Rect::new(3., 3., 2., 2.)), |c| {
        c.layer(1., |c| c.fill_rect(Rect::new(0., 0., 14., 8.), WHITE))
    });
    c.fill_rect(Rect::new(0., 0., 1., 1.), RED);
    let mut gpu = OffscreenRenderer::new(&c.display_list(CLEAR))?;
    for scale in [1, 2, 1] {
        let w = 14 * scale;
        let p = gpu.render(w as u32, (8 * scale) as u32, scale as f32)?;
        let at = |x, y| pixel(&p, w, x * scale, y * scale);
        near(at(2, 2), [188, 0, 0, 128]);
        near(at(5, 2), [0, 0, 188, 128]);
        near(at(9, 2), [0, 0, 188, 128]);
        near(at(12, 3), [137, 137, 137, 64]);
        near(at(4, 4), WHITE.0);
        near(at(0, 0), RED.0);
        near(at(13, 7), [0; 4]);
    }
    Ok(())
}
#[test]
fn transformed_path_clips_and_repaints_reuse_uploaded_geometry() -> Result {
    let path = fill_path(
        &BezPath::from_svg("M-6 -6 H6 V6 H-6 Z M-2 -2 H2 V2 H-2 Z")?,
        FillRule::EvenOdd,
    )?;
    let tile = |color| {
        let mut c = Canvas::new();
        c.fill(&path, color);
        c.finish()
    };
    let transform = Affine::translate((12., 12.)) * Affine::rotate(std::f64::consts::FRAC_PI_4);
    let scene = |color| {
        let mut c = Canvas::new();
        c.draw(transform, tile(color));
        c.transformed(Affine::translate((36., 12.)), |c| {
            c.clipped(ClipShape::Path(path.clone()), |c| {
                c.fill_rect(Rect::new(-12., -12., 24., 24.), BLUE)
            })
        });
        c.transformed(
            Affine::translate((12., 32.)) * Affine::rotate(std::f64::consts::FRAC_PI_4),
            |c| {
                c.clipped(ClipShape::Rect(Rect::new(-4., -4., 8., 8.)), |c| {
                    c.fill_rect(Rect::new(-10., -10., 20., 20.), WHITE)
                })
            },
        );
        c.display_list(CLEAR)
    };
    let mut gpu = OffscreenRenderer::new(&scene(RED))?;
    let uploads = gpu.glyph_cache_stats().slug_uploads;
    assert_eq!(uploads, 1);
    for (s, color) in [(1, RED), (2, WHITE)] {
        gpu.set_scene(&scene(color))?;
        let width = 48 * s;
        let p = gpu.render(width as u32, (40 * s) as u32, s as f32)?;
        let at = |x, y| pixel(&p, width, x * s, y * s);
        near(at(12, 12), [0; 4]);
        near(at(17, 12), color.0);
        near(at(18, 18), [0; 4]);
        near(at(36, 12), [0; 4]);
        near(at(40, 12), BLUE.0);
        near(at(44, 12), [0; 4]);
        near(at(12, 32), WHITE.0);
        near(at(16, 36), [0; 4]);
        assert_eq!(gpu.glyph_cache_stats().slug_uploads, uploads);
    }
    Ok(())
}
#[test]
fn external_view_stays_live_and_is_recreated_per_device() -> Result {
    let created = Rc::new(Cell::new(0));
    let counter = created.clone();
    let live = Rc::new(RefCell::new(None));
    let writer = live.clone();
    let mut textures = ExternalTextures::new();
    let id = textures.register(TextureAlpha::Premultiplied, move |device, queue| {
        counter.set(counter.get() + 1);
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            tex.as_image_copy(),
            &[188, 0, 0, 128],
            Default::default(),
            tex.size(),
        );
        let view = tex.create_view(&Default::default());
        *writer.borrow_mut() = Some((queue.clone(), tex));
        Ok(view)
    });
    let mut c = Canvas::new();
    c.layer(0.5, |c| c.texture(Rect::new(1., 1., 3., 3.), id));
    let scene = c.display_list(CLEAR);
    assert!(OffscreenRenderer::new(&scene).is_err());
    let mut gpu = OffscreenRenderer::with_textures(&scene, &textures)?;
    near(pixel(&gpu.render(6, 6, 1.)?, 6, 2, 2), [137, 0, 0, 64]);
    {
        let write = live.borrow();
        let (queue, tex) = write.as_ref().unwrap();
        queue.write_texture(tex.as_image_copy(), &BLUE.0, Default::default(), tex.size());
    }
    near(pixel(&gpu.render(6, 6, 1.)?, 6, 2, 2), [0, 0, 188, 128]);
    let invalid = DisplayList {
        clear: CLEAR,
        commands: vec![PaintCommand::Group(
            CanvasGroup::Layer { opacity: f32::NAN },
            vec![].into(),
        )],
    };
    assert!(gpu.set_scene(&invalid).is_err());
    near(pixel(&gpu.render(6, 6, 1.)?, 6, 2, 2), [0, 0, 188, 128]);
    assert_eq!(created.get(), 1);
    let mut second = OffscreenRenderer::with_textures(&scene, &textures)?;
    assert_eq!(created.get(), 2);
    near(pixel(&second.render(6, 6, 1.)?, 6, 2, 2), [137, 0, 0, 64]);
    Ok(())
}

#[test]
fn embedded_passes_preserve_native_renderer_thread_traits() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<GpuSurface>();
    assert_send_sync::<OffscreenRenderer>();
}

#[test]
fn embedded_pass_runs_once_per_revision_and_device_before_sampling() -> Result {
    use std::sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    };
    let calls = Arc::new(AtomicUsize::new(0));
    let count = calls.clone();
    let sizes = Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = sizes.clone();
    let mut textures = ExternalTextures::new();
    let surface = textures.register_surface([8, 8], TextureAlpha::Straight, move |_, format| {
        assert_eq!(format, wgpu::TextureFormat::Rgba8UnormSrgb);
        let count = count.clone();
        let log = log.clone();
        let mut first = true;
        Ok(
            move |_: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder, view: &wgpu::TextureView| {
                count.fetch_add(1, Ordering::Relaxed);
                log.lock()
                    .unwrap()
                    .push([view.texture().width(), view.texture().height()]);
                let color = if first {
                    wgpu::Color::RED
                } else {
                    wgpu::Color::BLUE
                };
                first = false;
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(color),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
            },
        )
    });
    let mut c = Canvas::new();
    c.texture(Rect::new(0., 0., 4., 4.), surface.id());
    c.texture(Rect::new(4., 0., 4., 4.), surface.id());
    c.fill_rect(Rect::new(3., 0., 2., 4.), WHITE);
    let scene = c.display_list(CLEAR);
    let mut clipped = Canvas::new();
    clipped.clipped(ClipShape::Rect(Rect::new(0., 0., 4., 4.)), |c| {
        c.texture(Rect::new(4., 0., 4., 4.), surface.id());
    });
    let clipped = clipped.display_list(CLEAR);
    let mut a = OffscreenRenderer::profiled_with_textures(&clipped, &textures)?;
    a.render(8, 4, 1.)?;
    assert_eq!(calls.load(Ordering::Relaxed), 0);
    a.set_scene(&scene)?;
    for _ in 0..2 {
        let pixels = a.render(8, 4, 1.)?;
        near(pixel(&pixels, 8, 1, 2), RED.0);
        near(pixel(&pixels, 8, 3, 2), WHITE.0);
        near(pixel(&pixels, 8, 6, 2), RED.0);
    }
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    let mut b = OffscreenRenderer::with_textures(&scene, &textures)?;
    near(pixel(&b.render(8, 4, 1.)?, 8, 6, 2), RED.0);
    surface.invalidate();
    surface.clone().invalidate();
    near(pixel(&a.render(16, 8, 2.)?, 16, 12, 4), BLUE.0);
    near(pixel(&b.render(8, 4, 1.)?, 8, 1, 2), BLUE.0);
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    assert_eq!(*sizes.lock().unwrap(), [[8, 8]; 4]);
    surface.resize([14, 9])?;
    near(pixel(&a.render(16, 8, 2.)?, 16, 12, 4), BLUE.0);
    near(pixel(&b.render(8, 4, 1.)?, 8, 1, 2), BLUE.0);
    surface.fit_to_canvas();
    a.render(16, 8, 2.)?;
    b.render(8, 4, 1.)?;
    assert_eq!(
        &sizes.lock().unwrap()[4..],
        [[14, 9], [14, 9], [8, 8], [4, 4]]
    );
    Ok(())
}
