use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Bar {
    pub id: NodeId,
    pub axis: usize,
    pub track: Rect,
    pub thumb: Rect,
}

impl LayoutTree<'_> {
    /// Set per-window scrollbar metrics in logical pixels. Zero suppresses the
    /// visual affordance (the headless default). Refresh after changing metrics.
    pub fn set_scrollbar_metrics(&mut self, width: f32, overlay: bool) -> bool {
        let width = if width.is_finite() { width.max(0.) } else { 0. };
        let changed = self.scrollbar_width != width || self.overlay_bars != overlay;
        self.scrollbar_width = width;
        self.overlay_bars = overlay;
        changed
    }
    pub(super) fn visible_bars(&self, id: NodeId) -> [bool; 2] {
        let n = &self.nodes[&id];
        [P::OverflowX, P::OverflowY].map(|p| {
            let axis = usize::from(p == P::OverflowY);
            match n.style.word(p) {
                Some("scroll") => true,
                Some("auto") => n.limit[axis] > 0. || (!self.overlay_bars && n.auto_bars[axis]),
                _ => false,
            }
        })
    }

    // Start dirty layouts without conditional gutters. Adding a gutter can
    // cause overflow on the other axis. Each axis can be added once per solve.
    pub(super) fn layout_scrollbars(&mut self, viewport: [f32; 2]) {
        if self.scrollbar_width > 0. && !self.overlay_bars {
            for n in self.nodes.values_mut() {
                if !n.auto_bars.contains(&true) {
                    continue;
                }
                let mut s = self.tree.style(n.key).unwrap().clone();
                for (axis, p) in [P::OverflowX, P::OverflowY].into_iter().enumerate() {
                    if n.style.word(p) == Some("auto") {
                        if axis == 0 {
                            s.overflow.x = Overflow::Hidden;
                        } else {
                            s.overflow.y = Overflow::Hidden;
                        }
                    }
                }
                n.auto_bars = [false; 2];
                self.tree.set_style(n.key, s).unwrap();
            }
        }
        loop {
            Counter::LayoutPasses.add(1);
            self.tree.compute(self.canvas, viewport);
            if self.scrollbar_width == 0. || self.overlay_bars {
                break;
            }
            let mut added = false;
            for n in self.nodes.values_mut() {
                let l = self.tree.layout(n.key).unwrap();
                let overflow = [l.scroll_width(), l.scroll_height()];
                for (axis, p) in [P::OverflowX, P::OverflowY].into_iter().enumerate() {
                    if !n.auto_bars[axis] && n.style.word(p) == Some("auto") && overflow[axis] > 0.
                    {
                        let mut s = self.tree.style(n.key).unwrap().clone();
                        if axis == 0 {
                            s.overflow.x = Overflow::Scroll;
                        } else {
                            s.overflow.y = Overflow::Scroll;
                        }
                        self.tree.set_style(n.key, s).unwrap();
                        added = true;
                        n.auto_bars[axis] = true;
                    }
                }
            }
            if !added {
                break;
            }
        }
    }

    fn bar(&self, p: &Placed, axis: usize) -> Option<Bar> {
        let visible = self.visible_bars(p.id);
        if !visible[axis] || self.scrollbar_width <= 0. {
            return None;
        }
        let node = &self.nodes[&p.id];
        let border = self.tree.layout(node.key).ok()?.border;
        let inner = Rect::new(
            p.rect.x + border.left,
            p.rect.y + border.top,
            p.rect.width - border.left - border.right,
            p.rect.height - border.top - border.bottom,
        );
        let w = self.scrollbar_width.min(inner.width).min(inner.height);
        let corner = if visible[1 - axis] { w } else { 0. };
        let track = if axis == 0 {
            Rect::new(inner.x, inner.y + inner.height - w, inner.width - corner, w)
        } else {
            Rect::new(inner.x + inner.width - w, inner.y, w, inner.height - corner)
        };
        if track.is_empty() {
            return None;
        }
        let extent = if axis == 0 { track.width } else { track.height };
        let limit = node.limit[axis];
        let size = (extent * extent / (extent + limit)).max(w).min(extent);
        let offset = if limit > 0. {
            (extent - size) * node.offset[axis] / limit
        } else {
            0.
        };
        let thumb = if axis == 0 {
            Rect::new(track.x + offset, track.y, size, w)
        } else {
            Rect::new(track.x, track.y + offset, w, size)
        };
        Some(Bar {
            id: p.id,
            axis,
            track,
            thumb,
        })
    }

    pub(super) fn paint_scrollbars(&self, p: &Placed, out: &mut Vec<PaintCommand>) {
        let start = out.len();
        for axis in 0..2 {
            if let Some(b) = self.bar(p, axis) {
                out.push(PaintCommand::FillRect(b.track, Color([190, 190, 190, 220])));
                out.push(PaintCommand::FillRect(b.thumb, Color([105, 105, 105, 255])));
            }
        }
        if p.region.radius > 0. {
            wrap_group(start, CanvasGroup::Clip(p.region.clip()), out);
        }
    }

    pub(crate) fn scrollbar_at(&self, point: [f32; 2]) -> Option<Bar> {
        if self.scrollbar_width == 0. {
            return None;
        }
        for step in self.order.steps.iter().rev() {
            match *step {
                stacking::Step::AfterChildren(i) => {
                    let p = &self.placed[i];
                    if self.pointer_eligible(p.id) && p.space.hit(p.region, point) {
                        for axis in 0..2 {
                            if let Some(b) = self.bar(p, axis)
                                && p.space.hit(Region::new(b.track, 0.), point)
                            {
                                return Some(b);
                            }
                        }
                    }
                }
                stacking::Step::Paint(i)
                    if self.pointer_eligible(self.placed[i].id)
                        && self.placed[i].space.hit(self.placed[i].region, point) =>
                {
                    break;
                }
                _ => {}
            }
        }
        None
    }
    pub(crate) fn drag_scrollbar(&mut self, id: NodeId, axis: usize, point: [f32; 2], grab: f32) {
        let Some(p) = self.placed.iter().find(|p| p.id == id) else {
            return;
        };
        let Some(b) = self.bar(p, axis) else { return };
        let Some(local) = p.space.local(point) else {
            return;
        };
        let (origin, extent, size) = if axis == 0 {
            (b.track.x, b.track.width, b.thumb.width)
        } else {
            (b.track.y, b.track.height, b.thumb.height)
        };
        if extent <= size {
            return;
        }
        let mut offset = self.nodes[&id].offset;
        offset[axis] = self.nodes[&id].limit[axis]
            * ([local.x as f32, local.y as f32][axis] - origin - grab)
            / (extent - size);
        self.scroll_to(id, offset);
    }
}
