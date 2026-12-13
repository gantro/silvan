use super::*;

#[derive(Clone, Copy)]
pub(crate) struct Bar {
    pub id: NodeId,
    pub axis: usize,
    pub track: Rect,
    pub thumb: Rect,
}

impl BoxNode {
    // Keep a classic vertical gutter outside the fixed tracks. Only the
    // table can scroll the columns, so the header and rows stay aligned.
    pub(super) fn apply_table_gutter(&self, style: &mut tf::Style) {
        if let Some(TableScroll::Rows { tracks }) = self.table_scroll {
            let gutter = if style.overflow.y == Overflow::Scroll {
                style.scrollbar_width
            } else {
                0.
            };
            style.min_size.width = tf::length(tracks + gutter);
        }
    }
}

impl LayoutTree<'_> {
    // A host can accumulate an absolute wheel destination only when a
    // vertical delta has one untransformed recipient. Leave chaining,
    // containment and transformed input to scroll_from.
    pub(crate) fn single_vertical_scroller(&self, id: NodeId) -> Option<NodeId> {
        let mut recipient = None;
        let mut current = Some(id);
        while let Some(id) = current {
            let node = self.nodes.get(&id)?;
            current = node.parent;
            let Some(frame) = self.first_box(id) else {
                continue;
            };
            if frame.space.world.with_translation(kurbo::Vec2::ZERO) != Affine::IDENTITY {
                return None;
            }
            let overflow = node.style.word(P::OverflowY);
            if matches!(overflow, Some("scroll" | "auto")) && node.limit[1] > 0. {
                if recipient.is_some() {
                    return None;
                }
                recipient = Some(id);
            }
            if matches!(overflow, Some("scroll" | "auto" | "hidden"))
                && matches!(
                    node.style.word(P::OverscrollBehaviorY),
                    Some("contain" | "none")
                )
            {
                break;
            }
        }
        recipient
    }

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

    fn reset_auto_bars(&mut self, keep_tables: bool) {
        for n in self.nodes.values_mut() {
            if !n.auto_bars.contains(&true) || (keep_tables && n.table_scroll.is_some()) {
                continue;
            }
            let mut s = self.tree.style(n.key).unwrap().clone();
            if n.auto_bars[0] {
                s.overflow.x = Overflow::Hidden;
            }
            if n.auto_bars[1] {
                s.overflow.y = Overflow::Hidden;
                n.apply_table_gutter(&mut s);
            }
            n.auto_bars = [false; 2];
            self.tree.set_style(n.key, s).unwrap();
        }
    }

    fn redundant_auto_bars(&self) -> bool {
        self.nodes.values().any(|n| {
            if (0..2).any(|i| n.auto_bars[i] && n.limit[i] == 0.) {
                return true;
            }
            // At an exact fit the two gutters can sustain each other. Check
            // the fixed rows and columns against the space without either.
            matches!(n.table_scroll, Some(TableScroll::Rows { .. }))
                && n.auto_bars[1]
                && n.limit[1] <= self.scrollbar_width
                && n.parent.is_some_and(|id| {
                    let table = &self.nodes[&id];
                    table.auto_bars[0] && table.limit[0] <= self.scrollbar_width
                })
        })
    }

    pub(super) fn layout_scrollbars(&mut self, mut dirty: bool) -> bool {
        let classic = self.scrollbar_width > 0. && !self.overlay_bars;
        // Swapping a virtual row window leaves its fixed tracks and total
        // extent unchanged. Reuse those gutters to avoid relayout per tick.
        if classic && dirty {
            self.reset_auto_bars(true);
        }
        let mut reuse = true;
        loop {
            if dirty {
                Counter::LayoutPasses.add(1);
                self.tree.compute(self.canvas, self.viewport);
            }
            // Keep the untransformed extent even when the transform shrinks content.
            for n in self.nodes.values_mut() {
                let l = self.tree.layout(n.key).unwrap();
                let overflow = self.tree.style(n.key).unwrap().overflow;
                n.limit = [
                    if overflow.x.is_scroll_container() {
                        l.scroll_width()
                    } else {
                        0.
                    },
                    if overflow.y.is_scroll_container() {
                        l.scroll_height()
                    } else {
                        0.
                    },
                ];
            }
            self.position_boxes();
            if self.placed.iter().any(|p| {
                p.local != Affine::IDENTITY
                    || (p.inline_box
                        && self.nodes[&p.id].style.word(P::Position) == Some("relative"))
            }) {
                self.transformed_overflow();
            }
            if !classic {
                break;
            }
            // After a resize, row edit or transform, restart at most once
            // without cached gutters. Each axis can then be added once.
            if reuse && self.redundant_auto_bars() {
                self.reset_auto_bars(false);
                reuse = false;
                dirty = true;
                continue;
            }
            reuse = false;
            let mut added = false;
            for n in self.nodes.values_mut() {
                let overflow = n.limit;
                for (axis, p) in [P::OverflowX, P::OverflowY].into_iter().enumerate() {
                    if axis == 1
                        && matches!(
                            n.style.word(P::ScrollbarGutter),
                            Some("stable" | "stable-both-edges")
                        )
                    {
                        continue;
                    }
                    if !n.auto_bars[axis] && n.style.word(p) == Some("auto") && overflow[axis] > 0.
                    {
                        let mut s = self.tree.style(n.key).unwrap().clone();
                        if axis == 0 {
                            s.overflow.x = Overflow::Scroll;
                        } else {
                            s.overflow.y = Overflow::Scroll;
                            n.apply_table_gutter(&mut s);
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
            dirty = true;
        }
        let mut clamped = false;
        for n in self.nodes.values_mut() {
            for (offset, limit) in n.offset.iter_mut().zip(n.limit) {
                if *offset > limit {
                    *offset = limit;
                    clamped = true;
                }
            }
        }
        if clamped {
            self.position_boxes();
        }
        self.order = stacking::Order::new(self, &self.placed);
        dirty
    }

    // Project border boxes in the scrollport's coordinate system, before the
    // viewport clip. A clipped descendant contributes its own border box but
    // keeps its contents local. Fixed descendants skip up to their actual host.
    fn transformed_overflow(&mut self) {
        #[derive(Clone, Copy, Default)]
        struct Scope {
            end: usize,
            ports: [Option<usize>; 2],
            fixed_host: Option<usize>,
        }
        let mut path: Vec<Scope> = Vec::new();
        for (i, p) in self.placed.iter().enumerate() {
            while path.last().is_some_and(|s| s.end <= i) {
                path.pop();
            }
            let mut scope = path.last().copied().unwrap_or_default();
            let style = &self.nodes[&p.id].style;
            if style.word(P::Position) == Some("fixed") {
                scope = scope.fixed_host.map(|n| path[n]).unwrap_or_default();
            }
            if matches!(style.get(&P::Transform), Some(Value::List(_))) {
                scope.fixed_host = Some(path.len());
            }
            let relative_inline = p.inline_box && style.word(P::Position) == Some("relative");
            for (axis, port) in scope.ports.iter_mut().enumerate() {
                if let Some(j) = *port {
                    let container = &self.placed[j];
                    if container.space.world != p.space.world || relative_inline {
                        let bounds = geometry::mapped(
                            p.rect,
                            container.space.world.inverse() * p.space.world,
                        );
                        let edge = container.overflow.unwrap().rect;
                        let n = self.nodes.get_mut(&container.id).unwrap();
                        let extra = if axis == 0 {
                            bounds.x + bounds.width - edge.x - edge.width
                        } else {
                            bounds.y + bounds.height - edge.y - edge.height
                        };
                        let extent = extra + n.offset[axis];
                        if extent.is_finite() {
                            n.limit[axis] = n.limit[axis].max(extent);
                        }
                    }
                }
                if p.overflow.is_some() {
                    let overflow = self.tree.style(self.nodes[&p.id].key).unwrap().overflow;
                    let value = if axis == 0 { overflow.x } else { overflow.y };
                    if value != Overflow::Visible {
                        *port = value.is_scroll_container().then_some(i);
                    }
                }
            }
            scope.end = p.subtree_end;
            if scope.end > i + 1 {
                path.push(scope);
            }
        }
    }

    pub(super) fn painted_border(&self, id: NodeId) -> tf::Rect<f32> {
        let n = &self.nodes[&id];
        let mut b = self.tree.layout(n.key).unwrap().border;
        if n.mirror_gutter > 0. {
            let side = if n.style.word(P::Direction) == Some("rtl") {
                &mut b.right
            } else {
                &mut b.left
            };
            *side = (*side - n.mirror_gutter).max(0.);
        }
        b
    }
    fn bar(&self, p: &Placed, axis: usize) -> Option<Bar> {
        let visible = self.visible_bars(p.id);
        if !visible[axis] || self.scrollbar_width <= 0. {
            return None;
        }
        let node = &self.nodes[&p.id];
        let border = self.painted_border(p.id);
        let inner = Rect::new(
            p.rect.x + border.left,
            p.rect.y + border.top,
            p.rect.width - border.left - border.right,
            p.rect.height - border.top - border.bottom,
        );
        let w = self.scrollbar_width.min(inner.width).min(inner.height);
        let rtl = node.style.word(P::Direction) == Some("rtl");
        let reserved = self.tree.layout(node.key).ok()?.scrollbar_size.width.min(w);
        let corner = if visible[1 - axis] { w } else { 0. };
        let track = if axis == 0 {
            let start = node.mirror_gutter;
            let end = corner.max(reserved);
            Rect::new(
                inner.x + if rtl { end } else { start },
                inner.y + inner.height - w,
                (inner.width - start - end).max(0.),
                w,
            )
        } else {
            Rect::new(
                if rtl {
                    inner.x
                } else {
                    inner.x + inner.width - w
                },
                inner.y,
                w,
                inner.height - corner,
            )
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

    // Resolve both ordinary boxes and scrollbar overlays in a single walk.
    pub(crate) fn hit_target(&self, point: [f32; 2]) -> Option<(NodeId, Option<Bar>)> {
        for step in self.order.steps.iter().rev() {
            match *step {
                stacking::Step::AfterChildren(i) if self.scrollbar_width > 0. => {
                    let p = &self.placed[i];
                    if p.space.hit(p.region, point) && self.pointer_eligible(p.id) {
                        for axis in 0..2 {
                            if let Some(b) = self.bar(p, axis)
                                && p.space.hit(Region::new(b.track, 0.), point)
                            {
                                return Some((p.id, Some(b)));
                            }
                        }
                    }
                }
                stacking::Step::Paint(i)
                    if self.placed[i].space.hit(self.placed[i].region, point)
                        && self.pointer_eligible(self.placed[i].id) =>
                {
                    return Some((self.placed[i].id, None));
                }
                _ => {}
            }
        }
        None
    }
    pub(crate) fn drag_scrollbar(&mut self, id: NodeId, axis: usize, point: [f32; 2], grab: f32) {
        let Some(p) = self.first_box(id) else {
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
