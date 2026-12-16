use super::*;
use std::sync::{Arc, Mutex};

// A blue target with one red texel column. Stretching an old target will
// either widen the line or contaminate the neighboring pixels.
#[derive(Clone, Default)]
struct Probe {
    devices: Rc<Cell<usize>>,
    draws: Arc<Mutex<Vec<[u32; 2]>>>,
}

impl Probe {
    fn register(&self, registry: &mut ExternalTextures) -> GpuSurface {
        let probe = self.clone();
        registry.register_resizable_surface(TextureAlpha::Straight, move |device, format| {
            probe.devices.set(probe.devices.get() + 1);
            let draws = probe.draws.clone();
            let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                label: Some("one physical pixel"),
                source: wgpu::ShaderSource::Wgsl(
                    r#"
                    @vertex fn vertex(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f {
                        let p = array(vec2f(-1., -1.), vec2f(3., -1.), vec2f(-1., 3.));
                        return vec4f(p[i], 0., 1.);
                    }
                    @fragment fn fragment() -> @location(0) vec4f {
                        return vec4f(1., 0., 0., 1.);
                    }
                "#
                    .into(),
                ),
            });
            let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: None,
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: None,
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            });
            Ok(
                move |_: &wgpu::Queue,
                      encoder: &mut wgpu::CommandEncoder,
                      view: &wgpu::TextureView,
                      size: [u32; 2]| {
                    assert_eq!(size, [view.texture().width(), view.texture().height()]);
                    draws.lock().unwrap().push(size);
                    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color::BLUE),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                    pass.set_pipeline(&pipeline);
                    pass.set_scissor_rect(size[0] / 2, 0, 1, size[1]);
                    pass.draw(0..3, 0..1);
                },
            )
        })
    }
}

fn edge(pixels: &[u8], stride: usize, width: usize) {
    for x in 0..width {
        near(
            pixel(pixels, stride, x, 4),
            if x == width / 2 { RED.0 } else { BLUE.0 },
        );
    }
}

#[test]
fn retained_scene_resizes_coalesce_and_recover_without_a_new_id() -> Result {
    let probe = Probe::default();
    let mut registry = ExternalTextures::new();
    let surface = probe.register(&mut registry);
    let handle = surface.clone();
    let id = surface.id();
    let mut c = Canvas::new();
    c.texture(Rect::new(0., 0., 24., 8.), id);
    let scene = c.display_list(CLEAR);
    let mut gpu = OffscreenRenderer::with_textures(&scene, &registry)?;
    edge(&gpu.render(24, 8, 1.)?, 24, 24);
    assert!(handle.resize([32, 12])?);
    assert!(surface.resize([48, 16])?);
    assert!(!handle.resize([48, 16])?);
    assert!(handle.resize([0, 12]).is_err());
    edge(&gpu.render(48, 16, 2.)?, 48, 48);
    gpu.render(24, 8, 1.)?; // Fixed until the caller re-enables automatic sizing.
    assert_eq!(*probe.draws.lock().unwrap(), [[24, 8], [48, 16]]);
    assert!(surface.resize([u32::MAX, 8])?);
    assert!(gpu.render(24, 8, 1.).is_err());
    assert!(handle.fit_to_canvas());
    assert!(!surface.fit_to_canvas());
    edge(&gpu.render(24, 8, 1.)?, 24, 24);
    assert_eq!(surface.id(), id);
    assert_eq!(probe.devices.get(), 1);
    assert_eq!(*probe.draws.lock().unwrap(), [[24, 8], [48, 16], [24, 8]]);
    Ok(())
}

#[test]
fn repeated_instances_share_transformed_extent_and_skip_fully_clipped_draws() -> Result {
    let probe = Probe::default();
    let mut registry = ExternalTextures::new();
    let surface = probe.register(&mut registry);
    let mut c = Canvas::new();
    c.clipped(ClipShape::Rect(Rect::new(0., 0., 2., 2.)), |c| {
        c.texture(Rect::new(10., 0., 200., 200.), surface.id());
    });
    let mut gpu = OffscreenRenderer::with_textures(&c.display_list(CLEAR), &registry)?;
    gpu.render(40, 40, 1.)?;
    assert!(probe.draws.lock().unwrap().is_empty());
    let mut c = Canvas::new();
    c.clipped(ClipShape::Rect(Rect::new(0., 0., 3., 3.)), |c| {
        c.texture(Rect::new(0., 0., 7., 18.), surface.id());
    });
    c.transformed(Affine::new([0., 2., -3., 0., 20., 0.]), |c| {
        c.texture(Rect::new(0., 0., 10., 4.), surface.id());
    });
    gpu.set_scene(&c.display_list(CLEAR))?;
    gpu.render(40, 40, 1.5)?;
    gpu.render(40, 40, 1.5)?;
    assert_eq!(*probe.draws.lock().unwrap(), [[30, 27]]);
    Ok(())
}

