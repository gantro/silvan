//! Combined offscreen substitute for Silvan 0.5.0. Shares only the
//! benchmark producer with the candidate, compiled against the old facade.
mod boxes;
use silvan::{
    App, Color, Font, OffscreenRenderer, Rect, Tree, TreeItem, canvas::*, html, signal, tree,
};
use std::{hint::black_box, time::Instant};
fn main() -> silvan::Result<()> {
    let parts = Tree::new(
        (0..100)
            .map(|i| {
                TreeItem::new(i, format!("Group {i:02}")).with_children(
                    (0..100)
                        .map(|j| {
                            let k = 1000 + i * 100 + j;
                            TreeItem::new(k, format!("Plate {k}"))
                        })
                        .collect(),
                )
            })
            .collect(),
    )?;
    assert!(parts.set_expanded(0, true));
    let sidebar = tree("Parts", &parts);
    let mut registry = ExternalTextures::new();
    let boxes = boxes::Boxes::new(&mut registry);
    let app = App::new().size(1920, 1080).font(Font::from_bytes(
        include_bytes!("InterVariable.ttf").to_vec(),
        0,
    )?);
    let _idle = app
        .clone()
        .mount(|| html! {<main><input value="Assembly B"/></main>})?;
    let mut v=app.mount(||html!{
        <main style="display:flex;width:1920px;height:1080px">
            <aside style="width:480px;height:1080px">
                <button>"Edit"</button><button>"Fit"</button><button>"Undo"</button>
                <div style="height:350px;overflow:auto">child{sidebar}</div>
                <div style="height:630px;overflow:auto">
                    for id in 1..=200 {html!{<div><span>{format!("Distance {id}")}</span><input value="10"/></div>}}
                </div>
            </aside>
            <canvas id="views" width="1440" height="720"/>
        </main>
    })?;
    let mut c = Canvas::new();
    for i in 0..10_000 {
        c.fill_rect(
            Rect::new((i % 100) as f32 * 10., (i / 100) as f32 * 10., 8., 8.),
            Color([83, 159, 183, 255]),
        );
    }
    let grid = c.finish();
    let state = signal((0f64, 60f32));
    let pose = state.clone();
    let target = boxes.surface.id();
    let canvas = v.document.find_id(v.root, "views").unwrap();
    v.document.bind_canvas(canvas, move || {
        let (r, x) = pose.get();
        let mut c = Canvas::new();
        c.clipped(ClipShape::Rect(Rect::new(0., 0., 720., 720.)), |c| {
            c.fill_rect(Rect::new(0., 0., 720., 720.), Color([12, 32, 47, 255]));
            c.draw(
                Affine::translate((100. * r, 40. * r)) * Affine::scale(1. + 0.25 * r),
                grid.clone(),
            );
        });
        c.texture(Rect::new(720., 0., 720., 720.), target);
        c.hairline([720., 360.], [1440., 360.], Color([255; 4]));
        c.hairline([720. + x, 0.], [720. + x, 720.], Color([255; 4]));
        c.fill_rect(
            Rect::new(715. + x, 355., 10., 10.),
            Color([255, 177, 44, 255]),
        );
        c.finish()
    })?;
    v.refresh()?;
    let paper = Color([237, 242, 245, 255]);
    let mut gpu = OffscreenRenderer::profiled_with_textures(&v.scene(paper), &registry)?;
    println!(
        "host\t{:?}\t{}\t{}",
        gpu.adapter_info().backend,
        gpu.adapter_info().name,
        v.document.subtree(v.root).len()
    );
    for scale in [1u32, 2] {
        for i in 0..288 {
            let r = 1. - (2. * (i % 240) as f32 / 240. - 1.).abs();
            let t = Instant::now();
            state.set((f64::from(r), 60. + 600. * r));
            boxes.orbit(0.4 * r, 0.95 + 0.05 * r, (7919 * i + 23) % 10000);
            v.refresh()?;
            black_box(v.accessibility_tree(f64::from(scale)));
            let list = v.scene(paper);
            let cpu = t.elapsed().as_nanos();
            gpu.set_scene(&list)?;
            let frame = gpu.render(1920 * scale, 1080 * scale, scale as f32)?;
            assert_eq!(frame.len(), (1920 * 1080 * 4 * scale * scale) as usize);
            if i >= 32 {
                println!(
                    "sample\t{scale}\t{i}\t{cpu}\t{}\t{}",
                    t.elapsed().as_nanos(),
                    gpu.last_frame.gpu_time.unwrap().as_nanos()
                );
            }
        }
    }
    Ok(())
}
