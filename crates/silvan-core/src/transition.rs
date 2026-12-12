use crate::{ComputedStyle, NodeId, layout::geometry};
use kurbo::Affine;
use silvan_schema::{Color, Rect};
mod motion;
use motion::Motion;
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
pub(crate) struct StyleTimeline {
    pub epoch: Instant,
    now: Duration,
    displayed: Duration,
    tracks: HashMap<NodeId, HashMap<Property, Track>>,
}
struct Track {
    from: Sample,
    to: Sample,
    clock: Transition,
}
#[derive(Clone, PartialEq)]
enum Sample {
    Opacity(f32),
    Ink(Color),
    Transform(Motion),
}

impl Sample {
    fn target(p: &Property, style: &ComputedStyle) -> Self {
        match p {
            Property::Opacity => Self::Opacity(style.opacity()),
            Property::Color => Self::Ink(style.color()),
            Property::BackgroundColor => Self::Ink(
                style
                    .get(p)
                    .and_then(|v| v.used_color(style.color()))
                    .unwrap_or(Color([0; 4])),
            ),
            Property::BorderTopColor
            | Property::BorderRightColor
            | Property::BorderBottomColor
            | Property::BorderLeftColor => Self::Ink(
                style
                    .get(p)
                    .and_then(Value::color)
                    .unwrap_or_else(|| style.color()),
            ),
            Property::Transform => Self::Transform(Motion::from_style(style)),
            _ => unreachable!(),
        }
    }
}

impl Track {
    fn sample(&self, now: Duration, rect: Rect) -> Sample {
        let t = self.clock.value_at(now);
        match (&self.from, &self.to) {
            (Sample::Opacity(a), Sample::Opacity(b)) => Sample::Opacity(a + (b - a) * t),
            (Sample::Ink(a), Sample::Ink(b)) => Sample::Ink(mix_color(*a, *b, t)),
            (Sample::Transform(a), Sample::Transform(b)) => {
                Sample::Transform(a.interpolate(b, t, rect))
            }
            _ => unreachable!(),
        }
    }
}

// Premultiply in sRGB for interpolation, then return a straight-alpha CSS color.
fn mix_color(a: Color, b: Color, t: f32) -> Color {
    let wa = f32::from(a.0[3]) * (1. - t);
    let wb = f32::from(b.0[3]) * t;
    let alpha = wa + wb;
    if alpha == 0. {
        return Color([0; 4]);
    }
    Color(std::array::from_fn(|i| {
        if i == 3 {
            alpha.round() as u8
        } else {
            ((f32::from(a.0[i]) * wa + f32::from(b.0[i]) * wb) / alpha).round() as u8
        }
    }))
}
impl Default for StyleTimeline {
    fn default() -> Self {
        Self {
            epoch: Instant::now(),
            now: Duration::ZERO,
            displayed: Duration::ZERO,
            tracks: HashMap::new(),
        }
    }
}
impl StyleTimeline {
    pub fn begin_update(&mut self, now: Duration) {
        self.displayed = self.now;
        self.now = now.max(self.now);
    }
    pub fn finish_update(&mut self) {
        self.tracks.retain(|_, tracks| {
            tracks.retain(|_, track| track.clock.active_at(self.now));
            !tracks.is_empty()
        });
    }
    pub fn advance(&mut self, now: Duration) -> bool {
        let changed = !self.tracks.is_empty();
        self.begin_update(now);
        self.finish_update();
        changed
    }
    pub fn establishes_context(&self, id: NodeId) -> bool {
        self.tracks.get(&id).is_some_and(|t| {
            t.contains_key(&Property::Transform) || t.contains_key(&Property::Opacity)
        })
    }
    pub fn forget(&mut self, id: NodeId) {
        self.tracks.remove(&id);
    }
    pub fn resolve(&mut self, id: NodeId, old: &ComputedStyle, style: &ComputedStyle, rect: Rect) {
        let Some(Value::List(specs)) = style.get(&Property::Transition) else {
            self.forget(id);
            return;
        };
        for (name, p) in [
            ("color", Property::Color),
            ("background-color", Property::BackgroundColor),
            ("border-color", Property::BorderTopColor),
            ("border-color", Property::BorderRightColor),
            ("border-color", Property::BorderBottomColor),
            ("border-color", Property::BorderLeftColor),
            ("opacity", Property::Opacity),
            ("transform", Property::Transform),
        ] {
            let spec = specs
                .rsplit(|v| *v == Value::Comma)
                .find(|s| s.first().and_then(Value::word) == Some(name));
            let Some([_, Value::Time(duration), rest @ ..]) = spec else {
                if let Some(tracks) = self.tracks.get_mut(&id) {
                    tracks.remove(&p);
                }
                continue;
            };
            let before = Sample::target(&p, old);
            let to = Sample::target(&p, style);
            if before == to {
                continue;
            }
            let tracks = self.tracks.entry(id).or_default();
            let from = tracks
                .remove(&p)
                .map_or(before, |track| track.sample(self.displayed, rect));
            if duration.is_zero() || from == to {
                continue;
            }
            let ease = match rest.first().and_then(Value::word) {
                Some("linear") => Easing::Linear,
                Some("ease-in-out") => Easing::EaseInOut,
                _ => Easing::Ease,
            };
            let mut clock = Transition::new(0.);
            clock.retarget(1., self.now, *duration, ease);
            tracks.insert(p, Track { from, to, clock });
        }
        if self.tracks.get(&id).is_some_and(HashMap::is_empty) {
            self.forget(id);
        }
    }
    fn sample(&self, id: NodeId, p: Property, rect: Rect) -> Option<Sample> {
        Some(self.tracks.get(&id)?.get(&p)?.sample(self.now, rect))
    }
    pub fn opacity(&self, id: NodeId, target: f32) -> f32 {
        match self.sample(id, Property::Opacity, Rect::default()) {
            Some(Sample::Opacity(n)) => n,
            _ => target,
        }
    }
    pub fn ink(&self, id: NodeId, p: Property) -> Option<Color> {
        match self.sample(id, p, Rect::default()) {
            Some(Sample::Ink(c)) => Some(c),
            _ => None,
        }
    }
    pub fn transform(&self, id: NodeId, rect: Rect) -> Option<Affine> {
        match self.sample(id, Property::Transform, rect) {
            Some(Sample::Transform(m)) => Some(m.matrix(rect)),
            _ => None,
        }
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
