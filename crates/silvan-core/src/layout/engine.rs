//! Taffy's high-level tree owns topology, styles, leaf contexts and the dirty
//! cache. Its default layout view resolves every calc handle to zero, so supply
//! the layout traits here to resolve against the basis chosen by each algorithm.
use super::{ComputedStyle, Leaf, P, Value};
use silvan_schema::css::MAX_GRID_TRACKS;
use std::{
    cell::Cell,
    collections::HashMap,
    ops::{Deref, DerefMut},
};
use taffy::{
    compute::BlockContext,
    util::{MaybeMath, MaybeResolve, ResolveOrZero},
    *,
};

// A reserved, aligned Taffy calc handle, outside the stylesheet handle pool.
const COUNT_GAP: usize = 8;

struct BoundedGrid {
    node: NodeId,
    style: Style,
    count_gap: Cell<Option<f32>>,
}

pub(super) struct Engine {
    tree: TaffyTree<Leaf>,
    layouts: HashMap<NodeId, Layout>,
    grids: HashMap<NodeId, DetailedLayoutInfo>,
    bounded_grid: Option<Box<BoundedGrid>>,
    handles: HashMap<NodeId, HashMap<(P, usize), usize>>,
    expressions: HashMap<usize, (Value, bool)>,
    intrinsic: HashMap<usize, [f32; 2]>,
    next_handle: usize,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            tree: TaffyTree::new(),
            layouts: HashMap::new(),
            grids: HashMap::new(),
            bounded_grid: None,
            handles: HashMap::new(),
            expressions: HashMap::new(),
            intrinsic: HashMap::new(),
            next_handle: COUNT_GAP,
        }
    }
}
impl Deref for Engine {
    type Target = TaffyTree<Leaf>;
    fn deref(&self) -> &Self::Target {
        &self.tree
    }
}
impl DerefMut for Engine {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.tree
    }
}

// A concrete bound must stay definite even when the parent has auto
// height. Only fit-content with a nontrivial range needs a percentage basis.
fn intrinsic_value(handle: usize, value: &Value, sizes: Option<[f32; 2]>) -> LengthPercentageAuto {
    let Some([min, max]) = sizes else {
        return LengthPercentageAuto::auto();
    };
    match value.word() {
        Some("min-content") => LengthPercentageAuto::length(min),
        Some("fit-content") if min < max => {
            LengthPercentageAuto::calc(std::ptr::without_provenance(handle))
        }
        _ => LengthPercentageAuto::length(max),
    }
}

