#[cfg(all(windows, feature = "accessibility"))]
mod apartment;

use crate::{
    FileDialog, FileSelection, FrameLatency, SceneEvent, WindowAction,
    input::DesktopInput,
    scheduler::{FrameScheduler, Sample, Wake},
};
use silvan_core::{
    Color, ColorScheme, Error, InputView, RequestError, SetupError, StylesheetError,
};
use silvan_wgpu::{DisplayList, ExternalTextures, FrameStatus, RenderError, SurfaceRenderer, wgpu};
use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::{Rc, Weak},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use winit::{
    application::ApplicationHandler,
    dpi::{LogicalPosition, LogicalSize, PhysicalPosition, PhysicalSize},
    event::WindowEvent,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy},
    window::{Theme, Window, WindowId},
};

/// The rejected payload is returned to the sending worker.
#[derive(Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum SendError<M> {
    Closed(M),
    LoopExited(M),
}
impl<M> std::fmt::Display for SendError<M> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Closed(_) => "window is closed",
            Self::LoopExited(_) => "event loop exited",
        })
    }
}
impl<M: std::fmt::Debug> std::error::Error for SendError<M> {}

/// All callbacks run on the owning document's UI thread.
#[non_exhaustive]
pub enum InputWindowEvent<M> {
    /// The native window and its system theme are available.
    Opened,
    Message(M),
    /// The previous keyed branch is still live. Correct its signal and request Refresh.
    UpdateRejected(silvan_core::KeyConflict),
    /// An embedded target did not fit this device. Resize its handle and retry.
    SurfaceRejected(silvan_wgpu::SurfaceSizeError),
    /// A producer failed or was retired. Remove or replace the ID and refresh.
    TextureRejected(silvan_wgpu::TextureError),
    File(FileSelection),
    /// The host declined a queued picker request before showing a dialog.
    FileRejected {
        dialog: FileDialog,
        reason: RequestError,
    },
    /// Read system_theme() and theme() on the layout for the preference and effective scheme.
    ThemeChanged,
    Presented,
    /// Emitted only by an enabled stylesheet watcher.
    StylesheetReloaded,
    /// A later edit failed. The previous stylesheet remains installed.
    StylesheetError(StylesheetError),
}

enum Command<M> {
    Message(M),
    Pick(FileDialog, Option<std::path::PathBuf>),
    Picked(FileSelection),
    RequestClose,
    Close,
    Resize([u32; 2]),
    Theme(Option<ColorScheme>),
    RecreateDevice,
    #[cfg(feature = "devtools")]
    Drain,
    #[cfg(feature = "hot-reload")]
    Stylesheet(Result<Arc<silvan_core::Stylesheet>, StylesheetError>),
}

/// Last successful presentation for this logical window, including native exposes.
#[cfg(feature = "devtools")]
#[derive(Clone, Debug)]
pub struct Presentation {
    /// Scheduler state at the start of the draw, before the request was consumed.
    pub redraw: crate::RedrawState,
    pub profile: silvan_wgpu::SurfaceProfile,
    pub draw_started: Instant,
    /// Synchronizing producers and preparing the display list for the device.
    pub prepare: std::time::Duration,
    pub refresh_millihertz: Option<u32>,
    pub frames: u64,
    pub at: Instant,
    pub adapter: Arc<wgpu::AdapterInfo>,
    pub scale: f64,
    pub physical_size: [u32; 2],
}
enum Event<M> {
    Open,
    #[cfg(all(windows, feature = "accessibility"))]
    DropFile(u64, std::path::PathBuf),
    Command(u64, Command<M>),
    Lost(u64),
    TexturesChanged(Arc<AtomicBool>),
    #[cfg(target_os = "linux")]
    SystemTheme(Option<ColorScheme>),
    #[cfg(feature = "accessibility")]
    Accessibility(accesskit_winit::Event),
}
#[cfg(feature = "accessibility")]
impl<M> From<accesskit_winit::Event> for Event<M> {
    fn from(event: accesskit_winit::Event) -> Self {
        Self::Accessibility(event)
    }
}

/// Observed logical client size and outer origin. Compositors can hide the origin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WindowPlacement {
    pub origin: Option<[f32; 2]>,
    pub size: [f32; 2],
    pub scale: f64,
    /// Full current display. Hosts may supply a smaller usable work area.
    pub monitor: Option<silvan_core::dock::WorkArea>,
}
impl WindowPlacement {
    /// Initial logical desktop bounds for a tool detached from a panel in
    /// window coordinates. Matching outer offsets align the two client areas
    /// when both windows have the same decorations. Docking clamps the result.
    pub fn floating_bounds(self, source: silvan_core::Rect, size: [f32; 2]) -> silvan_core::Rect {
        let [x, y] = self
            .origin
            .unwrap_or_else(|| self.monitor.map_or([0.; 2], |m| [m.bounds.x, m.bounds.y]));
        silvan_core::Rect::new(x + source.x, y + source.y, size[0], size[1])
    }

    fn read(window: &Window) -> Self {
        let scale = window.scale_factor();
        let monitor = window.current_monitor().map(|m| {
            let scale = m.scale_factor();
            let p = m.position().to_logical::<f32>(scale);
            let size = m.size().to_logical::<f32>(scale);
            let id = m
                .name()
                .unwrap_or_default()
                .bytes()
                .fold(0u64, |n, b| n.wrapping_mul(131).wrapping_add(b as u64));
            silvan_core::dock::WorkArea {
                monitor: id,
                scale,
                bounds: silvan_core::Rect::new(p.x, p.y, size.width, size.height),
            }
        });
        Self {
            origin: window
                .outer_position()
                .ok()
                .map(|p| p.to_logical::<f32>(scale).into()),
            size: window.inner_size().to_logical::<f32>(scale).into(),
            scale,
            monitor,
        }
    }
}

fn panel_position([x, y]: [f32; 2], scale: f64) -> PhysicalPosition<i32> {
    LogicalPosition::new(x, y).to_physical(scale)
}

// Dock bounds describe the client size. Constrain the actual decorated
// window as well, including on displays to the left or above the primary.
fn fit_panel(
    target: PhysicalPosition<i32>,
    outer: PhysicalSize<u32>,
    origin: PhysicalPosition<i32>,
    screen: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    let axis = |n: i32, start: i32, available: u32, size: u32| {
        n.clamp(
            start,
            start.saturating_add_unsigned(available.saturating_sub(size)),
        )
    };
    PhysicalPosition::new(
        axis(target.x, origin.x, screen.width, outer.width),
        axis(target.y, origin.y, screen.height, outer.height),
    )
}

