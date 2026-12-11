//! Logical record order and navigation, independent of the mounted row window.
use crate::{RowWindow, Signal, VirtualList, signal};
use std::{cell::Cell, cmp::Ordering, collections::HashMap, rc::Rc};

/// A header has no record. Columns are zero-based.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TablePosition {
    pub record: Option<u64>,
    pub column: usize,
}
struct Order {
    keys: Vec<u64>,
    indices: HashMap<u64, usize>,
    sort: Option<(usize, bool)>,
}
impl Order {
    fn new(keys: Vec<u64>, sort: Option<(usize, bool)>) -> Self {
        let indices = keys.iter().enumerate().map(|(i, &key)| (key, i)).collect();
        Self {
            keys,
            indices,
            sort,
        }
    }
}
struct Model {
    rows: VirtualList,
    columns: usize,
    height: f32,
    order: Signal<Rc<Order>>,
    compare: Box<dyn Fn(usize, u64, u64) -> Ordering>,
    active: Cell<TablePosition>,
    selected: Signal<Option<u64>>,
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
    ) -> Result<Self, &'static str> {
        if columns == 0 {
            return Err("a table requires at least one column");
        }
        let rows = VirtualList::new(keys.len(), height, overscan)?;
        let order = Order::new(keys, None);
        if order.keys.len() != order.indices.len() {
            return Err("duplicate table record key");
        }
        Ok(Self(Rc::new(Model {
            rows,
            columns,
            height,
            order: signal(Rc::new(order)),
            compare: Box::new(compare),
            active: Cell::default(),
            selected: signal(None),
            reveal: Cell::default(),
        })))
    }
    pub fn window(&self) -> RowWindow {
        self.0.rows.window().get()
    }
    pub fn visible_keys(&self) -> Vec<u64> {
        self.0.order.get().keys[self.window().rows].to_vec()
    }
    pub fn row_count(&self) -> usize {
        self.0.order.get().keys.len()
    }
    pub fn column_count(&self) -> usize {
        self.0.columns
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
    /// Sorted column and whether it is ascending.
    pub fn sort(&self) -> Option<(usize, bool)> {
        self.0.order.get().sort
    }
    /// The first activation sorts ascending, and repeated activation reverses the order.
    pub fn sort_by_column(&self, column: usize) -> Result<(), &'static str> {
        if column >= self.column_count() {
            return Err("unknown table column");
        }
        let old = self.0.order.get();
        let ascending = old.sort != Some((column, true));
        let mut keys = old.keys.clone();
        keys.sort_by(|a, b| {
            let rank = (self.0.compare)(column, *a, *b);
            if ascending { rank } else { rank.reverse() }
        });
        self.0
            .order
            .set(Rc::new(Order::new(keys, Some((column, ascending)))));
        self.0.reveal.set(self.active().record.is_some());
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
