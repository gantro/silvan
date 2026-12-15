use silvan::{Color, DisplayList, Font, PaintCommand, Rect, TextRenderMode, svg_icon};
use std::sync::Arc;

const SIZE: [u32; 2] = [840, 358];
const INK: Color = Color([28, 49, 47, 255]);
const MUTED: Color = Color([70, 96, 88, 255]);

fn comparison() -> silvan::Result<DisplayList> {
    let mut font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut medium = font.with_variations(&[(*b"wght", 580.)]);
    let specimen = Arc::new(medium.shape("Office hours", 53.)?);
    let subtitle = Arc::new(font.shape("AV · café · affine · fjord", 23.)?);
    let metrics = Arc::new(font.shape(
        &format!(
            "{} glyphs   /   {:.2} px advance",
            specimen.glyphs.len(),
            specimen.advance[0]
        ),
        14.,
    )?);
    let icon = svg_icon(include_str!("../assets/leaf.svg"))?;
    let mut commands = vec![
        PaintCommand::FillPath(
            Rect::new(40., 24., 39., 39.),
            icon,
            Color([24, 106, 84, 255]),
        ),
        PaintCommand::DrawGlyphRun {
            run: Arc::new(medium.shape("Glyph comparison", 25.)?),
            baseline: [95., 52.],
            color: INK,
            mode: TextRenderMode::Slug,
        },
        PaintCommand::FillRect(Rect::new(40., 81., 760., 1.), Color([187, 202, 194, 255])),
    ];
    for (x, label, mode) in [
        (40.0, "Raster", TextRenderMode::Raster),
        (440.0, "Slug", TextRenderMode::Slug),
    ] {
        commands.push(PaintCommand::DrawGlyphRun {
            run: Arc::new(medium.shape(label, 18.)?),
            baseline: [x, 126.],
            color: MUTED,
            mode,
        });
        commands.push(PaintCommand::FillRect(
            Rect::new(x, 205., 350., 1.),
            Color([191, 211, 199, 255]),
        ));
        for (run, y, color) in [
            (&specimen, 205., INK),
            (&subtitle, 257., INK),
            (&metrics, 311., MUTED),
        ] {
            commands.push(PaintCommand::DrawGlyphRun {
                run: run.clone(),
                baseline: [x, y],
                color,
                mode,
            });
        }
    }
    Ok(DisplayList {
        clear: Color([246, 246, 236, 255]),
        commands,
    })
}

fn main() -> silvan::Result<()> {
    let scene = comparison()?;
    let mut args = std::env::args_os().skip(1);
    let arg = args.next();
    #[cfg(feature = "headless")]
    if arg.as_deref() == Some(std::ffi::OsStr::new("--png")) {
        let path = args.next().ok_or("expected output PNG path")?;
        let [w, h] = SIZE;
        let mut gpu = silvan::OffscreenRenderer::new(&scene)?;
        let pixels = gpu.render(w, h, 1.)?;
        let mut png =
            png::Encoder::new(std::io::BufWriter::new(std::fs::File::create(path)?), w, h);
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        png.set_source_srgb(png::SrgbRenderingIntent::Perceptual);
        let mut writer = png.write_header().map_err(silvan::Error::application)?;
        writer
            .write_image_data(&pixels)
            .map_err(silvan::Error::application)?;
        writer.finish().map_err(silvan::Error::application)?;
        return Ok(());
    }
    #[cfg(feature = "desktop")]
    {
        let once = arg.as_deref() == Some(std::ffi::OsStr::new("--once"));
        if arg.is_some() && !once {
            return Err("use --once, or enable headless and pass --png FILE".into());
        }
        silvan::run_window("Silvan · Glyph comparison", SIZE, scene, move |event| {
            if once && matches!(event, silvan::SceneEvent::Presented) {
                silvan::WindowAction::Close
            } else {
                silvan::WindowAction::Keep
            }
        })
    }
    #[cfg(not(feature = "desktop"))]
    {
        let _ = (arg, scene, SIZE);
        Err("enable desktop to open a window, or headless and pass --png FILE".into())
    }
}
