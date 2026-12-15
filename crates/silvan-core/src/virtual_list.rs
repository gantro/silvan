//! Fixed-height, index-keyed rows. Only the two spacers represent offscreen items.
use crate::{Signal, signal};
use std::{cell::Cell, ops::Range, rc::Rc};

/// Half-open indices in the current order. A snapshot can be edited locally
/// without changing its controller. All ranges are empty before placement.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowWindow {
    /// Mounted rows, including overscan on each available side.
    pub rows: Range<usize>,
    /// Rows with positive intersection with the body, excluding overscan.
    pub intersecting: Range<usize>,
    /// Rows whose entire height fits in the body.
    pub fully_visible: Range<usize>,
    pub before: f32,
    pub after: f32,
}

/// Clones observe and update the same fixed-height list. Use one list per mount.
#[derive(Clone)]
pub struct VirtualList(Rc<Model>);

struct Model {
    count: Signal<usize>,
    placement: Cell<(f32, f32)>,
    row_height: f32,
    overscan: usize,
    window: Signal<RowWindow>,
}

impl VirtualList {
    pub fn new(
        count: usize,
        row_height: f32,
        overscan: usize,
    ) -> Result<Self, crate::CollectionError> {
        if !row_height.is_finite() || row_height <= 0. {
            return Err(crate::CollectionError::InvalidHeight);
        }
        if !(count as f32 * row_height).is_finite() {
            return Err(crate::CollectionError::ExtentOverflow);
        }
        Ok(Self(Rc::new(Model {
            count: signal(count),
            placement: Cell::default(),
            row_height,
            overscan,
            window: signal(RowWindow {
                after: count as f32 * row_height,
                ..Default::default()
            }),
        })))
    }
    /// Read a snapshot. A binding automatically follows range or spacer changes.
    pub fn window(&self) -> RowWindow {
        self.0.window.get()
    }
    pub fn row_count(&self) -> usize {
        self.0.count.get()
    }
    /// Validate the full extent before publishing a new count and clamped window.
    /// Refresh the owning input view after changes outside event handlers.
    pub fn set_count(&self, count: usize) -> Result<(), crate::CollectionError> {
        if !(count as f32 * self.0.row_height).is_finite() {
            return Err(crate::CollectionError::ExtentOverflow);
        }
        if self.row_count() != count {
            self.0.count.set(count);
            let (offset, height) = self.placement();
            self.place(offset, height);
        }
        Ok(())
    }
    pub(crate) fn placement(&self) -> (f32, f32) {
        self.0.placement.get()
    }
    pub(crate) fn place(&self, offset: f32, height: f32) -> bool {
        let count = self.row_count();
        let h = f64::from(self.0.row_height);
        let height = f64::from(height.max(0.));
        let offset = f64::from(offset).clamp(0., (count as f64 * h - height).max(0.));
        self.0.placement.set((offset as f32, height as f32));
        let (rows, intersecting, fully_visible) = if height == 0. {
            (0..0, 0..0, 0..0)
        } else {
            let top = offset / h;
            let bottom = (offset + height) / h;
            let first = (top.floor() as usize).min(count);
            let end = (bottom.ceil() as usize).min(count);
            let start = (top.ceil() as usize).min(count);
            let stop = (bottom.floor() as usize).clamp(start, count);
            let mounted = first.saturating_sub(self.0.overscan)
                ..end.saturating_add(self.0.overscan).min(count);
            (mounted, first..end, start..stop)
        };
        let window = RowWindow {
            before: rows.start as f32 * self.0.row_height,
            after: (count - rows.end) as f32 * self.0.row_height,
            rows,
            intersecting,
            fully_visible,
        };
        if self.window() == window {
            return false;
        }
        self.0.window.set(window);
        true
    }
}
