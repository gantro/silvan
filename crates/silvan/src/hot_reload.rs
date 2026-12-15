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
    use std::{
        cell::RefCell,
        collections::HashMap,
        rc::{Rc, Weak},
        sync::mpsc,
        thread,
        time::{Duration, Instant},
    };

    struct Watched<M: Send + 'static> {
        file: StylesheetFile,
        subscribers: HashMap<u64, WindowHandle<M>>,
    }
    enum Change<M: Send + 'static> {
        Add(u64, StylesheetFile, WindowHandle<M>),
        Remove(u64, PathBuf),
    }

    // One poller while at least one window is watching a sheet. No UI state
    // crosses to the file thread. A later runtime document can start it again.
    struct Worker<M: Send + 'static> {
        tx: Option<mpsc::Sender<Change<M>>>,
        join: Option<thread::JoinHandle<()>>,
        next: std::cell::Cell<u64>,
    }
    impl<M: Send + 'static> Drop for Worker<M> {
        fn drop(&mut self) {
            self.tx.take();
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
    }
    pub(crate) struct Subscription<M: Send + 'static> {
        worker: Rc<Worker<M>>,
        key: u64,
        path: PathBuf,
    }
    impl<M: Send + 'static> Drop for Subscription<M> {
        fn drop(&mut self) {
            let _ = self
                .worker
                .tx
                .as_ref()
                .unwrap()
                .send(Change::Remove(self.key, self.path.clone()));
        }
    }
    pub(crate) type Watches<M> = Rc<WatchList<M>>;
    pub(crate) struct WatchList<M: Send + 'static>(RefCell<Weak<Worker<M>>>);
    impl<M: Send + 'static> Default for WatchList<M> {
        fn default() -> Self {
            Self(Default::default())
        }
    }
    impl<M: Send + 'static> WatchList<M> {
        #[cfg(feature = "devtools")]
        pub fn len(&self) -> usize {
            self.0.borrow().strong_count()
        }
        pub fn subscribe(&self, file: StylesheetFile, handle: WindowHandle<M>) -> Subscription<M> {
            let existing = self.0.borrow().upgrade();
            let worker = existing.unwrap_or_else(|| {
                let (tx, rx) = mpsc::channel();
                let worker = Rc::new(Worker {
                    tx: Some(tx),
                    join: Some(thread::spawn(move || poll(rx))),
                    next: Default::default(),
                });
                *self.0.borrow_mut() = Rc::downgrade(&worker);
                worker
            });
            let key = worker.next.get();
            worker.next.set(key + 1);
            let path = file.path.clone();
            let _ = worker
                .tx
                .as_ref()
                .unwrap()
                .send(Change::Add(key, file, handle));
            Subscription { worker, key, path }
        }
    }
    fn poll<M: Send + 'static>(rx: mpsc::Receiver<Change<M>>) {
        let mut files: HashMap<PathBuf, Watched<M>> = HashMap::new();
        let mut deadline = Instant::now();
        loop {
            if Instant::now() >= deadline {
                for watch in files.values_mut() {
                    if let Some(result) = watch.file.poll() {
                        for h in watch.subscribers.values() {
                            h.send_stylesheet(result.clone());
                        }
                    }
                }
                deadline = Instant::now() + Duration::from_millis(200);
            }
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Ok(Change::Add(key, file, handle)) => {
                    let watch = files.entry(file.path.clone()).or_insert_with(|| Watched {
                        file: StylesheetFile::new(&file.path),
                        subscribers: HashMap::new(),
                    });
                    // Re-read for all subscribers if their initial revisions differ.
                    if watch.subscribers.is_empty() || watch.file.previous == file.previous {
                        watch.file = file;
                    } else {
                        watch.file.previous = None;
                    }
                    watch.subscribers.insert(key, handle);
                }
                Ok(Change::Remove(key, path)) => {
                    if let Some(watch) = files.get_mut(&path) {
                        watch.subscribers.remove(&key);
                        if watch.subscribers.is_empty() {
                            files.remove(&path);
                        }
                    }
                }
            }
        }
    }
}