/// A thread-safe address for one logical window. Closing the window retires its address.
pub struct WindowHandle<M: Send + 'static> {
    #[cfg(feature = "devtools")]
    redraw: Arc<std::sync::Mutex<crate::RedrawState>>,
    #[cfg(feature = "devtools")]
    drained: Arc<std::sync::Mutex<Option<silvan_wgpu::DeviceSnapshot>>>,
    placement: Arc<std::sync::Mutex<Option<WindowPlacement>>>,
    key: u64,
    group: Arc<()>,
    open: Arc<AtomicBool>,
    proxy: EventLoopProxy<Event<M>>,
    #[cfg(feature = "devtools")]
    presentation: Arc<std::sync::Mutex<Option<Presentation>>>,
}
impl<M: Send + 'static> Clone for WindowHandle<M> {
    fn clone(&self) -> Self {
        Self {
            #[cfg(feature = "devtools")]
            redraw: self.redraw.clone(),
            placement: self.placement.clone(),
            #[cfg(feature = "devtools")]
            drained: self.drained.clone(),
            key: self.key,
            group: self.group.clone(),
            open: self.open.clone(),
            proxy: self.proxy.clone(),
            #[cfg(feature = "devtools")]
            presentation: self.presentation.clone(),
        }
    }
}
impl<M: Send + 'static> WindowHandle<M> {
    pub fn placement(&self) -> Option<WindowPlacement> {
        *self.placement.lock().unwrap()
    }
    pub fn is_open(&self) -> bool {
        self.open.load(Ordering::Acquire)
    }
    fn command(&self, cmd: Command<M>) -> bool {
        self.enqueue(cmd).is_ok()
    }
    fn enqueue(&self, cmd: Command<M>) -> Result<(), RequestError> {
        if !self.is_open() {
            return Err(RequestError::Closed);
        }
        self.proxy
            .send_event(Event::Command(self.key, cmd))
            .map_err(|_| RequestError::LoopExited)
    }
    /// True means queued. Delivery checks the window address again on the UI thread.
    pub fn send(&self, message: M) -> bool {
        self.try_send(message).is_ok()
    }
    /// Queue a message or return ownership on rejection. A successful enqueue
    /// is not an acknowledgement. The window can retire before delivery.
    pub fn try_send(&self, message: M) -> Result<(), SendError<M>> {
        if !self.is_open() {
            return Err(SendError::Closed(message));
        }
        self.proxy
            .send_event(Event::Command(self.key, Command::Message(message)))
            .map_err(|e| match e.0 {
                Event::Command(_, Command::Message(m)) => SendError::LoopExited(m),
                _ => unreachable!("proxy returned a different event"),
            })
    }
    /// Queue a picker owned by this window. At most one picker is shown per window.
    pub fn pick_file(&self, dialog: FileDialog, suggested: Option<std::path::PathBuf>) -> bool {
        self.request_file(dialog, suggested).is_ok()
    }
    /// Queue a picker. The host replies with File or FileRejected if the window survives.
    pub fn request_file(
        &self,
        dialog: FileDialog,
        suggested: Option<std::path::PathBuf>,
    ) -> Result<(), RequestError> {
        self.enqueue(Command::Pick(dialog, suggested))
    }
    /// Queue the same close request as the native title bar. The application
    /// can defer or reject it. Without an interceptor the window closes.
    pub fn request_close(&self) -> Result<(), RequestError> {
        self.enqueue(Command::RequestClose)
    }
    /// Queue an approved close, bypassing the close-request handler.
    pub fn complete_close(&self) -> Result<(), RequestError> {
        self.enqueue(Command::Close)
    }
    /// Compatibility shortcut for a direct, already approved close.
    pub fn close(&self) -> bool {
        self.complete_close().is_ok()
    }
    /// Request a native content size in logical pixels. The compositor decides the actual size.
    pub fn request_inner_size(&self, size: [u32; 2]) -> bool {
        self.request_resize(size).is_ok()
    }
    /// Request a logical size, reporting invalid dimensions and retired addresses.
    pub fn request_resize(&self, size: [u32; 2]) -> Result<(), RequestError> {
        if size.contains(&0) {
            return Err(RequestError::InvalidSize);
        }
        self.enqueue(Command::Resize(size))
    }
    #[cfg(feature = "devtools")]
    pub fn last_presentation(&self) -> Option<Presentation> {
        self.presentation.lock().unwrap().clone()
    }
    pub fn set_theme_override(&self, theme: Option<ColorScheme>) -> bool {
        self.command(Command::Theme(theme))
    }
    /// Rebuild the wgpu device and all surfaces that currently share it.
    /// Controlled DX12 rebuilds can reuse the healthy native command queue.
    pub fn recreate_device(&self) -> bool {
        self.command(Command::RecreateDevice)
    }
    /// Finish GPU work, including timestamp callbacks, before the next message.
    #[cfg(feature = "devtools")]
    pub fn drain_gpu(&self) -> bool {
        self.command(Command::Drain)
    }
    /// Snapshot from the most recently completed drain on this window.
    #[cfg(feature = "devtools")]
    pub fn drained_device(&self) -> Option<silvan_wgpu::DeviceSnapshot> {
        *self.drained.lock().unwrap()
    }
    /// Scheduler state immediately before the most recent application message.
    #[cfg(feature = "devtools")]
    pub fn redraw_state(&self) -> crate::RedrawState {
        *self.redraw.lock().unwrap()
    }
    #[cfg(feature = "hot-reload")]
    pub fn send_stylesheet(
        &self,
        sheet: Result<Arc<silvan_core::Stylesheet>, StylesheetError>,
    ) -> bool {
        self.command(Command::Stylesheet(sheet))
    }
}

type Handler<'a, M> = Box<
    dyn FnMut(
            InputWindowEvent<M>,
            &mut InputView<'a>,
            &WindowHandle<M>,
        ) -> Result<WindowAction, Error>
        + 'a,
>;
/// Late transfer from a live owner to a fully initialized staging window.
pub type Handoff<'a> = dyn Fn(&mut InputView<'a>, &mut InputView<'a>) -> Result<(), Error> + 'a;
/// A mounted document awaiting its own native window.
pub struct WindowSpec<'a, M: Send + 'static> {
    floating: bool,
    replay_scale: Option<f64>,
    position: Option<[f32; 2]>,
    handoff: Option<Rc<Handoff<'a>>>,
    title: String,
    size: [u32; 2],
    view: InputView<'a>,
    clear: Option<Color>,
    handler: Handler<'a, M>,
    latency: FrameLatency,
    close_request: Option<Box<dyn FnMut() -> M + 'a>>,
}
impl<'a, M: Send + 'static> WindowSpec<'a, M> {
    pub fn new(
        title: String,
        size: [u32; 2],
        view: InputView<'a>,
        clear: Option<Color>,
        handler: impl FnMut(
            InputWindowEvent<M>,
            &mut InputView<'a>,
            &WindowHandle<M>,
        ) -> Result<WindowAction, Error>
        + 'a,
    ) -> Self {
        Self {
            title,
            floating: false,
            replay_scale: None,
            position: None,
            handoff: None,
            size,
            view,
            clear,
            handler: Box::new(handler),
            latency: FrameLatency::default(),
            close_request: None,
        }
    }
    #[cfg(feature = "devtools")]
    pub fn profile_replay(mut self, scale: f64) -> Result<Self, Error> {
        if !scale.is_finite()
            || scale <= 0.
            || self
                .size
                .iter()
                .any(|&n| !(1.0..=u32::MAX as f64).contains(&(f64::from(n) * scale)))
        {
            return Err("Invalid desktop replay scale".into());
        }
        self.replay_scale = Some(scale);
        Ok(self)
    }
    pub fn frame_latency(mut self, latency: FrameLatency) -> Self {
        self.latency = latency;
        self
    }
    pub fn position(mut self, position: Option<[f32; 2]>) -> Self {
        self.position = position.filter(|p| p.iter().all(|n| n.is_finite()));
        self
    }
    pub fn handoff(mut self, transfer: Rc<Handoff<'a>>) -> Self {
        self.handoff = Some(transfer);
        self
    }
    /// Use the requesting window as a floating panel's native owner where supported.
    pub fn floating_panel(mut self) -> Self {
        self.floating = true;
        self
    }
    pub fn on_close_requested(mut self, message: impl FnMut() -> M + 'a) -> Self {
        self.close_request = Some(Box::new(message));
        self
    }
}

/// The native window was opened, the request was cancelled (Ok(None)), or
/// setup failed. Successful creation precedes the first presentation.
pub type OpenResult<M> = Result<Option<WindowHandle<M>>, Error>;

/// A UI-thread ticket. Dropping it leaves the request in the queue.
pub struct OpenRequest(Weak<Cell<bool>>);
impl OpenRequest {
    /// Withdraw a request before construction starts. Only the first call wins.
    pub fn cancel(&self) -> bool {
        self.0
            .upgrade()
            .is_some_and(|pending| pending.replace(false))
    }
}
struct PendingOpen<'a, M: Send + 'static> {
    owner: WindowHandle<M>,
    pending: Rc<Cell<bool>>,
    make: Box<dyn FnOnce() -> Result<WindowSpec<'a, M>, Error> + 'a>,
    reply: Box<dyn FnOnce(OpenResult<M>) -> M + 'a>,
}
type Pending<'a, M> = RefCell<VecDeque<PendingOpen<'a, M>>>;

