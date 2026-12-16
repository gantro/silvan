use super::*;

/// An immutable drawing and its optional hit regions. Clones share both.
#[derive(Clone)]
pub struct CanvasLayer {
    commands: Arc<[PaintCommand]>,
    hits: Arc<HitRegions>,
    bounds: Option<Rect>,
}

impl CanvasLayer {
    /// The immutable region map and lazy index shared by every instance.
    pub fn hits(&self) -> &HitRegions {
        &self.hits
    }
    pub fn commands(&self) -> &Arc<[PaintCommand]> {
        &self.commands
    }
    /// Translate a crop to the upper left of an export and keep the rest clear.
    /// Pass the desired physical target size and scale to the renderer.
    pub fn clipped_scene(
        &self,
        crop: Rect,
        clear: Color,
    ) -> Result<DisplayList, crate::ValidationError> {
        if crop.is_empty() {
            return Err(crate::ValidationError::Value(
                "an export crop needs a positive finite area".into(),
            ));
        }
        let mut c = Canvas::new();
        c.clipped(
            ClipShape::Rect(Rect::new(0., 0., crop.width, crop.height)),
            |c| {
                c.draw_layer(
                    Affine::translate((-f64::from(crop.x), -f64::from(crop.y))),
                    self,
                );
            },
        );
        Ok(c.display_list(clear))
    }
    /// Local extent for rejecting invisible instances. Unknown extents always paint.
    pub fn bounds(&self) -> Option<Rect> {
        self.bounds
    }
}

impl Canvas {
    /// Freeze the current recording for reuse under different transforms.
    pub fn retain(self) -> CanvasLayer {
        let bounds = extent(&self.commands);
        CanvasLayer {
            commands: self.commands.into(),
            hits: Arc::new(self.hits),
            bounds,
        }
    }

    /// Instance a shared layer in painter order. Keys identify the same objects
    /// in each instance. Use separate recordings for distinct application IDs.
    pub fn draw_layer(&mut self, transform: Affine, layer: &CanvasLayer) {
        let group = CanvasGroup::Instance {
            transform,
            bounds: layer.bounds,
        };
        self.hits.group(&group, layer.hits.clone());
        self.commands
            .push(PaintCommand::Group(group, layer.commands.clone()));
    }
}

// Compute once on retention. Never guess at glyph overhang, blur, device-sized
// geometry or unbounded effects. A clip is itself an upper bound on its subtree.
fn extent(commands: &[PaintCommand]) -> Option<Rect> {
    use PaintCommand::*;
    let mut union: Option<kurbo::Rect> = None;
    for command in commands {
        let (r, m) = match command {
            FillRect(r, _)
            | FillPath(r, ..)
            | PaintRect(r, _)
            | DrawImage(r, _)
            | Background { area: r, .. }
            | BoxEdges { rect: r, .. }
            | RoundedBorder { rect: r, .. } => (*r, Affine::IDENTITY),
            PaintPath(p, _) => (p.bounds(), Affine::IDENTITY),
            Group(group, children) => match group {
                CanvasGroup::Transform(m) => (extent(children)?, *m),
                CanvasGroup::Instance { transform, bounds } => ((*bounds)?, *transform),
                CanvasGroup::Clip(shape) => (
                    match shape {
                        ClipShape::Rect(r)
                        | ClipShape::Rounded(r, _)
                        | ClipShape::Corners(r, _) => *r,
                        ClipShape::Path(p) => p.bounds(),
                    },
                    Affine::IDENTITY,
                ),
                CanvasGroup::Layer { opacity } if (0.0..=1.0).contains(opacity) => {
                    (extent(children)?, Affine::IDENTITY)
                }
                _ => return None,
            },
            _ => return None,
        };
        if !m.is_finite() || r.is_empty() {
            return None;
        }
        let b = m.transform_rect_bbox(kurbo::Rect::new(
            r.x.into(),
            r.y.into(),
            f64::from(r.x) + f64::from(r.width),
            f64::from(r.y) + f64::from(r.height),
        ));
        if !b.is_finite() {
            return None;
        }
        union = Some(union.map_or(b, |u| u.union(b)));
    }
    let b = union?;
    let r = Rect::new(
        b.x0 as f32,
        b.y0 as f32,
        b.width() as f32,
        b.height() as f32,
    );
    (!r.is_empty()).then_some(r)
}
