//! Sample once after each set_scene + render pair. Keep reporting outside frame timing.
use silvan::{InstanceUpload, OffscreenRenderer, ReadbackProfile};
use std::time::Duration;

#[derive(Default)]
pub struct Readbacks {
    samples: Vec<ReadbackProfile>,
    uploads: Vec<InstanceUpload>,
}

impl Readbacks {
    pub fn record(&mut self, renderer: &OffscreenRenderer) {
        self.samples
            .push(renderer.last_readback().expect("profiled frame"));
        self.uploads.push(renderer.last_instance_upload());
    }

    pub fn report(&self, metric: impl Fn(&str, f64)) {
        let timing = |name: &str, mut times: Vec<Duration>| {
            if !times.is_empty() {
                times.sort_unstable();
                let p95 = times[(times.len() * 95).div_ceil(100) - 1];
                metric(&format!("{name}_p95_ms"), p95.as_secs_f64() * 1000.);
            }
        };
        timing(
            "instance_upload",
            self.uploads.iter().filter_map(|u| u.cpu_time).collect(),
        );
        timing("finish", self.samples.iter().map(|s| s.finish).collect());
        timing("submit", self.samples.iter().map(|s| s.submit).collect());
        timing(
            "map_request",
            self.samples.iter().map(|s| s.map_request).collect(),
        );
        timing("wait", self.samples.iter().map(|s| s.wait).collect());
        timing(
            "map_finish",
            self.samples.iter().map(|s| s.map_finish).collect(),
        );
        timing(
            "pixel_copy",
            self.samples.iter().map(|s| s.pixel_copy).collect(),
        );
        timing("unmap", self.samples.iter().map(|s| s.unmap).collect());
        timing(
            "gpu_copy",
            self.samples.iter().filter_map(|s| s.gpu_copy).collect(),
        );
        metric(
            "instance_payload_bytes",
            self.uploads.iter().map(|u| u.payload_bytes).sum::<u64>() as f64,
        );
        metric(
            "instance_written_bytes",
            self.uploads.iter().map(|u| u.written_bytes).sum::<u64>() as f64,
        );
        metric(
            "instance_write_calls",
            self.uploads.iter().map(|u| u.write_calls).sum::<u64>() as f64,
        );
        metric(
            "instance_changed_ranges",
            self.uploads.iter().map(|u| u.changed_ranges).sum::<u64>() as f64,
        );
    }
}
