//! Inline boxes have no Taffy layout of their own. Measure their outer
//! edges once per span and paint each contiguous visual slice once per line.
use super::*;
use crate::{box_style::edge_width, paragraph::InlineEdge};

#[derive(Default)]
pub(super) struct Insets {
    pub border: tf::Rect<f32>,
    padding: tf::Rect<f32>,
}
impl Insets {
    pub fn content(&self, r: Rect) -> Rect {
        let (b, p) = (self.border, self.padding);
        Rect::new(
            r.x + b.left + p.left,
            r.y + b.top + p.top,
            (r.width - b.left - p.left - b.right - p.right).max(0.),
            (r.height - b.top - p.top - b.bottom - p.bottom).max(0.),
        )
    }
}
pub(super) struct FragmentBox<'a> {
    pub parent: NodeId,
    pub space: &'a Space,
    pub source: &'a Source,
    pub fragment: &'a silvan_text::paragraph::Fragment,
    pub rect: Rect,
    pub width: f32,
}

fn border(style: &ComputedStyle, kind: P, width: P) -> f32 {
    if matches!(style.word(kind), Some("solid" | "dashed" | "dotted")) {
        edge_width(style.get(&width))
    } else {
        0.
    }
}

impl LayoutTree<'_> {
    pub(super) fn inline_edges(&self, id: NodeId, sources: &mut [Source]) {
        let Some(first) = sources.iter().position(|s| !s.text.is_empty()) else {
            return;
        };
        let last = sources.iter().rposition(|s| !s.text.is_empty()).unwrap();
        let style = &self.nodes[&id].style;
        let rtl = style.word(P::Direction) == Some("rtl");
        for (right, m, p, b, w) in [
            (
                false,
                P::MarginLeft,
                P::PaddingLeft,
                P::BorderLeftStyle,
                P::BorderLeftWidth,
            ),
            (
                true,
                P::MarginRight,
                P::PaddingRight,
                P::BorderRightStyle,
                P::BorderRightWidth,
            ),
        ] {
            let end = right != rtl;
            let margin = style.get(&m).cloned();
            let padding = style.get(&p).cloned();
            let border = border(style, b, w);
            if margin.is_some() || padding.is_some() || border > 0. {
                sources[if end { last } else { first }]
                    .edges
                    .push(InlineEdge {
                        id,
                        end,
                        margin,
                        padding,
                        border,
                    });
            }
        }
    }
    pub(super) fn inline_boxes(
        &self,
        item: FragmentBox<'_>,
        active: &mut Vec<usize>,
        out: &mut Vec<Placed>,
    ) -> Rect {
        let FragmentBox {
            parent,
            space,
            source,
            fragment,
            mut rect,
            width,
        } = item;
        let mut ancestors = Vec::new();
        let mut left = 0.;
        let mut right = 0.;
        let mut up = self.nodes[&source.id].parent;
        while let Some(id) = up {
            if id == parent {
                break;
            }
            let style = &self.nodes[&id].style;
            let mut insets = Insets::default();
            let mut outer = [0.; 2];
            for e in source.edges.iter().filter(|e| e.id == id) {
                if !(if e.end { fragment.last } else { fragment.first }) {
                    continue;
                }
                let right = e.end != fragment.rtl;
                outer[usize::from(right)] = e.advance(width);
                if right {
                    insets.border.right = e.border;
                    insets.padding.right = e.padding(width);
                } else {
                    insets.border.left = e.border;
                    insets.padding.left = e.padding(width);
                }
            }
            insets.border.top = border(style, P::BorderTopStyle, P::BorderTopWidth);
            insets.border.bottom = border(style, P::BorderBottomStyle, P::BorderBottomWidth);
            let padding = |p| {
                style
                    .get(&p)
                    .map_or(0., |v| v.resolve_length(width).max(0.))
            };
            insets.padding.top = padding(P::PaddingTop);
            insets.padding.bottom = padding(P::PaddingBottom);
            let l = left + insets.border.left + insets.padding.left;
            let r = right + insets.border.right + insets.padding.right;
            let t = insets.border.top + insets.padding.top;
            let b = insets.border.bottom + insets.padding.bottom;
            let area = Rect::new(
                rect.x - l,
                rect.y - t,
                (rect.width + l + r).max(0.),
                rect.height + t + b,
            );
            ancestors.push((id, area, insets));
            left += outer[0];
            right += outer[1];
            up = self.nodes[&id].parent;
        }
        active.truncate(ancestors.len());
        let mut offset = [0.; 2];
        for (depth, (id, mut area, insets)) in ancestors.into_iter().rev().enumerate() {
            let style = &self.nodes[&id].style;
            if style.word(P::Position) == Some("relative") {
                let inset = |side, extent| {
                    style
                        .get(&side)
                        .filter(|v| v.word() != Some("auto"))
                        .map(|v| v.resolve_length(extent))
                };
                let l = inset(P::Left, width);
                let r = inset(P::Right, width).map(|v| -v);
                offset[0] += if style.word(P::Direction) == Some("rtl") {
                    r.or(l)
                } else {
                    l.or(r)
                }
                .unwrap_or(0.);
                let h = self
                    .tree
                    .layout(self.nodes[&parent].key)
                    .unwrap()
                    .size
                    .height;
                offset[1] += inset(P::Top, h)
                    .or_else(|| inset(P::Bottom, h).map(|v| -v))
                    .unwrap_or(0.);
            }
            area.x += offset[0];
            area.y += offset[1];
            let index = if let Some(&i) = active.get(depth)
                && out[i].id == id
            {
                let prev = &mut out[i];
                prev.rect = union([prev.rect, area].into_iter()).unwrap();
                prev.region = Region::for_style(prev.rect, style);
                i
            } else {
                active.truncate(depth);
                active.push(out.len());
                out.push(Placed {
                    id,
                    rect: area,
                    region: Region::for_style(area, style),
                    space: space.clone(),
                    inline_box: true,
                    insets: None,
                    local: Affine::IDENTITY,
                    overflow: None,
                    fragment: None,
                    glyph: None,
                    marker: None,
                    subtree_end: 0,
                });
                out.len() - 1
            };
            if insets.border != tf::Rect::default() || insets.padding != tf::Rect::default() {
                let edges = out[index].insets.get_or_insert_with(Default::default);
                edges.border.top = insets.border.top;
                edges.border.bottom = insets.border.bottom;
                edges.border.left += insets.border.left;
                edges.border.right += insets.border.right;
                edges.padding.top = insets.padding.top;
                edges.padding.bottom = insets.padding.bottom;
                edges.padding.left += insets.padding.left;
                edges.padding.right += insets.padding.right;
            }
        }
        // The caller appends the text fragment next.
        for &i in active.iter() {
            out[i].subtree_end = out.len() + 1;
        }
        rect.x += offset[0];
        rect.y += offset[1];
        rect
    }
}
