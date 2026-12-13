use super::*;
use silvan::{Color, PaintCommand, Property};

fn controls(body: View) -> InputView<'static> {
    styled_view(
        body,
        css!(
            "input, select, button {display:block}
        [CHECKED], [Selected] {background-color:blue}
        :checked {color:red; accent-color:red}
        input:disabled, button:disabled {color:green}
        [readonly] {color:purple}"
        ),
    )
}

fn click(v: &mut InputView<'_>, id: NodeId) {
    let point = center(v, id);
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        pointer(v, Pointer::Mouse, phase, point);
    }
}

fn space(v: &mut InputView<'_>) {
    key(v, " ");
    key_event(v, " ", false, Modifiers::default(), None);
}

fn state(v: &InputView<'_>, id: NodeId, live: bool, declared: bool) {
    let option = v.document.node(id).unwrap().tag() == Some("option");
    assert_eq!(
        if option {
            v.document.is_selected(id)
        } else {
            v.document.is_checked(id)
        },
        live
    );
    assert_eq!(
        attr(v, id, if option { "selected" } else { "checked" }).is_some(),
        declared
    );
    let style = v.layout.style(id).unwrap();
    assert_eq!(
        style.color() == Color([255, 0, 0, 255]),
        live && attr(v, id, "disabled").is_none()
    );
    assert_eq!(
        style
            .get(&Property::BackgroundColor)
            .and_then(|v| v.color())
            == Some(Color([0, 0, 255, 255])),
        declared
    );
}

