use silvan::prelude::*;

pub const PAPER: Color = Color([247, 247, 239, 255]);

pub fn app() -> silvan::Result<App<'static>> {
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    Ok(App::new()
        .title("Silvan · Counter")
        .size(360, 260)
        .font(font)
        .clear_color(PAPER)
        .stylesheet(css_file!("counter.css")))
}

pub fn counter() -> View {
    let count = signal(0_u64);
    let displayed = count.clone();
    html_file!(
        "counter.html",
        value = move || displayed.get(),
        increment = move |_| count.update(|n| *n += 1),
    )
}
