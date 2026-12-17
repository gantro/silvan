use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};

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
    profiling: bool,
    readback: Option<ReadbackProfile>,
    target: Option<ReadbackTarget>,
    pub last_frame: FrameProfile,
}

struct ReadbackTarget {
    texture: wgpu::Texture,
    view: wgpu::TextureView,
    buffer: wgpu::Buffer,
    mapping: Arc<OnceLock<Result<(), wgpu::BufferAsyncError>>>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameProfile {
    pub draw_calls: u32,
    /// Time between first and last render pass on timestamp-capable adapters.
    pub gpu_time: Option<std::time::Duration>,
    pub encode_time: std::time::Duration,
}

/// Instance buffer work for the last encoded frame.
#[derive(Clone, Copy, Debug, Default)]
pub struct InstanceUpload {
    /// Bytes of pending instance records considered for this draw.
    pub payload_bytes: u64,
    /// Actual bytes sent, excluding unchanged records.
    pub written_bytes: u64,
    /// Direct queue writes plus contiguous staging allocations.
    pub write_calls: u64,
    /// Separate runs of changed instances at their original buffer offsets.
    pub changed_ranges: u64,
    /// CPU comparison and transfer recording on profiled renderers.
    pub cpu_time: Option<Duration>,
}

/// Disjoint CPU intervals following scene encoding. GPU work overlaps these intervals.
#[derive(Clone, Copy, Debug, Default)]
pub struct ReadbackProfile {
    /// Recording copies and query resolves, then finishing the command buffer.
    pub finish: Duration,
    pub submit: Duration,
    pub map_request: Duration,
    /// Blocking device poll, including any map callbacks dispatched by the driver.
    pub wait: Duration,
    /// Receiving the map result and obtaining the mapped range after polling.
    pub map_finish: Duration,
    /// Allocating the output and packing RGBA rows without padding.
    pub pixel_copy: Duration,
    pub unmap: Duration,
    /// GPU timestamps bracketing the texture-to-buffer copy when supported.
    pub gpu_copy: Option<Duration>,
}

fn gpu_interval(stamps: &[u8], period: f32) -> Option<Duration> {
    let begin = u64::from_ne_bytes(stamps[..8].try_into().unwrap());
    let end = u64::from_ne_bytes(stamps[8..16].try_into().unwrap());
    Duration::try_from_secs_f64(end.checked_sub(begin)? as f64 * f64::from(period) / 1e9).ok()
}

impl OffscreenRenderer {
    pub fn new(scene: &DisplayList) -> Result<Self, silvan_schema::error::Error> {
        Self::with_textures(scene, &crate::ExternalTextures::default())
    }
    pub fn with_textures(
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Self, silvan_schema::error::Error> {
        Self::create(scene, textures, false).map_err(silvan_schema::error::Error::Render)
    }
    /// Request GPU timestamp queries when the selected backend supports them.
    pub fn profiled(scene: &DisplayList) -> Result<Self, silvan_schema::error::Error> {
        Self::create(scene, &Default::default(), true).map_err(silvan_schema::error::Error::Render)
    }
    /// Profile the Silvan passes of a scene containing application textures.
    /// Producer passes are included in encode time, outside the GPU timestamps.
    pub fn profiled_with_textures(
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Self, silvan_schema::error::Error> {
        Self::create(scene, textures, true).map_err(silvan_schema::error::Error::Render)
    }
    pub fn adapter_info(&self) -> &wgpu::AdapterInfo {
        &self.adapter
    }
    /// The last completed readback on a profiled renderer, even without GPU timestamps.
    pub fn last_readback(&self) -> Option<ReadbackProfile> {
        self.readback
    }
    /// The last frame's actual instance transfers. Repeated draws need no new uploads.
    pub fn last_instance_upload(&self) -> InstanceUpload {
        self.renderer.upload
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
                let count = if renderer
                    .device
                    .features()
                    .contains(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
                {
                    4
                } else {
                    2
                };
                let query = renderer.device.create_query_set(&wgpu::QuerySetDescriptor {
                    label: Some("Silvan frame time"),
                    ty: wgpu::QueryType::Timestamp,
                    count,
                });
                let resolve = renderer.device.create_buffer(&wgpu::BufferDescriptor {
                    label: Some("Silvan timestamps"),
                    size: u64::from(count) * 8,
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
            profiling,
            readback: None,
            target: None,
            last_frame: Default::default(),
        })
    }

    /// Adopt new registrations from the registry passed to with_textures before
    /// setting a new scene. Failed factories are isolated per ID and device.
    pub fn sync_textures(
        &mut self,
        textures: &crate::ExternalTextures,
    ) -> Result<(), silvan_schema::error::Error> {
        self.renderer
            .sync_textures(textures)
            .map_err(silvan_schema::error::Error::Render)
    }

    /// Inspect a registration without allocating a target or invoking a factory.
    pub fn texture_status(
        &self,
        id: silvan_schema::canvas::ExternalTextureId,
    ) -> crate::TextureStatus {
        self.renderer.external.status(id)
    }

    /// Drop retired device bindings immediately during idle time. Preparation
    /// and rendering also perform this collection automatically.
    pub fn collect_retired_textures(&mut self) {
        self.renderer.collect_retired_textures();
    }
    pub fn set_scene(&mut self, scene: &DisplayList) -> Result<(), silvan_schema::error::Error> {
        self.set_scene_at_scale(scene, self.scene.scale)
    }
    pub fn set_scene_at_scale(
        &mut self,
        scene: &DisplayList,
        scale: f32,
    ) -> Result<(), silvan_schema::error::Error> {
        if !scale.is_finite() || scale <= 0. {
            return Err(silvan_schema::error::Error::Render(
                "invalid device scale".into(),
            ));
        }
        self.scene = self
            .renderer
            .prepare(scene, scale, Some(&mut self.scene))
            .map_err(silvan_schema::error::Error::Render)?;
        Ok(())
    }

    #[cfg(any(feature = "raster-text", feature = "slug"))]
    pub fn glyph_cache_stats(&self) -> crate::GlyphCacheStats {
        self.renderer.glyphs.stats
    }

    /// Render to physical pixels. Returns tightly packed, top-to-bottom RGBA8 rows.
    /// RGB encodes the premultiplied linear-light result in sRGB. Alpha is linear.
    pub fn render(
        &mut self,
        width: u32,
        height: u32,
        scale: f32,
    ) -> Result<Vec<u8>, silvan_schema::error::Error> {
        self.read_pixels(width, height, scale)
            .map_err(silvan_schema::error::Error::Render)
    }
    fn read_pixels(&mut self, width: u32, height: u32, scale: f32) -> Result<Vec<u8>, RenderError> {
        self.renderer.validate_size([width, height])?;
        self.renderer.refresh_scale(&mut self.scene, scale)?;
        let device = self.renderer.device.clone();
        let row = width * 4;
        let stride = row.next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let pixel_bytes = u64::from(stride) * u64::from(height);
        let stamp_bytes = self.timer.as_ref().map_or(0, |(_, resolve)| resolve.size());
        let buffer_size = pixel_bytes + stamp_bytes;
        if buffer_size > device.limits().max_buffer_size {
            return Err("offscreen readback exceeds the device buffer limit".into());
        }
        // Cache only the last size. Restore the target only after a successful
        // unmap, so a failed readback never leaves a mapped buffer in the cache.
        let mut target = self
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
                    mapping: Arc::default(),
                }
            });
        let ReadbackTarget {
            texture,
            view,
            buffer,
            mapping,
        } = &mut target;
        let mut encoder = device.create_command_encoder(&Default::default());
        let start = Instant::now();
        let draw_calls = self.renderer.encode(
            &mut self.scene,
            &mut encoder,
            view,
            [width, height],
            scale,
            self.timer.as_ref().map(|(q, _)| (q, false)),
        )?;
        let encode_time = start.elapsed();
        let mut mark = self.profiling.then(Instant::now);
        let mut lap = || {
            mark.as_mut().map_or(Duration::ZERO, |last| {
                let now = Instant::now();
                now.duration_since(std::mem::replace(last, now))
            })
        };
        if let Some((q, _)) = &self.timer
            && stamp_bytes == 32
        {
            encoder.write_timestamp(q, 2);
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
        if let Some((q, resolve)) = &self.timer {
            if stamp_bytes == 32 {
                encoder.write_timestamp(q, 3);
            }
            encoder.resolve_query_set(q, 0..(stamp_bytes / 8) as u32, resolve, 0);
            encoder.copy_buffer_to_buffer(resolve, 0, buffer, pixel_bytes, stamp_bytes);
        }
        let commands = encoder.finish();
        let finish = lap();
        let submission = self
            .renderer
            .queue
            .submit([commands])
            .ok_or("offscreen submission failed")?;
        let submit = lap();
        // Each target has at most one map in flight. Reuse the completion
        // slot after unmapping rather than creating a channel per frame.
        Arc::make_mut(mapping).take();
        let completion = mapping.clone();
        let slice = buffer.slice(..);
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = completion.set(result);
        });
        let map_request = lap();
        device.poll(wgpu::PollType::Wait {
            submission_index: Some(submission),
            timeout: None,
        })?;
        let wait = lap();
        mapping.wait().clone()?;
        let mapped = slice.get_mapped_range()?;
        let map_finish = lap();
        let mut pixels = Vec::with_capacity(row as usize * height as usize);
        let (image, stamps) = mapped.split_at(pixel_bytes as usize);
        if row == stride {
            pixels.extend_from_slice(image);
        } else {
            for scanline in image.chunks_exact(stride as usize) {
                pixels.extend_from_slice(&scanline[..row as usize]);
            }
        }
        let pixel_copy = lap();
        let (gpu_time, gpu_copy) = if self.timer.is_some() {
            let period = self.renderer.queue.get_timestamp_period();
            (
                gpu_interval(stamps, period),
                stamps.get(16..32).and_then(|s| gpu_interval(s, period)),
            )
        } else {
            (None, None)
        };
        lap();
        drop(mapped);
        buffer.unmap();
        let unmap = lap();
        self.last_frame = FrameProfile {
            draw_calls,
            encode_time,
            gpu_time,
        };
        self.readback = self.profiling.then_some(ReadbackProfile {
            finish,
            submit,
            map_request,
            wait,
            map_finish,
            pixel_copy,
            unmap,
            gpu_copy,
        });
        self.target = Some(target);
        Ok(pixels)
    }
}
