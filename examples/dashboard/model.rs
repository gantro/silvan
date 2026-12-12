//! One synthetic day, sampled every fifteen minutes including the endpoint.
use silvan::{Document, EventData, NodeId, Signal};
use std::{cell::Cell, rc::Rc};

pub const END: usize = 96;
pub const COUNT: usize = 32;
pub const CAPACITY: f32 = 8. * COUNT as f32;
pub const INITIAL: Selection = Selection { tick: 58, unit: 12 };

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Selection {
    pub tick: usize,
    pub unit: usize,
}

pub fn forecast(tick: usize) -> f32 {
    let t = tick as f32 * 0.25;
    0.5 + 0.17 * (t * 0.54 - 0.8).sin() - 0.15 * (t * 0.23).sin() + 0.07 * (t * 1.1 + 1.).cos()
}

impl Selection {
    pub fn time(self) -> String {
        format!("{:02}:{:02} UTC", self.tick / 4, self.tick % 4 * 15)
    }
    pub fn wind(self) -> f32 {
        let t = self.tick as f32;
        let u = self.unit as f32;
        let gust = 0.08 * (t * 0.48).sin() + 0.035 * (t * 1.95).cos() + 0.03 * (t * 2.64).sin();
        let local = 0.07 * (t * 0.21 + u * 0.55).sin();
        3. + 10. * (forecast(self.tick) + gust + local).clamp(0.01, 1.).cbrt()
    }
    pub fn output(self) -> f32 {
        8. * ((self.wind() - 3.) / 10.).powi(3)
    }
    pub fn total(tick: usize) -> f32 {
        (0..COUNT).map(|unit| Self { tick, unit }.output()).sum()
    }
    pub fn direction(self) -> f32 {
        let angle = self.tick as f32 * 0.083 + self.unit as f32 * 0.06;
        235. + 52. * angle.sin()
    }
    pub fn step(&mut self, step: isize) {
        self.tick = self.tick.saturating_add_signed(step).min(END);
    }
}

// The same centers drive the overlay, picking, and the scripted benchmark.
pub fn center(unit: usize) -> [f32; 2] {
    let col = (unit % 8) as f32;
    let row = (unit / 8) as f32;
    [35. + col * 45. + row * 11., 78. - col * 5. + row * 48.]
}

#[derive(Clone, Copy)]
pub enum Panel {
    Timeline,
    Field,
}

impl Panel {
    fn pick(self, state: &mut Selection, point: [f32; 2]) {
        match self {
            Self::Timeline => state.tick = super::chart::tick_at(point[0]),
            Self::Field => {
                let distance = |unit| {
                    let [x, y] = center(unit);
                    (x - point[0]).hypot(y - point[1])
                };
                if let Some(unit) = (0..COUNT).min_by(|&a, &b| distance(a).total_cmp(&distance(b)))
                    && distance(unit) <= 23.
                {
                    state.unit = unit;
                }
            }
        }
    }
    fn key(self, state: &mut Selection, key: &str) -> bool {
        let (index, last, stride) = match self {
            Self::Timeline => (&mut state.tick, END, 4),
            Self::Field => (&mut state.unit, COUNT - 1, 8),
        };
        *index = match key {
            "ArrowLeft" => index.saturating_sub(1),
            "ArrowRight" => (*index + 1).min(last),
            "ArrowDown" => (*index + stride).min(last),
            "ArrowUp" => index.saturating_sub(stride),
            "Home" => 0,
            "End" => last,
            _ => return false,
        };
        true
    }
    pub fn connect(self, doc: &mut Document, id: NodeId, model: &Signal<Selection>) {
        let dragging = Rc::new(Cell::new(false));
        for kind in [
            "pointerdown",
            "pointermove",
            "pointerup",
            "pointercancel",
            "keydown",
        ] {
            let model = model.clone();
            let dragging = dragging.clone();
            doc.listen(id, kind, false, move |event| {
                let mut next = model.get();
                match &event.data {
                    EventData::Key { key, .. } if self.key(&mut next, key) => {
                        event.prevent_default()
                    }
                    EventData::Pointer { .. } => {
                        match kind {
                            "pointerdown" => dragging.set(true),
                            "pointermove" if dragging.get() => event.prevent_default(),
                            "pointerup" | "pointercancel" => {
                                dragging.set(false);
                                return;
                            }
                            _ => return,
                        }
                        if let Some(point) = event.canvas_position() {
                            self.pick(&mut next, point);
                        }
                    }
                    _ => return,
                }
                if next != model.get() {
                    model.set(next);
                }
            });
        }
    }
}
