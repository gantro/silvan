use crate::RenderError;
use silvan_schema::canvas::ExternalTextureId;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// RGB encoding after the view's sRGB decode, relative to its linear alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureAlpha {
    Straight,
    Premultiplied,
}

#[derive(Clone, Copy)]
struct SurfaceState {
    // None follows the transformed destinations in the scene being drawn.
    size: Option<[u32; 2]>,
    revision: u64,
}

/// A retained, sampleable render target. Clones share sizing and invalidation.
/// Request a window frame separately when updating outside input dispatch.
#[derive(Clone)]
pub struct GpuSurface {
    id: ExternalTextureId,
    state: Arc<Mutex<SurfaceState>>,
}
impl GpuSurface {
    /// Record this ID with `Canvas::texture`. It stays valid across resizes.
    pub fn id(&self) -> ExternalTextureId {
        self.id
    }

    /// Request a fixed physical size on every device. Returns whether the
    /// request changed. The last request before the next draw wins.
    ///
    /// Zero dimensions leave the request unchanged. Device-specific limits
    /// are checked when binding or drawing. A rejected draw can be retried
    /// with a smaller size without replacing the surface or display list.
    pub fn resize(&self, size: [u32; 2]) -> Result<bool, silvan_schema::error::Error> {
        if size.contains(&0) {
            return Err(silvan_schema::error::Error::Render(
                "surface dimensions must be positive".into(),
            ));
        }
        Ok(self.state.lock().unwrap().size.replace(size) != Some(size))
    }

    /// Follow the painted rectangle and device scale on each draw, as with
    /// [ExternalTextures::register_resizable_surface]. Returns true on change.
    pub fn fit_to_canvas(&self) -> bool {
        self.state.lock().unwrap().size.take().is_some()
    }

    /// Redraw on the next frame sampling this surface, once per device.
    pub fn invalidate(&self) {
        let mut state = self.state.lock().unwrap();
        state.revision = state.revision.wrapping_add(1);
    }
}

type Draw = Box<
    dyn FnMut(&wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView, [u32; 2]) + Send + Sync,
>;

struct Target {
    size: [u32; 2],
    view: wgpu::TextureView,
    binding: wgpu::BindGroup,
    rendered: Option<u64>,
}

struct SurfacePass {
    surface: GpuSurface,
    draw: Draw,
    revision: u64,
    target: Option<Target>,
}

enum Source {
    Image(wgpu::BindGroup),
    Surface(SurfacePass),
}

fn validate_size(size: [u32; 2], limit: u32) -> Result<(), RenderError> {
    if size.iter().any(|n| !(1..=limit).contains(n)) {
        return Err(format!("surface dimensions {size:?} must be within 1..={limit}").into());
    }
    Ok(())
}

pub(crate) struct BoundTexture {
    pub alpha: TextureAlpha,
    source: Source,
}

impl BoundTexture {
    pub fn is_surface(&self) -> bool {
        matches!(self.source, Source::Surface(_))
    }

    pub fn binding(&self) -> &wgpu::BindGroup {
        match &self.source {
            Source::Image(binding) => binding,
            Source::Surface(pass) => &pass.target.as_ref().unwrap().binding,
        }
    }