type Notification = (&'static str, NodeId, String);

#[derive(Default, Clone)]
struct Events(Rc<RefCell<Vec<Notification>>>);

impl Events {
    fn listen(v: &mut InputView<'_>) -> Self {
        let events = Self::default();
        for kind in ["input", "change"] {
            let log = events.clone();
            v.document.listen(v.root, kind, false, move |e| {
                log.0
                    .borrow_mut()
                    .push((e.kind, e.target, e.value().unwrap().to_owned()));
            });
        }
        events
    }

    fn expect(&self, id: NodeId, value: &str) {
        assert_eq!(
            self.0.take(),
            [("input", id, value.into()), ("change", id, value.into())]
        );
    }

    fn silent(&self) {
        assert!(self.0.borrow().is_empty(), "{:?}", self.0.borrow());
    }
}

#[test]
fn boolean_presence_and_strings_match_in_both_template_forms() {
    for file in [false, true] {
        let flag = signal(false);
        let [locked, marked, frozen, chosen, aria, data, label] =
            std::array::from_fn(|_| flag.clone());
        let text = String::from("false");
        let body = if file {
            silvan::html_file!(
                "control_bindings.html",
                locked = move || locked.get(),
                marked = marked.get(),
                frozen = frozen.get(),
                chosen = move || chosen.get(),
                aria = aria.get(),
                flag = data.get(),
                text = text.as_str(),
                label = label.get()
            )
        } else {
            html! {<main>
                <input id="check" Type="CHECKBOX" Disabled={locked.get()} Checked={move || marked.get()}/>
                <input id="edit" READONLY={move || frozen.get()}/>
                <select id="list"><option id="a">"A"</option><option id="b" Selected={chosen.get()}>"B"</option></select>
                <div id="data" aria-disabled={move || aria.get()} data-flag={data.get()} checked={move || text.clone()}>{label.get()}</div>
                <button id="literal" disabled="false">"Locked"</button>
            </main>}
        };
        let mut v = controls(body);
        let [check, edit, list, a, b, data, literal] =
            ["check", "edit", "list", "a", "b", "data", "literal"].map(|s| id(&v, s));
        let events = Events::listen(&mut v);
        for on in [false, true, false] {
            flag.set(on);
            v.refresh().unwrap();
            for (node, name) in [
                (check, "disabled"),
                (check, "checked"),
                (edit, "readonly"),
                (b, "selected"),
            ] {
                assert_eq!(attr(&v, node, name), on.then_some(""));
            }
            state(&v, check, on, on);
            state(&v, a, !on, false);
            state(&v, b, on, on);
            assert_eq!(
                v.document.selected_option(list),
                Some(if on { b } else { a })
            );
            assert_eq!(v.focus_node(check).unwrap(), !on);
            assert!(v.focus_node(edit).unwrap());
            assert_eq!(v.accepts_ime(), !on);
            assert!(!v.focus_node(literal).unwrap());
            assert_eq!(attr(&v, literal, "disabled"), Some("false"));
            let s = if on { "true" } else { "false" };
            assert_eq!(attr(&v, data, "aria-disabled"), Some(s));
            assert_eq!(attr(&v, data, "data-flag"), Some(s));
            assert_eq!(attr(&v, data, "checked"), Some("false"));
            state(&v, data, false, true);
            let child = v.document.node(data).unwrap().children()[0];
            assert_eq!(v.document.node(child).unwrap().text(), Some(s));
            events.silent();
        }
    }
}

#[test]
fn input_type_casing_preserves_widget_style_and_user_changes() {
    let kind = signal("CHECKBOX");
    let read = kind.clone();
    let mut v = controls(html! {<main>
        <input id="check" type={read.get()} checked={true}/>
        <input id="hidden" type="HIDDEN"/>
        <input id="slider" type="RANGE"/>
        <input id="button" type="Button" value="Next"/>
    </main>});
    let [check, hidden, slider, button] =
        ["check", "hidden", "slider", "button"].map(|s| id(&v, s));
    let events = Events::listen(&mut v);
    for field in [check, hidden, slider, button] {
        assert!(v.editor(field).is_none());
    }
    assert!(!v.focus_node(hidden).unwrap());
    assert_eq!(v.layout.bounds(check).unwrap().width, 23.);
    assert_eq!(v.layout.bounds(slider).unwrap().width, 180.);
    state(&v, check, true, true);
    click(&mut v, check);
    assert_eq!(v.focused(), Some(check));
    events.expect(check, "false");
    kind.set("checkbox");
    v.refresh().unwrap();
    state(&v, check, false, true);
    events.silent();
    space(&mut v);
    state(&v, check, true, true);
    events.expect(check, "true");
}

#[test]
fn misspelled_type_binding_reports_an_error_and_can_recover() {
    let kind = signal("CHECKBOX");
    let read = kind.clone();
    let mut v = controls(html! {<input Type={read.get()} checked={true}/>});
    kind.set("check-box");
    assert!(v.refresh().unwrap_err().contains("unknown input type"));
    kind.set("Radio");
    v.refresh().unwrap();
    state(&v, v.root, true, true);
    assert!(v.editor(v.root).is_none());
}

#[test]
fn live_check_mark_survives_refresh_and_changes_only_on_a_new_default() {
    let marked = signal(false);
    let read = marked.clone();
    let mut v = controls(html! {<input type="checkbox" checked={read.get()} disabled={false}/>});
    let check = v.root;
    let events = Events::listen(&mut v);
    let painted = |v: &InputView<'_>| {
        v.scene(Color([0;4])).commands.iter()
        .any(|p| matches!(p, PaintCommand::DrawGlyphRun { color, .. } if *color == Color([255,0,0,255])))
    };
    assert!(!painted(&v));
    click(&mut v, check);
    assert_eq!(v.focused(), Some(check));
    events.expect(check, "true");
    marked.set(false);
    v.refresh().unwrap();
    state(&v, check, true, false);
    assert!(painted(&v));
    space(&mut v);
    events.expect(check, "false");
    state(&v, check, false, false);
    marked.set(true);
    v.refresh().unwrap();
    state(&v, check, true, true);
    events.silent();
    space(&mut v);
    events.expect(check, "false");
    state(&v, check, false, true);
    assert!(!painted(&v));
    marked.set(false);
    v.refresh().unwrap();
    state(&v, check, false, false);
    events.silent();
}

#[test]
fn fieldset_exempts_only_its_first_legend_and_releases_a_disabled_press() {
    let lock = signal(false);
    let read = lock.clone();
    let mut v = controls(html! {<fieldset disabled={move || read.get()}>
        if true {html!{<legend><input id="first" type="checkbox"/></legend>}}
        <legend><input id="second" type="checkbox"/></legend>
        <input id="body" type="checkbox"/>
    </fieldset>});
    let [first, second, body] = ["first", "second", "body"].map(|s| id(&v, s));
    let events = Events::listen(&mut v);
    let p = center(&v, body);
    pointer(&mut v, Pointer::Mouse, PointerPhase::Down, p);
    assert_eq!(v.captured(), Some(body));
    lock.set(true);
    v.refresh().unwrap();
    assert_eq!((v.focused(), v.captured()), (None, None));
    pointer(&mut v, Pointer::Mouse, PointerPhase::Up, p);
    for disabled in [second, body] {
        assert_eq!(
            v.layout.style(disabled).unwrap().color(),
            Color([0, 128, 0, 255])
        );
        assert!(!v.focus_node(disabled).unwrap());
        click(&mut v, disabled);
        assert_eq!(v.focused(), None);
        state(&v, disabled, false, false);
    }
    events.silent();
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(first));
    space(&mut v);
    state(&v, first, true, false);
    events.expect(first, "true");
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(first));
    lock.set(false);
    v.refresh().unwrap();
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(second));
    click(&mut v, body);
    state(&v, body, true, false);
    events.expect(body, "true");
}

