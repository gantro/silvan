//! Delayed timestamp results. Never map synchronously in the presentation loop.
use std::{
    sync::{Arc, OnceLock},
    time::{Duration, Instant},
};
use wgpu::*;

/// Quiescent device counts after collecting retired textures and draining submissions.
#[derive(Debug, Default, Clone, Copy)]
pub struct DeviceSnapshot {
    pub allocated_bytes: Option<u64>,
    pub glyph_bytes: usize,
    pub producer_bindings: usize,
    pub producer_targets: usize,
}

/// Timing of one FIFO submission. GPU intervals arrive asynchronously.
/// A missing result is never interpreted as a zero-duration frame.
#[derive(Clone, Debug)]
pub struct SurfaceProfile {
    pub acquire: Duration,
    pub encode: Duration,
    pub submit: Duration,
    pub submitted: Instant,
    pub draws: u32,
    pub gpu: Arc<OnceLock<[Duration; 3]>>,
}

pub(crate) struct Timer {
    pub queries: QuerySet,
    resolve: Buffer,
}
impl Timer {
    pub fn new(device: &Device) -> Option<Self> {
        if !device
            .features()
            .contains(Features::TIMESTAMP_QUERY | Features::TIMESTAMP_QUERY_INSIDE_ENCODERS)
        {
            return None;
        }
        Some(Self {
            queries: device.create_query_set(&QuerySetDescriptor {
                label: Some("Producer and composition"),
                ty: QueryType::Timestamp,
                count: 4,
            }),
            resolve: device.create_buffer(&BufferDescriptor {
                label: Some("Frame timestamp resolve"),
                size: 32,
                usage: BufferUsages::QUERY_RESOLVE | BufferUsages::COPY_SRC,
                mapped_at_creation: false,
            }),
        })
    }

    pub fn finish(
        &self,
        encoder: &mut CommandEncoder,
        device: &Device,
        period: f32,
        result: Arc<OnceLock<[Duration; 3]>>,
    ) {
        let read = device.create_buffer(&BufferDescriptor {
            label: Some("Frame timestamp readback"),
            size: 32,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        encoder.resolve_query_set(&self.queries, 0..4, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &read, 0, 32);
        let buffer = read.clone();
        encoder.map_buffer_on_submit(&read, MapMode::Read, .., move |mapped| {
            if mapped.is_err() {
                return;
            }
            let Ok(bytes) = buffer.slice(..).get_mapped_range() else {
                return;
            };
            let [paint, end, start, external] = std::array::from_fn(|i| {
                u64::from_ne_bytes(bytes[i * 8..i * 8 + 8].try_into().unwrap())
            });
            if start <= external && external <= paint && paint < end {
                // External passes, Silvan passes, and their full span including any gap.
                let _ = result.set(
                    [external - start, end - paint, end - start]
                        .map(|ticks| Duration::from_secs_f64(ticks as f64 * period as f64 * 1e-9)),
                );
            }
        });
    }
}
