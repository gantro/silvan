use super::*;
use crate::paragraph::text_style;
use silvan_text::editor::Motion;
mod cache;
#[cfg(feature = "accessibility")]
pub(super) use cache::Segment;
pub(super) use cache::{EditorParagraphs, Geometry};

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
        let options = crate::paragraph::text_options(css);
        let mut style = text_style(css);
        style.size = style.size.max(1.);
        if css.get(&silvan_schema::css::Property::LineHeight).is_none() {
            style.line_height = style.size * 1.35;
        }
        let placeholder = if shown.is_empty() {
            self.attr(id, "placeholder").map(str::to_owned)
        } else {
            None
        };
        let clip = self.layout.content_box(id, r);
        let align = css.word(silvan_schema::css::Property::TextAlign);
        let wrap = multiline
            && !matches!(
                css.word(silvan_schema::css::Property::WhiteSpace),
                Some("pre" | "nowrap")
            );
        let shaped = {
            let mut fonts = self.layout.fonts();
            let revision = fonts.revision();
            let cache = self
                .shaped_editors
                .entry(id)
                .or_insert_with(|| EditorParagraphs::new(style.clone(), options, revision));
            if !cache.matches(&style, options, revision) {
                *cache = EditorParagraphs::new(style.clone(), options, revision);
            }
            cache.update(shown, &mut fonts)?;
            cache
        };
        let geometry = shaped.layout(clip, align, multiline, wrap);
        let mut v = Visual {
            #[cfg(feature = "accessibility")]
            text_clip: clip,
            geometry: Some(geometry.clone()),
            ..Default::default()
        };
        let mut glyphs = vec![];
        for paragraph in &shaped.paragraphs {
            for row in &paragraph.rows {
                for f in &row.line.fragments {
                    if !f.blank || css.decorated {
                        let highlight =
                            selection_ink
                                .filter(|_| !selection.is_empty())
                                .and_then(|ink| {
                                    let mut edges = f
                                        .stops
                                        .iter()
                                        .filter(|(b, _)| {
                                            (selection.start..=selection.end)
                                                .contains(&(paragraph.start + b))
                                        })
                                        .map(|(_, dx)| row.x + dx);
                                    let first = edges.next()?;
                                    let (a, b) = edges
                                        .fold((first, first), |(a, b), x| (a.min(x), b.max(x)));
                                    (b > a).then_some((
                                        Rect::new(a, row.y, b - a, row.line.height),
                                        ink,
                                    ))
                                });
                        glyphs.push((
                            f.run.clone(),
                            [row.x + f.x, row.y + f.baseline],
                            color,
                            highlight,
                        ));
                    }
                }
            }
        }
        let candidate = caret
            .or_else(|| marked.as_ref().map(|r| r.start))
            .unwrap_or(0);
        let pos = v.caret_index(candidate, self.caret_hint.filter(|h| h.0 == id));
        let mut cursor = v.stops().get(pos).map(|p| p.1).unwrap_or(clip);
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
        v.scroll = scroll;
        if !selection.is_empty() || marked.is_some() {
            for segment in &geometry.segments {
                for pair in segment.points.windows(2) {
                    let [(a, p), (b, q)] = [pair[0], pair[1]];
                    let left = p.x.min(q.x) - scroll[0];
                    let y = p.y - scroll[1];
                    let width = (p.x - q.x).abs();
                    if selection.start < b && a < selection.end {
                        v.commands.push(PaintCommand::FillRect(
                            Rect::new(left, y, width, p.height),
                            selection_fill,
                        ));
                    }
                    if marked.as_ref().is_some_and(|m| m.start < b && a < m.end) {
                        underlines.push(PaintCommand::FillRect(
                            Rect::new(left, y + p.height - 2., width, 1.),
                            color,
                        ));
                    }
                }
            }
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
        let Some(v) = self.visuals.get(&id).filter(|v| !v.stops().is_empty()) else {
            return;
        };
        let i = v.caret_index(
            editor.display_offset(editor.caret()),
            self.caret_hint.filter(|h| h.0 == id),
        );
        let stops = v.stops();
        let r = stops[i].1;
        let first = stops.partition_point(|(_, p)| p.y < r.y);
        let end = stops.partition_point(|(_, p)| p.y <= r.y);
        let nearest = |row: usize| {
            let y = stops[row].1.y;
            let begin = stops.partition_point(|(_, p)| p.y < y);
            let limit = stops.partition_point(|(_, p)| p.y <= y);
            begin
                + stops[begin..limit]
                    .iter()
                    .enumerate()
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
            Motion::Right => (i + 1).min(stops.len() - 1),
            Motion::Home => first,
            Motion::End => end - 1,
            Motion::Up if first > 0 => nearest(first - 1),
            Motion::Down if end < stops.len() => nearest(end),
            Motion::Up => 0,
            Motion::Down => stops.len() - 1,
        };
        let byte = editor.source_offset(stops[j].0);
        editor.select(if extend { editor.anchor() } else { byte }, byte);
        self.caret_hint = Some((id, stops[j].0, j));
    }
}
impl Visual {
    pub(super) fn stops(&self) -> &[(usize, Rect)] {
        self.geometry.as_ref().map_or(&[], |g| &g.stops)
    }
    #[cfg(feature = "accessibility")]
    pub(super) fn segments(&self) -> &[Segment] {
        self.geometry.as_ref().map_or(&[], |g| &g.segments)
    }
    pub(super) fn scrolled(&self, mut rect: Rect) -> Rect {
        rect.x -= self.scroll[0];
        rect.y -= self.scroll[1];
        rect
    }
    pub(super) fn caret_index(&self, byte: usize, hint: Option<(NodeId, usize, usize)>) -> usize {
        if let Some((_, b, i)) = hint
            && b == byte
            && self.stops().get(i).is_some_and(|p| p.0 == byte)
        {
            return i;
        }
        self.stops().iter().position(|p| p.0 == byte).unwrap_or(0)
    }
}
