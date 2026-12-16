use silvan::{
    Cascade, Document, Font, InputEvent, InputView, LayoutTree, Modifiers, NodeId, Phase, Pointer,
    PointerPhase, TextRenderMode, View, control_stylesheet, css, html, signal,
};
use std::{cell::RefCell, rc::Rc};

#[path = "input/commands.rs"]
mod commands;
#[path = "input/contracts.rs"]
mod contracts;
#[path = "input/controls.rs"]
mod controls;
#[path = "input/devices.rs"]
mod devices;
#[path = "input/dock.rs"]
mod dock;
#[path = "input/explorer.rs"]
mod explorer;
#[path = "input/history.rs"]
mod history;
#[path = "input/long_notes.rs"]
mod long_notes;
#[path = "input/mouse.rs"]
mod mouse;
#[path = "input/password.rs"]
mod password;
#[path = "input/properties.rs"]
mod properties;
#[path = "input/pseudo_classes.rs"]
mod pseudo_classes;
#[path = "input/tree.rs"]
mod tree;
#[path = "input/validated.rs"]
mod validated;
#[path = "input/wheel.rs"]
mod wheel;

fn view(body: View) -> InputView<'static> {
    let styles = css!(
        "main {width:100%;height:100%;overflow:auto;} input, textarea, button, select {display:block;} dialog {top:10px;left:10px;width:180px;}"
    );
    styled_view(body, styles)
}
fn styled_view(body: View, styles: &'static silvan::Stylesheet) -> InputView<'static> {
    let mut doc = Document::new();
    let root = doc.mount(body);
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )
    .unwrap();
    let layout = LayoutTree::new(Cascade::new(&[control_stylesheet()], &[styles]), font);
    InputView::new(doc, root, layout, [320., 240.], TextRenderMode::Raster).unwrap()
}
fn id(v: &InputView<'_>, name: &str) -> NodeId {
    v.document.find_id(v.root, name).unwrap()
}
fn key_event(
    v: &mut InputView<'_>,
    key: &str,
    pressed: bool,
    modifiers: Modifiers,
    text: Option<&str>,
) {
    v.handle(InputEvent::Key {
        key: key.into(),
        pressed,
        repeat: false,
        modifiers,
        text: text.map(str::to_owned),
    })
    .unwrap();
}
fn key(v: &mut InputView<'_>, s: &str) {
    key_event(v, s, true, Modifiers::default(), None);
}
fn center(v: &InputView<'_>, id: NodeId) -> [f32; 2] {
    let r = v.layout.bounds(id).unwrap();
    [r.x + r.width / 2., r.y + r.height / 2.]
}
fn pointer(v: &mut InputView<'_>, pointer: Pointer, phase: PointerPhase, position: [f32; 2]) {
    v.handle(InputEvent::Pointer {
        pointer,
        phase,
        position,
    })
    .unwrap();
}
fn attr<'a>(v: &'a InputView<'_>, id: NodeId, name: &str) -> Option<&'a str> {
    v.document.node(id)?.attribute(name)
}

#[test]
fn anchored_menu_and_popover_share_geometry_focus_and_activation() {
    let mut v = view(html! {<main>
        <button id="file" command="show-popover" commandfor="menu">"File"</button>
        <menu id="menu" aria-label="File" popover="">
            <button role="menuitem" id="open">"Open"</button>
            <button role="menuitem" aria-disabled="true">"Save"</button>
            <button role="menuitem" id="as">"Save As"</button>
        </menu>
        <button id="details" command="show-popover" commandfor="panel">"Details"</button>
        <div popover="" id="panel"><button id="done" command="hide-popover">"Done"</button></div>
    </main>});
    let [file, menu, open, save_as, details, panel, done] =
        ["file", "menu", "open", "as", "details", "panel", "done"].map(|name| id(&v, name));
    assert!(v.layout.bounds(menu).is_none());
    let count = Rc::new(std::cell::Cell::new(0));
    let clicked = count.clone();
    v.document.listen(save_as, "click", false, move |_| {
        clicked.set(clicked.get() + 1)
    });
    v.focus_node(file).unwrap();
    key(&mut v, "ArrowDown");
    assert_eq!(v.focused(), Some(open));
    let anchor = v.layout.bounds(file).unwrap();
    let popup = v.layout.bounds(menu).unwrap();
    assert_eq!((popup.x, popup.y), (anchor.x, anchor.y + anchor.height));
    key(&mut v, "ArrowDown");
    assert_eq!(v.focused(), Some(save_as));
    #[cfg(feature = "accessibility")]
    {
        use silvan::accesskit::Role;
        let tree = v.accessibility_tree(2.);
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Menu && n.label() == Some("File"))
        );
        assert!(tree.nodes.iter().any(|(_, n)| n.role() == Role::MenuItem
            && n.label() == Some("Save")
            && n.is_disabled()));
        assert!(
            tree.nodes
                .iter()
                .any(|(id, n)| *id == tree.focus && n.label() == Some("Save As"))
        );
    }
    key(&mut v, "Enter");
    assert_eq!(count.get(), 1);
    assert_eq!(v.focused(), Some(file));
    assert_eq!(v.active_popup(), None);
    key(&mut v, "ArrowUp");
    assert_eq!(v.focused(), Some(save_as));
    key(&mut v, "Escape");
    assert_eq!(v.focused(), Some(file));
    assert_eq!(count.get(), 1);
    key(&mut v, "Enter");
    let point = center(&v, save_as);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, point);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, point);
    assert_eq!(count.get(), 2);
    assert!(v.show_popup(details, panel).unwrap());
    assert_eq!(v.focused(), Some(done));
    key(&mut v, "Escape");
    assert_eq!(v.focused(), Some(details));
    assert!(v.layout.bounds(panel).is_none());
    // A narrower, shorter viewport forces the same menu above its opener.
    let mut v = view(html! {<main>
        <button id="anchor" style="position:absolute;left:250px;top:180px" command="show-popover" commandfor="m">"File"</button>
        <menu id="m" popover=""><button role="menuitem">"Open"</button><button role="menuitem">"Save As"</button></menu>
    </main>});
    let anchor = id(&v, "anchor");
    let panel = id(&v, "m");
    assert!(v.show_popup(anchor, panel).unwrap());
    let r = v.layout.bounds(panel).unwrap();
    assert!(r.y + r.height <= v.layout.bounds(anchor).unwrap().y + 0.01);
    assert!(r.x + r.width <= 320.01);
    v.handle(InputEvent::WindowBlur).unwrap();
    assert!(v.active_popup().is_none());
    v.handle(InputEvent::WindowFocus).unwrap();
    assert_eq!(v.focused(), Some(anchor));
}
#[test]
fn events_capture_target_bubble_then_default_and_flush() {
    let value = signal(String::from("off"));
    let write = value.clone();
    let mut v = view(
        html! {<main><section id="group"><input id="check" type="checkbox" on:input={move|e|write.set(e.value().unwrap().into())}/></section><p id="status">{move||value.get()}</p></main>},
    );
    let control = id(&v, "check");
    let group = id(&v, "group");
    let root = v.root;
    let log = Rc::new(RefCell::new(vec![]));
    for (node, capture) in [
        (root, true),
        (group, true),
        (control, true),
        (control, false),
        (group, false),
        (root, false),
    ] {
        let log = log.clone();
        v.document.listen(node, "click", capture, move |e| {
            log.borrow_mut().push((e.target, e.current_target, e.phase))
        });
    }
    let p = center(&v, control);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, p);
    let seen = log.borrow().clone();
    assert_eq!(
        seen,
        vec![
            (control, root, Phase::Capture),
            (control, group, Phase::Capture),
            (control, control, Phase::Target),
            (control, control, Phase::Target),
            (control, group, Phase::Bubble),
            (control, root, Phase::Bubble)
        ]
    );
    assert!(v.document.is_checked(control));
    assert_eq!(attr(&v, control, "checked"), None);
    let text = v.document.node(id(&v, "status")).unwrap().children()[0];
    assert_eq!(v.document.node(text).unwrap().text(), Some("true"));
    v.document.listen(group, "click", true, |e| {
        e.prevent_default();
        e.stop_propagation()
    });
    key(&mut v, " ");
    key_event(&mut v, " ", false, Modifiers::default(), None);
    assert!(v.document.is_checked(control));
}

