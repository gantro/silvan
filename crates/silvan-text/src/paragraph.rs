//! Width-independent shaping and line layout in logical pixels. Byte offsets refer
//! to the concatenated UTF-8 text, including across styled span boundaries.
use crate::{FontRegistry, FontRequest, editor::stops};
use silvan_schema::GlyphRun;
use std::{
    collections::{BTreeMap, HashSet},
    ops::Range,
    sync::Arc,
};
use unicode_bidi::{BidiInfo, Level};
use unicode_linebreak::linebreaks;
use unicode_script::{Script, UnicodeScript};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, PartialEq)]
pub struct TextStyle {
    pub font: FontRequest,
    pub size: f32,
    pub line_height: f32,
}
pub struct Span<'a> {
    pub text: &'a str,
    pub style: &'a TextStyle,
}

struct Piece {
    hard_break: bool,
    base: Level,
    span: usize,
    level: Level,
    run: Arc<GlyphRun>,
    stops: Vec<(usize, f32)>,
    blank: bool,
    collapsible: bool,
    break_after: bool,
    line_height: f32,
}
/// One positioned fragment. Stops are logical UTF-8 boundaries and visual x coordinates.
pub struct Fragment {
    pub span: usize,
    pub run: Arc<GlyphRun>,
    pub x: f32,
    pub baseline: f32,
    pub stops: Vec<(usize, f32)>,
    pub blank: bool,
    pub rtl: bool,
}
pub struct Line {
    /// First logical byte on this line, including empty lines.
    pub start: usize,
    pub fragments: Vec<Fragment>,
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
    pub rtl: bool,
}
pub struct ShapedParagraph {
    pieces: Vec<Piece>,
    len: usize,
    line_height: f32,
    ellipsis: Option<Arc<GlyphRun>>,
}

/// Distribute a ligature's advance among its extended graphemes. RTL offsets
/// decrease in x even though byte offsets always increase.
fn cluster_stops(text: &str, run: &GlyphRun, start: usize) -> Vec<(usize, f32)> {
    let mut advances = BTreeMap::<usize, f32>::new();
    for glyph in &run.glyphs {
        *advances.entry(glyph.cluster as usize).or_default() += glyph.advance[0];
    }
    let mut x = if run.rtl { run.advance[0] } else { 0. };
    let sign = if run.rtl { -1. } else { 1. };
    let mut boundaries = stops(text).peekable();
    let mut points = vec![];
    let mut clusters = advances.into_iter().peekable();
    while let Some((_, width)) = clusters.next() {
        let end = clusters.peek().map_or(text.len(), |(i, _)| *i);
        let first = points.len();
        while boundaries.peek().is_some_and(|&i| i < end) {
            points.push((start + boundaries.next().unwrap(), x));
        }
        let count = points.len() - first;
        for (j, (_, pos)) in points[first..].iter_mut().enumerate() {
            *pos += sign * width * j as f32 / count as f32;
        }
        x += sign * width;
    }
    if points.is_empty() && !text.is_empty() {
        points.push((start, x));
    }
    points.push((start + text.len(), x));
    points
}

