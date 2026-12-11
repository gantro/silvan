use silvan::{View, component, html};

#[component]
fn review_cell(level: u8) -> View {
    html! { <td>{level}</td> }
}

fn main() {
    let _ = review_cell(ReviewCellProps { level: "reviewed" });
}
