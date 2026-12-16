use super::*;
use silvan::{
    Command, CommandError, CommandId, CommandResult,
    CommandScope::{self, *},
    Commands, KeyInput, KeyModifiers, MenuItem, MouseButton, PointerAction, PointerInput, Shortcut,
    Toolbar, command_menu, command_palette, command_toolbar,
};
use std::{cell::Cell, time::Duration};

const GRID: CommandId = CommandId(1);
const LOCK: CommandId = CommandId(2);
const FIT: CommandId = CommandId(3);
fn binding(id: CommandId, scope: CommandScope, keys: &str) -> Command {
    Command::new(id, format!("Cmd {}", id.0), scope).with_shortcut(keys.parse().unwrap())
}
fn primary(v: &mut InputView<'_>, k: &str) {
    key_event(
        v,
        k,
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        None,
    )
}
fn native(
    v: &mut InputView<'_>,
    k: &str,
    mods: KeyModifiers,
    physical: Option<&str>,
    text: Option<&str>,
    repeat: bool,
) {
    v.handle(InputEvent::Keyboard(KeyInput {
        key: k.into(),
        physical: physical.map(str::to_string),
        modifiers: mods,
        text: text.map(str::to_string),
        pressed: true,
        repeat,
    }))
    .unwrap();
}

#[test]
fn conflicts_leave_defaults_overrides_and_shared_prefixes_usable() {
    let c = Commands::new();
    for invalid in [
        "",
        "Ctrl+",
        "Alt+Alt+B",
        "Foo+K",
        "Primary+K Escape",
        "Shift",
    ] {
        assert_eq!(
            invalid.parse::<Shortcut>(),
            Err(CommandError::InvalidShortcut)
        );
    }
    c.register(binding(GRID, Document, "Primary+K G"), |_| {})
        .unwrap();
    c.register(binding(FIT, Document, "Primary+K F"), |_| {})
        .unwrap();
    assert_eq!(
        c.register(binding(FIT, Document, "F6"), |_| {}),
        Err(CommandError::Duplicate(FIT))
    );
    for key in ["Primary+K", "Primary+k g", "Primary+K G A"] {
        assert!(matches!(
            c.register(binding(LOCK, Document, key), |_| {}),
            Err(CommandError::Conflict(_))
        ));
    }
    c.remap(GRID, Some("F6".parse().unwrap())).unwrap();
    for keys in ["F6", "Primary+K G"] {
        assert_eq!(
            c.register(binding(LOCK, Document, keys), |_| {}),
            Err(CommandError::Conflict(GRID))
        );
    }
    assert_eq!(
        c.remap(GRID, Some("Primary+K".parse().unwrap())),
        Err(CommandError::Conflict(FIT))
    );
    let mut v = view(html! {<main/>});
    v.set_commands(c.clone()).unwrap();
    key(&mut v, "F6");
    assert_eq!(v.last_command(), CommandResult::Invoked(GRID));
    c.restore_defaults();
    for (suffix, expected) in [("f", FIT), ("g", GRID)] {
        primary(&mut v, "k");
        key(&mut v, suffix);
        assert_eq!(v.last_command(), CommandResult::Invoked(expected));
    }
}

#[test]
fn chord_repeat_timeout_cancellation_and_window_lifetime() {
    let c = Commands::new();
    let n = Rc::new(Cell::new(0));
    let cloned = n.clone();
    c.register(binding(GRID, Document, "Primary+K G"), move |_| {
        cloned.set(cloned.get() + 1)
    })
    .unwrap();
    let mut v = view(html! {<main/>});
    v.set_commands(c.clone()).unwrap();
    let mods = KeyModifiers::from(Modifiers {
        shortcut: true,
        ..Default::default()
    });
    primary(&mut v, "k");
    native(&mut v, "k", mods, None, None, true);
    assert!(v.chord_pending());
    key(&mut v, "g");
    native(&mut v, "g", Default::default(), None, None, true);
    assert_eq!(n.get(), 1);
    for stop in ["Escape", "x", "blur", "timeout", "remove", "close"] {
        primary(&mut v, "k");
        assert!(v.chord_pending());
        match stop {
            "blur" => {
                v.handle(InputEvent::WindowBlur).unwrap();
            }
            "timeout" => v.set_chord_timeout(Duration::ZERO),
            "remove" => {
                c.remap(GRID, None).unwrap();
                c.restore_defaults();
            }
            "close" => {
                drop(v);
                v = view(html! {<main/>});
                v.set_commands(c.clone()).unwrap();
            }
            k => key(&mut v, k),
        }
        assert!(!v.chord_pending());
        v.set_chord_timeout(Duration::from_secs(2));
        key(&mut v, "g");
        assert_eq!(n.get(), 1);
    }
}

