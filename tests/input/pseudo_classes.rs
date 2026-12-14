use super::*;
use silvan::{Color, MouseButton, PointerPhase::*, Property::*};

// Distinct, non-inherited properties let us observe simultaneous states.
fn styled(body: View) -> InputView<'static> {
    styled_view(
        body,
        css!(
            "
        main { width: 320px; height: 240px }
        button, label, input, span { display: block; width: 100px; height: 36px; padding: 0 }
        :hover { background-color: red }
        :active { border-top-color: red }
        :focus { border-left-color: red }
        :focus-within { border-right-color: red }
        :focus-visible { border-bottom-color: red }
    "
        ),
    )
}

fn matches(v: &InputView<'_>, node: NodeId, property: silvan::Property) -> bool {
    v.layout
        .style(node)
        .unwrap()
        .get(&property)
        .and_then(silvan::Value::color)
        == Some(Color([255, 0, 0, 255]))
}

#[test]
fn primary_activation_follows_the_pressed_element_and_ends_on_release_or_cancel() {
    let mut v = styled(html! {<main>
        <button id="button"><span id="child">"Press"</span></button>
        <button id="other">"Other"</button>
    </main>});
    let [button, child, other] = ["button", "child", "other"].map(|n| id(&v, n));
    let p = center(&v, child);
    let q = center(&v, other);
    pointer(&mut v, Pointer::Mouse, Down, p);
    assert_eq!(v.captured(), Some(button));
    for node in [v.root, button, child] {
        assert!(matches(&v, node, BackgroundColor));
        assert!(matches(&v, node, BorderTopColor));
    }
    assert!(matches(&v, button, BorderLeftColor));
    assert!(!matches(&v, v.root, BorderLeftColor));
    assert!(matches(&v, v.root, BorderRightColor));
    assert!(!matches(&v, button, BorderBottomColor));
    pointer(&mut v, Pointer::Mouse, Move, q);
    assert!(!matches(&v, other, BorderTopColor));
    pointer(&mut v, Pointer::Mouse, Up, q);
    assert!(matches(&v, other, BackgroundColor));
    assert!(!matches(&v, button, BackgroundColor));
    assert!(matches(&v, button, BorderLeftColor));
    for node in [v.root, button, child, other] {
        assert!(!matches(&v, node, BorderTopColor));
    }
    pointer(&mut v, Pointer::Mouse, Down, p);
    pointer(&mut v, Pointer::Mouse, Cancel, p);
    assert!(!matches(&v, button, BorderTopColor));
    v.handle(InputEvent::Leave).unwrap();
    assert!(!matches(&v, v.root, BackgroundColor));
}

#[test]
fn space_and_pointer_have_independent_release_and_focus_lifetimes() {
    let mut v =
        styled(html! {<main><button id="button" on:auxdown={|_| {}}>"Press"</button></main>});
    let button = id(&v, "button");
    let p = center(&v, button);
    for pressed in [true, false] {
        v.handle_mouse_button(MouseButton::Secondary, pressed, p, Modifiers::default())
            .unwrap();
        assert!(!matches(&v, button, BorderTopColor));
    }
    key(&mut v, "Tab");
    assert!(matches(&v, button, BorderBottomColor));
    key(&mut v, " ");
    assert!(matches(&v, button, BorderTopColor));
    pointer(&mut v, Pointer::Mouse, Down, p);
    pointer(&mut v, Pointer::Mouse, Up, p);
    assert!(matches(&v, button, BorderTopColor));
    key_event(&mut v, " ", false, Modifiers::default(), None);
    assert!(!matches(&v, button, BorderTopColor));
    pointer(&mut v, Pointer::Mouse, Down, p);
    v.handle(InputEvent::WindowBlur).unwrap();
    v.handle(InputEvent::WindowFocus).unwrap();
    assert!(!matches(&v, button, BorderTopColor));
    assert!(!matches(&v, button, BorderBottomColor));
}

#[test]
fn touch_cannot_leave_hover_and_disabled_controls_can_still_be_hovered() {
    let mut v = styled(html! {<main>
        <button id="button">"Press"</button>
        <button id="off" disabled="">"Disabled"</button>
        <input id="date" type="date"/>
    </main>});
    let [button, off, date] = ["button", "off", "date"].map(|n| id(&v, n));
    let p = center(&v, button);
    for phase in [Down, Move, Up] {
        pointer(&mut v, Pointer::Touch(1), phase, p);
        assert_eq!(matches(&v, button, BorderTopColor), phase != Up);
        assert!(!matches(&v, button, BackgroundColor));
    }
    let p = center(&v, off);
    pointer(&mut v, Pointer::Mouse, Move, p);
    assert!(matches(&v, off, BackgroundColor));
    pointer(&mut v, Pointer::Mouse, Down, p);
    assert!(!matches(&v, off, BorderTopColor));
    pointer(&mut v, Pointer::Mouse, Up, p);
    let p = center(&v, date);
    pointer(&mut v, Pointer::Mouse, Down, p);
    pointer(&mut v, Pointer::Mouse, Up, p);
    assert!(matches(&v, date, BorderBottomColor));
    v.focus_node(button).unwrap();
    assert!(matches(&v, button, BorderBottomColor));
}

