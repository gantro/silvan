mod planner;

use silvan::WindowAction;

fn main() -> silvan::Result<()> {
    if std::env::args().any(|a| a == "--font-license") {
        print!("{}", include_str!("../../assets/fonts/Inter-LICENSE"));
        return Ok(());
    }
    let (view, table) = planner::build()?;
    let smoke = std::env::var_os("SILVAN_GANTT_SMOKE").is_some();
    planner::app()?.run_with(
        || view,
        move |v| {
            if !smoke {
                return Ok(WindowAction::Keep);
            }
            if table.row_count() != 1
                || table.selected() != Some(1)
                || v.document.find_id(v.root, "bar-1").is_none()
            {
                return Err("Missing initial Gantt task".into());
            }
            println!("Gantt presented with one selected task.");
            Ok(WindowAction::Close)
        },
    )
}
