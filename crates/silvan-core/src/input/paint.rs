use super::*;
use silvan_schema::GlyphRun;
use silvan_text::editor::stops;
use std::{collections::BTreeMap, sync::Arc};

const SELECTION: Color = Color([155, 201, 225, 255]);
const MUTED: Color = Color([100, 111, 118, 255]);
const SURFACE: Color = Color([249, 251, 248, 255]);
fn fill(out: &mut Vec<PaintCommand>, r: Rect, color: Color) {
    out.push(PaintCommand::FillRect(r, color));
}
fn glyph(
    out: &mut Vec<PaintCommand>,
    run: Arc<GlyphRun>,
    x: f32,
    top: f32,
    color: Color,
    mode: TextRenderMode,
) {
    out.push(PaintCommand::DrawGlyphRun {
        baseline: [x, top + run.ascent],
        run,
        color,
        mode,
    });
}
/// Interpolate caret stops within shaped ligatures using the cluster's advance.
fn line_stops(line: &str, run: &GlyphRun) -> Vec<(usize, f32)> {
    let mut clusters = BTreeMap::<usize, f32>::new();
    for g in &run.glyphs {
        *clusters.entry(g.cluster as usize).or_default() += g.advance[0];
    }
    let rtl = run
        .glyphs
        .first()
        .zip(run.glyphs.last())
        .is_some_and(|(a, b)| a.cluster > b.cluster);
    let mut x = if rtl { run.advance[0] } else { 0. };
    let direction = if rtl { -1. } else { 1. };
    let mut result = vec![];
    let keys: Vec<_> = clusters.keys().copied().collect();
    for (i, &start) in keys.iter().enumerate() {
        let end = keys.get(i + 1).copied().unwrap_or(line.len());
        let boundaries: Vec<_> = stops(&line[start..end])
            .filter(|&n| n < end - start)
            .collect();
        for (j, offset) in boundaries.iter().enumerate() {
            result.push((
                start + offset,
                x + direction * clusters[&start] * j as f32 / boundaries.len() as f32,
            ));
        }
        x += direction * clusters[&start];
    }
    result.push((line.len(), x));
    result
}
impl InputView<'_> {
    pub(super) fn rebuild_visuals(&mut self) -> Result<(), String> {
        self.visuals.clear();
        self.options.clear();
        for id in self.document.subtree(self.root) {
            let kind = self.widget(id);
            if kind == Widget::Other {
                continue;
            }
            let Some(r) = self.layout.bounds(id) else {
                continue;
            };
            let style = self.layout.style(id).unwrap();
            let color = if self.attr(id, "disabled").is_some() {
                MUTED
            } else {
                style.color()
            };
            let size = style.font_size().max(1.);
            let mut v = Visual::default();
            let out = &mut v.commands;
            out.push(PaintCommand::PushClip(r));
            match kind {
                Widget::Check | Widget::Radio => {
                    let s = r.width.min(r.height).min(20.);
                    let x = r.x + (r.width - s) / 2.;
                    let y = r.y + (r.height - s) / 2.;
                    if self.attr(id, "checked").is_some() {
                        let mark = if kind == Widget::Check { "✓" } else { "●" };
                        let run = Arc::new(self.layout.font().shape(mark, s)?);
                        glyph(
                            out,
                            run.clone(),
                            x + (s - run.advance[0]) / 2.,
                            y + (s - run.ascent - run.descent) / 2.,
                            color,
                            self.mode,
                        );
                    }
                }
                Widget::Range => {
                    let (min, max, _, value) = self.range(id);
                    let width = (r.width - 16.).max(0.);
                    let x = r.x + 8.;
                    let y = r.y + r.height / 2.;
                    let t = if max > min {
                        ((value - min) / (max - min)) as f32
                    } else {
                        0.
                    };
                    fill(out, Rect::new(x, y - 2., width, 4.), MUTED);
                    fill(out, Rect::new(x, y - 2., t * width, 4.), color);
                    fill(out, Rect::new(x + t * width - 5., y - 8., 10., 16.), color);
                }
                Widget::Text | Widget::Multiline => {
                    let e = &self.editors[&id];
                    let (shown, caret, marked) = e.presentation();
                    let focused = self.focused() == Some(id);
                    let selection = if focused { e.visible_selection() } else { 0..0 };
                    let placeholder = self.attr(id, "placeholder").unwrap_or_default().to_owned();
                    let clip = Rect::new(
                        r.x + 7.,
                        r.y + 3.,
                        (r.width - 14.).max(0.),
                        (r.height - 6.).max(0.),
                    );
                    out.push(PaintCommand::PushClip(clip));
                    let mut lines = vec![];
                    let mut offset = 0;
                    let line_height = size * 1.35;
                    for (row, line) in shown.split('\n').enumerate() {
                        let run = Arc::new(self.layout.font().shape(line, size)?);
                        let y = if kind == Widget::Text {
                            r.y + (r.height - run.ascent - run.descent) / 2.
                        } else {
                            clip.y + row as f32 * line_height
                        };
                        let points = line_stops(line, &run);
                        for (byte, x) in &points {
                            v.stops
                                .push((offset + byte, Rect::new(clip.x + x, y, 1.5, line_height)));
                        }
                        lines.push((run, offset, points, y));
                        offset += line.len() + 1;
                    }
                    let candidate = caret.or_else(|| marked.as_ref().map(|r| r.start));
                    let caret_rect =
                        candidate.and_then(|c| v.stops.iter().find(|(i, _)| *i == c).map(|p| p.1));
                    let scroll = if focused {
                        caret_rect.map_or([0.; 2], |c| {
                            [
                                (c.x + c.width - clip.x - clip.width).max(0.),
                                (c.y + c.height - clip.y - clip.height).max(0.),
                            ]
                        })
                    } else {
                        [0.; 2]
                    };
                    for (_, r) in &mut v.stops {
                        r.x -= scroll[0];
                        r.y -= scroll[1];
                    }
                    for (run, start, points, y) in lines {
                        let x = clip.x - scroll[0];
                        let y = y - scroll[1];
                        let extent = |range: &std::ops::Range<usize>| {
                            let mut positions = points
                                .iter()
                                .filter(|(i, _)| range.start <= start + i && start + i <= range.end)
                                .map(|(_, dx)| *dx);
                            let first = positions.next()?;
                            let (left, right) = positions
                                .fold((first, first), |(lo, hi), n| (lo.min(n), hi.max(n)));
                            Some((x + left, right - left))
                        };
                        if let Some((left, width)) = extent(&selection) {
                            fill(out, Rect::new(left, y, width, line_height), SELECTION);
                        }
                        glyph(out, run, x, y, color, self.mode);
                        if let Some((left, width)) = marked.as_ref().and_then(extent) {
                            fill(out, Rect::new(left, y + line_height - 2., width, 1.), color);
                        }
                        if shown.is_empty() && !placeholder.is_empty() {
                            let run = Arc::new(
                                self.layout
                                    .font()
                                    .shape(placeholder.lines().next().unwrap_or(""), size)?,
                            );
                            glyph(out, run, x, y, MUTED, self.mode);
                        }
                    }
                    if focused {
                        let mut c = caret_rect
                            .unwrap_or_else(|| v.stops.first().map(|p| p.1).unwrap_or(clip));
                        c.x -= scroll[0];
                        c.y -= scroll[1];
                        if caret.is_some() {
                            fill(out, c, color);
                        }
                        let area = c
                            .intersect(clip)
                            .intersect(self.layout.visible_bounds(id).unwrap_or_default());
                        if !area.is_empty() {
                            v.caret = Some(area);
                        }
                    }
                    out.push(PaintCommand::PopClip);
                }
                Widget::Select | Widget::Button
                    if kind == Widget::Select || self.tag(id) == Some("input") =>
                {
                    let label = if kind == Widget::Select {
                        self.selected(id)
                            .map(|o| self.text_content(o))
                            .unwrap_or_default()
                    } else {
                        self.attr(id, "value").unwrap_or_default().to_owned()
                    };
                    let label = label.replace(['\r', '\n'], " ");
                    let run = Arc::new(self.layout.font().shape(&label, size)?);
                    let y = r.y + (r.height - run.ascent - run.descent) / 2.;
                    glyph(out, run, r.x + 8., y, color, self.mode);
                    if kind == Widget::Select {
                        let arrow = Arc::new(self.layout.font().shape("▾", size)?);
                        glyph(out, arrow, r.x + r.width - size - 5., y, color, self.mode);
                    }
                }
                _ => {}
            }
            out.push(PaintCommand::PopClip);
            self.visuals.insert(id, v);
        }
        if let Some(id) = self.popup
            && let Some(r) = self.layout.bounds(id)
        {
            let size = self.layout.style(id).unwrap().font_size().max(1.);
            let opts = self.options_for(id);
            let h = (size * 1.8).max(24.);
            let below = (self.viewport[1] - r.y - r.height).max(0.);
            let above = r.y.max(0.);
            let opens_below = below >= opts.len() as f32 * h || below >= above;
            let rows = (((if opens_below { below } else { above }) / h).floor() as usize)
                .max(1)
                .min(opts.len());
            let current = opts
                .iter()
                .position(|&id| Some(id) == self.highlight)
                .unwrap_or(0);
            let start = (current + 1).saturating_sub(rows);
            let y = if opens_below {
                r.y + r.height
            } else {
                r.y - rows as f32 * h
            };
            for (i, opt) in opts.into_iter().skip(start).take(rows).enumerate() {
                let area = Rect::new(r.x, y + i as f32 * h, r.width, h);
                let mut out = vec![PaintCommand::PushClip(area)];
                fill(
                    &mut out,
                    area,
                    if Some(opt) == self.highlight {
                        SELECTION
                    } else {
                        SURFACE
                    },
                );
                let text = self.text_content(opt).replace(['\r', '\n'], " ");
                let run = Arc::new(self.layout.font().shape(&text, size)?);
                let ink = if self.attr(opt, "disabled").is_some() {
                    MUTED
                } else {
                    Color([27, 45, 54, 255])
                };
                let top = area.y + (h - run.ascent - run.descent) / 2.;
                glyph(&mut out, run, area.x + 8., top, ink, self.mode);
                out.push(PaintCommand::PopClip);
                self.options.push((opt, area, out));
            }
        }
        Ok(())
    }
}
