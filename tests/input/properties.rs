use super::*;
use silvan::ValidatedInput;
#[path = "../../examples/cad_workbench/units.rs"]
mod units;
use units::Unit;

fn replace(v: &mut InputView<'_>, text: &str) {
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
    v.handle(InputEvent::Commit(text.into())).unwrap();
}

#[test]
fn lengths_preserve_canonical_values_across_display_and_step() {
    let decimal = Unit::Mm.format(false, 2);
    for (text, n) in [
        ("1/2 in + 2 mm", 14.7),
        ("1 1/2 in", 38.1),
        ("2 * (3 cm - 1 mm)", 58.),
        ("1 ft / 2", 152.4),
        ("1e-3 m", 1.),
        ("1/2\"", 12.7),
    ] {
        assert!((decimal.parse(text).unwrap() - n).abs() < 1e-10, "{text}");
    }
    for text in [
        "1 mm + 2 deg",
        "2 deg",
        "1/0 in",
        "2 / (1 - 1)",
        "inf",
        "NaN",
        "1e999",
        "1e308 * 10",
        "1 mm * 1 mm",
        "4,2",
        "-2 mm",
        "1 mm xyz",
        "1.2.3",
        "",
    ] {
        assert!(decimal.parse(text).is_err(), "{text}");
    }
    let comma = Unit::Inch.format(true, 2);
    assert_eq!(comma.parse("0,5 in + 2 mm").unwrap(), 14.7);
    assert!(comma.parse("0.5").is_err());
    let n = 123.456789123;
    let field = ValidatedInput::custom(Some(n), decimal).unwrap();
    let mut v = view(
        html! {<input aria-label="Width"/>}
            .with_validation(&field)
            .unwrap(),
    );
    v.focus_node(v.root).unwrap();
    for unit in [Unit::Inch, Unit::M, Unit::Cm, Unit::Foot, Unit::Mm] {
        field.reformat(unit.format(true, 2)).unwrap();
        v.refresh().unwrap();
        key(&mut v, "Enter");
        assert_eq!(field.number_value().unwrap().to_bits(), n.to_bits());
    }
    assert_eq!(field.draft(), "123,46");
    key(&mut v, "ArrowUp");
    assert_eq!(field.number_value(), Some(n + 1.));
    replace(&mut v, "1/0");
    assert!(field.error().unwrap().contains("zero"));
    key(&mut v, "Enter");
    assert_eq!(field.number_value(), Some(n + 1.));
    key(&mut v, "Escape");
    assert_eq!(field.draft(), "124,46");
    replace(&mut v, "1/2 in + 2 mm");
    key(&mut v, "Enter");
    assert_eq!(field.number_value(), Some(14.7));
    assert_eq!(field.draft(), "14,70");
}

use silvan::{Explorer, TreeItem, properties::*};
use std::cell::Cell;
fn fixture() -> (Explorer, PropertyGrid, Rc<Cell<bool>>) {
    let e = Explorer::new(
        (1..=8)
            .map(|k| TreeItem::new(k, format!("Plate {k}")))
            .collect(),
    )
    .unwrap();
    select(&e);
    let lock = Rc::new(Cell::new(false));
    let locked = lock.clone();
    let grid = PropertyGrid::new(
        &e,
        (1..=8)
            .map(|i| {
                let spec = PropertySpec::new(
                    i,
                    if i <= 3 { "Size" } else { "Details" },
                    format!("Dimension {i}"),
                    "mm",
                    10.,
                    Unit::Mm.format(false, 2),
                );
                if i == 4 { spec.read_only() } else { spec }
            })
            .collect(),
        3,
        |key, p| (p != 5).then_some(key as f64 + 1.),
        move |k, _, _| {
            if locked.get() && k == 4 {
                Err("Locked".into())
            } else {
                Ok(())
            }
        },
    )
    .unwrap();
    (e, grid, lock)
}
fn select(e: &Explorer) {
    for k in [1, 4, 7] {
        e.select(
            k,
            Modifiers {
                shortcut: k != 1,
                ..Default::default()
            },
        );
    }
}
fn values(grid: &PropertyGrid) -> [f64; 3] {
    [1, 4, 7].map(|k| grid.value(k, 1).unwrap())
}
fn primary(v: &mut InputView<'_>, k: &str, text: Option<&str>) {
    key_event(
        v,
        k,
        true,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
        text,
    );
}

