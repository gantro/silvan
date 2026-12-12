use super::*;
use silvan_schema::{EdgeStyle, GlyphRun};

impl LayoutTree<'_> {
    pub(crate) fn paint_decoration(
        &self,
        id: NodeId,
        run: &GlyphRun,
        baseline: [f32; 2],
        out: &mut Vec<PaintCommand>,
    ) {
        if !self.nodes[&id].style.decorated {
            return;
        }
        for ancestor in std::iter::successors(Some(id), |id| {
            let node = &self.nodes[id];
            node.parent.filter(|_| node.style.receives_decoration())
        }) {
            let s = &self.nodes[&ancestor].style;
            if !s.decorated {
                break;
            }
            let Some(Value::List(lines)) = s.get(&P::TextDecorationLine) else {
                continue;
            };
            let size = s.font_size();
            let auto = (size / 16.).max(1.);
            let t = match s.get(&P::TextDecorationThickness) {
                Some(v) if v.word() == Some("from-font") => self
                    .fonts
                    .borrow()
                    .underline_thickness(run.face, size)
                    .unwrap_or(auto),
                Some(v) if v.word().is_none() => geometry::length(v, size),
                _ => auto,
            };
            if t <= 0. {
                continue;
            }
            let c = s
                .get(&P::TextDecorationColor)
                .and_then(Value::color)
                .unwrap_or_else(|| self.paint_color(ancestor));
            for line in lines {
                let y = if line.word() == Some("underline") {
                    baseline[1] + size * 0.08
                } else {
                    baseline[1] - run.ascent * 0.35
                };
                let r = Rect::new(baseline[0], y, run.advance[0], t);
                match s.word(P::TextDecorationStyle) {
                    Some("double") => {
                        out.push(PaintCommand::FillRect(r, c));
                        out.push(PaintCommand::FillRect(
                            Rect::new(r.x, r.y + t * 2., r.width, t),
                            c,
                        ));
                    }
                    Some(style @ ("dotted" | "dashed" | "wavy")) => {
                        let edge = match style {
                            "wavy" => EdgeStyle::Wavy,
                            "dashed" => EdgeStyle::Dashed,
                            _ => EdgeStyle::Dotted,
                        };
                        let rect = if style == "wavy" {
                            Rect::new(r.x, r.y - t, r.width, t * 3.)
                        } else {
                            r
                        };
                        out.push(PaintCommand::BoxEdges {
                            rect,
                            radii: [[0.; 2]; 4],
                            widths: [t, 0., 0., 0.],
                            colors: [c; 4],
                            styles: [edge; 4],
                        });
                    }
                    _ => out.push(PaintCommand::FillRect(r, c)),
                }
            }
        }
    }
}
