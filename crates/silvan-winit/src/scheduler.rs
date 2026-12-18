use std::time::{Duration, Instant};

/// Scheduling evidence for one window. Native events are classified by kind
/// only. A native paint can race a pending request, so these are observations.
#[cfg(feature = "devtools")]
#[derive(Clone, Copy, Debug, Default)]
pub struct RedrawState {
    /// True even when another invalidation was coalesced before or after recovery.
    pub device_recovery: bool,
    pub first_cause: Option<&'static str>,
    pub last_cause: Option<&'static str>,
    pub invalidated_at: Option<Instant>,
    pub requested_at: Option<Instant>,
    pub native_event: Option<&'static str>,
    pub native_at: Option<Instant>,
}

#[derive(Default)]
pub(crate) struct FrameScheduler {
    #[cfg(feature = "devtools")]
    pub trace: RedrawState,
    dirty: bool,
    requested: bool,
    retry_at: Option<Instant>,
    period: Option<Duration>,
    frame_start: Option<Instant>,
    monitor_checked: Option<Instant>,
    pending: Option<Sample>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Sample {
    /// Physical cursor position and scale at delivery.
    Move {
        position: [f64; 2],
        scale: f64,
        left: bool,
    },
    /// Logical viewport size at delivery.
    Resize([f32; 2]),
}

impl Sample {
    pub fn movement(position: [f64; 2], scale: f64) -> Self {
        Self::Move {
            position,
            scale,
            left: false,
        }
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Wake {
    Wait,
    At(Instant),
    Request,
}

impl FrameScheduler {
    pub fn invalidate_for(&mut self, _cause: &'static str) {
        #[cfg(feature = "devtools")]
        {
            if !self.dirty {
                self.trace.invalidated_at = Some(Instant::now());
                self.trace.first_cause = Some(_cause);
            }
            self.trace.last_cause = Some(_cause);
            self.trace.device_recovery |= _cause == "device-recovery";
        }
        self.dirty = true;
    }

    #[cfg(test)]
    fn invalidate(&mut self) {
        self.invalidate_for("test");
    }

    /// Only consecutive samples of the same kind can replace each other.
    /// On a change of kind, flush the queued sample before normal dispatch.
    pub fn try_queue(&mut self, sample: Sample) -> bool {
        if self
            .pending
            .is_some_and(|last| std::mem::discriminant(&last) != std::mem::discriminant(&sample))
        {
            return false;
        }
        self.pending = Some(sample);
        self.invalidate_for(match sample {
            Sample::Move { .. } => "pointer",
            Sample::Resize(_) => "resize",
        });
        true
    }

    /// Crossing the window edge during capture changes hover and whether
    /// release cancels. Keep that state with the move until another position
    /// supersedes it. CursorEntered itself carries no position.
    pub fn cursor_boundary(&mut self, leaving: bool) -> bool {
        if let Some(Sample::Move { left, .. }) = &mut self.pending {
            *left |= leaving;
            return true;
        }
        false
    }

    pub fn take_input(&mut self) -> Option<Sample> {
        self.pending.take()
    }

    pub fn monitor_changed(&mut self) {
        self.monitor_checked = None;
        self.period = None;
    }

    pub fn begin_frame(&mut self, window: &winit::window::Window, now: Instant) {
        // Query the display on a move and occasionally during continuous
        // rendering. Never poll for display changes on an idle window.
        if self
            .monitor_checked
            .is_none_or(|at| now.duration_since(at) >= Duration::from_secs(1))
        {
            self.set_refresh_rate(
                window
                    .current_monitor()
                    .and_then(|m| m.refresh_rate_millihertz()),
            );
            self.monitor_checked = Some(now);
        }
        self.redraw_received(now);
    }

    fn set_refresh_rate(&mut self, millihertz: Option<u32>) {
        // Some window systems cannot report a rate. Let FIFO pace those surfaces.
        self.period = millihertz
            .filter(|&hz| hz != 0)
            .map(|hz| Duration::from_nanos(1_000_000_000_000 / u64::from(hz)));
    }

    fn redraw_received(&mut self, now: Instant) {
        // Measure from frame start so acquisition and rendering consume the
        // current interval. Absorb small wake-up delays without accumulating
        // timer drift. Re-anchor after an idle period or missed frame.
        self.frame_start = Some(match (self.frame_start, self.period) {
            (Some(start), Some(period))
                if self.requested && now >= start + period && now < start + period + period / 2 =>
            {
                start + period
            }
            _ => now,
        });
        self.requested = false;
        self.dirty = false;
        #[cfg(feature = "devtools")]
        {
            self.trace = RedrawState::default();
        }
        self.retry_at = None;
    }

    pub fn retry(&mut self, now: Instant) {
        self.invalidate_for("surface-retry");
        self.retry_at = Some(now + Duration::from_millis(50));
    }

    pub fn next(&mut self, drawable: bool, now: Instant) -> Wake {
        if !drawable {
            self.requested = false;
            #[cfg(feature = "devtools")]
            {
                self.trace.requested_at = None;
            }
            self.frame_start = None;
            return Wake::Wait;
        }
        if !self.dirty || self.requested {
            return Wake::Wait;
        }
        let next_frame = self
            .frame_start
            .zip(self.period)
            .map(|(start, period)| start + period);
        if let Some(at) = self.retry_at.max(next_frame).filter(|at| *at > now) {
            return Wake::At(at);
        }
        self.requested = true;
        #[cfg(feature = "devtools")]
        {
            self.trace.requested_at = Some(now);
        }
        Wake::Request
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "devtools")]
    #[test]
    fn trace_separates_queued_work_from_native_exposure() {
        let mut frames = FrameScheduler::default();
        frames.invalidate_for("open");
        frames.invalidate_for("device-recovery");
        frames.invalidate_for("focus-lost");
        let now = Instant::now();
        assert_eq!(frames.next(true, now), Wake::Request);
        assert_eq!(frames.trace.first_cause, Some("open"));
        assert!(frames.trace.device_recovery);
        assert_eq!(frames.trace.last_cause, Some("focus-lost"));
        assert_eq!(frames.trace.requested_at, Some(now));
        frames.redraw_received(now);
        assert!(!frames.trace.device_recovery);
        assert!(frames.trace.first_cause.is_none());
        assert!(frames.trace.requested_at.is_none());
        assert_eq!(frames.next(true, now), Wake::Wait);
    }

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
        frames.redraw_received(now);
        assert_eq!(frames.next(true, now), Wake::Wait);
    }