#[test]
fn binding_readonly_during_preedit_cancels_composition_but_keeps_focus() {
    let lock = signal(false);
    let read = lock.clone();
    let mut v = controls(html! {<textarea readonly={read.get()} value="A"/>});
    let edit = v.root;
    v.focus_node(edit).unwrap();
    let events = Events::listen(&mut v);
    v.handle(InputEvent::Preedit("x".into(), None)).unwrap();
    assert!(v.editor(edit).unwrap().composing());
    lock.set(true);
    v.refresh().unwrap();
    assert!(!v.editor(edit).unwrap().composing());
    assert!(!v.accepts_ime());
    assert_eq!(v.focused(), Some(edit));
    v.handle(InputEvent::Commit("x".into())).unwrap();
    key(&mut v, "Backspace");
    assert_eq!(attr(&v, edit, "value"), Some("A"));
    events.silent();
    lock.set(false);
    v.refresh().unwrap();
    assert!(v.accepts_ime());
    v.handle(InputEvent::Commit("B".into())).unwrap();
    assert_eq!(attr(&v, edit, "value"), Some("AB"));
}

#[test]
fn radios_share_one_tab_stop_and_one_notification_within_their_form() {
    let selected = signal(false);
    let read = selected.clone();
    let mut v = controls(html! {<main>
        <form>
            <input id="a" type="RaDiO" name="mode" checked="false"/>
            <input id="skip" type="radio" name="mode" disabled=""/>
            <input id="b" TYPE="RADIO" name="mode" checked={read.get()}/>
        </form>
        <form><input id="other" type="radio" name="mode" checked={true}/></form>
        <input id="alone" type="radio" checked=""/>
    </main>});
    let [a, b, other, alone] = ["a", "b", "other", "alone"].map(|s| id(&v, s));
    let events = Events::listen(&mut v);
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(a));
    key(&mut v, "ArrowRight");
    assert_eq!(v.focused(), Some(b));
    state(&v, a, false, true);
    state(&v, b, true, false);
    events.expect(b, "true");
    click(&mut v, b);
    space(&mut v);
    events.silent();
    for target in [other, alone, b] {
        key(&mut v, "Tab");
        assert_eq!(v.focused(), Some(target));
    }
    click(&mut v, a);
    events.expect(a, "true");
    state(&v, a, true, true);
    state(&v, b, false, false);
    selected.set(true);
    v.refresh().unwrap();
    state(&v, a, false, true);
    state(&v, b, true, true);
    selected.set(false);
    v.refresh().unwrap();
    state(&v, b, false, false);
    state(&v, a, false, true);
    state(&v, other, true, true);
    state(&v, alone, true, true);
    events.silent();
}

#[test]
fn newly_mounted_radios_join_their_form_after_fragment_attachment() {
    let show = signal(true);
    let visible = show.clone();
    let mut v = controls(html! {<form>
        <input type="radio" name="g" id="base" checked=""/>
        if visible.get() {html!{<input type="radio" name="g" id="later" checked={true}/>}}
    </form>});
    let base = id(&v, "base");
    let later = id(&v, "later");
    state(&v, base, false, true);
    state(&v, later, true, true);
    let events = Events::listen(&mut v);
    click(&mut v, base);
    events.expect(base, "true");
    show.set(false);
    v.refresh().unwrap();
    assert!(!v.document.is_checked(later));
    state(&v, base, true, true);
    show.set(true);
    v.refresh().unwrap();
    let new = id(&v, "later");
    assert_ne!(later, new);
    state(&v, base, false, true);
    state(&v, new, true, true);
    events.silent();
}