#[test]
fn shortcuts_do_not_change_pointer_focus_into_keyboard_focus() {
    let mut v = styled(html! {<main><button id="button">"Press"</button></main>});
    let button = id(&v, "button");
    let p = center(&v, button);
    pointer(&mut v, Pointer::Mouse, Down, p);
    pointer(&mut v, Pointer::Mouse, Up, p);
    for name in ["Control", "Alt", "Meta", "Super"] {
        key(&mut v, name);
        assert!(!matches(&v, button, BorderBottomColor));
    }
    key_event(
        &mut v,
        "s",
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        None,
    );
    assert!(!matches(&v, button, BorderBottomColor));
    key(&mut v, "ArrowDown");
    assert!(matches(&v, button, BorderBottomColor));
}

#[test]
fn scroll_and_reflow_update_hover_under_a_stationary_mouse() {
    let shown = signal(true);
    let read = shown.clone();
    let mut v = styled(html! {<main>
        <div style="height:36px;overflow:auto">
            <button id="first">"First"</button>
            if read.get() { html! {<button id="second">"Second"</button>} }
            <button id="third">"Third"</button>
        </div>
    </main>});
    let [first, second, third] = ["first", "second", "third"].map(|name| id(&v, name));
    let position = center(&v, first);
    pointer(&mut v, Pointer::Mouse, Move, position);
    assert!(matches(&v, first, BackgroundColor));
    v.handle(InputEvent::Scroll {
        position,
        delta: [0., 36.],
    })
    .unwrap();
    assert!(!matches(&v, first, BackgroundColor));
    assert!(matches(&v, second, BackgroundColor));
    shown.set(false);
    v.refresh().unwrap();
    assert!(matches(&v, third, BackgroundColor));
    v.handle(InputEvent::Leave).unwrap();
    shown.set(true);
    v.refresh().unwrap();
    assert!(!matches(&v, v.root, BackgroundColor));
}

#[test]
fn user_action_ancestry_stops_at_the_top_layer() {
    let mut v = styled(html! {<main>
        <button id="open">"Open"</button>
        <dialog id="dialog"><button id="inner">"Close"</button></dialog>
    </main>});
    let [open, dialog, inner] = ["open", "dialog", "inner"].map(|name| id(&v, name));
    let p = center(&v, open);
    pointer(&mut v, Pointer::Mouse, Down, p);
    pointer(&mut v, Pointer::Mouse, Up, p);
    v.show_modal(dialog).unwrap();
    assert!(matches(&v, inner, BorderBottomColor));
    let p = center(&v, inner);
    pointer(&mut v, Pointer::Mouse, Down, p);
    for property in [BackgroundColor, BorderTopColor, BorderRightColor] {
        assert!(matches(&v, dialog, property.clone()));
        assert!(!matches(&v, v.root, property));
    }
}

#[test]
fn a_label_designates_its_control_without_designating_the_controls_ancestors() {
    let mut v = styled(html! {<main>
        <label for="box"><span id="text">"Check"</span></label>
        <section id="container"><input id="box" type="checkbox"/></section>
        <label><span id="inside">"Wrap"</span><input id="wrapped" type="checkbox"/></label>
    </main>});
    let container = id(&v, "container");
    for (text, control) in [("text", "box"), ("inside", "wrapped")] {
        let control = id(&v, control);
        let p = center(&v, id(&v, text));
        pointer(&mut v, Pointer::Mouse, Move, p);
        assert!(matches(&v, control, BackgroundColor));
        assert!(!matches(&v, container, BackgroundColor));
        pointer(&mut v, Pointer::Mouse, Down, p);
        assert!(matches(&v, control, BorderTopColor));
        assert!(matches(&v, id(&v, text), BorderTopColor));
        assert!(!matches(&v, container, BorderTopColor));
        pointer(&mut v, Pointer::Mouse, Up, p);
        assert!(v.document.is_checked(control));
        assert!(!matches(&v, control, BorderTopColor));
        v.handle(InputEvent::Leave).unwrap();
        assert!(!matches(&v, control, BackgroundColor));
    }
}
