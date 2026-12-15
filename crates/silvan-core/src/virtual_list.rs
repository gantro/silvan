//! Fixed-height, index-keyed rows. Only the two spacers represent offscreen items.
use crate::{Signal, signal};
use std::{cell::Cell, ops::Range};

#[derive(Clone, Debug, PartialEq)]
pub struct RowWindow {
    pub rows: Range<usize>,
    pub before: f32,
    pub after: f32,
}

pub struct VirtualList {
    count: Cell<usize>,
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
        Ok(Self {
            count: Cell::new(count),
            row_height,
            overscan,
            window: signal(RowWindow {
                rows: 0..0,
                before: 0.,
                after: count as f32 * row_height,
            }),
        })
    }
    pub fn window(&self) -> Signal<RowWindow> {
        self.window.clone()
    }
    pub(crate) fn set_count(&self, count: usize) -> Result<(), crate::CollectionError> {
        if !(count as f32 * self.row_height).is_finite() {
            return Err(crate::CollectionError::ExtentOverflow);
        }
        self.count.set(count);
        Ok(())
    }
    pub(crate) fn place(&self, offset: f32, height: f32) -> bool {
        let count = self.count.get();
        let h = f64::from(self.row_height);
        let height = f64::from(height.max(0.));
        let offset = f64::from(offset).clamp(0., (count as f64 * h - height).max(0.));
        let rows = if height == 0. {
            0..0
        } else {
            let first = ((offset / h).floor() as usize).saturating_sub(self.overscan);
            let end = (((offset + height) / h).ceil() as usize).saturating_add(self.overscan);
            first.min(count)..end.min(count)
        };
        let window = RowWindow {
            before: rows.start as f32 * self.row_height,
            after: (count - rows.end) as f32 * self.row_height,
            rows,
        };
        if self.window.get() == window {
            return false;
        }
        self.window.set(window);
        true
    }
}
