use super::*;
use crate::cascade::SelectionMode;
use std::ops::Range;

type FragmentPosition = (Rc<[silvan_text::paragraph::Line]>, usize, usize, usize);

#[derive(PartialEq, Clone, Copy)]
struct Endpoint {
    id: NodeId,
    byte: usize,
}

#[derive(Default)]
pub(super) struct Selection {
    dragging: bool,
    anchor: Option<Endpoint>,
    focus: Option<Endpoint>,
    ranges: HashMap<NodeId, Range<usize>>,
}

impl LayoutTree<'_> {
    fn selection_frag(&self, placed: &Placed) -> Option<FragmentPosition> {
        let (key, line, index) = placed.fragment?;
        let Leaf::Text(p) = self.tree.get_node_context(key)? else {
            return None;
        };
        let lines = p.lines(self.tree.layout(key).ok()?.size.width);
        let start = p.starts[lines[line].fragments[index].span];
        Some((lines, line, index, start))
    }
    fn selection_hit(&self, id: NodeId, point: [f32; 2]) -> Option<Endpoint> {
        let p = self
            .placements(id)
            .rev()
            .find(|p| p.fragment.is_some() && p.space.hit(p.region, point))?;
        let (lines, line, index, start) = self.selection_frag(p)?;
        let f = &lines[line].fragments[index];
        let x = p.space.local(point)?.x as f32 - p.rect.x + f.x;
        // A selection ending on the marker includes the elided logical text.
        let row = &lines[line];
        if let Some(e) = row.ellipsis.as_deref()
            && let Some((mark, mx)) = &e.marker
            && x >= *mx
            && x < mx + mark.advance[0]
            && let Some((key, _, _)) = p.fragment
            && self
                .placed
                .iter()
                .any(|b| b.fragment == Some((key, line, e.boundary)) && b.marker.is_some())
            && let Some(Leaf::Text(para)) = self.tree.get_node_context(key)
            && let Some((span, byte)) = row
                .fragments
                .iter()
                .filter_map(|f| f.stops.last().map(|s| (f.span, s.0)))
                .max_by_key(|s| s.1)
        {
            return Some(Endpoint {
                id: para.sources[span].id,
                byte: byte.saturating_sub(para.starts[span]),
            });
        }
        let byte = f
            .stops
            .iter()
            .min_by(|a, b| (a.1 - x).abs().total_cmp(&(b.1 - x).abs()))?
            .0;
        Some(Endpoint {
            id,
            byte: byte.saturating_sub(start),
        })
    }
    pub(crate) fn clear_selection(&mut self) {
        #[cfg(feature = "canvas")]
        self.recording.clear();
        self.selection = Selection::default();
    }
    pub(crate) fn select_point(
        &mut self,
        doc: &Document,
        root: NodeId,
        point: [f32; 2],
        extend: bool,
    ) {
        if extend && !self.selection.dragging {
            return;
        }
        #[cfg(feature = "canvas")]
        self.recording.clear();
        let target = self.hit_test(point);
        if let Some(id) = target
            && self.nodes[&id].style.user_select == SelectionMode::None
        {
            if !extend {
                // A click in an excluded subtree preserves the previous selection.
                self.selection.dragging = false;
            } else if let Some(edge) = self.selection_boundary(doc, root, id) {
                self.selection.focus = Some(edge);
                self.update_selection(doc, root);
            }
            return;
        }
        if !extend {
            self.clear_selection();
        }
        let Some(hit) = target.and_then(|id| self.selection_hit(id, point)) else {
            return;
        };
        self.selection.dragging = true;
        if !extend {
            self.selection.anchor = Some(hit);
        }
        self.selection.focus = Some(hit);
        self.update_selection(doc, root);
    }

    fn selection_boundary(
        &self,
        doc: &Document,
        root: NodeId,
        excluded: NodeId,
    ) -> Option<Endpoint> {
        let anchor = self.selection.anchor?;
        let order: HashMap<_, _> = doc
            .subtree(root)
            .into_iter()
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let target = *order.get(&excluded)?;
        let sources = self.selection_sources(doc, root);
        if *order.get(&anchor.id)? < target {
            let &(id, key, span) = sources.iter().rev().find(|s| order[&s.0] < target)?;
            let Leaf::Text(p) = self.tree.get_node_context(key)? else {
                return None;
            };
            Some(Endpoint {
                id,
                byte: p.starts[span + 1] - p.starts[span],
            })
        } else {
            let &(id, _, _) = sources.iter().find(|s| order[&s.0] > target)?;
            Some(Endpoint { id, byte: 0 })
        }
    }
    // Rebuild in logical DOM order. Visual fragment order can differ for bidi text.
    fn selection_sources(&self, doc: &Document, root: NodeId) -> Vec<(NodeId, tf::NodeId, usize)> {
        let mut sources = HashMap::new();
        let mut flows = HashSet::new();
        for p in &self.placed {
            if let Some((key, _, _)) = p.fragment
                && flows.insert(key)
                && let Some(Leaf::Text(para)) = self.tree.get_node_context(key)
            {
                for (span, s) in para.sources.iter().enumerate() {
                    if self.visible(s.id)
                        && self.nodes[&s.id].style.user_select != SelectionMode::None
                    {
                        sources.insert(s.id, (key, span));
                    }
                }
            }
        }
        doc.subtree(root)
            .into_iter()
            .filter_map(|id| sources.remove(&id).map(|(k, s)| (id, k, s)))
            .collect()
    }
    fn atomic_owner(&self, id: NodeId) -> Option<NodeId> {
        std::iter::successors(Some(id), |id| self.nodes[id].parent)
            .take_while(|id| self.nodes[id].style.user_select == SelectionMode::All)
            .last()
    }
    pub(super) fn update_selection(&mut self, doc: &Document, root: NodeId) {
        let (Some(anchor), Some(focus)) = (self.selection.anchor, self.selection.focus) else {
            return;
        };
        if !self.nodes.contains_key(&anchor.id) || !self.nodes.contains_key(&focus.id) {
            self.clear_selection();
            return;
        }
        if anchor == focus && self.atomic_owner(anchor.id).is_none() {
            self.selection.ranges.clear();
            return;
        }
        let sources = self.selection_sources(doc, root);
        let extent = |e: Endpoint| {
            let i = sources.iter().position(|s| s.0 == e.id)?;
            let mut range = ((i, e.byte), (i, e.byte));
            if let Some(owner) = self.atomic_owner(e.id) {
                let mut members = sources
                    .iter()
                    .enumerate()
                    .filter(|(_, s)| {
                        std::iter::successors(Some(s.0), |id| self.nodes[id].parent)
                            .any(|id| id == owner)
                    })
                    .map(|(index, _)| index);
                let first = members.next()?;
                range = (
                    (first, 0),
                    (members.next_back().unwrap_or(first), usize::MAX),
                );
            }
            Some(range)
        };
        let (Some(a), Some(b)) = (extent(anchor), extent(focus)) else {
            self.clear_selection();
            return;
        };
        let (start, end) = (a.0.min(b.0), a.1.max(b.1));
        self.selection.ranges.clear();
        for (i, &(id, key, span)) in sources.iter().enumerate().take(end.0 + 1).skip(start.0) {
            let Some(Leaf::Text(p)) = self.tree.get_node_context(key) else {
                continue;
            };
            let len = p.starts[span + 1] - p.starts[span];
            let from = if i == start.0 { start.1.min(len) } else { 0 };
            let to = if i == end.0 { end.1.min(len) } else { len };
            if from < to {
                self.selection.ranges.insert(id, from..to);
            }
        }
    }
    pub(crate) fn selected_document_text(&self, doc: &Document, root: NodeId) -> String {
        if self.selection.ranges.is_empty() {
            return String::new();
        }
        let mut text = String::new();
        let mut flow = None;
        let mut normalized = Vec::new();
        for (id, key, span) in self.selection_sources(doc, root) {
            let Some(range) = self.selection.ranges.get(&id) else {
                continue;
            };
            if flow != Some(key) {
                if flow.is_some() {
                    text.push('\n');
                }
                flow = Some(key);
                let Some(Leaf::Text(p)) = self.tree.get_node_context(key) else {
                    continue;
                };
                normalized = Paragraph::normalize(&p.sources);
            }
            let source = &normalized[span];
            text.push_str(
                &source[source.floor_char_boundary(range.start)
                    ..source.floor_char_boundary(range.end)],
            );
        }
        text
    }
    pub(super) fn paint_selection(
        &self,
        p: &Placed,
        out: &mut Vec<PaintCommand>,
    ) -> Option<(Rect, Color)> {
        let range = self.selection.ranges.get(&p.id)?;
        let (lines, line, index, start) = self.selection_frag(p)?;
        let f = &lines[line].fragments[index];
        let mut edges = f
            .stops
            .iter()
            .filter(|(b, _)| (range.start + start..=range.end + start).contains(b))
            .map(|(_, x)| *x);
        let first = edges.next()?;
        let (left, right) = edges.fold((first, first), |(lo, hi), x| (lo.min(x), hi.max(x)));
        if right > left {
            let style = &self.nodes[&p.id].style;
            let color = style.selection_fill.unwrap_or(match style.scheme {
                ColorScheme::Light => Color([155, 201, 225, 255]),
                ColorScheme::Dark => Color([39, 87, 110, 255]),
            });
            let rect = Rect::new(p.rect.x + left - f.x, p.rect.y, right - left, p.rect.height);
            out.push(PaintCommand::FillRect(rect, color));
            return style.selection_ink.map(|ink| (rect, ink));
        }
        None
    }
}

