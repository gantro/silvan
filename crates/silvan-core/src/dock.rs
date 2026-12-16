//! Logical workspace geometry and versioned application-owned layout data.
//! Node zero is the root. Every other node has exactly one incoming edge.
use silvan_schema::Rect;
use std::collections::{HashMap, HashSet};
mod controller;
mod documents;
mod snapshot;
#[cfg(test)]
mod tests;
pub use controller::{Detach, Dock, DockOwner};
pub use documents::{CloseDecision, Documents, SaveOutcome, SaveTicket, ViewState};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PanelId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ViewId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DocumentId(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct DockWindowId(pub u64);

#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub id: PanelId,
    pub title: String,
    /// Minimum usable content size, excluding the tab strip.
    pub minimum: [f32; 2],
}
impl Panel {
    pub fn new(id: PanelId, title: impl Into<String>, minimum: [f32; 2]) -> Self {
        Self {
            id,
            title: title.into(),
            minimum,
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    Horizontal,
    Vertical,
}
impl Axis {
    pub fn index(self) -> usize {
        if self == Self::Horizontal { 0 } else { 1 }
    }
    fn length(self, r: Rect) -> f32 {
        [r.width, r.height][self.index()]
    }
    fn start(self, r: Rect) -> f32 {
        [r.x, r.y][self.index()]
    }
    fn slice(self, mut r: Rect, start: f32, length: f32) -> Rect {
        if self == Self::Horizontal {
            r.x += start;
            r.width = length;
        } else {
            r.y += start;
            r.height = length;
        }
        r
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum DockNode {
    Split {
        axis: Axis,
        ratio: f32,
        first: usize,
        second: usize,
    },
    /// Empty groups are stable drop targets and return addresses for floating panels.
    Tabs { panels: Vec<PanelId>, active: usize },
}
impl DockNode {
    pub fn tabs(panels: impl Into<Vec<PanelId>>) -> Self {
        Self::Tabs {
            panels: panels.into(),
            active: 0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorkArea {
    pub monitor: u64,
    /// Available logical desktop bounds. Origins may be negative.
    pub bounds: Rect,
    pub scale: f64,
}
impl WorkArea {
    pub fn physical_size(&self, bounds: Rect) -> [u32; 2] {
        [bounds.width, bounds.height].map(|v| (v as f64 * self.scale).round().max(1.) as u32)
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockSlot {
    pub panel: PanelId,
    pub group: usize,
    pub index: usize,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FloatingPanel {
    pub home: DockSlot,
    pub window: DockWindowId,
    pub monitor: u64,
    pub bounds: Rect,
}
#[derive(Clone, Debug, PartialEq)]
pub struct DockLayout {
    pub nodes: Vec<DockNode>,
    pub floating: Vec<FloatingPanel>,
    pub closed: Vec<DockSlot>,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DockError {
    InvalidSnapshot,
    Version,
    InvalidBounds,
    InvalidRatio,
    BadTree,
    InvalidGroup,
    DuplicatePanel(PanelId),
    UnknownPanel(PanelId),
    DuplicateWindow,
    MissingPanel(PanelId),
    LastPanel,
    StaleTransfer,
    InvalidDisplay,
    Busy,
}
impl std::fmt::Display for DockError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "workspace layout error ({self:?})")
    }
}
impl std::error::Error for DockError {}

pub const DIVIDER: f32 = 6.;
pub const TAB_HEIGHT: f32 = 30.;
const MAX: usize = 4096;
fn valid_rect(r: Rect) -> bool {
    !r.is_empty()
        && [r.x, r.y, r.width, r.height]
            .iter()
            .all(|v| v.is_finite() && v.abs() <= 1_000_000.)
}
type Catalog = HashMap<PanelId, Panel>;

#[derive(Clone, Copy, Debug)]
pub struct TabPlacement {
    pub group: usize,
    pub tab: Rect,
    pub content: Option<Rect>,
}
#[derive(Clone, Copy, Debug)]
pub struct Divider {
    pub axis: Axis,
    pub bounds: Rect,
    pub parent: Rect,
    pub min: f32,
    pub max: f32,
}
#[derive(Clone, Debug, Default)]
pub struct DockFrame {
    pub groups: Vec<(usize, Rect)>,
    pub panels: HashMap<PanelId, TabPlacement>,
    pub dividers: Vec<(usize, Divider)>,
}
impl DockFrame {
    pub fn divider(&self, node: usize) -> Option<Divider> {
        self.dividers
            .iter()
            .find_map(|(n, d)| (*n == node).then_some(*d))
    }
}

impl DockLayout {
    pub fn new(nodes: Vec<DockNode>) -> Self {
        Self {
            nodes,
            floating: vec![],
            closed: vec![],
        }
    }
    pub fn slot(&self, panel: PanelId) -> Option<DockSlot> {
        self.nodes.iter().enumerate().find_map(|(group, node)| {
            let DockNode::Tabs { panels, .. } = node else {
                return None;
            };
            Some(DockSlot {
                panel,
                group,
                index: panels.iter().position(|id| *id == panel)?,
            })
        })
    }
    pub fn docked(&self) -> Vec<PanelId> {
        self.nodes
            .iter()
            .filter_map(|n| {
                if let DockNode::Tabs { panels, .. } = n {
                    Some(panels.as_slice())
                } else {
                    None
                }
            })
            .flatten()
            .copied()
            .collect()
    }
    fn remove(&mut self, panel: PanelId) -> Result<DockSlot, DockError> {
        let slot = self.slot(panel).ok_or(DockError::UnknownPanel(panel))?;
        if let DockNode::Tabs { panels, active } = &mut self.nodes[slot.group] {
            panels.remove(slot.index);
            if *active > slot.index {
                *active -= 1;
            }
            *active = (*active).min(panels.len().saturating_sub(1));
        }
        Ok(slot)
    }
    fn insert(&mut self, slot: DockSlot) -> Result<(), DockError> {
        let Some(DockNode::Tabs { panels, active }) = self.nodes.get_mut(slot.group) else {
            return Err(DockError::InvalidGroup);
        };
        *active = slot.index.min(panels.len());
        panels.insert(*active, slot.panel);
        Ok(())
    }

    fn validate(&self, catalog: &Catalog) -> Result<(), DockError> {
        if self.nodes.is_empty() || self.nodes.len() > MAX {
            return Err(DockError::BadTree);
        }
        let mut seen = HashSet::new();
        let mut visit = |id: PanelId| {
            if !catalog.contains_key(&id) {
                Err(DockError::UnknownPanel(id))
            } else if !seen.insert(id) {
                Err(DockError::DuplicatePanel(id))
            } else {
                Ok(())
            }
        };
        let mut todo = vec![(0, 0)];
        let mut reachable = HashSet::new();
        let mut visible = false;
        while let Some((i, depth)) = todo.pop() {
            if depth > 64 || !reachable.insert(i) {
                return Err(DockError::BadTree);
            }
            match self.nodes.get(i).ok_or(DockError::BadTree)? {
                DockNode::Tabs { panels, active } => {
                    if *active >= panels.len().max(1) {
                        return Err(DockError::InvalidGroup);
                    }
                    visible |= !panels.is_empty();
                    for &id in panels {
                        visit(id)?;
                    }
                }
                &DockNode::Split {
                    ratio,
                    first,
                    second,
                    ..
                } => {
                    if !(ratio > 0. && ratio < 1.) {
                        return Err(DockError::InvalidRatio);
                    }
                    todo.extend([(first, depth + 1), (second, depth + 1)]);
                }
            }
        }
        if reachable.len() != self.nodes.len() {
            return Err(DockError::BadTree);
        }
        let mut windows = HashSet::new();
        for f in &self.floating {
            if !windows.insert(f.window) {
                return Err(DockError::DuplicateWindow);
            }
            if !valid_rect(f.bounds) {
                return Err(DockError::InvalidBounds);
            }
        }
        for slot in self
            .closed
            .iter()
            .chain(self.floating.iter().map(|f| &f.home))
        {
            if !matches!(self.nodes.get(slot.group), Some(DockNode::Tabs { .. }))
                || slot.index >= catalog.len()
            {
                return Err(DockError::InvalidGroup);
            }
            visit(slot.panel)?;
        }
        if !visible {
            return Err(DockError::LastPanel);
        }
        if let Some(id) = catalog.keys().find(|id| !seen.contains(id)) {
            return Err(DockError::MissingPanel(*id));
        }
        Ok(())
    }
    fn minimum(&self, index: usize, catalog: &Catalog, sizes: &mut [[f32; 2]]) -> [f32; 2] {
        let size = match &self.nodes[index] {
            DockNode::Tabs { panels, .. } => {
                let mut min = [32f32, TAB_HEIGHT];
                for id in panels {
                    let p = &catalog[id];
                    min[0] = min[0].max(p.minimum[0]);
                    min[1] = min[1].max(p.minimum[1] + TAB_HEIGHT);
                }
                min
            }
            &DockNode::Split {
                axis,
                first,
                second,
                ..
            } => {
                let a = self.minimum(first, catalog, sizes);
                let b = self.minimum(second, catalog, sizes);
                std::array::from_fn(|i| {
                    if axis.index() == i {
                        a[i] + b[i] + DIVIDER
                    } else {
                        a[i].max(b[i])
                    }
                })
            }
        };
        sizes[index] = size;
        size
    }
    fn place(&self, index: usize, r: Rect, sizes: &[[f32; 2]], frame: &mut DockFrame) {
        match &self.nodes[index] {
            DockNode::Tabs { panels, active } => {
                frame.groups.push((index, r));
                let h = TAB_HEIGHT.min(r.height);
                let w = r.width / panels.len().max(1) as f32;
                for (i, &panel) in panels.iter().enumerate() {
                    frame.panels.insert(
                        panel,
                        TabPlacement {
                            group: index,
                            tab: Rect::new(r.x + i as f32 * w, r.y, w, h),
                            content: (i == *active).then_some(Rect::new(
                                r.x,
                                r.y + h,
                                r.width,
                                r.height - h,
                            )),
                        },
                    );
                }
            }
            &DockNode::Split {
                axis,
                ratio,
                first,
                second,
            } => {
                let length = axis.length(r);
                let bar = DIVIDER.min(length);
                let free = length - bar;
                let a = sizes[first][axis.index()];
                let b = sizes[second][axis.index()];
                // If even the minima cannot fit, compress proportionally without overlap.
                let (min, max) = if a + b > free {
                    let cut = (free * a / (a + b)).min(free);
                    (cut, cut)
                } else {
                    (a, (free - b).max(a))
                };
                let split = (free * ratio).clamp(min, max);
                frame.dividers.push((
                    index,
                    Divider {
                        axis,
                        parent: r,
                        bounds: axis.slice(r, split, bar),
                        min,
                        max,
                    },
                ));
                self.place(first, axis.slice(r, 0., split), sizes, frame);
                self.place(
                    second,
                    axis.slice(r, split + bar, (free - split).max(0.)),
                    sizes,
                    frame,
                );
            }
        }
    }
    fn frame(&self, rect: Rect, catalog: &Catalog) -> DockFrame {
        let mut sizes = vec![[0.; 2]; self.nodes.len()];
        self.minimum(0, catalog, &mut sizes);
        let mut frame = DockFrame::default();
        self.place(0, rect, &sizes, &mut frame);
        frame
    }
}
