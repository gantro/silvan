use crate::{View, VirtualTable, html};
use std::{cmp::Ordering, rc::Rc};

/// A named grid track with a fixed logical-pixel width.
#[derive(Clone, Debug)]
pub struct TableColumn {
    pub heading: String,
    pub width: f32,
}
impl TableColumn {
    pub fn new(heading: impl Into<String>, width: f32) -> Self {
        Self {
            heading: heading.into(),
            width,
        }
    }
}

/// Build a fixed-height, sortable table. The cell factory returns one td-rooted view.
/// A record key identifies the same application data regardless of sort order or mount.
/// Keep edits in application state keyed by that ID. The cell factory runs again
/// when a row returns to the viewport. Give the table a definite containing height.
/// The comparator receives a zero-based column followed by the two record keys.
/// Use [VirtualTable::replace_keys] for inserts and filtering. Read
/// [VirtualTable::viewport] in a binding to align an overlay with scrolling
/// rows. All tracks scroll unless [VirtualTable::set_first_column_pinned]
/// is enabled.
pub fn virtual_table(
    label: impl Into<String>,
    keys: Vec<u64>,
    columns: Vec<TableColumn>,
    row_height: f32,
    overscan: usize,
    compare: impl Fn(usize, u64, u64) -> Ordering + 'static,
    cell: impl Fn(u64, usize) -> View + 'static,
) -> Result<(View, VirtualTable), &'static str> {
    if columns
        .iter()
        .any(|c| !c.width.is_finite() || c.width <= 0.)
    {
        return Err("table track widths must be finite and positive");
    }
    let width: f32 = columns.iter().map(|c| c.width).sum();
    if !width.is_finite() {
        return Err("table exceeds layout coordinate range");
    }
    let column_count = columns.len();
    let table = VirtualTable::new(keys, column_count, row_height, overscan, compare)?;
    let tracks = columns
        .iter()
        .map(|c| format!("{}px", c.width))
        .collect::<Vec<_>>()
        .join(" ");
    let style = format!(
        "display:grid;overflow:hidden;box-sizing:border-box;min-width:{width}px;grid-template-columns:{tracks};height:{row_height}px;min-height:{row_height}px"
    );
    let header = style.clone();
    let columns = Rc::new(columns);
    let body =
        format!("flex-grow:1;min-height:0px;min-width:{width}px;overflow-x:hidden;overflow-y:auto");
    let (top, rows, bottom) = (table.clone(), table.clone(), table.clone());
    let selection = table.clone();
    let cell = Rc::new(cell);
    let label = label.into();
    // The body owns vertical scrolling. An implicit overflow-y:auto on the
    // table can turn a fractional rounding error into a second classic gutter.
    let view = html! {
        <table aria-label={label} tabindex="0" style="display:flex;flex-direction:column;height:100%;overflow-x:auto;overflow-y:hidden">
            <tr style={header}>
                for col in 0..column_count {
                    let heading = columns[col].heading.clone();
                    html! { <th>{heading}</th> }
                }
            </tr>
            <tbody style={body}>
                <div aria-hidden="true" style={move || format!("height:{}px", top.window().before)}/>
                for key in rows.visible_keys() {
                    let style = style.clone();
                    let cell = cell.clone();
                    let selection = selection.clone();
                    html! {
                        <tr data-record={key} aria-selected={move || selection.selected() == Some(key)} style={style}>
                            for col in 0..column_count { cell(key, col) }
                        </tr>
                    }
                }
                <div aria-hidden="true" style={move || format!("height:{}px", bottom.window().after)}/>
            </tbody>
        </table>
    }
    .with_virtual_table(table.clone());
    Ok((view, table))
}
