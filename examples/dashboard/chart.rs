use super::model::{CAPACITY, COUNT, END, Selection, center, forecast};
use silvan::{Color, FillRule, Font, Outline, PaintCommand, Rect, TextRenderMode, canvas::*};
use std::sync::Arc;

pub type Drawing = Arc<[PaintCommand]>;
const GREEN: Color = Color([0, 128, 110, 255]);
const MUTED: Color = Color([87, 110, 123, 255]);
const WHITE: Color = Color([255; 4]);
const LEFT: f32 = 40.;
const WIDTH: f32 = 540.;
const BOTTOM: f32 = 208.;

pub fn tick_at(x: f32) -> usize {
    (((x - LEFT) / WIDTH).clamp(0., 1.) * END as f32).round() as usize
}
pub fn x_at(tick: usize) -> f32 {
    LEFT + WIDTH * tick as f32 / END as f32
}
fn y_at(output: f32) -> f32 {
    BOTTOM - 192. * (output / CAPACITY)
}

fn circle(r: f64) -> silvan::Result<Outline> {
    Ok(fill_path(
        &Circle::new((0., 0.), r).to_path(0.05),
        FillRule::NonZero,
    )?)
}

pub fn logo() -> silvan::Result<Drawing> {
    let mut c = Canvas::new();
    let blade = fill_path(
        &BezPath::from_svg("M 1 -2 Q 12 -4 16 -11 Q 17 2 3 3 Z")
            .map_err(silvan::Error::application)?,
        FillRule::NonZero,
    )?;
    for i in 0..3 {
        let transform =
            Affine::translate((20., 20.)) * Affine::rotate(i as f64 * std::f64::consts::TAU / 3.);
        c.transformed(transform, |c| c.fill(&blade, GREEN));
    }
    Ok(c.finish())
}

pub struct Chart {
    base: Drawing,
    dot: Outline,
}
impl Chart {
    pub fn new(font: &mut Font) -> silvan::Result<Self> {
        let mut c = Canvas::new();
        let grid = Color([221, 231, 234, 255]);
        for mw in [0, 64, 128, 192, 256] {
            let y = y_at(mw as f32);
            c.fill_rect(Rect::new(LEFT, y, WIDTH, 1.), grid);
            let run = Arc::new(font.shape(&mw.to_string(), 12.)?);
            c.text(
                run.clone(),
                [LEFT - 11. - run.advance[0], y + 4.],
                MUTED,
                TextRenderMode::Raster,
            );
        }
        for hour in (0..=24).step_by(4) {
            let run = Arc::new(font.shape(&format!("{hour:02}:00"), 12.)?);
            c.text(
                run.clone(),
                [x_at(hour * 4) - run.advance[0] * 0.5, 235.],
                MUTED,
                TextRenderMode::Raster,
            );
        }
        let mut line = BezPath::new();
        let mut estimate = BezPath::new();
        for tick in 0..=END {
            for (path, value) in [
                (&mut line, Selection::total(tick)),
                (&mut estimate, forecast(tick) * CAPACITY),
            ] {
                let p = (f64::from(x_at(tick)), f64::from(y_at(value)));
                if tick == 0 {
                    path.move_to(p)
                } else {
                    path.line_to(p)
                }
            }
        }
        let stroke = stroke_path(&line, &Stroke::new(3.).with_join(Join::Round), 0.1)?;
        line.line_to((x_at(END), BOTTOM));
        line.line_to((LEFT, BOTTOM));
        let area = fill_path(&line, FillRule::NonZero)?;
        let gradient = LinearGradient::new(
            [0., 16.],
            [0., BOTTOM],
            vec![
                ColorStop {
                    offset: 0.,
                    color: Color([0, 184, 155, 128]),
                },
                ColorStop {
                    offset: 1.,
                    color: Color([0, 184, 155, 8]),
                },
            ],
        )?;
        c.fill(&area, gradient);
        c.fill(&stroke, GREEN);
        let dashed = stroke_path(&estimate, &Stroke::new(1.8).with_dashes(0., [5., 5.]), 0.1)?;
        c.fill(&dashed, Color([90, 109, 145, 210]));
        Ok(Self {
            base: c.finish(),
            dot: circle(6.)?,
        })
    }
    pub fn select(&self, tick: usize) -> Drawing {
        let x = x_at(tick);
        let y = y_at(Selection::total(tick));
        let mut c = Canvas::new();
        c.draw(Affine::IDENTITY, self.base.clone());
        c.fill_rect(
            Rect::new(x - 0.75, 15., 1.5, BOTTOM - 15.),
            Color([16, 47, 61, 200]),
        );
        let pos = Affine::translate((x.into(), y.into()));
        c.transformed(pos * Affine::scale(1.6), |c| c.fill(&self.dot, WHITE));
        c.transformed(pos, |c| c.fill(&self.dot, GREEN));
        c.finish()
    }
}

// Render turbine markers in the same canvas as the WGPU wind field.
pub fn markers() -> silvan::Result<impl Fn(usize, ExternalTextureId) -> Drawing> {
    let mut c = Canvas::new();
    let dot = circle(6.)?;
    let rotor = fill_path(
        &BezPath::from_svg("M -1 -2 L 0 -11 L 2 -5 L 1 -1 L 10 5 L 4 5 L 0 1 L -10 5 L -6 0 Z")
            .map_err(silvan::Error::application)?,
        FillRule::NonZero,
    )?;
    // The markers never overlap, so each shape can form a single batch.
    for (shape, scale, ink) in [(&dot, 2.25, Color([5, 41, 59, 184])), (&rotor, 1., WHITE)] {
        for unit in 0..COUNT {
            let [x, y] = center(unit);
            let pos = Affine::translate((x.into(), y.into()));
            c.transformed(pos * Affine::scale(scale), |c| c.fill(shape, ink));
        }
    }
    let fleet = c.finish();
    Ok(move |unit, id| {
        let mut c = Canvas::new();
        c.texture(Rect::new(0., 0., 420., 266.), id);
        c.draw(Affine::IDENTITY, fleet.clone());
        let [x, y] = center(unit);
        let pos = Affine::translate((x.into(), y.into()));
        let gold = Color([255, 205, 94, 255]);
        c.transformed(pos * Affine::scale(3.3), |c| c.fill(&dot, gold));
        c.transformed(pos * Affine::scale(2.85), |c| {
            c.fill(&dot, Color([14, 47, 63, 255]))
        });
        c.transformed(pos * Affine::scale(1.2), |c| c.fill(&rotor, gold));
        c.finish()
    })
}
