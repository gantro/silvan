//! A 100k-part explorer and a delayed provider. Run with --smoke to test
//! stale replies, materialization, keyboard selection and shutdown.
use silvan::{
    App, Explorer, ExplorerLoad, ExplorerMatches, Font, InputEvent, InputWindowEvent, Modifiers,
    TreeItem, WindowAction, css, explorer, html,
};
use std::{thread, time::Duration};

enum Reply {
    Search(ExplorerMatches),
    Load(ExplorerLoad, Vec<TreeItem>),
}
const REMOTE: u64 = 1_000_000;
fn main() -> silvan::Result<()> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let mut groups = vec![TreeItem::new(REMOTE, "Supplier library")];
    for g in 0..1000 {
        let parts = (0..100)
            .map(|i| TreeItem::new(1000 + g * 100 + i, format!("Part {g}-{i}")))
            .collect();
        groups.push(TreeItem::new(g, format!("Group {g}")).with_children(parts));
    }
    let parts = Explorer::new(groups)?;
    parts.set_unloaded(REMOTE);
    parts.set_icon(REMOTE, "↓");
    parts.set_expanded(0, true);
    let list = explorer("Assembly", &parts);
    let status = parts.clone();
    let root = html! {
        <main>
            <header><h2>"Assembly explorer"</h2>
                <p>"100,000 parts · Arrow keys to browse · Shift to extend · F2 to rename"</p>
                <input id="filter" aria-label="Filter parts" placeholder="Filter by part name"/>
            </header>
            <section>child { list }</section>
            <footer>{move || format!("{} rows    ·    {} selected    ·    V toggles visibility",status.visible_count(),status.selected().len())}</footer>
        </main>
    };
    let mut windows = App::new()
        .title("Silvan assembly explorer")
        .size(610, 820)
        .font(Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?)
        .stylesheet(css!(
            "main {height:100%;display:flex;flex-direction:column;background:#f0f4f7;color:#18364a}
            header {padding:14px} h2 {font-size:20px} p {font-size:14px;margin:6px 0 12px}
            #filter {width:100%} section {flex:1;min-height:0px}
            footer {padding:10px 14px;font-size:14px}"
        ))
        .windows::<Reply>()?;
    let mut query = String::new();
    let mut loaded = false;
    let mut stale = false;
    let mut verified = false;
    windows.open(
        |a| a,
        || root,
        move |event, v, handle| {
            let mut refresh = false;
            match event {
                InputWindowEvent::Opened if smoke => {
                    parts.set_expanded(REMOTE, true);
                    let ticket = parts.take_load().unwrap();
                    parts.set_expanded(REMOTE, false);
                    parts.set_expanded(REMOTE, true);
                    handle.send(Reply::Load(
                        ticket,
                        vec![TreeItem::new(REMOTE + 9, "Obsolete")],
                    ));
                    refresh = true;
                }
                InputWindowEvent::Message(Reply::Load(ticket, children)) => {
                    refresh = parts.complete_load(ticket, Ok(children))?;
                    stale |= !refresh;
                    loaded |= refresh;
                }
                InputWindowEvent::Message(Reply::Search(result)) => {
                    refresh = parts.apply_filter(result)
                }
                InputWindowEvent::Presented => {
                    let field = v.document.find_id(v.root, "filter").unwrap();
                    let text = v.editor(field).unwrap().value();
                    if query != text {
                        query = text.to_owned();
                        let search = parts.search(query.clone());
                        let window = handle.clone();
                        thread::spawn(move || window.send(Reply::Search(search.run())));
                    }
                    while let Some(request) = parts.take_load() {
                        let window = handle.clone();
                        thread::spawn(move || {
                            thread::sleep(Duration::from_millis(350));
                            window.send(Reply::Load(
                                request,
                                vec![TreeItem::new(REMOTE + 1, "Imported coupling")],
                            ));
                        });
                    }
                    while let Some(request) = parts.take_move() {
                        refresh |= parts
                            .apply_move(request, |r| r.key != REMOTE && r.parent != Some(REMOTE));
                    }
                    if smoke && loaded && stale {
                        if verified {
                            assert_eq!(parts.selected(), [100999]);
                            println!(
                                "Assembly smoke passed with 100,000 leaves and a delayed child."
                            );
                            return Ok(WindowAction::Close);
                        }
                        assert!(parts.row(REMOTE + 9).is_none());
                        assert_eq!(parts.key_at(1), Some(REMOTE + 1));
                        let tree = v
                            .document
                            .subtree(v.root)
                            .into_iter()
                            .find(|&id| {
                                v.document.node(id).unwrap().attribute("role") == Some("tree")
                            })
                            .unwrap();
                        assert!(v.focus_explorer(tree, 100999)?);
                        v.handle(InputEvent::Key {
                            key: "Enter".into(),
                            pressed: true,
                            repeat: false,
                            modifiers: Modifiers::default(),
                            text: None,
                        })?;
                        assert!(!parts.window().rows.is_empty());
                        verified = true;
                        refresh = true;
                    }
                }
                _ => {}
            }
            Ok(if refresh {
                WindowAction::Refresh
            } else {
                WindowAction::Keep
            })
        },
    )?;
    windows.run()
}
