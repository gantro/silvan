mod studies;
mod texture;

use silvan::{
    Cascade, Color, Document, Easing, Font, InputEvent, InputView, LayoutTree, Modifiers, Rect,
    TextRenderMode, Transition, WindowAction, canvas::*, control_stylesheet, css_file, html,
    run_input_window_with_textures, signal,
};
use std::time::{Duration, Instant};
const PAPER: Color = Color([249, 247, 242, 255]);
const SIZE: [u32; 2] = [940, 658];

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    let (once, smoke) = match args.as_slice() {
        [] => (false, false),
        [s] if s == "--once" => (true, false),
        [s] if s == "--smoke" => (false, true),
        _ => return Err("usage: canvas_gallery [--once | --smoke]".into()),
    };
    let opened = signal(false);
    let write = opened.clone();
    let label = opened.clone();
    let tint = opened.clone();
    let mut doc = Document::new();
    let toggle = move |_| write.set(!write.get());
    let root = doc.mount(html! {
        <main>
            <header>
                <h1>"Canvas gallery"</h1>
                <button id="turn" on:click={toggle}>
                    {move || if label.get() { "Fold rosette" } else { "Open rosette" }}
                </button>
            </header>
            <article>
                <section class="hero">
                    <canvas id="rosette" width="520" height="408"
                        aria-label="A radial print of sixteen curved petals"/>
                    <h2>"Rosette"</h2>
                    <p>"One Bézier petal, repeated sixteen times in gradient ink."</p>
                </section>
                <aside>
                    <section>
                        <canvas id="field" class={move || if tint.get() { "soft" } else { "" }} width="304" height="136"
                            aria-label="Violet and copper contour lines"/>
                        <h2>"Contour field"</h2>
                        <p>"An external texture drawn on the GPU."</p>
                    </section>
                    <section>
                        <canvas id="print" width="304" height="120"
                            aria-label="Three overlapping discs on a striped ground"/>
                        <h2>"Overprint"</h2>
                        <p>"Three colors composited as one layer."</p>
                    </section>
                </aside>
            </article>
        </main>
    });
    let node = |s| doc.find_id(root, s).unwrap();
    let (rosette, field, print, turn) =
        (node("rosette"), node("field"), node("print"), node("turn"));
    let mut sources = ExternalTextures::new();
    let field_texture = sources.register(TextureAlpha::Straight, texture::contours);
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut layout = LayoutTree::new(
        Cascade::new(&[control_stylesheet()], &[css_file!("gallery.css")]),
        font,
    );
    let mut c = Canvas::new();
    c.texture(Rect::new(0., 0., 304., 136.), field_texture);
    let studies = studies::Studies::new()?;
    layout.set_canvas(&doc, rosette, studies.rosette(0.))?;
    layout.set_canvas(&doc, field, c.finish())?;
    layout.set_canvas(&doc, print, studies.overprint(0.))?;
    let view = InputView::new(
        doc,
        root,
        layout,
        SIZE.map(|v| v as f32),
        TextRenderMode::Slug,
    )?;
    let start = Instant::now();
    let mut motion = Transition::new(0.);
    let mut previous = 0.;
    let mut target = false;
    run_input_window_with_textures(
        "Silvan · Canvas gallery",
        SIZE,
        view,
        PAPER,
        sources,
        move |view| {
            if once {
                return Ok(WindowAction::Close);
            }
            if smoke && !opened.get() {
                view.focus_node(turn)?;
                view.handle(InputEvent::Key {
                    key: "Enter".into(),
                    pressed: true,
                    repeat: false,
                    modifiers: Modifiers::default(),
                    text: None,
                })?;
                if !opened.get() {
                    return Err("gallery button did not change the composition".into());
                }
            }
            let now = start.elapsed();
            if target != opened.get() {
                target = opened.get();
                motion.retarget(
                    if target { 1. } else { 0. },
                    now,
                    Duration::from_millis(800),
                    Easing::EaseInOut,
                );
            }
            let t = motion.value_at(now);
            if t == previous && !motion.active_at(now) {
                return Ok(if smoke {
                    WindowAction::Close
                } else {
                    WindowAction::Keep
                });
            }
            previous = t;
            view.layout
                .set_canvas(&view.document, rosette, studies.rosette(t))?;
            view.layout
                .set_canvas(&view.document, print, studies.overprint(t))?;
            Ok(WindowAction::Replace(view.scene(PAPER)))
        },
    )
}
