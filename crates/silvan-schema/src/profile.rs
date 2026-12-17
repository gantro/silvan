//! Cumulative process-wide work counters for isolated benchmark intervals.
//! CSS reload can compile on a worker while layout and rendering run on the UI thread.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    DependencyInspections,
    DependencyAdds,
    DependencyRemovals,
    EffectEvaluations,
    EditorScans,
    ProjectedNodes,
    PaintedNodes,
    CanvasPatches,
    SemanticVisits,
    EffectCleanupNs,
    InputRefreshNs,
    SignalFlushNs,
    LayoutUpdateNs,
    PaintNs,
    ProjectionNs,
}

#[cfg(feature = "devtools")]
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(feature = "devtools")]
static COUNTERS: [AtomicU64; Counter::ProjectionNs as usize + 1] =
    [const { AtomicU64::new(0) }; Counter::ProjectionNs as usize + 1];

#[cfg(feature = "devtools")]
type Trace = std::collections::HashMap<(crate::NodeId, Counter), u64>;
#[cfg(feature = "devtools")]
thread_local! {
    static TRACE: std::cell::RefCell<Option<Trace>> = const { std::cell::RefCell::new(None) };
}

impl Counter {
    /// Record per-node work on this thread for a diagnostic replay. Aggregate
    /// by subtree using the mounted IDs captured before the measured interval.
    #[cfg(feature = "devtools")]
    pub fn trace<T>(f: impl FnOnce() -> T) -> (T, Trace) {
        struct Restore(Option<Trace>);
        impl Drop for Restore {
            fn drop(&mut self) {
                TRACE.set(self.0.take());
            }
        }
        let _restore = Restore(TRACE.replace(Some(Trace::new())));
        (f(), TRACE.take().unwrap())
    }

    #[inline(always)]
    pub fn at(self, id: crate::NodeId, amount: u64) {
        self.add(amount);
        #[cfg(feature = "devtools")]
        TRACE.with_borrow_mut(|trace| {
            if let Some(trace) = trace {
                *trace.entry((id, self)).or_default() += amount;
            }
        });
        #[cfg(not(feature = "devtools"))]
        let _ = id;
    }

    #[inline(always)]
    pub fn measure<T>(self, id: crate::NodeId, f: impl FnOnce() -> T) -> T {
        #[cfg(feature = "devtools")]
        let start = std::time::Instant::now();
        let result = f();
        #[cfg(feature = "devtools")]
        self.at(id, start.elapsed().as_nanos() as u64);
        #[cfg(not(feature = "devtools"))]
        let _ = id;
        result
    }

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
