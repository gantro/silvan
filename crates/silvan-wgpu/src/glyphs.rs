use crate::{RenderError, renderer::Sample};
use silvan_schema::{GlyphRun, Outline, Rect, TextRenderMode};
#[cfg(feature = "raster-text")]
use std::collections::{HashMap, VecDeque};
#[cfg(feature = "slug")]
use {
    lru::LruCache,
    std::num::NonZeroUsize,
    wgpu::util::{DeviceExt, TextureDataOrder},
};

/// Cumulative device-local cache activity. Raster evictions count whole pages.
/// Slug uploads and evictions count individual glyph, icon or canvas path geometries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GlyphCacheStats {
    /// Payload written to atlas and geometry textures since device creation.
    pub upload_bytes: u64,
    /// Cache-owned texture bytes. Prepared scenes may retain evicted bindings.
    pub raster_bytes: usize,
    pub slug_bytes: usize,
    pub raster_hits: u64,
    pub raster_uploads: u64,
    pub slug_hits: u64,
    pub slug_uploads: u64,
    pub atlas_evictions: u64,
    pub slug_evictions: u64,
}

pub(crate) struct GlyphResources {
    device: wgpu::Device,
    queue: wgpu::Queue,
    layout: wgpu::BindGroupLayout,
    pub stats: GlyphCacheStats,
    #[cfg(feature = "raster-text")]
    pages: VecDeque<AtlasPage>,
    #[cfg(feature = "slug")]
    paths: LruCache<Outline, (Sample, usize)>,
    #[cfg(feature = "slug")]
    path_bytes: usize,
}

impl GlyphResources {
    pub fn prepare_run(
        &mut self,
        run: &GlyphRun,
        baseline: [f32; 2],
        mode: TextRenderMode,
        _automatic: bool,
        scale: f32,
        mut emit: impl FnMut(Rect, Sample) -> Result<(), RenderError>,
    ) -> Result<(), RenderError> {
        if !baseline.iter().all(|v| v.is_finite())
            || !run.size.is_finite()
            || run.size <= 0.
            || !scale.is_finite()
            || scale <= 0.
        {
            return Err("invalid text baseline, size or device scale".into());
        }
        let mode = match mode {
            TextRenderMode::Auto if cfg!(feature = "raster-text") => TextRenderMode::Raster,
            TextRenderMode::Auto => TextRenderMode::Slug,
            explicit => explicit,
        };
        if (mode == TextRenderMode::Raster && !cfg!(feature = "raster-text"))
            || (mode == TextRenderMode::Slug && !cfg!(feature = "slug"))
        {
            return Err(format!("requested {mode:?} text provider is disabled").into());
        }
        for g in &run.glyphs {
            let origin = [baseline[0] + g.origin[0], baseline[1] + g.origin[1]];
            let destination = |b: Rect| {
                Rect::new(
                    origin[0] + b.x * run.size,
                    origin[1] + b.y * run.size,
                    b.width * run.size,
                    b.height * run.size,
                )
            };
            if let Some(bitmap) = &g.bitmap {
                #[cfg(feature = "raster-text")]
                {
                    emit(destination(bitmap.bounds()), self.bitmap(bitmap)?)?;
                    continue;
                }
                #[cfg(not(feature = "raster-text"))]
                if g.outline.is_none() {
                    let _ = bitmap;
                    return Err("bitmap glyph requires raster-text".into());
                }
            }
            let Some(path) = g.outline.as_ref() else {
                continue;
            };
            match mode {
                #[cfg(feature = "raster-text")]
                TextRenderMode::Raster => {
                    match self.raster(path, run.size, origin, scale) {
                        Ok((rect, sample)) => emit(rect, sample)?,
                        // A mask can exceed the atlas limit at large sizes. The
                        // retained outline remains drawable at the requested scale.
                        #[cfg(feature = "slug")]
                        Err(_) if _automatic => emit(destination(path.bounds()), self.slug(path)?)?,
                        Err(error) => return Err(error),
                    }
                }
                #[cfg(feature = "slug")]
                TextRenderMode::Slug => emit(destination(path.bounds()), self.slug(path)?)?,
                _ => unreachable!("provider resolved before glyph preparation"),
            }
        }
        Ok(())
    }
    pub fn new(device: &wgpu::Device, queue: &wgpu::Queue, layout: &wgpu::BindGroupLayout) -> Self {
        Self {
            device: device.clone(),
            queue: queue.clone(),
            layout: layout.clone(),
            stats: Default::default(),
            #[cfg(feature = "raster-text")]
            pages: VecDeque::new(),
            #[cfg(feature = "slug")]
            paths: LruCache::new(NonZeroUsize::new(512).unwrap()),
            #[cfg(feature = "slug")]
            path_bytes: 0,
        }
    }

