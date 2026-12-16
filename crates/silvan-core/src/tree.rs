//! A keyed, single-selection outline. DOM identities belong to each mount.
use crate::{CollectionError, DuplicateKey, Signal, signal};
use std::{
    cell::Cell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

/// A persistent application key and its ordered children. Keys are unique across the forest.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeItem {
    pub key: u64,
    pub label: String,
    pub children: Vec<TreeItem>,
}
impl TreeItem {
    pub fn new(key: u64, label: impl Into<String>) -> Self {
        Self {
            key,
            label: label.into(),
            children: vec![],
        }
    }
    pub fn with_children(mut self, children: Vec<TreeItem>) -> Self {
        self.children = children;
        self
    }
}

/// Owned, reactive snapshot. Focus is the keyboard cursor, even while another
/// control holds window focus. Visible keys follow expanded preorder.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeSnapshot {
    pub focused: Option<u64>,
    pub selected: Option<u64>,
    pub expanded: HashSet<u64>,
    pub visible_keys: Vec<u64>,
    pub filter: String,
}
#[derive(Clone)]
struct Row {
    label: String,
    parent: Option<u64>,
    level: usize,
    branch: bool,
    index: usize,
}
#[derive(Clone, Default)]
struct Order {
    keys: Vec<u64>,
    rows: HashMap<u64, Row>,
}
impl Order {
    fn new(items: Vec<TreeItem>) -> Result<Self, CollectionError> {
        let mut order = Self::default();
        let mut stack: Vec<_> = items
            .into_iter()
            .rev()
            .map(|item| (item, None, 1))
            .collect();
        while let Some((item, parent, level)) = stack.pop() {
            let key = item.key;
            let index = order.keys.len();
            if let Some(first) = order.rows.get(&key) {
                return Err(CollectionError::DuplicateKey(DuplicateKey {
                    key,
                    first_index: first.index,
                    duplicate_index: index,
                }));
            }
            order.keys.push(key);
            order.rows.insert(
                key,
                Row {
                    label: item.label,
                    parent,
                    level,
                    branch: !item.children.is_empty(),
                    index,
                },
            );
            stack.extend(
                item.children
                    .into_iter()
                    .rev()
                    .map(|child| (child, Some(key), level + 1)),
            );
        }
        Ok(order)
    }
    fn parents(&self, key: u64) -> impl Iterator<Item = u64> + '_ {
        std::iter::successors(Some(key), |k| self.rows.get(k)?.parent).skip(1)
    }
}

#[derive(Clone, Default)]
struct Outline {
    order: Rc<Order>,
    expanded: HashSet<u64>,
    filter: String,
    visible: Vec<u64>,
    positions: HashMap<u64, usize>,
}
impl Outline {
    fn rebuild(&mut self, reveal_matches: bool) {
        let mut included = HashSet::new();
        if !self.filter.is_empty() {
            let query = self.filter.to_lowercase();
            for &key in &self.order.keys {
                if self.order.rows[&key].label.to_lowercase().contains(&query) {
                    included.insert(key);
                    for parent in self.order.parents(key) {
                        if reveal_matches {
                            self.expanded.insert(parent);
                        }
                        included.insert(parent);
                    }
                }
            }
        }
        self.positions.clear();
        self.visible.clear();
        for &key in &self.order.keys {
            if !self.filter.is_empty() && !included.contains(&key) {
                continue;
            }
            if let Some(p) = self.order.rows[&key].parent
                && (!self.positions.contains_key(&p) || !self.expanded.contains(&p))
            {
                continue;
            }
            self.positions.insert(key, self.visible.len());
            self.visible.push(key);
        }
    }
}
struct Model {
    outline: Signal<Rc<Outline>>,
    focus: Signal<Option<u64>>,
    selection: Signal<Option<u64>>,
    reveal: Cell<Option<u64>>,
}
/// Independent keyboard, selection and expansion state. Reuse the controller
/// across remounts. Use one controller per independently navigable outline.
#[derive(Clone)]
pub struct Tree(Rc<Model>);

impl Tree {
    /// Start with collapsed branches, no selection and the first item as the tab stop.
    pub fn new(items: Vec<TreeItem>) -> Result<Self, CollectionError> {
        let mut outline = Outline {
            order: Rc::new(Order::new(items)?),
            ..Default::default()
        };
        outline.rebuild(false);
        Ok(Self(Rc::new(Model {
            focus: signal(outline.visible.first().copied()),
            selection: signal(None),
            reveal: Cell::default(),
            outline: signal(Rc::new(outline)),
        })))
    }
    pub fn snapshot(&self) -> TreeSnapshot {
        let o = self.0.outline.get();
        TreeSnapshot {
            focused: self.focused(),
            selected: self.selected(),
            expanded: o.expanded.clone(),
            visible_keys: o.visible.clone(),
            filter: o.filter.clone(),
        }
    }
    pub fn focused(&self) -> Option<u64> {
        self.0.focus.get()
    }
    /// Only selection changes invalidate bindings that read this value.
    pub fn selected(&self) -> Option<u64> {
        self.0.selection.get()
    }
    pub fn is_expanded(&self, key: u64) -> bool {
        self.0.outline.get().expanded.contains(&key)
    }
    pub fn is_visible(&self, key: u64) -> bool {
        self.0.outline.get().positions.contains_key(&key)
    }
    pub fn is_branch(&self, key: u64) -> bool {
        self.0
            .outline
            .get()
            .order
            .rows
            .get(&key)
            .is_some_and(|r| r.branch)
    }
    pub fn label(&self, key: u64) -> Option<String> {
        self.0
            .outline
            .get()
            .order
            .rows
            .get(&key)
            .map(|r| r.label.clone())
    }
    /// One-based depth, with the top-level items at level 1.
    pub fn level(&self, key: u64) -> Option<usize> {
        self.0.outline.get().order.rows.get(&key).map(|r| r.level)
    }
    pub fn parent(&self, key: u64) -> Option<u64> {
        self.0.outline.get().order.rows.get(&key)?.parent
    }
    /// All keys in preorder, including hidden rows.
    pub fn keys(&self) -> Vec<u64> {
        self.0.outline.get().order.keys.clone()
    }