#[test]
fn tab_order_disabled_controls_and_modal_focus_restoration() {
    let mut v = view(
        html! {<main><button disabled="" id="disabled"/><button id="launch" command="show-modal" commandfor="dialog">"Open"</button>
        <input id="first" tabindex="1"/><input id="skip" tabindex="-1"/>
        <dialog id="dialog"><button id="close" command="close">"Close"</button><input id="other"/></dialog></main>},
    );
    let launch = id(&v, "launch");
    let first = id(&v, "first");
    let close = id(&v, "close");
    let other = id(&v, "other");
    let dialog = id(&v, "dialog");
    assert!(v.layout.bounds(dialog).is_none());
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(first));
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(launch));
    key(&mut v, "Enter");
    assert_eq!(v.modal(), Some(dialog));
    assert_eq!(v.focused(), Some(close));
    assert!(!v.focus_node(first).unwrap());
    key_event(
        &mut v,
        "Tab",
        true,
        Modifiers {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(v.focused(), Some(other));
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(close));
    key(&mut v, "Enter");
    assert_eq!(v.focused(), Some(launch));
    assert!(v.modal().is_none());
    key(&mut v, "Enter");
    key(&mut v, "Escape");
    assert_eq!(v.focused(), Some(launch));
}

#[test]
fn composition_selection_validation_and_clipboard_share_the_editor() {
    let mut v = view(
        html! {<main><input id="text" value="Aé" on:beforeinput={|e|if e.value().unwrap().contains('!'){e.prevent_default()}}/><textarea id="notes">"Notes"</textarea></main>},
    );
    let field = id(&v, "text");
    v.focus_node(field).unwrap();
    key_event(
        &mut v,
        "ArrowLeft",
        true,
        Modifiers {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(v.editor(field).unwrap().selected_text(), "é");
    let shortcut = Modifiers {
        shortcut: true,
        ..Default::default()
    };
    key_event(&mut v, "c", true, shortcut, None);
    assert_eq!(v.pending_clipboard_text(), Some("é"));
    v.finish_clipboard_write(true).unwrap();
    let before = v.ime_area().unwrap();
    v.handle(InputEvent::Preedit("abc".into(), Some((0, 2))))
        .unwrap();
    assert_eq!(v.editor(field).unwrap().visible_selection(), 1..3);
    v.handle(InputEvent::Preedit("abc".into(), None)).unwrap();
    assert_eq!(v.ime_area(), Some(before));
    v.handle(InputEvent::Preedit("日本".into(), Some((6, 6))))
        .unwrap();
    assert_eq!(v.editor(field).unwrap().value(), "Aé");
    assert!(v.ime_area().unwrap().x > before.x);
    v.handle(InputEvent::CancelIme).unwrap();
    assert_eq!(v.editor(field).unwrap().selected_text(), "é");
    v.handle(InputEvent::Preedit("🌱".into(), Some((4, 4))))
        .unwrap();
    v.handle(InputEvent::Commit("🌱".into())).unwrap();
    assert_eq!(attr(&v, field, "value"), Some("A🌱"));
    key(&mut v, "Backspace");
    assert_eq!(attr(&v, field, "value"), Some("A"));
    key_event(&mut v, "v", true, shortcut, Some("B\r\nC"));
    assert_eq!(attr(&v, field, "value"), Some("ABC"));
    key_event(&mut v, "!", true, Modifiers::default(), Some("!"));
    assert_eq!(attr(&v, field, "value"), Some("ABC"));
    key_event(&mut v, "a", true, shortcut, None);
    key_event(&mut v, "x", true, shortcut, None);
    assert_eq!(v.pending_clipboard_text(), Some("ABC"));
    v.finish_clipboard_write(false).unwrap();
    assert_eq!(v.editor(field).unwrap().selected_text(), "ABC");
    key_event(&mut v, "x", true, shortcut, None);
    v.finish_clipboard_write(true).unwrap();
    assert_eq!(attr(&v, field, "value"), Some(""));
    key(&mut v, "Tab");
    let notes = id(&v, "notes");
    assert_eq!(v.editor(notes).unwrap().value(), "Notes");
    key(&mut v, "Enter");
    v.handle(InputEvent::Commit("🌱".into())).unwrap();
    assert_eq!(v.editor(notes).unwrap().value(), "Notes\n🌱");
    key(&mut v, "ArrowUp");
    assert_eq!(v.editor(notes).unwrap().caret(), 1);
    v.handle(InputEvent::WindowBlur).unwrap();
    assert!(!v.accepts_ime());
    assert!(v.ime_area().is_none());
}

#[test]
fn capture_survives_leaving_bounds_but_cancel_and_unmount_release_it() {
    let mut v = view(
        html! {<main><input type="range" min="2" max="8" step="2" id="range"/><input type="checkbox" id="check"/></main>},
    );
    let range = id(&v, "range");
    let check = id(&v, "check");
    let r = center(&v, range);
    let p = center(&v, check);
    let finger = Pointer::Touch(6);
    pointer(&mut v, finger, PointerPhase::Down, r);
    assert!(!v.can_coalesce_mouse_moves());
    pointer(&mut v, Pointer::Touch(7), PointerPhase::Up, p);
    assert_eq!(v.captured(), Some(range));
    pointer(&mut v, finger, PointerPhase::Move, [700., 240.]);
    assert_eq!(attr(&v, range, "value"), Some("8"));
    pointer(&mut v, finger, PointerPhase::Up, [700., 240.]);
    assert!(v.captured().is_none());
    pointer(&mut v, finger, PointerPhase::Down, p);
    pointer(&mut v, finger, PointerPhase::Cancel, p);
    pointer(&mut v, finger, PointerPhase::Up, p);
    assert!(!v.document.is_checked(check));
    pointer(&mut v, finger, PointerPhase::Down, p);
    pointer(&mut v, finger, PointerPhase::Up, p);
    assert!(v.document.is_checked(check));
    pointer(&mut v, finger, PointerPhase::Down, p);
    v.document.unmount(check);
    v.refresh().unwrap();
    assert!(v.captured().is_none());
    assert!(v.focused().is_none());
}

#[test]
fn only_unobserved_mouse_range_moves_are_replaceable() {
    for listener in ["input", "pointermove"] {
        let mut v = view(html! {<main><input id="slider" type="range"/></main>});
        let slider = id(&v, "slider");
        let at = center(&v, slider);
        v.document.listen(slider, "change", false, |_| {});
        pointer(&mut v, Pointer::Mouse, PointerPhase::Down, at);
        assert!(v.can_coalesce_mouse_moves());
        v.document.listen(v.root, listener, true, |_| {});
        assert!(!v.can_coalesce_mouse_moves());
        pointer(&mut v, Pointer::Mouse, PointerPhase::Up, at);
        assert!(!v.can_coalesce_mouse_moves());
    }
}

#[test]
fn radio_arrows_select_popup_labels_and_readonly() {
    let mut v = view(
        html! {<main><input type="radio" name="g" id="a" checked=""/><input type="radio" name="g" id="b"/>
        <select id="select"><option>"Oak"</option><option disabled="">"Unavailable"</option><option value="elm">"Elm"</option></select>
        <label id="label" for="readonly">"Field"</label><input readonly="" value="fixed" id="readonly"/></main>},
    );
    let a = id(&v, "a");
    let b = id(&v, "b");
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(a));
    key(&mut v, "ArrowRight");
    assert_eq!(v.focused(), Some(b));
    assert!(!v.document.is_checked(a));
    assert!(v.document.is_checked(b));
    assert_eq!(attr(&v, a, "checked"), Some(""));
    assert_eq!(attr(&v, b, "checked"), None);
    key(&mut v, "Tab");
    let select = id(&v, "select");
    assert_eq!(v.focused(), Some(select));
    key(&mut v, "Enter");
    let r = v.layout.bounds(select).unwrap();
    let point = [r.x + 8., r.y + r.height + 2.5 * 16. * 1.8];
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, point);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, point);
    assert_eq!(v.document.selected_value(select).as_deref(), Some("elm"));
    key(&mut v, "ArrowUp");
    assert_eq!(v.document.selected_value(select).as_deref(), Some("Oak"));
    let p = center(&v, id(&v, "label"));
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, p);
    let field = id(&v, "readonly");
    assert_eq!(v.focused(), Some(field));
    assert!(!v.accepts_ime());
    v.handle(InputEvent::Commit("!".into())).unwrap();
    assert_eq!(attr(&v, field, "value"), Some("fixed"));
}