#[test]
fn transaction_keeps_all_values_history_and_draft_on_failure() {
    let (parts, g, locked) = fixture();
    assert_eq!(g.state(1), PropertyValue::Mixed);
    let f = g.field(1).unwrap();
    let field = html! {<input id="width" aria-label="Width in mm"/>}
        .with_validation(&f)
        .unwrap();
    let mut v = view(html! {<main>child{field}<button id="other">"Next"</button></main>});
    let n = id(&v, "width");
    v.focus_node(n).unwrap();
    for text in ["1 mm + 2 deg", "1/0", "NaN", "inf", "1e999"] {
        replace(&mut v, text);
        key(&mut v, "Enter");
        assert!(f.error().is_some());
        assert_eq!(f.draft(), text);
        assert_eq!(values(&g), [2., 5., 8.]);
        assert_eq!(g.history_depth(), (0, 0));
    }
    key(&mut v, "Escape");
    assert!(!g.has_drafts());
    v.handle(InputEvent::Preedit("試".into(), None)).unwrap();
    key(&mut v, "Enter");
    assert_eq!(g.revision(), 0);
    assert!(v.editor(n).unwrap().composing());
    v.handle(InputEvent::Commit("1/2 in".into())).unwrap();
    primary(&mut v, "v", Some(" + 2 mm"));
    assert_eq!(f.draft(), "1/2 in + 2 mm");
    key(&mut v, "Tab");
    assert_eq!(g.revision(), 0);
    assert_eq!(v.focused(), Some(id(&v, "other")));
    v.focus_node(n).unwrap();
    locked.set(true);
    key(&mut v, "Enter");
    assert!(f.error().unwrap().contains("Plate 4"));
    assert_eq!(f.draft(), "1/2 in + 2 mm");
    assert_eq!(g.history_depth(), (0, 0));
    assert_eq!(values(&g), [2., 5., 8.]);
    assert_eq!(v.focused(), Some(n));
    locked.set(false);
    key(&mut v, "Enter");
    assert_eq!(values(&g), [14.7; 3]);
    assert_eq!(g.history_depth(), (1, 0));
    locked.set(true);
    replace(&mut v, "23 mm");
    key(&mut v, "Enter");
    assert_eq!(values(&g), [14.7; 3]);
    assert_eq!(g.history_depth(), (1, 0));
    key(&mut v, "Escape");
    primary(&mut v, "z", None);
    assert_eq!(values(&g), [2., 5., 8.]);
    primary(&mut v, "y", None);
    assert_eq!(values(&g), [14.7; 3]);
    assert_eq!(parts.selected(), [1, 4, 7]);
    assert_eq!(g.revision(), 3);
}

#[test]
fn workers_reject_old_serial_revision_selection_and_edited_draft() {
    let (e, g, _) = fixture();
    let f = g.field(1).unwrap();
    let mut v = view(html! {<input/>}.with_validation(&f).unwrap());
    v.focus_node(v.root).unwrap();
    replace(&mut v, "11");
    let request = || g.request_validation(1).unwrap();
    let old = request();
    let current = request();
    assert_eq!(g.finish_validation(old, Ok(())), ValidationOutcome::Stale);
    assert_eq!(
        g.finish_validation(current, Err("Solver rejected.".into())),
        ValidationOutcome::Rejected
    );
    assert_eq!(f.error().as_deref(), Some("Solver rejected."));
    let stale = request();
    e.select(2, Default::default());
    assert!(f.commit().is_err());
    select(&e);
    assert_eq!(g.finish_validation(stale, Ok(())), ValidationOutcome::Stale);
    let stale = request();
    replace(&mut v, "12");
    replace(&mut v, "11");
    assert_eq!(g.finish_validation(stale, Ok(())), ValidationOutcome::Stale);
    let stale = request();
    v.handle(InputEvent::Preedit("試".into(), None)).unwrap();
    assert_eq!(g.finish_validation(stale, Ok(())), ValidationOutcome::Stale);
    key(&mut v, "Escape");
    let stale = request();
    g.apply(2, 22.).unwrap();
    assert_eq!(g.finish_validation(stale, Ok(())), ValidationOutcome::Stale);
    assert_eq!(values(&g), [2., 5., 8.]);
    let ok = request();
    assert_eq!(
        g.finish_validation(ok.clone(), Ok(())),
        ValidationOutcome::Applied
    );
    assert_eq!(g.finish_validation(ok, Ok(())), ValidationOutcome::Stale);
    assert_eq!(values(&g), [11.; 3]);
    assert!(!g.has_drafts());
    v.refresh().unwrap();
    primary(&mut v, "z", None);
    assert_eq!(values(&g), [2., 5., 8.]);
}