#[test]
fn mirroring_input_into_a_signal_emits_no_extra_notification() {
    let checked = signal(false);
    let (read, write) = (checked.clone(), checked.clone());
    let mut v = controls(html! {<input type="checkbox" checked={read.get()}
    on:input={move |event| write.set(event.value() == Some("true"))}/>});
    let check = v.root;
    let events = Events::listen(&mut v);
    click(&mut v, check);
    assert!(checked.get());
    state(&v, check, true, true);
    events.expect(check, "true");
    space(&mut v);
    assert!(!checked.get());
    state(&v, check, false, false);
    events.expect(check, "false");
}

#[test]
fn single_select_uses_option_identity_and_leaves_declarations_alone() {
    let selected = signal(false);
    let read = selected.clone();
    let mut v = controls(html! {<main>
        <select id="list">
            <option id="a" selected="false" value="shared">"First"</option>
            <optgroup disabled=""><option>"Skip"</option></optgroup>
            <option id="b" value="shared">"Second"</option>
            <option id="c" selected={read.get()}>"Third"</option>
        </select>
    </main>});
    let [list, a, b, c] = ["list", "a", "b", "c"].map(|s| id(&v, s));
    let events = Events::listen(&mut v);
    click(&mut v, list);
    let r = v.layout.bounds(list).unwrap();
    let point = [r.x + 8., r.y + r.height + 2.5 * 16. * 1.8];
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        pointer(&mut v, Pointer::Mouse, phase, point);
    }
    assert_eq!(v.focused(), Some(list));
    assert_eq!(v.document.selected_option(list), Some(b));
    events.expect(list, "shared");
    state(&v, a, false, true);
    state(&v, b, true, false);
    space(&mut v);
    key(&mut v, "Enter");
    events.silent();
    key(&mut v, "ArrowUp");
    state(&v, a, true, true);
    state(&v, b, false, false);
    events.expect(list, "shared");
    // Confirming the popup after a binding update must not restore the old choice.
    key(&mut v, "Enter");
    selected.set(true);
    v.refresh().unwrap();
    key(&mut v, "Enter");
    state(&v, a, false, true);
    state(&v, c, true, true);
    assert_eq!(v.document.selected_value(list).as_deref(), Some("Third"));
    selected.set(false);
    v.refresh().unwrap();
    state(&v, a, true, true);
    state(&v, c, false, false);
    events.silent();
}

#[test]
fn bound_select_value_reconciles_keyed_options_by_identity() {
    let value = signal("one");
    let read = value.clone();
    let items = signal(vec!["one", "two", "three"]);
    let keys = items.clone();
    let mut v = controls(html! {<select value={read.get()}>
        for label in keys.get() { html!{<option id={label}>{label}</option>} }
    </select>});
    let list = v.root;
    let [one, two, three] = ["one", "two", "three"].map(|s| id(&v, s));
    let events = Events::listen(&mut v);
    key(&mut v, "Tab");
    key(&mut v, "ArrowDown");
    events.expect(list, "two");
    assert_eq!(attr(&v, list, "value"), Some("one"));
    items.set(vec!["three", "two", "one"]);
    value.set("one");
    v.refresh().unwrap();
    state(&v, two, true, false);
    value.set("three");
    v.refresh().unwrap();
    state(&v, three, true, false);
    key(&mut v, "ArrowDown");
    events.expect(list, "two");
    items.set(vec!["one", "three"]);
    v.refresh().unwrap();
    assert!(!v.document.is_selected(two));
    state(&v, one, false, false);
    state(&v, three, true, false);
    events.silent();
}

#[cfg(feature = "accessibility")]
mod access {
    use super::*;
    use silvan::accesskit::{
        Action, ActionData, ActionRequest, Node, NodeId as Aid, Toggled, TreeId,
    };

    fn named(v: &InputView<'_>, label: &str) -> (Aid, Node) {
        v.accessibility_tree(2.)
            .nodes
            .into_iter()
            .find(|(_, n)| n.label() == Some(label))
            .unwrap_or_else(|| panic!("missing accessible {label}"))
    }

    fn act(v: &mut InputView<'_>, target_node: Aid, action: Action) -> bool {
        v.accessibility_action(&ActionRequest {
            target_tree: TreeId::ROOT,
            target_node,
            action,
            data: (action == Action::SetValue).then(|| ActionData::Value("new".into())),
        })
        .unwrap()
    }

