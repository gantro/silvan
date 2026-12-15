mod scene;
use silvan::{Color, OffscreenRenderer, Rect, TextRenderMode, canvas::*};

fn main() -> silvan::Result<()> {
    let file = std::env::args_os()
        .nth(1)
        .ok_or("pass a destination PNG path")?;
    let mut textures = ExternalTextures::new();
    let model = scene::Drawing::new(&mut textures, TextRenderMode::Slug)?;
    let drawing = model.record(Camera::default(), 200., None).retain();
    let print = drawing.clipped_scene(Rect::new(20., 20., 360., 200.), Color([0; 4]))?;
    let mut gpu = OffscreenRenderer::with_textures(&print, &textures)?;
    // The paper is opaque. No conversion from premultiplied to straight RGB is needed.
    let pixels = gpu.render(720, 400, 2.)?;
    let mut encoder = png::Encoder::new(std::fs::File::create(file)?, 720, 400);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
    let mut writer = encoder.write_header().map_err(silvan::Error::application)?;
    writer
        .write_image_data(&pixels)
        .map_err(silvan::Error::application)?;
    writer.finish().map_err(silvan::Error::application)?;
    println!(
        "720 x 400 print, {} paper pass",
        model.passes.load(std::sync::atomic::Ordering::Relaxed)
    );
    Ok(())
}
