use super::*;

#[test]
fn rejected_import_preserves_mounted_rows_focus_and_edit_history() {
    use silvan::{DuplicateKey, Signal, validate_keys};

    fn replace(rows: &Signal<Vec<u64>>, next: Vec<u64>) -> Result<(), DuplicateKey<u64>> {
        validate_keys(next.iter().copied())?;
        rows.set(next);
        Ok(())
    }

    let rows = signal(vec![1, 2]);
    let order = rows.clone();
    let clicks = Rc::new(RefCell::new(Vec::new()));
    let log = clicks.clone();
    let mut v = view(html! {
        <main>
            for record in order.get() {
                let log = log.clone();
                html! {
                    <input id={format!("task-{record}")} value="Task"
                        on:click={move |_| log.borrow_mut().push(record)}/>
                }
            }
        </main>
    });
    let list = v.document.node(v.root).unwrap().children()[0];
    let first = id(&v, "task-1");
    let field = id(&v, "task-2");
    v.focus_node(field).unwrap();
    key(&mut v, "End");
    v.handle(InputEvent::Commit(" draft".into())).unwrap();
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
    let editor = v.editor(field).unwrap();
    assert_eq!(editor.selected_text(), "t");
    let selection = (editor.anchor(), editor.caret());
    let before = v.document.subtree(v.root);

    let mut appended = rows.get();
    appended.extend([3, 2]);
    for (next, conflict) in [(vec![3, 1, 3], (3, 0, 2)), (appended, (2, 1, 3))] {
        let err = replace(&rows, next).unwrap_err();
        assert_eq!((err.key, err.first_index, err.duplicate_index), conflict);
        v.refresh().unwrap();
        assert_eq!(rows.get(), [1, 2]);
        assert_eq!(v.document.subtree(v.root), before);
        assert_eq!(v.focused(), Some(field));
        let editor = v.editor(field).unwrap();
        assert_eq!(editor.value(), "Task draft");
        assert_eq!((editor.anchor(), editor.caret()), selection);
        assert!(editor.can_undo());
        v.document.click(field);
    }
    assert_eq!(*clicks.borrow(), [2, 2]);
    assert!(v.undo(field).unwrap());
    assert_eq!(v.editor(field).unwrap().value(), "Task");
    assert!(v.redo(field).unwrap());
    assert_eq!(v.editor(field).unwrap().value(), "Task draft");

    replace(&rows, vec![2, 1, 3]).unwrap();
    v.refresh().unwrap();
    let third = id(&v, "task-3");
    assert_eq!(
        v.document.node(list).unwrap().children(),
        [field, first, third]
    );
    assert_eq!(v.focused(), Some(field));
    assert_eq!(v.editor(field).unwrap().value(), "Task draft");
    v.document.click(first);
    v.document.click(field);
    v.document.click(third);
    assert_eq!(*clicks.borrow(), [2, 2, 1, 2, 3]);
}

#[test]
fn fallback_types_preserve_unvalidated_text_during_mount_and_editing() {
    for (kind, draft) in [
        ("date", "2026-02-31"),
        ("number", "abc"),
        ("datetime-local", "tomorrow"),
        ("month", "13"),
        ("week", "54"),
        ("time", "25:60"),
        ("email", "missing-domain"),
        ("search", "query"),
        ("tel", "phone"),
        ("url", "address"),
        ("color", "paint"),
        ("file", "notes.txt"),
        ("image", "picture"),
        ("reset", "reset"),
        ("submit", "submit"),
    ] {
        let mut v = view(html! {
            <input type={kind} aria-label={kind} min="1" step="1" value={draft}/>
        });
        let field = v.root;
        assert_eq!(v.editor(field).unwrap().value(), draft, "{kind}");
        v.focus_node(field).unwrap();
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
        v.handle(InputEvent::Commit("typed".into())).unwrap();
        assert_eq!(v.editor(field).unwrap().value(), "typed", "{kind}");
        assert!(v.undo(field).unwrap());
        assert_eq!(v.editor(field).unwrap().value(), draft, "{kind}");

        #[cfg(feature = "accessibility")]
        {
            use silvan::accesskit::{Action, Role};
            let tree = v.accessibility_tree(1.);
            let (_, node) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
            assert_eq!(node.label(), Some(kind));
            assert_eq!(node.role(), Role::TextInput, "{kind}");
            assert_eq!(node.value(), Some(draft));
            for action in [
                Action::Focus,
                Action::ScrollIntoView,
                Action::SetValue,
                Action::ReplaceSelectedText,
                Action::SetTextSelection,
            ] {
                assert!(node.supports_action(action), "{kind} lacks {action:?}");
            }
            for action in [
                Action::Increment,
                Action::Decrement,
                Action::Click,
                Action::Expand,
            ] {
                assert!(!node.supports_action(action), "{kind} exposes {action:?}");
            }
        }
    }
}

#[cfg(feature = "accessibility")]
#[test]
fn tree_markup_keeps_generic_roles_and_only_explicit_focus() {
    use silvan::accesskit::{Action, Role};

    let v = view(html! {
        <div role="tree" aria-label="Parts" tabindex="0">
            <div role="treeitem" aria-label="Sketch" aria-expanded="true">"Sketch"</div>
        </div>
    });
    let tree = v.accessibility_tree(1.);
    for (name, focusable) in [("Parts", true), ("Sketch", false)] {
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(name))
            .unwrap();
        assert_eq!(node.role(), Role::GenericContainer);
        assert_eq!(node.supports_action(Action::Focus), focusable);
        assert_eq!(node.supports_action(Action::ScrollIntoView), focusable);
        assert!(!node.supports_action(Action::Expand));
        assert!(!node.supports_action(Action::Collapse));
        assert!(!node.supports_action(Action::Click));
    }
}

#[cfg(all(feature = "accessibility", feature = "canvas"))]
#[test]
fn drawn_shapes_do_not_create_accessibility_children() {
    use silvan::{
        Color, Rect,
        accesskit::{Action, Role},
        canvas::Canvas,
    };

    let mut v = view(html! { <canvas aria-label="Drawing" tabindex="0"/> });
    v.document
        .bind_canvas(v.root, || {
            let mut c = Canvas::new();
            for x in [0., 40.] {
                c.fill_rect(Rect::new(x, 0., 32., 32.), Color([0, 0, 0, 255]));
            }
            c.finish()
        })
        .unwrap();
    v.refresh().unwrap();
    for scale in [1., 2.] {
        let tree = v.accessibility_tree(scale);
        let (_, node) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some("Drawing"))
            .unwrap();
        assert_eq!(node.role(), Role::Canvas);
        assert!(node.children().is_empty());
        assert!(node.supports_action(Action::Focus));
        assert!(node.supports_action(Action::ScrollIntoView));
        assert!(!node.supports_action(Action::Click));
    }
}
