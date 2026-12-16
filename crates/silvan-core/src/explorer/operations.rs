use super::*;

/// Opaque ticket. Send it back with either children or a diagnostic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExplorerLoad {
    document: u64,
    parent: u64,
    generation: u64,
}
impl ExplorerLoad {
    pub fn parent(self) -> u64 {
        self.parent
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChildState {
    Unloaded,
    Loading(ExplorerLoad),
    Ready,
    Failed(String),
}

/// A proposed move in the complete forest, independent of filtering.
/// The destination index is measured after removal of the source.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExplorerMove {
    pub key: u64,
    pub parent: Option<u64>,
    pub index: usize,
    version: u64,
}

impl Explorer {
    /// Atomically install an independently validated forest. Retained keys
    /// preserve view state. Replacement invalidates all worker tickets.
    pub fn replace(&self, items: Vec<TreeItem>) -> Result<(), CollectionError> {
        let forest = Forest::new(items)?;
        self.install(forest, true);
        Ok(())
    }
    fn install(&self, forest: Forest, replace: bool) {
        let mut s = self.0.state.borrow_mut();
        let top = self.top(&s);
        let contains = |k: &u64| forest.index.contains_key(k);
        s.selected.retain(contains);
        s.hidden.retain(contains);
        s.icons.retain(|k, _| contains(k));
        if s.anchor.is_some_and(|k| !contains(&k)) {
            s.anchor = None;
        }
        if s.draft.as_ref().is_some_and(|d| !contains(&d.0)) {
            s.draft = None;
        }
        if replace {
            s.lazy.clear();
            s.loads.clear();
        }
        s.search = None;
        s.moves.clear();
        s.cut = None;
        s.version = generation();
        let query = s.projection.query.clone();
        s.normal_order();
        let mut expanded = std::mem::take(&mut s.projection.expanded);
        expanded.retain(|k| {
            contains(k) && (forest.nodes[forest.index[k]].children > 0 || s.lazy.contains_key(k))
        });
        s.forest = Arc::new(forest);
        let normal = Projection::new(&s.forest, expanded);
        if query.is_empty() {
            s.projection = normal;
        } else {
            s.unfiltered = Some(normal);
            s.projection = Projection::search(&s.forest, query);
        }
        self.publish(&mut s, top);
        self.0.selection.update(|n| *n += 1);
    }
    /// Mark an empty node as a branch backed by an application provider.
    pub fn set_unloaded(&self, key: u64) -> bool {
        let mut s = self.0.state.borrow_mut();
        if !s.forest.index.contains_key(&key) || s.branch(key) {
            return false;
        }
        s.lazy.insert(key, ChildState::Unloaded);
        self.0.content.set(());
        true
    }

    pub fn set_expanded(&self, key: u64, open: bool) -> bool {
        let mut s = self.0.state.borrow_mut();
        if !s.branch(key) || s.projection.expanded.contains(&key) == open {
            return false;
        }
        let top = self.top(&s);
        let i = s.forest.index[&key];
        if open
            && matches!(
                s.lazy.get(&key),
                Some(ChildState::Unloaded | ChildState::Failed(_))
            )
        {
            let ticket = ExplorerLoad {
                parent: key,
                document: self.0.document,
                generation: generation(),
            };
            s.lazy.insert(key, ChildState::Loading(ticket));
            s.loads.push_back(ticket);
        } else if !open {
            let State {
                forest,
                lazy,
                projection,
                unfiltered,
                ..
            } = &mut *s;
            for (&k, status) in lazy.iter_mut() {
                if (i..forest.nodes[i].end).contains(&forest.index[&k])
                    && matches!(status, ChildState::Loading(_))
                {
                    *status = ChildState::Unloaded;
                    projection.expanded.remove(&k);
                    if let Some(order) = unfiltered {
                        order.expanded.remove(&k);
                    }
                }
            }
        }
        let State {
            projection, forest, ..
        } = &mut *s;
        projection.disclose(forest, i, open);
        self.publish(&mut s, top);
        true
    }
    pub fn take_load(&self) -> Option<ExplorerLoad> {
        let mut s = self.0.state.borrow_mut();
        while let Some(load) = s.loads.pop_front() {
            if s.lazy.get(&load.parent) == Some(&ChildState::Loading(load)) {
                return Some(load);
            }
        }
        None
    }