impl ShapedParagraph {
    /// Shape styled text using Unicode break opportunities and paragraph embedding levels.
    pub fn new(
        fonts: &mut FontRegistry,
        spans: &[Span<'_>],
        ellipsize: bool,
    ) -> Result<Self, String> {
        silvan_schema::profile::Counter::ParagraphsShaped.add(1);
        let text: String = spans.iter().map(|s| s.text).collect();
        let bidi = BidiInfo::new(&text, None);
        if spans.iter().any(|s| {
            ![s.style.size, s.style.line_height]
                .iter()
                .all(|n| n.is_finite() && *n >= 0.)
        }) {
            return Err("paragraph metrics must be finite and nonnegative".into());
        }
        let breaks: HashSet<_> = linebreaks(&text).map(|(i, _)| i).collect();
        let mut pieces = vec![];
        let mut boundaries = vec![];
        let mut end = 0;
        for span in spans {
            end += span.text.len();
            boundaries.push(end);
        }
        let candidates: Vec<_> = spans
            .iter()
            .map(|s| fonts.candidates(&s.style.font))
            .collect();
        // Itemize by grapheme so fallback and style boundaries never split a combining sequence.
        let mut segment = 0;
        let mut previous: Option<SegmentKey> = None;
        let mut script = Script::Common;
        for (i, g) in text.grapheme_indices(true) {
            let span = boundaries.partition_point(|&end| end <= i);
            let (face, missing) = fonts.resolve(&candidates[span], &spans[span].style.font, g);
            let hard_break = matches!(
                g,
                "\n" | "\r" | "\r\n" | "\u{b}" | "\u{c}" | "\u{85}" | "\u{2028}" | "\u{2029}"
            );
            let paragraph = bidi.paragraphs.partition_point(|p| p.range.end <= i);
            let key = SegmentKey {
                hard_break,
                base: bidi.paragraphs[paragraph].level,
                span,
                face,
                level: bidi.levels[i],
                blank: g.chars().all(char::is_whitespace),
                missing,
            };
            let current_script = g
                .chars()
                .map(|c| c.script())
                .find(|s| !matches!(s, Script::Common | Script::Inherited));
            if let Some(old) = previous
                && (old.face != face
                    || old.level != key.level
                    || old.blank != key.blank
                    || old.hard_break
                    || hard_break
                    || old.missing
                    || missing
                    || spans[old.span].style != spans[span].style
                    || breaks.contains(&i)
                    || current_script.is_some_and(|s| script != Script::Common && s != script))
            {
                pieces.extend(shape_segment(
                    fonts,
                    &text,
                    segment..i,
                    old,
                    spans,
                    &boundaries,
                    &breaks,
                )?);
                segment = i;
                script = Script::Common;
            }
            if let Some(s) = current_script {
                script = s;
            }
            previous = Some(key);
        }
        if let Some(key) = previous {
            pieces.extend(shape_segment(
                fonts,
                &text,
                segment..text.len(),
                key,
                spans,
                &boundaries,
                &breaks,
            )?);
        }
        let ellipsis = if ellipsize
            && let Some(span) = spans.first()
            && span.style.size > 0.
        {
            let (face, _) = fonts.resolve(&candidates[0], &spans[0].style.font, "…");
            Some(Arc::new(
                fonts
                    .instance(face, span.style.font.weight)
                    .shape("…", span.style.size)?,
            ))
        } else {
            None
        };
        Ok(Self {
            pieces,
            len: text.len(),
            line_height: spans.first().map_or(0., |s| s.style.line_height),
            ellipsis,
        })
    }

    pub fn layout(&self, width: f32, wrap: bool, preserve_spaces: bool) -> Vec<Line> {
        let mut lines = vec![];
        let mut start = 0;
        let mut group = 0;
        let mut used = 0.;
        // Keep an unbreakable word together even when it crosses several styled runs.
        for i in 0..self.pieces.len() {
            if !self.pieces[i].break_after && i + 1 < self.pieces.len() {
                continue;
            }
            let group_width: f32 = self.pieces[group..=i]
                .iter()
                .map(|p| p.run.advance[0])
                .sum();
            let trailing: f32 = self.pieces[group..=i]
                .iter()
                .rev()
                .take_while(|p| p.blank)
                .map(|p| p.run.advance[0])
                .sum();
            if wrap && group > start && used + group_width - trailing > width {
                lines.push(self.line(start..group, width, preserve_spaces));
                start = group;
                used = 0.;
            }
            used += group_width;
            group = i + 1;
            if self.pieces[i].hard_break {
                lines.push(self.line(start..group, width, preserve_spaces));
                start = group;
                used = 0.;
            }
        }
        lines.push(self.line(start..self.pieces.len(), width, preserve_spaces));
        lines
    }

    fn line(&self, range: Range<usize>, limit: f32, preserve_spaces: bool) -> Line {
        let pieces = &self.pieces[range];
        let start = pieces
            .first()
            .and_then(|p| p.stops.first())
            .map_or(self.len, |p| p.0);
        let base = pieces.first().map_or(Level::ltr(), |p| p.base);
        let mut end = pieces.len();
        while !preserve_spaces && end > 0 && pieces[end - 1].collapsible {
            end -= 1;
        }
        let pieces = &pieces[..end];
        let mut levels: Vec<_> = pieces.iter().map(|p| p.level).collect();
        // UAX #9 L1 resets trailing whitespace to the paragraph level on each soft line.
        for (level, _) in levels
            .iter_mut()
            .zip(pieces)
            .rev()
            .take_while(|(_, p)| p.blank)
        {
            *level = base;
        }
        let mut baseline = 0_f32;
        let mut below = 0_f32;
        for p in pieces {
            let ascent = p.run.ascent + (p.line_height - p.run.ascent - p.run.descent) * 0.5;
            baseline = baseline.max(ascent);
            below = below.max(p.line_height - ascent);
        }
        let mut x = 0.;
        let mut fragments = vec![];
        for i in BidiInfo::reorder_visual(&levels) {
            let p = &pieces[i];
            let stops = p
                .stops
                .iter()
                .map(|&(byte, dx)| {
                    (
                        byte,
                        x + if levels[i].is_rtl() != p.run.rtl {
                            p.run.advance[0] - dx
                        } else {
                            dx
                        },
                    )
                })
                .collect();
            fragments.push(Fragment {
                span: p.span,
                run: p.run.clone(),
                x,
                baseline,
                stops,
                blank: p.blank,
                rtl: levels[i].is_rtl(),
            });
            x += p.run.advance[0];
        }
        let mut line = Line {
            start,
            fragments,
            width: x,
            height: (baseline + below).max(self.line_height),
            baseline,
            rtl: base.is_rtl(),
        };
        if x > limit
            && let Some(mark) = &self.ellipsis
        {
            line.truncate(limit, mark);
        }
        line
    }
}

#[derive(Clone, Copy)]
struct SegmentKey {
    hard_break: bool,
    base: Level,
    span: usize,
    face: usize,
    level: Level,
    blank: bool,
    missing: bool,
}

fn shape_segment(
    fonts: &mut FontRegistry,
    text: &str,
    range: Range<usize>,
    key: SegmentKey,
    spans: &[Span<'_>],
    boundaries: &[usize],
    breaks: &HashSet<usize>,
) -> Result<Vec<Piece>, String> {
    let SegmentKey {
        hard_break,
        base,
        span,
        face,
        level,
        blank,
        missing,
    } = key;
    let style = spans[span].style;
    let source = &text[range.clone()];
    let mut run = fonts.instance(face, style.font.weight).shape_directed(
        if hard_break {
            " "
        } else if missing {
            "�"
        } else {
            source
        },
        style.size.max(0.01),
        Some(level.is_rtl()),
        &text[..range.start],
        &text[range.end..],
    )?;
    if style.size == 0. || hard_break {
        run.advance = [0.; 2];
        run.glyphs.clear();
        if style.size == 0. {
            run.ascent = 0.;
            run.descent = 0.;
        }
    }
    let stops = cluster_stops(source, &run, range.start);
    for glyph in &mut run.glyphs {
        glyph.cluster += range.start as u32;
    }
    // Split the already shaped run at paint boundaries. Kerning and ligatures
    // survive adjacent spans; a cluster inherits the paint of its first grapheme.
    let owner = |byte| boundaries.partition_point(|&end| end <= byte);
    let piece = |span, run, stops, break_after| Piece {
        hard_break,
        base,
        span,
        level,
        run: Arc::new(run),
        stops,
        blank,
        collapsible: hard_break || source.chars().all(|c| c == ' '),
        break_after,
        line_height: style.line_height,
    };
    if owner(range.start) == owner(range.end - 1) || run.glyphs.is_empty() {
        return Ok(vec![piece(
            owner(range.start),
            run,
            stops,
            breaks.contains(&range.end),
        )]);
    }
    let mut groups: Vec<_> = run
        .glyphs
        .chunk_by(|a, b| owner(a.cluster as usize) == owner(b.cluster as usize))
        .collect();
    if run.rtl {
        groups.reverse();
    }
    let mut result = vec![];
    let mut pen = if run.rtl { run.advance[0] } else { 0. };
    for (i, group) in groups.iter().enumerate() {
        let first = group.iter().map(|g| g.cluster as usize).min().unwrap();
        let end = groups
            .get(i + 1)
            .and_then(|next| next.iter().map(|g| g.cluster as usize).min())
            .unwrap_or(range.end);
        let width = group.iter().map(|g| g.advance[0]).sum::<f32>();
        let left = if run.rtl { pen - width } else { pen };
        let mut glyphs = group.to_vec();
        for g in &mut glyphs {
            g.origin[0] -= left;
        }
        let points = stops
            .iter()
            .filter(|(byte, _)| (first..=end).contains(byte))
            .map(|&(b, x)| (b, x - left))
            .collect();
        let part = GlyphRun {
            face: run.face,
            rtl: run.rtl,
            size: run.size,
            ascent: run.ascent,
            descent: run.descent,
            glyphs,
            advance: [width, 0.],
        };
        result.push(piece(owner(first), part, points, breaks.contains(&end)));
        pen = if run.rtl { left } else { left + width };
    }
    Ok(result)
}

impl Line {
    /// Keep complete visual glyph clusters at the inline end, then append the shaped marker.
    fn truncate(&mut self, limit: f32, marker: &Arc<GlyphRun>) {
        let room = (limit - marker.advance[0]).max(0.);
        let min = if self.rtl { self.width - room } else { 0. };
        let max = if self.rtl { self.width } else { room };
        let mut fragments = Vec::new();
        let mut x = if self.rtl { marker.advance[0] } else { 0. };
        for mut f in self.fragments.drain(..) {
            let mut pen = f.x;
            let mut kept = vec![];
            let mut left = None;
            for cluster in f.run.glyphs.chunk_by(|a, b| a.cluster == b.cluster) {
                let width: f32 = cluster.iter().map(|g| g.advance[0]).sum();
                if pen >= min && pen + width <= max {
                    left.get_or_insert(pen);
                    kept.extend_from_slice(cluster);
                }
                pen += width;
            }
            if let Some(left) = left {
                let mut run = (*f.run).clone();
                run.advance[0] = kept.iter().map(|g| g.advance[0]).sum();
                for g in &mut kept {
                    g.origin[0] -= left - f.x;
                }
                run.glyphs = kept;
                f.stops
                    .retain(|&(_, pos)| pos >= left && pos <= left + run.advance[0]);
                for (_, pos) in &mut f.stops {
                    *pos += x - left;
                }
                f.x = x;
                x += run.advance[0];
                f.run = Arc::new(run);
                fragments.push(f);
            }
        }
        if marker.advance[0] <= limit {
            fragments.push(Fragment {
                span: 0,
                run: marker.clone(),
                x: if self.rtl { 0. } else { x },
                baseline: self.baseline,
                stops: vec![],
                blank: false,
                rtl: self.rtl,
            });
            if !self.rtl {
                x += marker.advance[0];
            }
        } else {
            x = 0.;
        }
        self.fragments = fragments;
        self.width = x;
    }
}
