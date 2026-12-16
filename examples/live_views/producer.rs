use silvan::canvas::{ExternalTextures, GpuSurface, TextureAlpha, wgpu::*};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicU32, Ordering},
        mpsc,
    },
    time::Instant,
};

const DEPTH: TextureFormat = TextureFormat::Depth32Float;
const IDS: TextureFormat = TextureFormat::R32Uint;

struct Pipelines {
    generation: usize,
    device: Device,
    color: RenderPipeline,
    pick: RenderPipeline,
    samples: u32,
}

#[derive(Default)]
pub struct Scene {
    devices: Vec<Weak<Pipelines>>,
    pub build_ns: Vec<u128>,
}

impl Scene {
    // Weak entries neither pin a lost device nor keep a retired view alive.
    fn pipelines(
        &mut self,
        device: &Device,
        format: TextureFormat,
        samples: u32,
    ) -> Arc<Pipelines> {
        self.devices.retain(|p| p.strong_count() > 0);
        if let Some(p) = self
            .devices
            .iter()
            .filter_map(Weak::upgrade)
            .find(|p| p.device == *device && p.samples == samples)
        {
            return p;
        }
        let start = Instant::now();
        let module = device.create_shader_module(ShaderModuleDescriptor {
            label: Some("Brackets"),
            source: ShaderSource::Wgsl(include_str!("plates.wgsl").into()),
        });
        let build = |entry, target: TextureFormat, count| {
            device.create_render_pipeline(&RenderPipelineDescriptor {
                label: Some(entry),
                layout: None,
                vertex: VertexState {
                    module: &module,
                    entry_point: Some("vertex"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(FragmentState {
                    module: &module,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(target.into())],
                }),
                primitive: Default::default(),
                depth_stencil: Some(DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(CompareFunction::Less),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                multisample: MultisampleState {
                    count,
                    ..Default::default()
                },
                multiview_mask: None,
                cache: None,
            })
        };
        let pipelines = Arc::new(Pipelines {
            generation: self.build_ns.len(),
            device: device.clone(),
            samples,
            color: build("color", format, samples),
            pick: build("pick", IDS, 1),
        });
        self.build_ns.push(start.elapsed().as_nanos());
        self.devices.push(Arc::downgrade(&pipelines));
        pipelines
    }
}

struct Attachments {
    size: [u32; 2],
    color: Option<TextureView>,
    depth: TextureView,
    ids: TextureView,
    pick_depth: TextureView,
}

impl Pipelines {
    fn allocate(&self, format: TextureFormat, size: [u32; 2]) -> Attachments {
        let texture = |format, sample_count| {
            self.device
                .create_texture(&TextureDescriptor {
                    label: Some("Viewport"),
                    format,
                    sample_count,
                    size: Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    dimension: TextureDimension::D2,
                    usage: TextureUsages::RENDER_ATTACHMENT
                        | if format == IDS {
                            TextureUsages::COPY_SRC
                        } else {
                            TextureUsages::empty()
                        },
                    view_formats: &[],
                    texture_binding_view_dimension: None,
                })
                .create_view(&Default::default())
        };
        Attachments {
            size,
            color: (self.samples > 1).then(|| texture(format, self.samples)),
            depth: texture(DEPTH, self.samples),
            ids: texture(IDS, 1),
            pick_depth: texture(DEPTH, 1),
        }
    }

    fn draw(
        &self,
        encoder: &mut CommandEncoder,
        target: &TextureView,
        a: &Attachments,
        revision: u32,
    ) -> Frame {
        let camera = u32::from(revision > 0);
        // Integer IDs cannot use hardware color resolve. Replay exactly the
        // same mesh and camera with a single-sample depth attachment.
        for (pipeline, view, depth, resolve_target) in [
            (
                &self.color,
                a.color.as_ref().unwrap_or(target),
                &a.depth,
                a.color.as_ref().map(|_| target),
            ),
            (&self.pick, &a.ids, &a.pick_depth, None),
        ] {
            let mut pass = encoder.begin_render_pass(&RenderPassDescriptor {
                label: Some("Bracket view"),
                color_attachments: &[Some(RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: Operations {
                        load: LoadOp::Clear(Color::TRANSPARENT),
                        store: StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(Operations {
                        load: LoadOp::Clear(1.),
                        store: StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.draw(0..6, camera * 2..camera * 2 + 2);
        }
        let read = self.device.create_buffer(&BufferDescriptor {
            label: Some("Picks"),
            size: 8,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let [width, height] = a.size;
        for (offset, x) in [(0, width / 2), (4, 3 * width / 4)] {
            encoder.copy_texture_to_buffer(
                TexelCopyTextureInfo {
                    origin: Origin3d {
                        x,
                        y: height / 2,
                        z: 0,
                    },
                    ..a.ids.texture().as_image_copy()
                },
                TexelCopyBufferInfo {
                    buffer: &read,
                    layout: TexelCopyBufferLayout {
                        offset,
                        ..Default::default()
                    },
                },
                Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
            );
        }
        Frame {
            device: self.device.clone(),
            read,
            size: a.size,
            revision,
        }
    }
}

pub struct Frame {
    device: Device,
    read: Buffer,
    pub size: [u32; 2],
    pub revision: u32,
}

impl Frame {
    // Called only after submission, outside the presentation timer.
    pub fn check(self) -> silvan::Result<()> {
        let (tx, rx) = mpsc::channel();
        let slice = self.read.slice(..);
        slice.map_async(MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        self.device
            .poll(PollType::Wait {
                submission_index: None,
                timeout: None,
            })
            .map_err(|e| e.to_string())?;
        rx.recv().unwrap().map_err(|e| e.to_string())?;
        let data = slice.get_mapped_range().map_err(|e| e.to_string())?;
        let ids = [0, 4].map(|i| u32::from_ne_bytes(data[i..i + 4].try_into().unwrap()));
        assert_eq!(ids, if self.revision == 0 { [42, 7] } else { [7, 42] });
        drop(data);
        self.read.unmap();
        Ok(())
    }
}

#[derive(Clone)]
pub struct Viewport {
    pub handle: GpuSurface,
    pub camera: Arc<AtomicU32>,
    pub factories: Rc<RefCell<Vec<usize>>>,
    pub draws: Arc<Mutex<Vec<Frame>>>,
    pub resources: Weak<()>,
}

impl Viewport {
    pub fn new(registry: &mut ExternalTextures, scene: Rc<RefCell<Scene>>, samples: u32) -> Self {
        let draws = Arc::new(Mutex::new(Vec::new()));
        let camera = Arc::new(AtomicU32::new(0));
        let factories = Rc::new(RefCell::new(Vec::new()));
        let token = Arc::new(());
        let resources = Arc::downgrade(&token);
        let (frames, state, log) = (draws.clone(), camera.clone(), factories.clone());
        let handle = registry.register_resizable_surface(
            TextureAlpha::Premultiplied,
            move |device, format| {
                let pipelines = scene.borrow_mut().pipelines(device, format, samples);
                log.borrow_mut().push(pipelines.generation);
                let (frames, state, token) = (frames.clone(), state.clone(), token.clone());
                let mut targets: Option<Attachments> = None;
                Ok(
                    move |_: &Queue, encoder: &mut CommandEncoder, target: &TextureView, size| {
                        let _guard = &token;
                        if targets.as_ref().is_none_or(|a| a.size != size) {
                            targets = Some(pipelines.allocate(format, size));
                        }
                        let frame = pipelines.draw(
                            encoder,
                            target,
                            targets.as_ref().unwrap(),
                            state.load(Ordering::Acquire),
                        );
                        frames.lock().unwrap().push(frame);
                    },
                )
            },
        );
        Self {
            handle,
            camera,
            factories,
            draws,
            resources,
        }
    }

    pub fn take(&self) -> Frame {
        let mut frames = self.draws.lock().unwrap();
        assert_eq!(frames.len(), 1);
        frames.pop().unwrap()
    }
}
