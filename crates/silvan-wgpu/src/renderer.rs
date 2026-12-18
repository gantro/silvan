use std::{collections::HashMap, ops::Range, sync::Arc};

use bytemuck::{Pod, Zeroable};
#[cfg(any(feature = "slug", feature = "raster-text"))]
use silvan_schema::TextRenderMode;
use silvan_schema::{Color, DisplayList, PaintCommand, Rect};
use wgpu::util::{DeviceExt, TextureDataOrder};

use crate::{ExternalTextures, RenderError};
use silvan_schema::canvas::ExternalTextureId;
mod instances;
mod prepare;

pub(crate) const SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Instance {
    rect: [f32; 4],
    color: [f32; 4],
    uv: [f32; 4],
    matrix: [f32; 4],
    translation: [f32; 2],
    gradient: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Image,
    FullLayer,
    Shadow,
    CornerShadow,
    SpreadShadow,
    GlyphBlur,
    Edges,
    Premultiplied,
    #[cfg(feature = "raster-text")]
    Raster,
    #[cfg(feature = "slug")]
    Slug,
}

// Prepared scenes may outlive a resize, or share a device with a window
// drawing the same surface at a different scale. Resolve its binding at draw.
#[derive(Clone, PartialEq, Eq)]
enum SampleBinding {
    Fixed(wgpu::BindGroup),
    External(ExternalTextureId),
}

#[derive(Clone)]
pub(crate) struct Sample {
    kind: Kind,
    binding: SampleBinding,
    pub uv: [f32; 4],
}
impl Sample {
    pub fn new(kind: Kind, binding: wgpu::BindGroup) -> Self {
        Self {
            kind,
            binding: SampleBinding::Fixed(binding),
            uv: [0., 0., 1., 1.],
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum BrushBinding {
    Solid,
    Gradient(wgpu::BindGroup),
    Layer(usize),
}
struct Segment {
    level: usize,
    clear: bool,
    batches: Vec<Batch>,
}
struct LayerTarget {
    view: wgpu::TextureView,
    binding: wgpu::BindGroup,
}
struct Batch {
    brush: BrushBinding,
    clip: Option<Rect>,
    sample: Sample,
    instances: Range<u32>,
}

struct SurfaceUse {
    id: ExternalTextureId,
    logical: [f64; 2],
    observed: Option<u64>,
    lease: Option<Arc<()>>,
}

pub(crate) struct PreparedScene {
    surfaces: Vec<SurfaceUse>,
    clear: wgpu::Color,
    instances: wgpu::Buffer,
    // Exact initialized prefix of this scene's GPU buffer, including any
    // inactive tail left by a shorter frame. Bindings are tracked separately.
    instance_data: Vec<Instance>,
    pending: Option<Vec<Instance>>,
    segments: Vec<Segment>,
    depth: usize,
    pub scale: f32,
    scale_source: Option<DisplayList>,
    #[cfg(all(feature = "raster-text", feature = "slug"))]
    auto_modes: Vec<(std::sync::Weak<silvan_schema::GlyphRun>, TextRenderMode)>,
}

type GradientKey = (bool, Vec<(u32, [u8; 4])>);

pub(crate) struct Renderer {
    #[cfg(any(windows, feature = "headless"))]
    pub(crate) profiling: bool,
    #[cfg(feature = "headless")]
    pub upload: crate::InstanceUpload,
    staging: wgpu::util::StagingBelt,
    changed: Vec<Range<usize>>,
    instance_scratch: Vec<Instance>,
    #[cfg(all(feature = "raster-text", feature = "slug"))]
    auto_slug_max_ppem: Option<f32>,
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    shadow: Option<wgpu::RenderPipeline>,
    corner_shadow: Option<wgpu::RenderPipeline>,
    spread_shadow: Option<wgpu::RenderPipeline>,
    glyph_blur: Option<wgpu::RenderPipeline>,
    edges: Option<wgpu::RenderPipeline>,
    edge_styles: lru::LruCache<[[u32; 4]; 8], wgpu::BindGroup>,
    shader: wgpu::ShaderModule,
    layout: wgpu::PipelineLayout,
    #[cfg(feature = "raster-text")]
    raster_pipeline: wgpu::RenderPipeline,
    #[cfg(feature = "slug")]
    slug_pipeline: wgpu::RenderPipeline,
    #[cfg(any(feature = "raster-text", feature = "slug"))]
    pub glyphs: crate::glyphs::GlyphResources,
    viewport: wgpu::Buffer,
    viewport_factors: Option<[f32; 4]>,
    viewport_binding: wgpu::BindGroup,
    white: wgpu::BindGroup,
    texture_layout: wgpu::BindGroupLayout,
    format: wgpu::TextureFormat,
    full_layer: wgpu::RenderPipeline,
    premultiplied: wgpu::RenderPipeline,
    images: HashMap<usize, (std::sync::Weak<silvan_schema::Image>, wgpu::BindGroup)>,
    gradients: lru::LruCache<GradientKey, wgpu::BindGroup>,
    pub external: crate::external::DeviceTextures,
    layer_size: [u32; 2],
    layers: Vec<LayerTarget>,
}

fn quad_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    vertex: &str,
    fragment: &str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("Silvan quads"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(vertex),
            compilation_options: Default::default(),
            buffers: &[Some(wgpu::VertexBufferLayout {
                array_stride: size_of::<Instance>() as u64,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &wgpu::vertex_attr_array![
                    0 => Float32x4, 1 => Float32x4, 2 => Float32x4,
                    3 => Float32x4, 4 => Float32x2, 5 => Float32x4
                ],
            })],
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: Some(wgpu::BlendState::PREMULTIPLIED_ALPHA_BLENDING),
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleStrip,
            ..Default::default()
        },
        multisample: Default::default(),
        depth_stencil: None,
        multiview_mask: None,
        cache: None,
    })
}

