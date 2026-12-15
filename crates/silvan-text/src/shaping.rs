use harfrust::{
    Buffer, GlyphId, ShaperFont, Tag,
    font::{Variation, glyph::outline::PathSink},
};
use kurbo::{Affine, BezPath, Shape};
use lru::LruCache;
use read_fonts::TableProvider;
use silvan_schema::{FaceId, FillRule, GlyphBitmap, GlyphRun, Outline, PositionedGlyph, Rect};
use std::num::NonZeroUsize;

#[derive(Clone)]
struct GlyphInk {
    outline: Option<Outline>,
    bitmap: Option<GlyphBitmap>,
}

pub(crate) fn ignorable(c: char) -> bool {
    matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}' | '\u{e0100}'..='\u{e01ef}' | '\u{fe00}'..='\u{fe0f}' | '\u{2066}'..='\u{2069}')
}
/// One face at an immutable variation location. Runs from it share glyph outlines.
pub struct Font {
    id: FaceId,
    inner: harfrust::Font,
    ink: LruCache<u32, GlyphInk>,
    bitmap_bytes: usize,
    // Only faces with alternative ink need to probe substituted grapheme glyphs.
    coverage: Option<LruCache<String, bool>>,
}
impl Font {
    pub fn from_bytes(
        bytes: Vec<u8>,
        face_index: u32,
    ) -> Result<Self, silvan_schema::error::SetupError> {
        let font = harfrust::Font::new(bytes, face_index).ok_or(
            silvan_schema::error::SetupError::InvalidFont("invalid font or face index"),
        )?;
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        Ok(Self::new(
            font,
            FaceId(NEXT.fetch_add(1, Ordering::Relaxed)),
        ))
    }
    pub(crate) fn generic(&self) -> &'static str {
        let tables = self.inner.tables();
        if tables.post().is_ok_and(|p| p.is_fixed_pitch() != 0) {
            return "monospace";
        }
        if let Ok(os) = tables.os2() {
            match os.s_family_class() >> 8 {
                1..=7 => return "serif",
                10 => return "cursive",
                9 | 12 => return "fantasy",
                _ => {}
            }
            if matches!(os.panose_10(), [2, 2..=10, ..]) {
                return "serif";
            }
        }
        "sans-serif"
    }
    pub(crate) fn underline(&self, size: f32) -> Option<f32> {
        let thickness = self
            .inner
            .tables()
            .post()
            .ok()?
            .underline_thickness()
            .to_i16() as f32;
        (thickness > 0.).then(|| thickness * size / f32::from(self.inner.units_per_em()))
    }
    pub fn id(&self) -> FaceId {
        self.id
    }

    pub(crate) fn covers(&mut self, cluster: &str) -> bool {
        let shaper = ShaperFont::new(&self.inner);
        if !cluster.chars().all(|c| {
            ignorable(c)
                || shaper
                    .nominal_glyph(c as u32)
                    .is_some_and(|id| id.to_u32() != 0)
        }) {
            return false;
        }
        let Some(cache) = &mut self.coverage else {
            return true;
        };
        if cluster.chars().all(|c| c.is_whitespace() || ignorable(c)) {
            return true;
        }
        if let Some(&covered) = cache.get(cluster) {
            return covered;
        }
        // A variation selector or joiner may substitute a different glyph from
        // the nominal cmap entry. Test the resulting ink once per grapheme.
        let covered = self.shape(cluster, 1.).is_ok_and(|run| {
            run.glyphs.iter().all(|g| g.id != 0)
                && run
                    .glyphs
                    .iter()
                    .any(|g| g.bitmap.is_some() || g.outline.is_some())
        });
        self.coverage
            .as_mut()
            .unwrap()
            .put(cluster.to_owned(), covered);
        covered
    }
    fn glyph_ink(&mut self, id: GlyphId) -> Result<GlyphInk, String> {
        if let Some(ink) = self.ink.get(&id.to_u32()) {
            return Ok(ink.clone());
        }
        #[cfg(feature = "raster-text")]
        let bitmap = crate::bitmap::decode(&self.inner, id);
        #[cfg(not(feature = "raster-text"))]
        let bitmap = None;
        let outline = outline(&self.inner, id)?;
        if bitmap.is_none()
            && outline.is_none()
            && (self.inner.color_glyphs().get(id).is_some()
                || self
                    .inner
                    .tables()
                    .svg()
                    .is_ok_and(|svg| svg.glyph_data(id).is_some())
                || self
                    .inner
                    .bitmap_strikes()
                    .iter()
                    .any(|s| s.get(id).is_some()))
        {
            return Err(format!(
                "no supported outline or bitmap for glyph {}",
                id.to_u32()
            ));
        }
        let ink = GlyphInk { outline, bitmap };
        // Runs keep owning their pixels after the CPU lookup cache evicts them.
        const BITMAP_BUDGET: usize = 8 * 1024 * 1024;
        let bytes = |ink: &GlyphInk| ink.bitmap.as_ref().map_or(0, |b| b.image().pixels().len());
        let cost = bytes(&ink);
        while self.bitmap_bytes + cost > BITMAP_BUDGET || self.ink.len() == self.ink.cap().get() {
            let (_, evicted) = self.ink.pop_lru().expect("nonempty glyph cache");
            self.bitmap_bytes -= bytes(&evicted);
        }
        self.bitmap_bytes += cost;
        self.ink.put(id.to_u32(), ink.clone());
        Ok(ink)
    }
    fn new(inner: harfrust::Font, id: FaceId) -> Self {
        let has_alternative_ink = !inner.bitmap_strikes().is_empty()
            || !inner.color_glyphs().is_empty()
            || inner.tables().svg().is_ok();
        Self {
            id,
            inner,
            coverage: has_alternative_ink.then(|| LruCache::new(NonZeroUsize::new(256).unwrap())),
            bitmap_bytes: 0,
            ink: LruCache::new(NonZeroUsize::new(1024).unwrap()),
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
        self.shape_directed(text, size, None, "", "", Default::default())
    }

    pub(crate) fn shape_directed(
        &mut self,
        text: &str,
        size: f32,
        rtl: Option<bool>,
        before: &str,
        after: &str,
        numeric: crate::paragraph::NumericSpacing,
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
        use crate::paragraph::NumericSpacing;
        let feature = match numeric {
            NumericSpacing::Normal => None,
            NumericSpacing::Tabular => Some(harfrust::Feature::new(Tag::new(b"tnum"), 1, ..)),
            NumericSpacing::Proportional => Some(harfrust::Feature::new(Tag::new(b"pnum"), 1, ..)),
        };
        harfrust::shape(
            &ShaperFont::new(&self.inner),
            &mut buffer,
            harfrust::ShapeOptions::default().features(feature.as_slice()),
        )
        .map_err(|e| e.to_string())?;
        let unit = size / f32::from(self.inner.units_per_em());
        let mut pen = [0.0, 0.0];
        let mut glyphs = Vec::with_capacity(buffer.glyph_infos().len());
        for (info, pos) in buffer.glyph_infos().iter().zip(buffer.glyph_positions()) {
            let GlyphInk { outline, bitmap } = self.glyph_ink(GlyphId::new(info.glyph_id))?;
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
                bitmap,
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
        return Ok(None);
    }
    Ok(Some(Outline::new(path, bounds, FillRule::NonZero)?))
}