#[cfg(feature = "macros")]
#[test]
fn splitter_scale_and_recreated_device_keep_the_edge_and_canvas_pick_aligned() -> Result {
    use silvan::{App, Font, InputEvent, MouseButton, Pointer, PointerPhase::*, html, signal};
    let probe = Probe::default();
    let mut registry = ExternalTextures::new();
    let surface = probe.register(&mut registry);
    let id = surface.id();
    let width = signal(40u32);
    let drag = width.clone();
    let picked = Rc::new(Cell::new(None));
    let hit = picked.clone();
    let mut view = App::new()
        .size(128, 48)
        .font(Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?)
        .mount(|| {
            html! {
                <main style="display:flex;width:128px;height:32px">
                    <canvas id="viewport" width="100" height="40"
                        style={move || format!("width:{}px;height:32px", width.get())}
                        on:pointerdown={move |e| hit.set(e.canvas_position())}/>
                    <div id="splitter" style="width:4px;height:32px"
                        on:pointermove={move |e| if e.button_held(MouseButton::Primary) {
                            drag.set(e.position().unwrap()[0] as u32 - 2);
                        }}/>
                </main>
            }
        })?;
    let canvas = view.document.find_id(view.root, "viewport").unwrap();
    let splitter = view.document.find_id(view.root, "splitter").unwrap();
    let mut drawing = Canvas::new();
    drawing.texture(Rect::new(0., 0., 100., 40.), id);
    view.layout
        .set_canvas(&view.document, canvas, drawing.finish())?;
    let mut gpu = OffscreenRenderer::with_textures(&view.scene(CLEAR), &registry)?;
    eprintln!(
        "Surface resize on {:?} {}",
        gpu.adapter_info().backend,
        gpu.adapter_info().name
    );
    let mouse = |phase, x| InputEvent::Pointer {
        pointer: Pointer::Mouse,
        phase,
        position: [x, 16.],
    };
    let check = |gpu: &mut OffscreenRenderer,
                 view: &silvan::InputView<'_>,
                 width: u32,
                 scale: u32|
     -> Result {
        let pixels = gpu.render(128 * scale, 48 * scale, scale as f32)?;
        edge(&pixels, (128 * scale) as usize, (width * scale) as usize);
        let point = [width as f32 / 2., 16.];
        assert_eq!(view.layout.hit_test(point), Some(canvas));
        let [x, y] = view.layout.canvas_point(canvas, point).unwrap();
        assert!((x - 50.).abs() < 0.001 && (y - 20.).abs() < 0.001);
        Ok(())
    };
    check(&mut gpu, &view, 40, 1)?;
    view.handle(mouse(Down, 42.))?;
    assert_eq!(view.captured(), Some(splitter));
    for width in [72, 56] {
        view.handle(mouse(Move, width as f32 + 2.))?;
        gpu.set_scene(&view.scene(CLEAR))?;
        check(&mut gpu, &view, width, 1)?;
    }
    view.handle(mouse(Up, 58.))?;
    // A scale-only change must work on the retained scene without set_scene.
    check(&mut gpu, &view, 56, 2)?;
    assert_eq!(probe.devices.get(), 1);
    drop(gpu);
    let mut recovered = OffscreenRenderer::with_textures(&view.scene(CLEAR), &registry)?;
    check(&mut recovered, &view, 56, 2)?;
    assert_eq!(probe.devices.get(), 2);
    assert_eq!(surface.id(), id);
    assert_eq!(
        *probe.draws.lock().unwrap(),
        [[40, 32], [72, 32], [56, 32], [112, 64], [112, 64]]
    );
    view.handle(mouse(Down, 28.))?;
    view.handle(mouse(Up, 28.))?;
    let [x, y] = picked.get().unwrap();
    assert!((x - 50.).abs() < 0.001 && (y - 20.).abs() < 0.001);
    Ok(())
}

