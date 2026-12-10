use silvan::PaintCommand;
use silvan::{Color, FillRule, Outline, Rect, canvas::*};
use std::{f64::consts::TAU, sync::Arc};

pub struct Studies {
    petal: Outline,
    fold: Outline,
    disc: Outline,
    ink: LinearGradient,
    ground: Arc<[PaintCommand]>,
}
fn color(rgb: u32) -> Color {
    Color([(rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8, 255])
}
fn gradient(
    a: [f32; 2],
    b: [f32; 2],
    colors: &[(f32, u32)],
) -> Result<LinearGradient, &'static str> {
    LinearGradient::new(
        a,
        b,
        colors
            .iter()
            .map(|&(offset, rgb)| ColorStop {
                offset,
                color: color(rgb),
            })
            .collect(),
    )
}
impl Studies {
    pub fn new() -> Result<Self, &'static str> {
        let mut leaf = BezPath::new();
        leaf.move_to((5., 0.));
        leaf.curve_to((26., -36.), (96., -96.), (156., -70.));
        leaf.curve_to((150., -19.), (82., 16.), (5., 0.));
        leaf.close_path();
        let mut vein = BezPath::new();
        vein.move_to((6., 0.));
        vein.quad_to((78., -30.), (155., -70.));
        let mut ground = Canvas::new();
        ground.fill_rect(
            Rect::new(0., 0., 520., 408.),
            gradient([0., 0.], [520., 408.], &[(0., 0xf4e3d5), (1., 0xe9d5ca)])?,
        );
        for y in (12..408).step_by(15) {
            for x in (12..520).step_by(15) {
                ground.fill_rect(
                    Rect::new(x as f32, y as f32, 1., 1.),
                    Color([81, 55, 66, 47]),
                );
            }
        }
        Ok(Self {
            petal: fill_path(&leaf, FillRule::NonZero)?,
            fold: stroke_path(&vein, &Stroke::new(1.3), 0.05)?,
            disc: fill_path(&Circle::new((0., 0.), 40.).to_path(0.05), FillRule::NonZero)?,
            ink: gradient(
                [4., 3.],
                [143., -87.],
                &[
                    (0., 0x302649),
                    (0.39, 0x594177),
                    (0.71, 0xcc6775),
                    (1., 0xfcad78),
                ],
            )?,
            ground: ground.finish(),
        })
    }
    pub fn rosette(&self, t: f32) -> Arc<[PaintCommand]> {
        let mut c = Canvas::new();
        c.draw(Affine::IDENTITY, self.ground.clone());
        let center = Affine::translate((260., 204.));
        let t = f64::from(t);
        for n in 0..16 {
            let spin = Affine::rotate(TAU * n as f64 / 16. + t * 0.42);
            let fold = Affine::translate((t * 25., 0.))
                * Affine::rotate(t * 0.33)
                * Affine::scale_non_uniform(1. - 0.12 * t, 1. - 0.55 * t);
            c.transformed(center * spin * fold, |c| {
                c.fill(&self.petal, self.ink.clone());
                c.fill(&self.fold, Color([255, 213, 162, 165]));
            });
        }
        c.finish()
    }
    pub fn overprint(&self, t: f32) -> Arc<[PaintCommand]> {
        let mut c = Canvas::new();
        c.fill_rect(Rect::new(0., 0., 304., 120.), color(0xe2e8da));
        for x in (0..304).step_by(10) {
            c.fill_rect(Rect::new(x as f32, 0., 1., 120.), Color([65, 89, 88, 38]));
        }
        // The stripes show through the three discs equally in the overlap.
        c.layer(0.64 + 0.26 * t, |c| {
            for (x, y, fill) in [
                (113., 62., 0x495b91),
                (151., 51., 0xbe6c69),
                (189., 62., 0xf09a4f),
            ] {
                c.transformed(Affine::translate((x, y)), |c| {
                    c.fill(&self.disc, color(fill))
                });
            }
        });
        c.finish()
    }
}
