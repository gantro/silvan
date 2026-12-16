use std::{
    fmt::Debug,
    sync::{Arc, Mutex},
};

use crate::{
    DisplayList, RenderError,
    renderer::{self, PreparedScene, Renderer},
};

/// Requested maximum frames in flight for a VSync surface. Drivers may clamp this hint.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
#[repr(u32)]
pub enum FrameLatency {
    /// Minimize queuing. Acquiring the next frame may block the UI thread.
    One = 1,
    /// Allow overlap between CPU and GPU work.
    #[default]
    Two = 2,
}

fn surface_config(
    surface: &wgpu::Surface<'_>,
    adapter: &wgpu::Adapter,
) -> Option<wgpu::SurfaceConfiguration> {
    let mut config = surface.get_default_config(adapter, 1, 1)?;
    config.present_mode = wgpu::PresentMode::Fifo;
    config.desired_maximum_frame_latency = FrameLatency::default() as u32;
    Some(config)
}

pub enum FrameStatus {
    Presented,
    Retry,
    Occluded,
    SurfaceLost,
    DeviceLost,
}

/// Per-window GPU state. The platform retains the CPU scene for surface recovery.
pub struct SurfaceRenderer {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    configured: bool,
    renderer: Arc<Mutex<Renderer>>,
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    scene: PreparedScene,
}

