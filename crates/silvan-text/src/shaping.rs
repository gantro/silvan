use harfrust::{
    Buffer, GlyphId, ShaperFont, Tag,
    font::{Variation, glyph::outline::PathSink},
};
use kurbo::{Affine, BezPath, Shape};
use lru::LruCache;
use silvan_schema::{FaceId, FillRule, GlyphRun, Outline, PositionedGlyph, Rect};
use std::num::NonZeroUsize;

/// One face at an immutable variation location. Runs from it share glyph outlines.
pub struct Font {
    id: FaceId,
    inner: harfrust::Font,
    outlines: LruCache<u32, Option<Outline>>,
}
impl Font {
    pub fn from_bytes(bytes: Vec<u8>, face_index: u32) -> Result<Self, &'static str> {
        let font = harfrust::Font::new(bytes, face_index).ok_or("invalid font or face index")?;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Self::new(
            font,
            FaceId(NEXT.fetch_add(1, Ordering::Relaxed)),
        ))
    }
    pub fn id(&self) -> FaceId {
        self.id
    }

    pub(crate) fn covers(&self, cluster: &str) -> bool {
        let shaper = ShaperFont::new(&self.inner);
        cluster.chars().all(|c| {
            matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{e0100}'..='\u{e01ef}' | '\u{fe00}'..='\u{fe0f}' | '\u{2066}'..='\u{2069}')
                || shaper
                    .nominal_glyph(c as u32)
                    .is_some_and(|g| g.to_u32() != 0 &&
                        ((self.inner.color_glyphs().get(g).is_none() && !self.inner.bitmap_strikes().iter().any(|s|s.get(g).is_some())) || outline(&self.inner,g).is_ok()))
        })
    }
    fn new(inner: harfrust::Font, id: FaceId) -> Self {
        Self {
            id,
            inner,
            outlines: LruCache::new(NonZeroUsize::new(1024).unwrap()),
        }
    }
    pub fn with_variations(&self, axes: &[([u8; 4], f32)]) -> Self {
        let variations = axes
            .iter()
            .map(|(tag, value)| Variation::new(Tag::new(tag), *value));
        Self::new(
            self.inner.instance_builder().variations(variations).build(),
            self.id,
        )
    }

    /// Shape one horizontal script/direction run. The caller supplies its baseline at paint time.
    pub fn shape(&mut self, text: &str, size: f32) -> Result<GlyphRun, String> {
        self.shape_directed(text, size, None, "", "")
    }

    pub(crate) fn shape_directed(
        &mut self,
        text: &str,
        size: f32,
        rtl: Option<bool>,
        before: &str,
        after: &str,
    ) -> Result<GlyphRun, String> {
        if !size.is_finite() || size <= 0.0 || text.contains(['\n', '\r']) {
            return Err("shape requires one line and a positive finite logical size".into());
        }
        let mut buffer = Buffer::new();
        buffer.push_str(text);
        buffer.set_pre_context(before);
        buffer.set_post_context(after);
        if let Some(rtl) = rtl {
            buffer.set_direction(if rtl {
                harfrust::Direction::RightToLeft
            } else {
                harfrust::Direction::LeftToRight
            });
        }
        buffer.guess_segment_properties();
        let rtl = buffer.direction() == harfrust::Direction::RightToLeft;
        harfrust::shape(
            &ShaperFont::new(&self.inner),
            &mut buffer,
            Default::default(),
        )
        .map_err(|e| e.to_string())?;
        let unit = size / f32::from(self.inner.units_per_em());
        let mut pen = [0.0, 0.0];
        let mut glyphs = Vec::with_capacity(buffer.glyph_infos().len());
        for (info, pos) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
            let outline = match self.outlines.get(&info.glyph_id) {
                Some(path) => path.clone(),
                None => {
                    let path = outline(&self.inner, GlyphId::new(info.glyph_id))?;
                    self.outlines.put(info.glyph_id, path.clone());
                    path
                }
            };
            let advance = [pos.x_advance as f32 * unit, -pos.y_advance as f32 * unit];
            glyphs.push(PositionedGlyph {
                id: info.glyph_id,
                cluster: info.cluster,
                origin: [
                    pen[0] + pos.x_offset as f32 * unit,
                    pen[1] - pos.y_offset as f32 * unit,
                ],
                advance,
                outline,
            });
            pen[0] += advance[0];
            pen[1] += advance[1];
        }
        let metrics = self.inner.metrics();
        let line = if metrics.use_typo_metrics {
            metrics.typo_line.or(metrics.hhea_line)
        } else {
            metrics.hhea_line.or(metrics.typo_line)
        }
        .ok_or("face has no horizontal line metrics")?;
        Ok(GlyphRun {
            face: self.id,
            rtl,
            glyphs,
            size,
            advance: pen,
            ascent: line.ascender.to_f64() as f32 * unit,
            descent: -line.descender.to_f64() as f32 * unit,
        })
    }
}

#[derive(Default)]
struct Pen(BezPath);
impl PathSink for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((x as f64, y as f64));
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((x as f64, y as f64));
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to((a as f64, b as f64), (x as f64, y as f64));
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.curve_to(
            (a as f64, b as f64),
            (c as f64, d as f64),
            (x as f64, y as f64),
        );
    }
    fn close(&mut self) {
        self.0.close_path();
    }
}

fn outline(font: &harfrust::Font, id: GlyphId) -> Result<Option<Outline>, String> {
    let mut pen = Pen::default();
    if let Some(glyph) = font.outline_glyphs().get(id) {
        glyph
            .draw(&Default::default(), Default::default(), &mut pen)
            .map_err(|e| e.to_string())?;
    }
    let unit = 1.0 / f64::from(font.units_per_em());
    let path = Affine::scale_non_uniform(unit, -unit) * pen.0;
    let b = path.bounding_box();
    let bounds = Rect::new(
        b.x0 as f32,
        b.y0 as f32,
        b.width() as f32,
        b.height() as f32,
    );
    if bounds.is_empty() {
        if font.color_glyphs().get(id).is_some()
            || font.bitmap_strikes().iter().any(|s| s.get(id).is_some())
        {
            return Err(format!(
                "glyph {} has only color or bitmap data; select a monochrome fallback face",
                id.to_u32()
            ));
        }
        return Ok(None);
    }
    Ok(Some(Outline::new(path, bounds, FillRule::NonZero)?))
}