/// Only a wakeup crosses the native proxy. Factories can capture borrowed
/// styles and single-threaded signals without making worker handles !Send.
pub struct WindowQueue<'a, M: Send + 'static> {
    pending: Weak<Pending<'a, M>>,
    group: Arc<()>,
    #[cfg(feature = "devtools")]
    resources: Rc<Cell<WindowResources>>,
}
impl<M: Send + 'static> Clone for WindowQueue<'_, M> {
    fn clone(&self) -> Self {
        Self {
            pending: self.pending.clone(),
            group: self.group.clone(),
            #[cfg(feature = "devtools")]
            resources: self.resources.clone(),
        }
    }
}
impl<'a, M: Send + 'static> WindowQueue<'a, M> {
    pub fn request(
        &self,
        owner: &WindowHandle<M>,
        make: impl FnOnce() -> Result<WindowSpec<'a, M>, Error> + 'a,
        reply: impl FnOnce(OpenResult<M>) -> M + 'a,
    ) -> Result<OpenRequest, RequestError> {
        if !Arc::ptr_eq(&self.group, &owner.group) {
            return Err(RequestError::ForeignWindow);
        }
        if !owner.is_open() {
            return Err(RequestError::Closed);
        }
        let queue = self.pending.upgrade().ok_or(RequestError::LoopExited)?;
        let pending = Rc::new(Cell::new(true));
        queue.borrow_mut().push_back(PendingOpen {
            owner: owner.clone(),
            pending: pending.clone(),
            make: Box::new(make),
            reply: Box::new(reply),
        });
        if owner.proxy.send_event(Event::Open).is_err() {
            let _abandoned = queue.borrow_mut().pop_back();
            return Err(RequestError::LoopExited);
        }
        Ok(OpenRequest(Rc::downgrade(&pending)))
    }
    #[cfg(feature = "devtools")]
    pub fn resources(&self) -> WindowResources {
        self.resources.get()
    }
}

/// Per-group live objects at an event boundary. Shared device caches and
/// application-owned registrations are outside these counts.
#[cfg(feature = "devtools")]
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct WindowResources {
    pub documents: usize,
    pub native_windows: usize,
    pub render_targets: usize,
    pub accessibility_adapters: usize,
    pub captures: usize,
    pub pickers: usize,
}