    #[test]
    fn drag_bursts_replace_pending_positions_without_losing_the_redraw() {
        for scale in [1., 1.5, 2.] {
            check_drag_burst(scale);
        }
    }
    fn check_drag_burst(scale: f64) {
        let now = Instant::now();
        let mut frames = FrameScheduler::default();
        assert!(frames.try_queue(Sample::movement([0., 20.], scale)));
        assert_eq!(frames.next(true, now), Wake::Request);
        for x in 1..=480 {
            assert!(frames.try_queue(Sample::movement([f64::from(x), 30.], scale)));
            assert_eq!(frames.next(true, now), Wake::Wait);
        }
        assert_eq!(
            frames.take_input(),
            Some(Sample::movement([480., 30.], scale))
        );
        assert_eq!(frames.take_input(), None);
        frames.redraw_received(now);
        assert_eq!(frames.next(true, now), Wake::Wait);

        // A release can consume the move before the redraw request.
        assert!(frames.try_queue(Sample::movement([490., 30.], scale)));
        assert_eq!(
            frames.take_input(),
            Some(Sample::movement([490., 30.], scale))
        );
        assert_eq!(frames.next(true, now), Wake::Request);
    }

    #[test]
    fn resize_and_drag_flush_each_other_in_event_order() {
        let mut frames = FrameScheduler::default();
        let movement = Sample::movement([120., 90.], 1.5);
        let resize = Sample::Resize([800., 600.]);
        assert!(frames.try_queue(Sample::Resize([640., 480.])));
        assert!(frames.try_queue(resize));
        assert!(!frames.try_queue(movement));
        assert_eq!(frames.take_input(), Some(resize));
        assert!(frames.try_queue(movement));
        assert!(!frames.try_queue(resize));
        assert_eq!(frames.take_input(), Some(movement));
        assert_eq!(frames.take_input(), None);
    }

