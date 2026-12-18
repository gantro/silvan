//! One per-window registry used by menus, the toolbar, the palette and keys.
use silvan::{
    Command, CommandId, CommandScope, Commands, InputEvent, InputView, MenuItem, Modifiers,
    Toolbar, command_menu, command_palette, command_toolbar, prelude::*,
};
mod bench;

const GRID: CommandId = CommandId(1);
const FIT: CommandId = CommandId(2);
const LOCK: CommandId = CommandId(3);
const REMAP: CommandId = CommandId(4);
const RESET: CommandId = CommandId(5);
const FIND: CommandId = CommandId(6);

fn app() -> silvan::Result<App<'static>> {
    Ok(App::new()
        .title("Silvan command studio")
        .size(840, 650)
        .font(Font::from_bytes(include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),0)?)
        .stylesheet(css!(
            "main {height:100%;padding:24px;background:#eef3f4;color:#173548}
             h2 {font-size:22px;margin:0 0 14px}
             header, [role=toolbar] {display:flex;gap:6px;margin-bottom:8px}
             [role=tooltip], [role=status] {height:24px;font-size:14px}
             [role=status] {font-weight:600;color:#185453}
             #drawing {display:block;width:100%;height:150px;margin:14px 0;background:#173548;color:white;font-size:21px}
             menu.command-menu, .command-palette {width:292px;padding:6px;background:white;color:#173548;border:1px solid #6e8992}
             .command-menu button, .command-palette button, .command-palette input {display:block;width:100%;text-align:left}
             .command-palette {width:380px}
             button {font-size:14px;padding:7px 10px}
             p {margin:12px 0;font-size:14px}"
        )))
}

fn press(v: &mut InputView<'_>, key: &str, primary: bool) -> silvan::Result<()> {
    v.handle(InputEvent::Key {
        key: key.into(),
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            shortcut: primary,
            ..Default::default()
        },
        text: None,
    })?;
    Ok(())
}

fn studio() -> (Commands, View) {
    let commands = Commands::new();
    let toolbar = Toolbar::new(vec![GRID, FIT, LOCK, REMAP, RESET], 3);
    let document = CommandScope::Document;
    let application = CommandScope::Application;
    let mut grid =
        Command::new(GRID, "Show grid", document).with_shortcut("Primary+G".parse().unwrap());
    grid.description = "Toggle construction lines".into();
    grid.checked = Some(false);
    commands
        .register(grid, |v| {
            let c = v.commands();
            let next = c.get(GRID).unwrap().checked != Some(true);
            c.set_checked(GRID, Some(next)).unwrap();
            c.set_status(if next { "Grid visible" } else { "Grid hidden" });
        })
        .unwrap();
    let zoom = signal(100);
    let view_zoom = zoom.clone();
    commands
        .register(
            Command::new(FIT, "Fit part", document).with_shortcut("Primary+K F".parse().unwrap()),
            move |_| zoom.set(175),
        )
        .unwrap();
    let mut lock = Command::new(LOCK, "Lock selection", document);
    lock.enabled = false;
    commands.register(lock, |_| unreachable!()).unwrap();
    commands
        .register(Command::new(REMAP, "Bind grid to F6", application), |v| {
            v.commands()
                .remap(GRID, Some("F6".parse().unwrap()))
                .unwrap()
        })
        .unwrap();
    let defaults = toolbar.clone();
    commands
        .register(
            Command::new(RESET, "Restore defaults", application),
            move |v| {
                defaults.restore_defaults();
                v.commands().restore_defaults();
            },
        )
        .unwrap();
    commands
        .register(
            Command::new(FIND, "Find command", application)
                .with_shortcut("Primary+P".parse().unwrap()),
            |v| {
                let anchor = v
                    .focused()
                    .unwrap_or_else(|| v.document.find_id(v.root, "find").unwrap());
                let palette = v.document.find_id(v.root, "palette").unwrap();
                v.show_popup(anchor, palette).unwrap();
            },
        )
        .unwrap();
    let bar = command_toolbar(&commands, &toolbar, "overflow");
    let menu = command_menu(
        "view",
        "View",
        &commands,
        vec![
            MenuItem::Submenu {
                label: "Display".into(),
                panel: "display".into(),
            },
            MenuItem::Command(REMAP),
            MenuItem::Command(RESET),
        ],
    );
    let display = command_menu(
        "display",
        "Display",
        &commands,
        vec![
            MenuItem::Command(LOCK),
            MenuItem::Command(GRID),
            MenuItem::Command(FIT),
        ],
    );
    let palette = command_palette("palette", &commands);
    let state = commands.clone();
    let root = html! {
        <main>
            <h2>"Mounting plate   /   Plan view"</h2>
            <header>
                <button id="open" command="show-popover" commandfor="view">"View"</button>
                <button id="find" command="show-popover" commandfor="palette">"Find command"</button>
            </header>
            child { bar }
            <button id="drawing" data-context-menu="display" command="show-popover" commandfor="display">
                {move ||format!("Plate   ·   {}%   ·   Grid {}",view_zoom.get(),
                    if state.get(GRID).unwrap().checked==Some(true) {"on"} else {"off"})}
            </button>
            <input aria-label="Part name" value="Mounting plate"/>
            <p>"Right-click the plan for display options. Use Alt + Left or Right to move a toolbar button."</p>
            <p>"Use More to change the grid shortcut or restore defaults."</p>
            child { menu }
            child { display }
            child { palette }
        </main>
    };
    (commands, root)
}

