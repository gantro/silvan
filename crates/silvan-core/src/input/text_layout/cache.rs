use silvan_schema::Rect;
use silvan_text::{
    FontRegistry,
    paragraph::{Line, ShapedParagraph, Span, TextOptions, TextStyle},
};
use std::rc::Rc;

pub(in crate::input) struct EditorParagraphs {
    text: String,
    style: TextStyle,
    options: TextOptions,
    fonts: u64,
    pub(super) paragraphs: Vec<Paragraph>,
    flow: Option<(f32, bool)>,
    placement: Option<Placement>,
}

pub(super) struct Paragraph {
    pub start: usize,
    len: usize,
    shaped: ShapedParagraph,
    pub rows: Vec<Row>,
}

pub(super) struct Row {
    pub line: Line,
    pub x: f32,
    pub y: f32,
}

struct Placement {
    clip: Rect,
    align: Option<String>,
    geometry: Rc<Geometry>,
}

/// Positions stay in unscrolled logical coordinates for the lifetime of a layout.
#[derive(Default)]
pub(in crate::input) struct Geometry {
    pub(super) stops: Vec<(usize, Rect)>,
    pub(super) segments: Vec<Segment>,
}

/// A contiguous logical range with one direction on one visual line.
pub(in crate::input) struct Segment {
    pub points: Vec<(usize, Rect)>,
    pub rtl: bool,
}

impl EditorParagraphs {
    pub(super) fn new(style: TextStyle, options: TextOptions, fonts: u64) -> Self {
        Self {
            text: String::new(),
            style,
            options,
            fonts,
            paragraphs: Vec::new(),
            flow: None,
            placement: None,
        }
    }

    pub(super) fn matches(&self, style: &TextStyle, options: TextOptions, fonts: u64) -> bool {
        self.style == *style && self.options == options && self.fonts == fonts
    }

    pub(super) fn update(&mut self, text: String, fonts: &mut FontRegistry) -> Result<(), String> {
        if !self.paragraphs.is_empty() && self.text == text {
            return Ok(());
        }
        // Only complete hard paragraphs are independent shaping contexts. Cap
        // both ends so a run of identical lines cannot match the same line twice.
        let lines: Vec<_> = text.split('\n').collect();
        let shared = self.paragraphs.len().min(lines.len());
        let prefix = self
            .text
            .split('\n')
            .zip(&lines)
            .take(shared)
            .take_while(|(a, b)| a == *b)
            .count();
        let suffix = self
            .text
            .rsplit('\n')
            .zip(lines.iter().rev())
            .take(shared - prefix)
            .take_while(|(a, b)| a == *b)
            .count();
        let mut changed = Vec::with_capacity(lines.len() - prefix - suffix);
        for line in &lines[prefix..lines.len() - suffix] {
            let shaped = ShapedParagraph::styled(
                fonts,
                &[Span {
                    text: line,
                    style: &self.style,
                }],
                &[self.options],
                false,
            )?;
            changed.push(Paragraph {
                start: 0,
                len: line.len(),
                shaped,
                rows: vec![],
            });
        }
        // Finish all fallible shaping before retiring the replaced runs.
        self.paragraphs
            .splice(prefix..self.paragraphs.len() - suffix, changed);
        if self.paragraphs.capacity() > 4 * self.paragraphs.len() {
            self.paragraphs.shrink_to_fit();
        }
        self.text = text;
        self.placement = None;
        Ok(())
    }

    pub(super) fn layout(
        &mut self,
        clip: Rect,
        align: Option<&str>,
        multiline: bool,
        wrap: bool,
    ) -> Rc<Geometry> {
        let flow = (clip.width, wrap);
        let reflow = self.flow != Some(flow);
        if !reflow
            && let Some(p) = &self.placement
            && p.clip == clip
            && p.align.as_deref() == align
        {
            return p.geometry.clone();
        }
        let mut geometry = Geometry::default();
        let mut start = 0;
        let mut y = clip.y;
        for paragraph in &mut self.paragraphs {
            paragraph.start = start;
            if reflow || paragraph.rows.is_empty() {
                paragraph.rows = paragraph
                    .shaped
                    .layout(clip.width, wrap, true)
                    .into_iter()
                    .map(|line| Row { line, x: 0., y: 0. })
                    .collect();
            }
            let first = geometry.segments.len();
            for row in &mut paragraph.rows {
                let line = &row.line;
                if !multiline {
                    y = clip.y + (clip.height - line.height) / 2.;
                }
                row.x = clip.x
                    + crate::paragraph::aligned_offset(
                        align,
                        self.options.rtl.unwrap_or(line.rtl),
                        (clip.width - line.width).max(0.),
                    );
                row.y = y;
                geometry.push_line(row, start);
                y += line.height;
            }
            start += paragraph.len + 1;
            // Include the hard break in the logical accessible run only.
            // Its trailing caret is the beginning of the following line.
            if start <= self.text.len()
                && let Some(segment) = geometry.segments[first..].last_mut()
            {
                let (i, r) = *segment.points.last().unwrap();
                segment.points.push((i + 1, r));
            }
        }
        geometry
            .stops
            .sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
        geometry.stops.dedup();
        self.flow = Some(flow);
        let geometry = Rc::new(geometry);
        self.placement = Some(Placement {
            clip,
            align: align.map(str::to_owned),
            geometry: geometry.clone(),
        });
        geometry
    }
}

impl Geometry {
    fn push_line(&mut self, row: &Row, start: usize) {
        let line = &row.line;
        let caret = |dx| Rect::new(row.x + dx, row.y, 1.5, line.height);
        let first = self.segments.len();
        let mut segments = Vec::with_capacity(line.fragments.len());
        if line.fragments.is_empty() {
            segments.push(Segment {
                points: vec![(start + line.start, caret(0.))],
                rtl: false,
            });
        }
        for f in &line.fragments {
            segments.push(Segment {
                points: f
                    .stops
                    .iter()
                    .map(|&(byte, dx)| (start + byte, caret(dx)))
                    .collect(),
                rtl: f.rtl,
            });
        }
        // AccessKit consumes logical order, while arrow movement uses visual order.
        segments.sort_by_key(|s| s.points[0].0);
        for next in segments {
            if let Some(prev) = self.segments[first..].last_mut()
                && prev.rtl == next.rtl
                && prev.points.last() == next.points.first()
            {
                prev.points.extend(next.points.into_iter().skip(1));
            } else {
                self.segments.push(next);
            }
        }
        for segment in &self.segments[first..] {
            self.stops.extend_from_slice(&segment.points);
        }
    }
}
