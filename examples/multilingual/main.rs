mod component;
use component::{app, component};
use silvan::{TextRenderMode, WindowAction};

fn main() -> silvan::Result<()> {
    let mut mode = TextRenderMode::Raster;
    let mut once = false;
    for arg in std::env::args().skip(1) {
        match arg.as_str() {
            "--slug" => mode = TextRenderMode::Slug,
            "--once" => once = true,
            _ => return Err("usage: multilingual [--slug] [--once]".into()),
        }
    }
    let app = app(mode, 540)?;
    if once {
        app.run_with(component, |_| Ok(WindowAction::Close))
    } else {
        app.run(component)
    }
}
