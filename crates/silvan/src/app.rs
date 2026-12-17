use crate::{
    Cascade, Color, Document, Font, FontRegistry, InputView, LayoutTree, Stylesheet,
    TextRenderMode, View,
};

use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};
#[derive(Clone)]
enum Asset {
    Icon(crate::Outline),
    Image(Arc<crate::Image>),
}

/// Configure a retained document or the shared defaults for a group of native windows.
#[must_use]
#[derive(Clone)]
pub struct App<'a> {
    #[cfg(all(feature = "desktop", feature = "devtools"))]
    replay_scale: Option<f64>,
    #[cfg(feature = "desktop")]
    position: Option<[f32; 2]>,
    title: String,
    size: [u32; 2],
    clear: Option<Color>,
    theme: Option<crate::ColorScheme>,
    #[cfg(feature = "desktop")]
    frame_latency: crate::FrameLatency,
    #[cfg(feature = "hot-reload")]
    watch: Option<std::path::PathBuf>,
    font: Option<Rc<RefCell<FontRegistry>>>,
    mode: TextRenderMode,
    sheets: Vec<&'a Stylesheet>,
    assets: HashMap<String, Asset>,
}

impl Default for App<'_> {
    fn default() -> Self {
        Self {
            #[cfg(all(feature = "desktop", feature = "devtools"))]
            replay_scale: None,
            title: "Silvan".into(),
            #[cfg(feature = "desktop")]
            position: None,
            size: [800, 600],
            clear: None,
            theme: None,
            #[cfg(feature = "desktop")]
            frame_latency: Default::default(),
            #[cfg(feature = "hot-reload")]
            watch: None,
            font: None,
            mode: TextRenderMode::Auto,
            sheets: Vec::new(),
            assets: HashMap::new(),
        }
    }
}

impl<'a> App<'a> {
    /// Profile a scripted replay on a borderless surface at a fixed logical
    /// scale. This does not change the monitor's actual DPI or refresh rate.
    #[cfg(all(feature = "desktop", feature = "devtools"))]
    pub fn profile_replay(mut self, scale: f64) -> Self {
        self.replay_scale = Some(scale);
        self
    }
    /// Start with an 800 × 600 logical viewport and automatic text rendering.
    /// Register a font before mounting or running the application.
    pub fn new() -> Self {
        Self::default()
    }

