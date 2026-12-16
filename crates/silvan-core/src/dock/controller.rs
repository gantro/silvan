use super::*;
use crate::{Signal, signal};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockOwner {
    Group(usize),
    Floating(DockWindowId),
    Closed,
}

/// A pending opening has no ownership. Drop the ticket on failure or cancellation.
pub struct Detach {
    source: Weak<RefCell<State>>,
    generation: u64,
    next: DockLayout,
    pub destination: FloatingPanel,
}

#[derive(Clone)]
enum Gesture {
    Resize {
        node: usize,
        grab: f32,
        original: f32,
    },
    Move {
        panel: PanelId,
        start: [f32; 2],
    },
}
struct State {
    catalog: Catalog,
    default: DockLayout,
    layout: DockLayout,
    bounds: Rect,
    frame: DockFrame,
    generation: u64,
    gesture: Option<Gesture>,
    preview: Option<(DockSlot, Rect)>,
    focus: Option<PanelId>,
}
/// Shared UI-thread controller. Bind a single dock root to each instance.
#[derive(Clone)]
pub struct Dock {
    state: Rc<RefCell<State>>,
    revision: Signal<u64>,
}

impl Dock {
    /// The fallback layout must not require successful creation of other windows.
    pub fn new(panels: Vec<Panel>, default: DockLayout) -> Result<Self, DockError> {
        if panels.len() > MAX || !default.floating.is_empty() {
            return Err(DockError::InvalidSnapshot);
        }
        let mut catalog = HashMap::new();
        for panel in panels {
            if panel.minimum.iter().any(|&s| !(s > 0. && s <= 1_000_000.)) {
                return Err(DockError::InvalidBounds);
            }
            let id = panel.id;
            if catalog.insert(id, panel).is_some() {
                return Err(DockError::DuplicatePanel(id));
            }
        }
        default.validate(&catalog)?;
        let bounds = Rect::new(0., 0., 1., 1.);
        Ok(Self {
            revision: signal(0),
            state: Rc::new(RefCell::new(State {
                frame: default.frame(bounds, &catalog),
                layout: default.clone(),
                default,
                catalog,
                bounds,
                gesture: None,
                preview: None,
                generation: 0,
                focus: None,
            })),
        })
    }
    fn read<T>(&self, f: impl FnOnce(&State) -> T) -> T {
        self.revision.get();
        f(&self.state.borrow())
    }
    fn update(&self, f: impl FnOnce(&mut State)) {
        let mut s = self.state.borrow_mut();
        f(&mut s);
        s.frame = s.layout.frame(s.bounds, &s.catalog);
        s.generation = s.generation.wrapping_add(1);
        let stamp = s.generation;
        drop(s);
        self.revision.set(stamp);
    }
    fn replace(&self, next: DockLayout) -> Result<(), DockError> {
        next.validate(&self.state.borrow().catalog)?;
        self.update(|s| {
            s.layout = next;
            s.gesture = None;
            s.preview = None;
            s.focus = None;
        });
        Ok(())
    }
    pub fn layout(&self) -> DockLayout {
        self.read(|s| s.layout.clone())
    }
    pub fn snapshot(&self) -> String {
        self.read(|s| s.layout.snapshot())
    }
    pub fn title(&self, panel: PanelId) -> Option<String> {
        self.read(|s| s.catalog.get(&panel).map(|p| p.title.clone()))
    }
    pub fn frame(&self) -> DockFrame {
        self.read(|s| s.frame.clone())
    }
    pub fn placement(&self, panel: PanelId) -> Option<TabPlacement> {
        self.read(|s| s.frame.panels.get(&panel).copied())
    }
    pub fn divider(&self, node: usize) -> Option<Divider> {
        self.read(|s| s.frame.divider(node))
    }
    pub fn bounds(&self) -> Rect {
        self.read(|s| s.bounds)
    }
    pub fn owner(&self, panel: PanelId) -> Option<DockOwner> {
        self.read(|s| {
            if let Some(slot) = s.layout.slot(panel) {
                Some(DockOwner::Group(slot.group))
            } else if let Some(f) = s.layout.floating.iter().find(|f| f.home.panel == panel) {
                Some(DockOwner::Floating(f.window))
            } else if s.catalog.contains_key(&panel) {
                Some(DockOwner::Closed)
            } else {
                None
            }
        })
    }
    pub fn set_bounds(&self, r: Rect) -> bool {
        if !valid_rect(r) || self.state.borrow().bounds == r {
            return false;
        }
        self.update(|s| s.bounds = r);
        true
    }
    pub fn reset(&self) {
        let layout = self.state.borrow().default.clone();
        self.replace(layout).expect("validated default");
    }
    /// Replace the model atomically. True denotes a monitor or bounds repair.
    /// Invalid data installs the default and returns the diagnostic to the host.
    pub fn restore(&self, source: &str, areas: &[WorkArea]) -> Result<bool, DockError> {
        let result = DockLayout::parse(source).and_then(|mut next| {
            let adjusted = next.normalize(&self.state.borrow().catalog, areas)?;
            self.replace(next)?;
            Ok(adjusted)
        });
        if result.is_err() {
            self.reset();
        }
        result
    }
    pub fn activate(&self, panel: PanelId) -> Result<(), DockError> {
        let slot = self
            .state
            .borrow()
            .layout
            .slot(panel)
            .ok_or(DockError::UnknownPanel(panel))?;
        self.update(|s| {
            if let DockNode::Tabs { active, .. } = &mut s.layout.nodes[slot.group] {
                *active = slot.index
            }
        });
        Ok(())
    }
    pub fn move_tab(&self, panel: PanelId, group: usize, index: usize) -> Result<(), DockError> {
        let mut next = self.layout();
        next.remove(panel)?;
        next.insert(DockSlot {
            panel,
            group,
            index,
        })?;
        self.replace(next)
    }
    /// Split an existing group and move one tab into the new trailing group.
    pub fn split(
        &self,
        panel: PanelId,
        group: usize,
        axis: Axis,
        ratio: f32,
    ) -> Result<(), DockError> {
        let mut next = self.layout();
        next.remove(panel)?;
        let first = next.nodes.len();
        let Some(original @ DockNode::Tabs { .. }) = next.nodes.get(group).cloned() else {
            return Err(DockError::InvalidGroup);
        };
        next.nodes[group] = DockNode::Split {
            axis,
            ratio,
            first,
            second: first + 1,
        };
        for home in next
            .closed
            .iter_mut()
            .chain(next.floating.iter_mut().map(|f| &mut f.home))
        {
            if home.group == group {
                home.group = first;
            }
        }
        next.nodes.extend([original, DockNode::tabs([panel])]);
        self.replace(next)
    }
    pub fn close(&self, panel: PanelId) -> Result<(), DockError> {
        let mut next = self.layout();
        let home = next.remove(panel)?;
        next.closed.push(home);
        self.replace(next)
    }
    pub fn reopen(&self, panel: PanelId) -> Result<(), DockError> {
        let mut next = self.layout();
        let i = next
            .closed
            .iter()
            .position(|s| s.panel == panel)
            .ok_or(DockError::UnknownPanel(panel))?;
        let slot = next.closed.remove(i);
        next.insert(slot)?;
        self.replace(next)
    }
    pub fn prepare_detach(
        &self,
        panel: PanelId,
        window: DockWindowId,
        monitor: u64,
        bounds: Rect,
        areas: &[WorkArea],
    ) -> Result<Detach, DockError> {
        let s = self.state.borrow();
        if s.gesture.is_some() {
            return Err(DockError::Busy);
        }
        let mut next = s.layout.clone();
        let home = next.remove(panel)?;
        next.floating.push(FloatingPanel {
            home,
            window,
            monitor,
            bounds,
        });
        next.normalize(&s.catalog, areas)?;
        Ok(Detach {
            source: Rc::downgrade(&self.state),
            generation: s.generation,
            destination: *next.floating.last().unwrap(),
            next,
        })
    }
    /// Call only once the hidden destination and its surface have initialized.
    pub fn commit_detach(&self, ticket: Detach) -> Result<(), DockError> {
        if self.state.borrow().gesture.is_some() {
            return Err(DockError::Busy);
        }
        if !ticket.source.ptr_eq(&Rc::downgrade(&self.state))
            || self.state.borrow().generation != ticket.generation
        {
            return Err(DockError::StaleTransfer);
        }
        self.replace(ticket.next)
    }
    pub fn reposition(
        &self,
        window: DockWindowId,
        monitor: u64,
        bounds: Rect,
        areas: &[WorkArea],
    ) -> Result<(), DockError> {
        let mut next = self.layout();
        let f = next
            .floating
            .iter_mut()
            .find(|f| f.window == window)
            .ok_or(DockError::StaleTransfer)?;
        f.monitor = monitor;
        f.bounds = bounds;
        next.normalize(&self.state.borrow().catalog, areas)?;
        self.replace(next)
    }
    /// After loading a snapshot, stage an unopened floating pane in its home
    /// group. A failed open leaves it usable there. Commit the returned ticket
    /// to restore the exact saved layout, including an inactive home tab.
    pub fn stage_floating(&self, window: DockWindowId) -> Result<Detach, DockError> {
        let next = self.layout();
        let destination = *next
            .floating
            .iter()
            .find(|f| f.window == window)
            .ok_or(DockError::StaleTransfer)?;
        self.redock(window)?;
        Ok(Detach {
            source: Rc::downgrade(&self.state),
            generation: self.state.borrow().generation,
            destination,
            next,
        })
    }
    pub fn redock(&self, window: DockWindowId) -> Result<PanelId, DockError> {
        let mut next = self.layout();
        let i = next
            .floating
            .iter()
            .position(|f| f.window == window)
            .ok_or(DockError::StaleTransfer)?;
        let panel = next.floating.remove(i);
        next.insert(panel.home)?;
        self.replace(next)?;
        Ok(panel.home.panel)
    }

