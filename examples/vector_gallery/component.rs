use silvan::prelude::*;
use silvan::{Image, Outline};
use std::sync::Arc;

pub const PAPER: Color = Color([249, 245, 232, 255]);

pub fn marker() -> Outline {
    svg_file!("marker.svg")
}

pub fn component() -> View {
    html! {
        <main><h1>"Trail markers"</h1>
            <section id="sizes"><img id="small" src="marker" alt="Lake trail marker"/>
                <img id="large" src="marker" alt="Ridge trail marker"/></section>
            <label for="trail">"Trail name"</label>
            <section id="map"><div id="paper"><input id="trail" value="North ridge" aria-label="Trail name"/></div></section>
        </main>
    }
}
pub fn app() -> silvan::Result<App<'static>> {
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let chart = Image::from_rgba8(
        2,
        2,
        vec![
            224, 236, 220, 255, 212, 230, 218, 255, 210, 226, 215, 255, 231, 238, 221, 255,
        ],
    )?;
    Ok(App::new()
        .title("Trail markers")
        .size(460, 330)
        .font(font)
        .clear_color(PAPER)
        .icon("marker", marker())
        .image("chart", Arc::new(chart))
        .stylesheet(css_file!("gallery.css")))
}
