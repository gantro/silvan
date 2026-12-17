mod background;
mod decoration;
mod edges;
mod engine;
pub(crate) mod geometry;
mod inline;
mod invalidation;
#[cfg(feature = "canvas")]
mod recording;
mod scrolling;
pub(crate) use scrolling::Bar;
mod selection;
pub(crate) use selection::draw_text;
mod shadows;
mod stacking;
mod tables;
use crate::{
    Cascade, ComputedStyle, Document, Interaction,
    box_style::box_style,
    cascade::StyleEnv,
    paragraph::{Paragraph, Source, text_style},
};
use geometry::{Region, Space};
use kurbo::Affine;
use silvan_schema::css::ColorScheme;
use silvan_schema::profile::Counter;
use silvan_schema::{
    Color, DisplayList, Image, NodeId, PaintCommand, Rect, TextRenderMode,
    css::{Declaration, Property as P, Value, inline_style},
};
use silvan_schema::{
    Outline,
    canvas::{CanvasGroup, ClipShape},
};
use silvan_text::FontRegistry;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::{
    cell::{RefCell, RefMut},
    rc::Rc,
};
use taffy::{prelude as tf, style::Overflow};

struct BoxNode {
    key: tf::NodeId,
    placements: std::ops::Range<usize>,
    parent: Option<NodeId>,
    children: Vec<NodeId>,
    items: Vec<Item>,
    flows: Vec<tf::NodeId>,
    rows: Vec<tf::NodeId>,
    escapes: bool,
    #[cfg(any(feature = "animations", feature = "canvas"))]
    rendered: bool,
    style: ComputedStyle,
    inline: Option<(String, Vec<Declaration>)>,
    offset: [f32; 2],
    limit: [f32; 2],
    auto_bars: [bool; 2],
    table_scroll: Option<TableScroll>,
    mirror_gutter: f32,
}

#[derive(Clone, Copy)]
enum TableScroll {
    Columns,
    Rows { tracks: f32 },
}

#[derive(Debug, Copy, Clone, PartialEq)]
enum Item {
    Box(NodeId),
    Flow(tf::NodeId),
    Row(tf::NodeId),
    EndRow,
}

