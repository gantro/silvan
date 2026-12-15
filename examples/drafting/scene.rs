//! One model recording for the resizable editor and a window-free print.
use silvan::{Color, FillRule, Font, Image, Rect, TextRenderMode, canvas::*};
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

pub const PAPER: Rect = Rect::new(0., 0., 400., 240.);
const INK: Color = Color([203, 227, 239, 255]);
const GUIDE: Color = Color([110, 248, 209, 255]);

pub fn font() -> silvan::Result<Font> {
    Ok(Font::from_bytes(
        include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
        0,
    )?)
}

#[derive(Clone)]
pub struct Drawing {
    pub plate: CanvasLayer,
    pub carriage: CanvasLayer,
    pub paper: GpuSurface,
    pub passes: Arc<AtomicUsize>,
}

impl Drawing {
    pub fn new(textures: &mut ExternalTextures, mode: TextRenderMode) -> silvan::Result<Self> {
        let passes = Arc::new(AtomicUsize::new(0));
        let count = passes.clone();
        let paper = textures.register_resizable_surface(TextureAlpha::Straight, move |_, _| {
            let count = count.clone();
            Ok(
                move |_: &wgpu::Queue,
                      enc: &mut wgpu::CommandEncoder,
                      view: &wgpu::TextureView,
                      _| {
                    count.fetch_add(1, Ordering::Relaxed);
                    let _pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                            view,
                            depth_slice: None,
                            resolve_target: None,
                            ops: wgpu::Operations {
                                load: wgpu::LoadOp::Clear(wgpu::Color {
                                    r: 0.008,
                                    g: 0.026,
                                    b: 0.048,
                                    a: 1.,
                                }),
                                store: wgpu::StoreOp::Store,
                            },
                        })],
                        ..Default::default()
                    });
                },
            )
        });
        let mut base = Canvas::new();
        let mut dots = vec![0; 10 * 10 * 4];
        dots[..4].copy_from_slice(&[167, 203, 222, 95]);
        base.image_pattern(
            PAPER,
            Rect::new(0., 0., 10., 10.),
            Arc::new(Image::from_rgba8(10, 10, dots)?),
        );
        let path = |s| BezPath::from_svg(s).map_err(silvan::Error::application);
        let plate = fill_path(
            &path(
                "M60 68H340L360 88V152L340 172H60L40 152V88Z M90 112H310V128H90Z M56 102H70V116H56Z M330 102H344V116H330Z",
            )?,
            FillRule::EvenOdd,
        )?;
        base.fill_region(
            1,
            &plate,
            LinearGradient::new(
                [0., 68.],
                [0., 172.],
                vec![
                    ColorStop {
                        offset: 0.,
                        color: Color([91, 156, 188, 255]),
                    },
                    ColorStop {
                        offset: 1.,
                        color: Color([49, 102, 145, 255]),
                    },
                ],
            )?,
        );
        let center = stroke_path(
            &path("M20 120H380")?,
            &Stroke::new(1.).with_dashes(0., [6., 4.]),
            0.05,
        )?;
        base.fill(&center, INK);
        let dimensions = stroke_path(
            &path("M40 66V34M360 66V34M40 42H158M242 42H360M35 47L45 37M355 47L365 37")?,
            &Stroke::new(1.),
            0.05,
        )?;
        base.fill(&dimensions, INK);
        let mut font = font()?;
        base.text(Arc::new(font.shape("320 mm", 15.)?), [170., 47.], INK, mode);
        base.text(
            Arc::new(font.shape("A   /   SLIDE PLATE", 11.)?),
            [40., 212.],
            INK,
            mode,
        );
        let mut slide = Canvas::new();
        slide.fill_rect_region(
            2,
            Rect::new(-24., -27., 48., 54.),
            Color([251, 176, 96, 255]),
        );
        let bearing = fill_path(&Circle::new((0., 0.), 13.).to_path(0.05), FillRule::NonZero)?;
        slide.fill_region(
            2,
            &bearing,
            RadialGradient::new(
                [-3., -4.],
                16.,
                vec![
                    ColorStop {
                        offset: 0.,
                        color: INK,
                    },
                    ColorStop {
                        offset: 1.,
                        color: Color([34, 65, 83, 255]),
                    },
                ],
            )?,
        );
        Ok(Self {
            plate: base.retain(),
            carriage: slide.retain(),
            paper,
            passes,
        })
    }

    /// Changing the guide or view only composes new instances. The optional
    /// guide, outline and handle are editor chrome and stay out of prints.
    pub fn record(&self, camera: Camera, position: f32, guide: Option<f32>) -> Canvas {
        let mut c = Canvas::new();
        c.clipped(ClipShape::Rect(PAPER), |c| {
            c.texture(PAPER, self.paper.id());
            c.draw_layer(camera.transform(), &self.plate);
            let slide = camera.transform() * Affine::translate((position.into(), 120.));
            c.draw_layer(slide, &self.carriage);
            if let Some(x) = guide {
                c.transformed(camera.transform(), |c| {
                    c.hairline([x, 16.], [x, 224.], GUIDE)
                });
                c.transformed(slide, |c| {
                    let corners = [
                        [-28., -31.],
                        [28., -31.],
                        [28., 31.],
                        [-28., 31.],
                        [-28., -31.],
                    ];
                    for edge in corners.windows(2) {
                        c.hairline(edge[0], edge[1], GUIDE);
                    }
                    c.screen_space([28., 31.], |c| {
                        c.fill_rect_region(2, Rect::new(-5., -5., 10., 10.), GUIDE);
                    });
                });
            }
        });
        c
    }
}
