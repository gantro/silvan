use super::model::Selection;
use silvan::canvas::{ExternalTextures, GpuSurface, TextureAlpha, wgpu};
use std::sync::{Arc, Mutex};

/// A tiny uniform shared between the UI thread and each device's render pass.
pub struct Instrument {
    pub surface: GpuSurface,
    values: Arc<Mutex<[f32; 4]>>,
}

impl Instrument {
    pub fn set(&self, state: Selection) {
        let params = [
            state.tick as f32,
            state.direction().to_radians(),
            state.wind(),
            0.,
        ];
        let mut values = self.values.lock().unwrap();
        if *values != params {
            *values = params;
            self.surface.invalidate();
        }
    }

    pub fn new(registry: &mut ExternalTextures, fragment: &'static str) -> Self {
        let values = Arc::new(Mutex::new([0.; 4]));
        let shared = values.clone();
        let surface =
            registry.register_resizable_surface(TextureAlpha::Straight, move |device, format| {
                let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
                    label: Some("Windward instruments"),
                    source: wgpu::ShaderSource::Wgsl(include_str!("wind.wgsl").into()),
                });
                let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                    label: Some(fragment),
                    layout: None,
                    vertex: wgpu::VertexState {
                        module: &shader,
                        entry_point: Some("vertex"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(wgpu::FragmentState {
                        module: &shader,
                        entry_point: Some(fragment),
                        compilation_options: Default::default(),
                        targets: &[Some(format.into())],
                    }),
                    primitive: Default::default(),
                    depth_stencil: None,
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                });
                let params = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Wind sample"),
                    size: 16,
                    usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some(fragment),
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: params.as_entire_binding(),
                    }],
                });
                let shared = shared.clone();
                Ok(
                    move |queue: &wgpu::Queue,
                          encoder: &mut wgpu::CommandEncoder,
                          view: &wgpu::TextureView,
                          size: [u32; 2]| {
                        #[cfg(feature = "headless")]
                        super::bench::SURFACE_PASSES
                            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        let mut data = *shared.lock().unwrap();
                        data[3] = size[0] as f32 / size[1] as f32;
                        queue.write_buffer(&params, 0, data.map(f32::to_ne_bytes).as_flattened());
                        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                            label: Some(fragment),
                            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                                view,
                                depth_slice: None,
                                resolve_target: None,
                                ops: wgpu::Operations {
                                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                                    store: wgpu::StoreOp::Store,
                                },
                            })],
                            ..Default::default()
                        });
                        pass.set_pipeline(&pipeline);
                        pass.set_bind_group(0, &binding, &[]);
                        pass.draw(0..3, 0..1);
                    },
                )
            });
        Self { surface, values }
    }
}