type PositionedRun = (Arc<silvan_schema::GlyphRun>, [f32; 2]);
struct Placed {
    fragment: Option<(tf::NodeId, usize, usize)>,
    glyph: Option<PositionedRun>,
    marker: Option<Box<PositionedRun>>,
    inline_box: bool,
    insets: Option<Box<inline::Insets>>,
    subtree_end: usize,
    id: NodeId,
    rect: Rect,
    region: Region,
    space: Space,
    local: Affine,
    overflow: Option<Region>,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct AnchoredPopup {
    pub anchor: NodeId,
    pub panel: NodeId,
    pub position: Option<[f32; 2]>,
}
#[derive(Default)]
struct StylePass {
    visited: HashSet<NodeId>,
    retained_rows: HashSet<NodeId>,
}
#[derive(Clone, Copy, PartialEq)]
struct StyleInputs {
    root: NodeId,
    revision: u64,
    structure_revision: u64,
    env: StyleEnv,
    scrollbar_width: f32,
    overlay_bars: bool,
    modal: Option<NodeId>,
    popup: Option<AnchoredPopup>,
}
enum Leaf {
    Text(Paragraph),
    Custom(std::rc::Weak<dyn crate::CustomElement>, u64),
    Image(Arc<Image>),
    Icon(Outline),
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
            Self::Custom(element, _) => {
                let space = |s| match s {
                    tf::AvailableSpace::MinContent => crate::MeasureSpace::MinContent,
                    tf::AvailableSpace::MaxContent => crate::MeasureSpace::MaxContent,
                    tf::AvailableSpace::Definite(n) => crate::MeasureSpace::Definite(n),
                };
                let size = element.upgrade().map_or([0.; 2], |e| {
                    e.measure(crate::MeasureConstraints {
                        known: [known.width, known.height],
                        available: [space(available.width), space(available.height)],
                    })
                });
                return tf::Size {
                    width: known.width.unwrap_or(size[0]).max(0.),
                    height: known.height.unwrap_or(size[1]).max(0.),
                };
            }
            Self::Text(p) => return p.measure(known, available),
            Self::Icon(icon) => [icon.bounds().width, icon.bounds().height],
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
    style_inputs: Option<StyleInputs>,
    text_revision: u64,
    projection: Option<HashSet<NodeId>>,
    #[cfg(feature = "canvas")]
    recording: recording::Recording,
    fonts: Rc<RefCell<FontRegistry>>,
    reduced_motion: bool,
    system_theme: Option<ColorScheme>,
    theme_override: Option<ColorScheme>,
    tree: engine::Engine,
    canvas: tf::NodeId,
    fixed_children: HashMap<tf::NodeId, Vec<tf::NodeId>>,
    fixed_keys: HashSet<tf::NodeId>,
    pinned_rows: HashMap<NodeId, tables::PinnedRow>,
    project_fixed: bool,
    images: HashMap<String, Arc<Image>>,
    icons: HashMap<String, Outline>,
    #[cfg(feature = "canvas")]
    drawings: HashMap<NodeId, Arc<[PaintCommand]>>,
    nodes: HashMap<NodeId, BoxNode>,
    root: Option<NodeId>,
    viewport: [f32; 2],
    pub(crate) keyboard_focus: bool,
    scrollbar_width: f32,
    overlay_bars: bool,
    selection: selection::Selection,
    placed: Vec<Placed>,
    order: stacking::Order,
    pub(crate) modal: Option<NodeId>,
    pub(crate) popups: Vec<AnchoredPopup>,
    #[cfg(any(feature = "animations", feature = "canvas"))]
    timeline: crate::transition::StyleTimeline,
}
impl<'a> LayoutTree<'a> {
    pub fn new(cascade: Cascade<'a>, font: impl Into<FontRegistry>) -> Self {
        Self::with_shared_fonts(cascade, Rc::new(RefCell::new(font.into())))
    }
    /// Documents on the same UI thread can share font faces and their outline cache.
    pub fn with_shared_fonts(cascade: Cascade<'a>, fonts: Rc<RefCell<FontRegistry>>) -> Self {
        let mut tree = engine::Engine::default();
        tree.disable_rounding();
        let canvas = tree.new_leaf(tf::Style::default()).unwrap();
        Self {
            cascade,
            style_inputs: None,
            text_revision: 0,
            projection: None,
            #[cfg(feature = "canvas")]
            recording: Default::default(),
            fonts,
            reduced_motion: false,
            system_theme: None,
            theme_override: None,
            tree,
            canvas,
            fixed_children: Default::default(),
            fixed_keys: Default::default(),
            pinned_rows: Default::default(),
            project_fixed: false,
            images: HashMap::new(),
            icons: HashMap::new(),
            #[cfg(feature = "canvas")]
            drawings: HashMap::new(),
            nodes: HashMap::new(),
            viewport: [0.; 2],
            root: None,
            selection: Default::default(),
            placed: vec![],
            keyboard_focus: true,
            scrollbar_width: 0.,
            overlay_bars: true,
            order: Default::default(),
            modal: None,
            popups: Vec::new(),
            #[cfg(any(feature = "animations", feature = "canvas"))]
            timeline: Default::default(),
        }
    }
    /// Set the per-view preference used by the prefers-reduced-motion media query.
    pub fn set_reduced_motion(&mut self, reduce: bool) -> bool {
        std::mem::replace(&mut self.reduced_motion, reduce) != reduce
    }
    /// Whether the view should avoid nonessential motion.
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }
    pub fn system_theme(&self) -> Option<ColorScheme> {
        self.system_theme
    }
    pub fn theme(&self) -> ColorScheme {
        self.theme_override
            .or(self.system_theme)
            .unwrap_or_default()
    }
    pub fn set_theme_override(&mut self, theme: Option<ColorScheme>) -> bool {
        std::mem::replace(&mut self.theme_override, theme) != theme
    }
    pub fn set_system_theme(&mut self, theme: Option<ColorScheme>) -> bool {
        std::mem::replace(&mut self.system_theme, theme) != theme
    }
    pub fn set_live_stylesheet(&mut self, sheet: Arc<silvan_schema::css::Stylesheet>) {
        self.style_inputs = None;
        self.cascade.set_live_stylesheet(sheet)
    }
    #[cfg(feature = "devtools")]
    pub(crate) fn invalidate_projection(&mut self) {
        self.style_inputs = None;
        for node in self.nodes.values() {
            self.tree.mark_dirty(node.key).unwrap();
            for &key in node.flows.iter().chain(&node.rows) {
                self.tree.mark_dirty(key).unwrap();
            }
        }
        #[cfg(feature = "canvas")]
        self.recording.clear();
    }
    pub fn style(&self, id: NodeId) -> Option<&ComputedStyle> {
        Some(&self.nodes.get(&id)?.style)
    }
    // Inline fragments can be interleaved. Limit the search to the first
    // through last fragment of this node, retaining their placement order.
    fn placements(&self, id: NodeId) -> impl DoubleEndedIterator<Item = &Placed> {
        let range = self.nodes.get(&id).map_or(0..0, |n| n.placements.clone());
        self.placed[range].iter().filter(move |p| p.id == id)
    }
    fn first_box(&self, id: NodeId) -> Option<&Placed> {
        self.placements(id).next()
    }
    pub(crate) fn local_bounds(&self, id: NodeId) -> Option<Rect> {
        union(self.placements(id).map(|p| p.rect))
    }
    pub(crate) fn content_box(&self, id: NodeId, rect: Rect) -> Rect {
        let layout = self.tree.layout(self.nodes[&id].key).unwrap();
        let (b, p) = (layout.border, layout.padding);
        Rect::new(
            rect.x
                + b.left
                + p.left
                + if self.nodes[&id].style.word(P::Direction) == Some("rtl") {
                    layout.scrollbar_size.width
                } else {
                    0.
                },
            rect.y + b.top + p.top,
            (rect.width - layout.scrollbar_size.width - b.left - b.right - p.left - p.right)
                .max(0.),
            (rect.height - layout.scrollbar_size.height - b.top - b.bottom - p.top - p.bottom)
                .max(0.),
        )
    }
    pub(crate) fn content_point(&self, id: NodeId, point: [f32; 2]) -> Option<[f32; 2]> {
        let p = self.local_point(id, point)?;
        let r = self.content_box(id, self.local_bounds(id)?);
        Some([p[0] - r.x, p[1] - r.y])
    }
    pub(crate) fn local_point(&self, id: NodeId, point: [f32; 2]) -> Option<[f32; 2]> {
        let p = self.first_box(id)?.space.local(point)?;
        Some([p.x as f32, p.y as f32])
    }
    pub(crate) fn visible_rect(&self, id: NodeId, r: Rect) -> Rect {
        union(
            self.placements(id)
                .map(|p| p.space.clipped(p.region).visible(Region::new(r, 0.))),
        )
        .unwrap_or_default()
    }
    #[cfg(feature = "accessibility")]
    pub(crate) fn text_frame(&self, id: NodeId, r: Rect) -> Option<(Affine, Rect)> {
        let p = self.first_box(id)?;
        let local = p
            .space
            .clipped(p.region)
            .visible_in(Region::new(r, 0.), p.space.world.inverse());
        Some((p.space.world, local))
    }
    pub fn bounds(&self, id: NodeId) -> Option<Rect> {
        union(
            self.placements(id)
                .map(|p| geometry::mapped(p.rect, p.space.world)),
        )
    }
    pub fn visible_bounds(&self, id: NodeId) -> Option<Rect> {
        union(self.placements(id).map(|p| p.space.visible(p.region)))
    }
    pub(crate) fn fonts(&self) -> RefMut<'_, FontRegistry> {
        self.fonts.borrow_mut()
    }
    pub(crate) fn reveal(&mut self, id: NodeId) {
        self.reveal_target(id, None);
    }
    // Caret rectangles are relative to the editor, so they can be remapped
    // after each inner scroll moves the editor in its outer scrollport.
    pub(crate) fn reveal_target(&mut self, id: NodeId, caret: Option<Rect>) -> bool {
        // Fixed content skips intervening scroll containers, just as in placement.
        let scroll_parent = |tree: &Self, child: NodeId| {
            let node = tree.nodes.get(&child)?;
            if node.style.word(P::Position) != Some("fixed") {
                return node.parent;
            }
            std::iter::successors(node.parent, |a| tree.nodes[a].parent)
                .find(|a| matches!(tree.nodes[a].style.get(&P::Transform), Some(Value::List(_))))
        };
        let mut parent = scroll_parent(self, id);
        let mut child = id;
        let mut pin = None;
        let mut changed = false;
        while let Some(p) = parent {
            if let Some(&row) = self.pinned_rows.get(&p) {
                pin = Some((row, row.first == child));
            }
            if self.nodes[&p].limit != [0.; 2]
                && let Some(container) = self.first_box(p)
                && let Some(port) = container.overflow
                && let Some(rect) = union(self.placements(id).map(|b| {
                    let r = caret.map_or(b.rect, |c| {
                        Rect::new(b.rect.x + c.x, b.rect.y + c.y, c.width, c.height)
                    });
                    geometry::mapped(r, container.space.world.inverse() * b.space.world)
                }))
            {
                let mut area = port.rect;
                let track = pin.filter(|(row, _)| row.table == p);
                if let Some((row, false)) = track {
                    area.x += row.width;
                    area.width = (area.width - row.width).max(0.);
                }
                let pad = |side, basis| {
                    self.nodes[&p]
                        .style
                        .get(&side)
                        .map_or(0., |v| v.resolve_length(basis).max(0.))
                };
                let margin = |side| {
                    self.nodes[&id]
                        .style
                        .get(&side)
                        .map_or(0., |v| v.resolve_length(0.))
                };
                let delta = |x: f32, w: f32, a: f32, b: f32, [ps, pe, ms, me]: [P; 4]| {
                    let lo = a + pad(ps, b);
                    let hi = (a + b - pad(pe, b)).max(lo);
                    let start = x - margin(ms);
                    let end = (x + w + margin(me)).max(start);
                    if start < lo {
                        start - lo
                    } else {
                        (end - hi).max(0.)
                    }
                };
                let mut d = [
                    delta(
                        rect.x,
                        rect.width,
                        area.x,
                        area.width,
                        [
                            P::ScrollPaddingLeft,
                            P::ScrollPaddingRight,
                            P::ScrollMarginLeft,
                            P::ScrollMarginRight,
                        ],
                    ),
                    delta(
                        rect.y,
                        rect.height,
                        area.y,
                        area.height,
                        [
                            P::ScrollPaddingTop,
                            P::ScrollPaddingBottom,
                            P::ScrollMarginTop,
                            P::ScrollMarginBottom,
                        ],
                    ),
                ];
                // A pinned cell is already horizontally revealed. A wide
                // timeline covering the free area need not jump to either end.
                if let Some((_, first)) = track
                    && (first || (rect.x <= area.x && rect.x + rect.width >= area.x + area.width))
                {
                    d[0] = 0.;
                }
                if self.consume(p, &mut d) {
                    changed = true;
                    self.place();
                }
            }
            if self.modal == Some(p) || self.popup_open(p) {
                break;
            }
            child = p;
            parent = scroll_parent(self, p);
        }
        changed
    }
    pub fn scroll_offset(&self, id: NodeId) -> Option<[f32; 2]> {
        Some(self.nodes.get(&id)?.offset)
    }
    pub fn scroll_limit(&self, id: NodeId) -> Option<[f32; 2]> {
        Some(self.nodes.get(&id)?.limit)
    }

    /// Bind an img source to an in-memory image. The next update measures its intrinsic dimensions.
    pub fn set_image(&mut self, src: &str, image: Option<Arc<Image>>) {
        self.style_inputs = None;
        if let Some(image) = image {
            self.icons.remove(src);
            self.images.insert(src.into(), image);
        } else {
            self.images.remove(src);
        }
    }

    /// Bind a prepared SVG to an img source. Its viewBox provides intrinsic dimensions.
    pub fn set_icon(&mut self, src: &str, icon: Option<Outline>) {
        self.style_inputs = None;
        if let Some(icon) = icon {
            self.images.remove(src);
            self.icons.insert(src.into(), icon);
        } else {
            self.icons.remove(src);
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
        if doc.canvases.contains_key(&id) {
            return Err("replace a reactive canvas using Document::bind_canvas");
        }
        self.recording.clear();
        self.drawings.insert(id, drawing);
        Ok(())
    }
    #[cfg(feature = "canvas")]
    fn canvas_transform(style: &ComputedStyle, area: Rect, size: [f32; 2]) -> Affine {
        let dest = geometry::object_rect(style, area, size);
        Affine::translate((dest.x.into(), dest.y.into()))
            * Affine::scale_non_uniform(
                (dest.width / size[0]).into(),
                (dest.height / size[1]).into(),
            )
    }
    /// Map logical window coordinates through the inverse canvas paint transform.
    /// This does not test containment. Use hit_test first for uncaptured input.
    #[cfg(feature = "canvas")]
    pub fn canvas_point(&self, id: NodeId, point: [f32; 2]) -> Option<[f32; 2]> {
        crate::canvas::project(
            silvan_vector::path::checked_inverse(self.canvas_to_window(id)?)?,
            point,
        )
    }
    /// As canvas_point, retaining double precision through the inverse mapping.
    #[cfg(feature = "canvas")]
    pub fn canvas_point_f64(&self, id: NodeId, point: [f64; 2]) -> Option<[f64; 2]> {
        crate::canvas::project_f64(
            silvan_vector::path::checked_inverse(self.canvas_to_window(id)?)?,
            point,
        )
    }
    /// Intrinsic drawing to logical window, including object fit, nested CSS
    /// transforms and ancestor scroll. Captured points need no containment test.
    #[cfg(feature = "canvas")]
    pub fn canvas_to_window(&self, id: NodeId) -> Option<Affine> {
        let node = self.nodes.get(&id)?;
        let Leaf::Canvas(size) = self.tree.get_node_context(node.key)? else {
            return None;
        };
        let p = self.first_box(id)?;
        let area = self.content_box(id, p.rect);
        let transform = p.space.world * Self::canvas_transform(&node.style, area, *size);
        silvan_vector::path::checked_inverse(transform)?;
        Some(transform)
    }

    #[cfg(feature = "canvas")]
    pub(crate) fn canvas_contains(&self, id: NodeId, point: [f32; 2]) -> bool {
        self.first_box(id).is_some_and(|p| {
            self.pointer_eligible(id)
                && p.space
                    .hit(Region::new(self.content_box(id, p.rect), 0.), point)
        })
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
        self.timeline.begin_update(self.timeline.epoch.elapsed());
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
        self.timeline.begin_update(now);
        self.update_geometry(doc, root, viewport, interaction)
    }
    #[cfg(any(feature = "animations", feature = "canvas"))]
    pub fn advance_animations_at(&mut self, now: std::time::Duration) -> bool {
        let transforms = self.timeline.animates_transform();
        let changed = self.timeline.advance(now);
        if transforms {
            self.layout_scrollbars(false);
        } else if changed {
            self.place();
        }
        changed
    }
    /// Whether a transition still needs a future sample after painting the current frame.
    pub fn animations_active(&self) -> bool {
        #[cfg(any(feature = "animations", feature = "canvas"))]
        {
            self.timeline.active()
        }
        #[cfg(not(any(feature = "animations", feature = "canvas")))]
        {
            false
        }
    }
    /// True requests another paint, including the final frame of a transition.
    pub fn advance_animations(&mut self) -> bool {
        #[cfg(any(feature = "animations", feature = "canvas"))]
        {
            self.advance_animations_at(self.timeline.epoch.elapsed())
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
        // HTML labels also designate their control, without propagating
        // hover or activation through the control's separate ancestry.
        let top_layer = [self.modal, self.popups.last().map(|p| p.panel)];
        let labeled = |target| crate::cascade::labeled_target(doc, root, target, top_layer);
        let env = StyleEnv {
            root: true,
            selected: None,
            reduced_motion: self.reduced_motion,
            fixed_host: None,
            rendered: true,
            keyboard_focus: self.keyboard_focus,
            scheme: self.theme(),
            viewport,
            rem: 16.,
            interaction,
            top_layer,
            hovered_control: labeled(interaction.hovered),
            active_control: labeled(interaction.active),
        };
        let inputs = StyleInputs {
            root,
            revision: doc.style_revision,
            structure_revision: doc.structure_revision,
            env,
            scrollbar_width: self.scrollbar_width,
            overlay_bars: self.overlay_bars,
            modal: self.modal,
            popup: self.popups.last().copied(),
        };
        // Layout-only clients can update a drawing without an InputView.
        #[cfg(feature = "canvas")]
        if self.refresh_drawings(doc, root, viewport, interaction) {
            return Ok(false);
        }
        self.projection = None;
        let cacheable = self.update_styles(doc, &inputs)?;
        // A custom leaf can change its intrinsic size without a DOM edit.
        // Check measurement revisions even when the cascade was reused.
        for (&id, element) in &doc.custom {
            let Some(node) = self.nodes.get(&id) else {
                continue;
            };
            let revision = element.revision();
            if !matches!(self.tree.get_node_context(node.key), Some(Leaf::Custom(_, old)) if *old == revision)
            {
                self.projection = None;
                self.tree
                    .set_node_context(
                        node.key,
                        Some(Leaf::Custom(Rc::downgrade(element), revision)),
                    )
                    .unwrap();
            }
        }
        #[cfg(feature = "canvas")]
        for (&id, binding) in &doc.canvases {
            if self.nodes.contains_key(&id) {
                self.drawings.insert(id, binding.drawing.clone());
            }
        }
        #[cfg(any(feature = "animations", feature = "canvas"))]
        self.timeline.finish_update();
        if self.text_revision != doc.text_revision {
            self.projection = None;
        }
        Counter::ProjectionNs.measure(root, || self.project(doc, root))?;
        self.projection = None;
        self.text_revision = doc.text_revision;
        self.update_pinned_rows(doc);
        if cacheable {
            self.style_inputs = Some(inputs);
        }
        let key = self.nodes[&root].key;
        if self.root != Some(root) || self.project_fixed {
            let mut children = vec![key];
            if let Some(extra) = self.fixed_children.get(&self.canvas) {
                children.extend(extra);
            }
            if self.tree.children(self.canvas).unwrap() != children {
                self.tree.set_children(self.canvas, &children).unwrap();
            }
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
        let dirty = self.layout_scrollbars(self.tree.dirty(self.canvas).unwrap());
        self.update_selection(doc, root);
        #[cfg(feature = "canvas")]
        self.recording.reset(doc, &inputs);
        Ok(dirty)
    }

    fn refresh_styles(
        &mut self,
        doc: &Document,
        root: NodeId,
        env: StyleEnv,
    ) -> Result<(), String> {
        self.project_fixed = !self.fixed_keys.is_empty();
        self.fixed_keys.clear();
        self.fixed_children.clear();
        let mut pass = StylePass {
            visited: HashSet::with_capacity(self.nodes.len()),
            ..Default::default()
        };
        self.sync(doc, root, None, &ComputedStyle::default(), env, &mut pass)?;
        self.retain_nodes(|id| pass.visited.contains(&id));
        Ok(())
    }

    fn retain_nodes(&mut self, live: impl Fn(NodeId) -> bool) {
        #[cfg(feature = "canvas")]
        self.drawings.retain(|id, _| live(*id));
        let stale: Vec<_> = self
            .nodes
            .keys()
            .filter(|id| !live(**id))
            .copied()
            .collect();
        for id in stale {
            #[cfg(any(feature = "animations", feature = "canvas"))]
            self.timeline.forget(id);
            let old = self.nodes.remove(&id).unwrap();
            for flow in old.flows.into_iter().chain(old.rows) {
                self.tree.remove(flow).unwrap();
            }
            self.tree.remove(old.key).unwrap();
        }
    }

    fn sync(
        &mut self,
        doc: &Document,
        id: NodeId,
        parent: Option<NodeId>,
        inherited: &ComputedStyle,
        mut env: StyleEnv,
        pass: &mut StylePass,
    ) -> Result<(), String> {
        let dom = doc.node(id).unwrap();
        // Rust bindings become available only at mount or refresh. Validate
        // before presenting a misspelled password type as ordinary text.
        let input_type = if dom.tag() == Some("input") {
            match dom.attribute("type") {
                Some(value) => Some(
                    silvan_schema::template::input_type_keyword(value).ok_or_else(|| {
                        format!("unknown input type `{value}`, check its spelling or use `text`")
                    })?,
                ),
                None => None,
            }
        } else {
            None
        };
        pass.visited.insert(id);
        let node = self.nodes.entry(id).or_insert_with(|| BoxNode {
            key: self.tree.new_leaf(tf::Style::default()).unwrap(),
            placements: 0..0,
            children: vec![],
            items: vec![],
            flows: vec![],
            rows: vec![],
            escapes: false,
            #[cfg(any(feature = "animations", feature = "canvas"))]
            rendered: false,
            style: ComputedStyle::default(),
            parent,
            inline: None,
            offset: [0.; 2],
            limit: [0.; 2],
            auto_bars: [false; 2],
            table_scroll: None,
            mirror_gutter: 0.,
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
        Counter::NodesVisited.at(id, 1);
        Counter::NodesRestyled.at(id, 1);
        let style = self.cascade.compute(
            doc,
            id,
            inherited,
            env,
            inline,
            &mut self.fonts.borrow_mut(),
        );
        // Text children always project into a paragraph, even in flex and
        // grid containers. Keep their inherited style for shaping and paint,
        // but leave box geometry to the flow that actually enters Taffy.
        if parent.is_some() && dom.text().is_some() {
            node.parent = parent;
            node.style = style;
            return Ok(());
        }
        if env.root && dom.tag().is_some() {
            env.root = false;
            env.rem = style.font_size();
        }
        let mut geometry = box_style(&style);
        geometry.scrollbar_width = if self.overlay_bars {
            0.
        } else {
            self.scrollbar_width
        };
        node.table_scroll = if doc.tables.contains_key(&id) {
            Some(TableScroll::Columns)
        } else if dom.tag() == Some("tbody")
            && parent.is_some_and(|id| doc.tables.contains_key(&id))
            && let Some(width) = style.get(&P::MinWidth)
        {
            Some(TableScroll::Rows {
                tracks: width.resolve_length(0.),
            })
        } else {
            None
        };
        for (i, axis) in [&mut geometry.overflow.x, &mut geometry.overflow.y]
            .into_iter()
            .enumerate()
        {
            node.auto_bars[i] &= geometry.scrollbar_width > 0.
                && style.word([P::OverflowX, P::OverflowY][i].clone()) == Some("auto");
            if node.auto_bars[i] {
                *axis = Overflow::Scroll;
            }
        }
        node.mirror_gutter = 0.;
        if geometry.scrollbar_width > 0.
            && geometry.overflow.y.is_scroll_container()
            && matches!(
                style.word(P::ScrollbarGutter),
                Some("stable" | "stable-both-edges")
            )
        {
            geometry.overflow.y = Overflow::Scroll;
            node.auto_bars[1] = false;
            if style.word(P::ScrollbarGutter) == Some("stable-both-edges") {
                // Taffy reserves the inline-end gutter. Reserve the matching
                // start inset in layout only, excluding it from painted borders.
                node.mirror_gutter = geometry.scrollbar_width;
                let (edge, kind, line) = if style.word(P::Direction) == Some("rtl") {
                    (
                        &mut geometry.border.right,
                        P::BorderRightStyle,
                        P::BorderRightWidth,
                    )
                } else {
                    (
                        &mut geometry.border.left,
                        P::BorderLeftStyle,
                        P::BorderLeftWidth,
                    )
                };
                let border = if matches!(style.word(kind), Some("solid" | "dashed" | "dotted")) {
                    crate::box_style::edge_width(style.get(&line))
                } else {
                    0.
                };
                *edge = tf::length(border + node.mirror_gutter);
            }
        }
        node.apply_table_gutter(&mut geometry);
        self.tree
            .apply_calc(node.key, &style, &mut geometry, node.mirror_gutter);
        let active_popover = self.popups.iter().any(|p| p.panel == id);
        if dom.attribute("popover").is_some() {
            geometry.position = tf::Position::Absolute;
            if !active_popover && self.modal != Some(id) {
                geometry.display = tf::Display::None;
            }
        }
        if dom.attribute("hidden").is_some()
            || dom.tag() == Some("option")
            || (dom.tag() == Some("dialog") && dom.attribute("open").is_none() && !active_popover)
            || input_type == Some("hidden")
        {
            geometry.display = tf::Display::None;
        }
        let key = node.key;
        if doc.custom.contains_key(&id) {
            geometry.item_is_replaced = true;
        } else if dom.tag() == Some("img") {
            geometry.item_is_replaced = true;
            if let Some(image) = dom.attribute("src").and_then(|s| self.images.get(s)) {
                let [w, h] = image.size();
                if !matches!(style.get(&P::AspectRatio),Some(Value::List(v)) if v.len()==1) {
                    geometry.aspect_ratio = Some(w as f32 / h as f32);
                }
                if !matches!(self.tree.get_node_context(key),Some(Leaf::Image(prev)) if Arc::ptr_eq(prev,image))
                {
                    self.tree
                        .set_node_context(key, Some(Leaf::Image(image.clone())))
                        .unwrap();
                }
            } else if let Some(icon) = dom.attribute("src").and_then(|s| self.icons.get(s)) {
                let b = icon.bounds();
                if !matches!(style.get(&P::AspectRatio),Some(Value::List(v)) if v.len()==1) {
                    geometry.aspect_ratio = Some(b.width / b.height);
                }
                if !matches!(self.tree.get_node_context(key),Some(Leaf::Icon(old)) if old==icon) {
                    self.tree
                        .set_node_context(key, Some(Leaf::Icon(icon.clone())))
                        .unwrap();
                }
            } else if self.tree.get_node_context(key).is_some() {
                self.tree.set_node_context(key, None).unwrap();
            }
        }
        #[cfg(feature = "canvas")]
        if dom.tag() == Some("canvas") && !doc.custom.contains_key(&id) {
            let dim = |name: &str, default: f32| {
                dom.attribute(name)
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|v| v.is_finite() && *v > 0.)
                    .unwrap_or(default)
            };
            let size = [dim("width", 300.), dim("height", 150.)];
            geometry.item_is_replaced = true;
            if !matches!(style.get(&P::AspectRatio),Some(Value::List(v)) if v.len()==1) {
                geometry.aspect_ratio = Some(size[0] / size[1]);
            }
            if !matches!(self.tree.get_node_context(key),Some(Leaf::Canvas(old)) if *old==size) {
                self.tree
                    .set_node_context(key, Some(Leaf::Canvas(size)))
                    .unwrap();
            }
        }
        env.rendered &= geometry.display != tf::Display::None;
        #[cfg(any(feature = "animations", feature = "canvas"))]
        {
            // A transition needs two consecutive rendered styles. A retained
            // node can outlive its box (including under a hidden ancestor).
            if env.rendered && node.rendered {
                let size = self.tree.layout(key).unwrap().size;
                self.timeline.resolve(
                    id,
                    &node.style,
                    &style,
                    Rect::new(0., 0., size.width, size.height),
                );
            } else if node.rendered {
                self.timeline.forget(id);
            }
            node.rendered = env.rendered;
        }
        if style.word(P::Position) == Some("fixed") && parent.is_some() {
            self.project_fixed = true;
            self.fixed_keys.insert(key);
            if env.rendered {
                let host = env.fixed_host.map_or(self.canvas, |id| self.nodes[&id].key);
                self.fixed_children.entry(host).or_default().push(key);
            }
        }
        if matches!(style.get(&P::Transform), Some(Value::List(_))) {
            env.fixed_host = Some(id);
        }
        let node = self.nodes.get_mut(&id).unwrap();
        node.parent = parent;
        let mut children = std::mem::take(&mut node.children);
        children.clear();
        if dom.tag() != Some("textarea")
            && !(cfg!(feature = "canvas") && dom.tag() == Some("canvas"))
        {
            flatten(doc, dom.children(), &mut children);
        }
        if dom.tag() == Some("select") {
            env.selected = doc.selected_option(id);
        }
        for child in &children {
            if !pass.retained_rows.contains(child) {
                self.sync(doc, *child, Some(id), &style, env, pass)?;
            }
        }
        let escapes = children.iter().any(|child| self.nodes[child].escapes);
        if (escapes || self.fixed_children.contains_key(&key))
            && geometry.position == tf::Position::Static
            && matches!(style.get(&P::Transform), Some(Value::List(_)))
        {
            // A transform establishes the absolute containing block without activating static insets.
            geometry.position = tf::Position::Relative;
            geometry.inset = tf::Rect {
                top: tf::auto(),
                right: tf::auto(),
                bottom: tf::auto(),
                left: tf::auto(),
            };
        }
        let node = self.nodes.get_mut(&id).unwrap();
        node.escapes = geometry.display != tf::Display::None
            && (geometry.position == tf::Position::Absolute
                || (geometry.position == tf::Position::Static && escapes));
        if self.tree.style(key).unwrap() != &geometry {
            self.tree.set_style(key, geometry).unwrap();
        }
        node.style = style;
        node.children = children;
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
            && !doc.custom.contains_key(&id)
            && dom.attribute("hidden").is_none()
            && !matches!(s.word(P::Position), Some("absolute" | "fixed" | "sticky"))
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
                edges: vec![],
                nowrap: matches!(
                    self.nodes[&id].style.word(P::WhiteSpace),
                    Some("nowrap" | "pre")
                ),
                style: text_style(&self.nodes[&id].style),
                options: crate::paragraph::text_options(&self.nodes[&id].style),
            });
        } else {
            let first = out.len();
            for &child in &self.nodes[&id].children {
                self.collect_text(doc, child, out);
            }
            self.inline_edges(id, &mut out[first..]);
        }
    }
    fn project(&mut self, doc: &Document, id: NodeId) -> Result<(), String> {
        if self
            .projection
            .as_ref()
            .is_some_and(|dirty| !dirty.contains(&id))
        {
            return Ok(());
        }
        Counter::ProjectedNodes.at(id, 1);
        self.project_children(doc, id)?;
        let node = &self.nodes[&id];
        if node.style.intrinsic_limits {
            self.tree.measure_limits(node.key, &node.style);
        }
        Ok(())
    }
    fn project_children(&mut self, doc: &Document, id: NodeId) -> Result<(), String> {
        let mut children = self.nodes[&id].children.clone();
        let block = !matches!(
            self.nodes[&id].style.word(P::Display),
            Some("flex" | "inline-flex" | "grid")
        );
        if !block {
            children.sort_by_key(|child| {
                self.nodes[child]
                    .style
                    .get(&P::Order)
                    .and_then(Value::number)
                    .unwrap_or(0.) as i32
            });
        }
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
            // Formatting between block boxes (or flex/grid items) has no line box.
            // A separator inside a mixed inline run stays in the paragraph.
            if !sources.is_empty()
                && sources.iter().all(|s| {
                    !s.options.preserve_breaks
                        && s.text.chars().all(crate::paragraph::collapsible_space)
                })
            {
                continue;
            }
            let node = self.nodes.get_mut(&id).unwrap();
            let key = if let Some(&key) = node.flows.get(flow_index) {
                key
            } else {
                let key = self.tree.new_leaf(tf::Style::default()).unwrap();
                node.flows.push(key);
                key
            };
            let parent_style = text_style(&node.style);
            let ellipsis = node.style.word(P::TextOverflow) == Some("ellipsis")
                && matches!(
                    node.style.word(P::OverflowX),
                    Some("hidden" | "clip" | "auto" | "scroll")
                );
            if !matches!(self.tree.get_node_context(key),Some(Leaf::Text(p)) if p.sources==sources && p.parent_style==parent_style && p.ellipsis==ellipsis)
            {
                let paragraph = Paragraph::shape(
                    &mut self.fonts.borrow_mut(),
                    sources,
                    parent_style,
                    ellipsis,
                )?;
                self.tree
                    .set_node_context(key, Some(Leaf::Text(paragraph)))
                    .unwrap();
            }
            flow_index += 1;
            items.push(Item::Flow(key));
        }
        let atomic = |item: &Item| matches!(item,Item::Box(child) if !self.fixed_keys.contains(&self.nodes[child].key) && matches!(self.nodes[child].style.word(P::Display),Some("inline-block"|"inline-flex")));
        let inline = |item: &Item| matches!(item, Item::Flow(_)) || atomic(item);
        let mut groups = vec![];
        if block && items.iter().any(atomic) {
            let mut start = 0;
            while start < items.len() {
                if !inline(&items[start]) {
                    start += 1;
                    continue;
                }
                let end = start
                    + items[start..]
                        .iter()
                        .take_while(|item| inline(item))
                        .count();
                if items[start..end].iter().any(atomic) {
                    groups.push(start..end);
                }
                start = end;
            }
        }
        if !self.project_fixed
            && groups.is_empty()
            && self.nodes[&id].rows.is_empty()
            && self.nodes[&id].items == items
        {
            return Ok(());
        }
        let key = |item: &Item| match item {
            Item::Box(child) => self.nodes[child].key,
            Item::Flow(k) => *k,
            _ => unreachable!(),
        };
        let flat: Vec<_> = items.iter().map(key).collect();
        let mut children = vec![];
        let mut used = 0;
        for (i, range) in groups.iter().enumerate() {
            let style = tf::Style {
                display: tf::Display::Flex,
                flex_wrap: tf::FlexWrap::Wrap,
                align_items: tf::AlignItems::BASELINE,
                direction: self.tree.style(self.nodes[&id].key).unwrap().direction,
                ..Default::default()
            };
            let keys = &flat[range.clone()];
            let row = if let Some(&key) = self.nodes[&id].rows.get(i) {
                if self.tree.style(key).unwrap() != &style {
                    self.tree.set_style(key, style).unwrap();
                }
                if self.tree.children(key).unwrap() != keys {
                    self.tree.set_children(key, keys).unwrap();
                }
                key
            } else {
                let key = self.tree.new_with_children(style, keys).unwrap();
                self.nodes.get_mut(&id).unwrap().rows.push(key);
                key
            };
            children.extend_from_slice(&flat[used..range.start]);
            children.push(row);
            used = range.end;
        }
        children.extend_from_slice(&flat[used..]);
        for (i, range) in groups.iter().enumerate().rev() {
            items.insert(range.end, Item::EndRow);
            items.insert(range.start, Item::Row(self.nodes[&id].rows[i]));
        }
        let node = self.nodes.get_mut(&id).unwrap();
        if self.project_fixed {
            children.retain(|key| !self.fixed_keys.contains(key));
            if let Some(extra) = self.fixed_children.get(&node.key) {
                children.extend(extra);
            }
        }
        if node.items != items || self.project_fixed {
            if self.tree.children(node.key).unwrap() != children {
                self.tree.set_children(node.key, &children).unwrap();
            }
            node.items = items;
        }
        for row in node.rows.drain(groups.len()..) {
            self.tree.remove(row).unwrap();
        }
        for old in self.nodes.get_mut(&id).unwrap().flows.drain(flow_index..) {
            self.tree.remove(old).unwrap();
        }
        Ok(())
    }

    pub(crate) fn paint_color(&self, id: NodeId) -> Color {
        #[cfg(any(feature = "animations", feature = "canvas"))]
        for ancestor in std::iter::successors(Some(id), |id| self.nodes[id].parent) {
            if let Some(ink) = self.timeline.ink(ancestor, P::Color) {
                return ink;
            }
            if !self.nodes[&ancestor].style.inherits_color {
                break;
            }
        }
        self.nodes[&id].style.color()
    }
    fn transform(&self, id: NodeId, rect: Rect) -> Affine {
        #[cfg(any(feature = "animations", feature = "canvas"))]
        if let Some(m) = self.timeline.transform(id, rect) {
            return geometry::around_origin(m, rect, &self.nodes[&id].style);
        }
        geometry::transform(&self.nodes[&id].style, rect)
    }
    pub(crate) fn opacity(&self, id: NodeId) -> f32 {
        let target = self.nodes[&id].style.opacity();
        #[cfg(any(feature = "animations", feature = "canvas"))]
        {
            self.timeline.opacity(id, target)
        }
        #[cfg(not(any(feature = "animations", feature = "canvas")))]
        {
            target
        }
    }
    #[cfg(feature = "accessibility")]
    pub(crate) fn paint_rank(&self, id: NodeId) -> Option<usize> {
        self.order.ranks.get(&id).copied()
    }
    pub(crate) fn place(&mut self) {
        self.position_boxes();
        self.order = stacking::Order::new(self, &self.placed);
    }
    pub(crate) fn popup_open(&self, id: NodeId) -> bool {
        self.popups.iter().any(|p| p.panel == id)
    }

    fn position_boxes(&mut self) {
        #[cfg(feature = "canvas")]
        self.recording.clear();
        let mut placed = std::mem::take(&mut self.placed);
        placed.clear();
        if let Some(root) = self.root
            && Some(root) != self.modal
        {
            self.place_node(
                root,
                [0.; 2],
                [0.; 2],
                &Space::viewport(Rect::new(0., 0., self.viewport[0], self.viewport[1])),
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
                &Space::viewport(Rect::new(0., 0., self.viewport[0], self.viewport[1])),
                &mut placed,
            );
        }
        // Each submenu is positioned relative to the already placed parent.
        for (depth, popup) in self.popups.iter().enumerate() {
            let Some(node) = self.nodes.get(&popup.panel) else {
                break;
            };
            let Some(anchor) = placed.iter().find(|p| p.id == popup.anchor) else {
                break;
            };
            let r = anchor.space.visible(anchor.region);
            if r.is_empty()
                || std::iter::successors(Some(popup.panel), |id| self.nodes[id].parent).any(|id| {
                    self.tree.style(self.nodes[&id].key).unwrap().display == tf::Display::None
                })
            {
                break;
            }
            let layout = self.tree.layout(node.key).unwrap();
            let [w, h] = self.viewport;
            let [x, y] = if let Some(p) = popup.position {
                p
            } else if depth > 0 {
                let right = r.x + r.width;
                [
                    if w - right >= layout.size.width || w - right >= r.x {
                        right
                    } else {
                        r.x - layout.size.width
                    },
                    r.y,
                ]
            } else {
                let below = r.y + r.height;
                [
                    r.x,
                    if h - below >= layout.size.height || h - below >= r.y {
                        below
                    } else {
                        r.y - layout.size.height
                    },
                ]
            };
            let base = [
                x.clamp(0., (w - layout.size.width).max(0.)) - layout.location.x,
                y.clamp(0., (h - layout.size.height).max(0.)) - layout.location.y,
            ];
            self.place_node(
                popup.panel,
                base,
                base,
                &Space::viewport(Rect::new(0., 0., w, h)),
                &mut placed,
            );
        }
        for node in self.nodes.values_mut() {
            node.placements = 0..0;
        }
        for (i, p) in placed.iter().enumerate() {
            let range = &mut self.nodes.get_mut(&p.id).unwrap().placements;
            if range.end == 0 {
                range.start = i;
            }
            range.end = i + 1;
        }
        self.placed = placed;
    }
    fn placed_ancestors<'b>(
        &'b self,
        id: NodeId,
        out: &'b [Placed],
    ) -> impl Iterator<Item = &'b Placed> {
        std::iter::successors(self.nodes[&id].parent, |id| self.nodes[id].parent)
            .filter_map(|id| out.iter().rev().find(|p| p.id == id))
    }
    fn place_node(
        &self,
        id: NodeId,
        origin: [f32; 2],
        containing: [f32; 2],
        parent_space: &Space,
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
        let position = node.style.word(P::Position);
        let viewport = Rect::new(0., 0., self.viewport[0], self.viewport[1]);
        let mut fixed_space = None;
        let base = if position == Some("fixed") {
            let host = self.placed_ancestors(id, out).find(|p| {
                matches!(
                    self.nodes[&p.id].style.get(&P::Transform),
                    Some(Value::List(_))
                )
            });
            if let Some(host) = host {
                fixed_space = Some(
                    host.overflow
                        .map_or_else(|| host.space.clone(), |r| host.space.clipped(r)),
                );
                let offset = self.nodes[&host.id].offset;
                [host.rect.x - offset[0], host.rect.y - offset[1]]
            } else {
                fixed_space = Some(Space::viewport(viewport));
                [0., 0.]
            }
        } else {
            base
        };
        let parent_space = fixed_space.as_ref().unwrap_or(parent_space);
        let mut rect = Rect::new(
            base[0] + l.location.x,
            base[1] + l.location.y,
            l.size.width,
            l.size.height,
        );
        if position == Some("sticky") {
            let parent = self.placed_ancestors(id, out).next();
            let port = self.placed_ancestors(id, out).find(|p| {
                let s = self.tree.style(self.nodes[&p.id].key).unwrap();
                s.overflow.x.is_scroll_container() || s.overflow.y.is_scroll_container()
            });
            let world_to_local = parent_space.world.inverse();
            let port = port
                .and_then(|p| {
                    p.overflow
                        .map(|r| geometry::mapped(r.rect, world_to_local * p.space.world))
                })
                .unwrap_or_else(|| geometry::mapped(viewport, world_to_local));
            // The containing block's content scrolls even when it is itself the scrollport.
            let bounds = parent.map_or(viewport, |p| {
                let mut r = self.content_box(p.id, p.rect);
                let n = &self.nodes[&p.id];
                r.x -= n.offset[0];
                r.y -= n.offset[1];
                r.width += n.limit[0];
                r.height += n.limit[1];
                r
            });
            for (i, (start, end)) in [(P::Left, P::Right), (P::Top, P::Bottom)]
                .into_iter()
                .enumerate()
            {
                let (pos, extent, lo, len, cb, clen, ma, mb) = if i == 0 {
                    (
                        &mut rect.x,
                        rect.width,
                        port.x,
                        port.width,
                        bounds.x,
                        bounds.width,
                        l.margin.left,
                        l.margin.right,
                    )
                } else {
                    (
                        &mut rect.y,
                        rect.height,
                        port.y,
                        port.height,
                        bounds.y,
                        bounds.height,
                        l.margin.top,
                        l.margin.bottom,
                    )
                };
                let inset = |p| {
                    node.style
                        .get(&p)
                        .filter(|v| v.word() != Some("auto"))
                        .map(|v| v.resolve_length(len))
                };
                let (mut low, mut high) = (inset(start), inset(end));
                // Reduce the logical end inset when the sticky box is larger than the view rectangle.
                let over = (extent + low.unwrap_or(0.) + high.unwrap_or(0.) - len).max(0.);
                let rtl = i == 0
                    && parent
                        .is_some_and(|p| self.nodes[&p.id].style.word(P::Direction) == Some("rtl"));
                if let Some(end) = if rtl { &mut low } else { &mut high } {
                    *end -= over;
                }
                if let Some(v) = high
                    && *pos + extent > lo + len - v
                {
                    *pos = (*pos).min((lo + len - v - extent).max(cb + ma));
                }
                if let Some(v) = low
                    && *pos < lo + v
                {
                    *pos = (*pos).max((lo + v).min(cb + clen - extent - mb));
                }
            }
        }
        let index = out.len();
        let local = self.transform(id, rect);
        let space = parent_space.transformed(local);
        if !space.world.is_finite() || space.world.determinant() == 0. {
            return;
        }
        let region = Region::for_style(rect, &node.style);
        let (cx, cy) = (
            style.overflow.x != Overflow::Visible,
            style.overflow.y != Overflow::Visible,
        );
        let overflow = if cx || cy {
            // The inverse viewport supplies finite extents along an unclipped axis.
            let outer = geometry::mapped(space.clip_bounds, space.world.inverse());
            let inner = Rect::new(
                if cx {
                    rect.x
                        + l.border.left
                        + if node.style.word(P::Direction) == Some("rtl") {
                            l.scrollbar_size.width
                        } else {
                            0.
                        }
                } else {
                    outer.x
                },
                if cy { rect.y + l.border.top } else { outer.y },
                if cx {
                    (rect.width - l.border.left - l.border.right - l.scrollbar_size.width).max(0.)
                } else {
                    outer.width
                },
                if cy {
                    (rect.height - l.border.top - l.border.bottom - l.scrollbar_size.height).max(0.)
                } else {
                    outer.height
                },
            );
            Some(if cx && cy {
                region.inset(inner)
            } else {
                Region::new(inner, 0.)
            })
        } else {
            None
        };
        let inside = overflow.map_or_else(|| space.clone(), |r| space.clipped(r));
        out.push(Placed {
            id,
            rect,
            fragment: None,
            glyph: None,
            marker: None,
            inline_box: false,
            insets: None,
            subtree_end: 0,
            local,
            region,
            space,
            overflow,
        });
        let next = [rect.x - node.offset[0], rect.y - node.offset[1]];
        let containing = if style.position != tf::Position::Static {
            next
        } else {
            [
                containing[0] - node.offset[0],
                containing[1] - node.offset[1],
            ]
        };
        let mut origin = next;
        for &item in &node.items {
            match item {
                Item::Row(key) => {
                    let pos = self.tree.layout(key).unwrap().location;
                    origin = [next[0] + pos.x, next[1] + pos.y];
                }
                Item::EndRow => origin = next,
                Item::Box(c) if self.modal != Some(c) && !self.popup_open(c) => {
                    if let Some(pin) = self.pinned_rows.get(&id) {
                        let first = c == pin.first;
                        let mut cell_origin = origin;
                        if first {
                            cell_origin[0] += self.nodes[&pin.table].offset[0];
                        }
                        let clip = self.column_clip(&out[index], first);
                        self.place_node(c, cell_origin, containing, &inside.clipped(clip), out)
                    } else {
                        self.place_node(c, origin, containing, &inside, out)
                    }
                }
                Item::Box(_) => {}
                Item::Flow(key) => self.place_paragraph(id, key, origin, &inside, out),
            }
        }
        out[index].subtree_end = out.len();
    }

    fn place_paragraph(
        &self,
        parent: NodeId,
        key: tf::NodeId,
        origin: [f32; 2],
        parent_space: &Space,
        out: &mut Vec<Placed>,
    ) {
        let Some(Leaf::Text(p)) = self.tree.get_node_context(key) else {
            return;
        };
        let layout = self.tree.layout(key).unwrap();
        let width = layout.size.width;
        let mut y = origin[1] + layout.location.y;
        let align = self.nodes[&parent].style.word(P::TextAlign);
        for (line_index, line) in p.lines(width).iter().enumerate() {
            let scroll = self.nodes[&parent].offset[0];
            // Scrolling exposes the original run through the scrollport clip.
            let elide = line.ellipsis.as_deref().filter(|_| scroll == 0.);
            let dx = crate::paragraph::aligned_offset(align, line.rtl, width - line.width)
                + if line.rtl && line.width > width {
                    // Origin already subtracts the physical scroll offset. A
                    // positive inline offset moves overflowing RTL text right.
                    scroll + scroll.min(line.width - width)
                } else {
                    0.
                };
            let mut active = Vec::new();
            for (index, f) in line.fragments.iter().enumerate() {
                let id = p.sources[f.span].id;
                let x = origin[0] + layout.location.x + dx + f.x;
                let rect = Rect::new(x, y, f.run.advance[0], line.height);
                let rect = if self.nodes[&id].parent == Some(parent) {
                    active.clear();
                    rect
                } else {
                    self.inline_boxes(
                        inline::FragmentBox {
                            parent,
                            space: parent_space,
                            source: &p.sources[f.span],
                            fragment: f,
                            rect,
                            width,
                        },
                        &mut active,
                        out,
                    )
                };
                let x = rect.x;
                let baseline = rect.y + f.baseline;
                let mut marker = None;
                let glyph = match elide {
                    Some(e) if index == e.boundary => {
                        marker = e
                            .marker
                            .as_ref()
                            .map(|(run, mx)| Box::new((run.clone(), [x - f.x + mx, baseline])));
                        Some((e.run.clone(), [x - f.x + e.x, baseline]))
                    }
                    Some(e) if (index > e.boundary) != line.rtl => None,
                    _ => (!f.blank || self.nodes[&id].style.decorated)
                        .then(|| (f.run.clone(), [x, baseline])),
                };
                out.push(Placed {
                    id,
                    rect,
                    local: Affine::IDENTITY,
                    inline_box: false,
                    insets: None,
                    space: parent_space.clone(),
                    region: Region::new(rect, 0.),
                    overflow: None,
                    fragment: Some((key, line_index, index)),
                    glyph,
                    marker,
                    subtree_end: out.len() + 1,
                });
            }
            y += line.height;
        }
    }

    pub(crate) fn visible(&self, id: NodeId) -> bool {
        self.nodes
            .get(&id)
            .is_some_and(|n| n.style.word(P::Visibility) != Some("hidden"))
    }
    fn pointer_eligible(&self, id: NodeId) -> bool {
        self.visible(id) && self.nodes[&id].style.word(P::PointerEvents) != Some("none")
    }
    pub fn hit_test(&self, point: [f32; 2]) -> Option<NodeId> {
        self.hit_target(point).map(|(id, _)| id)
    }
    /// Scroll to a logical content offset, clamping each axis to its scrollable range.
    pub fn scroll_to(&mut self, id: NodeId, offset: [f32; 2]) -> bool {
        let Some(old) = self.scroll_offset(id) else {
            return false;
        };
        let changed = self.consume(id, &mut [offset[0] - old[0], offset[1] - old[1]]);
        if changed {
            self.place();
        }
        changed
    }
    // The caller must place the boxes or perform a layout after a change.
    // Virtual rows can be replaced before placement at the new offset.
    pub(crate) fn update_scroll_y(&mut self, id: NodeId, y: f32) -> Option<f32> {
        let node = self.nodes.get_mut(&id)?;
        let next = y.clamp(0., node.limit[1]);
        if !y.is_finite() || next == node.offset[1] {
            return None;
        }
        node.offset[1] = next;
        Some(next)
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
            if let Some(frame) = self.first_box(id) {
                let linear = frame.space.world.with_translation(kurbo::Vec2::ZERO);
                let local = linear.inverse() * kurbo::Point::new(delta[0].into(), delta[1].into());
                let mut remainder = [local.x as f32, local.y as f32];
                let orig = remainder;
                let allowed = [P::OverflowX, P::OverflowY]
                    .map(|p| matches!(self.nodes[&id].style.word(p), Some("scroll" | "auto")));
                for i in 0..2 {
                    if !allowed[i] {
                        remainder[i] = 0.;
                    }
                }
                changed |= self.consume(id, &mut remainder);
                for (i, behavior) in [P::OverscrollBehaviorX, P::OverscrollBehaviorY]
                    .into_iter()
                    .enumerate()
                {
                    let s = &self.nodes[&id].style;
                    if !allowed[i] {
                        remainder[i] = orig[i];
                    }
                    if (allowed[i]
                        || s.word([P::OverflowX, P::OverflowY][i].clone()) == Some("hidden"))
                        && matches!(s.word(behavior), Some("contain" | "none"))
                    {
                        remainder[i] = 0.;
                    }
                }
                if remainder == [0.; 2] {
                    break;
                }
                if remainder != orig {
                    let rest = linear * kurbo::Point::new(remainder[0].into(), remainder[1].into());
                    delta = [rest.x as f32, rest.y as f32];
                }
            }
            if self.modal == Some(id) || self.popup_open(id) {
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
        self.paint_controls(clear, mode, false, |_, _, _| {})
    }
    pub(crate) fn paint_controls(
        &self,
        clear: Color,
        mode: TextRenderMode,
        _controls: bool,
        mut paint: impl FnMut(NodeId, Rect, &mut Vec<PaintCommand>),
    ) -> DisplayList {
        #[cfg(feature = "canvas")]
        let mut paths = recording::Paths::default();
        #[cfg(feature = "canvas")]
        if _controls && let Some(scene) = self.recording.scene(clear) {
            return scene;
        }
        let mut commands = vec![PaintCommand::PushClip(Rect::new(
            0.,
            0.,
            self.viewport[0],
            self.viewport[1],
        ))];
        let mut layers = vec![];
        let mut shadows_through = 0;
        for (rank, step) in self.order.steps.iter().enumerate() {
            let index = match *step {
                stacking::Step::Open(index, kind) => {
                    let p = &self.placed[index];
                    let group = match kind {
                        stacking::Scope::Transform => CanvasGroup::Transform(p.local),
                        stacking::Scope::Opacity => CanvasGroup::Layer {
                            opacity: self.opacity(p.id),
                        },
                        stacking::Scope::Clip => CanvasGroup::Clip(p.overflow.unwrap().clip()),
                        stacking::Scope::Column(first) => {
                            CanvasGroup::Clip(self.column_clip(p, first).clip())
                        }
                    };
                    layers.push((commands.len(), group));
                    continue;
                }
                stacking::Step::Close => {
                    let (start, group) = layers.pop().unwrap();
                    #[cfg(feature = "canvas")]
                    paths.wrap(start, &group);
                    wrap_group(start, group, &mut commands);
                    continue;
                }
                stacking::Step::Backdrop => {
                    commands.push(PaintCommand::FillRect(
                        Rect::new(0., 0., self.viewport[0], self.viewport[1]),
                        Color([16, 25, 35, 140]),
                    ));
                    continue;
                }
                stacking::Step::AfterChildren(index) => {
                    if !self.visible(self.placed[index].id) {
                        continue;
                    }
                    self.paint_scrollbars(&self.placed[index], &mut commands);
                    self.paint_outline(&self.placed[index], &mut commands);
                    continue;
                }
                stacking::Step::Shadow(index) => {
                    let p = &self.placed[index];
                    if !self.visible(p.id) {
                        continue;
                    }
                    self.paint_shadows(p, false, &mut commands);
                    continue;
                }
                stacking::Step::Paint(index) => index,
            };
            let p = &self.placed[index];
            if !self.visible(p.id) || p.space.clip_bounds.is_empty() {
                continue;
            }
            let node = &self.nodes[&p.id];
            let rect = p.rect;
            let start = commands.len();
            Counter::PaintedNodes.at(p.id, 1);
            self.paint_background(p, &mut commands);
            self.paint_shadows(p, true, &mut commands);
            self.paint_edges(p, &mut commands);
            let content = || self.content_box(p.id, rect);
            match self.tree.get_node_context(node.key) {
                Some(Leaf::Custom(element, _)) => {
                    if let Some(element) = element.upgrade() {
                        let area = content();
                        let mut drawing = Vec::new();
                        element.paint([area.width, area.height], &mut drawing);
                        commands.push(PaintCommand::PushClip(area));
                        commands.push(PaintCommand::Group(
                            CanvasGroup::Transform(Affine::translate((
                                area.x.into(),
                                area.y.into(),
                            ))),
                            drawing.into(),
                        ));
                        commands.push(PaintCommand::PopClip);
                    }
                }
                Some(Leaf::Text(_)) => unreachable!("paragraphs use anonymous layout boxes"),
                Some(leaf @ (Leaf::Image(_) | Leaf::Icon(_))) => {
                    let area = content();
                    let natural = match leaf {
                        Leaf::Image(i) => i.size().map(|n| n as f32),
                        Leaf::Icon(i) => [i.bounds().width, i.bounds().height],
                        _ => unreachable!(),
                    };
                    let dest = geometry::object_rect(&node.style, area, natural);
                    let clip = dest.intersect(area) != dest;
                    if clip {
                        commands.push(PaintCommand::PushClip(area));
                    }
                    commands.push(match leaf {
                        Leaf::Image(i) => PaintCommand::DrawImage(dest, i.clone()),
                        Leaf::Icon(i) => {
                            PaintCommand::FillPath(dest, i.clone(), self.paint_color(p.id))
                        }
                        _ => unreachable!(),
                    });
                    if clip {
                        commands.push(PaintCommand::PopClip);
                    }
                }
                #[cfg(feature = "canvas")]
                Some(Leaf::Canvas(size)) => {
                    if let Some(drawing) = self.drawings.get(&p.id) {
                        let area = content();
                        let transform = Self::canvas_transform(&node.style, area, *size);
                        commands.push(PaintCommand::PushClip(area));
                        paths.record(p.id, commands.len());
                        commands.push(PaintCommand::Group(
                            CanvasGroup::Transform(transform),
                            drawing.clone(),
                        ));
                        commands.push(PaintCommand::PopClip);
                    }
                }
                None => {}
            }
            let highlight = self.paint_selection(p, &mut commands);
            if p.glyph.is_some() {
                if rank >= shadows_through && node.style.get(&P::TextShadow).is_some() {
                    let siblings = self.order.steps[rank..].iter().map_while(|s| match *s {
                        stacking::Step::Paint(i) if self.placed[i].id == p.id => {
                            Some(&self.placed[i])
                        }
                        _ => None,
                    });
                    shadows_through = rank + siblings.clone().count();
                    self.paint_text_shadows(
                        p.id,
                        siblings
                            .flat_map(|s| s.glyph.iter().chain(s.marker.as_deref()))
                            .map(|(r, b)| (r, *b)),
                        mode,
                        &mut commands,
                    );
                }
                for (run, baseline) in p.glyph.iter().chain(p.marker.as_deref()) {
                    self.paint_decoration(p.id, run, *baseline, &mut commands);
                    draw_text(
                        &mut commands,
                        run.clone(),
                        *baseline,
                        self.paint_color(p.id),
                        mode,
                        highlight,
                    );
                }
            }
            #[cfg(feature = "canvas")]
            let control_start = commands.len();
            paint(p.id, rect, &mut commands);
            #[cfg(feature = "canvas")]
            if _controls && control_start < commands.len() && self.recording.enabled() {
                paths.controls.insert(p.id, control_start..commands.len());
            }
            if p.region.radius > 0. && p.overflow != Some(p.region) {
                #[cfg(feature = "canvas")]
                paths.wrap(start, &CanvasGroup::Clip(p.region.clip()));
                wrap_group(start, CanvasGroup::Clip(p.region.clip()), &mut commands);
            }
        }
        commands.push(PaintCommand::PopClip);
        #[cfg(feature = "canvas")]
        if _controls {
            self.recording.store(&commands, paths);
        }
        DisplayList { clear, commands }
    }
}
fn wrap_group(start: usize, group: CanvasGroup, commands: &mut Vec<PaintCommand>) {
    if commands.len() == start {
        return;
    }
    if let CanvasGroup::Clip(ClipShape::Rect(r)) = group {
        commands.insert(start, PaintCommand::PushClip(r));
        commands.push(PaintCommand::PopClip);
    } else {
        let children = commands.split_off(start);
        commands.push(PaintCommand::Group(group, children.into()));
    }
}
fn flatten(doc: &Document, ids: &[NodeId], out: &mut Vec<NodeId>) {
    for &id in ids {
        let n = doc.node(id).unwrap();
        if n.is_fragment() {
            Counter::NodesVisited.at(id, 1);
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
