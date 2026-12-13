use super::*;

#[test]
fn rejected_import_preserves_mounted_rows_focus_and_edit_history() {
    use silvan::Signal;
    use std::collections::HashSet;

    // Validate the full replacement before publishing it, as in docs/collections.md.
    fn import(rows: &Signal<Vec<u64>>, incoming: Vec<u64>) -> Result<(), u64> {
        let mut seen = HashSet::new();
        for &id in &incoming {
            if !seen.insert(id) {
                return Err(id);
            }
        }
        rows.set(incoming);
        Ok(())
    }

    let rows = signal(vec![1, 2]);
    let order = rows.clone();
    let mut v = view(html! {
        <main>
            for record in order.get() {
                html! { <input id={format!("task-{record}")} value="Task"/> }
            }
        </main>
    });
    let field = id(&v, "task-2");
    v.focus_node(field).unwrap();
    key(&mut v, "End");
    v.handle(InputEvent::Commit(" draft".into())).unwrap();
    let before = v.document.subtree(v.root);

    assert_eq!(import(&rows, vec![3, 1, 3]), Err(3));
    v.refresh().unwrap();
    assert_eq!(rows.get(), [1, 2]);
    assert_eq!(v.document.subtree(v.root), before);
    assert_eq!(v.focused(), Some(field));
    assert_eq!(v.editor(field).unwrap().value(), "Task draft");
    assert!(v.undo(field).unwrap());
    assert_eq!(v.editor(field).unwrap().value(), "Task");

    import(&rows, vec![2, 1, 3]).unwrap();
    v.refresh().unwrap();
    assert_eq!(id(&v, "task-2"), field);
    assert_eq!(v.focused(), Some(field));
    assert!(v.document.find_id(v.root, "task-3").is_some());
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