pub(crate) fn adapter(
    instance: &wgpu::Instance,
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, RenderError> {
    Ok(pollster::block_on(instance.request_adapter(
        &wgpu::RequestAdapterOptions {
            compatible_surface: surface,
            ..Default::default()
        },
    ))?)
}

pub(crate) fn texture_desc(
    label: &'static str,
    size: [u32; 2],
    usage: wgpu::TextureUsages,
) -> wgpu::TextureDescriptor<'static> {
    wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: size[0],
            height: size[1],
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: SRGB,
        usage,
        view_formats: &[],
        texture_binding_view_dimension: None,
    }
}

fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    size: [u32; 2],
    pixels: &[u8],
) -> wgpu::BindGroup {
    let texture = device.create_texture_with_data(
        queue,
        &texture_desc("Silvan image", size, wgpu::TextureUsages::TEXTURE_BINDING),
        TextureDataOrder::LayerMajor,
        pixels,
    );
    silvan_schema::profile::Counter::ImageBytes.add(pixels.len() as u64);
    let view = texture.create_view(&Default::default());
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Silvan image"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(&view),
        }],
    })
}

fn linear(color: Color) -> [f32; 4] {
    static SRGB_TO_LINEAR: std::sync::LazyLock<[f32; 256]> = std::sync::LazyLock::new(|| {
        std::array::from_fn(|i| {
            let c = i as f32 / 255.;
            if c <= 0.04045 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        })
    });
    let [r, g, b, a] = color.0;
    let table = &*SRGB_TO_LINEAR;
    [
        table[r as usize],
        table[g as usize],
        table[b as usize],
        f32::from(a) / 255.,
    ]
}

pub(crate) fn binding(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    view: &wgpu::TextureView,
) -> wgpu::BindGroup {
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("Silvan sampled paint"),
        layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::TextureView(view),
        }],
    })
}
impl Renderer {
    pub fn new(
        adapter: &wgpu::Adapter,
        format: wgpu::TextureFormat,
        textures: &ExternalTextures,
        profiling: bool,
    ) -> Result<Self, RenderError> {
        let (device, queue) = silvan_schema::profile::RenderMetric::DeviceNs.measure(|| {
            pollster::block_on(adapter.request_device(&Self::descriptor(adapter, profiling)))
        })?;
        Self::with_device(adapter, profiling, device, queue, format, textures)
    }

    pub(crate) fn descriptor(
        adapter: &wgpu::Adapter,
        profiling: bool,
    ) -> wgpu::DeviceDescriptor<'static> {
        wgpu::DeviceDescriptor {
            label: Some("Silvan renderer"),
            required_features: if profiling {
                adapter.features()
                    & (wgpu::Features::TIMESTAMP_QUERY
                        | wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
            } else {
                wgpu::Features::empty()
            },
            required_limits: wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
            ..Default::default()
        }
    }

