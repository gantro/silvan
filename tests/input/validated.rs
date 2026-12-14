use super::*;
use silvan::{Color, Property, ValidatedInput};

fn dimension() -> ValidatedInput {
    ValidatedInput::number(12.5, Some(0.25), Some(50.), 0.25).unwrap()
}

fn date() -> ValidatedInput {
    ValidatedInput::date("2024-02-28", Some("2024-02-01"), Some("2024-03-31")).unwrap()
}

fn select_all(v: &mut InputView<'_>) {
    key_event(
        v,
        "a",
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        None,
    );
}

fn enter(v: &mut InputView<'_>, text: &str) {
    select_all(v);
    v.handle(InputEvent::Commit(text.into())).unwrap();
}

#[test]
fn cad_dimension_rejects_bad_commits_and_steps_through_normal_history() {
    let width = dimension();
    let changes = Rc::new(RefCell::new(Vec::new()));
    let log = changes.clone();
    let input = html! {
        <input aria-label="Width in mm"
            on:change={move |e| log.borrow_mut().push(e.value().unwrap().to_owned())}/>
    }
    .with_validation(&width)
    .unwrap();
    let mut v = view(input);
    let id = v.root;
    v.focus_node(id).unwrap();
    assert_eq!(attr(&v, id, "type"), Some("number"));
    assert_eq!(attr(&v, id, "step"), Some("0.25"));
    for invalid in ["-", "1e", "NaN", "-inf", "1e999", "-0.25", "50.25", "12.35"] {
        enter(&mut v, invalid);
        assert_eq!(width.draft(), invalid);
        assert!(width.error().is_none());
        key(&mut v, "Enter");
        assert!(width.error().is_some());
        assert_eq!(v.editor(id).unwrap().value(), invalid);
        assert_eq!(width.number_value(), Some(12.5));
    }
    key(&mut v, "ArrowUp");
    assert_eq!(width.draft(), "12.35");
    assert!(changes.borrow().is_empty());
    enter(&mut v, "49.75");
    key(&mut v, "Enter");
    assert_eq!(width.number_value(), Some(49.75));
    key(&mut v, "ArrowUp");
    key(&mut v, "ArrowUp");
    assert_eq!(width.draft(), "50");
    key(&mut v, "ArrowDown");
    assert_eq!(width.value(), "49.75");
    assert!(v.undo(id).unwrap());
    assert_eq!(width.draft(), "50");
    assert_eq!(width.value(), "49.75");
    key(&mut v, "Enter");
    v.handle(InputEvent::WindowBlur).unwrap();
    assert_eq!(*changes.borrow(), ["49.75", "50", "49.75", "50"]);
}

#[test]
fn both_fields_preserve_drafts_on_failed_blur_and_support_escape_ime_and_undo() {
    for (field, partial, valid, later) in [
        (dimension(), "-", "14.25", "16"),
        (date(), "2024-02-", "2024-02-29", "2024-03-01"),
    ] {
        let original = field.value();
        let message = field.clone();
        let control = html! { <input id="field"/> }
            .with_validation(&field)
            .unwrap();
        let mut v = view(html! {
            <main>
                child { control }
                <p id="message">{move || message.error().unwrap_or_default()}</p>
                <button id="other">"Next"</button>
            </main>
        });
        let input = id(&v, "field");
        let message = id(&v, "message");
        v.focus_node(input).unwrap();
        enter(&mut v, partial);
        assert_eq!(field.draft(), partial);
        assert_eq!(field.value(), original);
        assert!(field.error().is_none());
        key(&mut v, "Tab");
        assert_eq!(v.focused(), Some(id(&v, "other")));
        assert_eq!(field.value(), original);
        assert_eq!(v.editor(input).unwrap().value(), partial);
        assert_eq!(attr(&v, input, "aria-invalid"), Some("true"));
        assert_eq!(
            v.layout
                .style(input)
                .unwrap()
                .get(&Property::BorderTopColor)
                .unwrap()
                .color(),
            Some(Color([189, 40, 58, 255]))
        );
        let text = v.document.node(message).unwrap().children()[0];
        assert_eq!(
            v.document.node(text).unwrap().text(),
            Some(field.error().unwrap().as_str())
        );
        assert!(v.layout.bounds(message).unwrap().height > 0.);
        v.focus_node(input).unwrap();
        key(&mut v, "Escape");
        assert_eq!(field.draft(), original);
        assert_eq!(v.focused(), Some(input));
        assert!(field.error().is_none());
        assert_eq!(attr(&v, input, "aria-invalid"), None);

        select_all(&mut v);
        v.handle(InputEvent::Preedit(valid.into(), Some((0, 1))))
            .unwrap();
        assert!(v.ime_area().is_some());
        key(&mut v, "Enter");
        key(&mut v, "ArrowUp");
        assert!(v.editor(input).unwrap().composing());
        assert_eq!(field.value(), original);
        assert_eq!(field.draft(), original);
        key(&mut v, "Escape");
        assert!(!v.editor(input).unwrap().composing());
        select_all(&mut v);
        v.handle(InputEvent::Preedit(valid.into(), None)).unwrap();
        v.handle(InputEvent::Commit(valid.into())).unwrap();
        assert_eq!(field.draft(), valid);
        assert_eq!(field.value(), original);
        assert!(v.undo(input).unwrap());
        assert_eq!(field.draft(), original);
        assert!(v.redo(input).unwrap());
        key(&mut v, "Enter");
        assert_eq!(field.value(), valid);
        enter(&mut v, later);
        key(&mut v, "Tab");
        assert_eq!(field.value(), later);
        assert!(field.error().is_none());
    }
}