type SceneHandler<'a> = Box<dyn FnMut(SceneEvent<'_>, f64) -> WindowAction + 'a>;
enum Content<'a, M: Send + 'static> {
    Input(Box<DesktopInput<'a>>, Handler<'a, M>),
    Scene(SceneHandler<'a>),
}
struct Surface {
    gpu: SurfaceRenderer,
    generation: u64,
    #[cfg(feature = "devtools")]
    adapter: Arc<wgpu::AdapterInfo>,
}
impl Surface {
    fn new(gpu: SurfaceRenderer, generation: u64) -> Self {
        Self {
            #[cfg(feature = "devtools")]
            adapter: Arc::new(gpu.adapter_info()),
            gpu,
            generation,
        }
    }
}
#[derive(PartialEq)]
enum SceneUpdate {
    Clean,
    Repaint,
    Replace,
}
struct Pane<'a, M: Send + 'static> {
    position: Option<[f32; 2]>,
    handle: WindowHandle<M>,
    title: String,
    size: [u32; 2],
    content: Content<'a, M>,
    scene: DisplayList,
    surface: Option<Surface>,
    #[cfg(feature = "accessibility")]
    adapter: Option<accesskit_winit::Adapter>,
    native: Option<Arc<Window>>,
    frames: FrameScheduler,
    frame_latency: FrameLatency,
    update: SceneUpdate,
    occluded: bool,
    picking: bool,
    close_request: Option<Box<dyn FnMut() -> M + 'a>>,
}
impl<M: Send + 'static> Drop for Pane<'_, M> {
    fn drop(&mut self) {
        self.handle.open.store(false, Ordering::Release);
        // Deliver cancellation while the target and its listeners still exist.
        if !std::thread::panicking()
            && let Content::Input(input, _) = &mut self.content
            && input.view.captured().is_some()
        {
            let _ = input.view.handle(silvan_core::InputEvent::WindowBlur);
        }
        if self.picking
            && let Some(window) = &self.native
        {
            window.set_visible(false);
        }
    }
}
impl<M: Send + 'static> Pane<'_, M> {
    #[cfg(windows)]
    fn install_replacement(&mut self, mut surface: Surface) {
        surface.gpu.set_frame_latency(self.frame_latency);
        self.surface = Some(surface);
        if self.update == SceneUpdate::Clean {
            self.update = SceneUpdate::Replace;
        }
    }
    fn request_close(&mut self) -> Result<bool, RenderError> {
        let Some(request) = &mut self.close_request else {
            return Ok(false);
        };
        let message = request();
        let action = self.notify(InputWindowEvent::Message(message))?;
        self.apply(action)
    }
    fn notify(&mut self, event: InputWindowEvent<M>) -> Result<WindowAction, RenderError> {
        #[cfg(feature = "devtools")]
        if matches!(event, InputWindowEvent::Message(_)) {
            *self.handle.redraw.lock().unwrap() = self.frames.trace;
        }
        match &mut self.content {
            Content::Input(input, handler) => Ok(handler(event, &mut input.view, &self.handle)?),
            Content::Scene(handler) => {
                let event = match event {
                    InputWindowEvent::Presented => SceneEvent::Presented,
                    InputWindowEvent::TextureRejected(error) => SceneEvent::TextureRejected(error),
                    InputWindowEvent::SurfaceRejected(error) => SceneEvent::SurfaceRejected(error),
                    _ => return Ok(WindowAction::Keep),
                };
                Ok(handler(event, self.native.as_ref().unwrap().scale_factor()))
            }
        }
    }
    fn synchronize(&mut self) {
        if let (Some(window), Content::Input(input, _)) = (&self.native, &mut self.content) {
            input.synchronize(window);
            #[cfg(feature = "accessibility")]
            if let Some(adapter) = &mut self.adapter
                && input.view.accessibility_dirty(input.scale(window))
            {
                adapter.update_if_active(|| input.view.publish_accessibility(input.scale(window)));
            }
        }
    }
    fn invalidate(&mut self, update: SceneUpdate, cause: &'static str) {
        // Cursor, IME and accessibility follow input immediately. Build the
        // display list once at redraw, even for a burst of ordered events.
        self.synchronize();
        self.update = update;
        self.frames.invalidate_for(cause);
    }
    fn flush_input(&mut self) -> Result<(), RenderError> {
        self.flush_samples()?;
        if let Content::Input(input, _) = &mut self.content
            && input.advance_wheel(None)?
        {
            self.invalidate(SceneUpdate::Repaint, "scroll");
        }
        Ok(())
    }
    fn flush_samples(&mut self) -> Result<(), RenderError> {
        if let Content::Input(input, _) = &mut self.content {
            let changed = match self.frames.take_input() {
                Some(Sample::Resize(size)) => input.resize(size)?,
                Some(Sample::Move {
                    position,
                    scale,
                    left,
                }) => input.mouse_move(position, scale, left)?,
                None => false,
            };
            if changed {
                self.invalidate(SceneUpdate::Repaint, "queued-input");
            }
        }
        Ok(())
    }
    fn apply(&mut self, action: WindowAction) -> Result<bool, RenderError> {
        match action {
            WindowAction::Keep => return Ok(true),
            WindowAction::Close => return Ok(false),
            WindowAction::Replace(scene) => {
                self.scene = scene;
                self.invalidate(SceneUpdate::Replace, "replace");
            }
            WindowAction::Refresh => {
                if let Content::Input(input, _) = &mut self.content {
                    input.view.refresh()?;
                }
                self.invalidate(SceneUpdate::Repaint, "refresh");
            }
        }
        Ok(true)
    }
    // Drain only the completed batch. A handler can repair the model and
    // request a refresh without recursively dispatching a second rejection.
    fn report_rejections(&mut self) -> Result<bool, RenderError> {
        if let Content::Input(input, _) = &mut self.content {
            for conflict in input.view.document.take_key_conflicts() {
                let action = self.notify(InputWindowEvent::UpdateRejected(conflict))?;
                if !self.apply(action)? {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn restyled(&mut self, event: InputWindowEvent<M>, changed: bool) -> Result<bool, RenderError> {
        if changed && let Content::Input(input, _) = &mut self.content {
            input.view.refresh()?;
        }
        let action = self.notify(event)?;
        if changed && matches!(action, WindowAction::Keep) {
            self.invalidate(SceneUpdate::Repaint, "style");
        }
        self.apply(action)
    }
    fn open(
        &mut self,
        events: &ActiveEventLoop,
        desktop_theme: Option<ColorScheme>,
        owner: Option<&Window>,
    ) -> Result<bool, RenderError> {
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_visible(false)
            .with_inner_size(LogicalSize::new(self.size[0], self.size[1]));
        let attrs = if let Content::Input(input, _) = &self.content
            && let Some(scale) = input.replay_scale
        {
            attrs.with_decorations(false).with_inner_size(
                LogicalSize::new(self.size[0], self.size[1]).to_physical::<u32>(scale),
            )
        } else {
            attrs
        };
        #[cfg(windows)]
        let attrs = if let Some(owner) = owner {
            use winit::platform::windows::WindowAttributesExtWindows;
            use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle};
            let RawWindowHandle::Win32(parent) = owner.window_handle()?.as_raw() else {
                return Err("Expected a Win32 window owner".into());
            };
            // Native ownership puts the panel above this window only.
            attrs.with_owner_window(parent.hwnd.get())
        } else {
            attrs
        };
        // The hidden window may initially inherit the primary display's DPI.
        // Resolve global coordinates using the source scale before creation.
        let target = owner
            .zip(self.position)
            .map(|(w, xy)| panel_position(xy, w.scale_factor()));
        let attrs = if let Some(point) = target {
            attrs.with_position(point)
        } else {
            attrs
        };
        #[cfg(all(windows, feature = "accessibility"))]
        let (attrs, mta) = {
            use winit::platform::windows::WindowAttributesExtWindows;
            let mta = apartment::is_mta();
            (attrs.with_drag_and_drop(!mta), mta)
        };
        let window = Arc::new(events.create_window(attrs)?);
        #[cfg(all(windows, feature = "accessibility"))]
        if mta {
            apartment::accept_files(&window, &self.handle)?;
        }
        // Wayland and other managed compositors can decline absolute positioning.
        if let Some([x, y]) = self.position
            && window.outer_position().is_ok()
        {
            if let Some(point) = target {
                let point = owner
                    .and_then(Window::current_monitor)
                    .map_or(point, |screen| {
                        fit_panel(point, window.outer_size(), screen.position(), screen.size())
                    });
                window.set_outer_position(point);
            } else {
                window.set_outer_position(winit::dpi::LogicalPosition::new(x, y));
            }
        }
        *self.handle.placement.lock().unwrap() = Some(WindowPlacement::read(&window));
        self.native = Some(window.clone());
        if let Content::Input(input, _) = &mut self.content {
            #[cfg(feature = "accessibility")]
            {
                self.adapter = Some(accesskit_winit::Adapter::with_event_loop_proxy(
                    events,
                    &window,
                    self.handle.proxy.clone(),
                ));
            }
            input
                .view
                .layout
                .set_system_theme(desktop_theme.or_else(|| window.theme().map(scheme)));
            input.created(&window);
            if !self.restyled(InputWindowEvent::Opened, true)? {
                return Ok(false);
            }
        }
        self.occluded = false;
        self.frames.invalidate_for("open");
        Ok(true)
    }
    fn theme(
        &mut self,
        source: ThemeSource,
        value: Option<ColorScheme>,
    ) -> Result<bool, RenderError> {
        let Content::Input(input, _) = &mut self.content else {
            return Ok(true);
        };
        let before = input.view.layout.theme();
        let updated = match source {
            ThemeSource::System => input.view.layout.set_system_theme(value),
            ThemeSource::Application => input.view.layout.set_theme_override(value),
        };
        if !updated {
            return Ok(true);
        }
        let changed = input.view.layout.theme() != before;
        self.restyled(InputWindowEvent::ThemeChanged, changed)
    }
}
enum ThemeSource {
    System,
    Application,
}

fn scheme(theme: Theme) -> ColorScheme {
    match theme {
        Theme::Light => ColorScheme::Light,
        Theme::Dark => ColorScheme::Dark,
    }
}

/// A single native event loop containing independently scheduled retained windows.
pub struct InputWindows<'a, M: Send + 'static> {
    events: EventLoop<Event<M>>,
    app: Desktop<'a, M>,
}
impl<'a, M: Send + 'static> InputWindows<'a, M> {
    pub fn new() -> Result<Self, Error> {
        #[cfg(all(windows, feature = "accessibility"))]
        let apartment = apartment::Apartment::enter();
        let events = EventLoop::<Event<M>>::with_user_event()
            .build()
            .map_err(|e| SetupError::Host(Box::new(e)))?;
        Ok(Self {
            events,
            app: Desktop {
                desktop_theme: None,
                group: Arc::new(()),
                next_key: 0,
                pending: Default::default(),
                resumed: false,
                deferred_opens: 0,
                #[cfg(feature = "devtools")]
                resources: Default::default(),
                panes: vec![],
                textures: Default::default(),
                generation: 0,
                error: None,
                #[cfg(all(windows, feature = "accessibility"))]
                _apartment: apartment,
            },
        })
    }
    pub fn queue(&self) -> WindowQueue<'a, M> {
        WindowQueue {
            pending: Rc::downgrade(&self.app.pending),
            group: self.app.group.clone(),
            #[cfg(feature = "devtools")]
            resources: self.app.resources.clone(),
        }
    }
    pub fn set_external_textures(&mut self, textures: ExternalTextures) {
        self.app.textures = textures
    }
    fn pane(&mut self, handle: &WindowHandle<M>) -> Result<&mut Pane<'a, M>, RequestError> {
        self.app
            .panes
            .iter_mut()
            .find(|pane| pane.handle.key == handle.key)
            .filter(|pane| Arc::ptr_eq(&pane.handle.open, &handle.open))
            .ok_or(RequestError::ForeignWindow)
    }
    /// Choose the requested VSync queue depth for one window before running.
    pub fn set_frame_latency(
        &mut self,
        handle: &WindowHandle<M>,
        latency: FrameLatency,
    ) -> Result<(), RequestError> {
        self.pane(handle)?.frame_latency = latency;
        Ok(())
    }
    /// Route native close requests for one window to its ordinary message handler.
    /// Returning Close accepts the request. Any other action keeps the window open.
    pub fn on_close_requested(
        &mut self,
        handle: &WindowHandle<M>,
        message: impl FnMut() -> M + 'a,
    ) -> Result<(), RequestError> {
        self.pane(handle)?.close_request = Some(Box::new(message));
        Ok(())
    }
    pub fn add(
        &mut self,
        title: &str,
        size: [u32; 2],
        view: InputView<'a>,
        clear: Option<Color>,
        handler: impl FnMut(
            InputWindowEvent<M>,
            &mut InputView<'a>,
            &WindowHandle<M>,
        ) -> Result<WindowAction, Error>
        + 'a,
    ) -> WindowHandle<M> {
        self.add_document(WindowSpec::new(title.into(), size, view, clear, handler))
    }
    pub fn add_document(&mut self, spec: WindowSpec<'a, M>) -> WindowHandle<M> {
        self.app.add_document(self.events.create_proxy(), spec)
    }
    pub(crate) fn add_scene(
        &mut self,
        title: &str,
        size: [u32; 2],
        scene: DisplayList,
        update: impl FnMut(SceneEvent<'_>, f64) -> WindowAction + 'a,
    ) {
        self.app.insert(
            self.events.create_proxy(),
            title,
            size,
            scene,
            Content::Scene(Box::new(update)),
        );
    }
    pub fn run(mut self) -> Result<(), Error> {
        if self.app.panes.is_empty() {
            return Err(SetupError::NoWindows.into());
        }
        #[cfg(target_os = "linux")]
        let _portal = if self
            .app
            .panes
            .iter()
            .any(|p| matches!(p.content, Content::Input(..)))
        {
            let proxy = self.events.create_proxy();
            crate::portal::Preference::subscribe(move |theme| {
                proxy.send_event(Event::SystemTheme(theme)).is_ok()
            })
            .ok()
            .map(|(initial, monitor)| {
                self.app.desktop_theme = initial;
                monitor
            })
        } else {
            None
        };
        let proxy = self.events.create_proxy();
        let queued = Arc::new(AtomicBool::new(false));
        let wake: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
            if !queued.swap(true, Ordering::AcqRel) {
                let _ = proxy.send_event(Event::TexturesChanged(queued.clone()));
            }
        });
        self.app.textures.set_waker(&wake);
        let result = self.events.run_app(&mut self.app);
        // The OS can terminate the loop with live panes, including on a
        // failed device rebuild. Retire every handle before returning.
        self.app.panes.clear();
        #[cfg(feature = "devtools")]
        self.app.observe_resources();
        result.map_err(|e| Error::Fatal(Box::new(e)))?;
        self.app.error.map_or(Ok(()), |e| Err(Error::Fatal(e)))
    }
}
struct Desktop<'a, M: Send + 'static> {
    desktop_theme: Option<ColorScheme>,
    group: Arc<()>,
    next_key: u64,
    pending: Rc<Pending<'a, M>>,
    resumed: bool,
    deferred_opens: usize,
    #[cfg(feature = "devtools")]
    resources: Rc<Cell<WindowResources>>,
    panes: Vec<Pane<'a, M>>,
    textures: ExternalTextures,
    generation: u64,
    error: Option<RenderError>,
    // Release the UI thread's COM reference after the last window and adapter.
    #[cfg(all(windows, feature = "accessibility"))]
    _apartment: Option<apartment::Apartment>,
}
impl<'a, M: Send + 'static> Desktop<'a, M> {
    fn add_document(
        &mut self,
        proxy: EventLoopProxy<Event<M>>,
        spec: WindowSpec<'a, M>,
    ) -> WindowHandle<M> {
        let mut input = DesktopInput::new(spec.view, spec.clear);
        input.replay_scale = spec.replay_scale;
        let scene = input.scene();
        let handle = self.insert(
            proxy,
            &spec.title,
            spec.size,
            scene,
            Content::Input(Box::new(input), spec.handler),
        );
        let pane = self.panes.last_mut().unwrap();
        pane.frame_latency = spec.latency;
        pane.position = spec.position;
        pane.close_request = spec.close_request;
        handle
    }
    fn insert(
        &mut self,
        proxy: EventLoopProxy<Event<M>>,
        title: &str,
        size: [u32; 2],
        scene: DisplayList,
        content: Content<'a, M>,
    ) -> WindowHandle<M> {
        // Logical addresses never alias, even when a removal shifts vector indices.
        let key = self.next_key;
        self.next_key = key
            .checked_add(1)
            .expect("logical window addresses exhausted");
        let handle = WindowHandle {
            #[cfg(feature = "devtools")]
            redraw: Default::default(),
            #[cfg(feature = "devtools")]
            drained: Default::default(),
            placement: Default::default(),
            key,
            group: self.group.clone(),
            open: Arc::new(AtomicBool::new(true)),
            proxy,
            #[cfg(feature = "devtools")]
            presentation: Default::default(),
        };
        self.panes.push(Pane {
            position: None,
            handle: handle.clone(),
            title: title.into(),
            size,
            scene,
            content,
            surface: None,
            native: None,
            frames: Default::default(),
            frame_latency: Default::default(),
            occluded: false,
            picking: false,
            close_request: None,
            update: SceneUpdate::Clean,
            #[cfg(feature = "accessibility")]
            adapter: None,
        });
        handle
    }

    // Factory, mount, native creation and reply all run at an event boundary.
    // The owner can be gone by then. Never create an orphan document.
    fn open_next(&mut self, events: &ActiveEventLoop) {
        if !self.resumed || self.error.is_some() || events.exiting() {
            return;
        }
        let request = self.pending.borrow_mut().pop_front();
        let Some(PendingOpen {
            owner,
            pending,
            make,
            reply,
        }) = request
        else {
            return;
        };
        let proceed = pending.replace(false);
        let Some(i) = self.panes.iter().position(|p| p.handle.key == owner.key) else {
            return;
        };
        let result = if proceed {
            make().and_then(|spec| self.open_document(events, i, owner.proxy.clone(), spec))
        } else {
            Ok(None)
        };
        let pane = &mut self.panes[i];
        let action = pane
            .flush_input()
            .and_then(|()| pane.notify(InputWindowEvent::Message(reply(result))))
            .and_then(|action| pane.apply(action));
        self.finish(events, i, action);
    }

    fn open_document(
        &mut self,
        events: &ActiveEventLoop,
        owner: usize,
        proxy: EventLoopProxy<Event<M>>,
        mut spec: WindowSpec<'a, M>,
    ) -> OpenResult<M> {
        let handoff = spec.handoff.take();
        let parent = self.panes[owner].native.clone().filter(|_| spec.floating);
        let i = self.panes.len();
        let handle = self.add_document(proxy, spec);
        let setup = (|| -> Result<bool, RenderError> {
            let pane = &mut self.panes[i];
            if !pane.open(events, self.desktop_theme, parent.as_deref())?
                || !pane.report_rejections()?
            {
                return Ok(false);
            }
            if pane.update == SceneUpdate::Repaint
                && let Content::Input(input, _) = &pane.content
            {
                pane.scene = input.scene();
            }
            let mut surface = self.surface(i, events, true).map_err(Error::Render)?;
            let pane = &mut self.panes[i];
            surface.gpu.set_frame_latency(pane.frame_latency);
            pane.surface = Some(surface);
            pane.update = SceneUpdate::Clean;
            if let Some(transfer) = handoff {
                // No event can interleave. Only now is the staging window fully
                // initialized. An error retires it before notifying the owner.
                let (old, new) = self.panes.split_at_mut(i);
                old[owner].flush_input()?;
                let (Content::Input(src, _), Content::Input(dst, _)) =
                    (&mut old[owner].content, &mut new[0].content)
                else {
                    return Err("expected input windows for handoff".into());
                };
                transfer(&mut src.view, &mut dst.view)?;
                new[0].invalidate(SceneUpdate::Repaint, "handoff");
            }
            let window = self.panes[i].native.as_ref().unwrap();
            window.set_visible(true);
            if parent.is_some() {
                window.focus_window();
            }
            Ok(true)
        })();
        if matches!(setup, Ok(true)) {
            return Ok(Some(handle));
        }
        // Retire the address and all partial state before delivering a failure.
        self.panes.pop();
        match setup {
            Ok(_) => Ok(None),
            Err(e) => Err(match e.downcast::<Error>() {
                Ok(err) => *err,
                Err(source) => SetupError::Host(source).into(),
            }),
        }
    }

    #[cfg(feature = "devtools")]
    fn observe_resources(&self) {
        let mut stats = WindowResources::default();
        for p in &self.panes {
            stats.native_windows += usize::from(p.native.is_some());
            stats.render_targets += usize::from(p.surface.is_some());
            stats.pickers += usize::from(p.picking);
            #[cfg(feature = "accessibility")]
            {
                stats.accessibility_adapters += usize::from(p.adapter.is_some());
            }
            if let Content::Input(input, _) = &p.content {
                stats.documents += 1;
                stats.captures += usize::from(input.view.captured().is_some());
            }
        }
        self.resources.set(stats);
    }
    fn native_index(&self, id: WindowId) -> Option<usize> {
        self.panes
            .iter()
            .position(|p| p.native.as_ref().is_some_and(|w| w.id() == id))
    }
    fn finish(
        &mut self,
        events: &ActiveEventLoop,
        i: usize,
        result: Result<bool, RenderError>,
    ) -> bool {
        let result = match result {
            Ok(true) => self.panes[i].report_rejections(),
            other => other,
        };
        #[cfg(feature = "devtools")]
        self.observe_resources();
        match result {
            Ok(true) => return true,
            Ok(false) => {
                self.panes.remove(i);
                #[cfg(feature = "devtools")]
                self.observe_resources();
                if self.panes.is_empty() {
                    events.exit();
                }
            }
            Err(err) => {
                self.error = Some(err);
                events.exit();
            }
        }
        false
    }
    // A callback can close its own window while we walk the group.
    fn each_pane(
        &mut self,
        events: &ActiveEventLoop,
        mut update: impl FnMut(&mut Pane<'_, M>) -> Result<bool, RenderError>,
    ) {
        let mut i = 0;
        while i < self.panes.len() {
            let result = update(&mut self.panes[i]);
            let kept = self.finish(events, i, result);
            if self.error.is_some() {
                break;
            }
            if kept {
                i += 1;
            }
        }
    }
    fn recover(&mut self, generation: u64) {
        for p in &mut self.panes {
            if p.surface
                .as_ref()
                .is_some_and(|s| s.generation == generation)
            {
                p.surface = None;
                p.frames.invalidate_for("device-recovery");
            }
        }
    }
    fn recreate_device(&mut self, index: usize) -> Result<(), RenderError> {
        let Some(current) = &self.panes[index].surface else {
            return Ok(());
        };
        let generation = current.generation;
        #[cfg(windows)]
        if current.gpu.adapter_info().backend == wgpu::Backend::Dx12 {
            let group: Vec<_> = self
                .panes
                .iter()
                .enumerate()
                .filter(|(_, p)| {
                    p.surface
                        .as_ref()
                        .is_some_and(|s| s.generation == generation)
                })
                .map(|(i, _)| i)
                .collect();
            let old = self.panes[index].surface.take().unwrap();
            self.panes[index].frames.invalidate_for("device-recovery");
            self.recover(generation);
            let empty = DisplayList {
                clear: self.panes[index].scene.clear,
                commands: Vec::new(),
            };
            let window = self.panes[index].native.clone().unwrap();
            if let Some(gpu) = old.gpu.recreate_dx12(window, &empty, &self.textures)? {
                let first = self.register_device(index, gpu)?;
                // The requesting window may close before its peers get their
                // redraw. Give every peer a share of the new device now.
                for i in group {
                    if i == index {
                        continue;
                    }
                    let pane = &mut self.panes[i];
                    if let Some(shared) = first
                        .gpu
                        .try_shared_surface(pane.native.clone().unwrap(), &empty)?
                    {
                        pane.install_replacement(Surface::new(shared, first.generation));
                    }
                }
                self.panes[index].install_replacement(first);
            }
            return Ok(());
        }
        self.recover(generation);
        Ok(())
    }
    fn surface(
        &mut self,
        i: usize,
        events: &ActiveEventLoop,
        opening: bool,
    ) -> Result<Surface, RenderError> {
        let pane = &self.panes[i];
        let window = pane.native.as_ref().unwrap();
        // A dynamic open is transactional. During recovery retain the replacement
        // device even if a producer rejects this particular scene.
        let empty = DisplayList {
            clear: pane.scene.clear,
            commands: Vec::new(),
        };
        let scene = if opening { &pane.scene } else { &empty };
        for other in self.panes.iter().filter_map(|p| p.surface.as_ref()) {
            other.gpu.sync_textures(&self.textures)?;
            if let Some(gpu) = other.gpu.try_shared_surface(window.clone(), scene)? {
                return Ok(Surface::new(gpu, other.generation));
            }
        }
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(events.owned_display_handle()),
            ));
        let profiling = self
            .panes
            .iter()
            .any(|p| matches!(&p.content, Content::Input(input,_) if input.replay_scale.is_some()));
        let gpu = SurfaceRenderer::on_instance_with_profiling(
            instance,
            window.clone(),
            scene,
            &self.textures,
            profiling,
        )?;
        self.register_device(i, gpu)
    }
    fn register_device(&mut self, i: usize, gpu: SurfaceRenderer) -> Result<Surface, RenderError> {
        self.generation += 1;
        let generation = self.generation;
        let proxy = self.panes[i].handle.proxy.clone();
        gpu.on_device_lost(move || {
            let _ = proxy.send_event(Event::Lost(generation));
        })?;
        Ok(Surface::new(gpu, generation))
    }
    fn draw(
        &mut self,
        events: &ActiveEventLoop,
        i: usize,
        start: Instant,
    ) -> Result<bool, RenderError> {
        let pane = &mut self.panes[i];
        let window = pane.native.as_ref().unwrap().clone();
        #[cfg(feature = "devtools")]
        let redraw = pane.frames.trace;
        pane.frames.begin_frame(&window, start);
        let size = window.inner_size();
        if pane.occluded || size.width == 0 || size.height == 0 {
            return Ok(true);
        }
        // Sample both kinds of motion at redraw time so hit testing and
        // painting use the geometry for the same frame.
        if pane.update != SceneUpdate::Replace
            && let Content::Input(input, _) = &mut pane.content
        {
            let scrolled = input.advance_wheel(Some(start))?;
            if input.view.advance_animations()? || scrolled {
                pane.update = SceneUpdate::Repaint;
                pane.synchronize();
            }
        }
        if pane.update == SceneUpdate::Repaint
            && let Content::Input(input, _) = &pane.content
        {
            pane.scene = input.scene();
        }
        let new_surface = pane.surface.is_none();
        if new_surface {
            let mut s = self.surface(i, events, false)?;
            s.gpu.set_frame_latency(self.panes[i].frame_latency);
            self.panes[i].surface = Some(s);
        }
        let pane = &mut self.panes[i];
        let s = pane.surface.as_mut().unwrap();
        #[cfg(feature = "devtools")]
        let preparing = Instant::now();
        if new_surface || pane.update != SceneUpdate::Clean {
            pane.update = SceneUpdate::Clean;
            s.gpu.sync_textures(&self.textures)?;
            s.gpu.set_scene(&pane.scene)?;
        }
        #[cfg(feature = "devtools")]
        let prepare = preparing.elapsed();
        let scale = match &pane.content {
            Content::Input(input, _) => input.scale(&window),
            _ => window.scale_factor(),
        };
        let draw = s
            .gpu
            .draw(size.into(), scale as f32, || window.pre_present_notify());
        let status = match draw {
            Ok(status) => status,
            Err(err) => {
                let rejected = err.downcast::<silvan_wgpu::SurfaceSizeError>()?;
                let action = pane.notify(InputWindowEvent::SurfaceRejected(*rejected))?;
                return pane.apply(action);
            }
        };
        match status {
            FrameStatus::Presented => {
                #[cfg(feature = "devtools")]
                {
                    let mut last = pane.handle.presentation.lock().unwrap();
                    *last = Some(Presentation {
                        redraw,
                        profile: s.gpu.last_profile.take().unwrap(),
                        draw_started: start,
                        prepare,
                        refresh_millihertz: window
                            .current_monitor()
                            .and_then(|m| m.refresh_rate_millihertz()),
                        frames: last.as_ref().map_or(1, |p| p.frames + 1),
                        at: Instant::now(),
                        adapter: s.adapter.clone(),
                        scale,
                        physical_size: size.into(),
                    });
                }
                let action = pane.notify(InputWindowEvent::Presented)?;
                if let Content::Input(input, _) = &pane.content
                    && (input.scrolling() || input.view.layout.animations_active())
                {
                    pane.frames.invalidate_for("motion");
                }
                return pane.apply(action);
            }
            FrameStatus::Retry => pane.frames.retry(Instant::now()),
            FrameStatus::SurfaceLost => {
                pane.surface = None;
                pane.frames.retry(Instant::now());
            }
            FrameStatus::DeviceLost => {
                let generation = s.generation;
                self.recover(generation);
            }
            FrameStatus::Occluded => {}
        }
        Ok(true)
    }
    fn window(
        &mut self,
        events: &ActiveEventLoop,
        i: usize,
        event: &WindowEvent,
    ) -> Result<bool, RenderError> {
        let p = &mut self.panes[i];
        let start = matches!(event, WindowEvent::RedrawRequested).then(Instant::now);
        #[cfg(feature = "devtools")]
        if start.is_none() {
            p.frames.trace.native_event = Some(native_kind(event));
            p.frames.trace.native_at = Some(Instant::now());
        }
        if matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::Resized(_)
                | WindowEvent::ScaleFactorChanged { .. }
        ) {
            *p.handle.placement.lock().unwrap() =
                Some(WindowPlacement::read(p.native.as_ref().unwrap()));
        }
        if matches!(
            event,
            WindowEvent::Moved(_)
                | WindowEvent::ScaleFactorChanged { .. }
                | WindowEvent::Focused(true)
                | WindowEvent::Occluded(false)
        ) {
            p.frames.monitor_changed();
        }
        #[cfg(feature = "accessibility")]
        if let Some(a) = &mut p.adapter {
            a.process_event(p.native.as_ref().unwrap(), event);
        }
        // Raw scene callbacks receive every event. Ordered input must observe
        // the latest drag position and the latest viewport geometry.
        if let Content::Input(input, _) = &p.content {
            if crate::devices::promoted(event) {
                return Ok(true);
            }
            let scale = || input.scale(p.native.as_ref().unwrap());
            let sample = match event {
                WindowEvent::Resized(size) if !input.scrolling() => {
                    Some(Sample::Resize(size.to_logical::<f32>(scale()).into()))
                }
                WindowEvent::CursorMoved { position, .. }
                    if input.view.can_coalesce_mouse_moves() =>
                {
                    Some(Sample::movement([position.x, position.y], scale()))
                }
                WindowEvent::CursorLeft { .. } if p.frames.cursor_boundary(true) => {
                    return Ok(true);
                }
                WindowEvent::CursorEntered { .. } if p.frames.cursor_boundary(false) => {
                    return Ok(true);
                }
                _ => None,
            };
            if sample.is_some_and(|sample| p.frames.try_queue(sample)) {
                return Ok(true);
            }
        }
        if let WindowEvent::MouseWheel { delta, .. } = event {
            p.flush_samples()?;
            if let Content::Input(input, _) = &mut p.content
                && input.queue_wheel(*delta, input.scale(p.native.as_ref().unwrap()))
            {
                if input.scrolling() {
                    p.frames.invalidate_for("wheel");
                }
                return Ok(true);
            }
        }
        if matches!(
            event,
            WindowEvent::RedrawRequested | WindowEvent::CursorMoved { .. }
        ) {
            p.flush_samples()?;
        } else {
            p.flush_input()?;
        }
        let w = p.native.as_ref().unwrap();
        if matches!(event, WindowEvent::CloseRequested) && matches!(p.content, Content::Input(..)) {
            return p.request_close();
        }
        let action = match &mut p.content {
            Content::Input(_, _) if let Some(file) = FileSelection::from_window_event(event) => {
                if p.picking {
                    return Ok(true);
                }
                p.notify(InputWindowEvent::File(file))?
            }
            Content::Input(input, _) => {
                if input.dispatch(w, event)? {
                    p.invalidate(SceneUpdate::Repaint, native_kind(event));
                }
                WindowAction::Keep
            }
            Content::Scene(f) => f(SceneEvent::Window(event), w.scale_factor()),
        };
        if !p.apply(action)? {
            return Ok(false);
        }
        if let Some(start) = start {
            return match self.draw(events, i, start) {
                Err(e) if e.is::<silvan_wgpu::TextureError>() => {
                    let pane = &mut self.panes[i];
                    let action = pane.notify(InputWindowEvent::TextureRejected(*e.downcast()?))?;
                    pane.apply(action)
                }
                result => result,
            };
        }
        match event {
            WindowEvent::CloseRequested => return Ok(false),
            WindowEvent::ThemeChanged(theme) => {
                return p.theme(ThemeSource::System, Some(scheme(*theme)));
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                p.frames.invalidate_for(native_kind(event))
            }
            WindowEvent::Occluded(hidden) => {
                p.occluded = *hidden;
                if !hidden {
                    p.frames.invalidate_for("exposed");
                }
            }
            _ => {}
        }
        Ok(true)
    }
    fn command(&mut self, i: usize, c: Command<M>) -> Result<bool, RenderError> {
        let p = &mut self.panes[i];
        p.flush_input()?;
        match c {
            Command::Pick(dialog, suggested) => {
                if p.picking {
                    let action = p.notify(InputWindowEvent::FileRejected {
                        dialog,
                        reason: RequestError::PickerBusy,
                    })?;
                    return p.apply(action);
                }
                if let Some(window) = &p.native {
                    p.picking = true;
                    let handle = p.handle.clone();
                    crate::files::show(
                        window.clone(),
                        dialog,
                        suggested.as_deref(),
                        move |selection| {
                            handle.command(Command::Picked(selection));
                        },
                    );
                    Ok(true)
                } else {
                    let action = p.notify(InputWindowEvent::FileRejected {
                        dialog,
                        reason: RequestError::WindowUnavailable,
                    })?;
                    p.apply(action)
                }
            }
            Command::Picked(selection) => {
                p.picking = false;
                let action = p.notify(InputWindowEvent::File(selection))?;
                p.apply(action)
            }
            Command::Message(m) => {
                let action = p.notify(InputWindowEvent::Message(m))?;
                p.apply(action)
            }
            Command::RequestClose => p.request_close(),
            Command::Close => Ok(false),
            #[cfg(feature = "devtools")]
            Command::Drain => {
                *p.handle.drained.lock().unwrap() =
                    p.surface.as_ref().map(|s| s.gpu.drain()).transpose()?;
                Ok(true)
            }
            Command::Resize(size) => {
                p.size = size;
                if let Some(window) = &p.native {
                    let logical = LogicalSize::new(size[0], size[1]);
                    let scale = match &p.content {
                        Content::Input(input, _) => input.scale(window),
                        _ => window.scale_factor(),
                    };
                    let _ = window.request_inner_size(logical.to_physical::<u32>(scale));
                }
                Ok(true)
            }
            Command::Theme(value) => p.theme(ThemeSource::Application, value),
            Command::RecreateDevice => {
                self.recreate_device(i)?;
                Ok(true)
            }
            #[cfg(feature = "hot-reload")]
            Command::Stylesheet(Ok(sheet)) => {
                if let Content::Input(input, _) = &mut p.content {
                    input.view.layout.set_live_stylesheet(sheet);
                }
                p.restyled(InputWindowEvent::StylesheetReloaded, true)
            }
            #[cfg(feature = "hot-reload")]
            Command::Stylesheet(Err(e)) => {
                let action = p.notify(InputWindowEvent::StylesheetError(e))?;
                p.apply(action)
            }
        }
    }
    #[cfg(feature = "accessibility")]
    fn accessibility(
        &mut self,
        i: usize,
        event: accesskit_winit::WindowEvent,
    ) -> Result<bool, RenderError> {
        let p = &mut self.panes[i];
        p.flush_input()?;
        let Content::Input(input, _) = &mut p.content else {
            return Ok(true);
        };
        match event {
            accesskit_winit::WindowEvent::AccessibilityDeactivated => {}
            accesskit_winit::WindowEvent::InitialTreeRequested => {
                if let (Some(adapter), Some(window)) = (&mut p.adapter, &p.native) {
                    input.synchronize(window);
                    adapter
                        .update_if_active(|| input.view.publish_accessibility(input.scale(window)));
                }
            }
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                if input.view.accessibility_action(&request)? {
                    p.invalidate(SceneUpdate::Repaint, "accessibility");
                }
            }
        }
        Ok(true)
    }
}
impl<M: Send + 'static> ApplicationHandler<Event<M>> for Desktop<'_, M> {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        self.resumed = true;
        let theme = self.desktop_theme;
        self.each_pane(e, |p| {
            if p.native.is_none() {
                let keep = p.open(e, theme, None)?;
                if keep {
                    p.native.as_ref().unwrap().set_visible(true);
                }
                Ok(keep)
            } else {
                Ok(true)
            }
        });
        // Wakeups can arrive during suspension, when creating a native
        // window is invalid. Resume the original queue in order.
        for _ in 0..std::mem::take(&mut self.deferred_opens) {
            self.open_next(e);
        }
    }
    fn suspended(&mut self, events: &ActiveEventLoop) {
        self.resumed = false;
        for p in &mut self.panes {
            if let Err(error) = p.flush_input() {
                self.error = Some(error);
                events.exit();
                return;
            }
            if p.native.is_some()
                && let Content::Input(input, _) = &mut p.content
                && let Err(error) = input.view.handle(silvan_core::InputEvent::WindowBlur)
            {
                self.error = Some(error.into());
                events.exit();
                return;
            }
            p.surface = None;
            #[cfg(feature = "accessibility")]
            {
                p.adapter = None;
            }
            p.native = None;
            p.frames = Default::default();
        }
    }
    fn user_event(&mut self, e: &ActiveEventLoop, event: Event<M>) {
        match event {
            Event::Open if !self.resumed => self.deferred_opens += 1,
            Event::Open => self.open_next(e),
            #[cfg(all(windows, feature = "accessibility"))]
            Event::DropFile(key, path) => {
                if let Some(i) = self
                    .panes
                    .iter()
                    .position(|p| p.handle.key == key && p.native.is_some())
                {
                    let result = self.window(e, i, &WindowEvent::DroppedFile(path));
                    self.finish(e, i, result);
                }
            }
            Event::Lost(g) => self.recover(g),
            Event::TexturesChanged(queued) => {
                queued.store(false, Ordering::Release);
                self.each_pane(e, |pane| {
                    if let Some(s) = &pane.surface
                        && s.gpu.surfaces_changed()?
                    {
                        pane.frames.invalidate_for("texture");
                    }
                    Ok(true)
                });
            }
            #[cfg(target_os = "linux")]
            Event::SystemTheme(theme) => {
                self.desktop_theme = theme;
                self.each_pane(e, |p| {
                    p.flush_input()?;
                    let Some(window) = &p.native else {
                        return Ok(true);
                    };
                    let current = theme.or_else(|| window.theme().map(scheme));
                    p.theme(ThemeSource::System, current)
                });
            }
            Event::Command(key, c) => {
                if let Some(i) = self.panes.iter().position(|p| p.handle.key == key) {
                    let result = self.command(i, c);
                    self.finish(e, i, result);
                }
            }
            #[cfg(feature = "accessibility")]
            Event::Accessibility(event) => {
                if let Some(i) = self.native_index(event.window_id) {
                    let result = self.accessibility(i, event.window_event);
                    self.finish(e, i, result);
                }
            }
        }
    }
    fn window_event(&mut self, e: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if let Some(i) = self.native_index(id) {
            let result = self.window(e, i, &event);
            self.finish(e, i, result);
        }
    }
    fn device_event(
        &mut self,
        e: &ActiveEventLoop,
        _: winit::event::DeviceId,
        event: winit::event::DeviceEvent,
    ) {
        if matches!(event, winit::event::DeviceEvent::Removed) {
            self.each_pane(e, |pane| {
                pane.flush_input()?;
                if let Content::Input(input, _) = &mut pane.content
                    && input.view.cancel_input()?
                {
                    pane.invalidate(SceneUpdate::Repaint, "device-removed");
                }
                Ok(true)
            });
        }
    }
    fn about_to_wait(&mut self, e: &ActiveEventLoop) {
        let now = Instant::now();
        let mut deadline: Option<Instant> = None;
        for p in &mut self.panes {
            let Some(w) = &p.native else { continue };
            let size = w.inner_size();
            match p
                .frames
                .next(!p.occluded && size.width > 0 && size.height > 0, now)
            {
                Wake::Request => w.request_redraw(),
                Wake::At(at) => deadline = Some(deadline.map_or(at, |d| d.min(at))),
                Wake::Wait => {}
            }
        }
        e.set_control_flow(deadline.map_or(ControlFlow::Wait, ControlFlow::WaitUntil));
    }
}

