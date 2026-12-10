mod component;
use silvan::WindowAction;

fn main() -> silvan::Result<()> {
    let app = component::app()?;
    if std::env::args().any(|a| a == "--once") {
        app.run_with(component::component, |_| Ok(WindowAction::Close))
    } else {
        app.run(component::component)
    }
}
