use super::*;
use silvan::{ChildState, Explorer, TreeItem, explorer};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    shortcut: false,
    alt: false,
};
const CTRL: Modifiers = Modifiers {
    shortcut: true,
    shift: false,
    alt: false,
};
fn items() -> Vec<TreeItem> {
    vec![
        TreeItem::new(0, "Parts").with_children(
            (1..=100)
                .map(|i| TreeItem::new(i, format!("Part {i}")))
                .collect(),
        ),
        TreeItem::new(101, "Sheet"),
    ]
}
fn mount() -> (Explorer, InputView<'static>) {
    let t = Explorer::new(items()).unwrap();
    t.set_expanded(0, true);
    let v = view(explorer("Assembly", &t));
    (t, v)
}
fn row(v: &InputView<'_>, key: u64) -> NodeId {
    v.explorer_row(v.root, key).unwrap()
}
fn click(v: &mut InputView<'_>, key: u64, m: Modifiers) {
    let p = center(v, row(v, key));
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        v.handle_with_modifiers(
            InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase,
                position: p,
            },
            m,
        )
        .unwrap();
    }
}
#[test]
fn shift_without_anchor_starts_at_the_cursor_before_pointer_focus() {
    let (t, mut v) = mount();
    assert!(v.focus_explorer(v.root, 2).unwrap());
    click(&mut v, 5, SHIFT);
    assert_eq!(t.selected(), [2, 3, 4, 5]);
    assert_eq!(t.anchor(), Some(2));
    t.clear_selection();
    assert!(v.focus_explorer(v.root, 2).unwrap());
    for _ in 0..3 {
        key_event(&mut v, "ArrowDown", true, SHIFT, None);
    }
    assert_eq!(t.selected(), [2, 3, 4, 5]);
    assert_eq!(t.anchor(), Some(2));
}

#[test]
fn disclosure_and_visibility_buttons_preserve_selection() {
    let (t, mut v) = mount();
    click(&mut v, 2, Modifiers::default());
    for (x, y) in [(47., 36.), (14., 12.)] {
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            pointer(&mut v, Pointer::Mouse, phase, [x, y]);
        }
    }
    assert!(t.row(1).unwrap().hidden);
    assert_eq!(t.visible_count(), 2);
    assert_eq!(t.selected(), [2]);
    assert_eq!(v.focused(), Some(row(&v, 0)));
}

#[test]
fn pointer_and_keyboard_ranges_preserve_logical_order() {
    let (a, mut v) = mount();
    assert_eq!(a.window().rows, 0..13);
    click(&mut v, 1, Modifiers::default());
    click(&mut v, 5, CTRL);
    click(
        &mut v,
        3,
        Modifiers {
            shift: true,
            ..CTRL
        },
    );
    let (b, mut w) = mount();
    key(&mut w, "Tab");
    assert_eq!(w.focused(), Some(row(&w, 0)));
    key(&mut w, "ArrowDown");
    key(&mut w, "Enter");
    for _ in 0..4 {
        key(&mut w, "ArrowDown");
    }
    key_event(&mut w, " ", true, CTRL, None);
    for _ in 0..2 {
        key_event(
            &mut w,
            "ArrowUp",
            true,
            Modifiers {
                shift: true,
                ..CTRL
            },
            None,
        );
    }
    assert_eq!(a.selected(), [1, 3, 4, 5]);
    assert_eq!(a.selected(), b.selected());
    assert_eq!(a.anchor(), Some(5));
    click(&mut v, 7, SHIFT);
    for _ in 0..4 {
        key_event(&mut w, "ArrowDown", true, SHIFT, None);
    }
    assert_eq!(a.selected(), [5, 6, 7]);
    assert_eq!(a.selected(), b.selected());
    key(&mut w, "End");
    assert_eq!(w.focused(), Some(row(&w, 101)));
    assert_eq!(b.selected(), [5, 6, 7]);
    key(&mut w, "Home");
    key(&mut w, "ArrowLeft");
    assert_eq!(b.visible_count(), 2);
    assert_eq!(b.selected(), [5, 6, 7]);
    key(&mut w, "ArrowRight");
    key(&mut w, "ArrowRight");
    key(&mut w, "v");
    assert!(b.row(1).unwrap().hidden);
}