    #[test]
    fn disabled_readonly_and_legend_actions_match_keyboard_and_pointer() {
        let lock = signal(false);
        let (disabled, readonly) = (lock.clone(), lock.clone());
        let mut v = controls(html! {<main>
            <fieldset disabled={disabled.get()}>
                <legend><input aria-label="Master" id="master" type="checkbox" checked={false}/></legend>
                <input id="box" aria-label="Detail" Type="CHECKBOX" Checked=""/>
            </fieldset>
            <input aria-label="Notes" readonly={readonly.get()} value="old"/>
        </main>});
        let events = Events::listen(&mut v);
        let check = id(&v, "box");
        let master = id(&v, "master");
        let (detail, n) = named(&v, "Detail");
        assert_eq!(n.toggled(), Some(Toggled::True));
        assert!(act(&mut v, detail, Action::Focus));
        assert_eq!(v.focused(), Some(check));
        lock.set(true);
        v.refresh().unwrap();
        let (_, n) = named(&v, "Detail");
        assert!(n.is_disabled());
        assert_eq!(v.focused(), None);
        for action in [Action::Focus, Action::Click] {
            assert!(!n.supports_action(action));
            assert!(!act(&mut v, detail, action));
        }
        let (edit, n) = named(&v, "Notes");
        assert!(n.is_read_only());
        assert!(!n.supports_action(Action::SetValue));
        assert!(act(&mut v, edit, Action::Focus));
        assert!(!act(&mut v, edit, Action::SetValue));
        assert_eq!(named(&v, "Notes").1.value(), Some("old"));
        events.silent();
        let (first, n) = named(&v, "Master");
        assert!(!n.is_disabled());
        assert!(act(&mut v, first, Action::Click));
        assert_eq!(v.accessibility_tree(2.).focus, first);
        events.expect(master, "true");
        state(&v, master, true, false);
        lock.set(false);
        v.refresh().unwrap();
        assert!(!named(&v, "Notes").1.is_read_only());
        assert!(act(&mut v, detail, Action::Click));
        assert_eq!(v.accessibility_tree(2.).focus, detail);
        events.expect(check, "false");
        assert_eq!(named(&v, "Detail").1.toggled(), Some(Toggled::False));
        state(&v, check, false, true);
        space(&mut v);
        events.expect(check, "true");
        assert_eq!(named(&v, "Detail").1.toggled(), Some(Toggled::True));
    }

    #[test]
    fn radio_and_option_actions_report_the_live_choice_and_one_event_pair() {
        let mut v = controls(html! {<main>
            <input type="radio" id="a" name="group" checked="" aria-label="One"/>
            <input TYPE="Radio" id="b" name="group" aria-label="Two"/>
            <select id="list" aria-label="Tree">
                <option id="x" selected="">"Oak"</option>
                <option disabled="">"Skip"</option>
                <option id="y" value="elm">"Elm"</option>
            </select>
        </main>});
        let events = Events::listen(&mut v);
        let [a, b, list, x, y] = ["a", "b", "list", "x", "y"].map(|s| id(&v, s));
        let two = named(&v, "Two").0;
        assert!(act(&mut v, two, Action::Click));
        events.expect(b, "true");
        assert_eq!(v.accessibility_tree(2.).focus, two);
        state(&v, a, false, true);
        state(&v, b, true, false);
        assert_eq!(named(&v, "One").1.toggled(), Some(Toggled::False));
        assert_eq!(named(&v, "Two").1.toggled(), Some(Toggled::True));
        assert!(act(&mut v, two, Action::Click));
        let tree = named(&v, "Tree").0;
        assert!(act(&mut v, tree, Action::Expand));
        let (skip, n) = named(&v, "Skip");
        assert!(n.is_disabled());
        assert!(!act(&mut v, skip, Action::Click));
        assert_eq!(named(&v, "Oak").1.is_selected(), Some(true));
        let (elm, n) = named(&v, "Elm");
        assert_eq!(n.is_selected(), Some(false));
        events.silent();
        assert!(act(&mut v, elm, Action::Click));
        events.expect(list, "elm");
        assert_eq!(v.focused(), Some(list));
        assert_eq!(v.accessibility_tree(2.).focus, tree);
        assert_eq!(named(&v, "Tree").1.value(), Some("Elm"));
        state(&v, x, false, true);
        state(&v, y, true, false);
        click(&mut v, list);
        assert_eq!(named(&v, "Oak").1.is_selected(), Some(false));
        assert_eq!(named(&v, "Elm").1.is_selected(), Some(true));
        assert!(act(&mut v, elm, Action::Click));
        events.silent();
    }
}
