//! Virtualized, multi-select outlines. Stable application keys outlive row mounts.
use crate::{CollectionError, Modifiers, RowWindow, Signal, TreeItem, VirtualList, signal};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
};

mod forest;
mod operations;
pub use forest::{ExplorerMatches, ExplorerSearch};
use forest::{Forest, Projection};
pub use operations::{ChildState, ExplorerLoad, ExplorerMove};

fn generation() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

const HEIGHT: f32 = 24.;

/// A logical row. Level is one-based, sibling position is zero-based.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExplorerRow {
    pub key: u64,
    pub label: String,
    pub parent: Option<u64>,
    pub level: usize,
    pub position: usize,
    pub siblings: usize,
    pub branch: bool,
    pub expanded: bool,
    pub icon: String,
    pub hidden: bool,
    pub children: ChildState,
}

#[derive(Default)]
struct State {
    forest: Arc<Forest>,
    projection: Projection,
    unfiltered: Option<Projection>,
    cursor: Option<u64>,
    anchor: Option<u64>,
    selected: HashSet<u64>,
    hidden: HashSet<u64>,
    icons: HashMap<u64, String>,
    draft: Option<(u64, String)>,
    lazy: HashMap<u64, ChildState>,
    loads: VecDeque<ExplorerLoad>,
    moves: VecDeque<ExplorerMove>,
    cut: Option<u64>,
    version: u64,
    search: Option<u64>,
}

impl State {
    fn position(&self, key: u64) -> Option<usize> {
        self.projection.position(&self.forest, key)
    }
    fn at(&self, index: usize) -> Option<u64> {
        self.projection.key(&self.forest, index)
    }
    fn repair_cursor(&mut self) {
        self.cursor = self
            .cursor
            .and_then(|k| self.projection.nearest(&self.forest, k))
            .or_else(|| self.at(0));
    }
    fn branch(&self, key: u64) -> bool {
        self.lazy.contains_key(&key)
            || self
                .forest
                .index
                .get(&key)
                .is_some_and(|&i| self.forest.nodes[i].children > 0)
    }
    fn normal_order(&mut self) {
        if let Some(order) = self.unfiltered.take() {
            self.projection = order;
        }
    }
}

struct Model {
    state: RefCell<State>,
    rows: VirtualList,
    pending: Cell<Option<f32>>,
    // Keep selection invalidation independent of the row window.
    content: Signal<()>,
    selection: Signal<u64>,
    cursor: Signal<()>,
    document: u64,
}

/// Use one controller per independently navigable document view. Clones
/// share UI-thread state. Only the request and result types are sent to workers.
#[derive(Clone)]
pub struct Explorer(Rc<Model>);

pub(crate) struct Mount(pub Explorer);
impl std::ops::Deref for Mount {
    type Target = Explorer;
    fn deref(&self) -> &Explorer {
        &self.0
    }
}
impl Drop for Mount {
    fn drop(&mut self) {
        self.0.close();
    }
}

impl Explorer {
    pub fn new(items: Vec<TreeItem>) -> Result<Self, CollectionError> {
        let forest = Arc::new(Forest::new(items)?);
        let projection = Projection::new(&forest, HashSet::new());
        let rows = VirtualList::new(projection.order.len(), HEIGHT, 3)?;
        let cursor = projection.key(&forest, 0);
        Ok(Self(Rc::new(Model {
            state: RefCell::new(State {
                forest,
                projection,
                cursor,
                version: generation(),
                ..State::default()
            }),
            rows,
            pending: Cell::new(None),
            content: signal(()),
            selection: signal(0),
            cursor: signal(()),
            document: generation(),
        })))
    }