impl SurfaceRenderer {
    pub fn new<W>(window: Arc<W>, scene: &DisplayList) -> Result<Self, RenderError>
    where
        W: wgpu::DisplayAndWindowHandle + Debug + Send + Sync + 'static,
    {
        Self::with_textures(window, scene, &crate::ExternalTextures::default())
    }
    pub fn with_textures<W>(
        window: Arc<W>,
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Self, RenderError>
    where
        W: wgpu::DisplayAndWindowHandle + Debug + Send + Sync + 'static,
    {
        let instance = wgpu::Instance::new(
            wgpu::InstanceDescriptor::new_with_display_handle_from_env(Box::new(window.clone())),
        );
        Self::on_instance(instance, window, scene, textures)
    }

    /// Use an event-loop display handle so a shared device does not retain its first window.
    pub fn on_instance<W>(
        instance: wgpu::Instance,
        window: Arc<W>,
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Self, RenderError>
    where
        W: wgpu::DisplayAndWindowHandle + Debug + Send + Sync + 'static,
    {
        let surface = instance.create_surface(window)?;
        let adapter = silvan_schema::profile::RenderMetric::AdapterNs
            .measure(|| renderer::adapter(&instance, Some(&surface)))?;
        let mut config =
            surface_config(&surface, &adapter).ok_or("adapter cannot present to the window")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(wgpu::TextureFormat::has_srgb_suffix)
            .ok_or("surface has no sRGB render format")?;
        let mut renderer = Renderer::new(&adapter, config.format, textures, false)?;
        let scene = renderer.prepare(scene, 1.0, None)?;
        Ok(Self {
            surface,
            config,
            configured: false,
            renderer: Arc::new(Mutex::new(renderer)),
            instance,
            adapter,
            scene,
        })
    }

    /// Create a second surface on the same device. CPU assets, GPU glyph caches and
    /// producer textures can be reused. Resize and presentation state stay per window.
    pub fn shared_surface<W>(
        &self,
        window: Arc<W>,
        scene: &DisplayList,
    ) -> Result<Self, RenderError>
    where
        W: wgpu::DisplayAndWindowHandle + Debug + Send + Sync + 'static,
    {
        self.try_shared_surface(window, scene)?
            .ok_or_else(|| "surface is incompatible with the shared device".into())
    }
    /// An incompatible surface can select another adapter. Scene errors propagate to the caller.
    pub fn try_shared_surface<W>(
        &self,
        window: Arc<W>,
        scene: &DisplayList,
    ) -> Result<Option<Self>, RenderError>
    where
        W: wgpu::DisplayAndWindowHandle + Debug + Send + Sync + 'static,
    {
        let surface = self.instance.create_surface(window)?;
        if !self.adapter.is_surface_supported(&surface)
            || !surface
                .get_capabilities(&self.adapter)
                .formats
                .contains(&self.config.format)
        {
            return Ok(None);
        }
        let Some(mut config) = surface_config(&surface, &self.adapter) else {
            return Ok(None);
        };
        config.format = self.config.format;
        let scene = self
            .renderer
            .lock()
            .map_err(|_| "renderer lock poisoned")?
            .prepare(scene, 1., None)?;
        Ok(Some(Self {
            surface,
            config,
            configured: false,
            renderer: self.renderer.clone(),
            instance: self.instance.clone(),
            adapter: self.adapter.clone(),
            scene,
        }))
    }
    /// Apply a new queue depth on the next draw of this window only.
    pub fn set_frame_latency(&mut self, latency: FrameLatency) {
        if self.config.desired_maximum_frame_latency != latency as u32 {
            self.config.desired_maximum_frame_latency = latency as u32;
            self.configured = false;
        }
    }

    /// Wake the native event loop when the shared device needs to be recreated.
    pub fn on_device_lost(&self, notify: impl Fn() + Send + 'static) -> Result<(), RenderError> {
        let renderer = self.renderer.lock().map_err(|_| "renderer lock poisoned")?;
        renderer
            .device
            .set_device_lost_callback(move |_, _| notify());
        Ok(())
    }
    pub fn adapter_info(&self) -> wgpu::AdapterInfo {
        self.adapter.get_info()
    }
    /// Adopt new registrations before preparing a new scene or shared window.
    /// The desktop host does this automatically.
    pub fn sync_textures(&self, textures: &crate::ExternalTextures) -> Result<(), RenderError> {
        self.renderer
            .lock()
            .map_err(|_| "renderer lock poisoned")?
            .sync_textures(textures)
    }
    /// Inspect this device's registration without creating a target.
    pub fn texture_status(
        &self,
        id: silvan_schema::canvas::ExternalTextureId,
    ) -> Result<crate::TextureStatus, RenderError> {
        Ok(self
            .renderer
            .lock()
            .map_err(|_| "renderer lock poisoned")?
            .external
            .status(id))
    }
    pub fn set_scene(&mut self, scene: &DisplayList) -> Result<(), RenderError> {
        self.scene = self
            .renderer
            .lock()
            .map_err(|_| "renderer lock poisoned")?
            .prepare(scene, self.scene.scale, Some(&mut self.scene))?;
        Ok(())
    }

    /// Check the visible bindings of this window, independently of other
    /// windows sharing the device. Reap retired resources even while idle.
    pub fn surfaces_changed(&self) -> Result<bool, RenderError> {
        Ok(self
            .renderer
            .lock()
            .map_err(|_| "renderer lock poisoned")?
            .surfaces_changed(&self.scene))
    }
    pub fn draw(
        &mut self,
        [width, height]: [u32; 2],
        scale: f32,
        before_present: impl FnOnce(),
    ) -> Result<FrameStatus, RenderError> {
        if width == 0 || height == 0 {
            return Ok(FrameStatus::Occluded);
        }
        let mut renderer = self.renderer.lock().map_err(|_| "renderer lock poisoned")?;
        if !self.configured || self.config.width != width || self.config.height != height {
            renderer.validate_size([width, height])?;
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&renderer.device, &self.config);
            self.configured = true;
        }
        renderer.refresh_scale(&mut self.scene, scale)?;
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(frame) => frame,
            wgpu::CurrentSurfaceTexture::Suboptimal(frame) => {
                self.configured = false;
                frame
            }
            wgpu::CurrentSurfaceTexture::Outdated => {
                self.configured = false;
                return Ok(FrameStatus::Retry);
            }
            wgpu::CurrentSurfaceTexture::Lost => return Ok(FrameStatus::SurfaceLost),
            wgpu::CurrentSurfaceTexture::Timeout => return Ok(FrameStatus::Retry),
            wgpu::CurrentSurfaceTexture::Occluded => return Ok(FrameStatus::Occluded),
            wgpu::CurrentSurfaceTexture::Validation => {
                return Err("surface acquisition failed validation".into());
            }
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        renderer.encode(
            &mut self.scene,
            &mut encoder,
            &view,
            [width, height],
            scale,
            None,
        )?;
        let queue = renderer.queue.clone();
        if queue.submit([encoder.finish()]).is_none() {
            return Ok(FrameStatus::DeviceLost);
        }
        drop(renderer);
        before_present();
        queue.present(frame);
        Ok(FrameStatus::Presented)
    }
}
