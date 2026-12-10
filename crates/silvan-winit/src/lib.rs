//! Native event-loop integration, window lifecycle and input translation.
//!
//! Schedule frames for windows with pending work and keep surface state per window.

mod input;
mod scheduler;
use input::DesktopInput;
pub use input::{run_input_window, run_input_window_with, run_input_window_with_textures};
#[cfg(feature = "accessibility")]
type UserEvent = accesskit_winit::Event;
#[cfg(not(feature = "accessibility"))]
type UserEvent = ();

use scheduler::{FrameScheduler, Wake};
use silvan_wgpu::{DisplayList, FrameStatus, RenderError, SurfaceRenderer};
use std::{sync::Arc, time::Instant};
pub use winit::event;
use winit::{
    application::ApplicationHandler,
    dpi::LogicalSize,
    event_loop::{ActiveEventLoop, ControlFlow, EventLoop},
    window::{Window, WindowId},
};

pub enum SceneEvent<'a> {
    Window(&'a event::WindowEvent),
    Presented,
}

pub enum WindowAction {
    Keep,
    Replace(DisplayList),
    Close,
}

/// Open a desktop window. Return a replacement list to invalidate the scene.
/// The logical size and display list use the same top-left coordinate system.
pub fn run_window(
    title: &str,
    logical_size: [u32; 2],
    scene: DisplayList,
    mut update: impl FnMut(SceneEvent<'_>) -> WindowAction,
) -> Result<(), RenderError> {
    run_window_with_scale(title, logical_size, scene, |event, _| update(event))
}

/// Supply the current window scale with every event for logical-pixel hit testing.
pub fn run_window_with_scale(
    title: &str,
    logical_size: [u32; 2],
    scene: DisplayList,
    update: impl FnMut(SceneEvent<'_>, f64) -> WindowAction,
) -> Result<(), RenderError> {
    run_window_with_textures(title, logical_size, scene, Default::default(), update)
}
/// Create application texture views on the surface's device and recreate them after recovery.
pub fn run_window_with_textures(
    title: &str,
    logical_size: [u32; 2],
    scene: DisplayList,
    textures: silvan_wgpu::ExternalTextures,
    update: impl FnMut(SceneEvent<'_>, f64) -> WindowAction,
) -> Result<(), RenderError> {
    run(title, logical_size, scene, update, None, textures)
}
fn run(
    title: &str,
    logical_size: [u32; 2],
    scene: DisplayList,
    update: impl FnMut(SceneEvent<'_>, f64) -> WindowAction,
    input: Option<DesktopInput<'_>>,
    textures: silvan_wgpu::ExternalTextures,
) -> Result<(), RenderError> {
    let events = EventLoop::<UserEvent>::with_user_event().build()?;
    let mut app = App {
        title: title.to_owned(),
        textures,
        input,
        #[cfg(feature = "accessibility")]
        proxy: events.create_proxy(),
        #[cfg(feature = "accessibility")]
        adapter: None,
        logical_size,
        scene,
        update,
        window: None,
        gpu: None,
        changed: false,
        occluded: false,
        frames: FrameScheduler::default(),
        error: None,
    };
    events.run_app(&mut app)?;
    app.error.map_or(Ok(()), Err)
}

struct App<'a, F> {
    title: String,
    textures: silvan_wgpu::ExternalTextures,
    input: Option<DesktopInput<'a>>,
    #[cfg(feature = "accessibility")]
    proxy: winit::event_loop::EventLoopProxy<UserEvent>,
    #[cfg(feature = "accessibility")]
    adapter: Option<accesskit_winit::Adapter>,
    logical_size: [u32; 2],
    scene: DisplayList,
    update: F,
    window: Option<Arc<Window>>,
    gpu: Option<SurfaceRenderer>,
    changed: bool,
    occluded: bool,
    frames: FrameScheduler,
    error: Option<RenderError>,
}

impl<F: FnMut(SceneEvent<'_>, f64) -> WindowAction> App<'_, F> {
    fn dispatch(&mut self, events: &ActiveEventLoop, event: SceneEvent<'_>) -> bool {
        let window = self.window.as_ref().expect("event for an active window");
        let action = if let Some(input) = &mut self.input {
            match input.dispatch(window, event) {
                Ok(action) => {
                    #[cfg(feature = "accessibility")]
                    if matches!(action, WindowAction::Replace(_))
                        && let Some(adapter) = &mut self.adapter
                    {
                        adapter.update_if_active(|| {
                            input.view.accessibility_tree(window.scale_factor())
                        });
                    }
                    action
                }
                Err(e) => {
                    self.error = Some(e.into());
                    WindowAction::Close
                }
            }
        } else {
            (self.update)(event, window.scale_factor())
        };
        self.apply(events, action)
    }
    fn apply(&mut self, events: &ActiveEventLoop, action: WindowAction) -> bool {
        match action {
            WindowAction::Keep => {}
            WindowAction::Replace(scene) => {
                self.scene = scene;
                self.changed = true;
                self.frames.invalidate();
            }
            WindowAction::Close => {
                events.exit();
                return false;
            }
        }
        true
    }

    fn draw(&mut self, events: &ActiveEventLoop) -> Result<(), RenderError> {
        self.frames.redraw_received();
        let window = self.window.as_ref().expect("redraw for an active window");
        let size = window.inner_size();
        if self.occluded || size.width == 0 || size.height == 0 {
            return Ok(());
        }
        let gpu = match &mut self.gpu {
            Some(gpu) => {
                if self.changed {
                    gpu.set_scene(&self.scene)?;
                }
                gpu
            }
            None => self.gpu.insert(SurfaceRenderer::with_textures(
                window.clone(),
                &self.scene,
                &self.textures,
            )?),
        };
        self.changed = false;
        match gpu.draw(size.into(), window.scale_factor() as f32, || {
            window.pre_present_notify()
        })? {
            FrameStatus::Presented => {
                self.dispatch(events, SceneEvent::Presented);
            }
            FrameStatus::Retry => self.frames.retry(Instant::now()),
            FrameStatus::SurfaceLost => {
                self.gpu = None;
                self.frames.retry(Instant::now());
            }
            FrameStatus::Occluded => {}
        }
        Ok(())
    }
}

impl<F: FnMut(SceneEvent<'_>, f64) -> WindowAction> ApplicationHandler<UserEvent> for App<'_, F> {
    #[cfg(feature = "accessibility")]
    fn user_event(&mut self, events: &ActiveEventLoop, event: UserEvent) {
        let (Some(window), Some(input), Some(adapter)) =
            (&self.window, &mut self.input, &mut self.adapter)
        else {
            return;
        };
        if window.id() != event.window_id {
            return;
        }
        let action = match event.window_event {
            accesskit_winit::WindowEvent::AccessibilityDeactivated => return,
            accesskit_winit::WindowEvent::InitialTreeRequested => WindowAction::Keep,
            accesskit_winit::WindowEvent::ActionRequested(request) => {
                match input.view.accessibility_action(&request) {
                    Ok(true) => {
                        input.synchronize(window);
                        WindowAction::Replace(input.view.scene(input.clear))
                    }
                    Ok(false) => return,
                    Err(e) => {
                        self.error = Some(e.into());
                        WindowAction::Close
                    }
                }
            }
        };
        adapter.update_if_active(|| input.view.accessibility_tree(window.scale_factor()));
        self.apply(events, action);
    }
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(&self.title)
            .with_visible(self.input.is_none())
            .with_inner_size(LogicalSize::new(self.logical_size[0], self.logical_size[1]));
        match events.create_window(attrs) {
            Ok(window) => {
                if let Some(input) = &mut self.input {
                    #[cfg(feature = "accessibility")]
                    {
                        self.adapter = Some(accesskit_winit::Adapter::with_event_loop_proxy(
                            events,
                            &window,
                            self.proxy.clone(),
                        ));
                    }
                    input.created(&window);
                    window.set_visible(true);
                }
                self.window = Some(Arc::new(window));
                self.occluded = false;
                self.frames.invalidate();
            }
            Err(error) => {
                self.error = Some(error.into());
                events.exit();
            }
        }
    }

    fn suspended(&mut self, _: &ActiveEventLoop) {
        self.gpu = None;
        #[cfg(feature = "accessibility")]
        {
            self.adapter = None;
        }
        self.window = None;
        self.frames = FrameScheduler::default();
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: event::WindowEvent) {
        if self.window.as_ref().is_none_or(|window| window.id() != id) {
            return;
        }
        #[cfg(feature = "accessibility")]
        if let Some(adapter) = &mut self.adapter {
            adapter.process_event(self.window.as_ref().unwrap(), &event);
        }
        if !self.dispatch(events, SceneEvent::Window(&event)) {
            return;
        }
        match event {
            event::WindowEvent::CloseRequested => events.exit(),
            event::WindowEvent::Resized(_) | event::WindowEvent::ScaleFactorChanged { .. } => {
                self.frames.invalidate()
            }
            event::WindowEvent::Occluded(hidden) => {
                self.occluded = hidden;
                if !hidden {
                    self.frames.invalidate();
                }
            }
            event::WindowEvent::RedrawRequested => {
                if let Err(error) = self.draw(events) {
                    self.error = Some(error);
                    events.exit();
                }
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, events: &ActiveEventLoop) {
        let Some(window) = &self.window else { return };
        let size = window.inner_size();
        let drawable = !self.occluded && size.width > 0 && size.height > 0;
        events.set_control_flow(match self.frames.next(drawable, Instant::now()) {
            Wake::Wait => ControlFlow::Wait,
            Wake::At(at) => ControlFlow::WaitUntil(at),
            Wake::Request => {
                window.request_redraw();
                ControlFlow::Wait
            }
        });
    }
}
