use silvan::prelude::*;
use silvan::{InputView, Property};

fn app() -> silvan::Result<App<'static>> {
    Ok(App::new().size(300, 240).font(Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?))
}
fn ink(view: &InputView<'_>, key: &str) -> Color {
    view.layout
        .style(view.document.find_id(view.root, key).unwrap())
        .unwrap()
        .color()
}

#[test]
fn adjacent_siblings_cross_keyed_fragments_and_ignore_text() -> silvan::Result<()> {
    let keys = signal(vec![1, 2]);
    let show = signal(false);
    let (order, insert) = (keys.clone(), show.clone());
    let rules = css!(
        "input + .note {color:blue} .other + .note {color:green} .note + .note {color:red} .note {color:black}"
    );
    let simple = css!("input + p {color:red} input p {color:red}");
    assert_eq!(
        simple.rules[0].selectors[0].specificity,
        simple.rules[1].selectors[0].specificity
    );
    let mut view = app()?.stylesheet(rules).mount(|| {
        html! {
            <main><input/><span hidden="" style="display:none" class="other"/>
            if insert.get(){html!{<input/>}}
            " "
            for key in order.get(){html!{<p class="note" id={format!("n{key}")}/>}}
            </main>
        }
    })?;
    let original = view.document.find_id(view.root, "n1").unwrap();
    assert_eq!(ink(&view, "n1"), Color([0, 128, 0, 255]));
    assert_eq!(ink(&view, "n2"), Color([255, 0, 0, 255]));
    show.set(true);
    view.refresh()?;
    assert_eq!(ink(&view, "n1"), Color([0, 0, 255, 255]));
    keys.set(vec![3, 1, 2]);
    view.refresh()?;
    assert_eq!(ink(&view, "n3"), Color([0, 0, 255, 255]));
    assert_eq!(ink(&view, "n1"), Color([255, 0, 0, 255]));
    keys.set(vec![2, 1]);
    view.refresh()?;
    assert_eq!(ink(&view, "n2"), Color([0, 0, 255, 255]));
    assert_eq!(ink(&view, "n1"), Color([255, 0, 0, 255]));
    keys.set(vec![1]);
    show.set(false);
    view.refresh()?;
    assert_eq!(ink(&view, "n1"), Color([0, 128, 0, 255]));
    assert_eq!(view.document.find_id(view.root, "n1"), Some(original));
    Ok(())
}

#[test]
fn system_theme_and_override_restyle_each_document_in_place() -> silvan::Result<()> {
    let config = app()?.stylesheet(css!(
        "@media (prefers-color-scheme: dark) and (min-width: 100px) {#field{color:yellow}}"
    ));
    let root = || html! {<main><input id="field" value="draft"/></main>};
    let mut editor = config.clone().mount(root)?;
    let mut preview = config
        .theme_override(Some(ColorScheme::Light))
        .mount(root)?;
    let field = editor.document.find_id(editor.root, "field").unwrap();
    editor.focus_node(field)?;
    let original = ink(&editor, "field");
    for view in [&mut editor, &mut preview] {
        view.layout.set_system_theme(Some(ColorScheme::Dark));
        view.refresh()?;
    }
    assert_eq!(editor.layout.theme(), ColorScheme::Dark);
    assert_eq!(ink(&editor, "field"), Color([255, 255, 0, 255]));
    assert_eq!(preview.layout.system_theme(), Some(ColorScheme::Dark));
    assert_eq!(ink(&preview, "field"), original);
    assert!(!preview.layout.set_theme_override(Some(ColorScheme::Light)));
    assert!(preview.layout.set_theme_override(None));
    preview.refresh()?;
    assert_eq!(ink(&preview, "field"), ink(&editor, "field"));
    editor.layout.set_system_theme(Some(ColorScheme::Light));
    editor.refresh()?;
    assert_eq!(ink(&editor, "field"), original);
    assert_eq!(editor.focused(), Some(field));
    assert_eq!(editor.editor(field).unwrap().value(), "draft");
    assert!(
        editor
            .layout
            .style(field)
            .unwrap()
            .get(&Property::BackgroundColor)
            .is_some()
    );
    Ok(())
}

#[cfg(feature = "hot-reload")]
#[test]
fn edited_css_retains_selection_and_focus_clamps_scroll_and_recovers_from_an_error()
-> silvan::Result<()> {
    use silvan::{InputEvent, Modifiers, StylesheetFile};
    let temp = std::env::temp_dir().join(format!(
        "silvan-css-{}-{}.css",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(silvan::Error::application)?
            .as_nanos()
    ));
    struct Remove(std::path::PathBuf);
    impl Drop for Remove {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }
    let _remove = Remove(temp.clone());
    std::fs::write(
        &temp,
        "#long {height:300px} #field {color:red; font-weight:700}",
    )?;
    let mut live = StylesheetFile::new(&temp);
    let mut view = app()?
        .stylesheet(css!(
            "#scroll{height:40px;overflow:auto} input {width:160px}"
        ))
        .watch_stylesheet(&temp)
        .mount(|| {
            html! {
                <main>
                    <input id="field" value="draft"/>
                    <div id="scroll"><div id="long"/></div>
                </main>
            }
        })?;
    let root = view.root;
    let field = view.document.find_id(root, "field").unwrap();
    let scroll = view.document.find_id(root, "scroll").unwrap();
    view.focus_node(field)?;
    view.handle(InputEvent::Key {
        key: "a".into(),
        pressed: true,
        repeat: false,
        modifiers: Modifiers {
            shortcut: true,
            ..Default::default()
        },
        text: None,
    })?;
    assert!(
        view.layout
            .style(field)
            .unwrap()
            .get(&Property::FontWeight)
            .is_some()
    );
    let r = view.layout.bounds(scroll).unwrap();
    assert!(view.layout.scroll_at([r.x + 1., r.y + 1.], [0., 215.]));
    assert!(view.layout.scroll_offset(scroll).unwrap()[1] > 200.);
    assert_eq!(view.editor(field).unwrap().selected_text(), "draft");
    let _ = live.poll().unwrap()?;
    assert!(live.poll().is_none());
    std::fs::write(&temp, "#long{height:60px} #field{color:blue}")?;
    view.layout.set_live_stylesheet(live.poll().unwrap()?);
    view.refresh()?;
    assert_eq!(view.layout.scroll_offset(scroll), Some([0., 20.]));
    assert!(
        view.layout
            .style(field)
            .unwrap()
            .get(&Property::FontWeight)
            .is_none()
    );
    assert_eq!(ink(&view, "field"), Color([0, 0, 255, 255]));
    std::fs::write(&temp, "/* invalid save */\n#field {bad-property: initial}")?;
    let error = live.poll().unwrap().unwrap_err();
    assert_eq!(error.path(), temp);
    assert!(matches!(error, silvan::StylesheetError::Compile {source,..} if source.line==2));
    assert!(live.poll().is_none());
    assert_eq!(ink(&view, "field"), Color([0, 0, 255, 255]));
    std::fs::write(&temp, "#long{height:60px} #field{color:green}")?;
    view.layout.set_live_stylesheet(live.poll().unwrap()?);
    view.refresh()?;
    assert_eq!(ink(&view, "field"), Color([0, 128, 0, 255]));
    assert_eq!(view.focused(), Some(field));
    assert_eq!(view.document.find_id(root, "field"), Some(field));
    assert_eq!(view.editor(field).unwrap().selected_text(), "draft");
    Ok(())
}