    /// Set the native window title.
    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    /// Set the initial width and height in logical pixels. Both must be positive.
    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.size = [width, height];
        self
    }
    /// Request a logical outer position for a window group member where supported.
    #[cfg(feature = "desktop")]
    pub fn position(mut self, x: f32, y: f32) -> Self {
        self.position = Some([x, y]);
        self
    }

    /// Request one or two frames in flight for this VSync window (default two).
    /// Each window inherits this setting and can override it in [Windows::open].
    /// The graphics backend may clamp the request.
    #[cfg(feature = "desktop")]
    pub fn frame_latency(mut self, latency: crate::FrameLatency) -> Self {
        self.frame_latency = latency;
        self
    }

    /// Set the window background behind the document.
    pub fn clear_color(mut self, color: Color) -> Self {
        self.clear = Some(color);
        self
    }

    /// Supply the face used for measurement and rendering.
    pub fn font(self, font: Font) -> Self {
        self.font_registry(font.into())
    }

    /// Supply named application faces in fallback order.
    pub fn font_registry(mut self, fonts: FontRegistry) -> Self {
        self.font = Some(Rc::new(RefCell::new(fonts)));
        self
    }

    /// Follow the system preference with None, or fix the document's color scheme.
    pub fn theme_override(mut self, theme: Option<crate::ColorScheme>) -> Self {
        self.theme = theme;
        self
    }
    /// Require a valid final author sheet at mount or open. Native windows keep the last
    /// successful sheet when a later edit fails and report the error to the handler.
    #[cfg(feature = "hot-reload")]
    pub fn watch_stylesheet(mut self, path: impl Into<std::path::PathBuf>) -> Self {
        self.watch = Some(path.into());
        self
    }
    /// Choose a glyph provider or let the renderer select from enabled providers.
    pub fn text_mode(mut self, mode: TextRenderMode) -> Self {
        self.mode = mode;
        self
    }

    /// Register a prepared SVG for intrinsic img layout and currentColor painting.
    pub fn icon(mut self, key: impl Into<String>, icon: crate::Outline) -> Self {
        self.assets.insert(key.into(), Asset::Icon(icon));
        self
    }

    /// Register RGBA pixels for img elements and CSS background-image URLs.
    pub fn image(mut self, key: impl Into<String>, image: Arc<crate::Image>) -> Self {
        self.assets.insert(key.into(), Asset::Image(image));
        self
    }

    /// Append an author stylesheet in cascade order.
    pub fn stylesheet(mut self, sheet: &'a Stylesheet) -> Self {
        self.sheets.push(sheet);
        self
    }

    /// Mount the root once and compute its initial layout without opening a window.
    pub fn mount(self, root: impl FnOnce() -> View) -> crate::Result<InputView<'a>> {
        #[cfg(feature = "hot-reload")]
        let sheet = self
            .watch
            .as_ref()
            .map(|path| crate::StylesheetFile::open(path).map(|(_, sheet)| sheet))
            .transpose()?;
        #[cfg(not(feature = "hot-reload"))]
        let sheet = None;
        self.mount_with_sheet(root, sheet)
    }
    fn mount_with_sheet(
        self,
        root: impl FnOnce() -> View,
        sheet: Option<Arc<Stylesheet>>,
    ) -> crate::Result<InputView<'a>> {
        if self.size.contains(&0) {
            return Err(crate::SetupError::InvalidSize.into());
        }
        let font = self.font.ok_or(crate::SetupError::MissingFont)?;
        #[cfg(feature = "macros")]
        let defaults = [crate::control_stylesheet()];
        #[cfg(not(feature = "macros"))]
        let defaults = [];
        let mut layout = LayoutTree::with_shared_fonts(Cascade::new(&defaults, &self.sheets), font);
        layout.set_theme_override(self.theme);
        if let Some(sheet) = sheet {
            layout.set_live_stylesheet(sheet);
        }
        for (key, asset) in self.assets {
            match asset {
                Asset::Icon(icon) => layout.set_icon(&key, Some(icon)),
                Asset::Image(image) => layout.set_image(&key, Some(image)),
            }
        }
        let mut document = Document::new();
        let id = document.try_mount(root())?;
        let mut view = InputView::new(document, id, layout, self.size.map(|n| n as f32), self.mode)
            .map_err(crate::SetupError::Layout)?;
        // Virtual tables first instantiate their visible cells during layout.
        // Their initial bindings must pass the same checks as the root template.
        if let Some(conflict) = view.document.take_key_conflict() {
            return Err(conflict.into());
        }
        Ok(view)
    }

    #[cfg(feature = "desktop")]
    /// Mount the root once and run the desktop event loop until the window closes.
    /// Call this on the main thread. Use [Self::windows] for multiple windows.
    pub fn run(self, root: impl FnOnce() -> View) -> crate::Result<()> {
        self.run_with(root, |_| Ok(crate::WindowAction::Keep))
    }

    /// Run the document with a callback after every successful presentation.
    #[cfg(feature = "desktop")]
    pub fn run_with(
        self,
        root: impl FnOnce() -> View,
        mut presented: impl FnMut(&mut InputView<'a>) -> crate::Result<crate::WindowAction> + 'a,
    ) -> crate::Result<()> {
        let mut windows = self.windows::<()>()?;
        windows.open(
            |app| app,
            root,
            move |event, view, _| match event {
                crate::InputWindowEvent::Presented => presented(view),
                _ => Ok(crate::WindowAction::Keep),
            },
        )?;
        windows.run()
    }

    /// Start one event loop. Each window inherits these settings and shares the registered assets.
    #[cfg(feature = "desktop")]
    pub fn windows<M: Send + 'static>(self) -> crate::Result<Windows<'a, M>> {
        Ok(Windows {
            defaults: self,
            native: silvan_winit::InputWindows::new()?,
            #[cfg(feature = "hot-reload")]
            watches: Default::default(),
        })
    }
}