#[test]
fn tools_documents_modals_and_self_removal() {
    let mut v = view(
        html! {<main><button id="host">"Start"</button><dialog id="dialog"><button>"OK"</button></dialog></main>},
    );
    let modal = id(&v, "dialog");
    let c = v.commands().clone();
    let hits = Rc::new(RefCell::new(vec![]));
    for (i, scope) in [
        (GRID, Tool),
        (LOCK, Document),
        (FIT, Application),
        (CommandId(4), Modal(modal)),
    ] {
        let log = hits.clone();
        c.register(binding(i, scope, "Escape"), move |v| {
            log.borrow_mut().push(i);
            if i == GRID {
                v.commands().set_tool_active(false);
            }
            if i == FIT {
                assert!(v.commands().remove(i));
            }
        })
        .unwrap();
    }
    c.set_tool_active(true);
    assert!(v.show_modal(modal).unwrap());
    assert_eq!(v.invoke_command(GRID), CommandResult::OutOfScope(GRID));
    key(&mut v, "Escape");
    assert_eq!(v.modal(), Some(modal));
    v.close_modal().unwrap();
    key(&mut v, "Escape");
    key(&mut v, "Escape");
    c.set_document_active(false);
    key(&mut v, "Escape");
    key(&mut v, "Escape");
    assert_eq!(v.invoke_command(FIT), CommandResult::Missing(FIT));
    assert_eq!(&*hits.borrow(), &[CommandId(4), GRID, LOCK, FIT]);
}

#[test]
fn physical_identity_distinct_modifiers_editor_history_and_composition() {
    let mut v = view(html! {<main><input id="text"/><button id="drawing">"Part"</button></main>});
    let [field, part] = ["text", "drawing"].map(|n| id(&v, n));
    let log = Rc::new(RefCell::new(vec![]));
    for (i, k) in [
        "Primary+Z",
        "Ctrl+Alt+Q",
        "Meta+Z",
        "Ctrl+Z",
        "@KeyY",
        "Z",
        "F7",
    ]
    .into_iter()
    .enumerate()
    {
        if (i == 2 && cfg!(target_os = "macos")) || (i == 3 && !cfg!(target_os = "macos")) {
            continue;
        }
        let hits = log.clone();
        v.commands()
            .register(binding(CommandId(i as u64), Document, k), move |_| {
                hits.borrow_mut().push(i)
            })
            .unwrap();
    }
    v.focus_node(field).unwrap();
    key_event(&mut v, "a", true, Default::default(), Some("a"));
    primary(&mut v, "z");
    primary(&mut v, "z");
    assert_eq!(v.editor(field).unwrap().value(), "");
    native(
        &mut v,
        "q",
        KeyModifiers {
            control: true,
            alt: true,
            alt_graph: true,
            ..Default::default()
        },
        Some("KeyQ"),
        Some("@"),
        false,
    );
    assert_eq!(v.editor(field).unwrap().value(), "@");
    v.handle(InputEvent::Preedit("試".into(), None)).unwrap();
    key(&mut v, "F7");
    key(&mut v, "Escape");
    assert!(log.borrow().is_empty());
    v.focus_node(part).unwrap();
    primary(&mut v, "z");
    native(
        &mut v,
        "z",
        KeyModifiers {
            control: cfg!(target_os = "macos"),
            meta: !cfg!(target_os = "macos"),
            ..Default::default()
        },
        None,
        None,
        false,
    );
    native(&mut v, "z", Default::default(), Some("KeyY"), None, false);
    key(&mut v, "z");
    native(
        &mut v,
        "q",
        KeyModifiers {
            control: true,
            alt: true,
            ..Default::default()
        },
        None,
        None,
        false,
    );
    assert_eq!(
        &*log.borrow(),
        &[0, if cfg!(target_os = "macos") { 3 } else { 2 }, 4, 5, 1]
    );
    v.document.listen(part, "keydown", false, |e| {
        assert_eq!(e.physical_key(), Some("F7"));
        assert!(e.key_modifiers().is_some());
        e.prevent_default()
    });
    native(&mut v, "F7", Default::default(), Some("F7"), None, false);
    assert_eq!(log.borrow().len(), 5);
}