#[test]
fn rename_is_keyed_across_eviction_filter_and_replacement() {
    let (t, mut v) = mount();
    assert!(v.focus_explorer(v.root, 4).unwrap());
    key(&mut v, "F2");
    let old = row(&v, 4);
    assert_eq!(v.focused(), Some(old));
    key_event(&mut v, "a", true, CTRL, None);
    v.handle(InputEvent::Commit("Crank".into())).unwrap();
    assert_eq!(t.draft(), Some((4, "Crank".into())));
    t.set_icon(4, "A");
    t.toggle_visibility(4);
    assert!(v.layout.scroll_to(v.root, [0., 1400.5]));
    v.refresh().unwrap();
    assert!(v.document.node(old).is_none());
    assert_eq!(t.window().rows.len(), 17);
    let same = row(&v, 57);
    assert!(v.layout.scroll_to(v.root, [0., 1401.5]));
    v.refresh().unwrap();
    assert_eq!(row(&v, 57), same);
    assert!(v.editor(same).is_none());
    assert!(!t.row(57).unwrap().hidden);
    assert_eq!(t.row(57).unwrap().icon, "");
    t.set_filter("Part 40");
    v.refresh().unwrap();
    assert_eq!(t.visible_count(), 2);
    assert_eq!(t.key_at(0), Some(0));
    assert_eq!(t.key_at(1), Some(40));
    t.set_filter("");
    v.refresh().unwrap();
    assert!(v.focus_explorer(v.root, 4).unwrap());
    assert_eq!(v.editor(row(&v, 4)).unwrap().value(), "Crank");
    key(&mut v, "Enter");
    assert_eq!(t.row(4).unwrap().label, "Crank");
    assert!(t.row(4).unwrap().hidden);
    t.select(4, Modifiers::default());
    t.set_filter("Sheet");
    assert_eq!(t.selected(), [4]);
    t.replace(vec![TreeItem::new(101, "Sheet")]).unwrap();
    v.refresh().unwrap();
    assert!(t.anchor().is_none());
    assert!(t.selected().is_empty());
    assert_eq!(v.focused(), Some(row(&v, 101)));
}
#[test]
fn rename_respects_ime_and_invalidates_older_search_snapshots() {
    let (t, mut v) = mount();
    key(&mut v, "Tab");
    key(&mut v, "ArrowDown");
    key(&mut v, "F2");
    let field = row(&v, 1);
    assert!(v.ime_area().is_some());
    v.handle(InputEvent::Preedit("x".into(), None)).unwrap();
    assert!(v.editor(field).unwrap().composing());
    key(&mut v, "Escape");
    assert!(!v.editor(field).unwrap().composing());
    assert!(t.draft().is_some());
    key(&mut v, "Escape");
    assert!(t.draft().is_none());
    assert_eq!(v.focused(), Some(row(&v, 1)));
    let stale = t.search("Part 1");
    key(&mut v, "F2");
    key_event(&mut v, "a", true, CTRL, None);
    v.handle(InputEvent::Commit("Camshaft".into())).unwrap();
    key(&mut v, "Enter");
    assert!(!t.apply_filter(stale.run()));
    t.set_filter("CAMSHAFT");
    v.try_refresh().unwrap();
    assert_eq!(t.visible_count(), 2);
    assert_eq!(t.key_at(1), Some(1));
    assert_eq!(v.focused(), Some(row(&v, 1)));
}

#[test]
fn pending_work_is_scoped_to_document_branch_and_generation() {
    let make = || Explorer::new(vec![TreeItem::new(0, "Remote")]).unwrap();
    let t = make();
    let mut v = view(explorer("Download", &t));
    assert!(t.set_unloaded(0));
    key(&mut v, "Tab");
    key(&mut v, "ArrowRight");
    let old = t.take_load().unwrap();
    key(&mut v, "ArrowLeft");
    key(&mut v, "ArrowRight");
    let fresh = t.take_load().unwrap();
    let children = || Ok(vec![TreeItem::new(1, "Pin")]);
    assert!(!t.complete_load(old, children()).unwrap());
    assert!(!make().complete_load(fresh, children()).unwrap());
    assert!(t.complete_load(fresh, Err("Offline".into())).unwrap());
    assert!(matches!(t.row(0).unwrap().children, ChildState::Failed(_)));
    t.set_expanded(0, true);
    let ok = t.take_load().unwrap();
    assert!(
        t.complete_load(ok, Ok(vec![TreeItem::new(0, "dup")]))
            .is_err()
    );
    assert!(t.complete_load(ok, children()).unwrap());
    assert_eq!(t.key_at(1), Some(1));
    assert!(t.set_unloaded(1));
    t.set_expanded(1, true);
    let nested = t.take_load().unwrap();
    t.set_expanded(0, false);
    assert!(!t.complete_load(nested, children()).unwrap());
    t.set_expanded(0, true);
    t.set_expanded(1, true);
    let removed = t.take_load().unwrap();
    t.replace(vec![TreeItem::new(2, "Other")]).unwrap();
    assert!(!t.complete_load(removed, children()).unwrap());
    assert!(t.row(1).is_none());
    t.set_unloaded(2);
    t.set_expanded(2, true);
    let closed = t.take_load().unwrap();
    let before = t.search("missing");
    let now = t.search("Other");
    assert!(t.apply_filter(std::thread::spawn(|| now.run()).join().unwrap()));
    assert!(!t.apply_filter(before.run()));
    let stale = t.search("");
    drop(v);
    assert!(!t.complete_load(closed, children()).unwrap());
    assert!(!t.apply_filter(stale.run()));
}

