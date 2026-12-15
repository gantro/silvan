use silvan::{
    Color, CustomElement, MeasureConstraints, MeasureSpace, PaintCommand, Rect, Signal,
    TableColumn, View, VirtualTable, component, html, signal, virtual_table,
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// The document owns mounted cells; notes own their review progress even offscreen.
#[derive(Clone)]
struct Reviews {
    values: Rc<RefCell<HashMap<u64, u8>>>,
    changed: Signal<()>,
}
impl Reviews {
    fn level(&self, id: u64) -> u8 {
        self.changed.get();
        self.values.borrow().get(&id).copied().unwrap_or(0)
    }
}
struct ReviewMeter {
    record: u64,
    reviews: Reviews,
}
impl ReviewMeter {
    // Completed marks are longer than the remaining slots.
    fn preferred_width(&self) -> f32 {
        41. + 12. * f32::from(self.reviews.level(self.record))
    }
}
impl CustomElement for ReviewMeter {
    fn revision(&self) -> u64 {
        self.reviews.level(self.record).into()
    }
    fn measure(&self, limits: MeasureConstraints) -> [f32; 2] {
        let width = match limits.available[0] {
            MeasureSpace::Definite(w) => w.min(self.preferred_width()),
            MeasureSpace::MinContent => 25.,
            MeasureSpace::MaxContent => self.preferred_width(),
        };
        [
            limits.known[0].unwrap_or(width),
            limits.known[1].unwrap_or(20.),
        ]
    }
    fn baseline(&self, size: [f32; 2]) -> Option<f32> {
        Some(size[1] * 0.7)
    }
    fn paint(&self, [width, height]: [f32; 2], out: &mut Vec<PaintCommand>) {
        let level = self.reviews.level(self.record);
        let scale = (width / self.preferred_width()).clamp(0., 1.);
        let mut x = 0.;
        for i in 0..4 {
            let color = if i < level {
                Color([30, 104, 83, 255])
            } else {
                Color([195, 209, 204, 255])
            };
            let mark = if i < level { 20. } else { 8. } * scale;
            out.push(PaintCommand::FillRect(
                Rect::new(x, (height - 8.) / 2., mark, 8.),
                color,
            ));
            x += mark + 3. * scale;
        }
    }
    fn interactive(&self) -> bool {
        true
    }
    fn activate(&self) {
        let next = (self.reviews.level(self.record) + 1) % 5;
        if next == 0 {
            self.reviews.values.borrow_mut().remove(&self.record);
        } else {
            self.reviews.values.borrow_mut().insert(self.record, next);
        }
        self.reviews.changed.set(());
    }
}
#[component]
fn review_cell(record: u64, reviews: Reviews) -> View {
    let label = reviews.clone();
    html! {<td aria-label={move || format!("Note {record}: review {}/4",label.level(record))}/>}
        .with_custom_element(ReviewMeter { record, reviews })
        .expect("empty custom leaf")
}

pub fn stylesheet() -> &'static silvan::Stylesheet {
    silvan::css!(
        r#"table {background:white;color:#203832} th {background:#dbe9df;font-weight:bold} td, th {padding:3px 6px} tr[aria-selected="true"] {background:#eaf2ec}"#
    )
}

#[component]
pub fn note_index(count: usize) -> silvan::Result<(View, VirtualTable)> {
    let reviews = Reviews {
        values: Default::default(),
        changed: signal(()),
    };
    let sorting = reviews.clone();
    let columns = vec![
        TableColumn::new("Note", 200.),
        TableColumn::new("Collection", 150.),
        TableColumn::new("Review progress", 140.),
    ];
    Ok(virtual_table(
        "Field note index",
        (1..=count as u64).collect(),
        columns,
        28.,
        2,
        move |col, a, b| match col {
            0 => a.cmp(&b),
            1 => (a % 3).cmp(&(b % 3)),
            _ => sorting.level(a).cmp(&sorting.level(b)),
        },
        move |record, col| match col {
            0 => html! {<td>{format!("Field note {record:06}")}</td>},
            1 => {
                let collection = ["Meadows", "Rivers", "Woodland"][(record % 3) as usize];
                html! {<td>{collection}</td>}
            }
            _ => review_cell(ReviewCellProps {
                record,
                reviews: reviews.clone(),
            }),
        },
    )?)
}
