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
    #[cfg(feature = "devtools")]
    timer: Option<crate::timing::Timer>,
    #[cfg(feature = "devtools")]
    pub last_profile: Option<crate::SurfaceProfile>,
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
        Self::on_instance_with_profiling(instance, window, scene, textures, false)
    }
    /// Opt into desktop timestamps when creating a device for a replay.
    pub fn on_instance_with_profiling<W>(
        instance: wgpu::Instance,
        window: Arc<W>,
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
        profiling: bool,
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
        let renderer = Renderer::new(
            &adapter,
            config.format,
            textures,
            profiling && cfg!(feature = "devtools"),
        )?;
        Self::from_renderer(instance, adapter, surface, config, renderer, scene)
    }

    fn from_renderer(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        surface: wgpu::Surface<'static>,
        config: wgpu::SurfaceConfiguration,
        mut renderer: Renderer,
        scene: &DisplayList,
    ) -> Result<Self, RenderError> {
        let scene = renderer.prepare(scene, 1.0, None)?;
        Ok(Self {
            #[cfg(feature = "devtools")]
            timer: crate::timing::Timer::new(&renderer.device),
            #[cfg(feature = "devtools")]
            last_profile: None,
            surface,
            config,
            configured: false,
            renderer: Arc::new(Mutex::new(renderer)),
            instance,
            adapter,
            scene,
        })
    }

    /// Rebuild a healthy DX12 renderer on request. Real device loss always goes
    /// through adapter discovery. A failed health check requests that path too.
    #[cfg(windows)]
    pub fn recreate_dx12<W>(
        self,
        window: Arc<W>,
        scene: &DisplayList,
        textures: &crate::ExternalTextures,
    ) -> Result<Option<Self>, RenderError>
    where
        W: wgpu::DisplayAndWindowHandle + Debug + Send + Sync + 'static,
    {
        let Some((device, queue, profiling)) = self.reopen_dx12() else {
            return Ok(None);
        };
        let (instance, adapter, config) = (
            self.instance.clone(),
            self.adapter.clone(),
            self.config.clone(),
        );
        // Destroy the old swap chain before the same HWND acquires a new one.
        drop(self);
        let surface = instance.create_surface(window)?;
        let renderer =
            Renderer::with_device(&adapter, profiling, device, queue, config.format, textures)?;
        Self::from_renderer(instance, adapter, surface, config, renderer, scene).map(Some)
    }

    #[cfg(windows)]
    fn reopen_dx12(&self) -> Option<(wgpu::Device, wgpu::Queue, bool)> {
        type Dx = wgpu::hal::api::Dx12;
        let renderer = self.renderer.lock().ok()?;
        let device = &renderer.device;
        let desc = Renderer::descriptor(&self.adapter, renderer.profiling);
        // SAFETY: Both interfaces come from this adapter's live wgpu device.
        // Clone COM references while guarded, never close driver-owned handles.
        let (raw, queue) = unsafe {
            let hal = device.as_hal::<Dx>()?;
            (hal.raw_device().clone(), hal.raw_queue().clone())
        };
        device
            .poll(wgpu::PollType::Wait {
                submission_index: None,
                timeout: Some(std::time::Duration::from_secs(10)),
            })
            .ok()?;
        // SAFETY: The device is healthy, its queue has drained, and the adapter,
        // feature set and limits match the original creation. The HAL takes
        // ownership of the cloned references. All wgpu resources are fresh.
        unsafe {
            raw.GetDeviceRemovedReason().ok()?;
            let hal = self
                .adapter
                .as_hal::<Dx>()?
                .device_from_raw(
                    raw,
                    queue,
                    desc.required_features,
                    &desc.required_limits,
                    &desc.memory_hints,
                )
                .ok()?;
            let (device, queue) = self.adapter.create_device_from_hal::<Dx>(hal, &desc).ok()?;
            Some((device, queue, renderer.profiling))
        }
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
            #[cfg(feature = "devtools")]
            timer: if self.timer.is_some() {
                crate::timing::Timer::new(
                    &self
                        .renderer
                        .lock()
                        .map_err(|_| "renderer lock poisoned")?
                        .device,
                )
            } else {
                None
            },
            #[cfg(feature = "devtools")]
            last_profile: None,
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
        #[cfg(feature = "devtools")]
        let acquired = std::time::Instant::now();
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
        #[cfg(feature = "devtools")]
        let encoding = std::time::Instant::now();
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = renderer.device.create_command_encoder(&Default::default());
        #[cfg(feature = "devtools")]
        let queries = self.timer.as_ref().map(|t| (&t.queries, true));
        #[cfg(not(feature = "devtools"))]
        let queries = None;
        let _draws = renderer.encode(
            &mut self.scene,
            &mut encoder,
            &view,
            [width, height],
            scale,
            queries,
        )?;
        let queue = renderer.queue.clone();
        #[cfg(feature = "devtools")]
        let gpu = Arc::new(std::sync::OnceLock::new());
        #[cfg(feature = "devtools")]
        if let Some(timer) = &self.timer {
            timer.finish(
                &mut encoder,
                &renderer.device,
                queue.get_timestamp_period(),
                gpu.clone(),
            );
        }
        let commands = encoder.finish();
        #[cfg(feature = "devtools")]
        let submitting = std::time::Instant::now();
        if queue.submit([commands]).is_none() {
            return Ok(FrameStatus::DeviceLost);
        }
        #[cfg(feature = "devtools")]
        {
            let submitted = std::time::Instant::now();
            self.last_profile = Some(crate::SurfaceProfile {
                acquire: encoding - acquired,
                encode: submitting - encoding,
                submit: submitted - submitting,
                submitted,
                draws: _draws,
                gpu,
            });
        }
        drop(renderer);
        before_present();
        queue.present(frame);
        Ok(FrameStatus::Presented)
    }

    /// Drain asynchronous timing callbacks outside a measured interval.
    #[cfg(feature = "devtools")]
    pub fn drain(&self) -> Result<crate::DeviceSnapshot, RenderError> {
        let mut renderer = self.renderer.lock().map_err(|_| "renderer lock poisoned")?;
        renderer.collect_retired_textures();
        renderer.device.poll(wgpu::PollType::Wait {
            submission_index: None,
            timeout: Some(std::time::Duration::from_secs(10)),
        })?;
        #[cfg(any(feature = "slug", feature = "raster-text"))]
        let glyph_bytes = renderer.glyphs.stats.raster_bytes + renderer.glyphs.stats.slug_bytes;
        #[cfg(not(any(feature = "slug", feature = "raster-text")))]
        let glyph_bytes = 0;
        Ok(crate::DeviceSnapshot {
            allocated_bytes: renderer
                .device
                .generate_allocator_report()
                .map(|r| r.total_allocated_bytes),
            glyph_bytes,
            producer_bindings: renderer.external.entries.len(),
            producer_targets: renderer.external.target_count(),
        })
    }
}