    // Snapshot the shared request once per visible surface. Never hold the
    // lock while running user code or allocating GPU resources.
    pub fn prepare_surface(
        &mut self,
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        logical: [f64; 2],
        scale: f32,
    ) -> Result<(), RenderError> {
        let Source::Surface(pass) = &mut self.source else {
            unreachable!()
        };
        let state = *pass.surface.state.lock().unwrap();
        let size = state
            .size
            .unwrap_or_else(|| logical.map(|n| ((n * f64::from(scale)).round() as u32).max(1)));
        pass.revision = state.revision;
        if pass.target.as_ref().is_some_and(|t| t.size == size) {
            return Ok(());
        }
        validate_size(size, device.limits().max_texture_dimension_2d)?;
        let desc = crate::renderer::texture_desc(
            "Silvan embedded surface",
            size,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let view = device
            .create_texture(&desc)
            .create_view(&Default::default());
        pass.target = Some(Target {
            size,
            binding: crate::renderer::binding(device, layout, &view),
            view,
            rendered: None,
        });
        Ok(())
    }

    pub fn update(&mut self, queue: &wgpu::Queue, encoder: &mut wgpu::CommandEncoder) {
        let Source::Surface(pass) = &mut self.source else {
            unreachable!()
        };
        let target = pass.target.as_mut().unwrap();
        if target.rendered != Some(pass.revision) {
            (pass.draw)(queue, encoder, &target.view, target.size);
            target.rendered = Some(pass.revision);
        }
    }
}

type Producer =
    Box<dyn Fn(&wgpu::Device, &wgpu::Queue, &wgpu::BindGroupLayout) -> Result<Source, RenderError>>;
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
        let producer: Producer = Box::new(move |device, queue, layout| {
            let view = make(device, queue)?;
            let validation = device.push_error_scope(wgpu::ErrorFilter::Validation);
            let binding = crate::renderer::binding(device, layout, &view);
            if let Some(error) = pollster::block_on(validation.pop()) {
                return Err(format!("invalid external texture: {error}").into());
            }
            Ok(Source::Image(binding))
        });
        self.producers.insert(id, (alpha, producer));
        id
    }

    /// Allocate an RGBA8 sRGB target in physical pixels for a custom WGPU pass.
    /// The factory builds device-local resources on creation and recovery.
    /// The returned callback records into Silvan's encoder before compositing.
    /// It must be `Send + Sync` so native renderers keep their thread-safety guarantees.
    /// Initialize the whole view on first use and after a [GpuSurface::resize].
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
        self.surface(Some(size), alpha, move |device, format| {
            let mut draw = make(device, format)?;
            Ok(Box::new(move |queue, encoder, view, _| {
                draw(queue, encoder, view)
            }))
        })
    }

    /// Register a surface that tracks the physical size of its painted rectangle.
    /// The callback receives the current `[width, height]` in physical pixels.
    /// Initialize the whole target on first use and whenever its size changes.
    ///
    /// Each device runs the factory once. Each scene uses the largest surviving
    /// width and height across instances, before clipping and after transforms
    /// and device scale. [GpuSurface::resize] overrides automatic sizing.
    pub fn register_resizable_surface<F>(
        &mut self,
        alpha: TextureAlpha,
        make: impl Fn(&wgpu::Device, wgpu::TextureFormat) -> Result<F, RenderError> + 'static,
    ) -> GpuSurface
    where
        F: FnMut(&wgpu::Queue, &mut wgpu::CommandEncoder, &wgpu::TextureView, [u32; 2])
            + Send
            + Sync
            + 'static,
    {
        self.surface(None, alpha, move |device, format| {
            Ok(Box::new(make(device, format)?))
        })
    }

    fn surface(
        &mut self,
        size: Option<[u32; 2]>,
        alpha: TextureAlpha,
        make: impl Fn(&wgpu::Device, wgpu::TextureFormat) -> Result<Draw, RenderError> + 'static,
    ) -> GpuSurface {
        let surface = GpuSurface {
            id: ExternalTextureId::new(),
            state: Arc::new(Mutex::new(SurfaceState { size, revision: 0 })),
        };
        let handle = surface.clone();
        let producer: Producer = Box::new(move |device, _, _| {
            if let Some(size) = handle.state.lock().unwrap().size {
                validate_size(size, device.limits().max_texture_dimension_2d)?;
            }
            Ok(Source::Surface(SurfacePass {
                surface: handle.clone(),
                draw: make(device, crate::renderer::SRGB)?,
                revision: 0,
                target: None,
            }))
        });
        self.producers.insert(surface.id, (alpha, producer));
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
                let source = make(device, queue, layout)?;
                Ok((
                    id,
                    BoundTexture {
                        alpha: *alpha,
                        source,
                    },
                ))
            })
            .collect()
    }
}
