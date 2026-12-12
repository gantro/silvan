use super::*;
use crate::paragraph::text_style;
use silvan_text::{
    FontRegistry,
    editor::Motion,
    paragraph::{ShapedParagraph, Span, TextStyle},
};

pub(super) struct EditorParagraphs {
    text: String,
    style: TextStyle,
    options: silvan_text::paragraph::TextOptions,
    paragraphs: Vec<(usize, ShapedParagraph)>,
}

/// A contiguous logical range with one direction on one visual line.
pub(super) struct Segment {
    pub points: Vec<(usize, Rect)>,
    pub rtl: bool,
}

impl EditorParagraphs {
    fn new(
        text: String,
        style: TextStyle,
        options: silvan_text::paragraph::TextOptions,
        fonts: &mut FontRegistry,
    ) -> Result<Self, String> {
        let mut start = 0;
        let mut paragraphs = vec![];
        for line in text.split('\n') {
            paragraphs.push((
                start,
                ShapedParagraph::styled(
                    fonts,
                    &[Span {
                        text: line,
                        style: &style,
                    }],
                    &[options],
                    false,
                )?,
            ));
            start += line.len() + 1;
        }
        Ok(Self {
            text,
            style,
            options,
            paragraphs,
        })
    }
}

impl InputView<'_> {
    pub(super) fn editor_visual(
        &mut self,
        id: NodeId,
        r: Rect,
        multiline: bool,
        color: Color,
    ) -> Result<Visual, String> {
        let css = self.layout.style(id).unwrap();
        let colors = super::paint::ControlColors::for_scheme(css.scheme);
        let placeholder_color = css.placeholder.unwrap_or(colors.muted);
        let selection_fill = css.selection_fill.unwrap_or(colors.selection);
        let selection_ink = css.selection_ink;
        let editor = &self.editors[&id];
        let (shown, caret, marked) = editor.presentation();
        let focused = self.focused() == Some(id);
        let selection = if focused {
            editor.visible_selection()
        } else {
            0..0
        };
        let options = crate::paragraph::text_options(self.layout.style(id).unwrap());
        let mut style = text_style(self.layout.style(id).unwrap());
        style.size = style.size.max(1.);
        if self
            .layout
            .style(id)
            .unwrap()
            .get(&silvan_schema::css::Property::LineHeight)
            .is_none()
        {
            style.line_height = style.size * 1.35;
        }
        let placeholder = if shown.is_empty() {
            self.attr(id, "placeholder").map(str::to_owned)
        } else {
            None
        };
        if !self
            .shaped_editors
            .get(&id)
            .is_some_and(|p| p.text == shown && p.style == style && p.options == options)
        {
            self.shaped_editors.insert(
                id,
                EditorParagraphs::new(shown, style.clone(), options, &mut self.layout.fonts())?,
            );
        }
        let shaped = &self.shaped_editors[&id];
        let clip = self.layout.content_box(id, r);
        let align = self
            .layout
            .style(id)
            .unwrap()
            .word(silvan_schema::css::Property::TextAlign);
        let mut v = Visual {
            #[cfg(feature = "accessibility")]
            text_clip: clip,
            ..Default::default()
        };
        let mut glyphs = vec![];
        let mut y = clip.y;
        for (index, (start, para)) in shaped.paragraphs.iter().enumerate() {
            let segment_start = v.segments.len();
            for line in para.layout(
                clip.width,
                multiline
                    && !matches!(
                        self.layout
                            .style(id)
                            .unwrap()
                            .word(silvan_schema::css::Property::WhiteSpace),
                        Some("pre" | "nowrap")
                    ),
                true,
            ) {
                if !multiline {
                    y = clip.y + (clip.height - line.height) / 2.;
                }
                let x = clip.x
                    + crate::paragraph::aligned_offset(
                        align,
                        options.rtl.unwrap_or(line.rtl),
                        (clip.width - line.width).max(0.),
                    );
                let mut segments = vec![];
                if line.fragments.is_empty() {
                    segments.push(Segment {
                        points: vec![(start + line.start, Rect::new(x, y, 1.5, line.height))],
                        rtl: false,
                    });
                }
                for f in line.fragments {
                    let points: Vec<_> = f
                        .stops
                        .iter()
                        .map(|&(byte, dx)| (start + byte, Rect::new(x + dx, y, 1.5, line.height)))
                        .collect();
                    segments.push(Segment { points, rtl: f.rtl });
                    if !f.blank || self.layout.style(id).unwrap().decorated {
                        let highlight =
                            selection_ink
                                .filter(|_| !selection.is_empty())
                                .and_then(|ink| {
                                    let mut edges = f
                                        .stops
                                        .iter()
                                        .filter(|(b, _)| {
                                            (selection.start..=selection.end).contains(&(start + b))
                                        })
                                        .map(|(_, dx)| x + dx);
                                    let first = edges.next()?;
                                    let (a, b) = edges
                                        .fold((first, first), |(a, b), x| (a.min(x), b.max(x)));
                                    (b > a).then_some((Rect::new(a, y, b - a, line.height), ink))
                                });
                        glyphs.push((f.run, [x + f.x, y + f.baseline], color, highlight));
                    }
                }
                // AccessKit orders text logically even when its fragments paint in the opposite order.
                segments.sort_by_key(|s| s.points[0].0);
                let mut merged: Vec<Segment> = vec![];
                for segment in segments {
                    if let Some(prev) = merged.last_mut()
                        && prev.rtl == segment.rtl
                        && prev.points.last() == segment.points.first()
                    {
                        prev.points.extend(segment.points.into_iter().skip(1));
                    } else {
                        merged.push(segment);
                    }
                }
                v.segments.extend(merged);
                y += line.height;
            }
            if index + 1 < shaped.paragraphs.len()
                && let Some(segment) = v.segments[segment_start..].last_mut()
            {
                let (i, r) = *segment.points.last().unwrap();
                segment.points.push((i + 1, r));
            }
        }
        // A hard break's trailing boundary lives at the beginning of the next line.
        for s in &v.segments {
            for &(byte, r) in &s.points {
                if byte > 0
                    && shaped.text.as_bytes().get(byte - 1) == Some(&b'\n')
                    && s.points[0].0 < byte
                {
                    continue;
                }
                v.stops.push((byte, r));
            }
        }
        v.stops
            .sort_by(|a, b| a.1.y.total_cmp(&b.1.y).then(a.1.x.total_cmp(&b.1.x)));
        v.stops.dedup();
        let candidate = caret
            .or_else(|| marked.as_ref().map(|r| r.start))
            .unwrap_or(0);
        let pos = v.caret_index(candidate, self.caret_hint.filter(|h| h.0 == id));
        let mut cursor = v.stops.get(pos).map(|p| p.1).unwrap_or(clip);
        let scroll = if focused {
            [
                (cursor.x + cursor.width - clip.x - clip.width).max(0.),
                (cursor.y + cursor.height - clip.y - clip.height).max(0.),
            ]
        } else {
            [0.; 2]
        };
        let translate = |r: &mut Rect| {
            r.x -= scroll[0];
            r.y -= scroll[1];
        };
        v.commands.push(PaintCommand::PushClip(clip));
        let mut underlines = vec![];
        for segment in &mut v.segments {
            for (_, r) in &mut segment.points {
                translate(r);
            }
            for pair in segment.points.windows(2) {
                let [(a, p), (b, q)] = [pair[0], pair[1]];
                let left = p.x.min(q.x);
                let width = (p.x - q.x).abs();
                if selection.start < b && a < selection.end {
                    v.commands.push(PaintCommand::FillRect(
                        Rect::new(left, p.y, width, p.height),
                        selection_fill,
                    ));
                }
                if marked.as_ref().is_some_and(|m| m.start < b && a < m.end) {
                    underlines.push(PaintCommand::FillRect(
                        Rect::new(left, p.y + p.height - 2., width, 1.),
                        color,
                    ));
                }
            }
        }
        for (_, r) in &mut v.stops {
            translate(r);
        }
        if let Some(label) = placeholder {
            let para = self.labels.get(
                (id, false),
                &mut self.layout.fonts(),
                label.lines().next().unwrap_or(""),
                &style,
                options,
            )?;
            for line in para.layout(clip.width, false, false) {
                let x = clip.x
                    + crate::paragraph::aligned_offset(
                        align,
                        line.rtl,
                        (clip.width - line.width).max(0.),
                    );
                for f in line.fragments {
                    glyphs.push((
                        f.run,
                        [x + f.x, cursor.y + f.baseline],
                        placeholder_color,
                        None,
                    ));
                }
            }
        }
        self.layout.paint_text_shadows(
            id,
            glyphs
                .iter()
                .map(|(run, [x, y], _, _)| (run, [x - scroll[0], y - scroll[1]])),
            self.mode,
            &mut v.commands,
        );
        for (run, [x, y], color, mut highlight) in glyphs {
            self.layout
                .paint_decoration(id, &run, [x - scroll[0], y - scroll[1]], &mut v.commands);
            if let Some((r, _)) = &mut highlight {
                translate(r);
            }
            crate::layout::draw_text(
                &mut v.commands,
                run,
                [x - scroll[0], y - scroll[1]],
                color,
                self.mode,
                highlight,
            );
        }
        v.commands.extend(underlines);
        if focused {
            translate(&mut cursor);
            if caret.is_some() {
                let caret_color = self
                    .layout
                    .style(id)
                    .and_then(|s| s.get(&silvan_schema::css::Property::CaretColor))
                    .and_then(|v| v.used_color(color))
                    .unwrap_or(color);
                v.commands.push(PaintCommand::FillRect(cursor, caret_color));
            }
            let local = cursor.intersect(clip);
            if !local.is_empty() {
                v.local_caret = Some(Rect::new(
                    local.x - r.x,
                    local.y - r.y,
                    local.width,
                    local.height,
                ));
            }
            let area = self.layout.visible_rect(id, local);
            if !area.is_empty() {
                v.caret = Some(area);
            }
        }
        v.commands.push(PaintCommand::PopClip);
        Ok(v)
    }

    pub(super) fn visual_motion(&mut self, id: NodeId, motion: Motion, extend: bool) {
        let editor = self.editors.get_mut(&id).unwrap();
        let Some(v) = self.visuals.get(&id).filter(|v| !v.stops.is_empty()) else {
            return;
        };
        let i = v.caret_index(
            editor.display_offset(editor.caret()),
            self.caret_hint.filter(|h| h.0 == id),
        );
        let r = v.stops[i].1;
        let first = v.stops.partition_point(|(_, p)| p.y < r.y);
        let end = v.stops.partition_point(|(_, p)| p.y <= r.y);
        let nearest = |row: usize| {
            v.stops
                .iter()
                .enumerate()
                .filter(|(_, (_, p))| p.y == v.stops[row].1.y)
                .min_by(|a, b| (a.1.1.x - r.x).abs().total_cmp(&(b.1.1.x - r.x).abs()))
                .unwrap()
                .0
        };
        let j = match motion {
            Motion::Left | Motion::Right if !extend && !editor.selection().is_empty() => {
                let a = v.caret_index(editor.display_offset(editor.anchor()), None);
                if motion == Motion::Left {
                    a.min(i)
                } else {
                    a.max(i)
                }
            }
            Motion::Left => i.saturating_sub(1),
            Motion::Right => (i + 1).min(v.stops.len() - 1),
            Motion::Home => first,
            Motion::End => end - 1,
            Motion::Up if first > 0 => nearest(first - 1),
            Motion::Down if end < v.stops.len() => nearest(end),
            Motion::Up => 0,
            Motion::Down => v.stops.len() - 1,
        };
        let byte = editor.source_offset(v.stops[j].0);
        editor.select(if extend { editor.anchor() } else { byte }, byte);
        self.caret_hint = Some((id, v.stops[j].0, j));
    }
}
impl Visual {
    pub(super) fn caret_index(&self, byte: usize, hint: Option<(NodeId, usize, usize)>) -> usize {
        if let Some((_, b, i)) = hint
            && b == byte
            && self.stops.get(i).is_some_and(|p| p.0 == byte)
        {
            return i;
        }
        self.stops.iter().position(|p| p.0 == byte).unwrap_or(0)
    }
}
