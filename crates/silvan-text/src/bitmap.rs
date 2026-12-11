use harfrust::{
    Font, GlyphId,
    font::glyph::bitmap::{BitmapGlyph, Origin, Pixels},
};
use silvan_schema::{GlyphBitmap, Image, Rect};
use std::io::Cursor;

/// Retain the highest resolution supported strike. Zoom changes its destination,
/// never shaping metrics or the identity of the cached pixels.
pub(super) fn decode(font: &Font, id: GlyphId) -> Option<GlyphBitmap> {
    let mut strikes: Vec<_> = font
        .bitmap_strikes()
        .iter()
        .filter_map(|s| s.get(id))
        .collect();
    strikes.sort_by_key(|g| std::cmp::Reverse(g.ppem()));
    strikes
        .into_iter()
        .find_map(|g| decode_png(g, f32::from(font.units_per_em())))
}
fn decode_png(g: BitmapGlyph<'_>, upem: f32) -> Option<GlyphBitmap> {
    let Pixels::Png(bytes) = g.pixels() else {
        return None;
    };
    let (w, h) = (g.width(), g.height());
    if g.ppem_x() == 0 || g.ppem_y() == 0 || !(1..=1024).contains(&w) || !(1..=1024).contains(&h) {
        return None;
    }
    let mut decoder = png::Decoder::new_with_limits(
        Cursor::new(bytes),
        png::Limits {
            bytes: 8 * 1024 * 1024,
        },
    );
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    if (reader.info().width, reader.info().height) != (w, h) {
        return None;
    }
    let mut data = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut data).ok()?;
    if (info.width, info.height) != (w, h) {
        return None;
    }
    let data = &data[..info.buffer_size()];
    let rgba = match info.color_type {
        png::ColorType::Rgba => data.to_vec(),
        png::ColorType::Rgb => data
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[1], p[2], 255])
            .collect(),
        png::ColorType::Grayscale => data.iter().flat_map(|&v| [v, v, v, 255]).collect(),
        png::ColorType::GrayscaleAlpha => data
            .as_chunks::<2>()
            .0
            .iter()
            .flat_map(|p| [p[0], p[0], p[0], p[1]])
            .collect(),
        png::ColorType::Indexed => return None,
    };
    let (sx, sy) = (f32::from(g.ppem_x()), f32::from(g.ppem_y()));
    let top = g.inner_y_bearing() as f32
        + if g.origin() == Origin::BottomLeft {
            h as f32
        } else {
            0.
        };
    let bounds = Rect::new(
        g.x_bearing() as f32 / upem + g.inner_x_bearing() as f32 / sx,
        -g.y_bearing() as f32 / upem - top / sy,
        w as f32 / sx,
        h as f32 / sy,
    );
    Some(GlyphBitmap::new(
        Image::from_rgba8(w, h, rgba).ok()?,
        bounds,
    ))
}