struct Studio {
    v: InputView<'static>,
    c: Commands,
    t: Toolbar,
    count: Rc<Cell<usize>>,
}
fn studio() -> Studio {
    let c = Commands::new();
    let count = Rc::new(Cell::new(0));
    let calls = count.clone();
    let mut grid = Command::new(GRID, "Grid", Document).with_shortcut("F6".parse().unwrap());
    grid.description = "Show lines".into();
    grid.checked = Some(true);
    c.register(grid, move |_| calls.set(calls.get() + 1))
        .unwrap();
    c.register(Command::new(LOCK, "Lock", Document), |_| panic!("disabled"))
        .unwrap();
    c.set_enabled(LOCK, false).unwrap();
    c.register(Command::new(FIT, "Fit", Document), |_| {})
        .unwrap();
    let outer = command_menu(
        "outer",
        "View",
        &c,
        vec![MenuItem::Submenu {
            label: "Tools".into(),
            panel: "tools".into(),
        }],
    );
    let inner = command_menu(
        "tools",
        "Tools",
        &c,
        vec![
            MenuItem::Command(LOCK),
            MenuItem::Command(GRID),
            MenuItem::Command(FIT),
        ],
    );
    let t = Toolbar::new(vec![GRID, FIT, LOCK], 2);
    let bar = command_toolbar(&c, &t, "more");
    let palette = command_palette("palette", &c);
    let mut v = view(html! {<main>
        <button id="fallback">"Home"</button>
        <button id="open" data-context-menu="tools" commandfor="outer" command="show-popover">"View"</button>
        child { bar } child { outer } child { inner } child { palette }
    </main>});
    v.set_commands(c.clone()).unwrap();
    Studio { v, c, t, count }
}
fn find(v: &InputView<'_>, root: NodeId, attribute: &str, value: &str) -> NodeId {
    v.document
        .subtree(root)
        .into_iter()
        .find(|&n| attr(v, n, attribute) == Some(value))
        .unwrap()
}
fn submenu(v: &mut InputView<'_>) -> NodeId {
    v.focus_node(id(v, "open")).unwrap();
    key(v, "ArrowDown");
    assert_eq!(v.active_popup(), Some(id(v, "outer")));
    let opener = v.focused().unwrap();
    key(v, "ArrowRight");
    assert_eq!(v.active_popup(), Some(id(v, "tools")));
    opener
}

