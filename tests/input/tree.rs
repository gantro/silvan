use super::*;
use silvan::{CollectionError, Tree, TreeItem, tree};

fn group(children: Vec<TreeItem>) -> TreeItem {
    TreeItem::new(10, "Assembly").with_children(children)
}
fn items() -> Vec<TreeItem> {
    vec![
        group(vec![TreeItem::new(1, "Base"), TreeItem::new(2, "Cap")]),
        TreeItem::new(3, "Sheet"),
    ]
}
fn row(v: &InputView<'_>, key: u64) -> NodeId {
    v.document
        .subtree(v.root)
        .into_iter()
        .find(|&id| attr(v, id, "data-tree-key").and_then(|s| s.parse().ok()) == Some(key))
        .unwrap()
}
fn click(v: &mut InputView<'_>, id: NodeId) {
    let p = center(v, id);
    for phase in [PointerPhase::Down, PointerPhase::Up] {
        pointer(v, Pointer::Mouse, phase, p);
    }
}
#[test]
fn keyboard_cursor_roves_without_changing_selection_and_one_tab_leaves() {
    let t = Tree::new(items()).unwrap();
    let mounted = tree("Parts", &t);
    let mut v = view(html! {<main>child { mounted }<button id="after">"Next"</button></main>});
    assert_eq!(t.snapshot().visible_keys, [10, 3]);
    for (command, focused) in [
        ("Tab", 10),
        ("ArrowRight", 10),
        ("ArrowRight", 1),
        ("ArrowDown", 2),
        ("End", 3),
        ("ArrowUp", 2),
        ("Home", 10),
        ("ArrowDown", 1),
    ] {
        key(&mut v, command);
        assert_eq!(v.focused(), Some(row(&v, focused)), "{command}");
        assert_eq!(t.focused(), Some(focused));
        assert_eq!(t.selected(), None);
    }
    key(&mut v, "Enter");
    assert_eq!(t.selected(), Some(1));
    key(&mut v, "ArrowDown");
    key(&mut v, " ");
    assert_eq!(t.selected(), Some(1));
    key_event(&mut v, " ", false, Modifiers::default(), None);
    assert_eq!(t.selected(), Some(2));
    key(&mut v, "ArrowLeft");
    key(&mut v, "ArrowLeft");
    assert_eq!(v.focused(), Some(row(&v, 10)));
    assert_eq!(t.selected(), Some(2));
    assert!(!t.is_expanded(10));
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(id(&v, "after")));
    assert!(!t.select(Some(2)));
    v.refresh().unwrap();
    assert_eq!(v.focused(), Some(id(&v, "after")));
    assert!(t.is_visible(2));
}
#[test]
fn sorting_filtering_removal_and_remount_reconcile_keys_and_focus() {
    let t = Tree::new(items()).unwrap();
    assert!(t.select(Some(2)));
    let mut v = view(tree("Parts", &t));
    let base = row(&v, 1);
    let cap = row(&v, 2);
    v.focus_node(cap).unwrap();
    let before = t.snapshot();
    assert!(
        matches!(t.replace(vec![group(vec![TreeItem::new(10,"bad")])]),Err(CollectionError::DuplicateKey(e)) if e.first_index==0 && e.duplicate_index==1)
    );
    assert_eq!(t.snapshot(), before);
    assert!(!t.select(Some(44)));
    t.replace(vec![
        group(vec![TreeItem::new(2, "Cover"), TreeItem::new(1, "Base")]),
        TreeItem::new(3, "Sheet"),
    ])
    .unwrap();
    v.refresh().unwrap();
    assert_eq!(row(&v, 2), cap);
    assert_eq!(attr(&v, cap, "aria-label"), Some("Cover"));
    assert_eq!(v.focused(), Some(cap));
    t.set_filter("BASE");
    v.refresh().unwrap();
    assert_eq!(t.snapshot().visible_keys, [10, 1]);
    assert_eq!(v.focused(), Some(row(&v, 10)));
    assert_eq!(t.selected(), Some(2));
    t.set_filter("nothing");
    v.refresh().unwrap();
    assert_eq!(v.focused(), Some(v.root));
    assert_eq!(t.focused(), None);
    assert!(t.reveal(2));
    v.refresh().unwrap();
    assert_eq!(row(&v, 2), cap);
    assert_eq!(row(&v, 1), base);
    assert_eq!(v.focused(), Some(row(&v, 10)));
    v.focus_node(cap).unwrap();
    t.set_expanded(10, false);
    v.refresh().unwrap();
    assert_eq!(v.focused(), Some(row(&v, 10)));
    t.set_expanded(10, true);
    v.refresh().unwrap();
    v.focus_node(cap).unwrap();
    t.replace(vec![group(vec![TreeItem::new(1, "Base")])])
        .unwrap();
    v.refresh().unwrap();
    assert_eq!(t.selected(), None);
    assert_eq!(v.focused(), Some(row(&v, 10)));
    assert_eq!(row(&v, 1), base);
    click(&mut v, base);
    assert_eq!(t.selected(), Some(1));
    let state = t.snapshot();
    drop(v);
    let mut fresh = view(tree("Parts", &t));
    key(&mut fresh, "Tab");
    assert_eq!(fresh.focused(), Some(row(&fresh, 1)));
    assert_eq!(t.snapshot(), state);
}
#[test]
fn pointer_disclosure_is_separate_from_row_activation() {
    let t = Tree::new(items()).unwrap();
    let mut v = view(tree("Parts", &t));
    let disclosure = v
        .document
        .subtree(v.root)
        .into_iter()
        .find(|&id| attr(&v, id, "data-tree-toggle").is_some())
        .unwrap();
    click(&mut v, disclosure);
    assert!(t.is_expanded(10));
    assert_eq!(t.selected(), None);
    let cap = row(&v, 2);
    click(&mut v, cap);
    assert_eq!(t.selected(), Some(2));
    click(&mut v, disclosure);
    assert_eq!(t.selected(), Some(2));
    assert!(!t.is_expanded(10));
}
#[cfg(feature = "accessibility")]
#[test]
fn assistive_tree_exports_nested_positions_and_uses_the_same_actions() {
    use silvan::accesskit::{Action, ActionRequest, Role, TreeId};
    let t = Tree::new(items()).unwrap();
    let mut v = view(tree("Parts", &t));
    let named = |v: &InputView<'_>, label: &str| {
        v.accessibility_tree(1.5)
            .nodes
            .into_iter()
            .find(|(_, n)| n.label() == Some(label))
            .unwrap()
    };
    let act = |v: &mut InputView<'_>, target_node, action| {
        v.accessibility_action(&ActionRequest {
            action,
            target_tree: TreeId::ROOT,
            target_node,
            data: None,
        })
        .unwrap()
    };
    let (_, root) = named(&v, "Parts");
    let (parent, branch) = named(&v, "Assembly");
    assert_eq!(root.role(), Role::Tree);
    assert_eq!(root.size_of_set(), Some(2));
    assert_eq!(root.children(), [parent, named(&v, "Sheet").0]);
    assert_eq!(branch.role(), Role::TreeItem);
    assert_eq!(t.level(10), Some(1));
    assert_eq!(branch.level(), Some(0));
    assert_eq!(branch.is_expanded(), Some(false));
    assert!(branch.supports_action(Action::Expand));
    assert!(act(&mut v, parent, Action::Expand));
    assert!(!act(&mut v, parent, Action::Expand));
    let (cap, item) = named(&v, "Cap");
    assert_eq!(item.position_in_set(), Some(1));
    assert_eq!(item.level(), Some(1));
    assert_eq!(item.is_expanded(), None);
    assert_eq!(item.is_selected(), Some(false));
    assert!(item.supports_action(Action::Focus) && item.supports_action(Action::Click));
    let branch = named(&v, "Assembly").1;
    assert_eq!(branch.children(), [named(&v, "Base").0, cap]);
    assert_eq!(branch.size_of_set(), Some(2));
    assert!(branch.supports_action(Action::Collapse));
    assert!(!act(&mut v, cap, Action::Expand));
    assert!(act(&mut v, cap, Action::Focus));
    assert_eq!(t.selected(), None);
    assert!(act(&mut v, cap, Action::Click));
    assert_eq!(named(&v, "Cap").1.is_selected(), Some(true));
    assert!(act(&mut v, parent, Action::Collapse));
    assert_eq!(v.accessibility_tree(1.).focus, parent);
    assert!(!act(&mut v, cap, Action::Click));
    assert!(act(&mut v, parent, Action::Expand));
    assert_eq!(named(&v, "Cap").0, cap);
    t.replace(vec![TreeItem::new(1, "Base")]).unwrap();
    v.refresh().unwrap();
    assert!(!act(&mut v, cap, Action::Click));
}

#[test]
fn reveal_scrolls_the_outline_without_taking_focus() {
    let t = Tree::new(
        (0..30)
            .map(|k| TreeItem::new(k, format!("Part {k}")))
            .collect(),
    )
    .unwrap();
    let outline = tree("Outline", &t);
    let mut v = styled_view(
        html! {<main><button id="external">"Drawing"</button>child { outline }</main>},
        css!("div[role=tree] {height:100px;overflow:auto;}"),
    );
    let external = id(&v, "external");
    v.focus_node(external).unwrap();
    let last = row(&v, 29);
    assert!(v.layout.visible_bounds(last).is_none_or(|r| r.is_empty()));
    t.select(Some(29));
    v.refresh().unwrap();
    assert_eq!(v.focused(), Some(external));
    assert!(v.layout.visible_bounds(last).is_some_and(|r| !r.is_empty()));
    assert_eq!(t.focused(), Some(0));
    key(&mut v, "Tab");
    assert_eq!(v.focused(), Some(row(&v, 0)));
    assert!(
        v.layout
            .visible_bounds(row(&v, 0))
            .is_some_and(|r| !r.is_empty())
    );
}
