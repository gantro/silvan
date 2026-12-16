//! Two cameras on the same bracket. Run --smoke for the short native lifecycle replay.
mod producer;
mod replay;
use producer::{Scene, Viewport};
use silvan::{
    Color, DisplayList, InputWindowEvent, OffscreenRenderer, Rect, WindowAction, canvas::*,
    prelude::*,
};
use std::{cell::RefCell, rc::Rc, sync::atomic::Ordering};

const PAPER: Color = Color([15, 26, 40, 255]);

fn panel(c: &mut Canvas, id: ExternalTextureId, x: f32, shifted: bool) {
    let rect = Rect::new(x, 0., 320., 240.);
    c.fill_rect(rect, PAPER);
    c.clipped(ClipShape::Rect(Rect::new(x + 4., 4., 312., 232.)), |c| {
        c.texture(rect, id);
        let center = x + if shifted { 240. } else { 160. };
        c.fill_rect(Rect::new(center - 8., 119., 16., 2.), Color([255; 4]));
        c.fill_rect(Rect::new(center - 1., 112., 2., 16.), Color([255; 4]));
    });
}

fn drawing(first: &Viewport, second: Option<&Viewport>) -> DisplayList {
    let mut canvas = Canvas::new();
    panel(&mut canvas, first.handle.id(), 0., false);
    if let Some(view) = second {
        panel(
            &mut canvas,
            view.handle.id(),
            320.,
            view.camera.load(Ordering::Acquire) != 0,
        );
    }
    canvas.display_list(PAPER)
}

fn main() -> silvan::Result<()> {
    match std::env::args().nth(1).as_deref() {
        Some("--bench") => replay::run(32, 100),
        Some("--smoke") => replay::run(0, 2),
        other => demo(other == Some("--demo-smoke")),
    }
}

fn app() -> silvan::Result<App<'static>> {
    Ok(App::new().font(silvan::Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?))
}

fn demo(smoke: bool) -> silvan::Result<()> {
    let mut registry = ExternalTextures::new();
    let scene = Rc::new(RefCell::new(Scene::default()));
    let mut export =
        OffscreenRenderer::with_textures(&Canvas::new().display_list(PAPER), &registry)?;
    let mut windows = app()?
        .title("Silvan | Bracket assembly")
        .size(800, 360)
        .stylesheet(css!(
            "main{background:#0f1a28;height:100%;padding:16px;color:white}
            canvas{display:block;width:100%;height:80%;object-fit:contain}
            button{margin:8px;padding:8px;background:#d1eafa;color:#0f1a28}"
        ))
        .windows::<()>()?;
    windows.set_external_textures(registry.clone());
    let pair = signal(None::<(Viewport, Viewport)>);
    let display = pair.clone();
    let toggle = pair.clone();
    let pan = move || {
        if let Some((first, view)) = toggle.get() {
            view.camera.fetch_xor(1, Ordering::Release);
            view.handle.invalidate();
            toggle.set(Some((first, view)));
        }
    };
    let click = pan.clone();
    let root = html! { <main>
        <canvas id="views" width="640" height="240" aria-label="Fixed and movable views of a bracket"/>
        <button on:click={move |_| click()}>"Pan second camera"</button>
    </main> };
    let mut panned = false;
    windows.open(
        |a| a,
        || root,
        move |event, view, _| {
            match event {
                InputWindowEvent::Opened => {
                    let id = view.document.find_id(view.root, "views").unwrap();
                    let views = display.clone();
                    view.document.bind_canvas(id, move || match views.get() {
                        Some((a, b)) => drawing(&a, Some(&b)).commands.into(),
                        None => Canvas::new().finish(),
                    })?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Presented if pair.get().is_none() => {
                    let first = Viewport::new(&mut registry, scene.clone(), 4);
                    let second = Viewport::new(&mut registry, scene.clone(), 1);
                    second.camera.store(1, Ordering::Release);
                    export.sync_textures(&registry)?;
                    export.set_scene(&drawing(&first, Some(&second)))?;
                    export.render(640, 240, 1.)?;
                    first.take().check()?;
                    second.take().check()?;
                    pair.set(Some((first, second)));
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::TextureRejected(error) => {
                    return Err(silvan::Error::Render(Box::new(error)));
                }
                InputWindowEvent::Presented => {
                    let (first, second) = pair.get().unwrap();
                    for frame in first.draws.lock().unwrap().drain(..) {
                        frame.check()?;
                    }
                    for frame in second.draws.lock().unwrap().drain(..) {
                        if smoke {
                            assert_eq!(frame.revision, u32::from(!panned));
                        }
                        frame.check()?;
                    }
                    if smoke {
                        assert_eq!(second.factories.borrow().len(), 2);
                        if panned {
                            return Ok(WindowAction::Close);
                        }
                        panned = true;
                        pan();
                        return Ok(WindowAction::Refresh);
                    }
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    windows.run()
}
