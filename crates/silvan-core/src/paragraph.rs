use crate::ComputedStyle;
use silvan_schema::{
    Color, GlyphRun, PaintCommand, Rect, TextRenderMode,
    css::{Property as P, Unit, Value},
};
use silvan_text::Font;
use std::{ops::Range, sync::Arc};
use taffy::prelude::{AvailableSpace, Size};

#[derive(PartialEq)]
pub(crate) struct Metrics {
    size: f32,
    weight: f32,
    line: f32,
    nowrap: bool,
}
impl Metrics {
    pub fn new(s: &ComputedStyle) -> Self {
        let size = s.font_size();
        let weight = match s.get(&P::FontWeight) {
            Some(Value::Number(n)) => *n,
            Some(v) if v.word() == Some("bold") => 700.,
            _ => 400.,
        };
        let line = match s.get(&P::LineHeight) {
            Some(Value::Number(n)) => n * size,
            Some(Value::Length(n, Unit::Px)) => *n,
            _ => size * 1.2,
        };
        Self {
            size,
            weight,
            line,
            nowrap: s.word(P::WhiteSpace) == Some("nowrap"),
        }
    }
}
pub(crate) struct Paragraph {
    pub text: String,
    pub metrics: Metrics,
    words: Vec<Arc<GlyphRun>>,
    space: f32,
    baseline: f32,
}
impl Paragraph {
    pub fn shape(font: &Font, text: &str, metrics: Metrics) -> Result<Self, String> {
        let mut words = Vec::new();
        let (mut space, mut baseline) = (0., 0.);
        if metrics.size > 0. {
            let mut face = font.with_variations(&[(*b"wght", metrics.weight)]);
            let blank = face.shape(" ", metrics.size)?;
            space = blank.advance[0];
            baseline = blank.ascent + (metrics.line - blank.ascent - blank.descent) / 2.;
            for word in text.split_ascii_whitespace() {
                words.push(Arc::new(face.shape(word, metrics.size)?));
            }
        }
        Ok(Self {
            text: text.into(),
            metrics,
            words,
            space,
            baseline,
        })
    }
    fn lines(&self, width: f32, mut line: impl FnMut(Range<usize>, f32)) {
        let (mut start, mut advance) = (0, 0.);
        for (i, word) in self.words.iter().enumerate() {
            if i > start && !self.metrics.nowrap && advance + self.space + word.advance[0] > width {
                line(start..i, advance);
                start = i;
                advance = 0.;
            }
            if i > start {
                advance += self.space;
            }
            advance += word.advance[0];
        }
        if start < self.words.len() {
            line(start..self.words.len(), advance);
        }
    }
    pub fn measure(&self, known: Size<Option<f32>>, available: Size<AvailableSpace>) -> Size<f32> {
        let width = known.width.unwrap_or(match available.width {
            AvailableSpace::Definite(n) => n,
            AvailableSpace::MinContent => 0.,
            AvailableSpace::MaxContent => f32::INFINITY,
        });
        let (mut w, mut h) = (0_f32, 0.);
        self.lines(width, |_, advance| {
            w = w.max(advance);
            h += self.metrics.line;
        });
        Size {
            width: known.width.unwrap_or(w),
            height: known.height.unwrap_or(h),
        }
    }
    pub fn baselines(&self, height: f32) -> (Option<f32>, Option<f32>) {
        if self.words.is_empty() {
            return (None, None);
        }
        (
            Some(self.baseline),
            Some((height - self.metrics.line).max(0.) + self.baseline),
        )
    }
    pub fn paint(
        &self,
        bounds: Rect,
        align: Option<&str>,
        color: Color,
        mode: TextRenderMode,
        out: &mut Vec<PaintCommand>,
    ) {
        let mut y = bounds.y + self.baseline;
        self.lines(bounds.width, |words, advance| {
            let mut x = bounds.x
                + match align {
                    Some("center") => (bounds.width - advance) / 2.,
                    Some("right" | "end") => bounds.width - advance,
                    _ => 0.,
                };
            for run in &self.words[words] {
                out.push(PaintCommand::DrawGlyphRun {
                    run: run.clone(),
                    baseline: [x, y],
                    color,
                    mode,
                });
                x += run.advance[0] + self.space;
            }
            y += self.metrics.line;
        });
    }
}
