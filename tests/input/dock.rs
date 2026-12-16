use super::*;
use silvan::{Rect, dock::*, workspace};
use std::cell::Cell;
fn fixture() -> (Dock, InputView<'static>) {
    let d = Dock::new(
        (1..=3)
            .map(|i| Panel::new(PanelId(i), format!("Panel {i}"), [64., 50.]))
            .collect(),
        DockLayout::new(vec![
            DockNode::Split {
                axis: Axis::Horizontal,
                ratio: 0.5,
                first: 1,
                second: 2,
            },
            DockNode::tabs([PanelId(1), PanelId(2)]),
            DockNode::tabs([PanelId(3)]),
        ]),
    )
    .unwrap();
    let root = workspace(&d, |panel| html! {<input id={format!("field{}",panel.0)}/>});
    let v = view(html! {<main>child {root}</main>});
    (d, v)
}
fn node(v: &InputView<'_>, attribute: &str, value: &str) -> NodeId {
    v.document
        .subtree(v.root)
        .into_iter()
        .find(|&id| attr(v, id, attribute) == Some(value))
        .unwrap()
}
#[test]
fn divider_drag_release_cancel_keyboard_resize_and_clips() {
    let (dock, mut v) = fixture();
    let split = node(&v, "data-dock-divider", "0");
    assert_eq!(v.layout.bounds(split), Some(Rect::new(157., 0., 6., 240.)));
    let start = center(&v, split);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, start);
    assert_eq!(v.captured(), Some(split));
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, [215., 60.]);
    assert_eq!(v.layout.bounds(split).unwrap().x, 212.);
    key(&mut v, "Escape");
    assert_eq!(v.captured(), None);
    assert_eq!(center(&v, split), start);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, start);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, [70., 60.]);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, [90., 60.]);
    assert_eq!(v.layout.bounds(split).unwrap().x, 87.);
    key(&mut v, "ArrowRight");
    assert_eq!(v.layout.bounds(split).unwrap().x, 97.);
    assert_eq!(v.layout.hit_test([98., 48.]), Some(split));
    let field = id(&v, "field1");
    assert!(v.layout.visible_bounds(field).unwrap().width <= 97.);
    #[cfg(feature = "accessibility")]
    {
        use silvan::accesskit::{Action, ActionData, ActionRequest, Role, TreeId};
        let tree = v.accessibility_tree(1.);
        let (target, info) = tree
            .nodes
            .iter()
            .find(|(_, n)| n.role() == Role::Splitter)
            .unwrap();
        assert_eq!(info.numeric_value(), Some(97.));
        for (action, data, expected) in [
            (Action::Increment, None, 98.),
            (Action::Decrement, None, 97.),
            (Action::SetValue, Some(ActionData::NumericValue(124.)), 124.),
        ] {
            assert!(
                v.accessibility_action(&ActionRequest {
                    action,
                    data,
                    target_node: *target,
                    target_tree: TreeId::ROOT
                })
                .unwrap()
            );
            assert_eq!(v.layout.bounds(split).unwrap().x, expected);
        }
    }
    v.handle(InputEvent::Resize([512., 300.])).unwrap();
    assert_eq!(dock.bounds().width, 512.);
    assert_eq!(
        dock.divider(0).unwrap().bounds,
        v.layout.bounds(split).unwrap()
    );
}
#[test]
fn previews_and_keyboard_moves_keep_the_same_live_editor() {
    let (dock, mut v) = fixture();
    let a = node(&v, "data-dock-tab", "1");
    let b = node(&v, "data-dock-tab", "2");
    let c = node(&v, "data-dock-tab", "3");
    let field = id(&v, "field1");
    v.focus_node(field).unwrap();
    v.handle(InputEvent::Commit("draft".into())).unwrap();
    v.focus_node(a).unwrap();
    key(&mut v, "ArrowRight");
    assert_eq!(v.focused(), Some(b));
    assert!(v.layout.bounds(field).is_none());
    key_event(
        &mut v,
        "ArrowLeft",
        true,
        Modifiers {
            alt: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(dock.layout().slot(PanelId(2)).unwrap().index, 0);
    key_event(
        &mut v,
        "ArrowDown",
        true,
        Modifiers {
            alt: true,
            ..Default::default()
        },
        None,
    );
    assert_eq!(dock.owner(PanelId(2)), Some(DockOwner::Group(2)));
    assert_eq!(v.focused(), Some(b));
    let start = center(&v, a);
    let to = center(&v, c);
    for cancel in [true, false] {
        pointer(&mut v, Pointer::Mouse, PointerPhase::Down, start);
        pointer(&mut v, Pointer::Mouse, PointerPhase::Move, to);
        assert!(dock.preview().is_some());
        assert_eq!(dock.owner(PanelId(1)), Some(DockOwner::Group(1)));
        if cancel {
            key(&mut v, "Escape")
        } else {
            pointer(&mut v, Pointer::Mouse, PointerPhase::Up, to)
        }
        assert!(dock.preview().is_none());
    }
    assert_eq!(dock.owner(PanelId(1)), Some(DockOwner::Group(2)));
    assert_eq!(id(&v, "field1"), field);
    assert_eq!(v.editor(field).unwrap().value(), "draft");
    #[cfg(feature = "accessibility")]
    {
        use silvan::accesskit::Role;
        let tree = v.accessibility_tree(2.);
        assert!(tree.nodes.iter().any(|(id, n)| *id == tree.focus
            && n.role() == Role::Tab
            && n.is_selected() == Some(true)));
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.role() == Role::Splitter && n.label() == Some("Resize columns"))
        );
    }
}
#[test]
fn cancellation_once_and_history_directed_selection_and_ime_survive_transfer() {
    let (_, mut v) = fixture();
    let split = node(&v, "data-dock-divider", "0");
    let n = Rc::new(Cell::new(0));
    let calls = n.clone();
    v.document.listen(split, "pointercancel", false, move |_| {
        calls.set(calls.get() + 1)
    });
    let start = center(&v, split);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, start);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Move, [180., 72.]);
    v.prepare_transfer();
    v.prepare_transfer();
    v.refresh().unwrap();
    assert_eq!(n.get(), 1);
    assert_eq!(v.captured(), None);
    let field = id(&v, "field1");
    v.focus_node(field).unwrap();
    v.handle(InputEvent::Commit("draft".into())).unwrap();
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
    v.handle(InputEvent::Preedit("試".into(), None)).unwrap();
    let state = v.editor_transfer(field).unwrap();
    assert!(!v.editor(field).unwrap().composing());
    assert_eq!(state.selection(), (5, 4));
    let mut other =
        view(html! {<main><input id="target"/><input type="password" id="wrong"/></main>});
    let target = id(&other, "target");
    let wrong = id(&other, "wrong");
    assert!(other.restore_editor(wrong, &state).is_err());
    assert_eq!(v.focused(), Some(field));
    other.restore_editor(target, &state).unwrap();
    assert_eq!(other.focused(), Some(target));
    assert_eq!(other.editor(target).unwrap().selected_text(), "t");
    assert!(other.undo(target).unwrap());
    assert_eq!(other.editor(target).unwrap().value(), "");
}
