use std::{fmt::Debug, sync::Arc};

use crate::{
    DisplayList, RenderError,
    renderer::{self, PreparedScene, Renderer},
};

pub enum FrameStatus {
    Presented,
    Retry,
    Occluded,
    SurfaceLost,
}

/// Per-window GPU state. The platform retains the CPU scene for surface recovery.
pub struct SurfaceRenderer {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    configured: bool,
    renderer: Renderer,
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
        let surface = instance.create_surface(window)?;
        let adapter = renderer::adapter(&instance, Some(&surface))?;
        let mut config = surface
            .get_default_config(&adapter, 1, 1)
            .ok_or("adapter cannot present to the window")?;
        config.format = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(wgpu::TextureFormat::has_srgb_suffix)
            .ok_or("surface has no sRGB render format")?;
        let mut renderer = Renderer::new(&adapter, config.format, textures)?;
        let scene = renderer.prepare(scene, 1.0)?;
        Ok(Self {
            surface,
            config,
            configured: false,
            renderer,
            scene,
        })
    }

    pub fn set_scene(&mut self, scene: &DisplayList) -> Result<(), RenderError> {
        self.scene = self.renderer.prepare(scene, self.scene.scale)?;
        Ok(())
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
        if !self.configured || self.config.width != width || self.config.height != height {
            self.renderer.validate_size([width, height])?;
            self.config.width = width;
            self.config.height = height;
            self.surface.configure(&self.renderer.device, &self.config);
            self.configured = true;
        }
        self.renderer.refresh_scale(&mut self.scene, scale)?;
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
        let mut encoder = self
            .renderer
            .device
            .create_command_encoder(&Default::default());
        self.renderer
            .encode(&self.scene, &mut encoder, &view, [width, height], scale)?;
        self.renderer
            .queue
            .submit([encoder.finish()])
            .ok_or("window submission failed")?;
        before_present();
        self.renderer.queue.present(frame);
        Ok(FrameStatus::Presented)
    }
}
