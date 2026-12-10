mod scene;

use silvan::OffscreenRenderer;
use std::{fs::File, io::BufWriter};

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let path = std::env::args_os()
        .nth(1)
        .ok_or("pass an output PNG path")?;
    let [width, height] = scene::SIZE;
    let mut renderer = OffscreenRenderer::new(&scene::compose(&scene::landscape(), false))?;
    let pixels = renderer.render(width, height, 1.0)?;
    let mut encoder = png::Encoder::new(BufWriter::new(File::create(path)?), width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&pixels)?;
    writer.finish()?;
    Ok(())
}
