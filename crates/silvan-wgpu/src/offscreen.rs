use std::sync::mpsc;

use crate::{
    DisplayList, RenderError,
    renderer::{self, PreparedScene, Renderer, SRGB, texture_desc},
};

/// A reusable headless device and prepared display list.
pub struct OffscreenRenderer {
    renderer: Renderer,
    scene: PreparedScene,
}

impl OffscreenRenderer {
    pub fn new(scene: &DisplayList) -> Result<Self, RenderError> {
        Self::with_textures(scene, &crate::ExternalTextures::default())
    }
    pub fn with_textures(
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Self, RenderError> {
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let adapter = renderer::adapter(&instance, None)?;
        let mut renderer = Renderer::new(&adapter, SRGB, textures)?;
        let scene = renderer.prepare(scene, 1.0)?;
        Ok(Self { renderer, scene })
    }

    pub fn set_scene(&mut self, scene: &DisplayList) -> Result<(), RenderError> {
        self.scene = self.renderer.prepare(scene, self.scene.scale)?;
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
        let buffer_size = u64::from(stride) * u64::from(height);
        if buffer_size > device.limits().max_buffer_size {
            return Err("offscreen readback exceeds the device buffer limit".into());
        }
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
        let mut encoder = device.create_command_encoder(&Default::default());
        self.renderer.encode(
            &self.scene,
            &mut encoder,
            &texture.create_view(&Default::default()),
            [width, height],
            scale,
        )?;
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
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
        for scanline in mapped.chunks_exact(stride as usize) {
            pixels.extend_from_slice(&scanline[..row as usize]);
        }
        drop(mapped);
        buffer.unmap();
        Ok(pixels)
    }
}