// Split only the paint of a partially selected run. The shapes, cluster
// boundaries, bidi order and advances are shared by all three slices.
pub(crate) fn draw_text(
    out: &mut Vec<PaintCommand>,
    run: Arc<silvan_schema::GlyphRun>,
    baseline: [f32; 2],
    color: Color,
    mode: TextRenderMode,
    highlight: Option<(Rect, Color)>,
) {
    let glyphs = |color| PaintCommand::DrawGlyphRun {
        run: run.clone(),
        baseline,
        color,
        mode,
    };
    let Some((r, ink)) = highlight.filter(|(_, ink)| *ink != color) else {
        out.push(glyphs(color));
        return;
    };
    let x = baseline[0];
    let end = x + run.advance[0];
    let right = r.x + r.width;
    if r.x <= x + 0.001 && right >= end - 0.001 {
        out.push(glyphs(ink));
        return;
    }
    let pad = r.height.max(1.);
    let mut part = |a: f32, b: f32, c: Color| {
        if b > a {
            out.push(PaintCommand::PushClip(Rect::new(
                a,
                r.y - pad,
                b - a,
                r.height + 2. * pad,
            )));
            out.push(glyphs(c));
            out.push(PaintCommand::PopClip);
        }
    };
    part(x - pad, r.x, color);
    part(r.x, right, ink);
    part(right, end + pad, color);
}
