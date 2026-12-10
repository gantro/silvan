use silvan::{Color, DisplayList, Image, PaintCommand::*, Rect};
use std::sync::Arc;

pub const SIZE: [u32; 2] = [640, 440];

/// Generate a small pixel landscape so both examples run without asset files.
pub fn landscape() -> Arc<Image> {
    let mut pixels = Vec::new();
    for y in 0_i32..64 {
        for x in 0_i32..96 {
            let horizon = 32 + (x - 36).abs() / 3 - (x - 65).abs() / 6;
            let foreground = 48 + (x - 70).abs() / 4 - (x - 24).abs() / 5;
            let rgb = if y >= foreground {
                [28, 63, 66]
            } else if y >= horizon {
                [78, 111, 109]
            } else if (x - 70).pow(2) + (y - 19).pow(2) <= 64 {
                [254, 221, 149]
            } else {
                [186 + y as u8, 183 - y as u8 / 3, 167 - y as u8]
            };
            pixels.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }
    Arc::new(Image::from_rgba8(96, 64, pixels).expect("96 by 64 RGBA texels"))
}

pub fn compose(image: &Arc<Image>, shifted: bool) -> DisplayList {
    let x = if shifted { 84.0 } else { 36.0 };
    let mut commands = vec![
        FillRect(Rect::new(60., 44., 536., 364.), Color([24, 47, 47, 72])),
        FillRect(Rect::new(52., 36., 536., 364.), Color([251, 244, 225, 255])),
        PushClip(Rect::new(72., 56., 496., 278.)),
        DrawImage(Rect::new(x, 12., 576., 384.), image.clone()),
        PopClip,
        FillRect(Rect::new(72., 356., 88., 5.), Color([28, 63, 66, 255])),
        FillRect(Rect::new(72., 367., 56., 3.), Color([78, 111, 109, 255])),
    ];
    for (i, color) in [
        [28, 63, 66, 255],
        [78, 111, 109, 255],
        [230, 175, 126, 255],
        [254, 221, 149, 255],
    ]
    .into_iter()
    .enumerate()
    {
        commands.push(FillRect(
            Rect::new(462. + i as f32 * 28., 352., 22., 22.),
            Color(color),
        ));
    }
    DisplayList {
        clear: Color([206, 215, 197, 255]),
        commands,
    }
}