fn native_kind(event: &WindowEvent) -> &'static str {
    match event {
        WindowEvent::Focused(true) => "focus-gained",
        WindowEvent::Focused(false) => "focus-lost",
        WindowEvent::CursorMoved { .. } => "pointer",
        WindowEvent::CursorEntered { .. } => "pointer-enter",
        WindowEvent::CursorLeft { .. } => "pointer-leave",
        WindowEvent::MouseInput { .. } => "button",
        WindowEvent::MouseWheel { .. } => "wheel",
        WindowEvent::KeyboardInput { .. } => "key",
        WindowEvent::ModifiersChanged(_) => "modifiers",
        WindowEvent::Ime(_) => "ime",
        WindowEvent::Moved(_) => "move",
        WindowEvent::Resized(_) => "resize",
        WindowEvent::ScaleFactorChanged { .. } => "scale",
        WindowEvent::Occluded(false) => "exposed",
        WindowEvent::Occluded(true) => "occluded",
        WindowEvent::ThemeChanged(_) => "theme",
        WindowEvent::Touch(_) => "touch",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use silvan_core::Rect;

    #[test]
    fn floating_panel_uses_the_source_scale_and_signed_desktop_coordinates() {
        let window = WindowPlacement {
            origin: Some([-1200., -100.]),
            size: [1000., 640.],
            scale: 1.5,
            monitor: None,
        };
        let r = window.floating_bounds(Rect::new(650., 80., 250., 300.), [320., 245.]);
        assert_eq!(
            panel_position([r.x, r.y], window.scale),
            PhysicalPosition::new(-825, -30)
        );
    }

    #[test]
    fn decorated_panel_fits_on_offset_display_even_at_an_edge() {
        let origin = PhysicalPosition::new(3840, 1097);
        let screen = PhysicalSize::new(1680, 1050);
        let outer = PhysicalSize::new(336, 284);
        let inside = PhysicalPosition::new(4758, 1252);
        assert_eq!(fit_panel(inside, outer, origin, screen), inside);
        assert_eq!(
            fit_panel(PhysicalPosition::new(5200, 1902), outer, origin, screen),
            PhysicalPosition::new(5184, 1863)
        );
        assert_eq!(
            fit_panel(inside, PhysicalSize::new(2000, 1200), origin, screen),
            origin
        );
    }
}