#[test]
fn moves_are_atomic_and_drag_and_keyboard_issue_equivalent_requests() {
    let (t, mut v) = mount();
    assert!(!t.request_move(0, Some(1), 0));
    assert!(!t.request_move(2, Some(99), 1));
    assert!(
        t.replace(vec![TreeItem::new(2, "dup"), TreeItem::new(2, "dup")])
            .is_err()
    );
    assert_eq!(t.visible_count(), 102);
    let (from, to) = (center(&v, row(&v, 2)), center(&v, row(&v, 3)));
    for (phase, p) in [
        (PointerPhase::Down, from),
        (PointerPhase::Move, to),
        (PointerPhase::Up, to),
    ] {
        pointer(&mut v, Pointer::Mouse, phase, p);
    }
    let drag = t.take_move().unwrap();
    assert!(!t.apply_move(drag, |_| false));
    assert_eq!(t.row(2).unwrap().parent, Some(0));
    key_event(&mut v, "x", true, CTRL, None);
    key(&mut v, "ArrowDown");
    key_event(&mut v, "v", true, CTRL, None);
    assert_eq!(t.take_move(), Some(drag));
    assert!(t.apply_move(drag, |_| true));
    assert_eq!(t.row(2).unwrap().parent, Some(3));
    assert!(!t.apply_move(drag, |_| true));
    assert!(!t.request_move(3, Some(2), 0));
    key_event(
        &mut v,
        "ArrowUp",
        true,
        Modifiers {
            alt: true,
            ..Modifiers::default()
        },
        None,
    );
    let reorder = t.take_move().unwrap();
    assert!(t.apply_move(reorder, |_| true));
    assert_eq!(t.key_at(1), Some(3));
}
#[test]
fn disclosure_above_a_partial_row_preserves_scroll_anchor() {
    let t = Explorer::new(
        (0..100)
            .map(|i| TreeItem::new(i, "branch").with_children(vec![TreeItem::new(100 + i, "part")]))
            .collect(),
    )
    .unwrap();
    let mut v = view(explorer("Assembly", &t));
    v.layout.scroll_to(v.root, [0., 605.5]);
    v.refresh().unwrap();
    let old = row(&v, 25);
    let bounds = v.layout.bounds(old);
    t.set_expanded(3, true);
    v.refresh().unwrap();
    assert_eq!(v.layout.bounds(old), bounds);
    assert_eq!(v.layout.scroll_offset(v.root).unwrap()[1], 629.5);
    t.set_expanded(3, false);
    v.refresh().unwrap();
    assert_eq!(v.layout.bounds(old), bounds);
}
#[cfg(feature = "accessibility")]
#[test]
fn reveal_materializes_focus_with_logical_sibling_metadata() {
    use silvan::accesskit::Role;
    let (t, mut v) = mount();
    t.select(89, Modifiers::default());
    assert!(v.focus_explorer(v.root, 89).unwrap());
    let tree = v.accessibility_tree(1.5);
    assert!(
        tree.nodes
            .iter()
            .any(|(_, n)| n.role() == Role::Tree && n.is_multiselectable())
    );
    let (_, n) = tree.nodes.iter().find(|(id, _)| *id == tree.focus).unwrap();
    assert_eq!(n.role(), Role::TreeItem);
    assert_eq!(n.label(), Some("Part 89"));
    assert_eq!(n.is_selected(), Some(true));
    assert_eq!(n.level(), Some(1));
    assert_eq!(n.position_in_set(), Some(88));
    assert_eq!(n.size_of_set(), Some(100));
    assert_eq!(n.bounds().unwrap().height(), 36.);
    assert!(v.focus_explorer(v.root, 0).unwrap());
    assert!(v.focus_explorer(v.root, 89).unwrap());
    let new_focus = v.accessibility_tree(1.5).focus;
    assert_ne!(new_focus, tree.focus);
    use silvan::accesskit::{Action, ActionRequest, TreeId};
    let stale = ActionRequest {
        action: Action::Click,
        target_tree: TreeId::ROOT,
        target_node: tree.focus,
        data: None,
    };
    assert!(!v.accessibility_action(&stale).unwrap());
    assert_eq!(v.accessibility_tree(1.5).focus, new_focus);
}
