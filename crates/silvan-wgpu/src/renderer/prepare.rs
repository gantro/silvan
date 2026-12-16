use super::*;
use silvan_schema::{
    Outline,
    canvas::{Affine, CanvasGroup, ClipShape, Paint},
};

#[derive(Clone, Copy)]
struct Context {
    transform: Affine,
    clip: Option<Rect>,
}
impl Context {
    fn bounds(self, r: Rect) -> Rect {
        if r.is_empty() {
            return Rect::default();
        }
        let [a, b, c, d, e, f] = self.transform.as_coeffs();
        let x = a * f64::from(r.x) + c * f64::from(r.y) + e;
        let y = b * f64::from(r.x) + d * f64::from(r.y) + f;
        let (ax, bx, cx, dx) = (
            a * f64::from(r.width),
            b * f64::from(r.width),
            c * f64::from(r.height),
            d * f64::from(r.height),
        );
        Rect::new(
            (x + ax.min(0.) + cx.min(0.)) as f32,
            (y + bx.min(0.) + dx.min(0.)) as f32,
            (ax.abs() + cx.abs()) as f32,
            (bx.abs() + dx.abs()) as f32,
        )
    }
    fn clipped(self, r: Rect) -> Self {
        Self {
            clip: Some(self.clip.map_or(r, |old| old.intersect(r))),
            ..self
        }
    }
}

struct Brush {
    color: [f32; 4],
    gradient: [f32; 4],
    binding: BrushBinding,
}
impl Brush {
    fn solid(c: Color) -> Self {
        Self {
            color: linear(c),
            gradient: [0.; 4],
            binding: BrushBinding::Solid,
        }
    }
}
struct Plan {
    surfaces: Vec<SurfaceUse>,
    #[cfg(all(feature = "raster-text", feature = "slug"))]
    auto_modes: Vec<(std::sync::Weak<silvan_schema::GlyphRun>, TextRenderMode)>,
    #[cfg(all(feature = "raster-text", feature = "slug"))]
    auto_count: usize,
    scale: f32,
    instances: Vec<Instance>,
    segments: Vec<Segment>,
    depth: usize,
    scale_dependent: bool,
}
impl Plan {
    #[cfg(all(feature = "raster-text", feature = "slug"))]
    fn auto_mode(
        &mut self,
        run: &Arc<silvan_schema::GlyphRun>,
        transform: Affine,
        ppem: f32,
        max_ppem: f32,
    ) -> TextRenderMode {
        let (index, owner) = (self.auto_count, Arc::downgrade(run));
        self.auto_count += 1;
        let last = self
            .auto_modes
            .get(index)
            .filter(|(old, _)| old.ptr_eq(&owner))
            .map(|(_, mode)| *mode);
        let [a, b, c, d, _, _] = transform.as_coeffs();
        // Deviation of either transformed basis vector from its nearest pixel axis.
        let tilt = |x: f64, y: f64| x.abs().min(y.abs()).atan2(x.abs().max(y.abs()));
        let angle = tilt(a, b).max(tilt(c, d)).to_degrees();
        // On reversal, re-enter at the next lower measured zoom step. Near
        // alignment, hold Slug until the transform reaches a pixel axis.
        let ceiling = if last == Some(TextRenderMode::Raster) {
            max_ppem / 2.
        } else {
            max_ppem
        };
        let tilted = angle >= 0.25 || (angle > 1e-6 && last == Some(TextRenderMode::Slug));
        let mode = if tilted && (2.5..=ceiling).contains(&ppem) {
            TextRenderMode::Slug
        } else {
            TextRenderMode::Raster
        };
        if index == self.auto_modes.len() {
            self.auto_modes.push((owner, mode));
        } else {
            self.auto_modes[index] = (owner, mode);
        }
        mode
    }
    fn level(&self) -> usize {
        self.segments.last().unwrap().level
    }
    fn begin_layer(&mut self) {
        let level = self.level() + 1;
        self.depth = self.depth.max(level);
        self.segments.push(Segment {
            level,
            clear: true,
            batches: vec![],
        });
    }
    fn emit(
        &mut self,
        ctx: Context,
        rect: Rect,
        sample: Sample,
        brush: &Brush,
    ) -> Result<(), RenderError> {
        if sample.kind != Kind::FullLayer
            && (rect.is_empty()
                || ctx
                    .clip
                    .is_some_and(|clip| clip.intersect(ctx.bounds(rect)).is_empty()))
        {
            return Ok(());
        }
        let start = u32::try_from(self.instances.len())?;
        let end = start.checked_add(1).ok_or("too many paint instances")?;
        let [a, b, c, d, e, f] = ctx.transform.as_coeffs().map(|x| x as f32);
        self.instances.push(Instance {
            rect: [rect.x, rect.y, rect.width, rect.height],
            color: brush.color,
            uv: sample.uv,
            matrix: [a, b, c, d],
            translation: [e, f],
            gradient: brush.gradient,
        });
        let batches = &mut self.segments.last_mut().unwrap().batches;
        if let Some(batch) = batches.last_mut().filter(|b| {
            b.clip == ctx.clip
                && b.brush == brush.binding
                && b.sample.kind == sample.kind
                && b.sample.binding == sample.binding
        }) {
            batch.instances.end = end;
        } else {
            batches.push(Batch {
                clip: ctx.clip,
                sample,
                brush: brush.binding.clone(),
                instances: start..end,
            });
        }
        Ok(())
    }
}