impl Engine {
    pub fn apply_calc(
        &mut self,
        node: NodeId,
        css: &ComputedStyle,
        style: &mut Style,
        mirror: f32,
    ) {
        if mirror == 0. && !css.has_layout_math && !self.handles.contains_key(&node) {
            return;
        }
        // The mirrored gutter is inside the padding edge. Undo the extra
        // border contribution to specified content-box widths at used size.
        let adjusted = |prop: &P| {
            if mirror > 0.
                && style.box_sizing == BoxSizing::ContentBox
                && matches!(prop, P::Width | P::MinWidth | P::MaxWidth)
                && let Some(value) = css.get(prop).filter(|v| v.word().is_none())
            {
                return Some(Value::Math(
                    silvan_schema::css::MathOp::Subtract,
                    vec![
                        value.clone(),
                        Value::Length(mirror, silvan_schema::css::Unit::Px),
                    ],
                ));
            }
            None
        };
        let mut old = self.handles.remove(&node).unwrap_or_default();
        let mut keep = HashMap::new();
        let mut assign = |p: P, index: usize, v: &Value, nonnegative: bool| {
            let key = (p, index);
            let handle = old.remove(&key).unwrap_or_else(|| {
                self.next_handle = self.next_handle.checked_add(8).unwrap();
                self.next_handle
            });
            if self
                .expressions
                .get(&handle)
                .is_none_or(|(prev, _)| prev != v)
            {
                self.expressions.insert(handle, (v.clone(), nonnegative));
                self.tree.mark_dirty(node).unwrap();
            }
            keep.insert(key, handle);
            std::ptr::without_provenance(handle)
        };
        for (prop, slot) in [
            (P::Width, &mut style.size.width),
            (P::Height, &mut style.size.height),
            (P::FlexBasis, &mut style.flex_basis),
        ] {
            if let Some(v @ (Value::Math(..) | Value::Calc { .. })) =
                adjusted(&prop).as_ref().or_else(|| css.get(&prop))
            {
                *slot = Dimension::calc(assign(prop, 0, v, true));
            }
        }
        for (prop, slot) in [
            (P::MinWidth, &mut style.min_size.width),
            (P::MinHeight, &mut style.min_size.height),
            (P::MaxWidth, &mut style.max_size.width),
            (P::MaxHeight, &mut style.max_size.height),
            (P::MarginLeft, &mut style.margin.left),
            (P::MarginRight, &mut style.margin.right),
            (P::MarginTop, &mut style.margin.top),
            (P::MarginBottom, &mut style.margin.bottom),
            (P::Left, &mut style.inset.left),
            (P::Right, &mut style.inset.right),
            (P::Top, &mut style.inset.top),
            (P::Bottom, &mut style.inset.bottom),
        ] {
            if css.word(P::Position) == Some("sticky")
                && matches!(prop, P::Left | P::Right | P::Top | P::Bottom)
            {
                continue;
            }
            if css.intrinsic_limits
                && matches!(
                    prop,
                    P::MinWidth | P::MaxWidth | P::MinHeight | P::MaxHeight
                )
                && let Some(v) = css.get(&prop)
                && matches!(
                    v.word(),
                    Some("min-content" | "max-content" | "fit-content")
                )
            {
                let handle = assign(prop, 0, v, true);
                *slot = intrinsic_value(
                    handle.addr(),
                    v,
                    self.intrinsic.get(&handle.addr()).copied(),
                );
                continue;
            }
            if let Some(v @ (Value::Math(..) | Value::Calc { .. })) =
                adjusted(&prop).as_ref().or_else(|| css.get(&prop))
            {
                let clamp = !matches!(
                    prop,
                    P::Left
                        | P::Right
                        | P::Top
                        | P::Bottom
                        | P::MarginLeft
                        | P::MarginRight
                        | P::MarginTop
                        | P::MarginBottom
                );
                *slot = LengthPercentageAuto::calc(assign(prop, 0, v, clamp));
            }
        }
        for (prop, slot) in [
            (P::PaddingLeft, &mut style.padding.left),
            (P::PaddingRight, &mut style.padding.right),
            (P::PaddingTop, &mut style.padding.top),
            (P::PaddingBottom, &mut style.padding.bottom),
            (P::RowGap, &mut style.gap.height),
            (P::ColumnGap, &mut style.gap.width),
        ] {
            if let Some(v @ (Value::Math(..) | Value::Calc { .. })) = css.get(&prop) {
                *slot = LengthPercentage::calc(assign(prop, 0, v, true));
            }
        }
        let mut resolve_track = |prop: &P, i: usize, v: &Value, track: &mut TrackSizingFunction| {
            if matches!(v, Value::Math(..) | Value::Calc { .. }) {
                let dim = LengthPercentage::calc(assign(prop.clone(), 3 * i, v, true));
                *track = taffy::style_helpers::minmax(dim.into(), dim.into());
            } else if let Value::Function(_, xs) = v {
                for (side, breadth) in [(1, &xs[0]), (2, &xs[2])] {
                    if matches!(breadth, Value::Math(..) | Value::Calc { .. }) {
                        let dim = LengthPercentage::calc(assign(
                            prop.clone(),
                            3 * i + side,
                            breadth,
                            true,
                        ));
                        if side == 1 {
                            track.min = dim.into()
                        } else {
                            track.max = dim.into()
                        }
                    }
                }
            }
        };
        for (prop, tracks) in [
            (P::GridTemplateRows, &mut style.grid_template_rows),
            (P::GridTemplateColumns, &mut style.grid_template_columns),
        ] {
            if let Some(Value::List(xs)) = css.get(&prop) {
                for (i, (v, slot)) in xs.iter().zip(tracks).enumerate() {
                    if let GridTemplateComponent::Single(track) = slot {
                        resolve_track(&prop, i, v, track);
                    }
                }
            }
        }
        for (prop, tracks) in [
            (P::GridAutoRows, &mut style.grid_auto_rows),
            (P::GridAutoColumns, &mut style.grid_auto_columns),
        ] {
            if let Some(Value::List(xs)) = css.get(&prop) {
                for (i, (v, track)) in xs.iter().zip(tracks).enumerate() {
                    resolve_track(&prop, i, v, track);
                }
            }
        }
        for h in old.values() {
            self.expressions.remove(h);
            self.intrinsic.remove(h);
        }
        if !keep.is_empty() {
            self.handles.insert(node, keep);
        }
    }
    /// Taffy takes lengths for min/max constraints. Measure the projected
    /// subtree without its own limits, then retain both contributions so
    /// fit-content can use the actual containing block on each resize.
    pub fn measure_limits(&mut self, node: NodeId, css: &ComputedStyle) {
        if !self.dirty(node).unwrap() {
            return;
        }
        let mut original = self.style(node).unwrap().clone();
        let mut probe = original.clone();
        probe.min_size = Size::auto();
        probe.max_size = Size::auto();
        let content_box = original.box_sizing == BoxSizing::ContentBox;
        let resolve = |h, b| self.resolve_calc_value(h, b);
        let inset = original.padding.resolve_or_zero(None, resolve)
            + original.border.resolve_or_zero(None, resolve);
        let extras = if content_box {
            [inset.horizontal_axis_sum(), inset.vertical_axis_sum()]
        } else {
            [0.; 2]
        };
        for (axis, props) in [[P::MinWidth, P::MaxWidth], [P::MinHeight, P::MaxHeight]]
            .into_iter()
            .enumerate()
        {
            let handles = props
                .into_iter()
                .filter(|p| {
                    matches!(
                        css.word(p.clone()),
                        Some("min-content" | "max-content" | "fit-content")
                    )
                })
                .map(|p| (self.handles[&node][&(p.clone(), 0)], p))
                .collect::<Vec<_>>();
            if handles.is_empty() {
                continue;
            }
            probe.size = original.size;
            if axis == 0 {
                probe.size.width = Dimension::auto()
            } else {
                probe.size.height = Dimension::auto()
            }
            self.set_style(node, probe.clone()).unwrap();
            let mut sizes = [AvailableSpace::MinContent, AvailableSpace::MaxContent].map(|space| {
                let size = self
                    .child_layout(
                        node,
                        LayoutInput {
                            known_dimensions: Size::NONE,
                            known_dimensions_are_definite: Size {
                                width: true,
                                height: true,
                            },
                            parent_size: Size::NONE,
                            available_space: Size {
                                width: if axis == 0 {
                                    space
                                } else {
                                    AvailableSpace::MaxContent
                                },
                                height: space,
                            },
                            sizing_mode: SizingMode::InherentSize,
                            axis: RequestedAxis::Both,
                            run_mode: RunMode::ComputeSize,
                            vertical_margins_are_collapsible: Line {
                                start: false,
                                end: false,
                            },
                        },
                        None,
                    )
                    .size;
                ([size.width, size.height][axis] - extras[axis]).max(0.)
            });
            sizes[1] = sizes[1].max(sizes[0]);
            for (handle, prop) in handles {
                let slot = match prop {
                    P::MinWidth => &mut original.min_size.width,
                    P::MaxWidth => &mut original.max_size.width,
                    P::MinHeight => &mut original.min_size.height,
                    P::MaxHeight => &mut original.max_size.height,
                    _ => unreachable!(),
                };
                *slot = intrinsic_value(handle, css.get(&prop).unwrap(), Some(sizes));
                self.intrinsic.insert(handle, sizes);
            }
        }
        self.set_style(node, original).unwrap();
    }
    pub fn remove(&mut self, node: NodeId) -> tree::TaffyResult<NodeId> {
        self.layouts.remove(&node);
        self.grids.remove(&node);
        if let Some(handles) = self.handles.remove(&node) {
            for h in handles.values() {
                self.expressions.remove(h);
                self.intrinsic.remove(h);
            }
        }
        self.tree.remove(node)
    }
    pub fn layout(&self, node: NodeId) -> tree::TaffyResult<&Layout> {
        self.layouts
            .get(&node)
            .map_or_else(|| self.tree.layout(node), Ok)
    }
    pub fn compute(&mut self, root: NodeId, viewport: [f32; 2]) {
        compute_root_layout(
            self,
            root,
            Size {
                width: AvailableSpace::Definite(viewport[0]),
                height: AvailableSpace::Definite(viewport[1]),
            },
        );
    }
    // Taffy permits 10,000 explicit tracks. Restrict automatic repetition
    // before placement, including empty columns addressed by negative lines.
    // Keep a fixed minimum during intrinsic measurement (no percentage basis).
    fn bound_auto_columns(&self, node: NodeId, input: &LayoutInput) -> Option<BoundedGrid> {
        let style = self.style(node).unwrap();
        let [GridTemplateComponent::Repeat(repeat)] = style.grid_template_columns.as_slice() else {
            return None;
        };
        let resolve = |handle, basis| self.resolve_calc_value(handle, basis);
        let minimum = repeat.tracks[0].min.definite_value(None, resolve)?;
        let parent = input.parent_size;
        let inset = (style.padding.resolve_or_zero(parent.width, resolve)
            + style.border.resolve_or_zero(parent.width, resolve))
        .horizontal_axis_sum();
        let extra = if style.box_sizing == BoxSizing::ContentBox {
            inset
        } else {
            0.
        };
        // Match Taffy's precedence for the definite size used for repetition.
        let resolve_width = |size: Size<Option<f32>>| {
            size.maybe_apply_aspect_ratio(style.aspect_ratio)
                .width
                .map(|width| width + extra)
        };
        let min = resolve_width(style.min_size.maybe_resolve(parent, resolve));
        let max = resolve_width(style.max_size.maybe_resolve(parent, resolve));
        let preferred = input.known_dimensions.width.or_else(|| {
            if input.sizing_mode == SizingMode::InherentSize {
                resolve_width(style.size.maybe_resolve(parent, resolve))
            } else {
                None
            }
        });
        let gutter = if style.overflow.y == Overflow::Scroll {
            style.scrollbar_width
        } else {
            0.
        };
        let outer = preferred.or(max).or(min).maybe_clamp(min, max)?;
        let width = outer.max(inset) - (inset + gutter);
        let gap = style.gap.width.resolve_or_zero(Some(width), resolve);
        let limit = MAX_GRID_TRACKS as f32;
        let min_only = preferred.is_none() && max.is_none();
        let additional = (width - minimum) / (minimum + gap);
        let extra_columns = if min_only {
            additional.ceil()
        } else {
            additional.floor()
        };
        if extra_columns < limit || extra_columns.is_nan() {
            return None;
        }
        let mut bounded = style.clone();
        let GridTemplateComponent::Repeat(columns) = &mut bounded.grid_template_columns[0] else {
            unreachable!()
        };
        let count_gap = if columns.count == RepetitionCount::AutoFill {
            columns.count = RepetitionCount::Count(MAX_GRID_TRACKS as u16);
            None
        } else {
            // Taffy 0.15 resolves the column gap once to count repetitions,
            // then again to size the occupied tracks. Limit only the count.
            // The first column has no preceding gap. Aim halfway into the
            // rounding interval for the remaining columns (min-only rounds up).
            let additional = if min_only { limit - 1.5 } else { limit - 0.5 };
            bounded.gap.width = LengthPercentage::calc(std::ptr::without_provenance(COUNT_GAP));
            Some((width - minimum) / additional - minimum)
        };
        Some(BoundedGrid {
            node,
            style: bounded,
            count_gap: Cell::new(count_gap),
        })
    }

