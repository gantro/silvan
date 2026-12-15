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
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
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
    Close,
    Resize([u32; 2]),
    Theme(Option<ColorScheme>),
    RecreateDevice,
    #[cfg(feature = "hot-reload")]
    Stylesheet(Result<Arc<silvan_core::Stylesheet>, StylesheetError>),
}

/// Last successful presentation for this logical window, including native exposes.
#[cfg(feature = "devtools")]
#[derive(Clone, Debug)]
pub struct Presentation {
    pub frames: u64,
    pub at: Instant,
    pub adapter: Arc<wgpu::AdapterInfo>,
    pub scale: f64,
    pub physical_size: [u32; 2],
}
enum Event<M> {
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

/// A thread-safe address for one logical window. Closing the window retires its address.
pub struct WindowHandle<M: Send + 'static> {
    key: u64,
    open: Arc<AtomicBool>,
    proxy: EventLoopProxy<Event<M>>,
    #[cfg(feature = "devtools")]
    presentation: Arc<std::sync::Mutex<Option<Presentation>>>,
}
impl<M: Send + 'static> Clone for WindowHandle<M> {
    fn clone(&self) -> Self {
        Self {
            key: self.key,
            open: self.open.clone(),
            proxy: self.proxy.clone(),
            #[cfg(feature = "devtools")]
            presentation: self.presentation.clone(),
        }
    }
}
impl<M: Send + 'static> WindowHandle<M> {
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
    /// Close directly, including after a deferred native close request.
    pub fn close(&self) -> bool {
        self.command(Command::Close)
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
    /// Rebuild the device and all surfaces that currently share it.
    pub fn recreate_device(&self) -> bool {
        self.command(Command::RecreateDevice)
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
        if self.picking
            && let Some(window) = &self.native
        {
            window.set_visible(false);
        }
    }
}
impl<M: Send + 'static> Pane<'_, M> {
    fn notify(&mut self, event: InputWindowEvent<M>) -> Result<WindowAction, RenderError> {
        match &mut self.content {
            Content::Input(input, handler) => Ok(handler(event, &mut input.view, &self.handle)?),
            Content::Scene(handler) if matches!(event, InputWindowEvent::Presented) => Ok(handler(
                SceneEvent::Presented,
                self.native.as_ref().unwrap().scale_factor(),
            )),
            _ => Ok(WindowAction::Keep),
        }
    }
    fn synchronize(&mut self) {
        if let (Some(window), Content::Input(input, _)) = (&self.native, &mut self.content) {
            input.synchronize(window);
            #[cfg(feature = "accessibility")]
            if let Some(adapter) = &mut self.adapter {
                adapter.update_if_active(|| input.view.accessibility_tree(window.scale_factor()));
            }
        }
    }
    fn invalidate(&mut self, update: SceneUpdate) {
        // Cursor, IME and accessibility follow input immediately. Build the
        // display list once at redraw, even for a burst of ordered events.
        self.synchronize();
        self.update = update;
        self.frames.invalidate();
    }
    fn flush_input(&mut self) -> Result<(), RenderError> {
        self.flush_samples()?;
        if let Content::Input(input, _) = &mut self.content
            && input.advance_wheel(None)?
        {
            self.invalidate(SceneUpdate::Repaint);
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
                self.invalidate(SceneUpdate::Repaint);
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
                self.invalidate(SceneUpdate::Replace);
            }
            WindowAction::Refresh => {
                if let Content::Input(input, _) = &mut self.content {
                    input.view.refresh()?;
                }
                self.invalidate(SceneUpdate::Repaint);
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
            self.invalidate(SceneUpdate::Repaint);
        }
        self.apply(action)
    }
    fn open(
        &mut self,
        events: &ActiveEventLoop,
        desktop_theme: Option<ColorScheme>,
    ) -> Result<bool, RenderError> {
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_visible(false)
            .with_inner_size(LogicalSize::new(self.size[0], self.size[1]));
        let window = Arc::new(events.create_window(attrs)?);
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
        self.frames.invalidate();
        window.set_visible(true);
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
        let events = EventLoop::<Event<M>>::with_user_event()
            .build()
            .map_err(|e| SetupError::Host(Box::new(e)))?;
        Ok(Self {
            events,
            app: Desktop {
                desktop_theme: None,
                panes: vec![],
                textures: Default::default(),
                generation: 0,
                error: None,
            },
        })
    }
    pub fn set_external_textures(&mut self, textures: ExternalTextures) {
        self.app.textures = textures
    }
    fn pane(&mut self, handle: &WindowHandle<M>) -> Result<&mut Pane<'a, M>, RequestError> {
        self.app
            .panes
            .get_mut(handle.key as usize)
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
        let input = DesktopInput::new(view, clear);
        let scene = input.scene();
        self.insert(
            title,
            size,
            scene,
            Content::Input(Box::new(input), Box::new(handler)),
        )
    }
    pub(crate) fn add_scene(
        &mut self,
        title: &str,
        size: [u32; 2],
        scene: DisplayList,
        update: impl FnMut(SceneEvent<'_>, f64) -> WindowAction + 'a,
    ) {
        self.insert(title, size, scene, Content::Scene(Box::new(update)));
    }
    fn insert(
        &mut self,
        title: &str,
        size: [u32; 2],
        scene: DisplayList,
        content: Content<'a, M>,
    ) -> WindowHandle<M> {
        // All logical addresses are allocated before run(). Native IDs may change on resume.
        let handle = WindowHandle {
            key: self.app.panes.len() as u64,
            open: Arc::new(AtomicBool::new(true)),
            proxy: self.events.create_proxy(),
            #[cfg(feature = "devtools")]
            presentation: Default::default(),
        };
        self.app.panes.push(Pane {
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
        self.events
            .run_app(&mut self.app)
            .map_err(|e| Error::Fatal(Box::new(e)))?;
        self.app.error.map_or(Ok(()), |e| Err(Error::Fatal(e)))
    }
}
struct Desktop<'a, M: Send + 'static> {
    desktop_theme: Option<ColorScheme>,
    panes: Vec<Pane<'a, M>>,
    textures: ExternalTextures,
    generation: u64,
    error: Option<RenderError>,
}
impl<M: Send + 'static> Desktop<'_, M> {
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
        match result {
            Ok(true) => return true,
            Ok(false) => {
                self.panes.remove(i);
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
                p.frames.invalidate();
            }
        }
    }
    fn surface(&mut self, i: usize, events: &ActiveEventLoop) -> Result<Surface, RenderError> {
        let pane = &self.panes[i];
        let window = pane.native.as_ref().unwrap();
        for other in self.panes.iter().filter_map(|p| p.surface.as_ref()) {
            if let Some(gpu) = other.gpu.try_shared_surface(window.clone(), &pane.scene)? {
                return Ok(Surface::new(gpu, other.generation));
            }
        }
        let instance =
            wgpu::Instance::new(wgpu::InstanceDescriptor::new_with_display_handle_from_env(
                Box::new(events.owned_display_handle()),
            ));
        let gpu =
            SurfaceRenderer::on_instance(instance, window.clone(), &pane.scene, &self.textures)?;
        self.generation += 1;
        let generation = self.generation;
        let proxy = pane.handle.proxy.clone();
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
        if let Some(s) = &mut pane.surface {
            if pane.update != SceneUpdate::Clean {
                s.gpu.set_scene(&pane.scene)?;
            }
        } else {
            let mut s = self.surface(i, events)?;
            s.gpu.set_frame_latency(self.panes[i].frame_latency);
            self.panes[i].surface = Some(s);
        }
        let pane = &mut self.panes[i];
        pane.update = SceneUpdate::Clean;
        let s = pane.surface.as_mut().unwrap();
        let draw = s.gpu.draw(size.into(), window.scale_factor() as f32, || {
            window.pre_present_notify()
        });
        let status = match draw {
            Ok(status) => status,
            Err(err) => {
                if matches!(pane.content, Content::Scene(_)) {
                    return Err(err);
                }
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
                        frames: last.as_ref().map_or(1, |p| p.frames + 1),
                        at: Instant::now(),
                        adapter: s.adapter.clone(),
                        scale: window.scale_factor(),
                        physical_size: size.into(),
                    });
                }
                let action = pane.notify(InputWindowEvent::Presented)?;
                if let Content::Input(input, _) = &pane.content
                    && (input.scrolling() || input.view.layout.animations_active())
                {
                    pane.frames.invalidate();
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
            let scale = || p.native.as_ref().unwrap().scale_factor();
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
                && input.queue_wheel(*delta, p.native.as_ref().unwrap().scale_factor())
            {
                if input.scrolling() {
                    p.frames.invalidate();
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
        if matches!(event, WindowEvent::CloseRequested)
            && let Some(request) = &mut p.close_request
        {
            let message = request();
            let action = p.notify(InputWindowEvent::Message(message))?;
            return p.apply(action);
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
                    p.invalidate(SceneUpdate::Repaint);
                }
                WindowAction::Keep
            }
            Content::Scene(f) => f(SceneEvent::Window(event), w.scale_factor()),
        };
        if !p.apply(action)? {
            return Ok(false);
        }
        if let Some(start) = start {
            return self.draw(events, i, start);
        }
        match event {
            WindowEvent::CloseRequested => return Ok(false),
            WindowEvent::ThemeChanged(theme) => {
                return p.theme(ThemeSource::System, Some(scheme(*theme)));
            }
            WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                p.frames.invalidate()
            }
            WindowEvent::Occluded(hidden) => {
                p.occluded = *hidden;
                if !hidden {
                    p.frames.invalidate();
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
            Command::Close => Ok(false),
            Command::Resize(size) => {
                p.size = size;
                if let Some(window) = &p.native {
                    let _ = window.request_inner_size(LogicalSize::new(size[0], size[1]));
                }
                Ok(true)
            }
            Command::Theme(value) => p.theme(ThemeSource::Application, value),
            Command::RecreateDevice => {
                if let Some(s) = &p.surface {
                    let generation = s.generation;
                    self.recover(generation);
                }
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
            accesskit_winit::WindowEvent::InitialTreeRequested => p.synchronize(),
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                if input.view.accessibility_action(&request)? {
                    p.invalidate(SceneUpdate::Repaint);
                }
            }
        }
        Ok(true)
    }
}
impl<M: Send + 'static> ApplicationHandler<Event<M>> for Desktop<'_, M> {
    fn resumed(&mut self, e: &ActiveEventLoop) {
        let theme = self.desktop_theme;
        self.each_pane(e, |p| {
            if p.native.is_none() {
                p.open(e, theme)
            } else {
                Ok(true)
            }
        });
    }
    fn suspended(&mut self, events: &ActiveEventLoop) {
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
            Event::Lost(g) => self.recover(g),
            Event::TexturesChanged(queued) => {
                queued.store(false, Ordering::Release);
                self.each_pane(e, |pane| {
                    if let Some(s) = &pane.surface
                        && s.gpu.surfaces_changed()?
                    {
                        pane.frames.invalidate();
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