    #[test]
    fn captured_motion_preserves_a_final_leave_until_a_new_position_arrives() {
        let mut frames = FrameScheduler::default();
        assert!(!frames.cursor_boundary(true));
        let movement = Sample::movement([80., 20.], 2.);
        assert!(frames.try_queue(movement));
        assert!(frames.cursor_boundary(true));
        assert!(frames.cursor_boundary(false));
        assert!(matches!(
            frames.take_input(),
            Some(Sample::Move { left: true, .. })
        ));
        assert!(frames.try_queue(movement));
        assert!(frames.cursor_boundary(true));
        assert!(frames.cursor_boundary(false));
        let returned = Sample::movement([25., 10.], 2.);
        assert!(frames.try_queue(returned));
        assert_eq!(frames.take_input(), Some(returned));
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
        frames.redraw_received(deadline);
        assert_eq!(frames.next(true, deadline), Wake::Wait);
    }

    #[test]
    fn dirty_windows_follow_their_own_displays_and_retime_on_move() {
        let now = Instant::now();
        let mut slow = FrameScheduler::default();
        let mut fast = FrameScheduler::default();
        for (frames, rate) in [(&mut slow, 60_000), (&mut fast, 120_000)] {
            frames.set_refresh_rate(Some(rate));
            frames.redraw_received(now);
            assert_eq!(frames.next(true, now), Wake::Wait);
            frames.invalidate();
        }
        let tick = now + Duration::from_nanos(8_333_333);
        assert_eq!(fast.next(true, tick), Wake::Request);
        assert_eq!(
            slow.next(true, tick),
            Wake::At(now + Duration::from_nanos(16_666_666))
        );
        slow.set_refresh_rate(Some(144_000));
        assert_eq!(slow.next(true, tick), Wake::Request);
        fast.redraw_received(tick);
        assert_eq!(fast.next(true, tick), Wake::Wait);
    }

    #[test]
    fn fractional_rates_do_not_drift_or_catch_up_after_a_stall() {
        let now = Instant::now();
        let mut frames = FrameScheduler::default();
        frames.set_refresh_rate(Some(59_940));
        let period = Duration::from_nanos(16_683_350);
        frames.redraw_received(now);
        frames.invalidate();
        assert_eq!(frames.next(true, now), Wake::At(now + period));
        let late = now + period + Duration::from_millis(1);
        assert_eq!(frames.next(true, late), Wake::Request);
        frames.redraw_received(late);
        frames.invalidate();
        assert_eq!(frames.next(true, late), Wake::At(now + period * 2));
        let stalled = now + period * 6;
        assert_eq!(frames.next(true, stalled), Wake::Request);
        frames.redraw_received(stalled);
        frames.invalidate();
        assert_eq!(frames.next(true, stalled), Wake::At(stalled + period));
    }

    #[test]
    fn hidden_and_unknown_displays_do_not_arm_frame_timers_or_skip_retries() {
        let now = Instant::now();
        let mut frames = FrameScheduler::default();
        frames.set_refresh_rate(Some(60_000));
        frames.redraw_received(now);
        frames.invalidate();
        assert_eq!(frames.next(false, now), Wake::Wait);
        assert_eq!(frames.next(true, now), Wake::Request);
        for rate in [Some(0), None] {
            frames.redraw_received(now);
            frames.set_refresh_rate(rate);
            frames.invalidate();
            assert_eq!(frames.next(true, now), Wake::Request);
        }
        frames.redraw_received(now);
        frames.retry(now);
        frames.set_refresh_rate(Some(144_000));
        assert_eq!(
            frames.next(true, now),
            Wake::At(now + Duration::from_millis(50))
        );
    }
}
