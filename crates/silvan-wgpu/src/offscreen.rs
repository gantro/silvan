use std::sync::mpsc;

use crate::{
    DisplayList, RenderError,
    renderer::{self, PreparedScene, Renderer, SRGB, texture_desc},
};

/// A reusable headless device and prepared display list.
pub struct OffscreenRenderer {
    renderer: Renderer,
    scene: PreparedScene,
    adapter: wgpu::AdapterInfo,
    timer: Option<(wgpu::QuerySet, wgpu::Buffer)>,
    target: Option<ReadbackTarget>,
    pub last_frame: FrameProfile,
}

struct ReadbackTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameProfile {
    pub draw_calls: u32,
    /// Time between first and last render pass on timestamp-capable adapters.
    pub gpu_time: Option<std::time::Duration>,
    pub encode_time: std::time::Duration,
}

impl OffscreenRenderer {
    pub fn new(scene: &DisplayList) -> Result<Self, RenderError> {
        Self::with_textures(scene, &crate::ExternalTextures::default())
    }
    pub fn with_textures(
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Self, RenderError> {
        Self::create(scene, textures, false)
    }
    /// Request GPU timestamp queries when the selected backend supports them.
    pub fn profiled(scene: &DisplayList) -> Result<Self, RenderError> {
        Self::create(scene, &Default::default(), true)
    }
    /// Profile the Silvan passes of a scene containing application textures.
    /// Producer passes are included in encode time, outside the GPU timestamps.
    pub fn profiled_with_textures(
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Self, RenderError> {
        Self::create(scene, textures, true)
    }
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter
    }
    fn create(
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
        profiling: bool,
    ) -> Result<Self, RenderError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = renderer::adapter(&instance, None)?;
        let mut renderer = Renderer::new(&adapter, SRGB, textures, profiling)?;
        let scene = renderer.prepare(scene, 1.0, None)?;
        let timer = renderer
            .device
            .features()
            .contains(wgpu::Features::TIMESTAMP_QUERY)
            .then(|| {
                let query = renderer.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("Silvan frame time"),
                    ty: wgpu::QueryType::Timestamp,
                    count: 2,
                });
                let resolve = renderer.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Silvan timestamps"),
                    size: 16,
                    usage: wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
                    mapped_at_creation: false,
                });
                (query, resolve)
            });
        Ok(Self {
            renderer,
            scene,
            adapter: adapter.get_info(),
            timer,
            target: None,
            last_frame: Default::default(),
        })
    }

    pub fn set_scene(&mut self, scene: &DisplayList) -> Result<(), RenderError> {
        self.set_scene_at_scale(scene, self.scene.scale)
    }
    pub fn set_scene_at_scale(
        &mut self,
        scene: &DisplayList,
        scale: f32,
    ) -> Result<(), RenderError> {
        if !scale.is_finite() || scale <= 0. {
            return Err("invalid device scale".into());
        }
        self.scene = self.renderer.prepare(scene, scale, Some(&self.scene))?;
        Ok(())
    }

    #[cfg(any(feature = "raster-text", feature = "slug"))]
    pub fn glyph_cache_stats(&self) -> crate::GlyphCacheStats {
        self.renderer.glyphs.stats
    }

    /// Render to physical pixels. Returns tightly packed, top-to-bottom RGBA8 rows.
    /// RGB encodes the premultiplied linear-light result in sRGB. Alpha is linear.
    pub fn render(&mut self, width: u32, height: u32, scale: f32) -> Result<Vec<u8>, RenderError> {
        self.renderer.validate_size([width, height])?;
        self.renderer.refresh_scale(&mut self.scene, scale)?;
        let device = self.renderer.device.clone();
        let row = width * 4;
        let stride = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let pixel_bytes = u64::from(stride) * u64::from(height);
        let buffer_size = pixel_bytes + if self.timer.is_some() { 16 } else { 0 };
        if buffer_size > device.limits().max_buffer_size {
            return Err("offscreen readback exceeds the device buffer limit".into());
        }
        // Cache only the last size. Restore the target only after a successful
        // unmap, so a failed readback never leaves a mapped buffer in the cache.
        let target = self
            .target
            .take()
            .filter(|t| t.texture.width() == width && t.texture.height() == height)
            .unwrap_or_else(|| {
                let texture = device.create_texture(&texture_desc(
                    "Silvan offscreen",
                    [width, height],
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                ));
                let buffer = device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Silvan readback"),
                    size: buffer_size,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                let view = texture.create_view(&Default::default());
                ReadbackTarget {
                    texture,
                    view,
                    buffer,
                }
            });
        let ReadbackTarget {
            texture,
            view,
            buffer,
        } = &target;
        let mut encoder = device.create_command_encoder(&Default::default());
        let start = std::time::Instant::now();
        let draw_calls = self.renderer.encode(
            &self.scene,
            &mut encoder,
            view,
            [width, height],
            scale,
            self.timer.as_ref().map(|(q, _)| q),
        )?;
        let encode_time = start.elapsed();
        if let Some((q, resolve)) = &self.timer {
            encoder.resolve_query_set(q, 0..2, resolve, 0);
            encoder.copy_buffer_to_buffer(resolve, 0, buffer, pixel_bytes, 16);
        }
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(stride),
                    rows_per_image: None,
                },
            },
            texture.size(),
        );
        let submission = self
            .renderer
            .queue
            .submit([encoder.finish()])
            .ok_or("offscreen submission failed")?;
        let (sender, receiver) = mpsc::channel();
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: None,
        })?;
        receiver.recv()??;
        let mapped = slice.get_mapped_range()?;
        let mut pixels = Vec::with_capacity(row as usize * height as usize);
        let (image, stamps) = mapped.split_at(pixel_bytes as usize);
        let gpu_time = self.timer.as_ref().and_then(|_| {
            let begin = u64::from_ne_bytes(stamps[..8].try_into().unwrap());
            let end = u64::from_ne_bytes(stamps[8..].try_into().unwrap());
            end.checked_sub(begin).map(|ticks| {
                std::time::Duration::from_secs_f64(
                    ticks as f64 * f64::from(self.renderer.queue.get_timestamp_period()) / 1e9,
                )
            })
        });
        self.last_frame = FrameProfile {
            draw_calls,
            encode_time,
            gpu_time,
        };
        if row == stride {
            pixels.extend_from_slice(image);
        } else {
            for scanline in image.chunks_exact(stride as usize) {
                pixels.extend_from_slice(&scanline[..row as usize]);
            }
        }
        drop(mapped);
        buffer.unmap();
        self.target = Some(target);
        Ok(pixels)
    }
}
