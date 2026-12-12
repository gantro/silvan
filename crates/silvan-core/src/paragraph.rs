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

pub(crate) fn numeric(v: Option<&Value>) -> silvan_text::paragraph::NumericSpacing {
    use silvan_text::paragraph::NumericSpacing;
    match v.and_then(Value::word) {
        Some("tabular-nums") => NumericSpacing::Tabular,
        Some("proportional-nums") => NumericSpacing::Proportional,
        _ => NumericSpacing::Normal,
    }
}
pub(crate) fn text_options(s: &ComputedStyle) -> silvan_text::paragraph::TextOptions {
    use silvan_text::paragraph::{EmergencyWrap, TabSize, TextOptions};
    let ws = s.word(P::WhiteSpace);
    let spacing = |p| {
        s.get(&p)
            .and_then(|v| match v {
                Value::Length(n, Unit::Px) => Some(*n),
                _ => None,
            })
            .unwrap_or(0.)
    };
    TextOptions {
        numeric: numeric(s.get(&P::FontVariantNumeric)),
        tab_size: match s.get(&P::TabSize) {
            Some(Value::Number(n)) => TabSize::Spaces(*n),
            Some(v) => TabSize::Px(v.resolve_length(0.).max(0.)),
            _ => TabSize::default(),
        },
        letter_spacing: spacing(P::LetterSpacing),
        word_spacing: spacing(P::WordSpacing),
        preserve_spaces: matches!(ws, Some("pre" | "pre-wrap")),
        preserve_breaks: matches!(ws, Some("pre" | "pre-wrap" | "pre-line")),
        wrap: match s.word(P::OverflowWrap) {
            Some("anywhere") => EmergencyWrap::Anywhere,
            Some("break-word") => EmergencyWrap::BreakWord,
            _ => EmergencyWrap::Normal,
        },
        rtl: Some(s.word(P::Direction) == Some("rtl")),
    }
}
pub(crate) fn font_request(s: &std::collections::HashMap<P, Value>) -> FontRequest {
    let weight = match s.get(&P::FontWeight) {
        Some(Value::Number(n)) => *n as u16,
        Some(v) if v.word() == Some("bold") => 700,
        _ => 400,
    };
    let style = match s.get(&P::FontStyle).and_then(Value::word) {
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
    FontRequest {
        families,
        weight,
        style,
    }
}
pub(crate) fn line_height(v: Option<&Value>, size: f32) -> f32 {
    match v {
        Some(Value::Number(n)) => n * size,
        Some(Value::Length(n, Unit::Px)) => *n,
        _ => size * 1.2,
    }
}
pub(crate) fn text_style(s: &ComputedStyle) -> TextStyle {
    let size = s.font_size();
    TextStyle {
        size,
        line_height: line_height(s.get(&P::LineHeight), size),
        font: font_request(&s.values),
    }
}

#[derive(PartialEq)]
pub(crate) struct InlineEdge {
    pub id: NodeId,
    pub end: bool,
    pub margin: Option<Value>,
    pub padding: Option<Value>,
    pub border: f32,
}
impl InlineEdge {
    pub fn padding(&self, w: f32) -> f32 {
        self.padding
            .as_ref()
            .map_or(0., |v| v.resolve_length(w).max(0.))
    }
    pub fn advance(&self, w: f32) -> f32 {
        self.margin.as_ref().map_or(0., |v| v.resolve_length(w)) + self.padding(w) + self.border
    }
}
#[derive(PartialEq)]
pub(crate) struct Source {
    pub id: NodeId,
    pub text: String,
    pub style: TextStyle,
    pub options: silvan_text::paragraph::TextOptions,
    pub edges: Vec<InlineEdge>,
    pub nowrap: bool,
}
pub(crate) struct Paragraph {
    pub starts: Vec<usize>,
    pub sources: Vec<Source>,
    pub parent_style: TextStyle,
    pub ellipsis: bool,
    shaped: ShapedParagraph,
    layouts: RefCell<Vec<(u32, Rc<[Line]>)>>,
}
pub(crate) fn collapsible_space(c: char) -> bool {
    matches!(c, ' ' | '\n' | '\r' | '\t' | '\x0c')
}

impl Paragraph {
    pub fn normalize(sources: &[Source]) -> Vec<String> {
        // Collapse HTML whitespace across node boundaries; preserve non-breaking spaces.
        let mut space = true;
        sources
            .iter()
            .map(|s| {
                let text = s.text.replace("\r\n", "\n").replace('\r', "\n");
                if s.options.preserve_spaces {
                    space = text.ends_with(' ');
                    return text;
                }
                text.chars()
                    .filter_map(|c| {
                        if c == '\n' && s.options.preserve_breaks {
                            space = true;
                            Some(c)
                        } else if collapsible_space(c) {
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
            .collect()
    }
    pub fn shape(
        fonts: &mut FontRegistry,
        sources: Vec<Source>,
        parent_style: TextStyle,
        ellipsis: bool,
    ) -> Result<Self, String> {
        let normalized = Self::normalize(&sources);
        let mut starts = vec![0];
        for span in &normalized {
            starts.push(starts.last().unwrap() + span.len());
        }
        let spans: Vec<_> = sources
            .iter()
            .zip(&normalized)
            .map(|(s, text)| Span {
                text,
                style: &s.style,
            })
            .collect();
        let options: Vec<_> = sources.iter().map(|s| s.options).collect();
        let mut shaped = ShapedParagraph::styled(fonts, &spans, &options, ellipsis)?;
        shaped.configure_inline(
            fonts,
            &parent_style,
            sources.first().map(|s| &s.style),
            |i| sources[i].nowrap,
        )?;
        Ok(Self {
            starts,
            sources,
            parent_style,
            ellipsis,
            shaped,
            layouts: Default::default(),
        })
    }
    fn inline_lines(&self, width: f32, minimum: bool) -> Rc<[Line]> {
        let mut edges = Vec::new();
        if self.sources.iter().any(|s| !s.edges.is_empty()) {
            let basis = if width.is_finite() { width } else { 0. };
            for s in &self.sources {
                let mut advances = [0., 0.];
                for e in &s.edges {
                    advances[usize::from(e.end)] += e.advance(basis);
                }
                edges.push(advances);
            }
        }
        self.shaped.inline_lines(width, &edges, minimum).into()
    }
    pub fn lines(&self, width: f32) -> Rc<[Line]> {
        // Taffy normally asks for min-content, max-content and the final width.
        let mut layouts = self.layouts.borrow_mut();
        if let Some((_, lines)) = layouts.iter().find(|(w, _)| *w == width.to_bits()) {
            return lines.clone();
        }
        let lines: Rc<[Line]> = self.inline_lines(width, false);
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
        let lines = if known.width.is_none() && available.width == AvailableSpace::MinContent {
            self.inline_lines(0., true)
        } else {
            self.lines(width)
        };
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
