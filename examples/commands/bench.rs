//! CPU-only B6 workload. See benchmarks/commands.py for process aggregation.
use super::*;
use silvan::CommandResult;
use std::{cell::Cell, rc::Rc, time::Instant};

fn sample(name: &str, mut operation: impl FnMut() -> u128) {
    for _ in 0..32 {
        operation();
    }
    let ns: Vec<_> = (0..256).map(|_| operation()).collect();
    println!("series\t{name}\t{ns:?}");
}

fn focused(v: &InputView<'_>) -> Option<u64> {
    v.document
        .node(v.focused()?)?
        .attribute("data-command")?
        .parse()
        .ok()
}

pub fn run() -> silvan::Result<()> {
    let commands = Commands::new();
    let calls = Rc::new(Cell::new(0));
    for i in 0..1000u64 {
        let label = if i % 100 == 0 {
            format!("Διάσταση {i}")
        } else {
            format!("Part {i}")
        };
        let keys = if i == 999 {
            "Primary+G".into()
        } else {
            format!("Primary+K {} {} {}", i / 100, i / 10 % 10, i % 10)
        };
        let mut c = Command::new(CommandId(i), label, CommandScope::Document)
            .with_shortcut(keys.parse().unwrap());
        c.enabled = i != 0;
        let counter = calls.clone();
        commands
            .register(c, move |_| {
                assert_eq!(i, 999);
                counter.set(counter.get() + 1);
            })
            .unwrap();
    }
    let palette = command_palette("palette", &commands);
    let menu = command_menu(
        "menu",
        "View",
        &commands,
        vec![MenuItem::Submenu {
            label: "Parts".into(),
            panel: "parts".into(),
        }],
    );
    let parts = command_menu(
        "parts",
        "Parts",
        &commands,
        (0..8).map(|i| MenuItem::Command(CommandId(i))).collect(),
    );
    let mut v = app()?.mount(|| {
        html! {<main>
            <button id="view" command="show-popover" commandfor="menu">"View"</button>
            child { menu } child { parts } child { palette }
        </main>}
    })?;
    v.set_commands(commands)?;
    let [anchor, panel, child] =
        ["view", "palette", "parts"].map(|s| v.document.find_id(v.root, s).unwrap());
    v.focus_node(anchor)?;
    let mut expected = 0;
    sample("dispatch", || {
        let now = Instant::now();
        press(&mut v, "g", true).unwrap();
        let elapsed = now.elapsed().as_nanos();
        expected += 1;
        assert_eq!(v.last_command(), CommandResult::Invoked(CommandId(999)));
        v.handle(InputEvent::Key {
            key: "g".into(),
            pressed: true,
            repeat: true,
            text: None,
            modifiers: Modifiers {
                shortcut: true,
                ..Default::default()
            },
        })
        .unwrap();
        press(&mut v, "k", true).unwrap();
        assert!(v.chord_pending());
        press(&mut v, "Escape", false).unwrap();
        assert_eq!(v.last_command(), CommandResult::Cancelled);
        assert_eq!(calls.get(), expected);
        elapsed
    });
    assert!(v.show_popup(anchor, panel)?);
    let field = v.focused().unwrap();
    let mut filter = false;
    sample("filter", || {
        filter = !filter;
        let event = InputEvent::Key {
            key: if filter { "δ" } else { "Backspace" }.into(),
            pressed: true,
            repeat: false,
            text: filter.then(|| "δ".to_string()),
            modifiers: Modifiers::default(),
        };
        let now = Instant::now();
        v.handle(event).unwrap();
        let list = v.scene(Color([255; 4]));
        let elapsed = now.elapsed().as_nanos();
        assert!(!list.commands.is_empty());
        assert_eq!(v.focused(), Some(field));
        assert_eq!(
            v.editor(field).unwrap().value(),
            if filter { "δ" } else { "" }
        );
        press(&mut v, "ArrowDown", false).unwrap();
        assert_eq!(focused(&v), Some(if filter { 100 } else { 1 }));
        v.focus_node(field).unwrap();
        elapsed
    });
    v.close_popup()?;
    assert_eq!(v.focused(), Some(anchor));
    press(&mut v, "ArrowDown", false)?;
    let opener = v.focused().unwrap();
    sample("submenu", || {
        let now = Instant::now();
        press(&mut v, "ArrowRight", false).unwrap();
        let list = v.scene(Color([255; 4]));
        let elapsed = now.elapsed().as_nanos();
        assert!(!list.commands.is_empty());
        assert_eq!(v.active_popup(), Some(child));
        assert_eq!(focused(&v), Some(1));
        press(&mut v, "ArrowUp", false).unwrap();
        assert_eq!(focused(&v), Some(7));
        press(&mut v, "ArrowLeft", false).unwrap();
        assert_eq!(v.focused(), Some(opener));
        elapsed
    });
    press(&mut v, "Escape", false)?;
    assert_eq!(v.focused(), Some(anchor));
    assert_eq!(calls.get(), 288);
    println!(
        "verified\t{}\t{}",
        v.commands().search("").len(),
        calls.get()
    );
    Ok(())
}