    pub(crate) fn with_device(
        _adapter: &wgpu::Adapter,
        _profiling: bool,
        device: wgpu::Device,
        queue: wgpu::Queue,
        format: wgpu::TextureFormat,
        textures: &ExternalTextures,
    ) -> Result<Self, RenderError> {
        let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
        #[cfg(feature = "slug")]
        let source = concat!(include_str!("quad.wgsl"), include_str!("slug.wgsl"));
        #[cfg(not(feature = "slug"))]
        let source = include_str!("quad.wgsl");
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Silvan paint shaders"),
            source: wgpu::ShaderSource::Wgsl(source.into()),
        });
        if let Some(error) = pollster::block_on(validation.pop()) {
            let diagnostics = pollster::block_on(shader.get_compilation_info());
            let messages = diagnostics
                .messages
                .iter()
                .map(|m| m.message.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            return Err(format!("{error}\n{messages}").into());
        }
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Silvan viewport layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Silvan sampled texture layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: false },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            }],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Silvan paint layout"),
            bind_group_layouts: &[
                Some(&uniform_layout),
                Some(&texture_layout),
                Some(&texture_layout),
            ],
            immediate_size: 0,
        });
        let make_pipeline = |vertex, fragment| {
            silvan_schema::profile::RenderMetric::PipelineNs
                .measure(|| quad_pipeline(&device, &layout, &shader, format, vertex, fragment))
        };
        let pipeline = make_pipeline("vertex", "fragment");
        let premultiplied = make_pipeline("vertex", "premultiplied_fragment");
        let full_layer = make_pipeline("layer_vertex", "fragment");
        #[cfg(feature = "raster-text")]
        let raster_pipeline = make_pipeline("vertex", "raster_fragment");
        #[cfg(feature = "slug")]
        let slug_pipeline = make_pipeline("slug_vertex", "slug_fragment");
        #[cfg(any(feature = "raster-text", feature = "slug"))]
        let glyphs = crate::glyphs::GlyphResources::new(&device, &queue, &texture_layout);
        let viewport = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Silvan viewport"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let viewport_binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Silvan viewport"),
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: viewport.as_entire_binding(),
            }],
        });
        let white = upload(
            &device,
            &queue,
            &pipeline.get_bind_group_layout(1),
            [1, 1],
            &[255; 4],
        );
        let mut external = crate::external::DeviceTextures::new(textures);
        external.sync(textures, &device, &queue, &texture_layout)?;
        Ok(Self {
            #[cfg(any(windows, feature = "headless"))]
            profiling: _profiling,
            #[cfg(feature = "headless")]
            upload: Default::default(),
            staging: wgpu::util::StagingBelt::new(device.clone(), instances::CHUNK_SIZE),
            changed: Vec::new(),
            instance_scratch: Vec::new(),
            // Largest measured size within the warm GPU budget in the rotated
            // 10,000-glyph workload. Other backends await native qualification.
            #[cfg(all(feature = "raster-text", feature = "slug"))]
            auto_slug_max_ppem: match _adapter.get_info().backend {
                wgpu::Backend::Dx12 => Some(20.),
                wgpu::Backend::Vulkan => Some(40.),
                _ => None,
            },
            texture_layout,
            external,
            format,
            full_layer,
            premultiplied,
            shader,
            layout,
            shadow: None,
            corner_shadow: None,
            spread_shadow: None,
            glyph_blur: None,
            edges: None,
            edge_styles: lru::LruCache::new(std::num::NonZeroUsize::new(64).unwrap()),
            images: HashMap::new(),
            gradients: lru::LruCache::new(std::num::NonZeroUsize::new(64).unwrap()),
            layers: vec![],
            layer_size: [0; 2],
            device,
            queue,
            pipeline,
            #[cfg(feature = "raster-text")]
            raster_pipeline,
            #[cfg(feature = "slug")]
            slug_pipeline,
            #[cfg(any(feature = "raster-text", feature = "slug"))]
            glyphs,
            viewport,
            viewport_factors: None,
            viewport_binding,
            white,
        })
    }

    pub fn validate_size(&self, size: [u32; 2]) -> Result<(), RenderError> {
        let max = self.device.limits().max_texture_dimension_2d;
        if size.iter().all(|&dimension| (1..=max).contains(&dimension)) {
            Ok(())
        } else {
            Err(format!("texture dimensions {size:?} must be within 1..={max}").into())
        }
    }

    pub fn refresh_scale(
        &mut self,
        scene: &mut PreparedScene,
        scale: f32,
    ) -> Result<(), RenderError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err("scale factor must be positive and finite".into());
        }
        if scene.scale != scale
            && let Some(source) = scene.scale_source.take()
        {
            match self.prepare(&source, scale, Some(scene)) {
                Ok(new) => *scene = new,
                Err(error) => {
                    scene.scale_source = Some(source);
                    return Err(error);
                }
            }
        }
        scene.scale = scale;
        Ok(())
    }

    fn layer_targets(&mut self, size: [u32; 2], depth: usize) -> Result<(), RenderError> {
        const LAYER_BUDGET: u64 = 256 * 1024 * 1024;
        let bytes = u64::from(size[0]) * u64::from(size[1]) * 4;
        if bytes.saturating_mul(depth as u64) > LAYER_BUDGET {
            return Err("isolated layers exceed the 256 MiB renderer budget".into());
        }
        if self.layer_size != size {
            self.layers.clear();
            self.layer_size = size;
        }
        self.layers.truncate(depth);
        while self.layers.len() < depth {
            let mut desc = texture_desc(
                "Silvan isolated layer",
                size,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            );
            desc.format = self.format;
            let view = self
                .device
                .create_texture(&desc)
                .create_view(&Default::default());
            self.layers.push(LayerTarget {
                binding: binding(&self.device, &self.texture_layout, &view),
                view,
            });
        }
        Ok(())
    }
    pub fn sync_textures(&mut self, textures: &ExternalTextures) -> Result<(), RenderError> {
        self.external
            .sync(textures, &self.device, &self.queue, &self.texture_layout)
    }
    pub fn collect_retired_textures(&mut self) {
        self.external.collect();
    }
    pub fn surfaces_changed(&mut self, scene: &PreparedScene) -> bool {
        self.collect_retired_textures();
        scene.surfaces.iter().any(|s| {
            self.external
                .entries
                .get(&s.id)
                .is_some_and(|t| t.changed(s.observed))
        })
    }
    pub fn encode(
        &mut self,
        scene: &mut PreparedScene,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: [u32; 2],
        scale: f32,
        timestamps: Option<(&wgpu::QuerySet, bool)>,
    ) -> Result<u32, RenderError> {
        if !scale.is_finite() || scale <= 0. {
            return Err("scale factor must be positive and finite".into());
        }
        let factors = [
            2. * scale / size[0] as f32,
            -2. * scale / size[1] as f32,
            1. / scale,
            0.,
        ];
        self.layer_targets(size, scene.depth)?;
        // Validate all target sizes before consuming pending uploads or
        // recording any producer draws. A failed frame can then be retried.
        self.collect_retired_textures();
        for surface in &mut scene.surfaces {
            let texture =
                self.external
                    .entries
                    .get_mut(&surface.id)
                    .ok_or(crate::TextureError {
                        id: surface.id,
                        status: crate::TextureStatus::Retired,
                    })?;
            texture.prepare_surface(
                &self.device,
                &self.texture_layout,
                surface.logical,
                scale,
                &mut surface.observed,
                &mut surface.lease,
            )?;
        }
        self.upload_instances(scene, encoder);
        // Desktop replay reserves slots 2 and 3 for external producers.
        // Offscreen renderers use these slots for the readback copy instead.
        if let Some((queries, true)) = timestamps {
            encoder.write_timestamp(queries, 2);
        }
        for surface in &scene.surfaces {
            self.external
                .entries
                .get_mut(&surface.id)
                .unwrap()
                .update(&self.queue, encoder);
        }
        if let Some((queries, true)) = timestamps {
            encoder.write_timestamp(queries, 3);
        }
        if self.viewport_factors != Some(factors) {
            self.queue
                .write_buffer(&self.viewport, 0, bytemuck::cast_slice(&factors));
            silvan_schema::profile::Counter::UniformBytes
                .add(std::mem::size_of_val(&factors) as u64);
            self.viewport_factors = Some(factors);
        }
        let mut draws = 0;
        for (index, segment) in scene.segments.iter().enumerate() {
            let (target, clear) = if segment.level == 0 {
                (view, scene.clear)
            } else {
                (
                    &self.layers[segment.level - 1].view,
                    wgpu::Color::TRANSPARENT,
                )
            };
            let load = if segment.clear {
                wgpu::LoadOp::Clear(clear)
            } else {
                wgpu::LoadOp::Load
            };
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Silvan paint"),
                timestamp_writes: timestamps.and_then(|(query_set, _)| {
                    let start = (index == 0).then_some(0);
                    let end = (index + 1 == scene.segments.len()).then_some(1);
                    (start.is_some() || end.is_some()).then_some(wgpu::RenderPassTimestampWrites {
                        query_set,
                        beginning_of_pass_write_index: start,
                        end_of_pass_write_index: end,
                    })
                }),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load,
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            if segment.batches.is_empty() {
                continue;
            }
            pass.set_bind_group(0, &self.viewport_binding, &[]);
            pass.set_vertex_buffer(0, scene.instances.slice(..));
            // All quad pipelines share one explicit layout. Only the last
            // drawn batch can establish state, not a skipped empty scissor.
            let mut previous: Option<&Batch> = None;
            let mut scissor_rect = [0, 0, size[0], size[1]];
            for batch in &segment.batches {
                let [x, y, w, h] = scissor(batch.clip, size, scale);
                if w == 0 || h == 0 {
                    continue;
                }
                if scissor_rect != [x, y, w, h] {
                    pass.set_scissor_rect(x, y, w, h);
                    scissor_rect = [x, y, w, h];
                }
                if previous.is_none_or(|p| p.sample.kind != batch.sample.kind) {
                    pass.set_pipeline(match batch.sample.kind {
                        Kind::Image => &self.pipeline,
                        Kind::Edges => self.edges.as_ref().expect("prepared edge pipeline"),
                        Kind::Shadow => self.shadow.as_ref().expect("prepared shadow pipeline"),
                        Kind::SpreadShadow => self.spread_shadow.as_ref().unwrap(),
                        Kind::GlyphBlur => self.glyph_blur.as_ref().unwrap(),
                        Kind::CornerShadow => self
                            .corner_shadow
                            .as_ref()
                            .expect("prepared corner shadow pipeline"),
                        Kind::FullLayer => &self.full_layer,
                        Kind::Premultiplied => &self.premultiplied,
                        #[cfg(feature = "raster-text")]
                        Kind::Raster => &self.raster_pipeline,
                        #[cfg(feature = "slug")]
                        Kind::Slug => &self.slug_pipeline,
                    });
                }
                if previous.is_none_or(|p| p.sample.binding != batch.sample.binding) {
                    let binding = match &batch.sample.binding {
                        SampleBinding::Fixed(binding) => binding,
                        SampleBinding::External(id) => self.external.entries[id].binding(),
                    };
                    pass.set_bind_group(1, binding, &[]);
                }
                if previous.is_none_or(|p| p.brush != batch.brush) {
                    pass.set_bind_group(
                        2,
                        match &batch.brush {
                            BrushBinding::Solid => &self.white,
                            BrushBinding::Gradient(b) => b,
                            BrushBinding::Layer(i) => &self.layers[*i].binding,
                        },
                        &[],
                    );
                }
                pass.draw(0..4, batch.instances.clone());
                previous = Some(batch);
                draws += 1;
            }
        }
        Ok(draws)
    }
}

fn scissor(clip: Option<Rect>, [width, height]: [u32; 2], scale: f32) -> [u32; 4] {
    let Some(rect) = clip else {
        return [0, 0, width, height];
    };
    // A pixel is covered if its center lies in the half-open logical rectangle.
    let edge = |p: f32, limit: u32| ((p * scale - 0.5).ceil() as u32).min(limit);
    let x = edge(rect.x, width);
    let y = edge(rect.y, height);
    [
        x,
        y,
        edge(rect.x + rect.width, width).saturating_sub(x),
        edge(rect.y + rect.height, height).saturating_sub(y),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fractional_scissors_use_pixel_centers_and_clamp_to_target() {
        let clip = Rect::new(-2.0, 1.0, 10.0, 2.0);
        assert_eq!(scissor(Some(clip), [7, 8], 1.5), [0, 1, 7, 3]);
        assert_eq!(
            scissor(Some(Rect::new(0.51, 0.0, 0.98, 2.0)), [5, 5], 1.0),
            [1, 0, 0, 2]
        );
    }
}
