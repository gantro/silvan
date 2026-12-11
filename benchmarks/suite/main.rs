mod heap;
#[cfg(feature = "devtools")]
mod qualify;
mod rendering;
mod table;
use silvan::{
    Cascade, Color, DisplayList, Document, Font, InputEvent, InputView, Interaction, LayoutTree,
    TextRenderMode, css, html, signal, virtual_list,
};
use std::{hint::black_box, time::Instant};
type Result<T = ()> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
const CLEAR: Color = Color([0; 4]);
fn font() -> Result<Font> {
    Ok(Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?)
}
fn empty() -> DisplayList {
    DisplayList {
        clear: CLEAR,
        commands: vec![],
    }
}
fn metric(name: &str, value: f64) {
    println!("metric\t{name}\t{value:.6}");
}
fn ms(time: Instant) -> f64 {
    time.elapsed().as_secs_f64() * 1000.
}
fn p95(mut values: Vec<f64>) -> f64 {
    values.sort_by(f64::total_cmp);
    values[(values.len() * 95).div_ceil(100) - 1]
}
fn updates() -> Result {
    let value = signal(0);
    let (text, style) = (value.clone(), value.clone());
    let mut doc = Document::new();
    let root=doc.mount(html!{<main><p class={move||if style.get()%2==0 {"bright"}else{""}}>{move||text.get()}</p></main>});
    let mut layout = LayoutTree::new(
        Cascade::new(
            &[],
            &[css!("p {width:40%;height:20px}.bright{background:blue}")],
        ),
        font()?,
    );
    let (mut effect, mut geometry, mut paint) = (vec![], vec![], vec![]);
    for i in 0..65 {
        let start = Instant::now();
        value.set(i);
        black_box(doc.flush());
        let a = ms(start);
        let start = Instant::now();
        layout.update(
            &doc,
            root,
            [500. + (i % 2) as f32 * 100., 300.],
            Interaction::default(),
        )?;
        let b = ms(start);
        let start = Instant::now();
        black_box(layout.display_list(CLEAR, TextRenderMode::Raster));
        if i > 0 {
            effect.push(a);
            geometry.push(b);
            paint.push(ms(start));
        }
    }
    metric("updates.effect_p95_ms", p95(effect));
    metric("updates.style_layout_p95_ms", p95(geometry));
    metric("updates.paint_p95_ms", p95(paint));
    Ok(())
}
fn list() -> Result {
    let face = font()?;
    let before = heap::live();
    let (list, controller) = virtual_list(100_000, 20., 2, |index| html! {<p>{index}</p>})?;
    let mut doc = Document::new();
    let root = doc.mount(list);
    let layout = LayoutTree::new(Cascade::new(&[], &[css!("p {height:20px}")]), face);
    let mut view = InputView::new(doc, root, layout, [360., 400.], TextRenderMode::Raster)?;
    view.bind_virtual_list(root, controller)?;
    let mut samples = vec![];
    let mut peak_nodes = 0;
    let mut peak_bytes = 0;
    for i in 0..64 {
        let start = Instant::now();
        let dy = if i % 8 == 0 { 120_000. } else { 20. };
        view.handle(InputEvent::Scroll {
            position: [2., 2.],
            delta: [0., dy],
        })?;
        black_box(view.scene(CLEAR));
        samples.push(ms(start));
        peak_nodes = peak_nodes.max(view.document.subtree(root).len());
        peak_bytes = peak_bytes.max(heap::live().saturating_sub(before));
    }
    metric("list.scroll_cpu_p95_ms", p95(samples));
    metric("list.max_live_nodes", peak_nodes as f64);
    metric("list.retained_heap_bytes", peak_bytes as f64);
    let mut gpu = silvan::OffscreenRenderer::profiled(&view.scene(CLEAR))?;
    let mut frames = vec![];
    for _ in 0..32 {
        let start = Instant::now();
        view.handle(InputEvent::Scroll {
            position: [2., 2.],
            delta: [0., 20.],
        })?;
        gpu.set_scene(&view.scene(CLEAR))?;
        black_box(gpu.render(360, 400, 1.)?);
        frames.push(ms(start));
    }
    metric("list.scroll_readback_p95_ms", p95(frames));
    Ok(())
}
fn main() -> Result {
    if std::env::args().nth(1).as_deref() == Some("--table-memory") {
        return table::measure();
    }
    #[cfg(feature = "devtools")]
    if std::env::args().nth(1).as_deref() == Some("--qualify-text") {
        return qualify::run();
    }
    let gpu = rendering::static_scene()?;
    let info = gpu.adapter_info();
    println!("meta\tadapter\t{}", info.name);
    println!("meta\tbackend\t{:?}", info.backend);
    println!("meta\tdriver\t{} {}", info.driver, info.driver_info);
    drop(gpu);
    updates()?;
    list()?;
    rendering::canvas()?;
    rendering::text()?;
    Ok(())
}