#[test]
fn checked_calendar_and_ordinary_fallbacks_coexist() {
    let field = date();
    let control = html! { <input id="delivery"/> }
        .with_validation(&field)
        .unwrap();
    let mut v = view(html! {
        <main>
            child { control }
            <input type="date" id="raw-date" min="2024-02-01"/>
            <input type="number" id="raw-number" min="1" step="2"/>
        </main>
    });
    let delivery = id(&v, "delivery");
    v.focus_node(delivery).unwrap();
    for invalid in ["2024-01-31", "2024-04-01", "2024-02-30", "2023-02-29"] {
        enter(&mut v, invalid);
        key(&mut v, "Enter");
        assert!(field.error().is_some());
        assert_eq!(field.value(), "2024-02-28");
        assert_eq!(field.draft(), invalid);
    }
    for (name, bad) in [("raw-date", "2024-02-31"), ("raw-number", "abc")] {
        let raw = id(&v, name);
        v.focus_node(raw).unwrap();
        enter(&mut v, bad);
        for k in ["Enter", "ArrowUp", "Escape", "Tab"] {
            key(&mut v, k);
        }
        assert_eq!(v.editor(raw).unwrap().value(), bad);
        assert_eq!(attr(&v, raw, "aria-invalid"), None);
    }
    field.set_value("2024-03-31").unwrap();
    v.refresh().unwrap();
    assert_eq!(v.editor(delivery).unwrap().value(), "2024-03-31");
    assert!(field.error().is_none());
}

#[test]
fn a_remounted_field_keeps_its_draft_and_can_restore_a_longer_saved_value() {
    let day = date();
    let show = signal(true);
    let visible = show.clone();
    let controller = day.clone();
    let mut v = view(html! {
        <main>
            if visible.get() {
                html! { <input id="day" maxlength="4"/> }.with_validation(&controller).unwrap()
            }
        </main>
    });
    let first = id(&v, "day");
    v.focus_node(first).unwrap();
    enter(&mut v, "2025");
    key(&mut v, "Enter");
    assert!(day.error().is_some());
    show.set(false);
    v.refresh().unwrap();
    assert!(v.editor(first).is_none());
    show.set(true);
    v.refresh().unwrap();
    let second = id(&v, "day");
    assert_ne!(first, second);
    assert_eq!(v.editor(second).unwrap().value(), "2025");
    assert_eq!(attr(&v, second, "aria-invalid"), Some("true"));
    assert!(!v.editor(second).unwrap().can_undo());
    v.focus_node(second).unwrap();
    key(&mut v, "Escape");
    assert_eq!(day.draft(), "2024-02-28");
    assert!(day.error().is_none());
}

#[test]
fn conflicting_bindings_and_canceled_edits_cannot_overwrite_validated_values() {
    let field = dimension();
    assert!(html! { <textarea/> }.with_validation(&field).is_err());
    assert!(
        html! { <input type="password"/> }
            .with_validation(&field)
            .is_err()
    );
    assert!(
        html! { <input value={12}/> }
            .with_validation(&field)
            .is_err()
    );
    let mut v = view(
        html! { <input on:beforeinput={move |e| e.prevent_default()}/> }
            .with_validation(&field)
            .unwrap(),
    );
    v.focus_node(v.root).unwrap();
    enter(&mut v, "21");
    key(&mut v, "ArrowUp");
    assert_eq!(field.draft(), "12.5");
    assert_eq!(field.value(), "12.5");
}

#[cfg(feature = "accessibility")]
mod access {
    use super::*;
    use silvan::accesskit::{
        Action, ActionData, ActionRequest, Invalid, Node, NodeId as Aid, Role, TreeId,
    };

    fn named(v: &InputView<'_>, label: &str) -> (Aid, Node) {
        v.accessibility_tree(1.5)
            .nodes
            .into_iter()
            .find(|(_, node)| node.label() == Some(label))
            .unwrap()
    }