impl Renderer {
    pub fn prepare(
        &mut self,
        scene: &DisplayList,
        scale: f32,
        previous: Option<&mut PreparedScene>,
    ) -> Result<PreparedScene, RenderError> {
        self.collect_retired_textures();
        let mut plan = Plan {
            surfaces: vec![],
            #[cfg(all(feature = "raster-text", feature = "slug"))]
            auto_modes: previous
                .as_ref()
                .map_or_else(Vec::new, |s| s.auto_modes.clone()),
            #[cfg(all(feature = "raster-text", feature = "slug"))]
            auto_count: 0,
            scale,
            instances: std::mem::take(&mut self.instance_scratch),
            segments: vec![Segment {
                level: 0,
                clear: true,
                batches: vec![],
            }],
            depth: 0,
            scale_dependent: false,
        };
        self.images.retain(|_, (owner, _)| owner.strong_count() > 0);
        self.record(
            &scene.commands,
            Context {
                transform: Affine::IDENTITY,
                clip: None,
            },
            &mut plan,
        )?;
        let required = std::mem::size_of_val(plan.instances.as_slice()) as u64;
        let limit = self.device.limits().max_buffer_size;
        if required > limit {
            return Err("scene exceeds the device buffer limit".into());
        }
        let (instances, instance_data) = if let Some(old) = previous
            && old.instances.size() >= required
            && old.instances.size() <= required.saturating_mul(4).max(4096)
        {
            (
                old.instances.clone(),
                std::mem::take(&mut old.instance_data),
            )
        } else {
            silvan_schema::profile::Counter::InstanceAllocations.add(1);
            let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("Silvan quad instances"),
                size: required.max(4).next_power_of_two().min(limit),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            });
            (buffer, Vec::new())
        };
        let [r, g, b, a] = linear(scene.clear).map(f64::from);
        #[cfg(all(feature = "raster-text", feature = "slug"))]
        plan.auto_modes.truncate(plan.auto_count);
        Ok(PreparedScene {
            pending: Some(plan.instances),
            surfaces: plan.surfaces,
            #[cfg(all(feature = "raster-text", feature = "slug"))]
            auto_modes: plan.auto_modes,
            clear: wgpu::Color {
                r: r * a,
                g: g * a,
                b: b * a,
                a,
            },
            instances,
            instance_data,
            segments: plan.segments,
            depth: plan.depth,
            scale: plan.scale,
            scale_source: plan.scale_dependent.then(|| scene.clone()),
        })
    }
    fn brush(&mut self, paint: &Paint) -> Result<Brush, RenderError> {
        let (stops, srgb, gradient) = match paint {
            Paint::Linear(g) => {
                let [x, y, z] = g.projection();
                (
                    g.stops(),
                    g.srgb_interpolation(),
                    [x, y, z, if g.srgb_interpolation() { 5. } else { 1. }],
                )
            }
            Paint::Radial(g) => {
                let [x, y] = g.center();
                (g.stops(), false, [x, y, g.radius().recip(), 8.])
            }
            Paint::Solid(c) => return Ok(Brush::solid(*c)),
        };
        // The texture contains stops only. Resizing a CSS box changes the instance projection.
        let key: Vec<_> = stops
            .iter()
            .map(|s| (s.offset.to_bits(), s.color.0))
            .collect();
        let key = (srgb, key);
        let binding = if let Some(b) = self.gradients.get(&key) {
            b.clone()
        } else {
            let width = u32::try_from(stops.len())?;
            self.validate_size([width, 2])?;
            let mut data: Vec<[f32; 4]> = stops
                .iter()
                .map(|s| {
                    let [r, g, b, a] = if srgb {
                        s.color.0.map(|n| f32::from(n) / 255.)
                    } else {
                        linear(s.color)
                    };
                    [r * a, g * a, b * a, a]
                })
                .collect();
            data.extend(stops.iter().map(|s| [s.offset, 0., 0., 0.]));
            let mut desc = texture_desc(
                "Silvan gradient stops",
                [width, 2],
                wgpu::TextureUsages::TEXTURE_BINDING,
            );
            desc.format = wgpu::TextureFormat::Rgba32Float;
            let texture = self.device.create_texture_with_data(
                &self.queue,
                &desc,
                TextureDataOrder::LayerMajor,
                bytemuck::cast_slice(&data),
            );
            silvan_schema::profile::Counter::GradientBytes
                .add(std::mem::size_of_val(data.as_slice()) as u64);
            let binding = binding(
                &self.device,
                &self.texture_layout,
                &texture.create_view(&Default::default()),
            );
            self.gradients.put(key, binding.clone());
            binding
        };
        Ok(Brush {
            color: [1.; 4],
            gradient,
            binding: BrushBinding::Gradient(binding),
        })
    }
    fn path_sample(&mut self, path: &Outline) -> Result<Sample, RenderError> {
        #[cfg(feature = "slug")]
        {
            self.glyphs.slug(path)
        }
        #[cfg(not(feature = "slug"))]
        {
            let _ = path;
            Err("path painting requires the slug feature".into())
        }
    }
    fn paint_path(
        &mut self,
        plan: &mut Plan,
        ctx: Context,
        dest: Rect,
        path: &Outline,
        instance: &Paint,
    ) -> Result<(), RenderError> {
        if dest.is_empty() {
            return Ok(());
        }
        if path.layers().is_empty() {
            let brush = self.brush(instance)?;
            return plan.emit(ctx, dest, self.path_sample(path)?, &brush);
        }
        let b = path.bounds();
        let map = Affine::translate((f64::from(dest.x), f64::from(dest.y)))
            * Affine::scale_non_uniform(
                f64::from(dest.width) / f64::from(b.width),
                f64::from(dest.height) / f64::from(b.height),
            )
            * Affine::translate((-f64::from(b.x), -f64::from(b.y)));
        let local = Context {
            transform: ctx.transform * map,
            ..ctx
        };
        for layer in path.layers() {
            let brush = self.brush(layer.paint.as_ref().unwrap_or(instance))?;
            plan.emit(local, b, self.path_sample(&layer.outline)?, &brush)?;
        }
        Ok(())
    }
    fn image_sample(&mut self, image: &Arc<silvan_schema::Image>) -> Result<Sample, RenderError> {
        self.validate_size(image.size())?;
        // The weak handle keeps this address unique for the cache entry's lifetime.
        let (_, b) = self
            .images
            .entry(Arc::as_ptr(image) as usize)
            .or_insert_with(|| {
                (
                    Arc::downgrade(image),
                    upload(
                        &self.device,
                        &self.queue,
                        &self.texture_layout,
                        image.size(),
                        image.pixels(),
                    ),
                )
            });
        Ok(Sample::new(Kind::Image, b.clone()))
    }
    fn white_sample(&self) -> Sample {
        Sample::new(Kind::Image, self.white.clone())
    }
    fn centered_sample(&self, r: Rect) -> Sample {
        let mut sample = self.white_sample();
        sample.uv = [-r.width * 0.5, -r.height * 0.5, r.width, r.height];
        sample
    }
    fn begin_clip(&self, ctx: Context, shape: &ClipShape, plan: &mut Plan) -> (Context, bool) {
        let [a, b, c, d, _, _] = ctx.transform.as_coeffs();
        let rect = match shape {
            ClipShape::Rect(r) | ClipShape::Rounded(r, _) | ClipShape::Corners(r, _) => *r,
            ClipShape::Path(path) => path.bounds(),
        };
        let mask =
            !matches!(shape, ClipShape::Rect(_)) || !((b == 0. && c == 0.) || (a == 0. && d == 0.));
        if mask {
            plan.begin_layer();
        }
        (ctx.clipped(ctx.bounds(rect)), mask)
    }
    fn edge_sample(
        &mut self,
        rect: Rect,
        radii: [[f32; 2]; 4],
        widths: [f32; 4],
        colors: [Color; 4],
        styles: [silvan_schema::EdgeStyle; 4],
    ) -> Sample {
        self.edges.get_or_insert_with(|| {
            quad_pipeline(
                &self.device,
                &self.layout,
                &self.shader,
                self.format,
                "vertex",
                "edge_fragment",
            )
        });
        let binding = self.edge_binding(radii, widths, colors, styles);
        let mut sample = Sample::new(Kind::Edges, binding);
        sample.uv = [0., 0., rect.width, rect.height];
        sample
    }
    fn edge_binding(
        &mut self,
        radii: [[f32; 2]; 4],
        widths: [f32; 4],
        colors: [Color; 4],
        styles: [silvan_schema::EdgeStyle; 4],
    ) -> wgpu::BindGroup {
        let data = [
            radii.map(|v| v[0]),
            radii.map(|v| v[1]),
            widths,
            styles.map(|v| v as u8 as f32),
            linear(colors[0]),
            linear(colors[1]),
            linear(colors[2]),
            linear(colors[3]),
        ];
        self.parameter_binding(data)
    }
    fn parameter_binding(&mut self, data: [[f32; 4]; 8]) -> wgpu::BindGroup {
        let key = data.map(|v| v.map(f32::to_bits));
        if let Some(b) = self.edge_styles.get(&key) {
            b.clone()
        } else {
            let mut desc = texture_desc(
                "CSS edge parameters",
                [8, 1],
                wgpu::TextureUsages::TEXTURE_BINDING,
            );
            desc.format = wgpu::TextureFormat::Rgba32Float;
            let texture = self.device.create_texture_with_data(
                &self.queue,
                &desc,
                TextureDataOrder::LayerMajor,
                bytemuck::cast_slice(&data),
            );
            let b = binding(
                &self.device,
                &self.texture_layout,
                &texture.create_view(&Default::default()),
            );
            self.edge_styles.put(key, b.clone());
            b
        }
    }
    fn composite(
        &mut self,
        plan: &mut Plan,
        ctx: Context,
        mask: Option<&ClipShape>,
        opacity: f32,
    ) -> Result<(), RenderError> {
        let level = plan.level() - 1;
        plan.segments.push(Segment {
            level,
            clear: false,
            batches: vec![],
        });
        let (rect, sample) = match mask {
            None => (
                Rect::default(),
                Sample::new(Kind::FullLayer, self.white.clone()),
            ),
            Some(ClipShape::Rect(r)) => (*r, self.white_sample()),
            Some(ClipShape::Rounded(r, _)) => (*r, self.centered_sample(*r)),
            Some(ClipShape::Corners(r, radii)) => (
                *r,
                self.edge_sample(
                    *r,
                    *radii,
                    [0.; 4],
                    [Color([0; 4]); 4],
                    [silvan_schema::EdgeStyle::Solid; 4],
                ),
            ),
            Some(ClipShape::Path(p)) => (p.bounds(), self.path_sample(p)?),
        };
        plan.emit(
            ctx,
            rect,
            sample,
            &Brush {
                color: [1., 1., 1., opacity],
                gradient: match mask {
                    Some(ClipShape::Corners(r, _)) => [r.width, r.height, 0., 1.],
                    Some(ClipShape::Rounded(r, radius)) => {
                        [r.width * 0.5, r.height * 0.5, *radius, 3.]
                    }
                    _ => [0., 0., 0., 2.],
                },
                binding: BrushBinding::Layer(level),
            },
        )
    }
    fn record(
        &mut self,
        commands: &[PaintCommand],
        mut ctx: Context,
        plan: &mut Plan,
    ) -> Result<(), RenderError> {
        let mut clips = vec![];
        silvan_schema::profile::RenderMetric::Commands.add(commands.len() as u64);
        for command in commands {
            match command {
                PaintCommand::Group(group, children) => match group {
                    CanvasGroup::Screen(anchor) => {
                        let transform =
                            silvan_schema::canvas::screen_transform(ctx.transform, *anchor);
                        if !transform.is_finite() {
                            return Err("nonfinite screen anchor".into());
                        }
                        self.record(children, Context { transform, ..ctx }, plan)?;
                    }
                    CanvasGroup::Transform(matrix)
                    | CanvasGroup::Instance {
                        transform: matrix, ..
                    } => {
                        let t = ctx.transform * *matrix;
                        if !t.as_coeffs().iter().all(|&n| (n as f32).is_finite()) {
                            return Err("nonfinite canvas transform".into());
                        }
                        if t.determinant() != 0. {
                            let child = Context {
                                transform: t,
                                ..ctx
                            };
                            if let (
                                Some(clip),
                                CanvasGroup::Instance {
                                    bounds: Some(local),
                                    ..
                                },
                            ) = (ctx.clip, group)
                            {
                                let r = child.bounds(*local);
                                // Keep a fringe for Slug coverage and rounding at the scissor.
                                let pad = 2. / plan.scale;
                                let expanded = Rect::new(
                                    r.x - pad,
                                    r.y - pad,
                                    r.width + 2. * pad,
                                    r.height + 2. * pad,
                                );
                                if !expanded.is_empty() && clip.intersect(expanded).is_empty() {
                                    plan.scale_dependent = true;
                                    continue;
                                }
                            }
                            self.record(children, child, plan)?;
                        }
                    }
                    CanvasGroup::Clip(shape) => {
                        let (child, mask) = self.begin_clip(ctx, shape, plan);
                        self.record(children, child, plan)?;
                        if mask {
                            self.composite(plan, ctx, Some(shape), 1.)?;
                        }
                    }
                    CanvasGroup::Layer { opacity } => {
                        if !(0.0..=1.0).contains(opacity) {
                            return Err("layer opacity must be in [0, 1]".into());
                        }
                        if *opacity == 0. {
                            continue;
                        }
                        plan.begin_layer();
                        self.record(children, ctx, plan)?;
                        self.composite(plan, ctx, None, *opacity)?;
                    }
                },
                PaintCommand::PushClip(rect) => {
                    let shape = ClipShape::Rect(*rect);
                    let (next, mask) = self.begin_clip(ctx, &shape, plan);
                    clips.push((ctx, mask.then_some(shape)));
                    ctx = next;
                }
                PaintCommand::PopClip => {
                    let (parent, mask) =
                        clips.pop().ok_or("PopClip without a matching PushClip")?;
                    ctx = parent;
                    if mask.is_some() {
                        self.composite(plan, ctx, mask.as_ref(), 1.)?;
                    }
                }
                PaintCommand::BoxEdges {
                    rect,
                    radii,
                    widths,
                    colors,
                    styles,
                } => {
                    let sample = self.edge_sample(*rect, *radii, *widths, *colors, *styles);
                    let mut brush = Brush::solid(Color([255; 4]));
                    brush.gradient = [rect.width, rect.height, 0., 0.];
                    plan.emit(ctx, *rect, sample, &brush)?;
                }
                PaintCommand::FillRect(rect, c) => {
                    plan.emit(ctx, *rect, self.white_sample(), &Brush::solid(*c))?
                }
                PaintCommand::BoxShadow {
                    rect,
                    offset: [x, y],
                    blur,
                    color,
                    ..
                }
                | PaintCommand::CornerShadow {
                    rect,
                    offset: [x, y],
                    blur,
                    color,
                    ..
                } => {
                    if rect.is_empty() {
                        continue;
                    }
                    let (radius, corners) = match command {
                        PaintCommand::BoxShadow { radius, .. } => (*radius, None),
                        PaintCommand::CornerShadow { radii, .. } => (0., Some(*radii)),
                        _ => unreachable!(),
                    };
                    if ![x, y, blur].iter().all(|n| n.is_finite())
                        || *blur < 0.
                        || !radius.is_finite()
                        || radius < 0.
                        || corners
                            .is_some_and(|r| r.iter().flatten().any(|v| !v.is_finite() || *v < 0.))
                    {
                        return Err(
                            "box shadow needs finite offsets and nonnegative radii and blur".into(),
                        );
                    }
                    let bounds = Rect::new(
                        rect.x + x - 2. * blur,
                        rect.y + y - 2. * blur,
                        rect.width + 4. * blur,
                        rect.height + 4. * blur,
                    );
                    let mut brush = Brush::solid(*color);
                    brush.gradient = [rect.width * 0.5, rect.height * 0.5, radius, *blur];
                    if ctx
                        .clip
                        .is_some_and(|clip| clip.intersect(ctx.bounds(bounds)).is_empty())
                    {
                        continue;
                    }
                    let (pipeline, entry, kind, binding) = if let Some(r) = corners {
                        let binding = self.edge_binding(
                            r,
                            [0.; 4],
                            [Color([0; 4]); 4],
                            [silvan_schema::EdgeStyle::Solid; 4],
                        );
                        (
                            &mut self.corner_shadow,
                            "corner_shadow_fragment",
                            Kind::CornerShadow,
                            binding,
                        )
                    } else {
                        (
                            &mut self.shadow,
                            "shadow_fragment",
                            Kind::Shadow,
                            self.white.clone(),
                        )
                    };
                    pipeline.get_or_insert_with(|| {
                        quad_pipeline(
                            &self.device,
                            &self.layout,
                            &self.shader,
                            self.format,
                            "vertex",
                            entry,
                        )
                    });
                    let mut sample = Sample::new(kind, binding);
                    sample.uv = [
                        rect.x + rect.width * 0.5,
                        rect.y + rect.height * 0.5,
                        0.,
                        0.,
                    ];
                    plan.emit(ctx, bounds, sample, &brush)?;
                }
                PaintCommand::SpreadShadow {
                    edge,
                    edge_radii,
                    shape,
                    shape_radii,
                    inset,
                    blur,
                    color,
                } => {
                    let bounds = if *inset {
                        *edge
                    } else {
                        Rect::new(
                            shape.x - 2. * blur,
                            shape.y - 2. * blur,
                            shape.width + 4. * blur,
                            shape.height + 4. * blur,
                        )
                    };
                    if bounds.is_empty() || (!inset && shape.is_empty()) {
                        continue;
                    }
                    self.spread_shadow.get_or_insert_with(|| {
                        quad_pipeline(
                            &self.device,
                            &self.layout,
                            &self.shader,
                            self.format,
                            "vertex",
                            "spread_shadow_fragment",
                        )
                    });
                    let data = [
                        shape_radii.map(|r| r[0]),
                        shape_radii.map(|r| r[1]),
                        edge_radii.map(|r| r[0]),
                        edge_radii.map(|r| r[1]),
                        [
                            shape.x - edge.x,
                            shape.y - edge.y,
                            shape.width,
                            shape.height,
                        ],
                        [edge.width, edge.height, *blur, u8::from(*inset) as f32],
                        [0.; 4],
                        [0.; 4],
                    ];
                    let mut sample = Sample::new(Kind::SpreadShadow, self.parameter_binding(data));
                    sample.uv = [
                        bounds.x - edge.x,
                        bounds.y - edge.y,
                        bounds.width,
                        bounds.height,
                    ];
                    plan.emit(ctx, bounds, sample, &Brush::solid(*color))?;
                }
                PaintCommand::GlyphShadow {
                    run,
                    baseline,
                    mode,
                    blur,
                    color,
                } => {
                    // Unblurred monochrome glyphs can share the normal glyph batch.
                    if *blur == 0. && !run.glyphs.iter().any(|g| g.bitmap.is_some()) {
                        self.record(
                            &[PaintCommand::DrawGlyphRun {
                                run: run.clone(),
                                baseline: *baseline,
                                mode: *mode,
                                color: *color,
                            }],
                            ctx,
                            plan,
                        )?;
                        continue;
                    }
                    let pad = blur * 2. + 2.;
                    let mut bounds: Option<[f32; 4]> = None;
                    for g in &run.glyphs {
                        let Some(r) = g
                            .bitmap
                            .as_ref()
                            .map(|b| b.bounds())
                            .or_else(|| g.outline.as_ref().map(|o| o.bounds()))
                        else {
                            continue;
                        };
                        let x = baseline[0] + g.origin[0] + r.x * run.size;
                        let y = baseline[1] + g.origin[1] + r.y * run.size;
                        let right = x + r.width * run.size;
                        let bottom = y + r.height * run.size;
                        bounds = Some(bounds.map_or([x, y, right, bottom], |[l, t, r, b]| {
                            [l.min(x), t.min(y), r.max(right), b.max(bottom)]
                        }));
                    }
                    let Some([x, y, r, b]) = bounds else { continue };
                    let bounds = Rect::new(x - pad, y - pad, r - x + pad * 2., b - y + pad * 2.);
                    if ctx
                        .clip
                        .is_some_and(|c| c.intersect(ctx.bounds(bounds)).is_empty())
                    {
                        continue;
                    }
                    self.glyph_blur.get_or_insert_with(|| {
                        quad_pipeline(
                            &self.device,
                            &self.layout,
                            &self.shader,
                            self.format,
                            "vertex",
                            "glyph_blur_fragment",
                        )
                    });
                    let mask = Context { clip: None, ..ctx };
                    plan.begin_layer();
                    plan.begin_layer();
                    self.record(
                        &[PaintCommand::DrawGlyphRun {
                            run: run.clone(),
                            baseline: *baseline,
                            mode: *mode,
                            color: Color([255; 4]),
                        }],
                        mask,
                        plan,
                    )?;
                    let [a, b, c, d, _, _] = ctx.transform.as_coeffs();
                    for (axis, ink, context) in
                        [([a, b], Color([255; 4]), mask), ([c, d], *color, ctx)]
                    {
                        let level = plan.level() - 1;
                        plan.segments.push(Segment {
                            level,
                            clear: false,
                            batches: vec![],
                        });
                        let sigma = blur * 0.5 * plan.scale;
                        let brush = Brush {
                            color: linear(ink),
                            gradient: [axis[0] as f32 * sigma, axis[1] as f32 * sigma, 0., 0.],
                            binding: BrushBinding::Layer(level),
                        };
                        plan.emit(
                            context,
                            bounds,
                            Sample::new(Kind::GlyphBlur, self.white.clone()),
                            &brush,
                        )?;
                    }
                }
                PaintCommand::RoundedBorder {
                    rect,
                    radius,
                    width,
                    color,
                } => {
                    let mut brush = Brush::solid(*color);
                    brush.gradient = [
                        rect.width * 0.5 - width,
                        rect.height * 0.5 - width,
                        (radius - width).max(0.),
                        4.,
                    ];
                    plan.emit(ctx, *rect, self.centered_sample(*rect), &brush)?;
                }
                PaintCommand::PaintRect(rect, paint) => {
                    let brush = self.brush(paint)?;
                    plan.emit(ctx, *rect, self.white_sample(), &brush)?;
                }
                PaintCommand::FillPath(rect, path, color) => {
                    self.paint_path(plan, ctx, *rect, path, &Paint::Solid(*color))?;
                }
                PaintCommand::PaintPath(path, paint) => {
                    self.paint_path(plan, ctx, path.bounds(), path, paint)?;
                }
                PaintCommand::DrawTexture(rect, id) => {
                    if rect.is_empty()
                        || ctx
                            .clip
                            .is_some_and(|clip| clip.intersect(ctx.bounds(*rect)).is_empty())
                    {
                        continue;
                    }
                    let status = self.external.status(*id);
                    if status != crate::TextureStatus::Ready {
                        return Err(Box::new(crate::TextureError { id: *id, status }));
                    }
                    let kind = match self.external.entries[id].alpha {
                        crate::TextureAlpha::Straight => Kind::Image,
                        crate::TextureAlpha::Premultiplied => Kind::Premultiplied,
                    };
                    let start = plan.instances.len();
                    plan.emit(
                        ctx,
                        *rect,
                        Sample {
                            kind,
                            binding: SampleBinding::External(*id),
                            uv: [0., 0., 1., 1.],
                        },
                        &Brush::solid(Color([255; 4])),
                    )?;
                    if plan.instances.len() > start {
                        // Lengths of the transformed local axes, independent of
                        // translation, rotation and the visible clip fraction.
                        let [a, b, c, d, ..] = ctx.transform.as_coeffs();
                        let logical = [
                            f64::from(rect.width) * a.hypot(b),
                            f64::from(rect.height) * c.hypot(d),
                        ];
                        if let Some(used) = plan.surfaces.iter_mut().find(|s| s.id == *id) {
                            for (extent, n) in used.logical.iter_mut().zip(logical) {
                                *extent = extent.max(n);
                            }
                        } else {
                            plan.surfaces.push(SurfaceUse {
                                id: *id,
                                logical,
                                observed: None,
                                lease: None,
                            });
                        }
                    }
                }
                PaintCommand::Background {
                    area,
                    tile,
                    period,
                    source,
                } => {
                    if area.is_empty()
                        || tile.is_empty()
                        || period.iter().any(|n| !n.is_finite() || *n <= 0.)
                    {
                        continue;
                    }
                    let (mut sample, mut brush) = match source {
                        silvan_schema::BackgroundSource::Image(image) => {
                            let mut brush = Brush::solid(Color([255; 4]));
                            brush.gradient[3] = 6.;
                            (self.image_sample(image)?, brush)
                        }
                        silvan_schema::BackgroundSource::Gradient(gradient) => {
                            let mut brush = self.brush(&Paint::Linear(gradient.clone()))?;
                            brush.gradient[0] *= tile.width;
                            brush.gradient[1] *= tile.height;
                            brush.gradient[3] = 7.;
                            (self.white_sample(), brush)
                        }
                    };
                    sample.uv = [
                        (area.x - tile.x) / period[0],
                        (area.y - tile.y) / period[1],
                        area.width / period[0],
                        area.height / period[1],
                    ];
                    brush.color = [period[0] / tile.width, period[1] / tile.height, 1., 1.];
                    plan.emit(ctx, *area, sample, &brush)?;
                }
                PaintCommand::Hairline { from, to, color } => {
                    plan.scale_dependent = true;
                    let map = |p: [f32; 2]| {
                        ctx.transform * silvan_schema::Point::new(p[0].into(), p[1].into())
                    };
                    let (a, b) = (map(*from), map(*to));
                    let d = b - a;
                    let len = d.x.hypot(d.y);
                    if !len.is_finite() {
                        return Err("nonfinite hairline".into());
                    }
                    if len == 0. {
                        continue;
                    }
                    let scale = f64::from(plan.scale);
                    let snap = |v: f64| ((v * scale).floor() + 0.5) / scale;
                    let x = if d.x == 0. { snap(a.x) } else { a.x };
                    let y = if d.y == 0. { snap(a.y) } else { a.y };
                    let transform =
                        Affine::new([d.x, d.y, -d.y / len / scale, d.x / len / scale, x, y]);
                    plan.emit(
                        Context { transform, ..ctx },
                        Rect::new(0., -0.5, 1., 1.),
                        self.white_sample(),
                        &Brush::solid(*color),
                    )?;
                }
                PaintCommand::DrawImage(rect, image) => {
                    if rect.is_empty()
                        || ctx
                            .clip
                            .is_some_and(|r| r.intersect(ctx.bounds(*rect)).is_empty())
                    {
                        continue;
                    }
                    plan.emit(
                        ctx,
                        *rect,
                        self.image_sample(image)?,
                        &Brush::solid(Color([255; 4])),
                    )?;
                }
                #[cfg(any(feature = "slug", feature = "raster-text"))]
                PaintCommand::DrawGlyphRun {
                    run,
                    baseline,
                    color,
                    mode,
                } => {
                    let brush = Brush::solid(*color);
                    let color_glyph = Brush::solid(Color([255, 255, 255, color.0[3]]));
                    plan.scale_dependent |= cfg!(feature = "raster-text")
                        && matches!(mode, TextRenderMode::Auto | TextRenderMode::Raster);
                    let [a, b, c, d, _, _] = ctx.transform.as_coeffs();
                    let effective = plan.scale * a.hypot(b).max(c.hypot(d)) as f32;
                    let requested = *mode;
                    #[cfg(all(feature = "raster-text", feature = "slug"))]
                    let requested = if requested == TextRenderMode::Auto {
                        self.auto_slug_max_ppem
                            .map_or(TextRenderMode::Raster, |max| {
                                plan.auto_mode(run, ctx.transform, effective * run.size, max)
                            })
                    } else {
                        requested
                    };
                    self.glyphs.prepare_run(
                        run,
                        *baseline,
                        requested,
                        *mode == TextRenderMode::Auto,
                        effective,
                        |rect, sample| {
                            let ink = if sample.kind == Kind::Image {
                                &color_glyph
                            } else {
                                &brush
                            };
                            plan.emit(ctx, rect, sample, ink)
                        },
                    )?;
                }
                #[cfg(not(any(feature = "slug", feature = "raster-text")))]
                PaintCommand::DrawGlyphRun { .. } => {
                    return Err("text requires raster-text or slug".into());
                }
            }
        }
        if !clips.is_empty() {
            return Err("unclosed PushClip in display list".into());
        }
        Ok(())
    }
}
