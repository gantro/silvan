use super::*;

fn shortcut(v: &mut InputView<'_>, key: &str, shift: bool, paste: Option<&str>) {
    key_event(
        v,
        key,
        true,
        Modifiers {
            shortcut: true,
            shift,
            alt: false,
        },
        paste,
    );
}

fn type_text(v: &mut InputView<'_>, text: &str) {
    for ch in text.chars() {
        let s = ch.to_string();
        key_event(v, &s, true, Modifiers::default(), Some(&s));
    }
}

#[test]
fn typing_paste_cut_and_ime_are_separate_and_restore_directed_selection() {
    let mut v = view(html! {<textarea/>});
    let field = v.root;
    v.focus_node(field).unwrap();
    type_text(&mut v, "Aé");
    shortcut(&mut v, "v", false, Some("👩‍💻"));
    v.handle(InputEvent::Commit("文".into())).unwrap();
    v.handle(InputEvent::Commit("字".into())).unwrap();
    for _ in 0..3 {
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
    }
    assert_eq!(v.editor(field).unwrap().selected_text(), "👩‍💻文字");
    let caret = v.ime_area();
    shortcut(&mut v, "x", false, None);
    v.finish_clipboard_write(false).unwrap();
    assert_eq!(v.editor(field).unwrap().selected_text(), "👩‍💻文字");
    shortcut(&mut v, "x", false, None);
    v.finish_clipboard_write(true).unwrap();
    assert_eq!(v.editor(field).unwrap().value(), "Aé");
    shortcut(&mut v, "z", false, None);
    let e = v.editor(field).unwrap();
    assert_eq!(e.selected_text(), "👩‍💻文字");
    assert_eq!(e.caret(), "Aé".len());
    assert_eq!(e.anchor(), e.value().len());
    assert_eq!(v.ime_area(), caret);
    for text in ["Aé👩‍💻文", "Aé👩‍💻", "Aé", ""] {
        shortcut(&mut v, "z", false, None);
        assert_eq!(v.editor(field).unwrap().value(), text);
    }
    assert!(!v.undo(field).unwrap());
    shortcut(&mut v, "Z", true, None);
    assert_eq!(v.editor(field).unwrap().value(), "Aé");
    shortcut(&mut v, "y", false, None);
    assert_eq!(v.editor(field).unwrap().value(), "Aé👩‍💻");
    for _ in 0..3 {
        assert!(v.redo(field).unwrap());
    }
    assert_eq!(v.editor(field).unwrap().value(), "Aé");
    assert!(!v.redo(field).unwrap());
}

#[test]
fn rejected_edits_and_preedit_preserve_redo_across_signal_updates() {
    let text = signal("seed".to_owned());
    let (read, write) = (text.clone(), text.clone());
    let reject = signal(false);
    let block = reject.clone();
    let mut v = view(html! {
        <input value={move ||read.get()} maxlength="8"
            on:beforeinput={move |e| if block.get() {e.prevent_default()}}
            on:input={move |e|write.set(e.value().unwrap().to_owned())}/>
    });
    let field = v.root;
    v.focus_node(field).unwrap();
    type_text(&mut v, "ling");
    assert_eq!(text.get(), "seedling");
    reject.set(true);
    assert!(!v.undo(field).unwrap());
    assert_eq!(text.get(), "seedling");
    reject.set(false);
    assert!(v.undo(field).unwrap());
    assert_eq!(text.get(), "seed");
    reject.set(true);
    assert!(!v.redo(field).unwrap());
    type_text(&mut v, "x");
    v.handle(InputEvent::Preedit("春".into(), Some((3, 3))))
        .unwrap();
    v.handle(InputEvent::Commit("春".into())).unwrap();
    reject.set(false);
    v.handle(InputEvent::Preedit("夏".into(), None)).unwrap();
    v.handle(InputEvent::CancelIme).unwrap();
    shortcut(&mut v, "v", false, Some("too long"));
    assert_eq!(text.get(), "seed");
    assert!(v.redo(field).unwrap());
    assert_eq!(text.get(), "seedling");
    assert!(v.undo(field).unwrap());
    type_text(&mut v, "s");
    assert!(!v.redo(field).unwrap());
    text.set("new".into());
    v.refresh().unwrap();
    assert!(!v.undo(field).unwrap());
    assert_eq!(v.editor(field).unwrap().value(), "new");
}

