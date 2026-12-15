use crate::{Stylesheet, StylesheetError};
use std::{fs, path::PathBuf, sync::Arc};

/// A CSS file whose next distinct contents are compiled once, including after an atomic rename.
pub struct StylesheetFile {
    path: PathBuf,
    previous: Option<Result<String, (std::io::ErrorKind, Option<i32>)>>,
}
impl StylesheetFile {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            previous: None,
        }
    }
    pub(crate) fn open(path: &std::path::Path) -> Result<(Self, Arc<Stylesheet>), StylesheetError> {
        let mut file = Self::new(path);
        let sheet = file.poll().expect("first read always reports a result")?;
        Ok((file, sheet))
    }

    /// None means unchanged. On error the document keeps its previously installed sheet.
    pub fn poll(&mut self) -> Option<Result<Arc<Stylesheet>, StylesheetError>> {
        let css = match fs::read_to_string(&self.path) {
            Ok(css) => css,
            Err(source) => {
                let key = Err((source.kind(), source.raw_os_error()));
                if self.previous.as_ref() == Some(&key) {
                    return None;
                }
                self.previous = Some(key);
                return Some(Err(StylesheetError::Read {
                    path: self.path.clone(),
                    source: Arc::new(source),
                }));
            }
        };
        if matches!(&self.previous, Some(Ok(previous)) if *previous == css) {
            return None;
        }
        let result =
            crate::compile_css(&css)
                .map(Arc::new)
                .map_err(|source| StylesheetError::Compile {
                    path: self.path.clone(),
                    source,
                });
        self.previous = Some(Ok(css));
        Some(result)
    }
}

#[cfg(feature = "desktop")]
pub(crate) use native::Watches;
#[cfg(feature = "desktop")]
mod native {
    use super::*;
    use crate::WindowHandle;
    use std::{collections::HashMap, sync::mpsc, time::Duration};

    struct Watched<M: Send + 'static> {
        file: StylesheetFile,
        subscribers: Vec<WindowHandle<M>>,
    }
    pub(crate) struct Watches<M: Send + 'static>(HashMap<PathBuf, Watched<M>>);
    impl<M: Send + 'static> Default for Watches<M> {
        fn default() -> Self {
            Self(HashMap::new())
        }
    }
    impl<M: Send + 'static> Watches<M> {
        pub fn subscribe(&mut self, file: StylesheetFile, handle: WindowHandle<M>) {
            let watch = self.0.entry(file.path.clone()).or_insert_with(|| Watched {
                file: StylesheetFile::new(&file.path),
                subscribers: Vec::new(),
            });
            // Different revisions can be opened before the loop starts. Force one
            // read for all subscribers in that case, even if the file reverts.
            if watch.subscribers.is_empty() || watch.file.previous == file.previous {
                watch.file = file;
            } else {
                watch.file.previous = None;
            }
            watch.subscribers.push(handle);
        }
        pub fn run<R>(mut self, run: impl FnOnce() -> R) -> R {
            if self.0.is_empty() {
                return run();
            }
            std::thread::scope(|scope| {
                let (stop, stopped) = mpsc::channel::<()>();
                scope.spawn(move || {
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