    /// Apply on the UI thread. Invalid children fail validation without
    /// replacing the live order. A stale reply returns Ok(false).
    pub fn complete_load(
        &self,
        load: ExplorerLoad,
        result: Result<Vec<TreeItem>, String>,
    ) -> Result<bool, CollectionError> {
        let mut s = self.0.state.borrow_mut();
        if load.document != self.0.document
            || s.lazy.get(&load.parent) != Some(&ChildState::Loading(load))
        {
            return Ok(false);
        }
        match result {
            Err(reason) => {
                s.lazy.insert(load.parent, ChildState::Failed(reason));
                s.projection.expanded.remove(&load.parent);
                if let Some(order) = s.unfiltered.as_mut() {
                    order.expanded.remove(&load.parent);
                }
                self.0.content.set(());
            }
            Ok(children) => {
                let mut items = s.forest.items();
                *s.forest
                    .children_mut(&mut items, Some(s.forest.index[&load.parent])) = children;
                let next = Forest::new(items)?;
                s.lazy.remove(&load.parent);
                drop(s);
                self.install(next, false);
            }
        }
        Ok(true)
    }

    /// Cancel outstanding work when the application closes this document.
    /// Unmounting the explorer also invalidates pending requests.
    pub fn close(&self) {
        let mut s = self.0.state.borrow_mut();
        s.search = None;
        s.loads.clear();
        s.moves.clear();
        s.cut = None;
        s.version = generation();
        let State {
            lazy,
            projection,
            unfiltered,
            ..
        } = &mut *s;
        for (&k, status) in lazy.iter_mut() {
            if matches!(status, ChildState::Loading(_)) {
                *status = ChildState::Unloaded;
                projection.expanded.remove(&k);
                if let Some(order) = unfiltered {
                    order.expanded.remove(&k);
                }
            }
        }
        self.0.content.set(());
    }

    pub fn set_icon(&self, key: u64, icon: impl Into<String>) -> bool {
        let mut s = self.0.state.borrow_mut();
        if !s.forest.index.contains_key(&key) {
            return false;
        }
        s.icons.insert(key, icon.into());
        self.0.content.set(());
        true
    }
    pub fn toggle_visibility(&self, key: u64) -> bool {
        let mut s = self.0.state.borrow_mut();
        if !s.forest.index.contains_key(&key) {
            return false;
        }
        if !s.hidden.insert(key) {
            s.hidden.remove(&key);
        }
        self.0.content.set(());
        true
    }
    pub fn draft(&self) -> Option<(u64, String)> {
        self.0.content.get();
        self.0.state.borrow().draft.clone()
    }
    pub fn begin_rename(&self, key: u64) -> bool {
        if self.draft().is_some_and(|d| d.0 != key) || !self.reveal(key) {
            return false;
        }
        self.set_cursor(key);
        let mut s = self.0.state.borrow_mut();
        if s.draft.is_none() {
            s.draft = Some((key, s.forest.nodes[s.forest.index[&key]].label.clone()));
        }
        self.0.content.set(());
        true
    }
    pub fn set_draft(&self, key: u64, text: String) -> bool {
        let mut s = self.0.state.borrow_mut();
        let Some(d) = s.draft.as_mut().filter(|d| d.0 == key) else {
            return false;
        };
        d.1 = text;
        self.0.content.set(());
        true
    }
    pub fn finish_rename(&self, commit: bool) -> bool {
        let mut s = self.0.state.borrow_mut();
        let Some((key, value)) = s.draft.as_ref() else {
            return false;
        };
        if commit {
            if value.trim().is_empty() {
                return false;
            }
            // Keep in-flight snapshots immutable. Normally only the edited
            // label and its search string need new storage.
            let i = s.forest.index[key];
            let (_, value) = s.draft.take().unwrap();
            let row = &mut Arc::make_mut(&mut s.forest).nodes[i];
            row.folded = value.to_lowercase();
            row.label = value;
            s.search = None;
            if s.unfiltered.is_some() {
                let top = self.top(&s);
                s.projection = Projection::search(&s.forest, s.projection.query.clone());
                self.publish(&mut s, top);
            } else {
                self.0.content.set(());
            }
        } else {
            s.draft = None;
            self.0.content.set(());
        }
        true
    }