    fn binding(&self, texture: &wgpu::Texture) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Silvan glyph resource"),
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(
                    &texture.create_view(&Default::default()),
                ),
            }],
        })
    }

    #[cfg(feature = "slug")]
    pub fn slug(&mut self, outline: &Outline) -> Result<Sample, RenderError> {
        if let Some((sample, _)) = self.paths.get(outline) {
            self.stats.slug_hits += 1;
            return Ok(sample.clone());
        }
        let mut texels = match outline.slug_bands() {
            Some(bands) => bands.to_vec(),
            None => silvan_vector::encode_slug(outline)?,
        };
        let width = texels.len().min(256);
        let height = texels.len().div_ceil(width);
        if height > self.device.limits().max_texture_dimension_2d as usize {
            return Err("Slug geometry exceeds device limits".into());
        }
        texels.resize(width * height, [0.; 4]);
        let mut desc = crate::renderer::texture_desc(
            "Silvan Slug bands",
            [width as u32, height as u32],
            wgpu::TextureUsages::TEXTURE_BINDING,
        );
        desc.format = wgpu::TextureFormat::Rgba32Float;
        let texture = self.device.create_texture_with_data(
            &self.queue,
            &desc,
            TextureDataOrder::LayerMajor,
            bytemuck::cast_slice(&texels),
        );
        let sample = Sample::new(crate::renderer::Kind::Slug, self.binding(&texture));
        self.stats.slug_uploads += 1;
        let bytes = texels.len() * 16;
        silvan_schema::profile::Counter::SlugBytes.add(bytes as u64);
        self.stats.upload_bytes += bytes as u64;
        const BUDGET: usize = 8 * 1024 * 1024;
        if bytes <= BUDGET {
            while self.path_bytes + bytes > BUDGET || self.paths.len() == self.paths.cap().get() {
                let (_, (_, cost)) = self.paths.pop_lru().expect("nonempty geometry cache");
                self.path_bytes -= cost;
                self.stats.slug_evictions += 1;
            }
            self.paths.put(outline.clone(), (sample.clone(), bytes));
            self.path_bytes += bytes;
            self.stats.slug_bytes = self.path_bytes;
        }
        Ok(sample)
    }

    #[cfg(feature = "raster-text")]
    pub fn raster(
        &mut self,
        outline: &Outline,
        size: f32,
        origin: [f32; 2],
        scale: f32,
    ) -> Result<(Rect, Sample), RenderError> {
        let ppem = size * scale;
        // Quantize only bitmap placement. The run keeps its exact logical pen.
        let snapped = origin.map(|p| (p * scale * 4.0).round() * 0.25);
        let baseline = snapped.map(f32::floor);
        let phase = snapped.map(|p| ((p - p.floor()) * 4.0) as u8);
        let key = RasterKey::Mask {
            outline: outline.clone(),
            ppem: ppem.to_bits(),
            phase,
        };
        let (slot, sample) = if let Some(hit) = self.cached(&key) {
            hit
        } else {
            let mask = silvan_text::rasterize(outline, ppem, phase)?;
            self.upload(key, mask.size, mask.bearing, &mask.coverage)?
        };
        Ok((
            Rect::new(
                (baseline[0] + slot.bearing[0]) / scale,
                (baseline[1] + slot.bearing[1]) / scale,
                slot.size[0] as f32 / scale,
                slot.size[1] as f32 / scale,
            ),
            sample,
        ))
    }

    #[cfg(feature = "raster-text")]
    fn bitmap(&mut self, bitmap: &silvan_schema::GlyphBitmap) -> Result<Sample, RenderError> {
        let key = RasterKey::Color(bitmap.clone());
        if let Some((_, hit)) = self.cached(&key) {
            return Ok(hit);
        }
        let image = bitmap.image();
        Ok(self.upload(key, image.size(), [0.; 2], image.pixels())?.1)
    }
    #[cfg(feature = "raster-text")]
    fn cached(&mut self, key: &RasterKey) -> Option<(Slot, Sample)> {
        for page in self.pages.iter().rev() {
            if let Some(slot) = page.glyphs.get(key) {
                self.stats.raster_hits += 1;
                return Some((*slot, page.sample(slot)));
            }
        }
        None
    }
    #[cfg(feature = "raster-text")]
    fn upload(
        &mut self,
        key: RasterKey,
        [w, h]: [u32; 2],
        bearing: [f32; 2],
        pixels: &[u8],
    ) -> Result<(Slot, Sample), RenderError> {
        let channels = if matches!(key, RasterKey::Color(_)) {
            4
        } else {
            1
        };
        let side = 512.max(w).max(h);
        let bytes = u64::from(side)
            .saturating_pow(2)
            .saturating_mul(u64::from(channels));
        const BUDGET: usize = 4 * 1024 * 1024;
        if bytes > BUDGET as u64 || w == 0 || h == 0 {
            return Err("glyph exceeds raster atlas budget".into());
        }
        let bytes = bytes as usize;
        let existing = self
            .pages
            .iter_mut()
            .enumerate()
            .rev()
            .filter(|(_, p)| p.channels == channels)
            .find_map(|(i, p)| Some((i, p.allocate(w, h)?)));
        let (index, xy) = if let Some(slot) = existing {
            slot
        } else {
            let mut desc = crate::renderer::texture_desc(
                "Silvan glyph atlas",
                [side, side],
                wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            );
            desc.format = if channels == 4 {
                crate::renderer::SRGB
            } else {
                wgpu::TextureFormat::R8Unorm
            };
            let texture = self.device.create_texture(&desc);
            let binding = self.binding(&texture);
            while self.pages.len() >= 4 || self.stats.raster_bytes + bytes > BUDGET {
                let old = self.pages.pop_front().expect("nonempty atlas");
                self.stats.raster_bytes -=
                    old.side as usize * old.side as usize * old.channels as usize;
                self.stats.atlas_evictions += 1;
            }
            let mut page = AtlasPage {
                side,
                channels,
                texture,
                binding,
                glyphs: HashMap::new(),
                x: 0,
                y: 0,
                row: 0,
            };
            let xy = page.allocate(w, h).expect("new page fits glyph");
            self.pages.push_back(page);
            self.stats.raster_bytes += bytes;
            (self.pages.len() - 1, xy)
        };
        let page = &mut self.pages[index];
        let mut dest = page.texture.as_image_copy();
        dest.origin = wgpu::Origin3d {
            x: xy[0],
            y: xy[1],
            z: 0,
        };
        self.queue.write_texture(
            dest,
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(w * channels),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
        );
        let slot = Slot {
            xy,
            size: [w, h],
            bearing,
        };
        let sample = page.sample(&slot);
        page.glyphs.insert(key, slot);
        self.stats.raster_uploads += 1;
        silvan_schema::profile::Counter::RasterBytes.add(pixels.len() as u64);
        self.stats.upload_bytes += pixels.len() as u64;
        Ok((slot, sample))
    }
}

