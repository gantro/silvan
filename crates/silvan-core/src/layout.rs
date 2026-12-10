use crate::{
    Cascade, ComputedStyle, Document, Interaction,
    box_style::box_style,
    cascade::StyleEnv,
    paragraph::{Paragraph, Source, text_style},
};
use silvan_schema::{
    Color, DisplayList, Image, NodeId, PaintCommand, Rect, TextRenderMode,
    css::{Declaration, Property as P, Value, inline_style},
};
use silvan_text::FontRegistry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use taffy::{prelude as tf, style::Overflow};

struct BoxNode {
    key: tf::NodeId,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    items: Vec<Item>,
    flows: Vec<tf::NodeId>,
    style: ComputedStyle,
    inline: Option<(String, Vec<Declaration>)>,
    offset: [f32; 2],
    limit: [f32; 2],
}
#[derive(Debug, Copy, Clone, PartialEq)]
enum Item {
    Box(NodeId),
    Flow(tf::NodeId),
}

struct Placed {
    glyph: Option<(Arc<silvan_schema::GlyphRun>, [f32; 2])>,
    subtree_end: usize,
    id: NodeId,
    rect: Rect,
    clip: Rect,
}
enum Leaf {
    Text(Paragraph),
    Image(Arc<Image>),
    #[cfg(feature = "canvas")]
    Canvas([f32; 2]),
}
impl Leaf {
    fn measure(
        &self,
        known: tf::Size<Option<f32>>,
        available: tf::Size<tf::AvailableSpace>,
    ) -> tf::Size<f32> {
        let [w, h] = match self {
            Self::Text(p) => return p.measure(known, available),
            Self::Image(image) => image.size().map(|n| n as f32),
            #[cfg(feature = "canvas")]
            Self::Canvas(size) => *size,
        };
        tf::Size {
            width: known
                .width
                .unwrap_or_else(|| known.height.map_or(w, |height| height * w / h)),
            height: known
                .height
                .unwrap_or_else(|| known.width.map_or(h, |width| width * h / w)),
        }
    }
}
/// A retained projection of a DOM subtree into Taffy boxes and logical-pixel paint geometry.
pub struct LayoutTree<'a> {
    cascade: Cascade<'a>,
    fonts: FontRegistry,
    tree: tf::TaffyTree<Leaf>,
    canvas: tf::NodeId,
    images: HashMap<String, Arc<Image>>,
    #[cfg(feature = "canvas")]
    drawings: HashMap<NodeId, Arc<[PaintCommand]>>,
    nodes: HashMap<NodeId, BoxNode>,
    root: Option<NodeId>,
    viewport: [f32; 2],
    placed: Vec<Placed>,
    pub(crate) modal: Option<NodeId>,
    #[cfg(any(feature = "animations", feature = "canvas"))]
    timeline: crate::transition::OpacityTimeline,
}
impl<'a> LayoutTree<'a> {
    pub fn new(cascade: Cascade<'a>, font: impl Into<FontRegistry>) -> Self {
        let mut tree = tf::TaffyTree::new();
        tree.disable_rounding();
        let canvas = tree.new_leaf(tf::Style::default()).unwrap();
        Self {
            cascade,
            fonts: font.into(),
            tree,
            canvas,
            images: HashMap::new(),
            #[cfg(feature = "canvas")]
            drawings: HashMap::new(),
            nodes: HashMap::new(),
            viewport: [0.; 2],
            root: None,
            placed: vec![],
            modal: None,
            #[cfg(any(feature = "animations", feature = "canvas"))]
            timeline: Default::default(),
        }
    }
    pub fn style(&self, id: NodeId) -> Option<&ComputedStyle> {
        Some(&self.nodes.get(&id)?.style)
    }
    pub fn bounds(&self, id: NodeId) -> Option<Rect> {
        union(self.placed.iter().filter(|p| p.id == id).map(|p| p.rect))
    }
    pub fn visible_bounds(&self, id: NodeId) -> Option<Rect> {
        union(
            self.placed
                .iter()
                .filter(|p| p.id == id)
                .map(|p| p.rect.intersect(p.clip)),
        )
    }
    pub(crate) fn fonts(&mut self) -> &mut FontRegistry {
        &mut self.fonts
    }
    pub(crate) fn reveal(&mut self, id: NodeId) {
        let mut parent = self.nodes.get(&id).and_then(|n| n.parent);
        while let Some(p) = parent {
            if let (Some(rect), Some(area)) = (self.bounds(id), self.bounds(p)) {
                let delta = |x: f32, w: f32, a: f32, b: f32| {
                    if x < a {
                        x - a
                    } else {
                        (x + w - a - b).max(0.)
                    }
                };
                if self.consume(
                    p,
                    &mut [
                        delta(rect.x, rect.width, area.x, area.width),
                        delta(rect.y, rect.height, area.y, area.height),
                    ],
                ) {
                    self.place();
                }
            }
            if self.modal == Some(p) {
                break;
            }
            parent = self.nodes[&p].parent;
        }
    }
    pub fn scroll_offset(&self, id: NodeId) -> Option<[f32; 2]> {
        Some(self.nodes.get(&id)?.offset)
    }
    pub fn scroll_limit(&self, id: NodeId) -> Option<[f32; 2]> {
        Some(self.nodes.get(&id)?.limit)
    }

