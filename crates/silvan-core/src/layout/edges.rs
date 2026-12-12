use super::*;
use silvan_schema::EdgeStyle;

fn edge(style: Option<&str>) -> EdgeStyle {
    match style {
        Some("dotted") => EdgeStyle::Dotted,
        Some("dashed") => EdgeStyle::Dashed,
        _ => EdgeStyle::Solid,
    }
}
impl LayoutTree<'_> {
    pub(super) fn paint_edges(&self, p: &Placed, out: &mut Vec<PaintCommand>) {
        let n = &self.nodes[&p.id];
        let b = p
            .insets
            .as_ref()
            .map_or_else(|| self.tree.layout(n.key).unwrap().border, |i| i.border);
        let widths = [b.top, b.right, b.bottom, b.left];
        if widths == [0.; 4] {
            return;
        }
        let colors = [
            P::BorderTopColor,
            P::BorderRightColor,
            P::BorderBottomColor,
            P::BorderLeftColor,
        ]
        .map(|prop| {
            #[cfg(any(feature = "canvas", feature = "animations"))]
            if let Some(c) = self.timeline.ink(p.id, prop.clone()) {
                return c;
            }
            n.style
                .get(&prop)
                .and_then(Value::color)
                .unwrap_or_else(|| self.paint_color(p.id))
        });
        let styles = [
            P::BorderTopStyle,
            P::BorderRightStyle,
            P::BorderBottomStyle,
            P::BorderLeftStyle,
        ]
        .map(|prop| edge(n.style.word(prop)));
        let rect = p.rect;
        if styles == [EdgeStyle::Solid; 4]
            && colors == [colors[0]; 4]
            && widths == [widths[0]; 4]
            && p.region.corners == [[p.region.radius; 2]; 4]
        {
            if p.region.radius > 0. {
                out.push(PaintCommand::RoundedBorder {
                    rect,
                    radius: p.region.radius,
                    width: b.top,
                    color: colors[0],
                });
            } else {
                for r in [
                    Rect::new(rect.x, rect.y, rect.width, b.top),
                    Rect::new(
                        rect.x,
                        rect.y + rect.height - b.bottom,
                        rect.width,
                        b.bottom,
                    ),
                    Rect::new(
                        rect.x,
                        rect.y + b.top,
                        b.left,
                        (rect.height - b.top - b.bottom).max(0.),
                    ),
                    Rect::new(
                        rect.x + rect.width - b.right,
                        rect.y + b.top,
                        b.right,
                        (rect.height - b.top - b.bottom).max(0.),
                    ),
                ] {
                    out.push(PaintCommand::FillRect(r, colors[0]));
                }
            }
        } else {
            out.push(PaintCommand::BoxEdges {
                rect,
                radii: p.region.corners,
                widths,
                colors,
                styles,
            });
        }
    }
    pub(super) fn paint_outline(&self, p: &Placed, out: &mut Vec<PaintCommand>) {
        let s = &self.nodes[&p.id].style;
        if !s.word(P::OutlineStyle).is_some_and(|v| v != "none") {
            return;
        }
        let width = crate::box_style::edge_width(s.get(&P::OutlineWidth));
        if width <= 0. {
            return;
        }
        let offset = s
            .get(&P::OutlineOffset)
            .map_or(0., |v| geometry::length(v, 0.));
        let d = width + offset.max(-0.5 * p.rect.width.min(p.rect.height));
        let r = Rect::new(
            p.rect.x - d,
            p.rect.y - d,
            p.rect.width + 2. * d,
            p.rect.height + 2. * d,
        );
        let color = s
            .get(&P::OutlineColor)
            .and_then(Value::color)
            .unwrap_or_else(|| self.paint_color(p.id));
        out.push(PaintCommand::BoxEdges {
            rect: r,
            radii: p.region.inset(r).corners,
            widths: [width; 4],
            colors: [color; 4],
            styles: [edge(s.word(P::OutlineStyle)); 4],
        });
    }
}
