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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EmergencyWrap {
    #[default]
    Normal,
    Anywhere,
    BreakWord,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NumericSpacing {
    #[default]
    Normal,
    Tabular,
    Proportional,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabSize {
    Spaces(f32),
    Px(f32),
}
impl Default for TabSize {
    fn default() -> Self {
        Self::Spaces(8.)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextOptions {
    pub numeric: NumericSpacing,
    pub tab_size: TabSize,
    pub letter_spacing: f32,
    pub word_spacing: f32,
    pub preserve_spaces: bool,
    pub preserve_breaks: bool,
    pub wrap: EmergencyWrap,
    pub rtl: Option<bool>,
}
pub struct Span<'a> {
    pub text: &'a str,
    pub style: &'a TextStyle,
}

struct Piece {
    first: bool,
    last: bool,
    hard_break: bool,
    base: Level,
    span: usize,
    level: Level,
    run: Arc<GlyphRun>,
    stops: Vec<(usize, f32)>,
    blank: bool,
    collapsible: bool,
    break_after: bool,
    emergency: EmergencyWrap,
    tab: Option<(f32, f32)>,
    line_height: f32,
}
impl Piece {
    fn edges(&self, edges: &[[f32; 2]]) -> [f32; 2] {
        let Some([start, end]) = edges.get(self.span) else {
            return [0.; 2];
        };
        [
            if self.first { *start } else { 0. },
            if self.last { *end } else { 0. },
        ]
    }
    fn width_at(&self, x: f32) -> f32 {
        if let Some((interval, half_ch)) = self.tab {
            if interval <= 0. {
                return 0.;
            }
            let distance = interval - x.rem_euclid(interval);
            if distance < half_ch {
                distance + interval
            } else {
                distance
            }
        } else {
            self.run.advance[0]
        }
    }
}
/// One positioned fragment. Stops are logical UTF-8 boundaries and visual x coordinates.
pub struct Fragment {
    pub span: usize,
    pub run: Arc<GlyphRun>,
    pub x: f32,
    pub baseline: f32,
    pub stops: Vec<(usize, f32)>,
    /// Logical boundaries of the source span (independent of bidi reordering).
    pub first: bool,
    pub last: bool,
    pub blank: bool,
    pub rtl: bool,
}
/// Paint-only replacement for the last visible fragment. Logical runs and
/// caret stops stay intact for measurement, scrolling and selection.
pub struct Ellipsis {
    pub boundary: usize,
    pub run: Arc<GlyphRun>,
    pub x: f32,
    pub marker: Option<(Arc<GlyphRun>, f32)>,
}
pub struct Line {
    pub ellipsis: Option<Box<Ellipsis>>,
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
    strut: Option<(f32, f32)>,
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
        Self::styled(fonts, spans, &[], ellipsize)
    }
    pub fn styled(
        fonts: &mut FontRegistry,
        spans: &[Span<'_>],
        options: &[TextOptions],
        ellipsize: bool,
    ) -> Result<Self, String> {
        silvan_schema::profile::Counter::ParagraphsShaped.add(1);
        let text: String = spans.iter().map(|s| s.text).collect();
        let bidi = BidiInfo::new(
            &text,
            options
                .first()
                .and_then(|o| o.rtl)
                .map(|rtl| if rtl { Level::rtl() } else { Level::ltr() }),
        );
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
            let hard_break = matches!(
                g,
                "\n" | "\r" | "\r\n" | "\u{b}" | "\u{c}" | "\u{85}" | "\u{2028}" | "\u{2029}"
            );
            let display = if hard_break || g == "\t" { " " } else { g };
            let (face, missing) =
                fonts.resolve(&candidates[span], &spans[span].style.font, display);
            let paragraph = bidi.paragraphs.partition_point(|p| p.range.end <= i);
            let key = SegmentKey {
                tab: g == "\t",
                options: options.get(span).copied().unwrap_or_default(),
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
                    || old.tab
                    || key.tab
                    || old.options != key.options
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
        for i in 0..pieces.len() {
            let span = pieces[i].span;
            pieces[i].first = i == 0 || pieces[i - 1].span != span;
            pieces[i].last = i + 1 == pieces.len() || pieces[i + 1].span != span;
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
            strut: None,
            len: text.len(),
            line_height: spans.first().map_or(0., |s| s.style.line_height),
            ellipsis,
        })
    }

    /// Configure CSS inline formatting without reshaping on width changes.
    pub fn configure_inline(
        &mut self,
        fonts: &mut FontRegistry,
        parent: &TextStyle,
        first: Option<&TextStyle>,
        nowrap: impl Fn(usize) -> bool,
    ) -> Result<(), String> {
        if first != Some(parent) && !self.pieces.is_empty() {
            let candidates = fonts.candidates(&parent.font);
            let (face, _) = fonts.resolve(&candidates, &parent.font, " ");
            let run = fonts
                .instance(face, parent.font.weight)
                .shape(" ", parent.size.max(0.01))?;
            let above = if parent.size == 0. {
                parent.line_height * 0.5
            } else {
                (parent.line_height + run.ascent - run.descent) * 0.5
            };
            self.strut = Some((above, parent.line_height - above));
            self.line_height = parent.line_height;
        }
        for i in 0..self.pieces.len() {
            let next = self.pieces.get(i + 1).is_some_and(|p| nowrap(p.span));
            let p = &mut self.pieces[i];
            if nowrap(p.span) {
                if next && !p.hard_break {
                    p.break_after = false;
                }
                p.emergency = EmergencyWrap::Normal;
            }
        }
        Ok(())
    }
    /// Logical start/end advances for each span, resolved by the containing block.
    pub fn inline_lines(&self, width: f32, edges: &[[f32; 2]], minimum: bool) -> Vec<Line> {
        self.lines(width, true, false, minimum, edges)
    }
    pub fn layout(&self, width: f32, wrap: bool, preserve_spaces: bool) -> Vec<Line> {
        silvan_schema::profile::Counter::ParagraphsReflowed.add(1);
        self.lines(width, wrap, preserve_spaces, false, &[])
    }
    pub fn min_content(&self, wrap: bool) -> Vec<Line> {
        self.lines(0., wrap, false, true, &[])
    }
    fn lines(
        &self,
        width: f32,
        wrap: bool,
        preserve_spaces: bool,
        min_content: bool,
        edges: &[[f32; 2]],
    ) -> Vec<Line> {
        let advance = |p: &Piece, x: f32| {
            let [start, end] = p.edges(edges);
            start + p.width_at(x + start) + end
        };
        let paint_limit = if min_content { f32::INFINITY } else { width };
        let mut lines = vec![];
        let mut start = 0;
        let mut group = 0;
        let mut used = 0.;
        // Keep an unbreakable word together even when it crosses several styled runs.
        for i in 0..self.pieces.len() {
            if !self.pieces[i].break_after && i + 1 < self.pieces.len() {
                continue;
            }
            let group_extent = |start: f32| {
                self.pieces[group..=i]
                    .iter()
                    .fold(start, |x, p| x + advance(p, x))
                    - start
            };
            let mut group_width = group_extent(used);
            let trailing: f32 = self.pieces[group..=i]
                .iter()
                .rev()
                .take_while(|p| p.blank)
                .map(|p| p.run.advance[0])
                .sum();
            if wrap && group > start && used + group_width - trailing > width {
                lines.push(self.line(start..group, paint_limit, preserve_spaces, edges));
                start = group;
                used = 0.;
                group_width = group_extent(used);
            }
            if wrap
                && group_width - trailing > width
                && self.pieces[group..=i].iter().any(|p| {
                    p.emergency == EmergencyWrap::Anywhere
                        || (!min_content && p.emergency == EmergencyWrap::BreakWord)
                })
            {
                for j in group..=i {
                    let p = &self.pieces[j];
                    if j > start && used + advance(p, used) > width && !p.blank {
                        lines.push(self.line(start..j, paint_limit, preserve_spaces, edges));
                        start = j;
                        used = 0.;
                    }
                    used += advance(p, used);
                }
            } else {
                used += group_width;
            }
            group = i + 1;
            if self.pieces[i].hard_break {
                lines.push(self.line(start..group, paint_limit, preserve_spaces, edges));
                start = group;
                used = 0.;
            }
        }
        // A terminal preserved break ends the last CSS line. Editors also need
        // an empty line for the insertion point after that break.
        if preserve_spaces || start < self.pieces.len() || lines.is_empty() {
            lines.push(self.line(
                start..self.pieces.len(),
                paint_limit,
                preserve_spaces,
                edges,
            ));
        }
        lines
    }

    fn line(
        &self,
        range: Range<usize>,
        limit: f32,
        preserve_spaces: bool,
        edges: &[[f32; 2]],
    ) -> Line {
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
        // Negative half-leading is valid. Clamping either side to zero
        // increases the line box for tight or zero line heights.
        let (mut baseline, mut below) = self.strut.unwrap_or(if pieces.is_empty() {
            (0., 0.)
        } else {
            (f32::NEG_INFINITY, f32::NEG_INFINITY)
        });
        for p in pieces {
            let ascent = p.run.ascent + (p.line_height - p.run.ascent - p.run.descent) * 0.5;
            baseline = baseline.max(ascent);
            below = below.max(p.line_height - ascent);
        }
        let mut x = 0.;
        let mut fragments = vec![];
        for i in BidiInfo::reorder_visual(&levels) {
            let p = &pieces[i];
            let [start_edge, end_edge] = p.edges(edges);
            let (left, right) = if levels[i].is_rtl() {
                (end_edge, start_edge)
            } else {
                (start_edge, end_edge)
            };
            x += left;
            let advance = p.width_at(x);
            let run = if p.tab.is_some() {
                let mut run = (*p.run).clone();
                run.advance[0] = advance;
                Arc::new(run)
            } else {
                p.run.clone()
            };
            let stops = p
                .stops
                .iter()
                .map(|&(byte, dx)| {
                    let dx = if p.tab.is_some() && p.run.advance[0] > 0. {
                        dx * advance / p.run.advance[0]
                    } else {
                        dx
                    };
                    (
                        byte,
                        x + if levels[i].is_rtl() != p.run.rtl {
                            advance - dx
                        } else {
                            dx
                        },
                    )
                })
                .collect();
            fragments.push(Fragment {
                first: p.first,
                last: p.last,
                span: p.span,
                run,
                x,
                baseline,
                stops,
                blank: p.blank,
                rtl: levels[i].is_rtl(),
            });
            x += advance + right;
        }
        let mut line = Line {
            ellipsis: None,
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
            line.ellipsis = line.elide(limit, mark);
        }
        line
    }
}

#[derive(Clone, Copy)]
struct SegmentKey {
    tab: bool,
    options: TextOptions,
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
        options,
        tab,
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
        if hard_break || tab {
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
        options.numeric,
    )?;
    if style.size == 0. || hard_break {
        run.advance = [0.; 2];
        run.glyphs.clear();
        if style.size == 0. {
            run.ascent = 0.;
            run.descent = 0.;
        }
    }
    if !hard_break && (options.letter_spacing != 0. || options.word_spacing != 0.) {
        let mut extra = 0.;
        let mut boundaries: Vec<_> = run.glyphs.iter().map(|g| g.cluster as usize).collect();
        boundaries.sort_unstable();
        boundaries.dedup();
        boundaries.push(source.len());
        for cluster in run.glyphs.chunk_by_mut(|a, b| a.cluster == b.cluster) {
            let first = cluster[0].cluster as usize;
            let end = boundaries[boundaries.partition_point(|&n| n <= first)];
            let subset = &source[first..end];
            let spacing = options.letter_spacing * subset.graphemes(true).count() as f32
                + options.word_spacing
                    * subset
                        .chars()
                        .filter(|c| matches!(c, ' ' | '\u{a0}'))
                        .count() as f32;
            let advance = cluster.iter().map(|g| g.advance[0]).sum::<f32>();
            let spacing = spacing.max(-advance);
            for g in cluster.iter_mut() {
                g.origin[0] += extra;
            }
            cluster.last_mut().unwrap().advance[0] += spacing;
            extra += spacing;
        }
        run.advance[0] += extra;
    }
    let stops = cluster_stops(source, &run, range.start);
    for glyph in &mut run.glyphs {
        glyph.cluster += range.start as u32;
    }
    // Split the already shaped run at paint boundaries. Kerning and ligatures
    // survive adjacent spans; a cluster inherits the paint of its first grapheme.
    let owner = |byte| boundaries.partition_point(|&end| end <= byte);
    let tab = tab.then(|| {
        let width = match options.tab_size {
            TabSize::Spaces(n) => n * (run.advance[0] + options.word_spacing),
            TabSize::Px(px) => px,
        };
        (
            width,
            0.5 * style.size * fonts.zero_advance(&style.font, options.numeric),
        )
    });
    let piece = |span, run, stops, break_after| Piece {
        first: false,
        last: false,
        hard_break,
        base,
        span,
        level,
        run: Arc::new(run),
        stops,
        blank,
        collapsible: !options.preserve_spaces && (hard_break || source.chars().all(|c| c == ' ')),
        emergency: options.wrap,
        tab,
        break_after,
        line_height: style.line_height,
    };
    if (owner(range.start) == owner(range.end - 1) && options.wrap == EmergencyWrap::Normal)
        || run.glyphs.is_empty()
    {
        return Ok(vec![piece(
            owner(range.start),
            run,
            stops,
            breaks.contains(&range.end),
        )]);
    }
    let mut groups: Vec<_> = run
        .glyphs
        .chunk_by(|a, b| {
            (options.wrap == EmergencyWrap::Normal || a.cluster == b.cluster)
                && owner(a.cluster as usize) == owner(b.cluster as usize)
        })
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
    fn elide(&self, limit: f32, marker: &Arc<GlyphRun>) -> Option<Box<Ellipsis>> {
        let room = (limit - marker.advance[0]).max(0.);
        let mut boundary = None;
        'outer: for n in 0..self.fragments.len() {
            let i = if self.rtl {
                self.fragments.len() - 1 - n
            } else {
                n
            };
            let f = &self.fragments[i];
            let mut extent = 0.;
            let mut count = 0;
            let mut clusters = f.run.glyphs.chunk_by(|a, b| a.cluster == b.cluster);
            while let Some(group) = if self.rtl {
                clusters.next_back()
            } else {
                clusters.next()
            } {
                extent += group.iter().map(|g| g.advance[0]).sum::<f32>();
                let used = if self.rtl {
                    self.width - f.x - f.run.advance[0]
                } else {
                    f.x
                } + extent;
                // The first visual cluster is always painted, clipped by the scrollport.
                if used > room && boundary.is_some() {
                    break 'outer;
                }
                count += group.len();
                boundary = Some((i, count, extent, used));
            }
        }
        let (i, count, extent, used) = boundary?;
        let f = &self.fragments[i];
        let x = if self.rtl {
            f.x + f.run.advance[0] - extent
        } else {
            f.x
        };
        let run = if count == f.run.glyphs.len() {
            f.run.clone()
        } else {
            let mut run = (*f.run).clone();
            if self.rtl {
                run.glyphs.drain(..run.glyphs.len() - count);
                for g in &mut run.glyphs {
                    g.origin[0] -= x - f.x;
                }
            } else {
                run.glyphs.truncate(count);
            }
            run.advance[0] = extent;
            Arc::new(run)
        };
        let mx = if self.rtl {
            x - marker.advance[0]
        } else {
            x + extent
        };
        Some(Box::new(Ellipsis {
            boundary: i,
            run,
            x,
            marker: (used < limit).then(|| (marker.clone(), mx)),
        }))
    }
}
