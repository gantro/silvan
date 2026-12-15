//! Evaluation only. A single bounded month using the existing popup and date field.
use silvan::{EventData, InputView, ValidatedInput, prelude::*};
use std::{cell::Cell, rc::Rc};

#[derive(Clone)]
struct February {
    field: ValidatedInput,
    cursor: Signal<u8>,
    focus: Rc<Cell<Option<u8>>>,
    commits: Rc<Cell<u32>>,
}
impl February {
    fn new() -> Self {
        Self {
            field: ValidatedInput::date("2024-02-28", Some("2024-02-05"), Some("2024-02-29"))
                .unwrap(),
            cursor: signal(28),
            focus: Rc::default(),
            commits: Rc::default(),
        }
    }
    fn day(&self, day: u8) -> View {
        let tab = self.cursor.clone();
        let selected = self.cursor.clone();
        let keyboard = self.clone();
        let apply = self.clone();
        html! {<button id={format!("day-{day}")} aria-label={format!("February {day}, 2024")}
        command="hide-popover" disabled={day < 5}
        tabindex={move ||if tab.get()==day{0}else{-1}}
        aria-selected={move ||selected.get()==day}
        on:keydown={move |e|{
            if let EventData::Key{key,..}=&e.data {
                let offset=match key.as_str(){
                    "ArrowLeft"=>-1,"ArrowRight"=>1,"ArrowUp"=>-7,"ArrowDown"=>7,_=>return,
                };
                e.prevent_default();
                let next=(day as i32+offset).clamp(5,29) as u8;
                keyboard.cursor.set(next);
                keyboard.focus.set(Some(next));
            }
        }}
        on:click={move |_|{
            apply.field.set_value(&format!("2024-02-{day:02}")).unwrap();
            apply.cursor.set(day);
            apply.commits.set(apply.commits.get()+1);
        }}>{day}</button>}
    }
    fn root(&self) -> View {
        let field = html! {<input id="typed" aria-label="Delivery date"/>}
            .with_validation(&self.field)
            .unwrap();
        let open = self.clone();
        let cells = self.clone();
        let value = self.field.clone();
        html! {<main>
            <label for="typed">"Delivery date"</label>
            child { field }
            <button id="choose" command="show-popover" commandfor="month"
                on:click={move |_|open.cursor.set(open.field.value()[8..].parse().unwrap())}>"Choose date"</button>
            <div id="month" popover="" aria-label="Choose delivery date">
                <h2>"February 2024"</h2>
                <div role="grid" aria-label="February dates">
                    for week in 0..5u8{
                        let days=cells.clone();
                        html!{<div class="week" role="row">
                            for slot in 0..7u8{
                                let n=week*7+slot;
                                if (3..32).contains(&n){ days.day(n-2) }
                                else { html!{<div class="blank" aria-hidden="true"/>} }
                            }
                        </div>}
                    }
                </div>
            </div>
            <p>{move ||format!("Committed {}",value.value())}</p>
        </main>}
    }
    fn focus_pending(&self, v: &mut InputView<'_>) -> silvan::Result<WindowAction> {
        if let Some(day) = self.focus.take()
            && v.active_popup().is_some()
        {
            let id = v.document.find_id(v.root, &format!("day-{day}")).unwrap();
            v.focus_node(id)?;
            return Ok(WindowAction::Refresh);
        }
        Ok(WindowAction::Keep)
    }
}

fn app() -> silvan::Result<App<'static>> {
    let font =
        silvan::Font::from_bytes(include_bytes!("assets/fonts/InterVariable.ttf").to_vec(), 0)?;
    Ok(App::new()
        .font(font)
        .title("Calendar evaluation")
        .size(500, 440)
        .stylesheet(css!(
            "
        main {padding:12px;}
        input, label { display:block; margin-bottom:8px; }
        #month { width:350px; color:#18364a; background:white; padding:8px; border:1px solid #237086; }
        .week { display:flex; }
        .week button, .blank { width:48px; height:36px; }
        .week button[aria-selected=true] {color:#18364a; background:#a6eddd;}
        .week button:focus-visible {outline:2px solid #237086;}
    "
        )))
}
fn main() -> silvan::Result<()> {
    let probe = February::new();
    let root = probe.root();
    app()?.run_with(|| root, move |v| probe.focus_pending(v))
}

#[cfg(test)]
mod tests {
    use super::*;
    use silvan::{
        InputEvent, Modifiers,
        accesskit::{Action, ActionRequest, Role, TreeId},
    };
    fn press(v: &mut InputView<'_>, p: &February, key: &str) {
        v.handle(InputEvent::Key {
            key: key.into(),
            pressed: true,
            repeat: false,
            modifiers: Modifiers {
                shortcut: key == "a",
                ..Default::default()
            },
            text: None,
        })
        .unwrap();
        p.focus_pending(v).unwrap();
    }
    #[test]
    fn leap_month_keyboard_and_accessibility() -> silvan::Result<()> {
        let p = February::new();
        let mut v = app()?.mount(|| p.root())?;
        let [typed, choose, first, last] =
            ["typed", "choose", "day-5", "day-29"].map(|s| v.document.find_id(v.root, s).unwrap());
        v.focus_node(typed)?;
        press(&mut v, &p, "a");
        v.handle(InputEvent::Commit("2025-02-29".into()))?;
        press(&mut v, &p, "Enter");
        assert!(p.field.error().is_some());
        assert_eq!(p.field.value(), "2024-02-28");
        v.focus_node(choose)?;
        press(&mut v, &p, "Enter");
        assert_eq!(v.focused(), v.document.find_id(v.root, "day-28"));
        for _ in 0..5 {
            press(&mut v, &p, "ArrowUp");
        }
        assert_eq!(v.focused(), Some(first));
        press(&mut v, &p, "Escape");
        assert_eq!(v.focused(), Some(choose));
        assert_eq!(p.field.draft(), "2025-02-29");
        assert_eq!(p.commits.get(), 0);
        press(&mut v, &p, "Enter");
        press(&mut v, &p, "ArrowRight");
        press(&mut v, &p, "ArrowRight");
        assert_eq!(v.focused(), Some(last));
        let tree = v.accessibility_tree(1.5);
        let (_, day) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
        assert_eq!(day.label(), Some("February 29, 2024"));
        assert!(day.supports_action(Action::Click));
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.label() == Some("February 4, 2024") && n.is_disabled())
        );
        println!(
            "day role={:?} selection={:?} grid cells={}",
            day.role(),
            day.is_selected(),
            tree.nodes
                .iter()
                .filter(|(_, n)| n.role() == Role::GridCell)
                .count()
        );
        assert!(v.accessibility_action(&ActionRequest {
            target_tree: TreeId::ROOT,
            target_node: tree.focus,
            action: Action::Click,
            data: None
        })?);
        assert_eq!(p.field.value(), "2024-02-29");
        assert_eq!(p.commits.get(), 1);
        assert_eq!(v.focused(), Some(choose));
        assert_eq!(v.active_popup(), None);
        Ok(())
    }
}