#[cfg(feature = "raster-text")]
#[derive(Hash, PartialEq, Eq)]
enum RasterKey {
    Color(silvan_schema::GlyphBitmap),
    Mask {
        outline: Outline,
        ppem: u32,
        phase: [u8; 2],
    },
}
#[cfg(feature = "raster-text")]
#[derive(Clone, Copy)]
struct Slot {
    xy: [u32; 2],
    size: [u32; 2],
    bearing: [f32; 2],
}
#[cfg(feature = "raster-text")]
struct AtlasPage {
    channels: u32,
    side: u32,
    texture: wgpu::Texture,
    binding: wgpu::BindGroup,
    glyphs: HashMap<RasterKey, Slot>,
    x: u32,
    y: u32,
    row: u32,
}
#[cfg(feature = "raster-text")]
impl AtlasPage {
    fn allocate(&mut self, w: u32, h: u32) -> Option<[u32; 2]> {
        if w > self.side || h > self.side {
            return None;
        }
        let wrap = self.x + w > self.side;
        let (x, y) = if wrap {
            (0, self.y + self.row)
        } else {
            (self.x, self.y)
        };
        if y + h > self.side {
            return None;
        }
        self.x = x + w;
        self.y = y;
        self.row = if wrap { h } else { self.row.max(h) };
        Some([x, y])
    }
    fn sample(&self, slot: &Slot) -> Sample {
        let [w, h] = slot.size.map(|x| x as f32);
        let kind = if self.channels == 4 {
            crate::renderer::Kind::Image
        } else {
            crate::renderer::Kind::Raster
        };
        let mut sample = Sample::new(kind, self.binding.clone());
        sample.uv = [slot.xy[0] as f32, slot.xy[1] as f32, w, h].map(|v| v / self.side as f32);
        sample
    }
}
