use crate::{ChildState, Explorer, View, html};

/// A fixed-height scrolling assembly explorer. Give its parent a definite height.
/// Rows are keyed only while mounted. Keep the controller for long-lived state.
pub fn explorer(label: impl Into<String>, model: &Explorer) -> View {
    let label = label.into();
    let [top, rows, items, bottom] = std::array::from_fn(|_| model.clone());
    html! {
        <div role="tree" tabindex="0" aria-label={label} aria-multiselectable="true"
            style="height:100%;overflow-y:scroll;overflow-x:hidden">
            <div aria-hidden="true" style={move ||format!("height:{}px",top.window().before)}/>
            for entry in rows.mounted_rows(){item(&items,entry)}
            <div aria-hidden="true" style={move ||format!("height:{}px",bottom.window().after)}/>
        </div>
    }
    .with_explorer(model.clone())
}

fn item(model: &Explorer, (key, editing): (u64, bool)) -> View {
    if editing {
        let draft = model.clone();
        return html! {
            <input data-explorer-key={key} aria-label="Rename" tabindex="-1"
                style="display:block;width:100%;height:24px;padding:1px 6px"
                value={move ||draft.draft().filter(|d|d.0==key).map(|d|d.1).unwrap_or_default()}/>
        };
    }
    let [label, selection, style, caption, state] = std::array::from_fn(|_| model.clone());
    html! {
        <input type="button" role="treeitem" data-explorer-key={key} tabindex="-1"
            aria-label={move ||label.row(key).map(|r|r.label).unwrap_or_default()}
            aria-selected={move ||selection.is_selected(key)}
            data-explorer-state={move ||state.row(key).map(|r|(r.branch as u8)*4+(r.expanded as u8)*2+r.hidden as u8).unwrap_or_default()}
            style={move ||{
                let color=if style.is_selected(key){"background:#cce8fa;color:#143853;"}else{""};
                format!("display:block;width:100%;height:24px;border:0px;padding:1px 4px 1px 6px;text-align:left;{color}")
            }}
            value={move ||caption.row(key).map(|r|{
                let status=match r.children{
                    ChildState::Loading(_)=>" (loading)".to_string(),
                    ChildState::Failed(reason)=>format!(" ({reason})"),
                    _=>String::new(),
                };
                if r.icon.is_empty(){format!("{}{status}",r.label)}
                else{format!("{} {}{status}",r.icon,r.label)}
            }).unwrap_or_default()}/>
    }
}
