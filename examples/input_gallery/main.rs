use silvan::{
    Cascade, Color, Document, Font, InputEvent, InputView, LayoutTree, Modifiers, TextRenderMode,
    WindowAction, control_stylesheet, css_file, html, run_input_window_with, signal,
};
const SIZE: [u32; 2] = [700, 770];
const PAPER: Color = Color([246, 246, 240, 255]);

fn gallery() -> Result<InputView<'static>, String> {
    let level = signal(String::from("3"));
    let level_label = level.clone();
    let name = signal(String::from("North ridge"));
    let preview_name = name.clone();
    let mut doc = Document::new();
    let root=doc.mount(html!{
        <main id="gallery">
            <header><p class="series">"FIELD NOTEBOOK"</p><h1>"Input gallery"</h1>
                <p>"Record an observation, then open its preview."</p></header>
            <form>
                <div class="pair">
                    <section><label for="site">"Site name"</label>
                        <input id="site" value="North ridge" maxlength="80" on:input={move |e|name.set(e.value().unwrap_or_default().to_owned())}/></section>
                    <section><label for="password">"Demo password"</label>
                        <input id="password" type="password" value="Sample42" placeholder="Sample data only"/></section>
                </div>
                <label for="notes">"Field notes"</label>
                <textarea id="notes" placeholder="What did you notice?"/>
                <div class="pair">
                    <section><label for="habitat">"Habitat"</label><select id="habitat">
                        <option value="forest">"Woodland"</option><option value="wetland">"Wetland"</option><option value="meadow">"Meadow"</option>
                    </select></section>
                    <section><div class="heading"><label for="level">"Confidence"</label><span class="readout">{move ||format!("{} / 5",level_label.get())}</span></div>
                        <input type="range" id="level" min="1" max="5" step="1" value="3" on:input={move |e|level.set(e.value().unwrap_or_default().to_owned())}/></section>
                </div>
                <div class="divider"/>
                <h2>"Visit type"</h2>
                <div class="choices"><input type="radio" name="visit" id="first" checked=""/><label for="first">"First visit"</label>
                    <input type="radio" name="visit" id="repeat"/><label for="repeat">"Return visit"</label></div>
                <div class="choices"><input type="checkbox" id="follow"/><label for="follow">"Flag for follow-up"</label></div>
                <button class="primary" id="preview" command="show-modal" commandfor="details">"Preview observation"</button>
            </form>
            <dialog id="details" aria-label="Observation preview">
                <p class="series">"OBSERVATION PREVIEW"</p><h2>{move ||preview_name.get()}</h2>
                <p>"Close the preview to continue editing this observation."</p>
                <button command="close">"Back to notebook"</button>
            </dialog>
        </main>
    });
    let font = Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let layout = LayoutTree::new(
        Cascade::new(&[control_stylesheet()], &[css_file!("gallery.css")]),
        font,
    );
    InputView::new(
        doc,
        root,
        layout,
        SIZE.map(|n| n as f32),
        TextRenderMode::Raster,
    )
}
fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if !args.is_empty() && args != ["--smoke"] && args != ["--once"] {
        return Err("usage: input_gallery [--once | --smoke]".into());
    }
    let mut stage = 0;
    run_input_window_with(
        "Silvan · Input gallery",
        SIZE,
        gallery()?,
        PAPER,
        move |v| {
            if args == ["--once"] {
                return Ok(WindowAction::Close);
            }
            if args != ["--smoke"] {
                return Ok(WindowAction::Keep);
            }
            match stage {
                0 => {
                    let site = v.document.find_id(v.root, "site").unwrap();
                    v.focus_node(site)?;
                    v.handle(InputEvent::Preedit("é".into(), Some((2, 2))))?;
                    v.handle(InputEvent::Commit("é".into()))?;
                    if v.editor(site).unwrap().value() != "North ridgeé" {
                        return Err("composition did not commit".into());
                    }
                    let button = v.document.find_id(v.root, "preview").unwrap();
                    v.focus_node(button)?;
                    v.handle(InputEvent::Key {
                        key: "Enter".into(),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::default(),
                        text: None,
                    })?;
                    if v.modal().is_none() {
                        return Err("preview did not open".into());
                    }
                }
                1 => {
                    v.handle(InputEvent::Key {
                        key: "Escape".into(),
                        pressed: true,
                        repeat: false,
                        modifiers: Modifiers::default(),
                        text: None,
                    })?;
                    if v.focused() != v.document.find_id(v.root, "preview") {
                        return Err("preview did not return focus".into());
                    }
                }
                _ => return Ok(WindowAction::Close),
            }
            stage += 1;
            Ok(WindowAction::Replace(v.scene(PAPER)))
        },
    )
}