#[test]
fn touch_scroll_cancels_tap_and_tab_reveals_offscreen_editor() {
    let mut v = view(
        html! {<main><input type="checkbox" id="check"/><p style="height:500px"/><input id="last"/></main>},
    );
    let check = id(&v, "check");
    let last = id(&v, "last");
    let finger = Pointer::Touch(1);
    let p = center(&v, check);
    pointer(&mut v, finger, PointerPhase::Down, p);
    pointer(&mut v, finger, PointerPhase::Move, [p[0], p[1] - 80.]);
    pointer(&mut v, finger, PointerPhase::Up, p);
    assert!(v.layout.scroll_offset(v.root).unwrap()[1] > 0.);
    assert!(!v.document.is_checked(check));
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(last));
    assert!(v.ime_area().is_some());
}

#[test]
fn changing_input_type_releases_editor_state_and_popup_escape_restores_selection() {
    let kind = signal("text".to_owned());
    let read = kind.clone();
    let mut v = view(
        html! {<main><input id="control" type={move||read.get()} value="old"/>
        <select id="menu"><option selected="" value="a">"First"</option><option value="b">"Second"</option></select></main>},
    );
    let control = id(&v, "control");
    v.focus_node(control).unwrap();
    v.handle(InputEvent::Preedit("temporary".into(), Some((3, 3))))
        .unwrap();
    kind.set("checkbox".into());
    v.refresh().unwrap();
    assert!(!v.accepts_ime());
    assert!(v.editor(control).is_none());
    v.handle(InputEvent::Commit("late".into())).unwrap();
    assert_eq!(attr(&v, control, "value"), Some("old"));
    key(&mut v, "Tab");
    let menu = id(&v, "menu");
    assert_eq!(v.focused(), Some(menu));
    key(&mut v, "Enter");
    key(&mut v, "ArrowDown");
    key(&mut v, "Escape");
    assert_eq!(v.document.selected_value(menu).as_deref(), Some("a"));
    key(&mut v, "Enter");
    key(&mut v, "ArrowDown");
    key(&mut v, "Enter");
    assert_eq!(v.document.selected_value(menu).as_deref(), Some("b"));
    assert_eq!(attr(&v, menu, "value"), None);
}

