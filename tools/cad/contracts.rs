//! Downstream smoke clients for editor commit semantics and real GPU work.
use silvan::{
    ExternalTextures, InputEvent, Modifiers, OffscreenRenderer, Rect, TextureAlpha, ValidatedInput,
    canvas::{Canvas, wgpu},
    html,
};
use std::{
    cell::Cell,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Instant,
};

pub fn editor() -> silvan::Result<()> {
    let width = ValidatedInput::number(12.5, Some(0.), Some(100.), 0.25)?;
    let revision = Rc::new(Cell::new(0));
    let count = revision.clone();
    let field = html! {
        <input aria-label="Width in mm" on:change={move |_| count.set(count.get() + 1)}/>
    }
    .with_validation(&width)?;
    let mut v = super::app(400).mount(|| field)?;
    v.focus_node(v.root)?;
    for draft in ["12.35", "14.25", "bad", "16"] {
        let start = Instant::now();
        for (key, shortcut) in [("a", true), ("Enter", false)] {
            for pressed in [true, false] {
                v.handle(InputEvent::Key {
                    key: key.into(),
                    pressed,
                    repeat: false,
                    modifiers: Modifiers {
                        shortcut,
                        ..Default::default()
                    },
                    text: None,
                })?;
            }
            if shortcut {
                v.handle(InputEvent::Commit(draft.into()))?;
            }
        }
        let elapsed = start.elapsed().as_nanos();
        assert_eq!(v.editor(v.root).unwrap().value(), width.draft());
        println!(
            "edit\t{draft}\t{}\t{}\t{}\t{}\t{elapsed}",
            width.draft(),
            width.value(),
            u8::from(width.error().is_some()),
            revision.get()
        );
    }
    Ok(())
}

pub fn producer() -> silvan::Result<()> {
    let mut textures = ExternalTextures::new();
    let factories = Rc::new(Cell::new(0));
    let created = factories.clone();
    let draws = Arc::new(AtomicUsize::new(0));
    let passes = draws.clone();
    let surface = textures.register_resizable_surface(TextureAlpha::Straight, move |_, _| {
        created.set(created.get() + 1);
        let counter = passes.clone();
        Ok(
            move |_: &wgpu::Queue,
                  encoder: &mut wgpu::CommandEncoder,
                  view: &wgpu::TextureView,
                  size: [u32; 2]| {
                assert_eq!(size, [32, 16]);
                let color = if counter.fetch_add(1, Ordering::Relaxed) == 0 {
                    wgpu::Color::RED
                } else {
                    wgpu::Color::BLUE
                };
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
    let mut canvas = Canvas::new();
    canvas.texture(Rect::new(0., 0., 32., 16.), surface.id());
    let scene = canvas.display_list(super::WHITE);
    let mut gpu = OffscreenRenderer::profiled_with_textures(&scene, &textures)?;
    let adapter = gpu.adapter_info();
    println!(
        "adapter\t{:?}\t{}\t{} {}",
        adapter.backend, adapter.name, adapter.driver, adapter.driver_info
    );
    for i in 0..3 {
        if i == 2 {
            surface.try_invalidate()?;
        }
        let start = Instant::now();
        let pixels = gpu.render(32, 16, 1.)?;
        let ns = start.elapsed().as_nanos();
        let (rgba, remainder) = pixels.as_chunks::<4>();
        assert!(remainder.is_empty() && rgba.len() == 32 * 16);
        assert!(rgba.iter().all(|p| p == &rgba[0]));
        let frame = gpu.last_frame;
        let readback = gpu.last_readback().unwrap();
        println!(
            "frame\t{i}\t{}\t{}\t{:?}\t{ns}\t{}\t{}\t{}\t{}",
            factories.get(),
            draws.load(Ordering::Relaxed),
            &pixels[..4],
            frame.encode_time.as_nanos(),
            readback.submit.as_nanos(),
            readback.wait.as_nanos(),
            frame
                .gpu_time
                .map_or("null".into(), |t| t.as_nanos().to_string())
        );
    }
    assert!(textures.unregister(surface.id()));
    gpu.collect_retired_textures();
    assert!(surface.try_invalidate().is_err());
    Ok(())
}
