//! Day 1 is June 1. Both endpoints are included, even for a one-day task.
use silvan::{Signal, TablePosition, ValidatedInput, VirtualTable, signal};
use std::{
    cell::{OnceCell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};

pub const DAYS: i32 = 61;

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Dates {
    pub start: i32,
    pub finish: i32,
}

pub const DATE_ERROR: &str = "Enter real dates from 2026-06-01 through 2026-07-31.";

fn date_field(day: i32) -> ValidatedInput {
    ValidatedInput::date(&iso(day), Some("2026-06-01"), Some("2026-07-31"))
        .expect("schedule days are inside the two-month window")
}

fn schedule_day(field: &ValidatedInput) -> Result<i32, &'static str> {
    let value = field.commit().map_err(|_| DATE_ERROR)?;
    // A checked date is in June or July. Convert to the chart's day index.
    let day = value[8..].parse::<i32>().unwrap();
    Ok(if &value[5..7] == "06" { day } else { 30 + day })
}

pub fn iso(day: i32) -> String {
    if day <= 30 {
        format!("2026-06-{day:02}")
    } else {
        format!("2026-07-{:02}", day - 30)
    }
}

pub fn short(day: i32) -> String {
    if day <= 30 {
        format!("Jun {day}")
    } else {
        format!("Jul {}", day - 30)
    }
}

impl Dates {
    pub fn shifted(self, days: i32) -> Self {
        let delta = days.clamp(1 - self.start, DAYS - self.finish);
        Self {
            start: self.start + delta,
            finish: self.finish + delta,
        }
    }
    pub fn length(self) -> i32 {
        self.finish - self.start + 1
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Task {
    pub name: String,
    pub dates: Dates,
    pub done: bool,
}

#[derive(Clone, Copy)]
pub struct Drag {
    pub origin: f32,
    pub original: Dates,
    pub preview: Dates,
}

// Each task keeps its own editor draft when the selection changes.
pub struct Record {
    pub task: Signal<Task>,
    pub name: Signal<String>,
    pub start: ValidatedInput,
    pub finish: ValidatedInput,
    pub done: Signal<bool>,
    pub error: Signal<&'static str>,
    pub drag: Signal<Option<Drag>>,
}

impl Record {
    fn new(name: String, start: i32) -> Rc<Self> {
        let dates = Dates {
            start,
            finish: start + 6,
        };
        Rc::new(Self {
            task: signal(Task {
                name: name.clone(),
                dates,
                done: false,
            }),
            name: signal(name),
            start: date_field(start),
            finish: date_field(dates.finish),
            done: signal(false),
            error: signal(""),
            drag: signal(None),
        })
    }

    pub fn shown(&self) -> Task {
        let mut task = self.task.get();
        if let Some(drag) = self.drag.get() {
            task.dates = drag.preview;
        }
        task
    }

    pub fn reset(&self) {
        let task = self.task.get();
        self.name.set(task.name);
        self.done.set(task.done);
        self.set_dates(task.dates);
    }

    fn set_dates(&self, dates: Dates) {
        self.start.set_value(&iso(dates.start)).unwrap();
        self.finish.set_value(&iso(dates.finish)).unwrap();
        self.error.set("");
        self.drag.set(None);
    }

    fn validate(&self) -> Result<Task, &'static str> {
        let name = self.name.get().trim().to_owned();
        if name.is_empty() {
            return Err("Enter a task name.");
        }
        let start = schedule_day(&self.start)?;
        let finish = schedule_day(&self.finish)?;
        if start > finish {
            return Err("Finish must be on or after start.");
        }
        Ok(Task {
            name,
            dates: Dates { start, finish },
            done: self.done.get(),
        })
    }
}

enum Change {
    Edit { id: u64, before: Task },
    Add { id: u64, previous: Option<u64> },
}

pub struct Schedule {
    pub records: Rc<RefCell<BTreeMap<u64, Rc<Record>>>>,
    pub table: OnceCell<VirtualTable>,
    history: RefCell<Vec<Change>>,
    pub can_undo: Signal<bool>,
}

impl Schedule {
    pub fn new() -> Rc<Self> {
        Rc::new(Self {
            records: Rc::new(RefCell::new(BTreeMap::from([(
                1,
                Record::new("Draft the outline".into(), 2),
            )]))),
            table: OnceCell::new(),
            history: RefCell::new(Vec::new()),
            can_undo: signal(false),
        })
    }

    pub fn record(&self, id: u64) -> Rc<Record> {
        self.records.borrow()[&id].clone()
    }

    pub fn table(&self) -> &VirtualTable {
        self.table.get().expect("table mounted before input")
    }

    // All keys come from the map, and edits can change the current sort order.
    fn sync(&self, selected: Option<u64>) {
        let table = self.table();
        table
            .replace_keys(self.records.borrow().keys().copied().collect())
            .expect("unique task IDs");
        table.select(TablePosition {
            record: selected,
            column: table.active().column,
        });
    }

    fn remember(&self, change: Change) {
        self.history.borrow_mut().push(change);
        self.can_undo.set(true);
    }

    pub fn add(&self) {
        let id = self.records.borrow().last_key_value().unwrap().0 + 1;
        let start = 1 + ((id - 1) * 7 % (DAYS - 6) as u64) as i32;
        self.records
            .borrow_mut()
            .insert(id, Record::new(format!("Task {id}"), start));
        self.remember(Change::Add {
            id,
            previous: self.table().selected(),
        });
        self.sync(Some(id));
    }

    fn commit(&self, id: u64, task: Task) {
        let record = self.record(id);
        let before = record.task.get();
        if task != before {
            self.remember(Change::Edit { id, before });
            record.task.set(task);
            if self.table().sort().is_some() {
                self.sync(Some(id));
            }
        }
    }

    pub fn apply(&self, id: u64) {
        let record = self.record(id);
        match record.validate() {
            Ok(task) => {
                self.commit(id, task);
                record.reset();
            }
            Err(message) => record.error.set(message),
        }
    }

    pub fn move_to(&self, id: u64, dates: Dates) {
        let record = self.record(id);
        let mut task = record.task.get();
        if task.dates != dates {
            task.dates = dates;
            self.commit(id, task);
            record.set_dates(dates);
        }
    }

    pub fn undo(&self) {
        let Some(change) = self.history.borrow_mut().pop() else {
            return;
        };
        self.can_undo.set(!self.history.borrow().is_empty());
        match change {
            Change::Edit { id, before } => {
                let record = self.record(id);
                record.task.set(before);
                record.reset();
                self.sync(Some(id));
            }
            Change::Add { id, previous } => {
                self.records.borrow_mut().remove(&id);
                self.sync(previous);
            }
        }
    }
}
