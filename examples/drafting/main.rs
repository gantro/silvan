//! Run with --smoke to verify selective worker redraws in two windows.
mod scene;
mod smoke;
use silvan::{
    EventData, InputWindowEvent, PointerSampling, TextRenderMode, WindowAction, canvas::*,
    prelude::*,
};

fn main() -> silvan::Result<()> {
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let mut textures = ExternalTextures::new();
    let drawing = scene::Drawing::new(&mut textures, TextRenderMode::Slug)?;
    let paper = drawing.paper.clone();
    let passes = drawing.passes.clone();
    let app=App::new().title("Slide plate").size(840,432).font(scene::font()?)
        .text_mode(TextRenderMode::Slug)
        .stylesheet(css!("
            main {display:flex;height:100%;background:#f1f5f8;color:#193549}
            canvas {display:block;height:100%;flex-shrink:0;object-fit:contain;background:#162e3e}
            #split {width:12px;height:100%;flex-shrink:0;background:#a5bdca;border:0;padding:0;margin:0}
            #split:hover, #split:focus-visible {background:#279884}
            section {flex:1;padding:20px;overflow:auto}
            h2 {font-size:20px}
            p {margin:14px 0}
            input {width:100%}
        "));
    let mut windows = app.windows::<()>()?;
    windows.set_external_textures(textures);
    let (tx, rx) = std::sync::mpsc::channel();
    let peer = if smoke {
        let monitor = tx.clone();
        Some(windows.open(
            |a| a.title("Idle peer").size(180, 80),
            || html! {<p>"Idle peer"</p>},
            move |event, _, _| {
                if matches!(event, InputWindowEvent::Presented) {
                    let _ = monitor.send(smoke::Notice::Peer);
                }
                Ok(WindowAction::Keep)
            },
        )?)
    } else {
        None
    };
    let width = signal(548i32);
    let [style, drag, release, keyboard] = std::array::from_fn(|_| width.clone());
    let guide = signal(200i32);
    let position = signal(200i32);
    let [cursor, hint, range, advance, snap] = std::array::from_fn(|_| guide.clone());
    let [place, commit, label] = std::array::from_fn(|_| position.clone());
    let (apply, target) = (position.clone(), guide.clone());
    let root = html! {
        <main>
            <canvas id="drawing" width="400" height="240" tabindex="0"
                aria-label="Slide plate, 320 mm. Arrows move the guide. Enter places the carriage."
                style={move || format!("width:{}px",style.get())}
                on:pointermove={move |e| if let Some([x,_])=e.canvas_position() {
                    let next = ((x/5.).round() as i32*5).clamp(90,310);
                    if cursor.get()!=next {cursor.set(next);}
                }}
                on:pointerdown={move |e| if let Some([x,_])=e.canvas_position() {
                    place.set(((x/5.).round() as i32*5).clamp(90,310));
                }}
                on:keydown={move |e| if let EventData::Key{key,..}=&e.data {
                    match key.as_str() {
                        "ArrowLeft"=>advance.set((advance.get()-5).max(90)),
                        "ArrowRight"=>advance.set((advance.get()+5).min(310)),
                        "Enter"=>commit.set(advance.get()),
                        _=>return
                    }
                    e.prevent_default();
                }}/>
            <button id="split" aria-label="Pane width. Drag or use left and right arrows."
                on:pointerdown={|e|e.claim_pointer(PointerSampling::LatestPerFrame)}
                on:pointermove={move |e| if e.button_held(silvan::MouseButton::Primary) {
                    drag.set((e.position().unwrap()[0] as i32-6).clamp(300,640));
                }}
                on:pointerup={move |e|release.set((e.position().unwrap()[0] as i32-6).clamp(300,640))}
                on:keydown={move |e| if let EventData::Key{key,..}=&e.data {
                    match key.as_str(){
                        "ArrowLeft"=>keyboard.set((keyboard.get()-20).max(300)),
                        "ArrowRight"=>keyboard.set((keyboard.get()+20).min(640)),
                        _=>return
                    }
                    e.prevent_default();
                }}>"|"</button>
            <section>
                <h2>"Slide plate"</h2>
                <p>"320 mm wide · 5 mm snap"</p>
                <p>{move ||format!("Carriage at {} mm",label.get()-40)}</p>
                <p>{move ||format!("Guide at {} mm",hint.get()-40)}</p>
                <input type="range" aria-label="Guide position in millimetres" min="50" max="270" step="5"
                    value={move ||(range.get()-40).to_string()}
                    on:input={move |e| if let Some(n)=e.value().and_then(|v|v.parse::<i32>().ok()){snap.set(n+40)}}/>
                <button on:click={move |_|apply.set(target.get())}>"Place at guide"</button>
                <p>"Point and click to place the carriage, or focus the drawing and use the arrow keys and Enter."</p>
                <p>"Drag the divider or focus it and use Left and Right to resize."</p>
            </section>
        </main>
    };
    let active = windows.open(
        |a| a,
        || root,
        move |event, view, _| {
            match event {
                InputWindowEvent::Opened => {
                    let id = view
                        .document
                        .find_id(view.root, "drawing")
                        .ok_or("missing drawing")?;
                    let (drawing, position, guide) =
                        (drawing.clone(), position.clone(), guide.clone());
                    view.document.bind_interactive_canvas(id, 0., move || {
                        drawing.record(
                            Camera::default(),
                            position.get() as f32,
                            Some(guide.get() as f32),
                        )
                    })?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Message(()) if smoke => {
                    smoke::move_splitter(view)?;
                    return Ok(WindowAction::Refresh);
                }
                InputWindowEvent::Presented if smoke => {
                    let _ = tx.send(smoke::Notice::Active);
                }
                InputWindowEvent::SurfaceRejected(err) => {
                    if !smoke || err.id != drawing.paper.id() {
                        return Err(silvan::Error::Render(Box::new(err)));
                    }
                    let _ = tx.send(smoke::Notice::Rejected);
                    drawing.paper.resize([400, 240])?;
                }
                _ => {}
            }
            Ok(WindowAction::Keep)
        },
    )?;
    if let Some(peer) = peer {
        let monitor = std::thread::spawn(move || {
            let result = smoke::check(rx, &active, paper, passes);
            active.close();
            peer.close();
            result
        });
        windows.run()?;
        monitor.join().map_err(|_| "monitor panicked")?
    } else {
        windows.run()
    }
}
