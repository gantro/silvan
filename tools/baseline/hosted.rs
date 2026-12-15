//! Run on the main thread. Deliberately end a real event loop with an application error.
use silvan::{Error, RequestError, SendError, StylesheetError, prelude::*};
use std::{error::Error as _, fs};

fn fail_with_source() -> silvan::Result<()> {
    Err(Error::application("bad".parse::<u32>().unwrap_err()))
}

fn main() -> silvan::Result<()> {
    let path = std::env::current_dir()?.join("watched.css");
    let font = Font::from_bytes(include_bytes!("assets/fonts/InterVariable.ttf").to_vec(), 0)?;
    let app = App::new().font(font).watch_stylesheet(&path);
    let mut windows = app.clone().windows::<String>()?;
    for missing in [true, false] {
        if !missing {
            fs::write(&path, "/* edit */\nmain { bad-property: 1px }")?;
        }
        let manual = app
            .clone()
            .mount(|| panic!("invalid stylesheet mounted"))
            .err()
            .unwrap();
        let hosted = windows
            .open(
                |a| a,
                || panic!("invalid stylesheet opened"),
                |_, _, _| unreachable!(),
            )
            .err()
            .unwrap();
        for error in [manual, hosted] {
            match error {
                Error::Stylesheet(StylesheetError::Read { path: p, source }) if missing => {
                    assert_eq!(p, path);
                    assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
                }
                Error::Stylesheet(StylesheetError::Compile { path: p, source }) if !missing => {
                    assert_eq!(p, path);
                    assert_eq!(source.line, 2);
                    assert!(source.column > 1);
                }
                other => return Err(other),
            }
        }
    }
    fs::write(&path, "main {color: green}")?;
    let handle = windows.open(
        |a| a,
        || html! {<main>"Callback contract"</main>},
        |event, _, _| {
            if matches!(event, InputWindowEvent::Presented) {
                fail_with_source()?;
            }
            Ok(WindowAction::Keep)
        },
    )?;
    assert_eq!(
        handle.request_resize([0, 64]),
        Err(RequestError::InvalidSize)
    );
    fs::write(&path, "main {invalid: red}")?;
    assert!(matches!(
        windows.open(|a| a, || panic!(), |_, _, _| unreachable!()),
        Err(Error::Stylesheet(StylesheetError::Compile { .. }))
    ));
    fs::write(&path, "main {color: green}")?;
    let Err(Error::Fatal(cause)) = windows.run() else {
        panic!("missing fatal callback")
    };
    let app_error = cause.downcast_ref::<Error>().unwrap();
    assert!(app_error.source().unwrap().is::<std::num::ParseIntError>());
    assert_eq!(
        handle.try_send("draft".into()),
        Err(SendError::Closed("draft".into()))
    );
    println!("Verified strict startup, retry, fatal source chain and rejected message ownership.");
    Ok(())
}
