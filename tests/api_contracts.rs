use silvan::{prelude::*, *};
use std::{cell::Cell, error::Error as _, rc::Rc};

#[test]
fn one_event_vocabulary_and_removable_subscriptions() {
    let mut doc = Document::new();
    let calls = Rc::new(Cell::new(0));
    let read = calls.clone();
    let inline = doc.mount(html! {
        <main on:custom-save={move |e| {read.set(read.get()+1); e.prevent_default();}}
              on:keydown={|e| e.stop_propagation()}/>
    });
    let read = calls.clone();
    let file = doc.mount(html_file!(
        "fixtures/custom_event.html",
        save = move |e| {
            read.set(read.get() + 1);
            e.prevent_default();
        },
        key = |e| e.stop_propagation(),
    ));
    let save = EventName::custom("custom-save").unwrap();
    assert!(EventName::custom("click").is_none());
    assert!(EventName::custom("custom-").is_none());
    assert!(!doc.listen(file, "keydwon", false, |_| panic!()));
    for id in [inline, file] {
        let read = calls.clone();
        let token = doc
            .add_listener(id, save, ListenerPhase::Capture, move |e| {
                assert_eq!(e.phase, Phase::Target);
                read.set(read.get() + 10);
            })
            .unwrap();
        assert_eq!(
            doc.dispatch_outcome(id, save, EventData::None),
            Some(DispatchOutcome {
                default_prevented: true,
                propagation_stopped: false,
            })
        );
        assert!(doc.remove_listener(token));
        assert!(!doc.remove_listener(token));
        assert!(!doc.dispatch(id, save, EventData::None));
        assert_eq!(
            doc.dispatch_outcome(id, EventName::KEY_DOWN, EventData::None),
            Some(DispatchOutcome {
                default_prevented: false,
                propagation_stopped: true
            })
        );
        let token = doc
            .add_listener(id, EventName::CLICK, ListenerPhase::Bubble, |_| {})
            .unwrap();
        assert!(doc.unmount(id));
        assert!(!doc.remove_listener(token));
        assert_eq!(doc.dispatch_outcome(id, save, EventData::None), None);
    }
    assert_eq!(calls.get(), 24);
}

#[test]
fn match_failures_without_display_text() {
    assert!(matches!(
        App::new().mount(|| html! {<main/>}),
        Err(Error::Setup(SetupError::MissingFont))
    ));
    assert!(matches!(
        App::new().size(0, 20).mount(|| html! {<main/>}),
        Err(Error::Setup(SetupError::InvalidSize))
    ));
    assert!(matches!(
        Font::from_bytes(vec![], 0),
        Err(SetupError::InvalidFont(_))
    ));
    let date = ValidatedInput::date("2024-02-29", None, None).unwrap();
    assert!(matches!(
        date.set_value("2025-02-29"),
        Err(ValidationError::Value(_))
    ));
    assert_eq!(date.value(), "2024-02-29");
    let err: Error = validate_keys([45u64, 11, 45]).unwrap_err().into();
    assert!(matches!(
        err,
        Error::Collection(CollectionError::DuplicateKey(DuplicateKey {
            key: 45,
            first_index: 0,
            duplicate_index: 2
        }))
    ));
    let io = std::io::Error::from(std::io::ErrorKind::PermissionDenied);
    let err = Error::io("draft.txt", io);
    assert!(matches!(&err,Error::Io{path:Some(path),..} if path.ends_with("draft.txt")));
    assert_eq!(
        err.source()
            .unwrap()
            .downcast_ref::<std::io::Error>()
            .unwrap()
            .kind(),
        std::io::ErrorKind::PermissionDenied
    );
    let err = Error::application("invalid".parse::<u32>().unwrap_err());
    assert!(err.source().unwrap().is::<std::num::ParseIntError>());
}

#[test]
fn redraw_is_a_separate_decision() -> silvan::Result<()> {
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let mut view = App::new().font(font).mount(|| html! {<input/>})?;
    assert_eq!(
        view.handle_outcome(InputEvent::Scroll {
            position: [-10., -10.],
            delta: [0., 40.]
        })?,
        Redraw::Unchanged
    );
    view.focus_node(view.root)?;
    assert_eq!(
        view.handle_outcome(InputEvent::Commit("a".into()))?,
        Redraw::Requested
    );
    Ok(())
}

