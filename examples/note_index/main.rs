mod component;
use silvan::prelude::*;
fn main() -> silvan::Result<()> {
    let (index, _table) = component::note_index(component::NoteIndexProps { count: 100_000 })?;
    App::new()
        .title("Field note index")
        .size(530, 420)
        .font(Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?)
        .stylesheet(component::stylesheet())
        .run(|| index)
}