fn node(v: &InputView<'_>, attr_name: &str, expected: &str) -> NodeId {
    v.document
        .subtree(v.root)
        .into_iter()
        .find(|&n| attr(v, n, attr_name) == Some(expected))
        .unwrap_or_else(|| panic!("missing {attr_name}={expected}"))
}
fn alt(v: &mut InputView<'_>, key: &str) {
    key_event(
        v,
        key,
        true,
        Modifiers {
            alt: true,
            ..Default::default()
        },
        None,
    );
}
fn mount(g: &PropertyGrid) -> InputView<'static> {
    let grid = silvan::property_grid_with(g, |s, f| {
        (s.id == 3).then(|| {
            html! {<input aria-label="Custom dimension in mm" id="custom"/>}
                .with_validation(f)
                .unwrap()
        })
    });
    let mut v = view(html! {<main>child{grid}</main>});
    v.handle(InputEvent::Resize([680., 600.])).unwrap();
    v
}
#[test]
fn removed_parts_keep_a_copyable_draft_until_explicit_discard() {
    let (e, g, _) = fixture();
    e.select(1, Modifiers::default());
    e.select(
        4,
        Modifiers {
            shortcut: true,
            ..Default::default()
        },
    );
    let mut v = mount(&g);
    let n = node(&v, "data-property-input", "1");
    v.focus_node(n).unwrap();
    replace(&mut v, "1/2 in + 2 mm");
    let request = g.request_validation(1).unwrap();
    e.set_filter("Plate 1");
    assert!(g.orphaned_drafts().is_empty());
    e.set_filter("");
    e.replace(vec![TreeItem::new(1, "Plate 1")]).unwrap();
    v.refresh().unwrap();
    assert_eq!(g.selected(), vec![1]);
    assert_eq!(
        g.finish_validation(request, Ok(())),
        ValidationOutcome::Stale
    );
    assert_eq!(g.value(1, 1), Some(2.));
    assert!(!g.field(1).unwrap().is_dirty());
    let orphan = g.orphaned_drafts().pop().unwrap();
    assert_eq!(orphan.parts, [1, 4]);
    assert_eq!(orphan.text, "1/2 in + 2 mm");
    e.replace(vec![
        TreeItem::new(1, "Plate 1"),
        TreeItem::new(4, "Plate 4"),
    ])
    .unwrap();
    assert!(!g.discard_orphaned_draft(&orphan));
    assert!(g.orphaned_drafts().is_empty());
    assert_eq!(g.reveal_draft(), Some(1));
    assert_eq!(g.field(1).unwrap().draft(), orphan.text);
    e.replace(vec![TreeItem::new(1, "Plate 1")]).unwrap();
    v.refresh().unwrap();
    let recovered = node(&v, "data-orphaned-draft", "1");
    assert_eq!(v.editor(recovered).unwrap().value(), orphan.text);
    assert!(g.reformat(1, "cm", Unit::Cm.format(false, 2)).is_err());
    let other = node(&v, "data-property-input", "2");
    v.focus_node(other).unwrap();
    replace(&mut v, "9 mm");
    assert_eq!(g.reveal_draft(), Some(2));
    let discard = node(&v, "data-discard-draft", "1");
    v.focus_node(discard).unwrap();
    key(&mut v, "Enter");
    assert!(!g.discard_orphaned_draft(&orphan));
    assert!(g.orphaned_drafts().is_empty());
    assert!(v.document.node(recovered).is_none());
    assert!(g.has_drafts());
    assert_eq!(g.field(2).unwrap().draft(), "9 mm");
    v.focus_node(other).unwrap();
    key(&mut v, "Escape");
    assert!(!g.has_drafts());
    g.reformat(1, "cm", Unit::Cm.format(false, 2)).unwrap();
    assert_eq!(g.history_depth(), (0, 0));
    assert_eq!(g.revision(), 0);
}