// A native blur between presentations correctly dismisses a popup. Dispatch
// the synthetic keyboard sequence in one UI turn, then present each captured
// scene on its own frame. Never send an activation key to a dismissed menu.
fn smoke_scenes(
    v: &mut InputView<'_>,
    commands: &Commands,
) -> silvan::Result<[silvan::DisplayList; 2]> {
    let [opener, menu, display, palette] = ["open", "view", "display", "palette"]
        .map(|name| v.document.find_id(v.root, name).unwrap());
    v.handle(InputEvent::WindowFocus)?;
    v.focus_node(opener)?;
    assert_eq!(v.focused(), Some(opener));
    press(v, "ArrowDown", false)?;
    assert_eq!(v.active_popup(), Some(menu));
    press(v, "ArrowRight", false)?;
    v.refresh()?;
    assert_eq!(v.active_popup(), Some(display));
    assert!(v.layout.visible_bounds(display).is_some());
    let submenu = v.scene(Color([255; 4]));
    press(v, "Enter", false)?;
    assert_eq!(commands.get(GRID).unwrap().checked, Some(true));
    assert_eq!(v.focused(), Some(opener));
    press(v, "p", true)?;
    v.refresh()?;
    assert_eq!(v.active_popup(), Some(palette));
    assert!(v.layout.visible_bounds(palette).is_some());
    let search = v.scene(Color([255; 4]));
    press(v, "Escape", false)?;
    assert!(v.active_popup().is_none());
    assert_eq!(v.focused(), Some(opener));
    Ok([submenu, search])
}

fn main() -> silvan::Result<()> {
    if std::env::args().any(|a| a == "--bench") {
        return bench::run();
    }
    let smoke = std::env::args().any(|a| a == "--smoke");
    let (commands, root) = studio();
    let mut windows = app()?.windows::<()>()?;
    let mut scenes = None;
    windows.open(
        |a| a,
        || root,
        move |event, v, _| {
            match event {
                InputWindowEvent::Opened => {
                    v.set_commands(commands.clone())?;
                    v.focus_node(v.document.find_id(v.root, "open").unwrap())?;
                }
                InputWindowEvent::Presented if smoke => {
                    if scenes.is_none() {
                        scenes = Some(smoke_scenes(v, &commands)?.into_iter());
                    }
                    if let Some(scene) = scenes.as_mut().unwrap().next() {
                        return Ok(WindowAction::Replace(scene));
                    }
                    println!("Command menu, palette, activation and focus passed.");
                    return Ok(WindowAction::Close);
                }
                _ => return Ok(WindowAction::Keep),
            }
            Ok(WindowAction::Refresh)
        },
    )?;
    windows.run()
}

#[test]
fn smoke_handles_native_blur_without_changing_menu_dismissal() {
    let (commands, root) = studio();
    let mut v = app().unwrap().mount(|| root).unwrap();
    v.set_commands(commands.clone()).unwrap();
    let opener = v.document.find_id(v.root, "open").unwrap();
    v.focus_node(opener).unwrap();
    press(&mut v, "ArrowDown", false).unwrap();
    press(&mut v, "ArrowRight", false).unwrap();
    assert_eq!(v.active_popup(), v.document.find_id(v.root, "display"));
    v.handle(InputEvent::WindowBlur).unwrap();
    assert_eq!(v.active_popup(), None);
    assert_eq!(commands.get(GRID).unwrap().checked, Some(false));
    let [menu, palette] = smoke_scenes(&mut v, &commands).unwrap();
    v.handle(InputEvent::WindowBlur).unwrap();
    assert!(!menu.commands.is_empty() && !palette.commands.is_empty());
    v.handle(InputEvent::WindowFocus).unwrap();
    assert_eq!(v.focused(), Some(opener));
    assert_eq!(commands.get(GRID).unwrap().checked, Some(true));
}
