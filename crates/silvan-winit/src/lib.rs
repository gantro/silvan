//! Native event-loop integration, window lifecycle and input translation.
//!
//! Schedule frames for windows with pending work and keep surface state per window.

mod scheduler;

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
    let events = EventLoop::new()?;
    let mut app = App {
        title,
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
    title: &'a str,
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
        let scale = self
            .window
            .as_ref()
            .expect("event for an active window")
            .scale_factor();
        match (self.update)(event, scale) {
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
            None => self
                .gpu
                .insert(SurfaceRenderer::new(window.clone(), &self.scene)?),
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

impl<F: FnMut(SceneEvent<'_>, f64) -> WindowAction> ApplicationHandler for App<'_, F> {
    fn resumed(&mut self, events: &ActiveEventLoop) {
        if self.window.is_some() {
            return;
        }
        let attrs = Window::default_attributes()
            .with_title(self.title)
            .with_inner_size(LogicalSize::new(self.logical_size[0], self.logical_size[1]));
        match events.create_window(attrs) {
            Ok(window) => {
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
        self.window = None;
        self.frames = FrameScheduler::default();
    }

    fn window_event(&mut self, events: &ActiveEventLoop, id: WindowId, event: event::WindowEvent) {
        if self.window.as_ref().is_none_or(|window| window.id() != id) {
            return;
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
