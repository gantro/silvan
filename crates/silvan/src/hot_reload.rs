use crate::Stylesheet;
use std::{fs, path::PathBuf, sync::Arc};

/// A CSS file whose next distinct contents are compiled once, including after an atomic rename.
pub struct StylesheetFile {
    path: PathBuf,
    previous: Option<Result<String, String>>,
}
impl StylesheetFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            previous: None,
        }
    }
    /// None means unchanged. On error the document keeps its previously installed sheet.
    pub fn poll(&mut self) -> Option<Result<Arc<Stylesheet>, String>> {
        let contents = fs::read_to_string(&self.path).map_err(|e| e.to_string());
        if self.previous.as_ref() == Some(&contents) {
            return None;
        }
        let result = match &contents {
            Ok(css) => crate::compile_css(css).map(Arc::new),
            Err(err) => Err(err.clone()),
        }
        .map_err(|e| format!("{}:{e}", self.path.display()));
        self.previous = Some(contents);
        Some(result)
    }
}

#[cfg(feature = "desktop")]
pub(crate) use native::Watches;
#[cfg(feature = "desktop")]
mod native {
    use super::*;
    use crate::WindowHandle;
    use std::{collections::HashMap, path::Path, sync::mpsc, time::Duration};

    struct Watched<M: Send + 'static> {
        file: StylesheetFile,
        initial: Result<Arc<Stylesheet>, String>,
        subscribers: Vec<WindowHandle<M>>,
    }
    pub(crate) struct Watches<M: Send + 'static>(HashMap<PathBuf, Watched<M>>);
    impl<M: Send + 'static> Default for Watches<M> {
        fn default() -> Self {
            Self(HashMap::new())
        }
    }
    impl<M: Send + 'static> Watches<M> {
        pub fn initial(&mut self, path: &Path) -> Option<Arc<Stylesheet>> {
            self.0
                .entry(path.to_owned())
                .or_insert_with(|| {
                    let mut file = StylesheetFile::new(path);
                    let initial = file.poll().expect("first read always reports a result");
                    Watched {
                        file,
                        initial,
                        subscribers: vec![],
                    }
                })
                .initial
                .as_ref()
                .ok()
                .cloned()
        }
        pub fn subscribe(&mut self, path: &Path, handle: WindowHandle<M>) {
            self.0.get_mut(path).unwrap().subscribers.push(handle);
        }
        pub fn run<R>(mut self, run: impl FnOnce() -> R) -> R {
            if self.0.is_empty() {
                return run();
            }
            std::thread::scope(|scope| {
                let (stop, stopped) = mpsc::channel::<()>();
                scope.spawn(move || {
                    for w in self.0.values() {
                        if let Err(e) = &w.initial {
                            eprintln!("{e}");
                            for h in &w.subscribers {
                                h.send_stylesheet(Err(e.clone()));
                            }
                        }
                    }
                    loop {
                        self.0.retain(|_, w| {
                            w.subscribers.retain(WindowHandle::is_open);
                            if w.subscribers.is_empty() {
                                return false;
                            }
                            if let Some(result) = w.file.poll() {
                                if let Err(e) = &result {
                                    eprintln!("{e}");
                                }
                                for h in &w.subscribers {
                                    h.send_stylesheet(result.clone());
                                }
                            }
                            true
                        });
                        if self.0.is_empty()
                            || !matches!(
                                stopped.recv_timeout(Duration::from_millis(200)),
                                Err(mpsc::RecvTimeoutError::Timeout)
                            )
                        {
                            break;
                        }
                    }
                });
                let result = run();
                drop(stop);
                result
            })
        }
    }
}