    pub fn row(&self, key: u64) -> Option<ExplorerRow> {
        self.0.content.get();
        let s = self.0.state.borrow();
        let r = &s.forest.nodes[*s.forest.index.get(&key)?];
        Some(ExplorerRow {
            key,
            label: r.label.clone(),
            parent: r.parent.map(|i| s.forest.nodes[i].key),
            level: r.level,
            position: r.position,
            siblings: r.siblings,
            branch: s.branch(key),
            expanded: s.projection.expanded.contains(&key),
            hidden: s.hidden.contains(&key),
            icon: s.icons.get(&key).cloned().unwrap_or_default(),
            children: s.lazy.get(&key).cloned().unwrap_or(ChildState::Ready),
        })
    }
    pub fn cursor(&self) -> Option<u64> {
        self.0.cursor.get();
        self.0.state.borrow().cursor
    }
    pub(crate) fn selection_generation(&self) -> u64 {
        self.0.selection.get()
    }
    pub(crate) fn contains_all(&self, keys: &[u64]) -> bool {
        let s = self.0.state.borrow();
        keys.iter().all(|key| s.forest.index.contains_key(key))
    }
    pub fn anchor(&self) -> Option<u64> {
        self.0.selection.get();
        self.0.state.borrow().anchor
    }
    pub fn is_selected(&self, key: u64) -> bool {
        self.0.selection.get();
        self.0.state.borrow().selected.contains(&key)
    }
    /// Selected keys in model preorder, including collapsed and filtered selections.
    pub fn selected(&self) -> Vec<u64> {
        self.0.selection.get();
        let s = self.0.state.borrow();
        let mut keys: Vec<_> = s.selected.iter().copied().collect();
        keys.sort_unstable_by_key(|key| s.forest.index[key]);
        keys
    }
    pub fn visible_count(&self) -> usize {
        self.0.content.get();
        self.0.state.borrow().projection.order.len()
    }
    pub fn key_at(&self, index: usize) -> Option<u64> {
        self.0.content.get();
        self.0.state.borrow().at(index)
    }
    pub fn row_index(&self, key: u64) -> Option<usize> {
        self.0.content.get();
        self.0.state.borrow().position(key)
    }
    pub fn window(&self) -> RowWindow {
        self.0.rows.window()
    }
    /// Estimated retained model and lowercase search payload bytes. Excludes
    /// allocator metadata, the view projection, drafts and transient workers.
    pub fn storage_bytes(&self) -> (usize, usize) {
        self.0.state.borrow().forest.storage()
    }

    #[doc(hidden)]
    pub fn mounted_rows(&self) -> Vec<(u64, bool)> {
        self.0.content.get();
        let s = self.0.state.borrow();
        self.window()
            .rows
            .filter_map(|i| s.at(i))
            .map(|key| (key, s.draft.as_ref().is_some_and(|d| d.0 == key)))
            .collect()
    }
    #[cfg(feature = "canvas")]
    pub(crate) fn pending(&self) -> bool {
        self.0.pending.get().is_some()
    }
    pub(crate) fn place(&self, y: f32, h: f32) -> (f32, bool) {
        let requested = if h > 0. {
            self.0.pending.take().unwrap_or(y)
        } else {
            y
        };
        let changed = self.0.rows.place(requested, h);
        (self.0.rows.placement().0, changed)
    }
    fn scroll(&self, y: f32) {
        let h = self.0.rows.placement().1;
        self.0.pending.set(Some(y));
        self.0.rows.place(y, h);
    }
    fn top(&self, s: &State) -> Option<(u64, f32)> {
        let y = self.0.rows.placement().0;
        Some((s.at((y / HEIGHT) as usize)?, y % HEIGHT))
    }
    fn publish(&self, s: &mut State, top: Option<(u64, f32)>) {
        s.repair_cursor();
        self.0
            .rows
            .set_count(s.projection.order.len())
            .expect("finite row extent");
        let y = top
            .and_then(|(key, delta)| {
                let key = s.projection.nearest(&s.forest, key)?;
                Some(s.position(key)? as f32 * HEIGHT + delta)
            })
            .unwrap_or_default();
        self.scroll(y);
        self.0.content.set(());
        self.0.cursor.set(());
    }
    /// Request a scroll without stealing focus. Reveal hidden ancestors and
    /// leave a filter only when it excludes the requested item.
    pub fn reveal(&self, key: u64) -> bool {
        let mut s = self.0.state.borrow_mut();
        let Some(&i) = s.forest.index.get(&key) else {
            return false;
        };
        if s.position(key).is_none() {
            if s.unfiltered.is_some() {
                s.normal_order();
                s.search = None;
            }
            let State {
                projection, forest, ..
            } = &mut *s;
            for p in forest.path(i).skip(1).collect::<Vec<_>>() {
                if !projection.expanded.contains(&forest.nodes[p].key) {
                    projection.disclose(forest, p, true);
                }
            }
            self.publish(&mut s, None);
        }
        let (offset, h) = self.0.rows.placement();
        let y = s.position(key).unwrap() as f32 * HEIGHT;
        let dest = if h == 0. {
            y
        } else {
            offset.min(y).max(y + HEIGHT.min(h) - h)
        };
        if dest != offset || h == 0. {
            self.scroll(dest);
        }
        true
    }
    pub fn set_cursor(&self, key: u64) -> bool {
        let mut s = self.0.state.borrow_mut();
        if s.position(key).is_none() {
            return false;
        }
        if s.cursor != Some(key) {
            s.cursor = Some(key);
            self.0.cursor.set(());
        }
        true
    }