    fn publish(&self, mut next: Outline, reveal_matches: bool) {
        let old = self.0.outline.get();
        next.rebuild(reveal_matches);
        // Prefer the old branch, then the row in the same visible slot.
        let cursor = self
            .focused()
            .and_then(|key| {
                std::iter::once(key)
                    .chain(old.order.parents(key))
                    .find(|k| next.positions.contains_key(k))
                    .or_else(|| next.visible.get(*old.positions.get(&key)?).copied())
                    .or_else(|| next.visible.last().copied())
            })
            .or_else(|| next.visible.first().copied());
        if cursor != self.focused() {
            self.0.focus.set(cursor);
        }
        if self
            .selected()
            .is_some_and(|k| !next.order.rows.contains_key(&k))
        {
            self.0.selection.set(None);
        }
        self.0.outline.set(Rc::new(next));
    }
    /// Replace or reorder atomically. Duplicate keys report both preorder indices.
    pub fn replace(&self, items: Vec<TreeItem>) -> Result<(), CollectionError> {
        let order = Rc::new(Order::new(items)?);
        let mut o = (*self.0.outline.get()).clone();
        o.expanded
            .retain(|k| order.rows.get(k).is_some_and(|r| r.branch));
        o.order = order;
        self.publish(o, true);
        Ok(())
    }
    /// Keep case-insensitive label matches and their ancestors. A new query
    /// opens the matching paths. An empty query removes the filter.
    pub fn set_filter(&self, query: impl Into<String>) {
        let query = query.into();
        let old = self.0.outline.get();
        if old.filter != query {
            let mut o = (*old).clone();
            o.filter = query;
            self.publish(o, true);
        }
    }
    pub fn set_expanded(&self, key: u64, expanded: bool) -> bool {
        if !self.is_branch(key) || self.is_expanded(key) == expanded {
            return false;
        }
        let mut o = (*self.0.outline.get()).clone();
        if expanded {
            o.expanded.insert(key);
        } else {
            o.expanded.remove(&key);
        }
        self.publish(o, false);
        true
    }
    /// Request a scroll into view without taking focus. Returns true if
    /// opening ancestors or clearing a filter changed the visible outline.
    pub fn reveal(&self, key: u64) -> bool {
        let old = self.0.outline.get();
        if !old.order.rows.contains_key(&key) {
            return false;
        }
        self.0.reveal.set(Some(key));
        if old.positions.contains_key(&key) {
            return false;
        }
        let mut o = (*old).clone();
        o.expanded.extend(old.order.parents(key));
        if !o.filter.is_empty() {
            o.rebuild(false);
            if !o.positions.contains_key(&key) {
                o.filter.clear();
            }
        }
        self.publish(o, false);
        true
    }
    /// Select and reveal an existing key, or clear selection with None.
    /// Returns true only for a change of selection.
    pub fn select(&self, key: Option<u64>) -> bool {
        if let Some(k) = key {
            if !self.0.outline.get().order.rows.contains_key(&k) {
                return false;
            }
            self.reveal(k);
        } else {
            self.0.reveal.set(None);
        }
        if self.selected() == key {
            return false;
        }
        self.0.selection.set(key);
        true
    }
    #[cfg(feature = "canvas")]
    pub(crate) fn reveal_pending(&self) -> bool {
        self.0.reveal.get().is_some()
    }
    pub(crate) fn take_reveal(&self) -> Option<u64> {
        self.0.reveal.take()
    }
    pub(crate) fn focus(&self, key: u64) {
        if self.is_visible(key) && self.focused() != Some(key) {
            self.0.focus.set(Some(key));
        }
    }
    pub(crate) fn navigate(&self, key: u64, command: &str) -> bool {
        let o = self.0.outline.get();
        let Some(&i) = o.positions.get(&key) else {
            return false;
        };
        let next = match command {
            "Home" => o.visible.first().copied(),
            "End" => o.visible.last().copied(),
            "ArrowUp" => o.visible.get(i.saturating_sub(1)).copied(),
            "ArrowDown" => o.visible.get(i + 1).copied(),
            "ArrowLeft" if self.set_expanded(key, false) => None,
            "ArrowLeft" => self.parent(key),
            "ArrowRight" if self.set_expanded(key, true) => None,
            "ArrowRight" => o
                .visible
                .get(i + 1)
                .copied()
                .filter(|k| self.parent(*k) == Some(key)),
            _ => return false,
        };
        if let Some(k) = next {
            self.focus(k);
        }
        true
    }
}
