//! Owned application errors shared across the host, UI and renderer boundaries.
use std::{error::Error as StdError, fmt, io, path::PathBuf, sync::Arc};

pub type BoxError = Box<dyn StdError + Send + Sync>;

#[derive(Debug)]
#[non_exhaustive]
pub enum SetupError {
    InvalidSize,
    MissingFont,
    InvalidFont(&'static str),
    Layout(String),
    Host(BoxError),
    NoWindows,
}

#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ValidationError {
    Configuration(String),
    Value(String),
    Attachment(&'static str),
}

impl fmt::Display for ValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Configuration(s) | Self::Value(s) => s,
            Self::Attachment(s) => s,
        })
    }
}
impl StdError for ValidationError {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CollectionError {
    DuplicateKey(DuplicateKey<u64>),
    UnknownColumn(usize),
    NoColumns,
    InvalidWidth,
    InvalidHeight,
    ExtentOverflow,
    UnknownList,
}
impl fmt::Display for CollectionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::DuplicateKey(conflict) => return conflict.fmt(f),
            Self::UnknownColumn(index) => return write!(f, "unknown table column {index}"),
            Self::NoColumns => "a table requires at least one column",
            Self::InvalidWidth => "table track widths must be finite and positive",
            Self::InvalidHeight => "virtual rows require a positive finite height",
            Self::ExtentOverflow => "collection exceeds layout coordinate range",
            Self::UnknownList => "unknown virtual list",
        })
    }
}
impl StdError for CollectionError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        if let Self::DuplicateKey(e) = self {
            Some(e)
        } else {
            None
        }
    }
}

/// A rejected keyed template slot. Indices and slot numbers are zero-based.
/// The fragment identifies the live loop on update. A failed mount retires its IDs.
/// The source location also identifies loops whose fragment was never published.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyConflict {
    pub fragment: crate::NodeId,
    pub slot: usize,
    pub location: &'static std::panic::Location<'static>,
    pub first_index: usize,
    pub duplicate_index: usize,
}

impl fmt::Display for KeyConflict {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: duplicate key in html! for slot {} at indices {} and {}",
            self.location, self.slot, self.first_index, self.duplicate_index
        )
    }
}
impl StdError for KeyConflict {}

/// A syntax error in a stylesheet, with one-based CSS source coordinates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CssDiagnostic {
    pub line: u32,
    pub column: u32,
    pub message: String,
}
impl fmt::Display for CssDiagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}: {}", self.line, self.column, self.message)
    }
}
impl StdError for CssDiagnostic {}

/// A file error can be shared by every window watching the same file.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum StylesheetError {
    Read {
        path: PathBuf,
        source: Arc<io::Error>,
    },
    Compile {
        path: PathBuf,
        source: CssDiagnostic,
    },
}
impl StylesheetError {
    pub fn path(&self) -> &std::path::Path {
        match self {
            Self::Read { path, .. } | Self::Compile { path, .. } => path,
        }
    }
}
impl fmt::Display for StylesheetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Read { path, source } => write!(f, "{}: {source}", path.display()),
            Self::Compile { path, source } => write!(f, "{}:{source}", path.display()),
        }
    }
}
impl StdError for StylesheetError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(match self {
            Self::Read { source, .. } => source.as_ref(),
            Self::Compile { source, .. } => source,
        })
    }
}

/// Why the host declined an operation. Queue acceptance is separate from delivery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum RequestError {
    Closed,
    LoopExited,
    InvalidSize,
    ForeignWindow,
    PickerBusy,
    WindowUnavailable,
}
impl fmt::Display for RequestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Closed => "window is closed",
            Self::LoopExited => "event loop exited",
            Self::InvalidSize => "window dimensions must be positive",
            Self::ForeignWindow => "window belongs to a different event loop",
            Self::PickerBusy => "a file picker is already open",
            Self::WindowUnavailable => "file picker requires a native window",
        })
    }
}
impl StdError for RequestError {}

