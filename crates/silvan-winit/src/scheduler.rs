use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct FrameScheduler {
    dirty: bool,
    requested: bool,
    retry_at: Option<Instant>,
}

#[derive(Debug, PartialEq)]
pub(crate) enum Wake {
    Wait,
    At(Instant),
    Request,
}

impl FrameScheduler {
    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub fn redraw_received(&mut self) {
        self.requested = false;
        self.dirty = false;
        self.retry_at = None;
    }

    pub fn retry(&mut self, now: Instant) {
        self.dirty = true;
        self.retry_at = Some(now + Duration::from_millis(50));
    }

    pub fn next(&mut self, drawable: bool, now: Instant) -> Wake {
        if !drawable {
            self.requested = false;
            return Wake::Wait;
        }
        if !self.dirty || self.requested {
            return Wake::Wait;
        }
        if let Some(at) = self.retry_at.filter(|at| *at > now) {
            return Wake::At(at);
        }
        self.requested = true;
        Wake::Request
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_changes_and_sleeps_after_present() {
        let now = Instant::now();
        let mut frames = FrameScheduler::default();
        assert_eq!(frames.next(true, now), Wake::Wait);
        frames.invalidate();
        frames.invalidate();
        assert_eq!(frames.next(true, now), Wake::Request);
        frames.invalidate();
        assert_eq!(frames.next(true, now), Wake::Wait);
        frames.redraw_received();
        assert_eq!(frames.next(true, now), Wake::Wait);
    }

    #[test]
    fn retries_wait_and_hidden_windows_do_not_spin() {
        let now = Instant::now();
        let mut frames = FrameScheduler::default();
        frames.retry(now);
        let Wake::At(deadline) = frames.next(true, now) else {
            panic!("expected a delayed retry")
        };
        assert_eq!(frames.next(false, deadline), Wake::Wait);
        assert_eq!(frames.next(true, deadline), Wake::Request);
        frames.redraw_received();
        assert_eq!(frames.next(true, deadline), Wake::Wait);
    }
}
