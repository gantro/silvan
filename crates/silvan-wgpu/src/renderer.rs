use std::{collections::HashMap, ops::Range, sync::Arc};

use bytemuck::{Pod, Zeroable};
use silvan_schema::{Color, DisplayList, PaintCommand, Rect};
use wgpu::util::{BufferInitDescriptor, DeviceExt, TextureDataOrder};

use crate::RenderError;

pub(crate) const SRGB: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8UnormSrgb;

#[derive(Clone, Copy, Pod, Zeroable)]
#[repr(C)]
struct Instance {
    rect: [f32; 4],
    color: [f32; 4],
}

struct Batch {
    clip: Option<Rect>,
    texture: usize,
    instances: Range<u32>,
}

pub(crate) struct PreparedScene {
    clear: wgpu::Color,
    instances: wgpu::Buffer,
    textures: Vec<wgpu::BindGroup>,
    batches: Vec<Batch>,
}

pub(crate) struct Renderer {
    pub device: wgpu::Device,
    pub queue: wgpu::Queue,
    pipeline: wgpu::RenderPipeline,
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
        let shader = device.create_shader_module(wgpu::include_wgsl!("quad.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Silvan quads"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vertex"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Instance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x4],
                })],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fragment"),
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
        });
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

    pub fn prepare(&self, scene: &DisplayList) -> Result<PreparedScene, RenderError> {
        let mut instances = Vec::new();
        let mut batches: Vec<Batch> = Vec::new();
        let mut clips: Vec<Rect> = Vec::new();
        let mut textures = vec![self.white.clone()];
        let mut image_indices = HashMap::new();
        let image_layout = self.pipeline.get_bind_group_layout(1);
        for command in &scene.commands {
            let clip = clips.last().copied();
            let (rect, color, image) = match command {
                PaintCommand::PushClip(rect) => {
                    clips.push(clip.map_or(*rect, |parent| parent.intersect(*rect)));
                    continue;
                }
                PaintCommand::PopClip => {
                    clips.pop().ok_or("PopClip without a matching PushClip")?;
                    continue;
                }
                PaintCommand::FillRect(rect, color) => (*rect, linear(*color), None),
                PaintCommand::DrawImage(rect, image) => (*rect, [1.0; 4], Some(image)),
            };
            if rect.is_empty() || clip.is_some_and(|c| c.intersect(rect).is_empty()) {
                continue;
            }
            let texture = match image {
                Some(image) => {
                    self.validate_size(image.size())?;
                    *image_indices.entry(Arc::as_ptr(image)).or_insert_with(|| {
                        textures.push(upload(
                            &self.device,
                            &self.queue,
                            &image_layout,
                            image.size(),
                            image.pixels(),
                        ));
                        textures.len() - 1
                    })
                }
                None => 0,
            };
            let start = u32::try_from(instances.len())?;
            instances.push(Instance {
                rect: [rect.x, rect.y, rect.width, rect.height],
                color,
            });
            let end = start.checked_add(1).ok_or("too many paint commands")?;
            if let Some(batch) = batches
                .last_mut()
                .filter(|b| b.texture == texture && b.clip == clip)
            {
                batch.instances.end = end;
            } else {
                batches.push(Batch {
                    clip,
                    texture,
                    instances: start..end,
                });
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
            textures,
            batches,
        })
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
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.viewport_binding, &[]);
        pass.set_vertex_buffer(0, scene.instances.slice(..));
        for batch in &scene.batches {
            let [x, y, width, height] = scissor(batch.clip, size, scale);
            if width == 0 || height == 0 {
                continue;
            }
            pass.set_scissor_rect(x, y, width, height);
            pass.set_bind_group(1, &scene.textures[batch.texture], &[]);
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
