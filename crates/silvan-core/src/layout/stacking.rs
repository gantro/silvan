use super::*;

/// Each context sorts its participants in stable tree order. The geometric parent
/// chain stays intact when an ordinary wrapper's children participate higher up.
#[derive(Default)]
pub(super) struct Order {
    #[cfg(feature = "accessibility")]
    pub ranks: HashMap<NodeId, usize>,
    pub steps: Vec<Step>,
}
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    Transform,
    Opacity,
    Clip,
    Column(bool),
}
pub(super) enum Step {
    Open(usize, Scope),
    Close,
    Backdrop,
    Shadow(usize),
    AfterChildren(usize),
    Paint(usize),
}

impl Order {
    pub fn new(tree: &LayoutTree<'_>, boxes: &[Placed]) -> Self {
        let mut order = Self {
            steps: Vec::with_capacity(boxes.len()),
            #[cfg(feature = "accessibility")]
            ranks: HashMap::with_capacity(boxes.len()),
        };
        let mut indices = Vec::with_capacity(boxes.len());
        let mut translucent = Vec::with_capacity(boxes.len());
        let mut path = Vec::<usize>::new();
        let mut parents = Vec::with_capacity(boxes.len());
        let mut members = vec![Vec::new(); boxes.len()];
        let mut contexts = Vec::with_capacity(boxes.len());
        let mut roots = vec![];
        let mut positioned_flow = Vec::with_capacity(boxes.len());
        for (i, p) in boxes.iter().enumerate() {
            while path.last().is_some_and(|&n| boxes[n].subtree_end <= i) {
                path.pop();
            }
            let parent = path.last().copied();
            parents.push(parent);
            let style = &tree.nodes[&p.id].style;
            let positioned = matches!(
                style.word(P::Position),
                Some("absolute" | "relative" | "sticky" | "fixed")
            );
            let flex_or_grid = parent.is_some_and(|j| {
                matches!(
                    tree.nodes[&boxes[j].id].style.word(P::Display),
                    Some("flex" | "inline-flex" | "grid")
                )
            });
            let level = (positioned || flex_or_grid)
                .then(|| style.get(&P::ZIndex).and_then(Value::number))
                .flatten();
            translucent.push(tree.opacity(p.id) < 1.);
            let context = matches!(style.word(P::Position), Some("sticky" | "fixed"))
                || level.is_some()
                || (!p.inline_box && matches!(style.get(&P::Transform), Some(Value::List(_))))
                || p.local != Affine::IDENTITY
                || translucent[i];
            #[cfg(any(feature = "animations", feature = "canvas"))]
            let context = context || tree.timeline.establishes_context(p.id, !p.inline_box);
            let in_positioned_flow = positioned || parent.is_some_and(|j| positioned_flow[j]);
            positioned_flow.push(parent.is_some() && !context && in_positioned_flow);
            if let Some(parent) = parent {
                let owner: usize = contexts[parent];
                let z = level.unwrap_or(0.) as i32;
                let phase = if z < 0 {
                    0
                } else if z > 0 {
                    3
                } else if context || in_positioned_flow {
                    2
                } else {
                    1
                };
                members[owner].push(((phase, z), i));
                contexts.push(if context { i } else { owner });
            } else {
                contexts.push(i);
                roots.push(i);
            }
            path.push(i);
        }
        fn flatten(i: usize, members: &mut [Vec<((u8, i32), usize)>], order: &mut Vec<usize>) {
            order.push(i);
            let mut children = std::mem::take(&mut members[i]);
            children.sort_by_key(|entry| entry.0);
            for (_, child) in children {
                flatten(child, members, order);
            }
        }
        for i in roots {
            flatten(i, &mut members, &mut indices);
        }

        #[cfg(feature = "accessibility")]
        for (rank, &i) in indices.iter().enumerate() {
            order.ranks.entry(boxes[i].id).or_insert(rank);
        }

        // Effects are atomic within a context. An overflow clip on an ordinary
        // ancestor can close and reopen when another participant paints between its children.
        let mut active = vec![];
        let mut desired = vec![];
        // Paint each scrollbar after its last participating descendant, within
        // the owner's transform and opacity but outside the scrollport clip.
        let mut bars_after = HashMap::<usize, Vec<usize>>::new();
        if tree.scrollbar_width > 0.
            || boxes.iter().any(|b| {
                tree.nodes[&b.id]
                    .style
                    .word(P::OutlineStyle)
                    .is_some_and(|s| s != "none")
            })
        {
            let mut last = vec![0; boxes.len()];
            for (rank, &i) in indices.iter().enumerate() {
                last[i] = rank;
            }
            for i in (0..boxes.len()).rev() {
                if let Some(parent) = parents[i] {
                    last[parent] = last[parent].max(last[i]);
                }
                if (tree.scrollbar_width > 0. && tree.visible_bars(boxes[i].id).contains(&true))
                    || tree.nodes[&boxes[i].id]
                        .style
                        .word(P::OutlineStyle)
                        .is_some_and(|s| s != "none")
                {
                    bars_after.entry(last[i]).or_default().push(i);
                }
            }
        }
        let visits = indices.iter().enumerate().flat_map(|(rank, &i)| {
            std::iter::once((i, false)).chain(
                bars_after
                    .get(&rank)
                    .into_iter()
                    .flatten()
                    .map(|&j| (j, true)),
            )
        });
        for (i, bars) in visits {
            path.clear();
            path.extend(std::iter::successors(Some(i), |&n| parents[n]));
            desired.clear();
            let mut escape = false;
            let mut omit = vec![];
            if !tree.fixed_keys.is_empty() {
                for &j in &path {
                    let style = &tree.nodes[&boxes[j].id].style;
                    if matches!(style.get(&P::Transform), Some(Value::List(_))) {
                        escape = false;
                    }
                    if escape && boxes[j].overflow.is_some() {
                        omit.push(j);
                    }
                    if style.word(P::Position) == Some("fixed") {
                        escape = true;
                    }
                }
            }
            for &j in path.iter().rev() {
                let p = &boxes[j];
                if let Some(parent) = parents[j]
                    && let Some(row) = tree.pinned_rows.get(&boxes[parent].id)
                    && !omit.contains(&parent)
                {
                    desired.push((parent, Scope::Column(row.first == p.id)));
                }
                if p.local != Affine::IDENTITY {
                    desired.push((j, Scope::Transform));
                }
                if translucent[j] {
                    desired.push((j, Scope::Opacity));
                }
                if j != i && p.overflow.is_some() && !omit.contains(&j) {
                    desired.push((j, Scope::Clip));
                }
            }
            let common = desired
                .iter()
                .zip(&active)
                .take_while(|(a, b)| a == b)
                .count();
            order
                .steps
                .extend((common..active.len()).map(|_| Step::Close));
            if !bars && tree.modal == Some(boxes[i].id) {
                order.steps.push(Step::Backdrop);
            }
            order
                .steps
                .extend(desired[common..].iter().map(|&(j, k)| Step::Open(j, k)));
            active.clone_from(&desired);
            if bars {
                order.steps.push(Step::AfterChildren(i));
                continue;
            }
            if matches!(
                tree.nodes[&boxes[i].id].style.get(&P::BoxShadow),
                Some(Value::List(_) | Value::Layers(_))
            ) {
                order.steps.push(Step::Shadow(i));
            }
            if boxes[i].region.radius > 0. && boxes[i].overflow == Some(boxes[i].region) {
                active.push((i, Scope::Clip));
                order.steps.push(Step::Open(i, Scope::Clip));
            }
            order.steps.push(Step::Paint(i));
        }
        order.steps.extend(active.iter().map(|_| Step::Close));
        order
    }
}
