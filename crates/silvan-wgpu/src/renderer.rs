use std::{collections::HashMap, ops::Range, sync::Arc};

use bytemuck::{Pod, Zeroable};
use silvan_schema::{Color, DisplayList, PaintCommand, Rect, TextRenderMode};
use wgpu::util::{BufferInitDescriptor, DeviceExt, TextureDataOrder};

use crate::RenderError;

pub(crate) const SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Instance {
    rect: [f32; 4],
    color: [f32; 4],
    uv: [f32; 4],
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Image,
    #[cfg(feature = "raster-text")]
    Raster,
    #[cfg(feature = "slug")]
    Slug,
}

#[derive(Clone)]
pub(crate) struct Sample {
    kind: Kind,
    binding: wgpu::BindGroup,
    pub uv: [f32; 4],
}
impl Sample {
    pub fn new(kind: Kind, binding: wgpu::BindGroup) -> Self {
        Self {
            kind,
            binding,
            uv: [0., 0., 1., 1.],
        }
    }
}

struct Batch {
    clip: Option<Rect>,
    sample: Sample,
    instances: Range<u32>,
}

pub(crate) struct PreparedScene {
    clear: wgpu::Color,
    instances: wgpu::Buffer,
    batches: Vec<Batch>,
    pub scale: f32,
    raster_source: Option<DisplayList>,
}

pub(crate) struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
    #[cfg(feature = "raster-text")]
    raster_pipeline: wgpu::RenderPipeline,
    #[cfg(feature = "slug")]
    slug_pipeline: wgpu::RenderPipeline,
    #[cfg(any(feature = "raster-text", feature = "slug"))]
    pub glyphs: crate::glyphs::GlyphResources,
    viewport: wgpu::Buffer,
    viewport_binding: wgpu::BindGroup,
    white: wgpu::BindGroup,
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
    let mut channels = color.0.map(|c| f32::from(c) / 255.0);
    for c in &mut channels[..3] {
        *c = if *c <= 0.04045 {
            *c / 12.92
        } else {
            ((*c + 0.055) / 1.055).powf(2.4)
        };
    }
    channels
}

