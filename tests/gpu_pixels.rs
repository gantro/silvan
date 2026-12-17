use silvan::{Color, DisplayList, Image, OffscreenRenderer, PaintCommand::*, Rect};
use std::sync::Arc;

const BLACK: Color = Color([0, 0, 0, 255]);
const RED: Color = Color([255, 0, 0, 255]);
const GREEN: Color = Color([0, 255, 0, 255]);
const BLUE: Color = Color([0, 0, 255, 255]);

#[test]
fn repeated_readbacks_refresh_pixels_and_strip_row_padding()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let mut scene = DisplayList {
        clear: BLACK,
        commands: vec![],
    };
    let mut gpu = OffscreenRenderer::profiled(&scene)?;
    // Reuse the same target and map callback slot, then resize across a
    // 256-byte row boundary. Keep earlier results alive across submissions.
    for width in [65, 64, 63, 360] {
        let mut frames = Vec::new();
        for color in [RED, BLUE, GREEN] {
            scene.clear = color;
            gpu.set_scene(&scene)?;
            frames.push((gpu.render(width, 7, 1.)?, color));
            assert!(gpu.last_readback().is_some());
        }
        for (pixels, color) in frames {
            assert_eq!(pixels, color.0.repeat(width as usize * 7));
        }
    }
    Ok(())
}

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
    assert!(matches!(
        gpu.set_scene_at_scale(&scene, 0.),
        Err(silvan::Error::Render(_))
    ));
    assert!(matches!(
        gpu.render(0, 9, 1.),
        Err(silvan::Error::Render(_))
    ));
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
    assert!(gpu.last_readback().is_none());
    assert!(gpu.last_instance_upload().cpu_time.is_none());
    Ok(())
}

#[test]
fn sparse_instance_writes_match_fresh_pixels_and_survive_rejected_updates() -> silvan::Result<()> {
    let scene = |colors: &[Color]| DisplayList {
        clear: BLACK,
        commands: colors
            .iter()
            .enumerate()
            .map(|(i, &color)| FillRect(Rect::new(i as f32, 0., 1., 1.), color))
            .collect(),
    };
    let original = scene(&[RED; 6]);
    let mut gpu = OffscreenRenderer::profiled(&original)?;
    assert!(gpu.last_readback().is_none());
    assert_eq!(gpu.render(6, 1, 1.)?, RED.0.repeat(6));
    let first = gpu.last_instance_upload();
    assert!(first.cpu_time.is_some());
    assert_eq!(first.write_calls, 1);
    assert_eq!(first.payload_bytes, first.written_bytes);
    let stride = first.written_bytes / 6;
    assert!(stride > 0);
    // A superseded edit must never reach the device.
    gpu.set_scene(&scene(&[BLUE; 6]))?;
    gpu.set_scene(&original)?;
    assert_eq!(gpu.render(6, 1, 1.)?, RED.0.repeat(6));
    assert_eq!(gpu.last_instance_upload().written_bytes, 0);
    assert_eq!(gpu.last_instance_upload().write_calls, 0);
    let colors = [RED, GREEN, GREEN, RED, BLUE, RED];
    gpu.set_scene(&scene(&colors))?;
    let pixels: Vec<u8> = colors.into_iter().flat_map(|c| c.0).collect();
    assert_eq!(gpu.render(6, 1, 1.)?, pixels);
    let changed = gpu.last_instance_upload();
    assert_eq!(changed.written_bytes, 3 * stride);
    assert_eq!(changed.changed_ranges, 2);
    assert_eq!(changed.write_calls, 1);
    let mut invalid = original.clone();
    invalid.commands.push(PopClip);
    assert!(gpu.set_scene(&invalid).is_err());
    assert_eq!(
        gpu.last_instance_upload().written_bytes,
        changed.written_bytes
    );
    assert_eq!(gpu.render(6, 1, 1.)?, pixels);
    assert_eq!(gpu.last_instance_upload().written_bytes, 0);
    let profile = gpu.last_readback().unwrap();
    assert!(profile.gpu_copy.is_none() || gpu.last_frame.gpu_time.is_some());
    gpu.set_scene(&scene(&colors[..3]))?;
    assert_eq!(&gpu.render(6, 1, 1.)?[12..], BLACK.0.repeat(3));
    assert_eq!(gpu.last_instance_upload().written_bytes, 0);
    gpu.set_scene(&scene(&colors))?;
    assert_eq!(gpu.render(6, 1, 1.)?, pixels);
    assert_eq!(gpu.last_instance_upload().written_bytes, 0);
    // The final changed record and appended records form one run.
    gpu.set_scene(&scene(&[RED, GREEN, GREEN, RED, BLUE, GREEN, BLUE]))?;
    assert_eq!(&gpu.render(7, 1, 1.)?[24..], BLUE.0);
    assert_eq!(gpu.last_instance_upload().written_bytes, 2 * stride);
    assert_eq!(gpu.last_instance_upload().write_calls, 1);
    gpu.set_scene(&scene(&[GREEN; 64]))?;
    assert_eq!(gpu.render(64, 1, 1.)?, GREEN.0.repeat(64));
    assert_eq!(gpu.last_instance_upload().written_bytes, 64 * stride);
    // Sparse runs span more than one staging allocation.
    gpu.set_scene(&scene(&[GREEN; 1600]))?;
    gpu.render(1600, 1, 1.)?;
    let striped = [BLUE, GREEN].repeat(800);
    gpu.set_scene(&scene(&striped))?;
    let expected: Vec<u8> = striped.iter().flat_map(|color| color.0).collect();
    assert_eq!(gpu.render(1600, 1, 1.)?, expected);
    let upload = gpu.last_instance_upload();
    assert_eq!(upload.written_bytes, 800 * stride);
    assert_eq!(upload.changed_ranges, 800);
    assert_eq!(upload.write_calls, 2);
    Ok(())
}

#[test]
fn identical_vertices_can_sample_a_replaced_image() -> silvan::Result<()> {
    let image = |color: Color| -> silvan::Result<DisplayList> {
        let image = Arc::new(Image::from_rgba8(1, 1, color.0.to_vec())?);
        Ok(DisplayList {
            clear: BLACK,
            commands: vec![DrawImage(Rect::new(0., 0., 1., 1.), image)],
        })
    };
    let mut gpu = OffscreenRenderer::new(&image(RED)?)?;
    assert_eq!(gpu.render(1, 1, 1.)?, RED.0);
    gpu.set_scene(&image(BLUE)?)?;
    assert_eq!(gpu.render(1, 1, 1.)?, BLUE.0);
    assert_eq!(gpu.last_instance_upload().written_bytes, 0);
    Ok(())
}
