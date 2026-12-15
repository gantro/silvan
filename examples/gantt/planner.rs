#[path = "bar.rs"]
mod bar;
#[path = "schedule.rs"]
mod schedule;

use schedule::{DAYS, Record, Schedule, short};
use silvan::{
    App, EventData, Font, TableColumn, TablePosition, View, VirtualTable, css_file, html,
    virtual_table,
};
use std::rc::Rc;

pub fn app() -> silvan::Result<App<'static>> {
    Ok(App::new()
        .title("Summer field guide · Gantt")
        .size(940, 556)
        .font(Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?)
        .stylesheet(css_file!("planner.css")))
}

fn name_cell(id: u64, record: Rc<Record>) -> View {
    let title = record.task.clone();
    html! {
        <td class="task" id={format!("task-{id}")}>
            <div class="name">{move || title.get().name}</div>
            <div class="dates">{move || {
                let task = record.shown();
                let d = task.dates;
                let unit = if d.length() == 1 { "day" } else { "days" };
                let status = if task.done { " · Done" } else { "" };
                format!("{} – {} · {} {unit}{status}", short(d.start), short(d.finish), d.length())
            }}</div>
        </td>
    }
}

fn editor(plan: Rc<Schedule>, id: u64) -> View {
    let r = plan.record(id);
    let (name, start, finish, done) = (
        r.name.clone(),
        r.start.clone(),
        r.finish.clone(),
        r.done.clone(),
    );
    let (write_name, check) = (name.clone(), done.clone());
    let error = r.error.clone();
    let clear = error.clone();
    let start_field = html! { <input id="start" on:input={move |_| clear.set("")}/> }
        .with_validation(&start)
        .unwrap();
    let clear = error.clone();
    let finish_field = html! { <input id="finish" on:input={move |_| clear.set("")}/> }
        .with_validation(&finish)
        .unwrap();
    html! {
        <section class="editor">
            <div class="fields">
                <div class="title-field">
                    <label for="name">"Task name"</label>
                    <input id="name" type="text" value={move || name.get()}
                        on:input={move |e| write_name.set(e.value().unwrap_or_default().to_owned())}/>
                </div>
                <div class="date-field">
                    <label for="start">"Start"</label>
                    child { start_field }
                </div>
                <div class="date-field">
                    <label for="finish">"Finish"</label>
                    child { finish_field }
                </div>
                <div class="check">
                    <input id="done" type="checkbox" checked={move || done.get()}
                        on:input={move |e| check.set(e.value() == Some("true"))}/>
                    <label for="done">"Complete"</label>
                </div>
                <button id="reset" on:click={move |_| r.reset()}>"Reset"</button>
                <button id="apply" class="primary" on:click={move |_| plan.apply(id)}>"Apply"</button>
            </div>
            <div id="error">{move || {
                if start.error().is_some() || finish.error().is_some() {
                    schedule::DATE_ERROR
                } else {
                    error.get()
                }
            }}</div>
        </section>
    }
}

fn chart(plan: Rc<Schedule>) -> silvan::Result<View> {
    // The table owns its comparator, so capture only the records here.
    let sorting = plan.records.clone();
    let cells = plan.clone();
    let (grid, table) = virtual_table(
        "Summer field guide tasks",
        plan.records.borrow().keys().copied().collect(),
        vec![
            TableColumn::new("Task", 260.),
            TableColumn::new("Start date", bar::WIDTH),
        ],
        bar::ROW,
        1,
        move |col, a, b| {
            let records = sorting.borrow();
            let (a, b) = (records[&a].task.get(), records[&b].task.get());
            if col == 0 {
                a.name.cmp(&b.name)
            } else {
                a.dates.start.cmp(&b.dates.start)
            }
        },
        move |id, col| {
            let record = cells.record(id);
            if col == 0 {
                name_cell(id, record)
            } else {
                bar::cell(cells.clone(), id, record)
            }
        },
    )?;
    table.set_first_column_pinned(true);
    table.select(TablePosition {
        record: Some(1),
        column: 0,
    });
    assert!(plan.table.set(table.clone()).is_ok());
    Ok(html! {
        <section class="chart" on:keydown={move |e| {
            let EventData::Key { key, modifiers, .. } = &e.data else { return };
            let Some(id) = plan.table().selected() else { return };
            let record = plan.record(id);
            match key.as_str() {
                "Escape" => record.drag.set(None),
                _ if record.drag.get().is_some() => (),
                "z" | "Z" if modifiers.shortcut && !modifiers.shift => plan.undo(),
                "ArrowLeft" | "ArrowRight" if modifiers.shift && !modifiers.shortcut => {
                    let days = if key == "ArrowRight" { 1 } else { -1 };
                    plan.move_to(id, record.task.get().dates.shifted(days));
                }
                _ => return,
            }
            e.prevent_default();
        }}>
            child { grid }
            <div class="axis" aria-hidden="true">
                <div class="weeks" style={move || format!("left:-{}px",table.viewport().offset[0])}>
                    for day in (1..=DAYS).step_by(7) {
                        html! { <div class="week">{short(day)}</div> }
                    }
                </div>
            </div>
        </section>
    })
}

pub fn build() -> silvan::Result<(View, VirtualTable)> {
    let plan = Schedule::new();
    let chart = chart(plan.clone())?;
    let table = plan.table().clone();
    let selected = table.clone();
    let summary = table.clone();
    let can_undo = plan.can_undo.clone();
    let (undo, add) = (plan.clone(), plan.clone());
    let view = html! {
        <main>
            <header>
                <div class="heading">
                    <div class="period">"JUNE – JULY 2026"</div>
                    <h1>"Summer field guide"</h1>
                </div>
                <div class="count">{move || {
                    let count = summary.row_count();
                    let unit = if count == 1 { "task" } else { "tasks" };
                    let sort = match summary.sort() {
                        Some((0, silvan::SortDirection::Ascending)) => " · Name A–Z",
                        Some((0, silvan::SortDirection::Descending)) => " · Name Z–A",
                        Some((_, silvan::SortDirection::Ascending)) => " · Earliest first",
                        Some((_, silvan::SortDirection::Descending)) => " · Latest first",
                        None => "",
                    };
                    format!("{count} {unit}{sort}")
                }}</div>
                <button id="undo" disabled={move || !can_undo.get()} on:click={move |_| undo.undo()}>"Undo"</button>
                <button id="add" class="primary" on:click={move |_| add.add()}>"+ Add task"</button>
            </header>
            child { chart }
            <div class="hint">"Drag a bar or use Shift + Left / Right to move a task.   Esc cancels a drag.   Select a heading to sort."</div>
            for id in selected.selected() { editor(plan.clone(), id) }
        </main>
    };
    Ok((view, table))
}
