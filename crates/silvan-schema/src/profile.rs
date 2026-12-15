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

/// Internal renderer probes, kept separate from the facade's work counters.
#[doc(hidden)]
#[derive(Clone, Copy)]
pub enum RenderMetric {
    AdapterNs,
    DeviceNs,
    PipelineNs,
    Commands,
    ComparedBytes,
}
#[cfg(feature = "devtools")]
static RENDER: [AtomicU64; RenderMetric::ComparedBytes as usize + 1] =
    [const { AtomicU64::new(0) }; RenderMetric::ComparedBytes as usize + 1];

impl RenderMetric {
    #[inline(always)]
    pub fn add(self, amount: u64) {
        #[cfg(feature = "devtools")]
        RENDER[self as usize].fetch_add(amount, Ordering::Relaxed);
        #[cfg(not(feature = "devtools"))]
        let _ = amount;
    }

    #[cfg(feature = "devtools")]
    pub fn read(self) -> u64 {
        RENDER[self as usize].load(Ordering::Relaxed)
    }

    #[inline(always)]
    pub fn measure<T>(self, f: impl FnOnce() -> T) -> T {
        #[cfg(feature = "devtools")]
        let start = std::time::Instant::now();
        let result = f();
        #[cfg(feature = "devtools")]
        self.add(start.elapsed().as_nanos() as u64);
        result
    }
}
