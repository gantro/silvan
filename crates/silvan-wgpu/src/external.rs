use crate::RenderError;
use silvan_schema::canvas::ExternalTextureId;
use std::collections::HashMap;
use std::sync::{
    Arc,
    atomic::{AtomicU64, Ordering},
};

/// RGB encoding after the view's sRGB decode, relative to its linear alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureAlpha {
    Straight,
    Premultiplied,
}
/// A retained, sampleable render target. Clones refer to the same content.
#[derive(Clone)]
pub struct GpuSurface {
    id: ExternalTextureId,
    revision: Arc<AtomicU64>,
}
impl GpuSurface {
    /// Record this ID with `Canvas::texture`.
    pub fn id(&self) -> ExternalTextureId {
        self.id
    }
    /// Redraw on the next frame sampling this surface, once per device.
    /// Request a window frame separately when updating outside input dispatch.
    pub fn invalidate(&self) {
        self.revision.fetch_add(1, Ordering::Release);
    }
}

type Draw =
    Box<dyn FnMut(&wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView) + Send + Sync>;
struct SurfacePass {
    revision: Arc<AtomicU64>,
    rendered: Option<u64>,
    view: wgpu::TextureView,
    draw: Draw,
}
pub(crate) struct BoundTexture {
    pub alpha: TextureAlpha,
    pub binding: wgpu::BindGroup,
    pass: Option<SurfacePass>,
}
impl BoundTexture {
    pub fn is_surface(&self) -> bool {
        self.pass.is_some()
    }
    pub fn update(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
        if let Some(pass) = &mut self.pass {
            let revision = pass.revision.load(Ordering::Acquire);
            if pass.rendered != Some(revision) {
                (pass.draw)(queue, encoder, &pass.view);
                pass.rendered = Some(revision);
            }
        }
    }
}

type Producer = Box<
    dyn Fn(
        &wgpu::Device,
        &wgpu::Queue,
    ) -> Result<(wgpu::TextureView, Option<SurfacePass>), RenderError>,
>;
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
        self.producers.insert(
            id,
            (
                alpha,
                Box::new(move |device, queue| Ok((make(device, queue)?, None))),
            ),
        );
        id
    }
    /// Allocate an RGBA8 sRGB target in physical pixels for a custom WGPU pass.
    /// The factory builds device-local resources on creation and recovery.
    /// The returned callback records into Silvan's encoder before compositing.
    /// It must be `Send + Sync` so native renderers keep their thread-safety guarantees.
    /// It must initialize the entire view on first use.
    pub fn register_surface<F>(
        &mut self,
        size: [u32; 2],
        alpha: TextureAlpha,
        make: impl Fn(&wgpu::Device, wgpu::TextureFormat) -> Result<F, RenderError> + 'static,
    ) -> GpuSurface
    where
        F: FnMut(&wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView)
            + Send
            + Sync
            + 'static,
    {
        let id = ExternalTextureId::new();
        let revision = Arc::new(AtomicU64::new(0));
        let surface = GpuSurface {
            id,
            revision: revision.clone(),
        };
        let producer: Producer = Box::new(move |device, _| {
            let limit = device.limits().max_texture_dimension_2d;
            if size.iter().any(|n| !(1..=limit).contains(n)) {
                return Err(
                    format!("surface dimensions {size:?} must be within 1..={limit}").into(),
                );
            }
            let desc = crate::renderer::texture_desc(
                "Silvan embedded surface",
                size,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            );
            let draw = Box::new(make(device, desc.format)?);
            let view = device
                .create_texture(&desc)
                .create_view(&Default::default());
            let pass = SurfacePass {
                revision: revision.clone(),
                rendered: None,
                view: view.clone(),
                draw,
            };
            Ok((view, Some(pass)))
        });
        self.producers.insert(id, (alpha, producer));
        surface
    }
    pub(crate) fn bind(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
    ) -> Result<HashMap<ExternalTextureId, BoundTexture>, RenderError> {
        self.producers
            .iter()
            .map(|(&id, (alpha, make))| {
                let (view, pass) = make(device, queue)?;
                let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
                let binding = crate::renderer::binding(device, layout, &view);
                if let Some(error) = pollster::block_on(validation.pop()) {
                    return Err(format!("invalid external texture: {error}").into());
                }
                Ok((
                    id,
                    BoundTexture {
                        alpha: *alpha,
                        binding,
                        pass,
                    },
                ))
            })
            .collect()
    }
}
