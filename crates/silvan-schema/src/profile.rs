//! Cumulative process-wide work counters for isolated benchmark intervals.
//! CSS reload can compile on a worker while layout and rendering run on the UI thread.

#[derive(Clone, Copy, Debug)]
pub enum Counter {
    NodesVisited,
    NodesRestyled,
    ParagraphsShaped,
    ParagraphsReflowed,
    LayoutPasses,
    StylesheetsCompiled,
    InstanceAllocations,
    InstanceBytes,
    RasterBytes,
    SlugBytes,
    ImageBytes,
    GradientBytes,
    UniformBytes,
}

#[cfg(feature = "devtools")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "devtools")]
static COUNTERS: [AtomicU64; Counter::UniformBytes as usize + 1] =
    [const { AtomicU64::new(0) }; Counter::UniformBytes as usize + 1];

impl Counter {
    /// Record actual work at its implementation site. Compiles away without devtools.
    #[inline(always)]
    pub fn add(self, amount: u64) {
        #[cfg(feature = "devtools")]
        COUNTERS[self as usize].fetch_add(amount, Ordering::Relaxed);
        #[cfg(not(feature = "devtools"))]
        let _ = amount;
    }

    #[cfg(feature = "devtools")]
    pub fn read(self) -> u64 {
        COUNTERS[self as usize].load(Ordering::Relaxed)
    }
}
