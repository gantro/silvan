use crate::ComputedStyle;
use silvan_schema::{
    NodeId,
    css::{Property as P, Unit, Value},
};
use silvan_text::{
    FontRegistry, FontRequest, FontStyle,
    paragraph::{Line, ShapedParagraph, Span, TextStyle},
};
use std::{cell::RefCell, rc::Rc};
use taffy::prelude::{AvailableSpace, Size};

pub(crate) fn aligned_offset(align: Option<&str>, rtl: bool, space: f32) -> f32 {
    match align {
        Some("center") => space / 2.,
        Some("right") => space,
        Some("left") => 0.,
        _ if (align == Some("end")) != rtl => space,
        _ => 0.,
    }
}

pub(crate) fn text_style(s: &ComputedStyle) -> TextStyle {
    let size = s.font_size();
    let weight = match s.get(&P::FontWeight) {
        Some(Value::Number(n)) => *n as u16,
        Some(v) if v.word() == Some("bold") => 700,
        _ => 400,
    };
    let style = match s.word(P::FontStyle) {
        Some("italic") => FontStyle::Italic,
        Some("oblique") => FontStyle::Oblique,
        _ => FontStyle::Normal,
    };
    let families = match s.get(&P::FontFamily) {
        Some(Value::List(xs)) => xs
            .iter()
            .filter_map(Value::word)
            .map(str::to_owned)
            .collect(),
        _ => vec![],
    };
    let line_height = match s.get(&P::LineHeight) {
        Some(Value::Number(n)) => n * size,
        Some(Value::Length(n, Unit::Px)) => *n,
        _ => size * 1.2,
    };
    TextStyle {
        size,
        line_height,
        font: FontRequest {
            families,
            weight,
            style,
        },
    }
}

#[derive(PartialEq)]
pub(crate) struct Source {
    pub id: NodeId,
    pub text: String,
    pub style: TextStyle,
}
pub(crate) struct Paragraph {
    pub sources: Vec<Source>,
    pub nowrap: bool,
    pub ellipsis: bool,
    shaped: ShapedParagraph,
    layouts: RefCell<Vec<(u32, Rc<[Line]>)>>,
}
pub(crate) fn collapsible_space(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\r' | '\t' | '\x0c')
}

impl Paragraph {
    pub fn shape(
        fonts: &mut FontRegistry,
        sources: Vec<Source>,
        nowrap: bool,
        ellipsis: bool,
    ) -> Result<Self, String> {
        // Collapse HTML whitespace across node boundaries; preserve non-breaking spaces.
        let mut space = true;
        let normalized: Vec<String> = sources
            .iter()
            .map(|s| {
                s.text
                    .chars()
                    .filter_map(|c| {
                        if collapsible_space(c) {
                            let emit = !space;
                            space = true;
                            emit.then_some(' ')
                        } else {
                            space = false;
                            Some(c)
                        }
                    })
                    .collect()
            })
            .collect();
        let spans: Vec<_> = sources
            .iter()
            .zip(&normalized)
            .map(|(s, text)| Span {
                text,
                style: &s.style,
            })
            .collect();
        let shaped = ShapedParagraph::new(fonts, &spans, ellipsis)?;
        Ok(Self {
            sources,
            nowrap,
            ellipsis,
            shaped,
            layouts: Default::default(),
        })
    }
    pub fn lines(&self, width: f32) -> Rc<[Line]> {
        // Taffy normally asks for min-content, max-content and the final width.
        let mut layouts = self.layouts.borrow_mut();
        if let Some((_, lines)) = layouts.iter().find(|(w, _)| *w == width.to_bits()) {
            return lines.clone();
        }
        let lines: Rc<[Line]> = self.shaped.layout(width, !self.nowrap, false).into();
        if layouts.len() == 3 {
            layouts.remove(0);
        }
        layouts.push((width.to_bits(), lines.clone()));
        lines
    }
    pub fn measure(&self, known: Size<Option<f32>>, available: Size<AvailableSpace>) -> Size<f32> {
        let width = known.width.unwrap_or(match available.width {
            AvailableSpace::Definite(n) => n,
            AvailableSpace::MinContent => 0.,
            AvailableSpace::MaxContent => f32::INFINITY,
        });
        let lines = self.lines(width);
        Size {
            width: known
                .width
                .unwrap_or_else(|| lines.iter().map(|l| l.width).fold(0., f32::max)),
            height: known
                .height
                .unwrap_or_else(|| lines.iter().map(|l| l.height).sum()),
        }
    }
    pub fn baselines(&self, width: f32) -> (Option<f32>, Option<f32>) {
        let lines = self.lines(width);
        let mut y = 0.;
        let mut last = None;
        for l in lines.iter() {
            last = Some(y + l.baseline);
            y += l.height;
        }
        (lines.first().map(|l| l.baseline), last)
    }
}
