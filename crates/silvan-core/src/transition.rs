use crate::{ComputedStyle, NodeId};
use silvan_schema::css::{Property, Value};
use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Easing {
    Linear,
    Ease,
    EaseInOut,
}
// Solve x(u) for the clock position, then evaluate y(u) for the CSS easing curve.
fn bezier(t: f32, [x1, y1, x2, y2]: [f32; 4]) -> f32 {
    if t == 0. || t == 1. {
        return t;
    }
    let cubic = |u: f32, a: f32, b: f32| {
        3. * (1. - u).powi(2) * u * a + 3. * (1. - u) * u * u * b + u.powi(3)
    };
    let (mut lo, mut hi) = (0., 1.);
    for _ in 0..24 {
        let u = (lo + hi) * 0.5;
        if cubic(u, x1, x2) < t { lo = u } else { hi = u }
    }
    cubic((lo + hi) * 0.5, y1, y2)
}
pub(crate) struct OpacityTimeline {
    pub epoch: Instant,
    now: Duration,
    tracks: HashMap<NodeId, Transition>,
}
impl Default for OpacityTimeline {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            now: Duration::ZERO,
            tracks: HashMap::new(),
        }
    }
}
impl OpacityTimeline {
    pub fn advance(&mut self, now: Duration) -> bool {
        self.now = now;
        let changed = !self.tracks.is_empty();
        self.tracks.retain(|_, track| track.active_at(now));
        changed
    }
    pub fn forget(&mut self, id: NodeId) {
        self.tracks.remove(&id);
    }
    pub fn resolve(&mut self, id: NodeId, old: f32, style: &ComputedStyle) {
        let Some(Value::List(parts)) = style.get(&Property::Transition) else {
            self.forget(id);
            return;
        };
        let [_, Value::Time(duration), rest @ ..] = parts.as_slice() else {
            return;
        };
        let to = style.opacity();
        if old == to {
            return;
        }
        let ease = match rest.first().and_then(Value::word) {
            Some("linear") => Easing::Linear,
            Some("ease-in-out") => Easing::EaseInOut,
            _ => Easing::Ease,
        };
        let t = self
            .tracks
            .entry(id)
            .or_insert_with(|| Transition::new(old));
        t.retarget(to, self.now, *duration, ease);
        if !t.active_at(self.now) {
            self.forget(id);
        }
    }
    pub fn opacity(&self, id: NodeId, target: f32) -> f32 {
        self.tracks
            .get(&id)
            .map_or(target, |t| t.value_at(self.now))
    }
}
/// An interruptible scalar transition on the application's monotonic clock.
#[derive(Clone, Copy, Debug)]
pub struct Transition {
    from: f32,
    to: f32,
    start: Duration,
    duration: Duration,
    easing: Easing,
}
impl Transition {
    pub fn new(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            start: Duration::ZERO,
            duration: Duration::ZERO,
            easing: Easing::Linear,
        }
    }
    pub fn retarget(&mut self, to: f32, now: Duration, duration: Duration, easing: Easing) {
        self.from = self.value_at(now);
        self.to = to;
        self.start = now;
        self.duration = duration;
        self.easing = easing;
    }
    pub fn active_at(&self, now: Duration) -> bool {
        self.from != self.to && now.saturating_sub(self.start) < self.duration
    }
    pub fn value_at(&self, now: Duration) -> f32 {
        if !self.active_at(now) {
            return self.to;
        }
        let t = (now.saturating_sub(self.start).as_secs_f64() / self.duration.as_secs_f64()) as f32;
        let t = match self.easing {
            Easing::Linear => t,
            Easing::Ease => bezier(t, [0.25, 0.1, 0.25, 1.]),
            Easing::EaseInOut => bezier(t, [0.42, 0., 0.58, 1.]),
        };
        (f64::from(self.from) * (1. - f64::from(t)) + f64::from(self.to) * f64::from(t)) as f32
    }
}