#[test]
fn history_restores_over_limit_values_but_new_edits_obey_maxlength() {
    for multiline in [false, true] {
        for lower in [false, true] {
            let limit = signal(if lower { 4 } else { 3 });
            let read = limit.clone();
            let body = if multiline {
                html! {<textarea maxlength={read.get()} value="abcd"/>}
            } else {
                html! {<input maxlength={read.get()} value="abcd"/>}
            };
            let mut v = view(body);
            let field = v.root;
            v.focus_node(field).unwrap();
            let reject = signal(false);
            let block = reject.clone();
            v.document.listen(field, "beforeinput", false, move |e| {
                if block.get() {
                    e.prevent_default();
                }
            });
            let end = v.ime_area().unwrap();
            if lower {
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
            }
            key(&mut v, "Backspace");
            limit.set(3);
            v.refresh().unwrap();
            assert_eq!(v.editor(field).unwrap().value(), "abc");
            assert!(v.editor(field).unwrap().can_undo());
            reject.set(true);
            assert!(!v.undo(field).unwrap());
            assert_eq!(v.editor(field).unwrap().value(), "abc");
            reject.set(false);
            assert!(v.undo(field).unwrap());
            let e = v.editor(field).unwrap();
            assert_eq!(e.value(), "abcd");
            assert_eq!((e.anchor(), e.caret()), (4, if lower { 3 } else { 4 }));
            if !lower {
                assert_eq!(v.ime_area(), Some(end));
            }
            type_text(&mut v, "x");
            assert_eq!(v.editor(field).unwrap().value(), "abcd");
            limit.set(2);
            v.refresh().unwrap();
            reject.set(true);
            assert!(!v.redo(field).unwrap());
            reject.set(false);
            assert!(v.redo(field).unwrap());
            assert_eq!(v.editor(field).unwrap().value(), "abc");
            type_text(&mut v, "x");
            assert_eq!(v.editor(field).unwrap().value(), "abc");
            key(&mut v, "Backspace");
            key(&mut v, "Backspace");
            type_text(&mut v, "xy");
            assert_eq!(v.editor(field).unwrap().value(), "ax");
        }
    }
}

#[test]
fn save_boundary_and_navigation_split_typing_and_reveal_the_restored_caret() {
    let mut v = view(html! {<input style="width:70px"/>});
    let field = v.root;
    v.focus_node(field).unwrap();
    type_text(&mut v, "long long value");
    let end = v.ime_area().unwrap();
    v.end_typing(field);
    type_text(&mut v, "!");
    key(&mut v, "Home");
    type_text(&mut v, "prefix");
    assert!(v.undo(field).unwrap());
    assert_eq!(v.editor(field).unwrap().value(), "long long value!");
    assert_eq!(v.editor(field).unwrap().caret(), 0);
    assert!(v.undo(field).unwrap());
    assert_eq!(v.editor(field).unwrap().value(), "long long value");
    assert_eq!(v.ime_area(), Some(end));
    v.clear_history(field);
    assert!(!v.undo(field).unwrap() && !v.redo(field).unwrap());
}

#[test]
fn history_is_local_to_the_mounted_editable_control() {
    let show = signal(true);
    let visible = show.clone();
    let mut v = view(html! {<main>
        if visible.get() { html! {<input id="first" value="A"/>} }
        <input id="second" value="B"/>
        <input id="locked" readonly="" value="read only"/>
    </main>});
    let first = id(&v, "first");
    let second = id(&v, "second");
    v.focus_node(first).unwrap();
    type_text(&mut v, "1");
    v.focus_node(second).unwrap();
    type_text(&mut v, "2");
    show.set(false);
    v.refresh().unwrap();
    assert!(v.editor(first).is_none());
    show.set(true);
    v.refresh().unwrap();
    let fresh = id(&v, "first");
    assert_ne!(fresh, first);
    assert!(!v.undo(fresh).unwrap());
    assert!(!v.undo(id(&v, "locked")).unwrap());
    assert!(v.undo(second).unwrap());
    assert_eq!(v.editor(second).unwrap().value(), "B");
}