#[test]
fn worker_burst_and_retirement_release_factories_and_each_devices_bindings() -> Result {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let mut registry = ExternalTextures::new();
    let owner = registry.clone();
    let cpu = Rc::new(());
    let factory = Rc::downgrade(&cpu);
    let binding = Arc::new(());
    let resources = Arc::downgrade(&binding);
    let calls = Arc::new(AtomicUsize::new(0));
    let draws = calls.clone();
    let surface = registry.register_resizable_surface(TextureAlpha::Straight, move |_, _| {
        let _factory_guard = &cpu;
        let (guard, draws) = (binding.clone(), draws.clone());
        Ok(
            move |_: &wgpu::Queue,
                  encoder: &mut wgpu::CommandEncoder,
                  target: &wgpu::TextureView,
                  size| {
                let _binding_guard = &guard;
                assert_eq!(size, [16, 8]);
                draws.fetch_add(1, Ordering::Relaxed);
                let _pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::RED),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    ..Default::default()
                });
            },
        )
    });
    let id = surface.id();
    let mut c = Canvas::new();
    for x in [0., 16.] {
        c.texture(Rect::new(x, 0., 16., 8.), id);
    }
    let scene = c.display_list(CLEAR);
    let mut a = OffscreenRenderer::with_textures(&scene, &registry)?;
    let mut b = OffscreenRenderer::with_textures(&scene, &registry)?;
    assert_eq!(resources.strong_count(), 3);
    for gpu in [&mut a, &mut b] {
        gpu.render(32, 8, 1.)?;
    }
    let worker = surface.clone();
    std::thread::spawn(move || {
        for _ in 0..480 {
            worker.try_invalidate().unwrap();
        }
    })
    .join()
    .unwrap();
    surface.resize([u32::MAX, 20])?;
    let Err(silvan::Error::Render(err)) = a.render(32, 8, 1.) else {
        panic!("expected oversized request")
    };
    let rejection = err.downcast::<SurfaceSizeError>()?;
    assert_eq!((rejection.id, rejection.size), (id, [u32::MAX, 20]));
    assert!(rejection.limit < u32::MAX);
    assert_eq!(calls.load(Ordering::Relaxed), 2);
    surface.resize([16, 8])?;
    for gpu in [&mut a, &mut b] {
        let pixels = gpu.render(32, 8, 1.)?;
        for x in [0, 31] {
            near(pixel(&pixels, 32, x, 4), RED.0);
        }
        gpu.render(32, 8, 1.)?;
    }
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    assert!(owner.unregister(id));
    assert!(!registry.unregister(id));
    assert!(!surface.is_registered());
    assert!(matches!(
        surface.try_invalidate(),
        Err(silvan::Error::Rejected(silvan::RequestError::Closed))
    ));
    assert!(surface.resize([8, 8]).is_err());
    assert!(!surface.fit_to_canvas());
    surface.invalidate();
    assert!(factory.upgrade().is_none());
    assert_eq!(resources.strong_count(), 2);
    a.collect_retired_textures();
    assert_eq!(resources.strong_count(), 1);
    assert!(b.render(32, 8, 1.).is_err());
    assert!(resources.upgrade().is_none());
    assert!(a.render(32, 8, 1.).is_err());
    assert!(a.set_scene(&scene).is_err());
    assert!(OffscreenRenderer::with_textures(&scene, &registry).is_err());
    let next = Probe::default().register(&mut registry);
    assert_ne!(id, next.id());
    a.set_scene(&Canvas::new().display_list(BLUE))?;
    near(pixel(&a.render(4, 4, 1.)?, 4, 2, 2), BLUE.0);
    assert_eq!(calls.load(Ordering::Relaxed), 4);
    Ok(())
}

