use std::{
    path::{Path, PathBuf},
    sync::Arc,
};
use winit::window::Window;

/// The intent associated with a native, single-file picker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDialog {
    Open,
    Save,
    SaveAs,
}

/// Delivered only to the originating window. A drop has the same intent as Open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileSelection {
    pub dialog: FileDialog,
    /// None when the picker was dismissed or could not provide a file.
    pub path: Option<PathBuf>,
}

impl FileSelection {
    /// The native dialog returned no file. The platform may also report this
    /// when it cannot supply a selection. Queue rejection is a separate event.
    pub fn is_cancelled(&self) -> bool {
        self.path.is_none()
    }

    /// Translate a native file drop for a retained or custom window host.
    pub fn from_window_event(event: &winit::event::WindowEvent) -> Option<Self> {
        let winit::event::WindowEvent::DroppedFile(path) = event else {
            return None;
        };
        Some(Self {
            dialog: FileDialog::Open,
            path: Some(path.clone()),
        })
    }
}

pub(crate) fn show(
    owner: Arc<Window>,
    dialog: FileDialog,
    suggested: Option<&Path>,
    complete: impl FnOnce(FileSelection) + Send + 'static,
) {
    let title = match dialog {
        FileDialog::Open => "Open",
        FileDialog::Save => "Save",
        FileDialog::SaveAs => "Save As",
    };
    let mut picker = rfd::AsyncFileDialog::new()
        .set_title(title)
        .set_parent(owner.as_ref());
    if let Some(path) = suggested {
        if let Some(dir) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
            picker = picker.set_directory(dir);
        }
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            picker = picker.set_file_name(name);
        }
    }
    // Construct the native operation on the event thread (AppKit sheet), then wait
    // off-thread. The native parent handle stays valid until the operation ends.
    let finish = move |file: Option<rfd::FileHandle>| {
        complete(FileSelection {
            dialog,
            path: file.map(|f| f.path().to_owned()),
        });
        drop(owner);
    };
    if dialog == FileDialog::Open {
        let result = picker.pick_file();
        std::thread::spawn(move || finish(pollster::block_on(result)));
    } else {
        let result = picker.save_file();
        std::thread::spawn(move || finish(pollster::block_on(result)));
    }
}