    fn child_layout(
        &mut self,
        node: NodeId,
        input: LayoutInput,
        block: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        if input.run_mode == RunMode::PerformHiddenLayout {
            return compute_hidden_layout(self, node);
        }
        compute_cached_layout(self, node, input, |tree, node, input| {
            let display = tree.style(node).unwrap().display;
            let mut output = match (display, tree.child_count(node) > 0) {
                (Display::None, _) => compute_hidden_layout(tree, node),
                (Display::Block, true) => compute_block_layout(tree, node, input, block),
                (Display::FlowRoot, true) => compute_block_layout(tree, node, input, None),
                (Display::Flex, true) => compute_flexbox_layout(tree, node, input),
                (Display::Grid, true) => {
                    if let Some(grid) = tree.bound_auto_columns(node, &input) {
                        // Scope the override to this layout input, including nested grids.
                        let previous = tree.bounded_grid.replace(Box::new(grid));
                        let out = compute_grid_layout(tree, node, input);
                        tree.bounded_grid = previous;
                        out
                    } else {
                        compute_grid_layout(tree, node, input)
                    }
                }
                (_, false) => {
                    let leaf = tree.get_node_context(node);
                    let style = tree.style(node).unwrap();
                    let resolve = |handle, basis| tree.resolve_calc_value(handle, basis);
                    let inset = if matches!(leaf, Some(Leaf::Custom(..))) {
                        style
                            .padding
                            .resolve_or_zero(input.parent_size.width, resolve)
                            + style
                                .border
                                .resolve_or_zero(input.parent_size.width, resolve)
                    } else {
                        Rect::ZERO
                    };
                    let content_width = |width: f32| (width - inset.horizontal_axis_sum()).max(0.);
                    let content_height = |height: f32| (height - inset.vertical_axis_sum()).max(0.);
                    let mut out = compute_leaf_layout(input, style, resolve, |known, space| {
                        leaf.map_or(Size::ZERO, |l| {
                            l.measure(
                                Size {
                                    width: known.width.map(content_width),
                                    height: known.height.map(content_height),
                                },
                                space,
                            )
                        })
                    });
                    if let Some(Leaf::Text(p)) = leaf {
                        (out.baselines.first, out.baselines.last) = p.baselines(out.size.width);
                    }
                    if let Some(Leaf::Custom(element, _)) = leaf
                        && let Some(e) = element.upgrade()
                    {
                        let baseline = e
                            .baseline([
                                content_width(out.size.width),
                                content_height(out.size.height),
                            ])
                            .map(|y| y + inset.top);
                        out.baselines.first = baseline;
                        out.baselines.last = baseline;
                    }
                    out
                }
            };
            if input.run_mode == RunMode::PerformLayout {
                compute_oof_layout(tree, node, &mut output);
            }
            output
        })
    }
}
impl TraversePartialTree for Engine {
    type ChildIter<'a> = <TaffyTree<Leaf> as TraversePartialTree>::ChildIter<'a>;
    fn child_ids(&self, node: NodeId) -> Self::ChildIter<'_> {
        self.tree.child_ids(node)
    }
    fn child_count(&self, node: NodeId) -> usize {
        self.tree.child_count(node)
    }
    fn get_child_id(&self, node: NodeId, index: usize) -> NodeId {
        self.tree.get_child_id(node, index)
    }
}
impl CacheTree for Engine {
    fn cache_get(&mut self, node: NodeId, input: &LayoutInput) -> Option<LayoutOutput> {
        self.tree.cache_get(node, input)
    }
    fn cache_store(&mut self, node: NodeId, input: &LayoutInput, out: LayoutOutput) {
        self.tree.cache_store(node, input, out);
    }
    fn cache_clear(&mut self, node: NodeId) {
        self.tree.cache_clear(node);
    }
}
impl LayoutPartialTree for Engine {
    type CustomIdent = String;
    type CoreContainerStyle<'a> = &'a Style;
    fn get_core_container_style(&self, node: NodeId) -> &Style {
        self.style(node).unwrap()
    }
    fn set_unrounded_layout(&mut self, node: NodeId, layout: &Layout) {
        self.layouts.insert(node, *layout);
    }
    fn resolve_calc_value(&self, handle: *const (), basis: f32) -> f32 {
        if handle.addr() == COUNT_GAP {
            let grid = self.bounded_grid.as_ref().unwrap();
            return grid.count_gap.take().unwrap_or_else(|| {
                let gap = self.style(grid.node).unwrap().gap.width;
                gap.resolve_or_zero(Some(basis), |h, b| self.resolve_calc_value(h, b))
            });
        }
        let (expr, positive) = &self.expressions[&handle.addr()];
        if expr.word() == Some("fit-content") {
            let [min, max] = self.intrinsic[&handle.addr()];
            return basis.clamp(min, max);
        }
        let result = expr.resolve_length(basis);
        if *positive { result.max(0.) } else { result }
    }
    fn compute_child_layout(&mut self, node: NodeId, input: LayoutInput) -> LayoutOutput {
        self.child_layout(node, input, None)
    }
}
impl LayoutContainingBlock for Engine {
    type OofItemStyle<'a> = &'a Style;
    fn get_oof_item_style(&self, node: NodeId) -> &Style {
        self.style(node).unwrap()
    }
    // Silvan keeps fractional layouts and paints from its fragment tree. These
    // lists are only consumed by Taffy's optional rounding traversal.
    fn clear_hoisted_children(&mut self, _: NodeId) {}
    fn add_hoisted_children(&mut self, _: NodeId, _: &[NodeId]) {}
    fn get_detailed_layout_info(&self, node: NodeId) -> &DetailedLayoutInfo {
        self.grids.get(&node).unwrap_or(&DetailedLayoutInfo::None)
    }
}
impl LayoutBlockContainer for Engine {
    type BlockContainerStyle<'a> = &'a Style;
    type BlockItemStyle<'a> = &'a Style;
    fn get_block_container_style(&self, node: NodeId) -> &Style {
        self.style(node).unwrap()
    }
    fn get_block_child_style(&self, node: NodeId) -> &Style {
        self.style(node).unwrap()
    }
    fn compute_block_child_layout(
        &mut self,
        node: NodeId,
        input: LayoutInput,
        block: Option<&mut BlockContext<'_>>,
    ) -> LayoutOutput {
        self.child_layout(node, input, block)
    }
}
impl LayoutFlexboxContainer for Engine {
    type FlexboxContainerStyle<'a> = &'a Style;
    type FlexboxItemStyle<'a> = &'a Style;
    fn get_flexbox_container_style(&self, node: NodeId) -> &Style {
        self.style(node).unwrap()
    }
    fn get_flexbox_child_style(&self, node: NodeId) -> &Style {
        self.style(node).unwrap()
    }
}
impl LayoutGridContainer for Engine {
    type GridContainerStyle<'a> = &'a Style;
    type GridItemStyle<'a> = &'a Style;
    fn get_grid_container_style(&self, node: NodeId) -> &Style {
        if let Some(grid) = self.bounded_grid.as_deref()
            && grid.node == node
        {
            return &grid.style;
        }
        self.style(node).unwrap()
    }
    fn get_grid_child_style(&self, node: NodeId) -> &Style {
        self.style(node).unwrap()
    }
    fn set_detailed_grid_info(&mut self, node: NodeId, info: DetailedGridInfo) {
        self.grids
            .insert(node, DetailedLayoutInfo::Grid(Box::new(info)));
    }
}