    /// Bind an img source to an in-memory image. The next update measures its intrinsic dimensions.
    pub fn set_image(&mut self, src: &str, image: Option<Arc<Image>>) {
        if let Some(image) = image {
            self.images.insert(src.into(), image);
        } else {
            self.images.remove(src);
        }
    }

    /// Attach retained local drawing commands to a mounted canvas element.
    #[cfg(feature = "canvas")]
    pub fn set_canvas(
        &mut self,
        doc: &Document,
        id: NodeId,
        drawing: Arc<[PaintCommand]>,
    ) -> Result<(), &'static str> {
        if doc.node(id).and_then(crate::Node::tag) != Some("canvas") {
            return Err("drawing target must be a mounted canvas");
        }
        self.drawings.insert(id, drawing);
        Ok(())
    }
    /// Refresh styles and intrinsic measurements. Returns true when box layout ran.
    pub fn update(
        &mut self,
        doc: &Document,
        root: NodeId,
        viewport: [f32; 2],
        interaction: Interaction,
    ) -> Result<bool, String> {
        #[cfg(any(feature = "animations", feature = "canvas"))]
        self.timeline.advance(self.timeline.epoch.elapsed());
        self.update_geometry(doc, root, viewport, interaction)
    }
    /// Resolve style changes on an explicit monotonic clock for offscreen rendering.
    #[cfg(any(feature = "animations", feature = "canvas"))]
    pub fn update_at(
        &mut self,
        doc: &Document,
        root: NodeId,
        viewport: [f32; 2],
        interaction: Interaction,
        now: std::time::Duration,
    ) -> Result<bool, String> {
        self.timeline.advance(now);
        self.update_geometry(doc, root, viewport, interaction)
    }
    #[cfg(any(feature = "animations", feature = "canvas"))]
    pub fn advance_animations_at(&mut self, now: std::time::Duration) -> bool {
        self.timeline.advance(now)
    }
    /// True requests another paint, including the final frame of a transition.
    pub fn advance_animations(&mut self) -> bool {
        #[cfg(any(feature = "animations", feature = "canvas"))]
        {
            self.timeline.advance(self.timeline.epoch.elapsed())
        }
        #[cfg(not(any(feature = "animations", feature = "canvas")))]
        {
            false
        }
    }
    fn update_geometry(
        &mut self,
        doc: &Document,
        root: NodeId,
        viewport: [f32; 2],
        interaction: Interaction,
    ) -> Result<bool, String> {
        if !viewport.iter().all(|n| n.is_finite() && *n >= 0.) {
            return Err("invalid logical viewport".into());
        }
        if doc.node(root).is_none() {
            return Err("layout root is not mounted".into());
        }
        let env = StyleEnv {
            viewport,
            rem: 16.,
            interaction,
        };
        let mut live = HashSet::new();
        self.sync(doc, root, None, &ComputedStyle::default(), env, &mut live)?;
        #[cfg(feature = "canvas")]
        self.drawings.retain(|id, _| live.contains(id));
        let stale: Vec<_> = self
            .nodes
            .keys()
            .filter(|id| !live.contains(id))
            .copied()
            .collect();
        for id in stale {
            #[cfg(any(feature = "animations", feature = "canvas"))]
            self.timeline.forget(id);
            let old = self.nodes.remove(&id).unwrap();
            for flow in old.flows {
                self.tree.remove(flow).unwrap();
            }
            self.tree.remove(old.key).unwrap();
        }
        self.project(doc, root)?;
        let key = self.nodes[&root].key;
        if self.root != Some(root) {
            self.tree.set_children(self.canvas, &[key]).unwrap();
            self.root = Some(root);
        }
        if self.viewport != viewport
            || self.tree.style(self.canvas).unwrap().display != tf::Display::Block
        {
            self.viewport = viewport;
            self.tree
                .set_style(
                    self.canvas,
                    tf::Style {
                        display: tf::Display::Block,
                        size: tf::Size {
                            width: tf::length(viewport[0]),
                            height: tf::length(viewport[1]),
                        },
                        ..Default::default()
                    },
                )
                .unwrap();
        }
        let dirty = self.tree.dirty(self.canvas).unwrap();
        if dirty {
            self.tree
                .compute_layout_with_measure(
                    self.canvas,
                    tf::Size {
                        width: tf::AvailableSpace::Definite(viewport[0]),
                        height: tf::AvailableSpace::Definite(viewport[1]),
                    },
                    |input, _, paragraph, style| {
                        let mut output = taffy::compute_leaf_layout(
                            input,
                            style,
                            |_, _| 0.,
                            |known, avail| {
                                paragraph
                                    .as_ref()
                                    .map_or(tf::Size::ZERO, |p| p.measure(known, avail))
                            },
                        );
                        if let Some(Leaf::Text(p)) = paragraph {
                            (output.baselines.first, output.baselines.last) =
                                p.baselines(output.size.width);
                        }
                        output
                    },
                )
                .map_err(|e| e.to_string())?;
        }
        for node in self.nodes.values_mut() {
            let l = self.tree.layout(node.key).unwrap();
            let overflow = self.tree.style(node.key).unwrap().overflow;
            node.limit = [
                if overflow.x == Overflow::Scroll {
                    l.scroll_width()
                } else {
                    0.
                },
                if overflow.y == Overflow::Scroll {
                    l.scroll_height()
                } else {
                    0.
                },
            ];
            for (o, limit) in node.offset.iter_mut().zip(node.limit) {
                *o = o.clamp(0., limit);
            }
        }
        self.place();
        Ok(dirty)
    }

    fn sync(
        &mut self,
        doc: &Document,
        id: NodeId,
        parent: Option<NodeId>,
        inherited: &ComputedStyle,
        mut env: StyleEnv,
        live: &mut HashSet<NodeId>,
    ) -> Result<(), String> {
        let dom = doc.node(id).unwrap();
        live.insert(id);
        #[cfg(any(feature = "animations", feature = "canvas"))]
        let mounted = self.nodes.contains_key(&id);
        let node = self.nodes.entry(id).or_insert_with(|| BoxNode {
            key: self.tree.new_leaf(tf::Style::default()).unwrap(),
            children: vec![],
            items: vec![],
            flows: vec![],
            style: ComputedStyle::default(),
            parent,
            inline: None,
            offset: [0.; 2],
            limit: [0.; 2],
        });
        let inline = if let Some(compiled) = dom.inline_style {
            compiled
        } else {
            let source = dom.attribute("style");
            if node.inline.as_ref().map(|(s, _)| s.as_str()) != source {
                node.inline = source
                    .map(|s| inline_style(s).map(|d| (s.to_owned(), d)))
                    .transpose()?;
            }
            node.inline.as_ref().map_or(&[][..], |(_, d)| d.as_slice())
        };
        let style = self.cascade.compute(doc, id, inherited, env, inline);
        #[cfg(any(feature = "animations", feature = "canvas"))]
        if mounted {
            self.timeline.resolve(id, node.style.opacity(), &style);
        }
        if parent.is_none() {
            env.rem = style.font_size();
        }
        let mut geometry = box_style(&style);
        if dom.attribute("hidden").is_some()
            || dom.tag() == Some("option")
            || (dom.tag() == Some("dialog") && dom.attribute("open").is_none())
            || (dom.tag() == Some("input") && dom.attribute("type") == Some("hidden"))
        {
            geometry.display = tf::Display::None;
        }
        let key = node.key;
        if dom.tag() == Some("img") {
            geometry.item_is_replaced = true;
            if let Some(image) = dom.attribute("src").and_then(|s| self.images.get(s)) {
                let [w, h] = image.size();
                geometry.aspect_ratio = Some(w as f32 / h as f32);
                if !matches!(self.tree.get_node_context(key),Some(Leaf::Image(prev)) if Arc::ptr_eq(prev,image))
                {
                    self.tree
                        .set_node_context(key, Some(Leaf::Image(image.clone())))
                        .unwrap();
                }
            } else if self.tree.get_node_context(key).is_some() {
                self.tree.set_node_context(key, None).unwrap();
            }
        }
        #[cfg(feature = "canvas")]
        if dom.tag() == Some("canvas") {
            let dim = |name: &str, default: f32| {
                dom.attribute(name)
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|v| v.is_finite() && *v > 0.)
                    .unwrap_or(default)
            };
            let size = [dim("width", 300.), dim("height", 150.)];
            geometry.item_is_replaced = true;
            geometry.aspect_ratio = Some(size[0] / size[1]);
            if !matches!(self.tree.get_node_context(key),Some(Leaf::Canvas(old)) if *old==size) {
                self.tree
                    .set_node_context(key, Some(Leaf::Canvas(size)))
                    .unwrap();
            }
        }
        if self.tree.style(key).unwrap() != &geometry {
            self.tree.set_style(key, geometry).unwrap();
        }
        node.parent = parent;
        let mut children = vec![];
        if dom.tag() != Some("textarea")
            && !(cfg!(feature = "canvas") && dom.tag() == Some("canvas"))
        {
            flatten(doc, dom.children(), &mut children);
        }
        for child in &children {
            self.sync(doc, *child, Some(id), &style, env, live)?;
        }
        self.nodes.get_mut(&id).unwrap().style = style;
        self.nodes.get_mut(&id).unwrap().children = children;
        Ok(())
    }

    fn inline(&self, doc: &Document, id: NodeId) -> bool {
        let dom = doc.node(id).unwrap();
        if dom.text().is_some() {
            return true;
        }
        let node = &self.nodes[&id];
        let s = &node.style;
        let inline = match s.word(P::Display) {
            Some("inline") => true,
            None => {
                matches!(
                    dom.tag(),
                    Some("span" | "b" | "strong" | "em" | "i" | "a" | "small" | "label")
                ) && s.get(&P::Width).is_none()
                    && s.get(&P::Height).is_none()
            }
            _ => false,
        };
        inline
            && dom.attribute("hidden").is_none()
            && s.word(P::Position) != Some("absolute")
            && !matches!(
                dom.tag(),
                Some("img" | "canvas" | "input" | "textarea" | "button" | "select")
            )
            && node.children.iter().all(|&child| self.inline(doc, child))
    }
    fn collect_text(&self, doc: &Document, id: NodeId, out: &mut Vec<Source>) {
        if let Some(text) = doc.node(id).unwrap().text() {
            out.push(Source {
                id,
                text: text.into(),
                style: text_style(&self.nodes[&id].style),
            });
        } else {
            for &child in &self.nodes[&id].children {
                self.collect_text(doc, child, out);
            }
        }
    }
    fn project(&mut self, doc: &Document, id: NodeId) -> Result<(), String> {
        let children = self.nodes[&id].children.clone();
        let block = !matches!(
            self.nodes[&id].style.word(P::Display),
            Some("flex" | "grid")
        );
        let mut items = vec![];
        let mut flow_index = 0;
        let mut i = 0;
        while i < children.len() {
            let child = children[i];
            if !self.inline(doc, child) || (!block && doc.node(child).unwrap().text().is_none()) {
                self.project(doc, child)?;
                items.push(Item::Box(child));
                i += 1;
                continue;
            }
            let mut sources = vec![];
            loop {
                self.collect_text(doc, children[i], &mut sources);
                i += 1;
                if !block || i == children.len() || !self.inline(doc, children[i]) {
                    break;
                }
            }
            let node = self.nodes.get_mut(&id).unwrap();
            let key = if let Some(&key) = node.flows.get(flow_index) {
                key
            } else {
                let key = self.tree.new_leaf(tf::Style::default()).unwrap();
                node.flows.push(key);
                key
            };
            let nowrap = node.style.word(P::WhiteSpace) == Some("nowrap");
            let ellipsis = nowrap
                && node.style.word(P::TextOverflow) == Some("ellipsis")
                && matches!(
                    node.style.word(P::OverflowX),
                    Some("hidden" | "auto" | "scroll")
                );
            if !matches!(self.tree.get_node_context(key),Some(Leaf::Text(p)) if p.sources==sources && p.nowrap==nowrap && p.ellipsis==ellipsis)
            {
                let paragraph = Paragraph::shape(&mut self.fonts, sources, nowrap, ellipsis)?;
                self.tree
                    .set_node_context(key, Some(Leaf::Text(paragraph)))
                    .unwrap();
            }
            flow_index += 1;
            items.push(Item::Flow(key));
        }
        if self.nodes[&id].items != items {
            let keys: Vec<_> = items
                .iter()
                .map(|item| match item {
                    Item::Box(id) => self.nodes[id].key,
                    Item::Flow(key) => *key,
                })
                .collect();
            let node = self.nodes.get_mut(&id).unwrap();
            self.tree.set_children(node.key, &keys).unwrap();
            node.items = items;
        }
        for old in self.nodes.get_mut(&id).unwrap().flows.drain(flow_index..) {
            self.tree.remove(old).unwrap();
        }
        Ok(())
    }

    fn place(&mut self) {
        let mut placed = std::mem::take(&mut self.placed);
        placed.clear();
        if let Some(root) = self.root
            && Some(root) != self.modal
        {
            self.place_node(
                root,
                [0.; 2],
                [0.; 2],
                Rect::new(0., 0., self.viewport[0], self.viewport[1]),
                &mut placed,
            );
        }
        if let Some(id) = self.modal
            && self.nodes.contains_key(&id)
            && std::iter::successors(Some(id), |&n| self.nodes[&n].parent)
                .all(|n| self.tree.style(self.nodes[&n].key).unwrap().display != tf::Display::None)
        {
            self.place_node(
                id,
                [0.; 2],
                [0.; 2],
                Rect::new(0., 0., self.viewport[0], self.viewport[1]),
                &mut placed,
            );
        }
        self.placed = placed;
    }
    fn place_node(
        &self,
        id: NodeId,
        origin: [f32; 2],
        containing: [f32; 2],
        clip: Rect,
        out: &mut Vec<Placed>,
    ) {
        let node = &self.nodes[&id];
        let style = self.tree.style(node.key).unwrap();
        if style.display == tf::Display::None {
            return;
        }
        let l = self.tree.layout(node.key).unwrap();
        let base = if style.position == tf::Position::Absolute {
            containing
        } else {
            origin
        };
        let rect = Rect::new(
            base[0] + l.location.x,
            base[1] + l.location.y,
            l.size.width,
            l.size.height,
        );
        let index = out.len();
        out.push(Placed {
            glyph: None,
            id,
            rect,
            clip,
            subtree_end: 0,
        });
        let mut inside = clip;
        if style.overflow.x != Overflow::Visible {
            inside = inside.intersect(Rect::new(
                rect.x + l.border.left,
                clip.y,
                (rect.width - l.border.left - l.border.right).max(0.),
                clip.height,
            ));
        }
        if style.overflow.y != Overflow::Visible {
            inside = inside.intersect(Rect::new(
                clip.x,
                rect.y + l.border.top,
                clip.width,
                (rect.height - l.border.top - l.border.bottom).max(0.),
            ));
        }
        let next = [rect.x - node.offset[0], rect.y - node.offset[1]];
        let containing = if style.position != tf::Position::Static {
            next
        } else {
            [
                containing[0] - node.offset[0],
                containing[1] - node.offset[1],
            ]
        };
        let mut items = node.items.clone();
        items.sort_by_key(|item| match item {
            Item::Box(c) => self.nodes[c]
                .style
                .get(&P::ZIndex)
                .and_then(Value::number)
                .unwrap_or(0.) as i32,
            Item::Flow(_) => 0,
        });
        for item in items {
            match item {
                Item::Box(c) if self.modal != Some(c) => {
                    self.place_node(c, next, containing, inside, out)
                }
                Item::Box(_) => {}
                Item::Flow(key) => self.place_paragraph(id, key, next, inside, out),
            }
        }
        out[index].subtree_end = out.len();
    }

    fn place_paragraph(
        &self,
        parent: NodeId,
        key: tf::NodeId,
        origin: [f32; 2],
        clip: Rect,
        out: &mut Vec<Placed>,
    ) {
        let Some(Leaf::Text(p)) = self.tree.get_node_context(key) else {
            return;
        };
        let layout = self.tree.layout(key).unwrap();
        let width = layout.size.width;
        let mut y = origin[1] + layout.location.y;
        let align = self.nodes[&parent].style.word(P::TextAlign);
        for line in p.lines(width).iter() {
            let dx = crate::paragraph::aligned_offset(align, line.rtl, width - line.width);
            for f in &line.fragments {
                let id = p.sources[f.span].id;
                let x = origin[0] + layout.location.x + dx + f.x;
                let rect = Rect::new(x, y, f.run.advance[0], line.height);
                let mut ancestors = vec![];
                let mut up = self.nodes[&id].parent;
                while let Some(a) = up {
                    if a == parent {
                        break;
                    }
                    ancestors.push(a);
                    up = self.nodes[&a].parent;
                }
                let end = out.len() + ancestors.len() + 1;
                for a in ancestors.into_iter().rev() {
                    out.push(Placed {
                        id: a,
                        rect,
                        clip,
                        glyph: None,
                        subtree_end: end,
                    });
                }
                out.push(Placed {
                    id,
                    rect,
                    clip,
                    glyph: (!f.blank).then_some((f.run.clone(), [x, y + f.baseline])),
                    subtree_end: end,
                });
            }
            y += line.height;
        }
    }

    pub fn hit_test(&self, point: [f32; 2]) -> Option<NodeId> {
        self.placed
            .iter()
            .rev()
            .find(|p| {
                let r = p.rect.intersect(p.clip);
                (r.x..r.x + r.width).contains(&point[0])
                    && (r.y..r.y + r.height).contains(&point[1])
            })
            .map(|p| p.id)
    }
    fn consume(&mut self, id: NodeId, delta: &mut [f32; 2]) -> bool {
        let n = self.nodes.get_mut(&id).unwrap();
        let old = n.offset;
        for (axis, d) in delta.iter_mut().enumerate() {
            if d.is_finite() {
                let next = (old[axis] + *d).clamp(0., n.limit[axis]);
                *d -= next - old[axis];
                n.offset[axis] = next;
            }
        }
        old != n.offset
    }
    /// Apply a logical-pixel delta, chaining unused movement to outer scroll containers.
    pub fn scroll_at(&mut self, point: [f32; 2], delta: [f32; 2]) -> bool {
        self.hit_test(point)
            .is_some_and(|id| self.scroll_from(id, delta))
    }
    pub(crate) fn scroll_from(&mut self, id: NodeId, mut delta: [f32; 2]) -> bool {
        let mut target = self.nodes.contains_key(&id).then_some(id);
        let mut changed = false;
        while let Some(id) = target {
            changed |= self.consume(id, &mut delta);
            if self.modal == Some(id) {
                break;
            }
            target = self.nodes[&id].parent;
        }
        if changed {
            self.place();
        }
        changed
    }
    pub fn display_list(&self, clear: Color, mode: TextRenderMode) -> DisplayList {
        self.paint_controls(clear, mode, |_, _, _| {})
    }
    pub(crate) fn paint_controls(
        &self,
        clear: Color,
        mode: TextRenderMode,
        mut paint: impl FnMut(NodeId, Rect, &mut Vec<PaintCommand>),
    ) -> DisplayList {
        let mut commands = vec![];
        let mut layers = vec![];
        for (index, p) in self.placed.iter().enumerate() {
            close_layers(index, &mut layers, &mut commands);
            if p.clip.is_empty() {
                continue;
            }
            let node = &self.nodes[&p.id];
            let style = &node.style;
            let rect = p.rect;
            if self.modal == Some(p.id) {
                commands.push(PaintCommand::FillRect(
                    Rect::new(0., 0., self.viewport[0], self.viewport[1]),
                    Color([16, 25, 35, 140]),
                ));
            }
            let opacity = node.style.opacity();
            #[cfg(any(feature = "animations", feature = "canvas"))]
            let opacity = self.timeline.opacity(p.id, opacity);
            if opacity < 1. {
                layers.push((p.subtree_end, commands.len(), opacity));
            }
            let start = commands.len();
            commands.push(PaintCommand::PushClip(p.clip));
            if let Some(color) = style.get(&P::BackgroundColor).and_then(Value::color) {
                commands.push(PaintCommand::FillRect(rect, color));
            }
            let b = self.tree.layout(node.key).unwrap().border;
            if b.top > 0. {
                let c = style
                    .get(&P::BorderColor)
                    .and_then(Value::color)
                    .unwrap_or(style.color());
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
                    commands.push(PaintCommand::FillRect(r, c));
                }
            }
            let content = || {
                let pad = self.tree.layout(node.key).unwrap().padding;
                Rect::new(
                    rect.x + b.left + pad.left,
                    rect.y + b.top + pad.top,
                    (rect.width - b.left - b.right - pad.left - pad.right).max(0.),
                    (rect.height - b.top - b.bottom - pad.top - pad.bottom).max(0.),
                )
            };
            match self.tree.get_node_context(node.key) {
                Some(Leaf::Text(_)) => unreachable!("paragraphs use anonymous layout boxes"),
                Some(Leaf::Image(image)) => {
                    commands.push(PaintCommand::DrawImage(content(), image.clone()))
                }
                #[cfg(feature = "canvas")]
                Some(Leaf::Canvas([w, h])) => {
                    if let Some(drawing) = self.drawings.get(&p.id) {
                        use silvan_schema::canvas::{Affine, CanvasGroup};
                        let area = content();
                        let transform = Affine::translate((area.x as f64, area.y as f64))
                            * Affine::scale_non_uniform(
                                (area.width / w) as f64,
                                (area.height / h) as f64,
                            );
                        commands.push(PaintCommand::PushClip(area));
                        commands.push(PaintCommand::Group(
                            CanvasGroup::Transform(transform),
                            drawing.clone(),
                        ));
                        commands.push(PaintCommand::PopClip);
                    }
                }
                None => {}
            }
            if let Some((run, baseline)) = &p.glyph {
                commands.push(PaintCommand::DrawGlyphRun {
                    run: run.clone(),
                    baseline: *baseline,
                    color: style.color(),
                    mode,
                });
            }
            paint(p.id, rect, &mut commands);
            if commands.len() == start + 1 {
                commands.pop();
            } else {
                commands.push(PaintCommand::PopClip);
            }
        }
        close_layers(self.placed.len(), &mut layers, &mut commands);
        DisplayList { clear, commands }
    }
}
// Placed boxes form preorder ranges; isolate the entire subtree, including its descendants.
fn close_layers(
    index: usize,
    layers: &mut Vec<(usize, usize, f32)>,
    commands: &mut Vec<PaintCommand>,
) {
    while layers.last().is_some_and(|&(end, _, _)| end <= index) {
        let (_, start, opacity) = layers.pop().unwrap();
        let group = commands.split_off(start);
        if !group.is_empty() {
            commands.push(PaintCommand::Group(
                silvan_schema::canvas::CanvasGroup::Layer { opacity },
                group.into(),
            ));
        }
    }
}
fn flatten(doc: &Document, ids: &[NodeId], out: &mut Vec<NodeId>) {
    for &id in ids {
        let n = doc.node(id).unwrap();
        if n.is_fragment() {
            flatten(doc, n.children(), out);
        } else {
            out.push(id);
        }
    }
}

fn union(rects: impl Iterator<Item = Rect>) -> Option<Rect> {
    rects.reduce(|a, b| {
        if a.is_empty() {
            return b;
        }
        if b.is_empty() {
            return a;
        }
        let x = a.x.min(b.x);
        let y = a.y.min(b.y);
        Rect::new(
            x,
            y,
            (a.x + a.width).max(b.x + b.width) - x,
            (a.y + a.height).max(b.y + b.height) - y,
        )
    })
}