#[cfg(all(feature = "headless", feature = "raster-text"))]
#[test]
fn offscreen_selection_paints_at_the_same_scaled_bounds_as_input()
-> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use silvan::{Color, OffscreenRenderer};
    let mut v = view(
        html! {<main><input id="field" value="    " style="padding-inline-start:23px;border-left:6px solid navy"/></main>},
    );
    let field = id(&v, "field");
    v.focus_node(field)?;
    let clear = Color([255; 4]);
    let mut gpu = OffscreenRenderer::new(&v.scene(clear))?;
    let before = gpu.render(640, 480, 2.)?;
    key_event(
        &mut v,
        "a",
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        None,
    );
    gpu.set_scene(&v.scene(clear))?;
    let after = gpu.render(640, 480, 2.)?;
    let r = v.layout.bounds(field).unwrap();
    let at = |x: f32, y: f32| 4 * ((2. * y) as usize * 640 + (2. * x) as usize);
    let inside = at(r.x + 32., r.y + r.height / 2.);
    let padding = at(r.x + 12., r.y + r.height / 2.);
    assert_eq!(after[padding..padding + 4], before[padding..padding + 4]);
    let outside = at(r.x + 12., r.y + r.height + 2.);
    assert_eq!(before[inside..inside + 4], [255; 4]);
    assert_eq!(after[inside..inside + 4], [155, 201, 225, 255]);
    assert_eq!(after[outside..outside + 4], before[outside..outside + 4]);
    Ok(())
}

#[cfg(feature = "accessibility")]
#[test]
fn accessible_selection_crosses_lines_and_replaces_the_same_graphemes_as_typing() {
    use silvan::accesskit::{
        Action, ActionData, ActionRequest, Role, TextPosition, TextSelection, TreeId,
    };
    let mut v = view(html! {<main><textarea id="field" value="Aé\n🌱B"/></main>});
    let field = id(&v, "field");
    v.focus_node(field).unwrap();
    let tree = v.accessibility_tree(1.5);
    let (target, node) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::MultilineTextInput)
        .unwrap();
    let rows = node.children();
    assert_eq!(rows.len(), 2);
    let first = &tree.nodes.iter().find(|(n, _)| *n == rows[0]).unwrap().1;
    assert_eq!(first.character_lengths(), [1, 2, 1]);
    assert_eq!(first.character_positions().unwrap().len(), 3);
    let action = |action, data| ActionRequest {
        action,
        data: Some(data),
        target_tree: TreeId::ROOT,
        target_node: *target,
    };
    let selection = TextSelection {
        anchor: TextPosition {
            node: rows[0],
            character_index: 1,
        },
        focus: TextPosition {
            node: rows[1],
            character_index: 1,
        },
    };
    assert!(
        v.accessibility_action(&action(
            Action::SetTextSelection,
            ActionData::SetTextSelection(selection)
        ))
        .unwrap()
    );
    assert_eq!(v.editor(field).unwrap().selected_text(), "é\n🌱");
    v.accessibility_action(&action(
        Action::ReplaceSelectedText,
        ActionData::Value("X".into()),
    ))
    .unwrap();
    assert_eq!(v.editor(field).unwrap().value(), "AXB");
    let tree = v.accessibility_tree(1.);
    assert!(!tree.nodes.iter().any(|(n, _)| *n == rows[1]));
}

#[cfg(feature = "accessibility")]
#[test]
fn accesskit_tree_reports_labels_scale_focus_and_routes_actions() {
    use silvan::accesskit::{Action, ActionData, ActionRequest, Role, Toggled, TreeId};
    let mut v = view(
        html! {<main><label for="name">"Observer"</label><input id="name" value="Aé"/><input type="checkbox" aria-label="Follow up"/><button disabled="">"Locked"</button></main>},
    );
    let name = id(&v, "name");
    v.focus_node(name).unwrap();
    let tree = v.accessibility_tree(2.);
    let (field, n) = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::TextInput)
        .unwrap();
    let field = *field;
    assert_eq!(n.label(), Some("Observer"));
    assert_eq!(tree.focus, field);
    assert_eq!(
        n.bounds().unwrap().width(),
        f64::from(v.layout.bounds(name).unwrap().width) * 2.
    );
    let selection = *n.text_selection().unwrap();
    assert_eq!(selection.focus.character_index, 2);
    let run = tree
        .nodes
        .iter()
        .find(|(id, _)| *id == selection.focus.node)
        .unwrap();
    assert_eq!(run.1.character_lengths(), [1, 2]);
    let action = |target_node, action, data| ActionRequest {
        target_tree: TreeId::ROOT,
        target_node,
        action,
        data,
    };
    assert!(
        v.accessibility_action(&action(
            field,
            Action::SetValue,
            Some(ActionData::Value("Oak".into()))
        ))
        .unwrap()
    );
    assert_eq!(attr(&v, name, "value"), Some("Oak"));
    let checkbox = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::CheckBox)
        .unwrap()
        .0;
    assert!(
        v.accessibility_action(&action(checkbox, Action::Click, None))
            .unwrap()
    );
    let next = v.accessibility_tree(1.);
    assert_eq!(
        next.nodes
            .iter()
            .find(|(id, _)| *id == checkbox)
            .unwrap()
            .1
            .toggled(),
        Some(Toggled::True)
    );
    let locked = tree
        .nodes
        .iter()
        .find(|(_, n)| n.role() == Role::Button)
        .unwrap();
    assert!(locked.1.is_disabled());
    assert!(
        !v.accessibility_action(&action(locked.0, Action::Click, None))
            .unwrap()
    );
    v.document.unmount(name);
    v.refresh().unwrap();
    assert!(
        !v.accessibility_action(&action(field, Action::Focus, None))
            .unwrap()
    );
}

