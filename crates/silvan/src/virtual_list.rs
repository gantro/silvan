use crate::{View, VirtualList, html};

/// Make a vertically scrolling block and its controller. Each row must occupy
/// exactly `row_height` logical pixels, including margins. Use one controller per mount.
pub fn virtual_list(
    count: usize,
    row_height: f32,
    overscan: usize,
    row: impl Fn(usize) -> View + 'static,
) -> Result<(View, VirtualList), crate::CollectionError> {
    let list = VirtualList::new(count, row_height, overscan)?;
    let (top, items, bottom) = (list.window(), list.window(), list.window());
    let view = html! {
        <div style="height:100%;overflow-y:scroll">
            <div style={move || format!("height:{}px", top.get().before)}/>
            for index in items.get().rows { row(index) }
            <div style={move || format!("height:{}px", bottom.get().after)}/>
        </div>
    };
    Ok((view, list))
}
