//! Device-local depth and camera resources. The shader is the frozen B7 fixture.
use silvan::canvas::{ExternalTextures, GpuSurface, TextureAlpha, wgpu::*};
use std::sync::{
    Arc, Mutex, Weak,
    atomic::{AtomicUsize, Ordering},
};

#[derive(Clone)]
pub struct Boxes {
    pub surface: GpuSurface,
    camera: Arc<Mutex<[f32; 4]>>,
    pub builds: Arc<AtomicUsize>,
    pub live: Weak<()>,
    pub size: Arc<Mutex<[u32; 2]>>,
    pub painted: Arc<Mutex<Option<[f32; 4]>>>,
}

impl Boxes {
    pub fn orbit(&self, yaw: f32, zoom: f32, highlight: u64) {
        *self.camera.lock().unwrap() = [yaw.cos(), yaw.sin(), zoom, highlight as f32];
        self.surface.invalidate();
    }

    pub fn new(registry: &mut ExternalTextures) -> Self {
        let camera = Arc::new(Mutex::new([1f32, 0., 0.95, 23.]));
        let builds = Arc::new(AtomicUsize::new(0));
        let size = Arc::new(Mutex::new([0; 2]));
        let painted = Arc::new(Mutex::new(None));
        let observed = painted.clone();
        let token = Arc::new(());
        let live = Arc::downgrade(&token);
        let (state, count, dimensions) = (camera.clone(), builds.clone(), size.clone());
        let surface = registry.register_resizable_surface(
            TextureAlpha::Premultiplied,
            move |device, format| {
                count.fetch_add(1, Ordering::Relaxed);
                let shader = device.create_shader_module(ShaderModuleDescriptor {
                    label: Some("Workbench boxes"),
                    source: ShaderSource::Wgsl(include_str!("boxes.wgsl").into()),
                });
                let observed = observed.clone();
                let pipeline = device.create_render_pipeline(&RenderPipelineDescriptor {
                    label: Some("10,000 boxes"),
                    layout: None,
                    vertex: VertexState {
                        module: &shader,
                        entry_point: Some("vertex"),
                        compilation_options: Default::default(),
                        buffers: &[],
                    },
                    fragment: Some(FragmentState {
                        module: &shader,
                        entry_point: Some("fragment"),
                        compilation_options: Default::default(),
                        targets: &[Some(format.into())],
                    }),
                    primitive: Default::default(),
                    depth_stencil: Some(DepthStencilState {
                        format: TextureFormat::Depth32Float,
                        depth_write_enabled: Some(true),
                        depth_compare: Some(CompareFunction::Less),
                        stencil: Default::default(),
                        bias: Default::default(),
                    }),
                    multisample: Default::default(),
                    multiview_mask: None,
                    cache: None,
                });
                let camera = device.create_buffer(&BufferDescriptor {
                    label: Some("Camera"),
                    size: 16,
                    usage: BufferUsages::UNIFORM | BufferUsages::COPY_DST,
                    mapped_at_creation: false,
                });
                let group = device.create_bind_group(&BindGroupDescriptor {
                    label: None,
                    layout: &pipeline.get_bind_group_layout(0),
                    entries: &[BindGroupEntry {
                        binding: 0,
                        resource: camera.as_entire_binding(),
                    }],
                });
                let (device, state, token, dimensions) = (
                    device.clone(),
                    state.clone(),
                    token.clone(),
                    dimensions.clone(),
                );
                let mut depth: Option<([u32; 2], TextureView)> = None;
                Ok(
                    move |queue: &Queue,
                          encoder: &mut CommandEncoder,
                          target: &TextureView,
                          size: [u32; 2]| {
                        let _keep = &token;
                        if depth.as_ref().is_none_or(|(old, _)| *old != size) {
                            let texture = device.create_texture(&TextureDescriptor {
                                label: Some("Box depth"),
                                size: Extent3d {
                                    width: size[0],
                                    height: size[1],
                                    depth_or_array_layers: 1,
                                },
                                mip_level_count: 1,
                                sample_count: 1,
                                dimension: TextureDimension::D2,
                                format: TextureFormat::Depth32Float,
                                usage: TextureUsages::RENDER_ATTACHMENT,
                                view_formats: &[],
                                texture_binding_view_dimension: None,
                            });
                            *dimensions.lock().unwrap() = size;
                            depth = Some((size, texture.create_view(&Default::default())));
                        }
                        let uniform = *state.lock().unwrap();
                        queue.write_buffer(
                            &camera,
                            0,
                            uniform.map(f32::to_ne_bytes).as_flattened(),
                        );
                        let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                            label: Some("Assembly"),
                            color_attachments: &[Some(RenderPassColorAttachment {
                                view: target,
                                depth_slice: None,
                                resolve_target: None,
                                ops: Operations {
                                    load: LoadOp::Clear(Color::BLACK),
                                    store: StoreOp::Store,
                                },
                            })],
                            depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                                view: &depth.as_ref().unwrap().1,
                                depth_ops: Some(Operations {
                                    load: LoadOp::Clear(1.),
                                    store: StoreOp::Discard,
                                }),
                                stencil_ops: None,
                            }),
                            ..Default::default()
                        });
                        pass.set_pipeline(&pipeline);
                        pass.set_bind_group(0, &group, &[]);
                        pass.draw(0..36, 0..10_000);
                        *observed.lock().unwrap() = Some(uniform);
                    },
                )
            },
        );
        Self {
            surface,
            camera,
            builds,
            live,
            size,
            painted,
        }
    }
}
