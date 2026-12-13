use super::schedule::{DAYS, Dates, Drag, Record, Schedule, iso};
use silvan::{
    Color, CustomElement, MeasureConstraints, PaintCommand, Pointer, PointerPhase, Rect, View, html,
};
use std::rc::Rc;

const DAY: f32 = 10.;
pub const WIDTH: f32 = DAY * DAYS as f32;
pub const ROW: f32 = 52.;
const TOP: f32 = 15.;
const HEIGHT: f32 = ROW - 2. * TOP;

pub fn cell(plan: Rc<Schedule>, id: u64, record: Rc<Record>) -> View {
    let label = record.clone();
    html! {
        <td class="timeline" style={format!("width:{WIDTH}px;height:{ROW}px")}
            id={format!("bar-{id}")} aria-label={move || {
            let task = label.shown();
            let status = if task.done { "complete" } else { "open" };
            format!("{}, {} to {}, {status}", task.name, iso(task.dates.start), iso(task.dates.finish))
        }}/>
    }.with_custom_element(Bar { plan, id, record })
}

struct Bar {
    plan: Rc<Schedule>,
    id: u64,
    record: Rc<Record>,
}

fn extent(dates: Dates) -> (f32, f32) {
    ((dates.start - 1) as f32 * DAY, dates.length() as f32 * DAY)
}

impl CustomElement for Bar {
    fn measure(&self, limits: MeasureConstraints) -> [f32; 2] {
        [
            limits.known[0].unwrap_or(WIDTH),
            limits.known[1].unwrap_or(ROW),
        ]
    }

    fn paint(&self, [width, height]: [f32; 2], out: &mut Vec<PaintCommand>) {
        let mut fill = |x, y, w, h, color| {
            out.push(PaintCommand::FillRect(Rect::new(x, y, w, h), Color(color)));
        };
        // June 1 is Monday. Tint weekends and mark the start of each week.
        for week in (0..DAYS).step_by(7) {
            let x = week as f32 * DAY;
            let saturday = x + 5. * DAY;
            if saturday < width {
                fill(
                    saturday,
                    0.,
                    (width - saturday).min(2. * DAY),
                    height,
                    [55, 81, 109, 12],
                );
            }
            fill(x, 0., 1., height, [55, 81, 109, 36]);
        }
        let task = self.record.shown();
        let (x, w) = extent(task.dates);
        let color = if task.done {
            [36, 133, 105, 255]
        } else {
            [59, 85, 191, 255]
        };
        fill(x, TOP, w, HEIGHT, color);
        for dx in [-2., 1.] {
            fill(
                x + w / 2. + dx,
                TOP + 6.,
                1.,
                HEIGHT - 12.,
                [255, 255, 255, 195],
            );
        }
    }

    fn pointer(&self, pointer: Pointer, phase: PointerPhase, [x, y]: [f32; 2]) {
        // Leave touch drags to the table's scrolling gesture.
        if pointer != Pointer::Mouse {
            return;
        }
        let drag = &self.record.drag;
        match phase {
            PointerPhase::Down => {
                let dates = self.record.task.get().dates;
                let (left, width) = extent(dates);
                if (left..left + width).contains(&x) && (TOP..TOP + HEIGHT).contains(&y) {
                    drag.set(Some(Drag {
                        origin: x,
                        original: dates,
                        preview: dates,
                    }));
                }
            }
            PointerPhase::Move | PointerPhase::Up => {
                let Some(mut d) = drag.get() else { return };
                let days = ((x - d.origin) / DAY).round() as i32;
                d.preview = d.original.shifted(days);
                if phase == PointerPhase::Up {
                    drag.set(None);
                    self.plan.move_to(self.id, d.preview);
                } else {
                    drag.set(Some(d));
                }
            }
            PointerPhase::Cancel => drag.set(None),
        }
    }
}

// Scrolling can unmount the captured cell before pointer-up.
impl Drop for Bar {
    fn drop(&mut self) {
        self.record.drag.set(None);
    }
}