/// An error returned to a caller is recoverable unless it escapes the shared event loop.
/// A handler that returns an error ends the group with [Error::Fatal].
#[derive(Debug)]
#[non_exhaustive]
pub enum Error {
    Setup(SetupError),
    Rejected(RequestError),
    Validation(ValidationError),
    Collection(CollectionError),
    KeyConflict(KeyConflict),
    Stylesheet(StylesheetError),
    Css(CssDiagnostic),
    Io {
        path: Option<PathBuf>,
        source: io::Error,
    },
    Input(BoxError),
    Render(BoxError),
    Application(BoxError),
    Fatal(BoxError),
}
impl Error {
    /// Preserve the concrete application error for downcasting via `source()`.
    pub fn application(source: impl Into<BoxError>) -> Self {
        Self::Application(source.into())
    }

    /// Attach the affected file to an I/O error, including its original OS error code.
    pub fn io(path: impl Into<PathBuf>, source: io::Error) -> Self {
        Self::Io {
            path: Some(path.into()),
            source,
        }
    }
}
impl fmt::Display for SetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InvalidSize => "app size must be positive",
            Self::MissingFont => "supply a font with App::font before mounting",
            Self::InvalidFont(message) => message,
            Self::Layout(message) => message,
            Self::Host(source) => {
                return write!(f, "could not initialize the window host: {source}");
            }
            Self::NoWindows => "add at least one window before running",
        })
    }
}
impl StdError for SetupError {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        if let Self::Host(e) = self {
            Some(e.as_ref())
        } else {
            None
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup(e) => e.fmt(f),
            Self::Rejected(e) => e.fmt(f),
            Self::Validation(e) => e.fmt(f),
            Self::Collection(e) => e.fmt(f),
            Self::KeyConflict(e) => e.fmt(f),
            Self::Stylesheet(e) => e.fmt(f),
            Self::Css(e) => e.fmt(f),
            Self::Io {
                path: Some(path),
                source,
            } => write!(f, "{}: {source}", path.display()),
            Self::Io { path: None, source } => source.fmt(f),
            Self::Input(e) => write!(f, "input update failed: {e}"),
            Self::Render(e) => write!(f, "rendering failed: {e}"),
            Self::Application(e) => e.fmt(f),
            Self::Fatal(e) => write!(f, "window event loop terminated: {e}"),
        }
    }
}
impl StdError for Error {
    fn source(&self) -> Option<&(dyn StdError + 'static)> {
        Some(match self {
            Self::Setup(e) => e,
            Self::Rejected(e) => e,
            Self::Validation(e) => e,
            Self::Collection(e) => e,
            Self::KeyConflict(e) => e,
            Self::Stylesheet(e) => e,
            Self::Css(e) => e,
            Self::Io { source, .. } => source,
            Self::Input(e) | Self::Render(e) | Self::Application(e) | Self::Fatal(e) => e.as_ref(),
        })
    }
}

macro_rules! conversions {
    ($($source:ty => $make:expr),+ $(,)?) => {$(
        impl From<$source> for Error {
            fn from(e:$source)->Self { ($make)(e) }
        }
    )+};
}
conversions! {
    SetupError => Self::Setup,
    RequestError => Self::Rejected,
    ValidationError => Self::Validation,
    CollectionError => Self::Collection,
    KeyConflict => Self::KeyConflict,
    DuplicateKey<u64> => |e| Self::Collection(CollectionError::DuplicateKey(e)),
    StylesheetError => Self::Stylesheet,
    CssDiagnostic => Self::Css,
    io::Error => |source| Self::Io {path:None,source},
    String => Self::application,
    &str => |s:&str| Self::application(s.to_owned()),
    BoxError => Self::Application,
}

/// The first conflict found by key validation, in iteration order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DuplicateKey<K> {
    /// The key at its first occurrence.
    pub key: K,
    /// Zero-based position of the original key.
    pub first_index: usize,
    /// Zero-based position of the first repeated key.
    pub duplicate_index: usize,
}

impl<K: fmt::Debug> fmt::Display for DuplicateKey<K> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "duplicate key {:?} at indices {} and {}",
            self.key, self.first_index, self.duplicate_index
        )
    }
}

impl<K: fmt::Debug> std::error::Error for DuplicateKey<K> {}