    fn act(
        v: &mut InputView<'_>,
        target_node: Aid,
        action: Action,
        data: Option<ActionData>,
    ) -> bool {
        v.accessibility_action(&ActionRequest {
            target_tree: TreeId::ROOT,
            target_node,
            action,
            data,
        })
        .unwrap()
    }

    #[test]
    fn accessible_values_actions_errors_and_fallbacks_are_field_specific() {
        let width = dimension();
        let day = date();
        let number = html! { <input aria-label="Width"/> }
            .with_validation(&width)
            .unwrap();
        let date = html! { <input aria-label="Date"/> }
            .with_validation(&day)
            .unwrap();
        let mut v = view(html! {
            <main>
                child { number }
                child { date }
                <input type="number" aria-label="Plain number"/>
                <input type="date" aria-label="Plain date"/>
            </main>
        });
        let (spin, n) = named(&v, "Width");
        let (calendar, d) = named(&v, "Date");
        assert_eq!(n.role(), Role::SpinButton);
        assert_eq!(n.value(), Some("12.5"));
        assert_eq!(n.numeric_value(), Some(12.5));
        assert_eq!(n.min_numeric_value(), Some(0.25));
        assert_eq!(n.max_numeric_value(), Some(50.));
        assert_eq!(n.numeric_value_step(), Some(0.25));
        assert_eq!(d.role(), Role::DateInput);
        assert_eq!(d.value(), Some("2024-02-28"));
        for action in [
            Action::Focus,
            Action::SetValue,
            Action::SetTextSelection,
            Action::ReplaceSelectedText,
        ] {
            assert!(n.supports_action(action) && d.supports_action(action));
        }
        for action in [Action::Increment, Action::Decrement] {
            assert!(n.supports_action(action));
            assert!(!d.supports_action(action));
            assert!(!act(&mut v, calendar, action, None));
        }
        for name in ["Plain number", "Plain date"] {
            let (_, node) = named(&v, name);
            assert_eq!(node.role(), Role::TextInput);
            assert!(!node.supports_action(Action::Increment));
        }
        assert!(act(&mut v, spin, Action::Increment, None));
        assert_eq!(width.number_value(), Some(12.75));
        assert!(act(&mut v, spin, Action::Decrement, None));
        assert_eq!(width.number_value(), Some(12.5));
        assert!(act(
            &mut v,
            spin,
            Action::SetValue,
            Some(ActionData::NumericValue(13.5))
        ));
        assert_eq!(width.number_value(), Some(13.5));
        assert!(!act(
            &mut v,
            spin,
            Action::SetValue,
            Some(ActionData::NumericValue(f64::NAN))
        ));
        for (aid, label, field, bad, good) in [
            (spin, "Width", width, "13.6", "14.25"),
            (calendar, "Date", day, "2024-02-30", "2024-02-29"),
        ] {
            let saved = field.value();
            assert!(act(&mut v, aid, Action::Focus, None));
            assert!(act(
                &mut v,
                aid,
                Action::SetValue,
                Some(ActionData::Value(bad.into()))
            ));
            let (_, invalid) = named(&v, label);
            assert_eq!(invalid.value(), Some(bad));
            assert_eq!(invalid.invalid(), Some(Invalid::True));
            assert_eq!(invalid.description(), field.error().as_deref());
            assert_eq!(field.value(), saved);
            assert_eq!(invalid.numeric_value(), field.number_value());
            select_all(&mut v);
            assert!(act(
                &mut v,
                aid,
                Action::ReplaceSelectedText,
                Some(ActionData::Value(good.into()))
            ));
            assert_eq!(field.value(), saved);
            assert_eq!(field.draft(), good);
            assert!(act(
                &mut v,
                aid,
                Action::SetValue,
                Some(ActionData::Value(good.into()))
            ));
            assert_eq!(field.value(), good);
            let (_, valid) = named(&v, label);
            assert_eq!(valid.value(), Some(good));
            assert_eq!(valid.invalid(), None);
        }
    }

    #[test]
    fn readonly_and_disabled_validated_fields_reject_mutating_actions() {
        for field in [dimension(), date()] {
            let saved = field.value();
            for disabled in [true, false] {
                let input =
                    html! { <input aria-label="Field" readonly={!disabled} disabled={disabled}/> }
                        .with_validation(&field)
                        .unwrap();
                let mut v = view(input);
                let (aid, n) = named(&v, "Field");
                assert_eq!(n.supports_action(Action::Focus), !disabled);
                assert_eq!(v.focus_node(v.root).unwrap(), !disabled);
                for action in [
                    Action::SetValue,
                    Action::ReplaceSelectedText,
                    Action::Increment,
                    Action::Decrement,
                ] {
                    assert!(!n.supports_action(action));
                    assert!(!act(
                        &mut v,
                        aid,
                        action,
                        Some(ActionData::Value("14".into()))
                    ));
                }
                key(&mut v, "ArrowUp");
                assert_eq!(field.draft(), saved);
            }
        }
    }
}
