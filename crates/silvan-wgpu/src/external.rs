use crate::RenderError;
use silvan_schema::canvas::ExternalTextureId;
use silvan_schema::error::{Error, RequestError};
use std::sync::{Arc, Mutex};
use std::{
    cell::RefCell,
    collections::HashMap,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

/// RGB encoding after the view's sRGB decode, relative to its linear alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextureAlpha {
    Straight,
    Premultiplied,
}

/// The requested physical extent exceeds this device's limits. Submit a corrected
/// size on the original handle to retry without replacing any other resources.
#[derive(Debug, Clone, Copy)]
pub struct SurfaceSizeError {
    pub id: ExternalTextureId,
    pub size: [u32; 2],
    pub limit: u32,
}
impl std::fmt::Display for SurfaceSizeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "surface dimensions {:?} must be within 1..={}",
            self.size, self.limit
        )
    }
}
impl std::error::Error for SurfaceSizeError {}

// Factories stay on the UI thread. Only the notification crosses threads.
type Wake = dyn Fn() + Send + Sync;
#[derive(Clone, Default)]
struct Notifications(Arc<Mutex<Option<std::sync::Weak<Wake>>>>);
impl Notifications {
    fn send(&self) {
        let wake = self
            .0
            .lock()
            .unwrap()
            .as_ref()
            .and_then(std::sync::Weak::upgrade);
        if let Some(wake) = wake {
            wake();
        }
    }
}

#[derive(Clone, Copy)]
struct SurfaceState {
    // None follows the transformed destinations in the scene being drawn.
    size: Option<[u32; 2]>,
    revision: u64,
    serial: u64,
}

/// A retained, sampleable render target. Clones share sizing and invalidation.
/// Changes wake only desktop scenes that sample this surface.
#[derive(Clone)]
pub struct GpuSurface {
    id: ExternalTextureId,
    state: Arc<Mutex<SurfaceState>>,
    live: Arc<AtomicBool>,
    wake: Notifications,
}
impl GpuSurface {
    /// Record this ID with `Canvas::texture`. It stays valid across resizes.
    pub fn id(&self) -> ExternalTextureId {
        self.id
    }

    /// False after the registry retires this ID.
    pub fn is_registered(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }

    fn change(&self, edit: impl FnOnce(&mut SurfaceState) -> bool) -> Result<bool, Error> {
        let mut state = self.state.lock().unwrap();
        if !self.is_registered() {
            return Err(RequestError::Closed.into());
        }
        if !edit(&mut state) {
            return Ok(false);
        }
        state.serial = state.serial.wrapping_add(1);
        drop(state);
        self.wake.send();
        Ok(true)
    }

    /// Request a fixed physical size on every device. Returns whether the
    /// request changed. The last request before the next draw wins.
    ///
    /// Zero dimensions leave the request unchanged. Device-specific limits
    /// are checked when drawing. A rejected draw can be retried
    /// with a smaller size without replacing the surface or display list.
    pub fn resize(&self, size: [u32; 2]) -> Result<bool, silvan_schema::error::Error> {
        if size.contains(&0) {
            return Err(silvan_schema::error::Error::Render(
                "surface dimensions must be positive".into(),
            ));
        }
        self.change(|s| s.size.replace(size) != Some(size))
    }

    /// Follow the painted rectangle and device scale on each draw, as with
    /// [ExternalTextures::register_resizable_surface]. Returns true on change.
    pub fn fit_to_canvas(&self) -> bool {
        self.change(|s| s.size.take().is_some()).unwrap_or(false)
    }

    /// Redraw on the next frame sampling this surface, once per device.
    pub fn invalidate(&self) {
        let _ = self.try_invalidate();
    }

