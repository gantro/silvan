//! Immutable preorder and a separately editable projection. A closed subtree
//! is skipped with one jump, regardless of how many objects it contains.
use super::*;
use crate::DuplicateKey;
use std::ops::Range;

#[derive(Clone)]
pub(super) struct Record {
    pub key: u64,
    pub label: String,
    pub(super) folded: String,
    pub parent: Option<usize>,
    pub level: usize,
    pub position: usize,
    pub siblings: usize,
    pub children: usize,
    pub end: usize,
}

#[derive(Clone, Default)]
pub(super) struct Forest {
    pub nodes: Vec<Record>,
    pub index: HashMap<u64, usize>,
    pub roots: usize,
}

impl Forest {
    pub fn new(items: Vec<TreeItem>) -> Result<Self, CollectionError> {
        let mut f = Self {
            roots: items.len(),
            ..Self::default()
        };
        let mut stack = vec![(None::<usize>, 1, items.into_iter().enumerate())];
        while let Some((parent, level, iter)) = stack.last_mut() {
            let Some((position, item)) = iter.next() else {
                if let Some((Some(i), _, _)) = stack.pop() {
                    f.nodes[i].end = f.nodes.len();
                }
                continue;
            };
            let i = f.nodes.len();
            let key = item.key;
            if let Some(first_index) = f.index.insert(key, i) {
                return Err(CollectionError::DuplicateKey(DuplicateKey {
                    key,
                    first_index,
                    duplicate_index: i,
                }));
            }
            let level = *level;
            f.nodes.push(Record {
                key,
                folded: item.label.to_lowercase(),
                label: item.label,
                parent: *parent,
                level,
                position,
                siblings: parent.map_or(f.roots, |p| f.nodes[p].children),
                children: item.children.len(),
                end: i + 1,
            });
            if !item.children.is_empty() {
                stack.push((Some(i), level + 1, item.children.into_iter().enumerate()));
            }
        }
        Ok(f)
    }

    pub fn path(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(Some(i), |&i| self.nodes[i].parent)
    }

    // Stage structural edits without mutating the live model. This path is
    // never used by scrolling, selection, filtering or disclosure.
    pub fn items(&self) -> Vec<TreeItem> {
        let mut stack = vec![];
        for row in self.nodes.iter().rev() {
            let children = (0..row.children).map(|_| stack.pop().unwrap()).collect();
            stack.push(TreeItem::new(row.key, &row.label).with_children(children));
        }
        stack.reverse();
        stack
    }

    pub fn children_mut<'a>(
        &self,
        roots: &'a mut Vec<TreeItem>,
        parent: Option<usize>,
    ) -> &'a mut Vec<TreeItem> {
        let mut items = roots;
        if let Some(i) = parent {
            for j in self.path(i).collect::<Vec<_>>().into_iter().rev() {
                let key = self.nodes[j].key;
                items = &mut items.iter_mut().find(|r| r.key == key).unwrap().children;
            }
        }
        items
    }
    pub fn storage(&self) -> (usize, usize) {
        let model = self.nodes.capacity() * size_of::<Record>()
            + self.index.capacity() * size_of::<(u64, usize)>()
            + self.nodes.iter().map(|r| r.label.capacity()).sum::<usize>();
        (model, self.nodes.iter().map(|r| r.folded.capacity()).sum())
    }
}

#[derive(Default)]
pub(super) struct Projection {
    pub order: Vec<usize>,
    rank: HashMap<usize, usize>,
    pub expanded: HashSet<u64>,
    included: Vec<bool>,
    pub query: String,
}

impl Projection {
    pub fn new(f: &Forest, expanded: HashSet<u64>) -> Self {
        let mut p = Self {
            expanded,
            ..Self::default()
        };
        p.splice(f, 0..0, 0..f.nodes.len());
        p
    }
    pub fn search(f: &Forest, query: String) -> Self {
        let needle = query.to_lowercase();
        let mut included = vec![false; f.nodes.len()];
        let mut expanded = HashSet::new();
        for (i, r) in f.nodes.iter().enumerate().rev() {
            included[i] |= r.folded.contains(&needle);
            if included[i]
                && let Some(parent) = r.parent
            {
                included[parent] = true;
                expanded.insert(f.nodes[parent].key);
            }
        }
        let mut p = Self {
            expanded,
            included,
            query,
            ..Self::default()
        };
        p.splice(f, 0..0, 0..f.nodes.len());
        p
    }
    fn splice(&mut self, f: &Forest, remove: Range<usize>, source: Range<usize>) {
        let mut inserted = vec![];
        let mut i = source.start;
        while i < source.end {
            let r = &f.nodes[i];
            if self.included.is_empty() || self.included[i] {
                inserted.push(i);
                if self.expanded.contains(&r.key) {
                    i += 1;
                    continue;
                }
            }
            i = r.end;
        }
        let start = remove.start;
        for &i in &self.order[remove.clone()] {
            self.rank.remove(&i);
        }
        self.order.splice(remove, inserted);
        for (pos, &id) in self.order.iter().enumerate().skip(start) {
            self.rank.insert(id, pos);
        }
    }
    pub fn disclose(&mut self, f: &Forest, i: usize, open: bool) {
        let r = &f.nodes[i];
        if open {
            self.expanded.insert(r.key);
        } else {
            self.expanded.remove(&r.key);
        }
        if let Some(&at) = self.rank.get(&i) {
            let start = at + 1;
            let end = start + self.order[start..].partition_point(|&j| j < r.end);
            self.splice(f, start..end, if open { i + 1..r.end } else { 0..0 });
        }
    }
    pub fn position(&self, f: &Forest, key: u64) -> Option<usize> {
        self.rank.get(f.index.get(&key)?).copied()
    }
    pub fn key(&self, f: &Forest, index: usize) -> Option<u64> {
        Some(f.nodes[*self.order.get(index)?].key)
    }
    pub fn nearest(&self, f: &Forest, key: u64) -> Option<u64> {
        f.path(*f.index.get(&key)?)
            .find(|id| self.rank.contains_key(id))
            .map(|i| f.nodes[i].key)
    }
}

/// Send this snapshot to a worker. The mutable view never leaves the UI thread.
pub struct ExplorerSearch {
    pub(super) generation: u64,
    pub(super) forest: Arc<Forest>,
    pub(super) query: String,
}
/// Return completed work to the controller that issued the search.
pub struct ExplorerMatches {
    pub(super) generation: u64,
    pub(super) projection: Option<Projection>,
}
impl ExplorerSearch {
    pub fn run(self) -> ExplorerMatches {
        ExplorerMatches {
            generation: self.generation,
            projection: (!self.query.is_empty())
                .then(|| Projection::search(&self.forest, self.query)),
        }
    }
}
