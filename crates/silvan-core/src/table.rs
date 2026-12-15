//! Logical record order and navigation, independent of the mounted row window.
use crate::{RowWindow, Signal, VirtualList, signal};
use silvan_schema::Rect;
use std::{cell::Cell, cmp::Ordering, collections::HashMap, ops::Range, rc::Rc};

/// One settled layout of a virtual table, including its overscan rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TableViewport {
    /// Visible body content in logical window pixels, excluding the header and reserved gutters.
    pub body: Rect,
    /// Horizontal table scroll and vertical body scroll in logical pixels.
    pub offset: [f32; 2],
    /// Zero-based, half-open range of mounted records in the current order.
    pub rows: Range<usize>,
    /// Record IDs in the same order as `rows`.
    pub keys: Vec<u64>,
}

/// A header has no record. Columns are zero-based.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TablePosition {
    pub record: Option<u64>,
    pub column: usize,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

struct Order {
    keys: Vec<u64>,
    indices: HashMap<u64, usize>,
    sort: Option<(usize, SortDirection)>,
}
impl Order {
    fn new(keys: Vec<u64>) -> Result<Self, crate::CollectionError> {
        let mut indices = HashMap::with_capacity(keys.len());
        for (duplicate_index, &key) in keys.iter().enumerate() {
            if let Some(first_index) = indices.insert(key, duplicate_index) {
                return Err(crate::CollectionError::DuplicateKey(crate::DuplicateKey {
                    key,
                    first_index,
                    duplicate_index,
                }));
            }
        }
        Ok(Self {
            keys,
            indices,
            sort: None,
        })
    }
}
struct Model {
    rows: VirtualList,
    viewport: Signal<Rc<TableViewport>>,
    columns: usize,
    height: f32,
    order: Signal<Rc<Order>>,
    compare: Box<dyn Fn(usize, u64, u64) -> Ordering>,
    active: Signal<TablePosition>,
    selected: Signal<Option<u64>>,
    pinned: Signal<bool>,
    reveal: Cell<bool>,
}
/// One mounted table's navigation and sort state. Application data is indexed by record key.
#[derive(Clone)]
pub struct VirtualTable(Rc<Model>);
impl VirtualTable {
    #[doc(hidden)]
    pub fn new(
        keys: Vec<u64>,
        columns: usize,
        height: f32,
        overscan: usize,
        compare: impl Fn(usize, u64, u64) -> Ordering + 'static,
    ) -> Result<Self, crate::CollectionError> {
        if columns == 0 {
            return Err(crate::CollectionError::NoColumns);
        }
        let rows = VirtualList::new(keys.len(), height, overscan)?;
        let order = Order::new(keys)?;
        Ok(Self(Rc::new(Model {
            rows,
            viewport: signal(Rc::default()),
            columns,
            height,
            order: signal(Rc::new(order)),
            compare: Box::new(compare),
            active: signal(TablePosition::default()),
            selected: signal(None),
            pinned: signal(false),
            reveal: Cell::default(),
        })))
    }
    pub fn window(&self) -> RowWindow {
        self.0.rows.window()
    }
    /// Compatibility spelling for [Self::mounted_keys]. Includes overscan.
    pub fn visible_keys(&self) -> Vec<u64> {
        self.mounted_keys()
    }
    /// Current keys including overscan. For clipped rows use [Self::window]'s
    /// intersecting and fully_visible ranges.
    pub fn mounted_keys(&self) -> Vec<u64> {
        self.0.order.get().keys[self.window().rows].to_vec()
    }
    /// Read the last completed layout. A binding that reads this snapshot
    /// follows partial-row scrolling even when [Self::window] stays unchanged.
    /// Before the first view refresh the snapshot is empty.
    pub fn viewport(&self) -> TableViewport {
        self.0.viewport.get().as_ref().clone()
    }
    pub(crate) fn publish_viewport(&self, body: Rect, offset: [f32; 2]) -> bool {
        let rows = self.window().rows;
        let order = self.0.order.get();
        let keys = &order.keys[rows.clone()];
        // Comparing the previous frame should not copy the mounted key
        // vector on every unrelated input or unchanged layout pass.
        let old = self.0.viewport.get();
        if old.body == body && old.offset == offset && old.rows == rows && old.keys == keys {
            return false;
        }
        self.0.viewport.set(Rc::new(TableViewport {
            body,
            offset,
            rows,
            keys: keys.to_vec(),
        }));
        true
    }
    pub fn row_count(&self) -> usize {
        self.0.order.get().keys.len()
    }
    pub fn column_count(&self) -> usize {
        self.0.columns
    }
    /// Keep the first column and its header at the left edge while the
    /// other columns scroll. Takes effect on the next input view refresh.
    /// Pinning is off by default.
    pub fn set_first_column_pinned(&self, pinned: bool) {
        self.0.pinned.set(pinned);
    }
    pub fn first_column_pinned(&self) -> bool {
        self.0.pinned.get()
    }
    pub fn row_index(&self, key: u64) -> Option<usize> {
        self.0.order.get().indices.get(&key).copied()
    }
    pub fn selected(&self) -> Option<u64> {
        self.0.selected.get()
    }
    pub fn active(&self) -> TablePosition {
        self.0.active.get()
    }
    /// Sorted column and direction. Reading in a binding subscribes to order changes.
    pub fn sort(&self) -> Option<(usize, SortDirection)> {
        self.0.order.get().sort
    }
    /// The first activation sorts ascending, and repeated activation reverses the order.
    pub fn sort_by_column(&self, column: usize) -> Result<(), crate::CollectionError> {
        if column >= self.column_count() {
            return Err(crate::CollectionError::UnknownColumn(column));
        }
        let old = self.0.order.get();
        let direction = if old.sort == Some((column, SortDirection::Ascending)) {
            SortDirection::Descending
        } else {
            SortDirection::Ascending
        };
        self.update_order(old.keys.clone(), Some((column, direction)), true)
    }