#[cfg(feature = "accessibility")]
#[test]
fn accessibility_scroll_offsets_use_the_published_window_scale() {
    use silvan::accesskit::{Action, ActionData, ActionRequest, Point, TreeId};
    let mut view = view(
        html! {<main><section id="scroll" style="overflow:hidden;height:30px"><div style="height:100px"/></section></main>},
    );
    let scroller = id(&view, "scroll");
    let limit = view.layout.scroll_limit(scroller).unwrap()[1];
    for scale in [1., 2.] {
        let tree = view.accessibility_tree(scale);
        let (target, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.scroll_y_max() == Some(f64::from(limit) * scale))
            .unwrap();
        assert_eq!(node.scroll_y(), Some(0.));
        let request = ActionRequest {
            action: Action::SetScrollOffset,
            target_tree: TreeId::ROOT,
            target_node: *target,
            data: Some(ActionData::SetScrollOffset(Point::new(0., 15. * scale))),
        };
        assert!(view.accessibility_action(&request).unwrap());
        assert_eq!(view.layout.scroll_offset(scroller), Some([0., 15.]));
        view.layout.scroll_to(scroller, [0., 0.]);
    }
}

#[test]
fn hidden_scrolls_for_focus_but_passes_wheel_and_classic_thumb_drags() {
    let mut v = view(
        html! {<main><section id="scroll" style="width:120px;height:60px;overflow:hidden scroll;transform:translateX(20px)">
        <div id="hidden" style="height:40px;overflow:hidden"><div style="height:70px"/><button id="focus">"go"</button></div>
        <div style="height:180px"/></section></main>},
    );
    v.layout.set_scrollbar_metrics(10., false);
    v.refresh().unwrap();
    let scroller = id(&v, "scroll");
    let hidden = id(&v, "hidden");
    v.focus_node(id(&v, "focus")).unwrap();
    assert!(v.layout.scroll_offset(hidden).unwrap()[1] > 0.);
    v.layout.scroll_to(hidden, [0., 0.]);
    assert!(v.layout.scroll_at([25., 10.], [0., 15.]));
    assert_eq!(v.layout.scroll_offset(hidden), Some([0., 0.]));
    assert_eq!(v.layout.scroll_offset(scroller), Some([0., 15.]));
    assert_eq!(v.layout.hit_test([135., 10.]), Some(scroller));
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, [135., 10.]);
    assert!(v.can_coalesce_mouse_moves());
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, [135., 55.]);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, [135., 55.]);
    assert!(!v.can_coalesce_mouse_moves());
    assert!(v.layout.scroll_offset(scroller).unwrap()[1] > 100.);
}

#[test]
fn keyboard_outline_preserves_geometry_and_pointer_focus_modality() {
    let mut v =
        view(html! {<main><button id="a">"one"</button><button id="b">"two"</button></main>});
    let a = id(&v, "a");
    let b = id(&v, "b");
    let before = v.layout.bounds(a).unwrap();
    let hit = v.layout.hit_test([before.x + 1., before.y + 1.]);
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(a));
    assert_eq!(v.layout.bounds(a), Some(before));
    assert_eq!(v.layout.hit_test([before.x + 1., before.y + 1.]), hit);
    assert!(
        v.layout
            .style(a)
            .unwrap()
            .get(&silvan_schema::css::Property::OutlineWidth)
            .is_some()
    );
    let r = v.layout.bounds(b).unwrap();
    pointer(
        &mut v,
        Pointer::Mouse,
        PointerPhase::Down,
        [r.x + r.width / 2., r.y + r.height / 2.],
    );
    assert_eq!(v.focused(), Some(b));
    assert!(
        v.layout
            .style(b)
            .unwrap()
            .get(&silvan_schema::css::Property::OutlineWidth)
            .is_none()
    );
}

#[test]
fn pointer_and_visibility_overrides_preserve_layout_and_keyboard_focus() {
    let mut v = view(
        html! {<main><button id="base" style="position:absolute;left:0;top:0;width:100px;height:60px"/>
        <section id="overlay" style="position:absolute;left:0;top:0;width:100px;height:60px;pointer-events:none">
        <button id="through" style="width:20px;height:20px;pointer-events:auto;cursor:grab"/>
        <button id="keys" style="width:20px;height:20px"/></section>
        <section id="hidden" style="visibility:hidden;height:50px"><button id="off"/><button id="on" style="visibility:visible"/></section></main>},
    );
    assert_eq!(v.layout.hit_test([80., 45.]), Some(id(&v, "base")));
    assert_eq!(v.layout.hit_test([8., 8.]), Some(id(&v, "through")));
    assert_eq!(v.cursor_at([8., 8.]), "grab");
    assert!(v.focus_node(id(&v, "keys")).unwrap());
    assert!(!v.focus_node(id(&v, "off")).unwrap());
    assert!(v.focus_node(id(&v, "on")).unwrap());
    assert_eq!(v.layout.bounds(id(&v, "hidden")).unwrap().height, 50.);
    #[cfg(feature = "accessibility")]
    assert_eq!(
        v.accessibility_tree(1.)
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == silvan::accesskit::Role::Button)
            .count(),
        4
    );
}

#[test]
fn flipping_direction_moves_the_logical_inset_and_preserves_editor_selection() {
    let dir = signal("direction:ltr;position:relative");
    let read = dir.clone();
    let mut v = view(
        html! {<main style={move ||read.get()}><input id="field" value="abc" style="position:absolute;inset-inline-start:10px;width:60px"/></main>},
    );
    let field = id(&v, "field");
    v.focus_node(field).unwrap();
    key(&mut v, "Home");
    key_event(
        &mut v,
        "ArrowRight",
        true,
        Modifiers {
            shift: true,
            ..Default::default()
        },
        None,
    );
    let bounds = v.layout.bounds(field).unwrap();
    assert_eq!(v.editor(field).unwrap().selected_text(), "a");
    dir.set("direction:rtl;position:relative");
    v.refresh().unwrap();
    let mirrored = v.layout.bounds(field).unwrap();
    assert!((320. - mirrored.x - mirrored.width - bounds.x).abs() < 0.1);
    assert_eq!(v.editor(field).unwrap().selected_text(), "a");
    assert_eq!(v.focused(), Some(field));
}

