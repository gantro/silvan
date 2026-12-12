use super::*;
impl LayoutTree<'_> {
    pub(super) fn paint_shadows(&self, p: &Placed, inset: bool, out: &mut Vec<PaintCommand>) {
        let node = &self.nodes[&p.id];
        let Some(value) = node.style.get(&P::BoxShadow) else {
            return;
        };
        for shadow in value
            .layers()
            .iter()
            .rev()
            .filter_map(|v| v.shadow(false))
            .filter(|s| s.inset == inset)
        {
            let color = shadow.color.unwrap_or_else(|| self.paint_color(p.id));
            if color.0[3] == 0 {
                continue;
            }
            let region = p.region;
            if !inset && shadow.spread == 0. {
                out.push(if region.corners == [[region.radius; 2]; 4] {
                    PaintCommand::BoxShadow {
                        rect: p.rect,
                        radius: region.radius,
                        offset: shadow.offset,
                        blur: shadow.blur,
                        color,
                    }
                } else {
                    PaintCommand::CornerShadow {
                        rect: p.rect,
                        radii: region.corners,
                        offset: shadow.offset,
                        blur: shadow.blur,
                        color,
                    }
                });
                continue;
            }
            let edge = if inset {
                let b = p
                    .insets
                    .as_ref()
                    .map_or_else(|| self.tree.layout(node.key).unwrap().border, |i| i.border);
                region.inset(Rect::new(
                    p.rect.x + b.left,
                    p.rect.y + b.top,
                    (p.rect.width - b.left - b.right).max(0.),
                    (p.rect.height - b.top - b.bottom).max(0.),
                ))
            } else {
                region
            };
            let d = if inset { -shadow.spread } else { shadow.spread };
            let shape = Rect::new(
                edge.rect.x - d + shadow.offset[0],
                edge.rect.y - d + shadow.offset[1],
                (edge.rect.width + 2. * d).max(0.),
                (edge.rect.height + 2. * d).max(0.),
            );
            let radii = edge.corners.map(|r| {
                r.map(|v| {
                    let grow = if d > 0. && v < d {
                        d * (1. - (1. - v / d).powi(3))
                    } else {
                        d
                    };
                    (v + grow).max(0.)
                })
            });
            out.push(PaintCommand::SpreadShadow {
                edge: edge.rect,
                edge_radii: edge.corners,
                shape,
                shape_radii: Region::with_corners(shape, radii).corners,
                blur: shadow.blur,
                inset,
                color,
            });
        }
    }
    pub(crate) fn paint_text_shadows<'r>(
        &self,
        id: NodeId,
        runs: impl Iterator<Item = (&'r Arc<silvan_schema::GlyphRun>, [f32; 2])> + Clone,
        mode: TextRenderMode,
        out: &mut Vec<PaintCommand>,
    ) {
        let Some(value) = self.nodes[&id].style.get(&P::TextShadow) else {
            return;
        };
        for s in value.layers().iter().rev().filter_map(|v| v.shadow(true)) {
            for (run, baseline) in runs.clone() {
                out.push(PaintCommand::GlyphShadow {
                    run: run.clone(),
                    baseline: [baseline[0] + s.offset[0], baseline[1] + s.offset[1]],
                    mode,
                    blur: s.blur,
                    color: s.color.unwrap_or_else(|| self.paint_color(id)),
                });
            }
        }
    }
}
