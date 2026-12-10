use silvan::{Color, DisplayList, Image, OffscreenRenderer, PaintCommand::*, Rect};
use std::sync::Arc;

const BLACK: Color = Color([0, 0, 0, 255]);
const RED: Color = Color([255, 0, 0, 255]);
const GREEN: Color = Color([0, 255, 0, 255]);
const BLUE: Color = Color([0, 0, 255, 255]);

#[test]
fn offscreen_matches_paint_order_clips_and_image_texels()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let image = Arc::new(Image::from_rgba8(
        2,
        2,
        [GREEN.0, BLUE.0, [255, 255, 0, 128], [255, 255, 255, 255]].concat(),
    )?);
    let bounds = Rect::new(0., 0., 13., 9.);
    let scene = DisplayList {
        clear: BLACK,
        commands: vec![
            FillRect(bounds, BLUE),
            PushClip(Rect::new(1., 1., 9., 6.)),
            FillRect(bounds, RED),
            PushClip(Rect::new(4., -2., 4., 8.)),
            DrawImage(Rect::new(2., 0., 8., 8.), image),
            PushClip(Rect::new(-3., -3., 1., 1.)),
            FillRect(bounds, BLACK),
            PopClip,
            PopClip,
            PopClip,
            FillRect(Rect::new(9., 6., 3., 2.), GREEN),
        ],
    };
    let mut gpu = OffscreenRenderer::new(&scene)?;
    if let Ok(expected) = std::env::var("WGPU_BACKEND")
        && matches!(expected.as_str(), "dx12" | "vulkan" | "metal" | "gl")
    {
        assert_eq!(
            format!("{:?}", gpu.adapter_info().backend).to_lowercase(),
            expected
        );
    }
    // Hand-sized reference image. A is half-alpha yellow over opaque red.
    let expected_rows = [
        b"BBBBBBBBBBBBB",
        b"BRRRGGBBRRBBB",
        b"BRRRGGBBRRBBB",
        b"BRRRGGBBRRBBB",
        b"BRRRAAWWRRBBB",
        b"BRRRAAWWRRBBB",
        b"BRRRRRRRRGGGB",
        b"BBBBBBBBBGGGB",
        b"BBBBBBBBBBBBB",
    ];
    for scale in [1_u32, 2] {
        let (width, height) = (13 * scale, 9 * scale);
        let pixels = gpu.render(width, height, scale as f32)?;
        assert_eq!(pixels.len(), (width * height * 4) as usize);
        for y in 0..height {
            for x in 0..width {
                let expected = match expected_rows[(y / scale) as usize][(x / scale) as usize] {
                    b'R' => RED,
                    b'G' => GREEN,
                    b'B' => BLUE,
                    b'A' => Color([255, 188, 0, 255]),
                    b'W' => Color([255; 4]),
                    _ => unreachable!(),
                };
                let start = ((y * width + x) * 4) as usize;
                let actual = &pixels[start..start + 4];
                assert!(
                    actual
                        .iter()
                        .zip(expected.0)
                        .all(|(a, b)| a.abs_diff(b) <= 1),
                    "({x},{y}) at {scale}x: expected {expected:?}, got {actual:?}"
                );
            }
        }
    }

    // A malformed replacement must leave the last good GPU scene intact.
    for commands in [vec![PopClip], vec![PushClip(bounds)]] {
        assert!(
            gpu.set_scene(&DisplayList {
                clear: BLACK,
                commands
            })
            .is_err()
        );
    }
    assert_eq!(&gpu.render(1, 1, 1.)?[..], BLUE.0);
    assert!(gpu.render(0, 1, 1.).is_err());
    assert!(gpu.render(1, 1, f32::NAN).is_err());
    gpu.set_scene(&DisplayList {
        clear: RED,
        commands: vec![],
    })?;
    assert_eq!(gpu.render(3, 1, 1.)?, RED.0.repeat(3));
    Ok(())
}
