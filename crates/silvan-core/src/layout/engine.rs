//! Taffy's high-level tree owns topology, styles, leaf contexts and the dirty
//! cache. Its default layout view resolves every calc handle to zero, so supply
//! the layout traits here to resolve against the basis chosen by each algorithm.
use super::{ComputedStyle, Leaf, P, Value};
use std::{
    collections::HashMap,
    ops::{Deref, DerefMut},
};
use taffy::{compute::BlockContext, util::ResolveOrZero, *};

pub(super) struct Engine {
    tree: TaffyTree<Leaf>,
    layouts: HashMap<NodeId, Layout>,
    grids: HashMap<NodeId, DetailedLayoutInfo>,
    handles: HashMap<NodeId, HashMap<(P, usize), usize>>,
    expressions: HashMap<usize, (Value, bool)>,
    next_handle: usize,
}

impl Default for Engine {
    fn default() -> Self {
        Self {
            tree: TaffyTree::new(),
            layouts: HashMap::new(),
            grids: HashMap::new(),
            handles: HashMap::new(),
            expressions: HashMap::new(),
            next_handle: 0,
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

impl Engine {
    pub fn apply_calc(&mut self, node: NodeId, css: &ComputedStyle, style: &mut Style) {
        if !css.has_layout_math && !self.handles.contains_key(&node) {
            return;
        }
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
            if let Some(v @ (Value::Math(..) | Value::Calc { .. })) = css.get(&prop) {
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
            if let Some(v @ (Value::Math(..) | Value::Calc { .. })) = css.get(&prop) {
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
        for (prop, tracks) in [
            (P::GridTemplateRows, &mut style.grid_template_rows),
            (P::GridTemplateColumns, &mut style.grid_template_columns),
        ] {
            if let Some(Value::List(xs)) = css.get(&prop) {
                for (i, (v, slot)) in xs.iter().zip(tracks.iter_mut()).enumerate() {
                    if matches!(v, Value::Math(..) | Value::Calc { .. }) {
                        let dim = LengthPercentage::calc(assign(prop.clone(), 3 * i, v, true));
                        *slot = taffy::style_helpers::minmax(dim.into(), dim.into());
                    } else if let Value::Function(_, xs) = v
                        && let GridTemplateComponent::Single(track) = slot
                    {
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
                }
            }
        }
        for h in old.values() {
            self.expressions.remove(h);
        }
        if !keep.is_empty() {
            self.handles.insert(node, keep);
        }
    }
    pub fn remove(&mut self, node: NodeId) -> tree::TaffyResult<NodeId> {
        self.layouts.remove(&node);
        self.grids.remove(&node);
        if let Some(handles) = self.handles.remove(&node) {
            for h in handles.values() {
                self.expressions.remove(h);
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
                (Display::Grid, true) => compute_grid_layout(tree, node, input),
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
        let (expr, positive) = &self.expressions[&handle.addr()];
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
