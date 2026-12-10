use crate::RenderError;
use silvan_schema::canvas::ExternalTextureId;
use std::collections::HashMap;

/// RGB encoding after the view's sRGB decode, relative to its linear alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureAlpha {
    Straight,
    Premultiplied,
}
type Producer = Box<dyn Fn(&wgpu::Device, &wgpu::Queue) -> Result<wgpu::TextureView, RenderError>>;
/// Producers run once on each new renderer device, including after surface recovery.
/// Submit writes to the supplied queue before requesting a redraw.
#[derive(Default)]
pub struct ExternalTextures {
    producers: HashMap<ExternalTextureId, (TextureAlpha, Producer)>,
}
impl ExternalTextures {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn register(
        &mut self,
        alpha: TextureAlpha,
        make: impl Fn(&wgpu::Device, &wgpu::Queue) -> Result<wgpu::TextureView, RenderError> + 'static,
    ) -> ExternalTextureId {
        let id = ExternalTextureId::new();
        self.producers.insert(id, (alpha, Box::new(make)));
        id
    }
    pub(crate) fn bind(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
    ) -> Result<HashMap<ExternalTextureId, (TextureAlpha, wgpu::BindGroup)>, RenderError> {
        self.producers
            .iter()
            .map(|(&id, (alpha, make))| {
                let view = make(device, queue)?;
                let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
                let binding = crate::renderer::binding(device, layout, &view);
                if let Some(error) = pollster::block_on(validation.pop()) {
                    return Err(format!("invalid external texture: {error}").into());
                }
                Ok((id, (*alpha, binding)))
            })
            .collect()
    }
}