    /// Plain selection replaces, shortcut toggles and Shift extends from
    /// the last explicit anchor. Shortcut+Shift adds the range.
    pub fn select(&self, key: u64, m: Modifiers) -> bool {
        self.select_from(key, m, None)
    }
    pub(crate) fn select_from(&self, key: u64, m: Modifiers, prior_cursor: Option<u64>) -> bool {
        if !self.reveal(key) {
            return false;
        }
        let mut s = self.0.state.borrow_mut();
        if m.shift {
            let anchor = s
                .anchor
                .filter(|&k| s.position(k).is_some())
                .or_else(|| prior_cursor.filter(|&k| s.position(k).is_some()))
                .or(s.cursor)
                .unwrap_or(key);
            s.anchor = Some(anchor);
            let (a, b) = (s.position(anchor).unwrap(), s.position(key).unwrap());
            if !m.shortcut {
                s.selected.clear();
            }
            for i in a.min(b)..=a.max(b) {
                let item = s.at(i).unwrap();
                s.selected.insert(item);
            }
        } else {
            s.anchor = Some(key);
            if !m.shortcut {
                s.selected.clear();
            }
            if !s.selected.insert(key) {
                s.selected.remove(&key);
            }
        }
        s.cursor = Some(key);
        self.0.selection.update(|n| *n += 1);
        self.0.cursor.set(());
        true
    }
    pub fn clear_selection(&self) {
        let mut s = self.0.state.borrow_mut();
        s.anchor = None;
        s.selected.clear();
        self.0.selection.update(|n| *n += 1);
    }

    pub fn filter(&self) -> String {
        self.0.content.get();
        self.0.state.borrow().projection.query.clone()
    }
    /// Issue on the UI thread, then run the returned query on a worker.
    pub fn search(&self, query: impl Into<String>) -> ExplorerSearch {
        let mut s = self.0.state.borrow_mut();
        let generation = generation();
        s.search = Some(generation);
        ExplorerSearch {
            query: query.into(),
            generation,
            forest: s.forest.clone(),
        }
    }
    /// Reject replies for superseded queries, other documents or stale forests.
    pub fn apply_filter(&self, result: ExplorerMatches) -> bool {
        let mut s = self.0.state.borrow_mut();
        if s.search != Some(result.generation) {
            return false;
        }
        s.search = None;
        if let Some(projection) = result.projection {
            let old = std::mem::replace(&mut s.projection, projection);
            if s.unfiltered.is_none() {
                s.unfiltered = Some(old);
            }
        } else {
            s.normal_order();
        }
        self.publish(&mut s, None);
        true
    }
    /// Synchronous convenience for small models. For large datasets use search.
    pub fn set_filter(&self, query: impl Into<String>) {
        self.apply_filter(self.search(query).run());
    }
}