#[test]
fn late_bindings_are_independent_transactional_and_retire_during_creation() -> Result {
    let mut registry = ExternalTextures::new();
    let blank = Canvas::new().display_list(BLUE);
    let mut a = OffscreenRenderer::with_textures(&blank, &registry)?;
    let mut b = OffscreenRenderer::with_textures(&blank, &registry)?;
    let probe = Probe::default();
    let surface = probe.register(&mut registry);
    let scene = |id| {
        let mut canvas = Canvas::new();
        canvas.texture(Rect::new(0., 0., 16., 8.), id);
        canvas.display_list(CLEAR)
    };
    let good = scene(surface.id());
    assert_eq!(a.texture_status(surface.id()), TextureStatus::Pending);
    assert!(a.set_scene(&good).is_err());
    assert!(a.sync_textures(&ExternalTextures::new()).is_err());
    a.sync_textures(&registry.clone())?;
    a.set_scene(&good)?;
    assert_eq!(b.texture_status(surface.id()), TextureStatus::Pending);
    assert_eq!(a.texture_status(surface.id()), TextureStatus::Ready);
    edge(&a.render(16, 8, 1.)?, 16, 16);

    // A device-specific failure must not poison the previous prepared scene
    // or the same registration on another device.
    let attempts = Rc::new(Cell::new(0));
    let calls = attempts.clone();
    let bad = registry.register(TextureAlpha::Straight, move |device, _| {
        calls.set(calls.get() + 1);
        if calls.get() == 1 {
            return Err("injected".into());
        }
        Ok(device
            .create_texture(&wgpu::TextureDescriptor {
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
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
                texture_binding_view_dimension: None,
            })
            .create_view(&Default::default()))
    });
    let closing = Rc::new(Cell::new(None));
    let own = closing.clone();
    let owner = registry.clone();
    let retired = registry.register_surface([16, 8], TextureAlpha::Straight, move |_, _| {
        assert!(owner.unregister(own.get().unwrap()));
        Ok(
            |_: &wgpu::Queue, _: &mut wgpu::CommandEncoder, _: &wgpu::TextureView| {
                panic!("retired")
            },
        )
    });
    closing.set(Some(retired.id()));
    a.sync_textures(&registry)?;
    a.sync_textures(&registry)?;
    assert_eq!(attempts.get(), 1);
    assert_eq!(
        a.texture_status(bad),
        TextureStatus::Rejected("injected".into())
    );
    assert_eq!(a.texture_status(retired.id()), TextureStatus::Retired);
    assert!(retired.try_invalidate().is_err());
    assert!(a.set_scene(&scene(retired.id())).is_err());
    let error = a.set_scene(&scene(bad)).unwrap_err();
    let silvan::Error::Render(cause) = error else {
        panic!("{error}")
    };
    assert_eq!(cause.downcast_ref::<TextureError>().unwrap().id, bad);
    edge(&a.render(16, 8, 1.)?, 16, 16);
    assert_eq!(probe.devices.get(), 1);
    b.sync_textures(&registry)?;
    assert_eq!(b.texture_status(bad), TextureStatus::Ready);
    b.set_scene(&scene(bad))?;
    near(pixel(&b.render(16, 8, 1.)?, 16, 4, 4), CLEAR.0);
    assert_eq!(probe.devices.get(), 2);
    assert_eq!(attempts.get(), 2);
    assert!(registry.unregister(bad));
    assert!(!registry.unregister(bad));
    assert_eq!(b.texture_status(bad), TextureStatus::Retired);
    assert!(b.render(16, 8, 1.).is_err());
    b.set_scene(&good)?;
    edge(&b.render(16, 8, 1.)?, 16, 16);
    Ok(())
}

#[test]
fn late_surface_keeps_one_texel_and_clip_boundaries_through_scale_changes() -> Result {
    let mut registry = ExternalTextures::new();
    let mut gpu = OffscreenRenderer::with_textures(&Canvas::new().display_list(CLEAR), &registry)?;
    let probe = Probe::default();
    let s = probe.register(&mut registry);
    let mut c = Canvas::new();
    c.clipped(ClipShape::Rect(Rect::new(4., 0., 8., 8.)), |c| {
        c.texture(Rect::new(0., 0., 16., 8.), s.id());
    });
    gpu.sync_textures(&registry)?;
    gpu.set_scene(&c.display_list(CLEAR))?;
    for (scale, width) in [(1., 16), (1.25, 20), (2., 32), (1., 16)] {
        let pixels = gpu.render(width, 16, scale)?;
        for x in 0..width {
            let expected = if x == width / 2 {
                RED
            } else if (width / 4..3 * width / 4).contains(&x) {
                BLUE
            } else {
                CLEAR
            };
            near(pixel(&pixels, width as usize, x as usize, 4), expected.0);
        }
    }
    assert_eq!(probe.devices.get(), 1);
    assert_eq!(
        *probe.draws.lock().unwrap(),
        [[16, 8], [20, 10], [32, 16], [16, 8]]
    );
    Ok(())
}