    /// Replace the entire record set, reapplying the current sort without
    /// reversing it. Duplicate keys and non-finite extents leave the table
    /// untouched. The comparator must be able to look up every incoming key.
    ///
    /// A surviving selection follows its key. If the active key disappears,
    /// activity moves to that column's header. Refresh the owning input view
    /// after a change outside an event handler to reconcile the mounted rows.
    pub fn replace_keys(&self, keys: Vec<u64>) -> Result<(), crate::CollectionError> {
        self.update_order(keys, self.sort(), false)
    }

    fn update_order(
        &self,
        keys: Vec<u64>,
        sort: Option<(usize, SortDirection)>,
        sorting: bool,
    ) -> Result<(), crate::CollectionError> {
        let mut next = Order::new(keys)?;
        if let Some((column, direction)) = sort {
            next.keys.sort_by(|a, b| {
                let rank = (self.0.compare)(column, *a, *b);
                if direction == SortDirection::Ascending {
                    rank
                } else {
                    rank.reverse()
                }
            });
            for (index, key) in next.keys.iter().enumerate() {
                *next.indices.get_mut(key).unwrap() = index;
            }
            next.sort = sort;
        }
        // No fallible work after the list accepts the new extent.
        self.0.rows.set_count(next.keys.len())?;
        if self
            .selected()
            .is_some_and(|key| !next.indices.contains_key(&key))
        {
            self.0.selected.set(None);
        }
        let active = self.active();
        if active
            .record
            .is_some_and(|key| !next.indices.contains_key(&key))
        {
            self.0.active.set(TablePosition {
                record: None,
                ..active
            });
            self.request_reveal();
        } else if sorting && active.record.is_some() {
            self.request_reveal();
        }
        self.0.order.set(Rc::new(next));
        // The keyed binding can run before the next layout pass. Reconcile
        // directly to the clamped window, never through a stale slice.
        if self.0.reveal.get() {
            let (offset, height) = self.0.rows.placement();
            if let Some(offset) = self.reveal_offset(offset, height) {
                self.0.rows.place(offset, height);
            }
        }
        Ok(())
    }
    pub fn select(&self, position: TablePosition) -> bool {
        if position.column >= self.column_count()
            || position
                .record
                .is_some_and(|key| self.row_index(key).is_none())
        {
            return false;
        }
        self.0.active.set(position);
        if let Some(key) = position.record
            && Some(key) != self.selected()
        {
            self.0.selected.set(Some(key));
        }
        self.0.reveal.set(true);
        true
    }
    pub(crate) fn place(&self, offset: f32, height: f32) -> bool {
        self.0.rows.place(offset, height)
    }
    pub(crate) fn take_reveal(&self) -> bool {
        self.0.reveal.replace(false)
    }
    pub(crate) fn request_reveal(&self) {
        self.0.reveal.set(true)
    }
    pub(crate) fn reveal_offset(&self, offset: f32, height: f32) -> Option<f32> {
        if height <= 0. {
            return None;
        }
        let index = self.row_index(self.active().record?)?;
        let y = index as f32 * self.0.height;
        Some(offset.min(y).max(y + self.0.height.min(height) - height))
    }
    pub(crate) fn navigate(&self, key: &str, shortcut: bool, height: f32) -> bool {
        let order = self.0.order.get();
        let mut pos = self.active();
        let mut row = pos.record.map_or(0, |r| order.indices[&r] + 1);
        let end = order.keys.len();
        let page = (height / self.0.height).floor().max(1.) as usize;
        match key {
            "ArrowLeft" => pos.column = pos.column.saturating_sub(1),
            "ArrowRight" => pos.column = (pos.column + 1).min(self.column_count() - 1),
            "ArrowDown" => row = (row + 1).min(end),
            "ArrowUp" => row = row.saturating_sub(1),
            "PageUp" => row = row.saturating_sub(page),
            "PageDown" => row = row.saturating_add(page).min(end),
            "Home" => {
                pos.column = 0;
                if shortcut {
                    row = 0
                }
            }
            "End" => {
                pos.column = self.column_count() - 1;
                if shortcut {
                    row = end
                }
            }
            _ => return false,
        }
        pos.record = row.checked_sub(1).map(|i| order.keys[i]);
        self.select(pos)
    }
}
