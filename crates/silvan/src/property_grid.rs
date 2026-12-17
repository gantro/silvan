use crate::{
    ValidatedInput, View, html,
    properties::{OrphanedDraft, PropertyGrid, PropertyRow, PropertySpec, PropertyValue},
};

/// Paged property grid bound to the controller's assembly selection.
pub fn property_grid(grid: &PropertyGrid) -> View {
    property_grid_with(grid, |_, _| None)
}

/// Override an editable cell by returning a view. Use the provided field for
/// validation, selection-scoped drafts and transactional application undo.
pub fn property_grid_with(
    grid: &PropertyGrid,
    editor: impl Fn(&PropertySpec, &ValidatedInput) -> Option<View> + 'static,
) -> View {
    let [previous, next, page, width, resize, rows, body] = std::array::from_fn(|_| grid.clone());
    let (drafts, recovery) = (grid.clone(), grid.clone());
    html! {
        <div class="silvan-properties" style="height:100%;overflow:auto">
            for draft in drafts.orphaned_drafts(){recover(&recovery, draft)}
            <div style="display:flex;align-items:center;gap:4px">
                <button aria-label="Previous properties" on:click={move |_|previous.set_page(previous.page().0.saturating_sub(1))}>"‹"</button>
                <span>{move ||{let (n,total)=page.page();format!("{n} / {total}")}}</span>
                <button aria-label="Next properties" on:click={move |_|next.set_page(next.page().0+1)}>"›"</button>
                <input type="range" min="20" max="65" step="1" aria-label="Label column width in percent"
                    style="flex:1;min-width:40px" value={move ||width.label_width()}
                    on:input={move |e|if let Some(n)=e.value().and_then(|s|s.parse().ok()){resize.set_label_width(n)}}/>
            </div>
            <div data-property-grid="true" role="grid" aria-label="Properties">
                for entry in rows.rows(){row(&body,entry,&editor)}
            </div>
        </div>
    }
}

fn recover(grid: &PropertyGrid, draft: OrphanedDraft) -> View {
    let grid = grid.clone();
    let spec = grid.spec(draft.property).expect("draft property");
    let label = format!("{} draft for parts {:?}", spec.label, draft.parts);
    let text = draft.text.clone();
    html! {
        <div class="property-recovery">
            <p>{format!("{} has a removed part. Copy the draft before discarding it.", spec.label)}</p>
            <input data-orphaned-draft={draft.property} readonly="true" style="width:100%"
                aria-label={label} value={text}/>
            <button data-discard-draft={draft.property}
                on:click={move |_|{grid.discard_orphaned_draft(&draft);}}>"Discard draft"</button>
        </div>
    }
}

fn row(
    grid: &PropertyGrid,
    entry: PropertyRow,
    editor: &impl Fn(&PropertySpec, &ValidatedInput) -> Option<View>,
) -> View {
    let id = match entry {
        PropertyRow::Category(name) => {
            let [toggle, expanded, icon] = std::array::from_fn(|_| grid.clone());
            let [key, open, symbol, label] = std::array::from_fn(|_| name.clone());
            return html! {
                <div role="row" data-property-row="category">
                    <button class="property-category" style="width:100%;text-align:left"
                        data-property-category={name} aria-label={label}
                        aria-expanded={move ||expanded.expanded(&open)}
                        on:click={move |_|toggle.toggle(&key)}>
                        {move ||format!("{}  {}",if icon.expanded(&symbol){"−"}else{"+"},symbol)}
                    </button>
                </div>
            };
        }
        PropertyRow::Field(id, _, _) => id,
    };
    let spec = grid.spec(id).expect("catalog row");
    let width = grid.clone();
    let label = spec.label.clone();
    let caption = if spec.unit.is_empty() {
        label.clone()
    } else {
        format!("{} ({})", label, spec.unit)
    };
    let unit = spec.unit.clone();
    let control = if let Some(field) = grid.field(id) {
        let placeholder = field.clone();
        let error = field.clone();
        let reset = grid.clone();
        let reset_label = format!("Reset {label}");
        let input =
            editor(&spec, &field).unwrap_or_else(|| {
                html!{
                <input data-property-input={id} aria-label={caption} style="width:100%;min-width:0"
                    placeholder={move ||if placeholder.number_value().is_none(){"Mixed"}else{""}}/>
            }.with_validation(&field).expect("unbound property input")
            });
        html! {
            <div style="flex:1;min-width:0">
                <div role="gridcell" style="display:flex;gap:4px;align-items:center">
                    <div style="flex:1;min-width:0">child {input}</div>
                    <span>{unit}</span>
                    <button data-property-reset={id} aria-label={reset_label} on:click={move |_|{let _=reset.reset(id);}}>"Reset"</button>
                </div>
                <div role="status" class="property-error" style="color:#ad2525">{move ||error.error().unwrap_or_default()}</div>
            </div>
        }
    } else {
        let model = grid.clone();
        html! {
            <div role="gridcell" style="flex:1;min-width:0">
                <input data-property-output={id} style="width:100%" readonly="true" aria-label={caption}
                    value={move ||match model.state(id){
                        PropertyValue::Unavailable=>"Unavailable".into(),
                        PropertyValue::Mixed=>"Mixed".into(),
                        PropertyValue::Uniform(n)=>spec.display(n)
                    }}/>
            </div>
        }
    };
    html! {
        <div role="row" class="property-row" data-property-row={id} style="display:flex;align-items:center">
            <div role="rowheader" style={move ||format!("width:{}%",width.label_width())}>{label}</div>
            child {control}
        </div>
    }
}