    pub fn request_move(&self, key: u64, parent: Option<u64>, index: usize) -> bool {
        let mut s = self.0.state.borrow_mut();
        let request = ExplorerMove {
            key,
            parent,
            index,
            version: s.version,
        };
        if !s.valid(request) {
            return false;
        }
        s.moves.push_back(request);
        true
    }
    pub fn take_move(&self) -> Option<ExplorerMove> {
        self.0.state.borrow_mut().moves.pop_front()
    }
    pub fn apply_move(
        &self,
        request: ExplorerMove,
        allow: impl FnOnce(ExplorerMove) -> bool,
    ) -> bool {
        if !self.0.state.borrow().valid(request) || !allow(request) {
            return false;
        }
        let s = self.0.state.borrow();
        if !s.valid(request) {
            return false;
        }
        let f = &s.forest;
        let mut items = f.items();
        let r = &f.nodes[f.index[&request.key]];
        let source = f.children_mut(&mut items, r.parent).remove(r.position);
        f.children_mut(&mut items, request.parent.map(|p| f.index[&p]))
            .insert(request.index, source);
        let next = Forest::new(items).expect("moving preserves unique keys");
        drop(s);
        self.install(next, false);
        true
    }
    pub(crate) fn drop_on(&self, key: u64, parent: u64) -> bool {
        let s = self.0.state.borrow();
        let Some(&i) = s.forest.index.get(&parent) else {
            return false;
        };
        let Some(&j) = s.forest.index.get(&key) else {
            return false;
        };
        let index = s.forest.nodes[i].children - usize::from(s.forest.nodes[j].parent == Some(i));
        drop(s);
        self.request_move(key, Some(parent), index)
    }

    pub(crate) fn navigate(&self, key: &str, m: Modifiers, repeat: bool) -> bool {
        let Some(k) = self.cursor() else {
            return false;
        };
        let Some(i) = self.row_index(k) else {
            return false;
        };
        let r = self.row(k).unwrap();
        if m.shortcut && key.eq_ignore_ascii_case("x") {
            self.0.state.borrow_mut().cut = Some(k);
            return true;
        }
        if m.shortcut && key.eq_ignore_ascii_case("v") {
            let from = self.0.state.borrow_mut().cut.take();
            if let Some(from) = from {
                self.drop_on(from, k);
            }
            return true;
        }
        if m.alt {
            let index = match key {
                "ArrowUp" => r.position.saturating_sub(1),
                "ArrowDown" => r.position + 1,
                _ => return false,
            };
            self.request_move(k, r.parent, index);
            return true;
        }
        let page = self.window().fully_visible.len().max(1);
        let next = match key {
            "ArrowUp" => self.key_at(i.saturating_sub(1)),
            "ArrowDown" => self.key_at(i + 1),
            "PageUp" => self.key_at(i.saturating_sub(page)),
            "PageDown" => self.key_at((i + page).min(self.visible_count() - 1)),
            "Home" => self.key_at(0),
            "End" => self.key_at(self.visible_count() - 1),
            "ArrowLeft" if self.set_expanded(k, false) => None,
            "ArrowLeft" => r.parent,
            "ArrowRight" if self.set_expanded(k, true) => None,
            "ArrowRight" => self
                .key_at(i + 1)
                .filter(|&c| self.row(c).unwrap().parent == Some(k)),
            "F2" => {
                self.begin_rename(k);
                None
            }
            "v" | "V" if !m.shortcut => {
                if !repeat {
                    self.toggle_visibility(k);
                }
                None
            }
            " " | "Enter" => {
                if !repeat {
                    self.select(k, m);
                }
                None
            }
            _ => return false,
        };
        if let Some(next) = next {
            if m.shift {
                self.select(next, m);
            } else {
                self.reveal(next);
                self.set_cursor(next);
            }
        }
        true
    }
}
impl State {
    fn valid(&self, r: ExplorerMove) -> bool {
        let Some(&i) = self.forest.index.get(&r.key) else {
            return false;
        };
        let row = &self.forest.nodes[i];
        let (dest, count) = if let Some(key) = r.parent {
            let Some(&p) = self.forest.index.get(&key) else {
                return false;
            };
            if (i..row.end).contains(&p) || self.lazy.contains_key(&key) {
                return false;
            }
            (Some(p), self.forest.nodes[p].children)
        } else {
            (None, self.forest.roots)
        };
        r.version == self.version
            && r.index <= count - usize::from(row.parent == dest)
            && (row.parent != dest || row.position != r.index)
    }
}
