use silvan::prelude::*;

pub const TEXT: &str = "Cafe\u{301} at noon — שלום עולם — notes from the afternoon train.";
pub const PAPER: Color = Color([248, 247, 242, 255]);

pub fn fonts() -> silvan::Result<FontRegistry> {
    let inter = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let hebrew = Font::from_bytes(
        include_bytes!("../../assets/fonts/NotoSansHebrew.ttf").to_vec(),
        0,
    )?;
    let mut fonts = FontRegistry::new("Inter", inter);
    fonts.register("Noto Sans Hebrew", 400, FontStyle::Normal, hebrew);
    Ok(fonts)
}

// Keep the passage between the two dashes styled as the text is edited.
fn parts(s: &str) -> (&str, &str, &str) {
    let Some(a) = s.find('—') else {
        return (s, "", "");
    };
    let a = a + '—'.len_utf8();
    let b = s[a..].find('—').map_or(s.len(), |i| a + i);
    (&s[..a], &s[a..b], &s[b..])
}
pub fn component() -> View {
    let value = signal(TEXT.to_owned());
    let (before, accent, after) = (value.clone(), value.clone(), value.clone());
    html! {
        <main><h1>"Paragraph editor"</h1>
            <label for="draft">"Draft"</label>
            <textarea id="draft" value={TEXT} on:input={move |e|value.set(e.value().unwrap_or_default().to_owned())}/>
            <h2>"Preview"</h2>
            <p id="preview">{move ||parts(&before.get()).0.to_owned()}<span class="accent">{move ||parts(&accent.get()).1.to_owned()}</span>{move ||parts(&after.get()).2.to_owned()}</p>
        </main>
    }
}
pub fn app(mode: TextRenderMode, width: u32) -> silvan::Result<App<'static>> {
    Ok(App::new()
        .title("Silvan · Paragraph editor")
        .size(width, 460)
        .clear_color(PAPER)
        .font_registry(fonts()?)
        .text_mode(mode)
        .stylesheet(css_file!("paragraph.css")))
}