/// Configure retained windows before entering the native event loop.
#[cfg(feature = "desktop")]
pub struct Windows<'a, M: Send + 'static> {
    defaults: App<'a>,
    native: silvan_winit::InputWindows<'a, M>,
    #[cfg(feature = "hot-reload")]
    watches: crate::hot_reload::Watches<M>,
}
#[cfg(feature = "desktop")]
impl<'a, M: Send + 'static> Windows<'a, M> {
    /// Mount an independent document and return its address for callbacks and background workers.
    ///
    /// Use [Self::opener] for windows created after [Self::run] starts.
    /// Returning `Err` from an established window's handler exits the
    /// shared event loop and makes [Self::run] return the error for the whole group.
    /// Use [crate::WindowAction::Close] to close just this window.
    ///
    /// For a recoverable error such as a failed save, keep the draft, clear the
    /// pending operation, set a status signal and return `Ok(WindowAction::Refresh)`.
    /// A worker can send its result back via [crate::WindowHandle::send]. Check
    /// that the saved revision is still current before resuming a deferred close.
    pub fn open(
        &mut self,
        configure: impl FnOnce(App<'a>) -> App<'a>,
        root: impl FnOnce() -> View,
        handler: impl FnMut(
            crate::InputWindowEvent<M>,
            &mut InputView<'a>,
            &crate::WindowHandle<M>,
        ) -> crate::Result<crate::WindowAction>
        + 'a,
    ) -> crate::Result<crate::WindowHandle<M>> {
        let settings = configure(self.defaults.clone());
        let spec = settings.window_spec(
            root,
            handler,
            #[cfg(feature = "hot-reload")]
            self.watches.clone(),
        )?;
        Ok(self.native.add_document(spec))
    }
    /// Obtain a UI-thread factory before handing the event loop to run.
    pub fn opener(&self) -> WindowOpener<'a, M> {
        WindowOpener {
            handoff: None,
            floating: false,
            defaults: self.defaults.clone(),
            queue: self.native.queue(),
            close_request: None,
            #[cfg(feature = "hot-reload")]
            watches: self.watches.clone(),
        }
    }
    /// Opt one window into receiving native close requests as application messages.
    /// Return `WindowAction::Close` to accept, `Keep` to cancel or `Refresh` to
    /// show a confirmation. A later `WindowHandle::close` bypasses the request.
    /// Windows without a handler close immediately.
    pub fn on_close_requested(
        &mut self,
        handle: &crate::WindowHandle<M>,
        message: impl FnMut() -> M + 'a,
    ) -> crate::Result<()> {
        Ok(self.native.on_close_requested(handle, message)?)
    }
    #[cfg(feature = "canvas")]
    pub fn set_external_textures(&mut self, textures: crate::canvas::ExternalTextures) {
        self.native.set_external_textures(textures);
    }
    pub fn run(self) -> crate::Result<()> {
        self.native.run()
    }
}

#[cfg(feature = "desktop")]
impl<'a> App<'a> {
    fn window_spec<M: Send + 'static>(
        self,
        root: impl FnOnce() -> View,
        handler: impl FnMut(
            crate::InputWindowEvent<M>,
            &mut InputView<'a>,
            &crate::WindowHandle<M>,
        ) -> crate::Result<crate::WindowAction>
        + 'a,
        #[cfg(feature = "hot-reload")] watches: crate::hot_reload::Watches<M>,
    ) -> crate::Result<silvan_winit::WindowSpec<'a, M>> {
        let latency = self.frame_latency;
        #[cfg(feature = "devtools")]
        let scale = self.replay_scale;
        let position = self.position;
        let (title, size, clear) = (self.title.clone(), self.size, self.clear);
        #[cfg(feature = "hot-reload")]
        let (mut watch, sheet) = self
            .watch
            .as_deref()
            .map(crate::StylesheetFile::open)
            .transpose()?
            .unzip();
        #[cfg(not(feature = "hot-reload"))]
        let sheet = None;
        let view = self.mount_with_sheet(root, sheet)?;
        #[cfg(feature = "hot-reload")]
        let handler = {
            let mut handler = handler;
            let mut subscription = None;
            move |event, view: &mut InputView<'a>, handle: &crate::WindowHandle<M>| {
                if matches!(event, crate::InputWindowEvent::Opened)
                    && let Some(file) = watch.take()
                {
                    subscription = Some(watches.subscribe(file, handle.clone()));
                }
                let _keep_alive = &subscription;
                handler(event, view, handle)
            }
        };
        let spec = silvan_winit::WindowSpec::new(title, size, view, clear, handler)
            .frame_latency(latency)
            .position(position);
        #[cfg(feature = "devtools")]
        if let Some(scale) = scale {
            return spec.profile_replay(scale);
        }
        Ok(spec)
    }
}