#[test]
fn grid_preserves_drafts_by_selection_and_property_across_recycling() {
    let (e, g, _) = fixture();
    let mut v = mount(&g);
    let input = node(&v, "data-property-input", "1");
    assert_eq!(attr(&v, input, "placeholder"), Some("Mixed"));
    v.focus_node(input).unwrap();
    replace(&mut v, "2 deg");
    assert!(g.has_drafts());
    assert_eq!(attr(&v, input, "aria-invalid"), Some("true"));
    #[cfg(feature = "accessibility")]
    {
        use silvan::accesskit::{Invalid, Role};
        let tree = v.accessibility_tree(2.);
        let n = &tree
            .nodes
            .iter()
            .find(|(id, _)| *id == tree.focus)
            .unwrap()
            .1;
        assert_eq!(n.label(), Some("Dimension 1 (mm)"));
        assert_eq!(n.invalid(), Some(Invalid::True));
        assert!(n.description().unwrap().contains("angle"));
        assert!(tree.nodes.iter().any(|(_, n)| n.role() == Role::Grid));
        assert!(
            tree.nodes
                .iter()
                .any(|(_, n)| n.label() == Some("Size") && n.is_expanded() == Some(true))
        );
    }
    alt(&mut v, "ArrowDown");
    assert_eq!(v.focused(), Some(node(&v, "data-property-input", "2")));
    replace(&mut v, "7 +");
    alt(&mut v, "ArrowDown");
    assert_eq!(v.focused(), Some(id(&v, "custom")));
    g.set_page(2);
    v.refresh().unwrap();
    assert!(v.document.node(input).is_none());
    assert_eq!(
        v.editor(node(&v, "data-property-output", "4"))
            .unwrap()
            .value(),
        "Mixed"
    );
    assert_eq!(
        v.editor(node(&v, "data-property-output", "5"))
            .unwrap()
            .value(),
        "Unavailable"
    );
    assert!(g.apply(4, 10.).is_err() && g.apply(5, 10.).is_err());
    g.set_page(1);
    e.select(2, Default::default());
    v.refresh().unwrap();
    assert_eq!(g.field(1).unwrap().draft(), "3.00");
    select(&e);
    v.refresh().unwrap();
    assert_eq!(
        v.editor(node(&v, "data-property-input", "1"))
            .unwrap()
            .value(),
        "2 deg"
    );
    assert_eq!(
        v.editor(node(&v, "data-property-input", "2"))
            .unwrap()
            .value(),
        "7 +"
    );
    let category = node(&v, "data-property-category", "Size");
    v.focus_node(category).unwrap();
    key(&mut v, "Enter");
    assert!(!g.expanded("Size"));
    assert!(g.has_drafts());
    key(&mut v, "Enter");
    assert!(g.expanded("Size"));
    assert_eq!(g.field(1).unwrap().draft(), "2 deg");
    let range = node(&v, "aria-label", "Label column width in percent");
    v.focus_node(range).unwrap();
    key(&mut v, "ArrowRight");
    assert_eq!(g.label_width(), 41.);
}
#[test]
fn grid_text_undo_then_one_model_undo_and_reset() {
    let (_, g, _) = fixture();
    let mut v = mount(&g);
    let n = node(&v, "data-property-input", "1");
    v.focus_node(n).unwrap();
    replace(&mut v, "1/2 in + 2 mm");
    primary(&mut v, "z", None);
    assert_eq!(v.editor(n).unwrap().value(), "");
    assert_eq!(g.revision(), 0);
    primary(&mut v, "y", None);
    key(&mut v, "Enter");
    assert_eq!(values(&g), [14.7; 3]);
    primary(&mut v, "z", None);
    assert_eq!(values(&g), [2., 5., 8.]);
    assert_eq!(v.editor(n).unwrap().value(), "");
    primary(&mut v, "y", None);
    assert_eq!(values(&g), [14.7; 3]);
    alt(&mut v, "ArrowRight");
    assert_eq!(v.focused(), Some(node(&v, "data-property-reset", "1")));
    key(&mut v, "Enter");
    assert_eq!(values(&g), [10.; 3]);
    assert!(g.undo());
    assert_eq!(values(&g), [14.7; 3]);
}