impl Renderer {
    pub fn new(adapter: &wgpu::Adapter, format: wgpu::TextureFormat) -> Result<Self, RenderError> {
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
                label: Some("Silvan renderer"),
                required_limits:
                    wgpu::Limits::downlevel_defaults().using_resolution(adapter.limits()),
                ..Default::default()
            }))?;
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
            bind_group_layouts: &[Some(&uniform_layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let make_pipeline = |vertex, fragment| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Silvan quads"),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some(vertex),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4, 2 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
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
        };
        let pipeline = make_pipeline("vertex", "fragment");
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
        Ok(Self {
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

    pub fn prepare(
        &mut self,
        scene: &DisplayList,
        scale: f32,
    ) -> Result<PreparedScene, RenderError> {
        let mut instances = Vec::new();
        let mut batches: Vec<Batch> = Vec::new();
        let mut clips: Vec<Rect> = Vec::new();
        let mut images = HashMap::new();
        let image_layout = self.pipeline.get_bind_group_layout(1);
        for command in &scene.commands {
            let clip = clips.last().copied();
            let mut emit = |rect: Rect, color: Color, sample: Sample| -> Result<(), RenderError> {
                if rect.is_empty() || clip.is_some_and(|c| c.intersect(rect).is_empty()) {
                    return Ok(());
                }
                let start = u32::try_from(instances.len())?;
                let end = start.checked_add(1).ok_or("too many paint instances")?;
                instances.push(Instance {
                    rect: [rect.x, rect.y, rect.width, rect.height],
                    color: linear(color),
                    uv: sample.uv,
                });
                if let Some(batch) = batches.last_mut().filter(|b| {
                    b.clip == clip
                        && b.sample.kind == sample.kind
                        && b.sample.binding == sample.binding
                }) {
                    batch.instances.end = end;
                } else {
                    batches.push(Batch {
                        clip,
                        sample,
                        instances: start..end,
                    });
                }
                Ok(())
            };
            match command {
                PaintCommand::PushClip(rect) => {
                    clips.push(clip.map_or(*rect, |parent| parent.intersect(*rect)))
                }
                PaintCommand::PopClip => {
                    clips.pop().ok_or("PopClip without a matching PushClip")?;
                }
                PaintCommand::FillRect(rect, color) => {
                    emit(*rect, *color, Sample::new(Kind::Image, self.white.clone()))?
                }
                PaintCommand::DrawImage(rect, image) => {
                    if rect.is_empty() || clip.is_some_and(|c| c.intersect(*rect).is_empty()) {
                        continue;
                    }
                    self.validate_size(image.size())?;
                    let binding = images.entry(Arc::as_ptr(image)).or_insert_with(|| {
                        upload(
                            &self.device,
                            &self.queue,
                            &image_layout,
                            image.size(),
                            image.pixels(),
                        )
                    });
                    emit(
                        *rect,
                        Color([255; 4]),
                        Sample::new(Kind::Image, binding.clone()),
                    )?;
                }
                #[cfg(feature = "slug")]
                PaintCommand::FillPath(rect, path, color) => {
                    emit(*rect, *color, self.glyphs.slug(path)?)?
                }
                #[cfg(not(feature = "slug"))]
                PaintCommand::FillPath(..) => {
                    return Err("FillPath requires the slug feature".into());
                }
                #[cfg(any(feature = "raster-text", feature = "slug"))]
                PaintCommand::DrawGlyphRun {
                    run,
                    baseline,
                    color,
                    mode,
                } => {
                    self.glyphs
                        .prepare_run(run, *baseline, *mode, scale, |rect, sample| {
                            emit(rect, *color, sample)
                        })?;
                }
                #[cfg(not(any(feature = "raster-text", feature = "slug")))]
                PaintCommand::DrawGlyphRun { .. } => {
                    return Err("text requires raster-text or slug".into());
                }
            }
        }
        if !clips.is_empty() {
            return Err("unclosed PushClip in display list".into());
        }
        let bytes = bytemuck::cast_slice(&instances);
        if bytes.len() as u64 > self.device.limits().max_buffer_size {
            return Err("scene exceeds the device buffer limit".into());
        }
        let instances = self.device.create_buffer_init(&BufferInitDescriptor {
            label: Some("Silvan quad instances"),
            contents: bytes,
            usage: wgpu::BufferUsages::VERTEX,
        });
        let [r, g, b, a] = linear(scene.clear).map(f64::from);
        let clear = wgpu::Color {
            r: r * a,
            g: g * a,
            b: b * a,
            a,
        };
        Ok(PreparedScene {
            clear,
            instances,
            batches,
            scale,
            raster_source: scene
                .commands
                .iter()
                .any(|cmd| {
                    matches!(
                        cmd,
                        PaintCommand::DrawGlyphRun {
                            mode: TextRenderMode::Raster,
                            ..
                        }
                    )
                })
                .then(|| scene.clone()),
        })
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
            && let Some(source) = &scene.raster_source
        {
            *scene = self.prepare(source, scale)?;
        }
        scene.scale = scale;
        Ok(())
    }

    pub fn encode(
        &self,
        scene: &PreparedScene,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        size: [u32; 2],
        scale: f32,
    ) -> Result<(), RenderError> {
        if !scale.is_finite() || scale <= 0.0 {
            return Err("scale factor must be positive and finite".into());
        }
        let factors = [
            2.0 * (scale / size[0] as f32),
            -2.0 * (scale / size[1] as f32),
            1.0 / scale,
            0.0,
        ];
        self.queue
            .write_buffer(&self.viewport, 0, bytemuck::cast_slice(&factors));
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("Silvan paint"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(scene.clear),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        if scene.batches.is_empty() {
            return Ok(());
        }
        pass.set_bind_group(0, &self.viewport_binding, &[]);
        pass.set_vertex_buffer(0, scene.instances.slice(..));
        for batch in &scene.batches {
            let [x, y, width, height] = scissor(batch.clip, size, scale);
            if width == 0 || height == 0 {
                continue;
            }
            pass.set_scissor_rect(x, y, width, height);
            pass.set_pipeline(match batch.sample.kind {
                Kind::Image => &self.pipeline,
                #[cfg(feature = "raster-text")]
                Kind::Raster => &self.raster_pipeline,
                #[cfg(feature = "slug")]
                Kind::Slug => &self.slug_pipeline,
            });
            pass.set_bind_group(1, &batch.sample.binding, &[]);
            pass.draw(0..4, batch.instances.clone());
        }
        Ok(())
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