/// A clonable UI-thread factory backed by the running window group's defaults.
/// It does not own the event loop. Send workers a WindowHandle instead.
#[cfg(feature = "desktop")]
pub struct WindowOpener<'a, M: Send + 'static> {
    handoff: Option<Rc<silvan_winit::Handoff<'a>>>,
    floating: bool,
    defaults: App<'a>,
    queue: silvan_winit::WindowQueue<'a, M>,
    close_request: Option<Rc<dyn Fn() -> M + 'a>>,
    #[cfg(feature = "hot-reload")]
    watches: crate::hot_reload::Watches<M>,
}
#[cfg(feature = "desktop")]
impl<M: Send + 'static> Clone for WindowOpener<'_, M> {
    fn clone(&self) -> Self {
        Self {
            handoff: self.handoff.clone(),
            floating: self.floating,
            defaults: self.defaults.clone(),
            queue: self.queue.clone(),
            close_request: self.close_request.clone(),
            #[cfg(feature = "hot-reload")]
            watches: self.watches.clone(),
        }
    }
}
#[cfg(feature = "desktop")]
impl<'a, M: Send + 'static> WindowOpener<'a, M> {
    /// Open a floating tool panel above the requesting window. Positions use
    /// the owner's display scale. Native stacking and placement depend on the
    /// window manager. Close the panel before retiring its owner.
    pub fn with_floating_panel(mut self) -> Self {
        self.floating = true;
        self
    }

    /// Initialize a hidden destination from its owner after native and GPU setup.
    /// Commit model ownership last. Returning Err discards the staged window.
    /// Refresh the owner when handling the open reply.
    pub fn with_handoff(
        mut self,
        transfer: impl Fn(&mut InputView<'a>, &mut InputView<'a>) -> crate::Result<()> + 'a,
    ) -> Self {
        self.handoff = Some(Rc::new(transfer));
        self
    }
    /// Route title-bar and programmatic close requests to each new window.
    pub fn with_close_handler(mut self, message: impl Fn() -> M + 'a) -> Self {
        self.close_request = Some(Rc::new(message));
        self
    }
    /// Queue one document for a later UI turn. The owner receives the reply as
    /// a message. Ok(Some(handle)) means opened, Ok(None) means cancelled, and
    /// Err preserves the setup error. A retired owner suppresses creation.
    pub fn request_open(
        &self,
        owner: &crate::WindowHandle<M>,
        configure: impl FnOnce(App<'a>) -> App<'a> + 'a,
        root: impl FnOnce() -> View + 'a,
        handler: impl FnMut(
            crate::InputWindowEvent<M>,
            &mut InputView<'a>,
            &crate::WindowHandle<M>,
        ) -> crate::Result<crate::WindowAction>
        + 'a,
        reply: impl FnOnce(crate::OpenResult<M>) -> M + 'a,
    ) -> Result<crate::OpenRequest, crate::RequestError> {
        let settings = self.defaults.clone();
        let close = self.close_request.clone();
        let handoff = self.handoff.clone();
        let floating = self.floating;
        #[cfg(feature = "hot-reload")]
        let watches = self.watches.clone();
        self.queue.request(
            owner,
            move || {
                let mut spec = configure(settings).window_spec(
                    root,
                    handler,
                    #[cfg(feature = "hot-reload")]
                    watches,
                )?;
                if let Some(message) = close {
                    spec = spec.on_close_requested(move || message());
                }
                if let Some(transfer) = handoff {
                    spec = spec.handoff(transfer);
                }
                if floating {
                    spec = spec.floating_panel();
                }
                Ok(spec)
            },
            reply,
        )
    }
    /// Live resources at the previous event boundary, across this group.
    #[cfg(feature = "devtools")]
    pub fn resources(&self) -> crate::WindowResources {
        self.queue.resources()
    }
    #[cfg(all(feature = "devtools", feature = "hot-reload"))]
    pub fn stylesheet_subscriptions(&self) -> usize {
        self.watches.len()
    }
}
