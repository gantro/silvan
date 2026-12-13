use std::time::{Duration, Instant};

#[derive(Default)]
pub(crate) struct FrameScheduler {
    dirty: bool,
    requested: bool,
    retry_at: Option<Instant>,
    // Physical cursor position and the scale when that sample arrived.
    pending_move: Option<([f64; 2], f64)>,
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

    pub fn queue_move(&mut self, position: [f64; 2], scale: f64) {
        self.pending_move = Some((position, scale));
        self.invalidate();
    }

    pub fn take_move(&mut self) -> Option<([f64; 2], f64)> {
        self.pending_move.take()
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
    fn drag_bursts_replace_pending_positions_without_losing_the_redraw() {
        let now = Instant::now();
        let mut frames = FrameScheduler::default();
        frames.queue_move([0., 20.], 1.);
        assert_eq!(frames.next(true, now), Wake::Request);
        for x in 1..=480 {
            frames.queue_move([f64::from(x), 30.], 1.5);
            assert_eq!(frames.next(true, now), Wake::Wait);
        }
        assert_eq!(frames.take_move(), Some(([480., 30.], 1.5)));
        assert_eq!(frames.take_move(), None);
        frames.redraw_received();
        assert_eq!(frames.next(true, now), Wake::Wait);

        // A release can consume the move before the redraw request.
        frames.queue_move([490., 30.], 1.5);
        assert_eq!(frames.take_move(), Some(([490., 30.], 1.5)));
        assert_eq!(frames.next(true, now), Wake::Request);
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