    /// Like invalidate, reporting a retired surface as RequestError::Closed.
    pub fn try_invalidate(&self) -> Result<(), Error> {
        self.change(|s| {
            s.revision = s.revision.wrapping_add(1);
            true
        })?;
        Ok(())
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

pub(crate) struct BoundTexture {
    pub alpha: TextureAlpha,
    pub live: Arc<AtomicBool>,
    source: Source,
}

impl BoundTexture {
    pub fn changed(&self, observed: Option<u64>) -> bool {
        if let Source::Surface(pass) = &self.source {
            return Some(pass.surface.state.lock().unwrap().serial) != observed;
        }
        false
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
        observed: &mut Option<u64>,
    ) -> Result<(), RenderError> {
        let Source::Surface(pass) = &mut self.source else {
            return Ok(());
        };
        let state = *pass.surface.state.lock().unwrap();
        // A rejected request has also been observed. A different window's
        // update must not cause a repeat rejection of an unchanged size.
        *observed = Some(state.serial);
        let size = state
            .size
            .unwrap_or_else(|| logical.map(|n| ((n * f64::from(scale)).round() as u32).max(1)));
        pass.revision = state.revision;
        if pass.target.as_ref().is_some_and(|t| t.size == size) {
            return Ok(());
        }
        let limit = device.limits().max_texture_dimension_2d;
        if size.iter().any(|n| !(1..=limit).contains(n)) {
            return Err(Box::new(SurfaceSizeError {
                id: pass.surface.id,
                size,
                limit,
            }));
        }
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
            return;
        };
        let target = pass.target.as_mut().unwrap();
        if target.rendered != Some(pass.revision) && pass.surface.is_registered() {
            (pass.draw)(queue, encoder, &target.view, target.size);
            target.rendered = Some(pass.revision);
        }
    }
}

type Producer =
    Box<dyn Fn(&wgpu::Device, &wgpu::Queue, &wgpu::BindGroupLayout) -> Result<Source, RenderError>>;
struct Registration {
    alpha: TextureAlpha,
    live: Arc<AtomicBool>,
    make: Producer,
}
/// Producers run once on each new renderer device, including after surface recovery.
/// Submit writes to the supplied queue before requesting a redraw.
#[derive(Clone, Default)]
pub struct ExternalTextures {
    producers: Rc<RefCell<HashMap<ExternalTextureId, Rc<Registration>>>>,
    wake: Notifications,
}
impl ExternalTextures {
    pub fn new() -> Self {
        Self::default()
    }
    /// Install a weak event-loop notification. Keep the callback alive for the run.
    /// The Silvan desktop host installs this automatically.
    pub fn set_waker(&self, wake: &Arc<dyn Fn() + Send + Sync>) {
        *self.wake.0.lock().unwrap() = Some(Arc::downgrade(wake));
    }

    /// Retire the producer and invalidate existing bindings across all registry
    /// clones. Remove the ID from live recordings before their next draw.
    pub fn unregister(&self, id: ExternalTextureId) -> bool {
        let Some(entry) = self.producers.borrow_mut().remove(&id) else {
            return false;
        };
        entry.live.store(false, Ordering::Release);
        drop(entry);
        self.wake.send();
        true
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
        self.producers.borrow_mut().insert(
            id,
            Rc::new(Registration {
                alpha,
                live: Arc::new(AtomicBool::new(true)),
                make: producer,
            }),
        );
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
            state: Arc::new(Mutex::new(SurfaceState {
                size,
                revision: 0,
                serial: 0,
            })),
            wake: self.wake.clone(),
            live: Arc::new(AtomicBool::new(true)),
        };
        let handle = surface.clone();
        let producer: Producer = Box::new(move |device, _, _| {
            Ok(Source::Surface(SurfacePass {
                surface: handle.clone(),
                draw: make(device, crate::renderer::SRGB)?,
                revision: 0,
                target: None,
            }))
        });
        self.producers.borrow_mut().insert(
            surface.id,
            Rc::new(Registration {
                alpha,
                live: surface.live.clone(),
                make: producer,
            }),
        );
        surface
    }

    pub(crate) fn bind(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        layout: &wgpu::BindGroupLayout,
    ) -> Result<HashMap<ExternalTextureId, BoundTexture>, RenderError> {
        // User code can unregister another producer. Never borrow the map across a callback.
        let entries = self.producers.borrow().clone();
        entries
            .into_iter()
            .filter(|(_, entry)| entry.live.load(Ordering::Acquire))
            .map(|(id, entry)| {
                let source = (entry.make)(device, queue, layout)?;
                Ok((
                    id,
                    BoundTexture {
                        alpha: entry.alpha,
                        live: entry.live.clone(),
                        source,
                    },
                ))
            })
            .collect()
    }
}
