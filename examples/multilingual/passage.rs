use silvan::prelude::*;

pub const TEXT: &str = "Cafe\u{301} at noon — שלום עולם — notes from the afternoon train.";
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