#[test]
fn pointer_selection_copies_rendered_text_and_honors_atomic_and_excluded_descendants() {
    let mut v = view(
        html! {<main><p><span id="a">"alpha"</span><b id="skip" style="user-select:none">"skip"</b><span id="b">" beta"</span></p>
        <p style="user-select:none"><span id="off">"hidden"</span><span style="user-select:all" id="all">"one"<i>" two"</i></span></p></main>},
    );
    let edge = |v: &InputView<'_>, name: &str, end: bool| {
        let r = v.layout.bounds(id(v, name)).unwrap();
        [
            r.x + if end { r.width - 0.1 } else { 0.1 },
            r.y + r.height / 2.,
        ]
    };
    let copy = |v: &mut InputView<'_>| {
        key_event(
            v,
            "c",
            true,
            Modifiers {
                shortcut: true,
                ..Default::default()
            },
            None,
        );
        let text = v.pending_clipboard_text().map(str::to_owned);
        v.finish_clipboard_write(true).unwrap();
        text
    };
    let a = edge(&v, "a", false);
    let b = edge(&v, "b", true);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, a);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, b);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, b);
    assert_eq!(copy(&mut v).as_deref(), Some("alpha beta"));
    let skip = edge(&v, "skip", false);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, a);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, skip);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, skip);
    assert_eq!(copy(&mut v).as_deref(), Some("alpha"));
    for (name, expected) in [("off", Some("alpha")), ("all", Some("one two"))] {
        let p = edge(&v, name, false);
        pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
        pointer(&mut v, Pointer::Mouse, PointerPhase::Up, p);
        assert_eq!(copy(&mut v).as_deref(), expected);
    }
}
#[test]
fn caret_color_and_user_select_preserve_mutable_editor_selection() {
    let mut v = view(
        html! {<main style="caret-color:#123456"><input id="field" value="hello" style="user-select:none"/><input id="atomic" value="world" readonly="" style="user-select:all"/></main>},
    );
    let field = id(&v, "field");
    let r = v.layout.bounds(field).unwrap();
    let p = [r.x + 8., r.y + r.height / 2.];
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
    let end = [p[0] + 30., p[1]];
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, end);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, end);
    assert!(!v.editor(field).unwrap().selection().is_empty());
    key(&mut v, "Home");
    assert!(
        v.scene(silvan::Color([0; 4]))
            .commands
            .iter()
            .any(|cmd| matches!(
                cmd,
                silvan::PaintCommand::FillRect(_, silvan::Color([18, 52, 86, 255]))
            ))
    );
    key(&mut v, "Home");
    key_event(
        &mut v,
        "ArrowRight",
        true,
        Modifiers {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(v.editor(field).unwrap().selected_text(), "h");
    let atomic = id(&v, "atomic");
    let p = center(&v, atomic);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, p);
    assert_eq!(v.editor(atomic).unwrap().selected_text(), "world");
}

#[test]
fn editor_content_box_controls_glyphs_caret_and_pointer_mapping() {
    let mut v = view(html! {<main>
        <input id="a" value="abc" style="width:160px;height:50px;padding:9px 2px 1px 24px;border-left:12px solid red"/>
        <textarea id="b" style="width:160px;height:50px;direction:rtl;padding-inline-start:35px;padding-top:8px"/>
        <input id="c" value="abc"/>
    </main>});
    key(&mut v, "Tab");
    key(&mut v, "Home");
    let r = v.ime_area().unwrap();
    assert_eq!(r.x, 36.);
    assert!((r.y + r.height / 2. - 29.).abs() < 0.01);
    key(&mut v, "End");
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        pointer(&mut v, Pointer::Mouse, phase, [r.x + 0.25, r.y + 4.]);
    }
    assert_eq!(v.editor(id(&v, "a")).unwrap().caret(), 0);
    assert_eq!(v.ime_area(), Some(r));
    key(&mut v, "Tab");
    let rtl = v.ime_area().unwrap();
    assert_eq!(rtl.y, 59.);
    assert!((rtl.x + rtl.width - 124.).abs() < 0.01);
    key(&mut v, "Tab");
    key(&mut v, "Home");
    assert_eq!(v.ime_area().unwrap().x, 7.);
}