#[test]
fn all_routes_share_one_action_and_restore_focus() {
    let Studio { mut v, c, t, count } = studio();
    let [opener, palette] = ["open", "palette"].map(|n| id(&v, n));
    let parent = submenu(&mut v);
    let item = v.focused().unwrap();
    assert_eq!(attr(&v, item, "data-command"), Some("1"));
    key(&mut v, "ArrowUp");
    assert_eq!(attr(&v, v.focused().unwrap(), "data-command"), Some("3"));
    key(&mut v, "ArrowDown");
    assert_eq!(v.focused(), Some(item));
    key(&mut v, "ArrowLeft");
    assert_eq!(v.focused(), Some(parent));
    key(&mut v, "ArrowRight");
    key(&mut v, "Enter");
    assert_eq!(v.focused(), Some(opener));
    assert_eq!(count.get(), 1);
    key_event(
        &mut v,
        "F10",
        true,
        Modifiers {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(v.active_popup(), Some(id(&v, "tools")));
    key(&mut v, "Enter");
    assert_eq!(count.get(), 2);
    let point = center(&v, opener);
    for action in [
        PointerAction::Down(MouseButton::Secondary),
        PointerAction::Up(MouseButton::Secondary),
    ] {
        v.handle_pointer(PointerInput {
            pointer: Pointer::Mouse,
            position: point,
            modifiers: Default::default(),
            action,
        })
        .unwrap();
    }
    let bounds = v.layout.bounds(id(&v, "tools")).unwrap();
    assert_eq!(
        [bounds.x, bounds.y],
        [point[0].min(320. - bounds.width), point[1]]
    );
    key(&mut v, "Enter");
    assert_eq!(count.get(), 3);
    assert!(v.show_popup(opener, palette).unwrap());
    let field = v.focused();
    key_event(&mut v, "l", true, Default::default(), Some("lines"));
    assert_eq!(v.focused(), field);
    assert_eq!(c.search("LINES"), [GRID]);
    key(&mut v, "Enter");
    assert_eq!(count.get(), 4);
    assert_eq!(v.focused(), Some(opener));
    let bar = find(&v, v.root, "role", "toolbar");
    let button = find(&v, bar, "data-command", "1");
    v.focus_node(button).unwrap();
    key_event(
        &mut v,
        "ArrowRight",
        true,
        Modifiers {
            alt: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(t.order(), [FIT, GRID, LOCK]);
    assert_eq!(v.focused(), Some(button));
    let p = center(&v, button);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, p);
    assert_eq!(count.get(), 5);
    t.set_capacity(1);
    v.refresh().unwrap();
    let more = find(&v, bar, "commandfor", "more");
    v.focus_node(more).unwrap();
    key(&mut v, "Enter");
    assert_eq!(v.active_popup(), Some(id(&v, "more")));
    key(&mut v, "Enter");
    assert_eq!(count.get(), 6);
    assert_eq!(v.focused(), Some(more));
    t.restore_defaults();
    key(&mut v, "F6");
    native(&mut v, "F6", Default::default(), None, None, true);
    assert_eq!(count.get(), 7);
    assert_eq!(t.order(), [GRID, FIT, LOCK]);
    assert_eq!(c.status(), "Grid");
    assert_eq!(v.invoke_command(GRID), CommandResult::Invoked(GRID));
    assert_eq!(count.get(), 8);
}

#[test]
fn open_menu_updates_and_dead_opener_fallback() {
    let Studio {
        mut v, c, count, ..
    } = studio();
    let [opener, home] = ["open", "fallback"].map(|n| id(&v, n));
    submenu(&mut v);
    let focused = v.focused().unwrap();
    c.remap(GRID, Some("F7".parse().unwrap())).unwrap();
    v.refresh().unwrap();
    assert_eq!(v.focused(), Some(focused));
    assert_eq!(attr(&v, focused, "aria-keyshortcuts"), Some("F7"));
    key(&mut v, "F6");
    assert_eq!(count.get(), 0);
    key(&mut v, "F7");
    assert_eq!(count.get(), 1);
    assert_eq!(v.focused(), Some(opener));
    submenu(&mut v);
    c.set_enabled(GRID, false).unwrap();
    v.refresh().unwrap();
    assert_eq!(attr(&v, v.focused().unwrap(), "data-command"), Some("3"));
    key(&mut v, "F7");
    assert_eq!(v.last_command(), CommandResult::Disabled(GRID));
    c.set_enabled(GRID, true).unwrap();
    c.set_hidden(GRID, true).unwrap();
    key(&mut v, "F7");
    assert_eq!(v.last_command(), CommandResult::Hidden(GRID));
    assert!(!c.search("").contains(&GRID));
    assert_eq!(count.get(), 1);
    v.document.unmount(opener);
    v.refresh().unwrap();
    assert_eq!(v.active_popup(), None);
    assert_eq!(v.focused(), Some(home));
    let palette = id(&v, "palette");
    v.show_popup(home, palette).unwrap();
    v.document.unmount(home);
    v.refresh().unwrap();
    assert_eq!(v.active_popup(), None);
    assert_eq!(attr(&v, v.focused().unwrap(), "data-command"), Some("3"));
}

#[test]
fn modal_rejects_other_scopes_and_command_removal_is_immediate() {
    let mut v = view(
        html! {<main><button id="member" data-command="1">"Action"</button>
            <dialog id="modal"><button data-command="1">"Action"</button><button>"Cancel"</button></dialog>
        </main>},
    );
    let c = v.commands().clone();
    let hits = Rc::new(Cell::new(0));
    let called = hits.clone();
    c.register(binding(GRID, Document, "F8"), move |_| {
        called.set(called.get() + 1)
    })
    .unwrap();
    let modal = id(&v, "modal");
    v.show_modal(modal).unwrap();
    key(&mut v, "F8");
    let member = find(&v, modal, "data-command", "1");
    assert!(!v.focus_node(member).unwrap());
    assert_eq!(v.invoke_command(GRID), CommandResult::OutOfScope(GRID));
    assert_eq!(hits.get(), 0);
    v.close_modal().unwrap();
    c.set_enabled(GRID, false).unwrap();
    key(&mut v, "F8");
    assert_eq!(hits.get(), 0);
    c.set_enabled(GRID, true).unwrap();
    key(&mut v, "F8");
    assert_eq!(hits.get(), 1);
    let action = id(&v, "member");
    v.focus_node(action).unwrap();
    v.document.listen(action, "click", false, move |_| {
        c.remove(GRID);
    });
    key(&mut v, "Enter");
    assert_eq!(v.last_command(), CommandResult::Missing(GRID));
    assert_eq!(hits.get(), 1);
}

#[test]
fn dispatch_can_unmount_the_opener_and_retire_the_command() {
    let Studio { mut v, c, .. } = studio();
    let opener = id(&v, "open");
    let home = id(&v, "fallback");
    c.remove(GRID);
    c.register(Command::new(GRID, "Close", Document), move |v| {
        assert!(v.document.unmount(opener));
        assert!(v.commands().remove(GRID));
    })
    .unwrap();
    v.refresh().unwrap();
    submenu(&mut v);
    key(&mut v, "Enter");
    assert_eq!(v.focused(), Some(home));
    assert!(v.active_popup().is_none());
    assert_eq!(v.last_command(), CommandResult::Invoked(GRID));
    assert_eq!(v.invoke_command(GRID), CommandResult::Missing(GRID));
}

#[test]
fn palette_pages_are_keyboard_reachable_and_composition_precedes_search() {
    let Studio { mut v, c, .. } = studio();
    let open = id(&v, "open");
    let palette = id(&v, "palette");
    for n in 4..=10 {
        c.register(
            Command::new(CommandId(n), format!("動作 {n}"), Document),
            |_| {},
        )
        .unwrap();
    }
    assert!(v.show_popup(open, palette).unwrap());
    let field = v.focused().unwrap();
    v.handle(InputEvent::Preedit("動".into(), None)).unwrap();
    key(&mut v, "Enter");
    assert_eq!(v.focused(), Some(field));
    assert_eq!(v.active_popup(), Some(palette));
    v.handle(InputEvent::CancelIme).unwrap();
    // Seven enabled actions and the Next control.
    for _ in 0..8 {
        key(&mut v, "Tab");
    }
    key(&mut v, "Enter");
    assert_eq!(v.active_popup(), Some(palette));
    v.focus_node(field).unwrap();
    key(&mut v, "ArrowDown");
    assert_eq!(attr(&v, v.focused().unwrap(), "data-command"), Some("9"));
    key(&mut v, "Enter");
    assert_eq!(v.last_command(), CommandResult::Invoked(CommandId(9)));
    assert_eq!(v.focused(), Some(open));
}

#[cfg(feature = "accessibility")]
#[test]
fn accesskit_reports_live_menu_state_and_invokes_once() {
    use silvan::accesskit::{Action, ActionRequest, Role, Toggled, TreeId};
    let Studio {
        mut v, c, count, ..
    } = studio();
    submenu(&mut v);
    let tree = v.accessibility_tree(1.5);
    let (_, item) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
    assert_eq!(item.role(), Role::MenuItemCheckBox);
    assert_eq!(item.label(), Some("Grid"));
    assert_eq!(item.toggled(), Some(Toggled::True));
    assert_eq!(item.keyboard_shortcut(), Some("F6"));
    assert_eq!(item.tooltip(), Some("Show lines (F6)"));
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.label() == Some("Lock") && n.is_disabled())
    );
    assert!(tree.nodes.iter().any(|(_, n)| n.role() == Role::Toolbar));
    let click = ActionRequest {
        action: Action::Click,
        data: None,
        target_tree: TreeId::ROOT,
        target_node: tree.focus,
    };
    v.accessibility_action(&click).unwrap();
    assert_eq!(count.get(), 1);
    assert_eq!(v.focused(), Some(id(&v, "open")));
    c.set_document_active(false);
    assert_eq!(v.invoke_command(GRID), CommandResult::OutOfScope(GRID));
    key(&mut v, "F6");
    v.accessibility_action(&click).unwrap();
    assert_eq!(count.get(), 1);
}