    pub fn resize(&self, node: usize, delta: f32) -> bool {
        let Some(d) = self.divider(node) else {
            return false;
        };
        self.resize_to(
            node,
            d,
            d.axis.start(d.bounds) - d.axis.start(d.parent) + delta,
        )
    }
    fn resize_to(&self, node: usize, d: Divider, distance: f32) -> bool {
        if !distance.is_finite() || d.max <= d.min {
            return false;
        }
        let ratio = distance.clamp(d.min, d.max) / (d.axis.length(d.parent) - DIVIDER);
        if !(ratio > 0. && ratio < 1.) {
            return false;
        }
        self.update(|s| {
            if let DockNode::Split { ratio: r, .. } = &mut s.layout.nodes[node] {
                *r = ratio
            }
        });
        true
    }
    pub fn begin_resize(&self, node: usize, p: [f32; 2]) {
        let mut s = self.state.borrow_mut();
        if let Some(d) = s.frame.divider(node)
            && let DockNode::Split { ratio, .. } = s.layout.nodes[node]
        {
            s.gesture = Some(Gesture::Resize {
                node,
                grab: p[d.axis.index()] - d.axis.start(d.bounds),
                original: ratio,
            });
        }
    }
    pub fn begin_move(&self, panel: PanelId, p: [f32; 2]) {
        self.state.borrow_mut().gesture = Some(Gesture::Move { panel, start: p });
    }
    pub fn preview(&self) -> Option<Rect> {
        self.read(|s| s.preview.map(|(_, r)| r))
    }
    pub fn drag(&self, p: [f32; 2]) {
        let gesture = self.state.borrow().gesture.clone();
        match gesture {
            Some(Gesture::Resize { node, grab, .. }) => {
                if let Some(d) = self.divider(node) {
                    self.resize_to(node, d, p[d.axis.index()] - d.axis.start(d.parent) - grab);
                }
            }
            Some(Gesture::Move { panel, start }) => {
                let target = self.read(|s| {
                    if (p[0] - start[0]).hypot(p[1] - start[1]) < 4. {
                        return None;
                    }
                    let &(group, b) = s.frame.groups.iter().find(|(_, r)| {
                        p[0] >= r.x && p[0] < r.x + r.width && p[1] >= r.y && p[1] < r.y + r.height
                    })?;
                    let DockNode::Tabs { panels, .. } = &s.layout.nodes[group] else {
                        return None;
                    };
                    let n = panels.len().max(1);
                    let index = (((p[0] - b.x) / b.width * n as f32) as usize).min(n - 1);
                    let w = b.width / n as f32;
                    Some((
                        DockSlot {
                            panel,
                            group,
                            index,
                        },
                        Rect::new(b.x + index as f32 * w, b.y, w, b.height),
                    ))
                });
                if target != self.state.borrow().preview {
                    self.update(|s| s.preview = target);
                }
            }
            None => {}
        }
    }
    pub fn release(&self, p: [f32; 2]) {
        self.drag(p);
        let mut s = self.state.borrow_mut();
        let gesture = s.gesture.take();
        let preview = s.preview.take();
        drop(s);
        if let Some((slot, _)) = preview {
            let _ = self.move_tab(slot.panel, slot.group, slot.index);
        } else if let Some(Gesture::Move { panel, start }) = gesture
            && (p[0] - start[0]).hypot(p[1] - start[1]) < 4.
        {
            let _ = self.activate(panel);
        }
    }
    pub fn cancel(&self) {
        self.update(|s| {
            if let Some(Gesture::Resize { node, original, .. }) = s.gesture.take()
                && let DockNode::Split { ratio, .. } = &mut s.layout.nodes[node]
            {
                *ratio = original
            }
            s.preview = None;
        });
    }
    pub fn navigate(&self, id: PanelId, key: &str, alt: bool) -> bool {
        let layout = self.layout();
        let Some(slot) = layout.slot(id) else {
            return false;
        };
        let DockNode::Tabs { panels, .. } = &layout.nodes[slot.group] else {
            return false;
        };
        let mut focus = id;
        match key {
            "ArrowLeft" | "ArrowRight" | "Home" | "End" => {
                let n = panels.len();
                let index = match key {
                    "Home" => 0,
                    "End" => n - 1,
                    "ArrowLeft" => (slot.index + n - 1) % n,
                    _ => (slot.index + 1) % n,
                };
                if alt {
                    let _ = self.move_tab(id, slot.group, index);
                } else {
                    focus = panels[index];
                    let _ = self.activate(focus);
                }
            }
            "ArrowUp" | "ArrowDown" if alt => {
                let groups = self.read(|s| s.frame.groups.clone());
                let i = groups.iter().position(|(g, _)| *g == slot.group).unwrap();
                let n = groups.len();
                let j = if key == "ArrowUp" {
                    (i + n - 1) % n
                } else {
                    (i + 1) % n
                };
                let _ = self.move_tab(id, groups[j].0, usize::MAX);
            }
            _ => return false,
        }
        self.state.borrow_mut().focus = Some(focus);
        true
    }
    pub(crate) fn take_focus(&self) -> Option<PanelId> {
        self.state.borrow_mut().focus.take()
    }
}