#[test]
fn unthemed_controls_use_author_content_and_label_alignment() {
    use silvan::{Color, PaintCommand};
    let mut doc = Document::new();
    let root = doc.mount(html! {<main>
        <input placeholder="abc"/><input type="button" value="abc"/>
        <select><option selected="">"abc"</option></select>
    </main>});
    let sheet = css!(
        "input,select{box-sizing:border-box;width:160px;height:40px;padding-right:20px;text-align:right}"
    );
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )
    .unwrap();
    let mut v = InputView::new(
        doc,
        root,
        LayoutTree::new(Cascade::new(&[], &[sheet]), font),
        [200., 150.],
        TextRenderMode::Raster,
    )
    .unwrap();
    let ends = v
        .scene(Color([0; 4]))
        .commands
        .iter()
        .filter_map(|c| match c {
            PaintCommand::DrawGlyphRun { run, baseline, .. } if run.glyphs.len() == 3 => {
                Some(baseline[0] + run.advance[0])
            }
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(ends, [140., 140., 124.]);
    key(&mut v, "Tab");
    assert_eq!(v.ime_area().unwrap().x, 138.5);
}

#[test]
fn ellipsis_preserves_scroll_hit_selection_and_narrow_first_cluster() {
    use silvan::{Color, PaintCommand};
    let mut v = view(html! {<main>
        <p id="clip" style="width:64px;white-space:nowrap;overflow:auto">"Supercalifragilisticexpialidocious"</p>
        <p id="cut" style="width:64px;white-space:nowrap;overflow:auto;text-overflow:ellipsis">"Supercalifragilisticexpialidocious"</p>
        <p id="tiny" style="width:5px;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">"Super"</p>
        <p id="rtl" style="width:64px;direction:rtl;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">"Supercalifragilisticexpialidocious"</p>
    </main>});
    let [clip, cut, tiny, rtl] = ["clip", "cut", "tiny", "rtl"].map(|n| id(&v, n));
    let range = v.layout.scroll_limit(clip).unwrap();
    assert!(range[0] > 180.);
    assert_eq!(v.layout.scroll_limit(cut), Some(range));
    let runs = |v: &InputView<'_>, id| {
        let r = v.layout.bounds(id).unwrap();
        v.scene(Color([0; 4]))
            .commands
            .iter()
            .filter_map(|c| match c {
                PaintCommand::DrawGlyphRun { baseline, run, .. }
                    if baseline[1] >= r.y && baseline[1] < r.y + r.height =>
                {
                    Some((baseline[0], run.advance[0], run.glyphs.len()))
                }
                _ => None,
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(runs(&v, tiny)[0].2, 1);
    let before = runs(&v, cut);
    assert_eq!(before.len(), 2);
    let y = v.layout.bounds(cut).unwrap().y + 8.;
    let end = [before[1].0 + 2., y];
    assert_eq!(v.layout.hit_test(end), v.layout.hit_test([1., y]));
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, [0.1, y]);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, end);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, end);
    key_event(
        &mut v,
        "c",
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(
        v.pending_clipboard_text(),
        Some("Supercalifragilisticexpialidocious")
    );
    assert!(v.layout.scroll_to(cut, range));
    let after = runs(&v, cut);
    assert_eq!(after.len(), 1);
    assert!((after[0].0 + after[0].1 - 64.).abs() < 0.05);
    v.layout.scroll_to(cut, [0.; 2]);
    assert_eq!(runs(&v, cut), before);
    let reversed = runs(&v, rtl);
    assert!(
        reversed[1].0 >= 0. && reversed[1].0 < reversed[0].0,
        "{reversed:?}"
    );
    assert!(v.layout.scroll_to(rtl, range));
    assert!(runs(&v, rtl)[0].0.abs() < 0.05);
}

#[test]
fn focus_reveals_translated_button_and_reserves_classic_gutter() {
    let mut v = view(
        html! {<main><section id="port" style="width:100px;height:50px;overflow:auto">
            <button id="target" style="width:40px;height:45px;padding:0;transform:translateX(120px)"/>
        </section></main>},
    );
    v.layout.set_scrollbar_metrics(10., false);
    v.handle(InputEvent::Resize([321., 240.])).unwrap();
    key(&mut v, "Tab");
    let port = id(&v, "port");
    assert_eq!(v.layout.scroll_limit(port), Some([70., 5.]));
    assert_eq!(v.layout.scroll_offset(port), Some([70., 5.]));
    assert_eq!(v.layout.hit_test([65., 20.]), Some(id(&v, "target")));
}

#[test]
fn scroll_clearance_keeps_tab_focus_below_a_sticky_header() {
    let mut v = view(
        html! {<main><section id="port" style="width:100px;height:50px;overflow:auto;scroll-padding:48% 0 0">
            <header style="height:24px;position:sticky;top:0;z-index:1"/>
            <button id="field" style="height:18px;padding:0;width:80px"/>
            <div style="height:140px"/><button id="last" style="height:18px;padding:0;width:80px"/>
        </section></main>},
    );
    let port = id(&v, "port");
    let field = id(&v, "field");
    v.layout.scroll_to(port, [0., 50.]);
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(field));
    assert_eq!(v.layout.scroll_offset(port), Some([0., 0.]));
    assert_eq!(v.layout.hit_test([5., 29.]), Some(field));
    key(&mut v, "Tab");
    assert_eq!(v.layout.scroll_offset(port), v.layout.scroll_limit(port));
    key_event(
        &mut v,
        "Tab",
        true,
        Modifiers {
            shift: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(v.layout.bounds(field).unwrap().y, 24.);
    v.handle(InputEvent::Scroll {
        position: [30., 30.],
        delta: [0., 10.],
    })
    .unwrap();
    assert_eq!(v.layout.scroll_offset(port).unwrap()[1], 10.);
}

#[test]
fn nested_scroll_margin_and_caret_reveal_use_each_scrollport() {
    let mut v = view(
        html! {<main><section id="outer" style="width:180px;height:80px;overflow:hidden;scroll-padding-bottom:10px">
            <div style="height:110px"/>
            <section id="inner" style="width:140px;height:60px;overflow:auto;scroll-padding-block:8px">
                <div style="height:90px"/>
                <input id="field" value="abc" style="height:32px;width:100px;scroll-margin-block:4px"/>
                <div style="height:90px"/>
            </section><div style="height:60px"/>
        </section></main>},
    );
    key(&mut v, "Tab");
    assert_eq!(v.layout.scroll_offset(id(&v, "inner")).unwrap()[1], 74.);
    assert_eq!(v.layout.scroll_offset(id(&v, "outer")).unwrap()[1], 92.);
    let inner = id(&v, "inner");
    v.layout.scroll_to(inner, [0., 120.]);
    key(&mut v, "Home");
    assert!((v.ime_area().unwrap().y - v.layout.bounds(inner).unwrap().y - 12.).abs() < 0.05);
}

#[test]
fn relative_padded_inline_selection_uses_painted_coordinates() {
    let mut v = view(
        html! {<main><p><span id="link" style="padding:0 12px;position:relative;left:32px;top:12px">"click me"</span></p></main>},
    );
    let r = v.layout.bounds(id(&v, "link")).unwrap();
    let a = [r.x + 12.1, r.y + 8.];
    let b = [r.x + r.width - 12.1, r.y + 8.];
    for (phase, pos) in [
        (PointerPhase::Down, a),
        (PointerPhase::Move, b),
        (PointerPhase::Up, b),
    ] {
        pointer(&mut v, Pointer::Mouse, phase, pos);
    }
    key_event(
        &mut v,
        "c",
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(v.pending_clipboard_text(), Some("click me"));
}

#[test]
fn p4_touch_none_stops_scroll_at_inner_boundary() {
    let mut v = view(
        html! {<main><section id="inner" style="overflow:auto;overscroll-behavior-y:none;height:120px">
        <div style="height:180px"/></section><div style="height:350px"/></main>},
    );
    let inner = id(&v, "inner");
    v.layout.scroll_to(inner, [0., 60.]);
    for (phase, y) in [
        (PointerPhase::Down, 90.),
        (PointerPhase::Move, 20.),
        (PointerPhase::Up, 20.),
    ] {
        pointer(&mut v, Pointer::Touch(1), phase, [30., y]);
    }
    assert_eq!(v.layout.scroll_offset(v.root), Some([0., 0.]));
}

#[test]
fn grid_auto_repeat_keeps_focus_pointer_targets_and_dom_tab_order() {
    let styles = silvan::css_file!("fixtures/grid_auto_repeat.css");
    for class in ["", "fill", "rtl", "fill rtl"] {
        let sidebar = signal("");
        let side = sidebar.clone();
        let third = signal(true);
        let shown = third.clone();
        let mut v = styled_view(
            html! {<main><aside class={side.get()}/><section class={class}>
                <button id="a"/><button id="b"/>if shown.get() {html!{<button id="c"/>}}
            </section></main>},
            styles,
        );
        v.handle(InputEvent::Resize([640., 160.])).unwrap();
        let [a, b, c] = ["a", "b", "c"].map(|s| id(&v, s));
        let clicks = Rc::new(RefCell::new(Vec::new()));
        let log = clicks.clone();
        v.document.listen(v.root, "click", false, move |e| {
            log.borrow_mut().push(e.target)
        });
        for card in [a, b] {
            key(&mut v, "Tab");
            assert_eq!(v.focused(), Some(card));
        }
        let old_c = center(&v, c);
        sidebar.set("narrow");
        v.refresh().unwrap();
        assert_eq!(v.focused(), Some(b));
        assert_ne!(v.layout.hit_test(old_c), Some(c));
        key(&mut v, "Tab");
        assert_eq!(v.focused(), Some(c));
        let point = center(&v, b);
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            pointer(&mut v, Pointer::Mouse, phase, point);
        }
        assert_eq!(v.focused(), Some(b));
        let removed = center(&v, c);
        third.set(false);
        v.refresh().unwrap();
        assert_eq!(v.focused(), Some(b));
        assert_eq!(v.document.find_id(v.root, "b"), Some(b));
        assert_eq!(
            v.layout.hit_test(removed) == Some(b),
            !class.contains("fill")
        );
        for card in [a, b] {
            key(&mut v, "Tab");
            assert_eq!(v.focused(), Some(card));
            let point = center(&v, card);
            for phase in [PointerPhase::Down, PointerPhase::Up] {
                pointer(&mut v, Pointer::Mouse, phase, point);
            }
        }
        assert_eq!(*clicks.borrow(), [b, a, b]);
    }
}

#[test]
fn p4_implicit_grid_tab_order_remains_dom_order() {
    let mut v = view(
        html! {<main style="display:grid;direction:rtl;grid-auto-flow:column;grid-auto-columns:80px">
            <button id="a" style="order:1"/><button id="b"/><button id="c"/>
        </main>},
    );
    for name in ["a", "b", "c"] {
        key(&mut v, "Tab");
        assert_eq!(v.focused(), Some(id(&v, name)));
    }
}

#[test]
fn p4_control_palettes_and_highlights_are_local() {
    use silvan::{Color, ColorScheme, PaintCommand};
    let mut doc = Document::new();
    let root=doc.mount(html!{<main>
        <section><input id="check" type="checkbox" checked=""/><input type="radio" disabled="" checked=""/>
        <input type="range"/><input id="empty" placeholder="Search"/><input readonly="" id="read" value="words"/></section>
        <input id="light" placeholder="Find"/>
        <div id="ordinary" style="user-select:all">"copy"</div>
    </main>});
    let css=css!("main{color-scheme:light dark;--mark:#ed0455} section{color-scheme:only dark;accent-color:var(--mark)}
        #light{color-scheme:light} input{display:block}
        section input::placeholder{color:var(--mark)} #light::placeholder{color:#123456}
        input:focus::selection,#ordinary::selection{color:white;background:#102030}
        @media(prefers-color-scheme:light){#check{width:31px}}");
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )
    .unwrap();
    let layout = LayoutTree::new(Cascade::new(&[control_stylesheet()], &[css]), font);
    let mut v = InputView::new(doc, root, layout, [340., 300.], TextRenderMode::Raster).unwrap();
    v.layout.set_system_theme(Some(ColorScheme::Light));
    v.refresh().unwrap();
    let check = id(&v, "check");
    let light = id(&v, "light");
    assert_eq!(v.layout.bounds(check).unwrap().width, 31.);
    let bg = |v: &InputView<'_>, n| {
        v.layout
            .style(n)
            .unwrap()
            .get(&silvan::Property::BackgroundColor)
            .unwrap()
            .color()
    };
    assert_eq!(bg(&v, check), Some(Color([38, 45, 49, 255])));
    assert_eq!(bg(&v, light), Some(Color([255; 4])));
    let scene = v.scene(Color([0; 4]));
    let ink = |c| {
        scene
            .commands
            .iter()
            .filter(|cmd| matches!(cmd,PaintCommand::DrawGlyphRun{color,..} if *color==Color(c)))
            .count()
    };
    assert_eq!(ink([237, 4, 85, 255]), 2);
    assert_eq!(ink([161, 170, 174, 255]), 1);
    assert_eq!(ink([18, 52, 86, 255]), 1);
    assert!(
        scene
            .commands
            .iter()
            .any(|c| matches!(c, PaintCommand::FillRect(_, Color([237, 4, 85, 255]))))
    );
    let selected =
        |v: &InputView<'_>| {
            let scene = v.scene(Color([0; 4]));
            assert!(
                scene
                    .commands
                    .iter()
                    .any(|c| matches!(c, PaintCommand::FillRect(_, Color([16, 32, 48, 255]))))
            );
            assert!(scene.commands.iter().any(
                |c| matches!(c,PaintCommand::DrawGlyphRun{color,..} if *color==Color([255;4]))
            ));
        };
    let read = id(&v, "read");
    let r = v.layout.bounds(read).unwrap();
    let start = [r.x + 7., r.y + 12.];
    let end = [start[0] + 26., start[1]];
    for (phase, p) in [
        (PointerPhase::Down, start),
        (PointerPhase::Move, end),
        (PointerPhase::Up, end),
    ] {
        pointer(&mut v, Pointer::Mouse, phase, p);
    }
    assert_eq!(v.focused(), Some(read));
    selected(&v);
    let r = v.layout.bounds(id(&v, "ordinary")).unwrap();
    let p = [r.x + 2., r.y + 8.];
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, p);
    selected(&v);
    v.layout.set_system_theme(Some(ColorScheme::Dark));
    v.refresh().unwrap();
    assert_eq!(v.layout.bounds(check).unwrap().width, 23.);
    assert_eq!(bg(&v, light), Some(Color([255; 4])));
}
