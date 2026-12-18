//! Native event-loop integration, window lifecycle and input translation.
//!
//! Schedule frames for windows with pending work and keep surface state per window.

mod devices;
mod files;
mod input;
mod motion_preference;
#[cfg(target_os = "linux")]
mod portal;
mod scheduler;
mod scrollbar;
mod windows;
pub use files::{FileDialog, FileSelection};
pub use input::{
    DesktopPointer, run_input_window, run_input_window_with, run_input_window_with_textures,
};
#[cfg(feature = "devtools")]
pub use scheduler::RedrawState;
use silvan_wgpu::DisplayList;
pub use silvan_wgpu::FrameLatency;
pub use windows::{
    Handoff, InputWindowEvent, InputWindows, OpenRequest, OpenResult, SendError, WindowHandle,
    WindowPlacement, WindowQueue, WindowSpec,
};
#[cfg(feature = "devtools")]
pub use windows::{Presentation, WindowResources};
pub use winit::event;

#[non_exhaustive]
pub enum SceneEvent<'a> {
    Window(&'a event::WindowEvent),
    TextureRejected(silvan_wgpu::TextureError),
    SurfaceRejected(silvan_wgpu::SurfaceSizeError),
    Presented,
}

#[non_exhaustive]
pub enum WindowAction {
    Keep,
    /// Flush this document and submit a new scene.
    Refresh,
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
) -> Result<(), silvan_core::Error> {
    run_window_with_scale(title, logical_size, scene, |event, _| update(event))
}

/// Supply the current window scale with every event for logical-pixel hit testing.
pub fn run_window_with_scale(
    title: &str,
    logical_size: [u32; 2],
    scene: DisplayList,
    update: impl FnMut(SceneEvent<'_>, f64) -> WindowAction,
) -> Result<(), silvan_core::Error> {
    run_window_with_textures(title, logical_size, scene, Default::default(), update)
}
/// Create application texture views on the surface's device and recreate them after recovery.
pub fn run_window_with_textures(
    title: &str,
    logical_size: [u32; 2],
    scene: DisplayList,
    textures: silvan_wgpu::ExternalTextures,
    update: impl FnMut(SceneEvent<'_>, f64) -> WindowAction,
) -> Result<(), silvan_core::Error> {
    let mut windows = InputWindows::<()>::new()?;
    windows.set_external_textures(textures);
    windows.add_scene(title, logical_size, scene, update);
    windows.run()
}
