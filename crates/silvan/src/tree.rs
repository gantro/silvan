use crate::{Tree, View, html};

/// Mount a single-selection outline. Retain the controller to observe selection,
/// replace items or reveal a picked object. The disclosure toggles a branch
/// independently of selecting the row. All rows stay keyed across filtering.
pub fn tree(label: impl Into<String>, controller: &Tree) -> View {
    let label = label.into();
    let [rows, items, empty] = std::array::from_fn(|_| controller.clone());
    html! {
        <div role="tree" aria-label={label}
            tabindex={move || if empty.focused().is_none() { 0 } else { -1 }}>
            for key in rows.keys() { item(&items, key) }
        </div>
    }
    .with_tree(controller.clone())
}

fn item(controller: &Tree, key: u64) -> View {
    let [label, style, tab, selected, disclosure, caption] =
        std::array::from_fn(|_| controller.clone());
    html! {
        <button role="treeitem" data-tree-key={key}
            tabindex={move || if tab.focused() == Some(key) { 0 } else { -1 }}
            aria-selected={move || selected.selected() == Some(key)}
            aria-label={move || label.label(key).unwrap_or_default()}
            style={move || {
                if !style.is_visible(key) {
                    return "display:none".to_string();
                }
                let indent = 8 + 16 * style.level(key).unwrap_or(1).saturating_sub(1);
                format!("display:block;text-align:left;width:100%;padding-left:{indent}px")
            }}>
            <span aria-hidden="true" data-tree-toggle="">{move || {
                if !disclosure.is_branch(key) { "" }
                else if disclosure.is_expanded(key) { "− " }
                else { "+ " }
            }}</span>
            {move || caption.label(key).unwrap_or_default()}
        </button>
    }
}
