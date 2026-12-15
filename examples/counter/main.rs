mod component;
use component::{PAPER, app, counter};
use silvan::{InputEvent, Pointer, PointerPhase, WindowAction};

fn main() -> silvan::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let app = app()?;
    if args.is_empty() {
        return app.run(counter);
    }
    if args == ["--once"] {
        return app.run_with(counter, |_| Ok(WindowAction::Close));
    }
    if args != ["--smoke"] {
        return Err("usage: counter [--once | --smoke]".into());
    }

    let mut clicked = false;
    app.run_with(counter, move |view| {
        let value = view.document.find_id(view.root, "value").unwrap();
        let text = view.document.node(value).unwrap().children()[0];
        let expected = if clicked { "1" } else { "0" };
        if view.document.node(text).unwrap().text() != Some(expected) {
            return Err(format!("expected counter to display {expected}").into());
        }
        if clicked {
            return Ok(WindowAction::Close);
        }
        let button = view.document.find_id(view.root, "increment").unwrap();
        let rect = view
            .layout
            .bounds(button)
            .ok_or("button has no layout box")?;
        for phase in [PointerPhase::Down, PointerPhase::Up] {
            view.handle(InputEvent::Pointer {
                pointer: Pointer::Mouse,
                phase,
                position: [rect.x + rect.width / 2., rect.y + rect.height / 2.],
            })?;
        }
        clicked = true;
        Ok(WindowAction::Replace(view.scene(PAPER)))
    })
}