#[cfg(feature = "desktop")]
#[test]
fn cancelled_picker_is_a_successful_response_without_a_path() {
    let reply = FileSelection {
        dialog: FileDialog::Open,
        path: None,
    };
    assert!(reply.is_cancelled());
}

#[cfg(feature = "hot-reload")]
#[test]
fn strict_startup_preserves_io_and_css_context_and_allows_retry() -> silvan::Result<()> {
    let temp = tempfile::tempdir()?;
    let path = temp.path().join("draft.css");
    let font = Font::from_bytes(
        include_bytes!("../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?;
    let app = App::new().font(font).watch_stylesheet(&path);
    let mut file = StylesheetFile::new(&path);
    let manual = file.poll().unwrap().unwrap_err();
    assert!(
        matches!(manual,StylesheetError::Read{ref source,..} if source.kind()==std::io::ErrorKind::NotFound)
    );
    assert!(file.poll().is_none());
    assert!(
        matches!(app.clone().mount(|| panic!("invalid CSS must fail before mount")),
        Err(Error::Stylesheet(StylesheetError::Read{source,..})) if source.kind()==std::io::ErrorKind::NotFound)
    );
    std::fs::write(&path, "/* revision */\nmain { unknown: red }")?;
    let manual = file.poll().unwrap().unwrap_err();
    assert_eq!(manual.path(), path);
    let Err(Error::Stylesheet(StylesheetError::Compile {
        path: actual,
        source,
    })) = app
        .clone()
        .mount(|| panic!("invalid CSS must fail before mount"))
    else {
        panic!("expected CSS error")
    };
    assert_eq!(path, actual);
    assert_eq!(source.line, 2);
    assert!(source.column > 1);
    assert_eq!(
        manual.source().unwrap().downcast_ref::<CssDiagnostic>(),
        Some(&source)
    );
    std::fs::write(&path, "main { color: red }")?;
    assert_eq!(file.poll().unwrap()?.rules.len(), 1);
    app.mount(|| html! {<main/>})?;
    Ok(())
}

struct Leaf;
impl CustomElement for Leaf {
    fn measure(&self, _: MeasureConstraints) -> [f32; 2] {
        [12., 12.]
    }
    fn paint(&self, _: [f32; 2], _: &mut Vec<PaintCommand>) {}
}

#[test]
fn custom_leaves_compose_in_inline_and_file_views_and_refuse_ownership_conflicts()
-> silvan::Result<()> {
    let field = ValidatedInput::number(1., None, None, 1.)?;
    let invalid = [
        html! {<div>"content"</div>},
        html! {<div>child { html! {<span/>} }</div>},
        html! {<div/>}.with_custom_element(Leaf)?,
        html! {<input/>}.with_validation(&field)?,
        html! {<input value={"draft"}/>},
        html_file!(
            "counter/panel.html",
            mode = "compact",
            child = "Name",
            panel = html! {<span/>}
        ),
    ];
    for view in invalid {
        assert!(matches!(
            view.with_custom_element(Leaf),
            Err(ValidationError::Attachment(_))
        ));
    }
    let inline = html! {<span id="inline"/>}.with_custom_element(Leaf)?;
    let file = html_file!("fixtures/leaf.html", label = "File leaf").with_custom_element(Leaf)?;
    let panel = html_file!(
        "counter/panel.html",
        mode = "compact",
        child = "Name",
        panel = file
    );
    let mut doc = Document::new();
    let root = doc.try_mount(html! {<main>child { inline } child { panel }</main>})?;
    assert!(doc.find_id(root, "inline").is_some());
    let file = doc.find_id(root, "file").unwrap();
    assert_eq!(
        doc.node(file).unwrap().attribute("aria-label"),
        Some("File leaf")
    );
    assert!(doc.unmount(root));
    Ok(())
}

#[test]
fn layers_repeat_only_when_nonempty() {
    assert!(Value::Layers(vec![]).layer(usize::MAX).is_none());
    let image = Value::Image("first".into());
    let second = Value::Image("second".into());
    assert_eq!(image.layer(17), Some(&image));
    let both = Value::Layers(vec![image.clone(), second.clone()]);
    assert_eq!(both.layer(2), Some(&image));
    assert_eq!(both.layer(3), Some(&second));
}
