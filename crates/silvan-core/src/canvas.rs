//! An imperative recorder. Nested closures scope transforms, clips and opacity.
pub use silvan_schema::canvas::{
    Affine, CanvasGroup, ClipShape, ColorStop, ExternalTextureId, LinearGradient, Paint,
};
use silvan_schema::{
    Color, DisplayList, GlyphRun, Image, Outline, PaintCommand, Rect, TextRenderMode,
};
use std::sync::Arc;
mod camera;
mod hits;
pub(crate) use camera::project;
pub use camera::{Camera, TwoContact};
pub use hits::HitRegions;

#[derive(Default)]
pub struct Canvas {
    commands: Vec<PaintCommand>,
    hits: HitRegions,
}
impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn fill_rect(&mut self, rect: Rect, paint: impl Into<Paint>) {
        self.commands
            .push(PaintCommand::PaintRect(rect, paint.into()));
    }
    /// Record an interactive rectangle. Unkeyed paint is always decorative.
    pub fn fill_rect_region(&mut self, key: u64, rect: Rect, paint: impl Into<Paint>) {
        let paint = paint.into();
        self.hits.record(key, ClipShape::Rect(rect), &paint);
        self.fill_rect(rect, paint);
    }
    /// Record an interactive fill or expanded stroke using the very same outline.
    pub fn fill_region(&mut self, key: u64, path: &Outline, paint: impl Into<Paint>) {
        let paint = paint.into();
        self.hits.record(key, ClipShape::Path(path.clone()), &paint);
        self.fill(path, paint);
    }
    pub fn fill(&mut self, path: &Outline, paint: impl Into<Paint>) {
        self.commands
            .push(PaintCommand::PaintPath(path.clone(), paint.into()));
    }
    /// Instance a compiled icon in a destination rectangle. Its currentColor follows the tint.
    pub fn icon(&mut self, rect: Rect, icon: &Outline, color: Color) {
        self.commands
            .push(PaintCommand::FillPath(rect, icon.clone(), color));
    }
    pub fn image(&mut self, rect: Rect, image: Arc<Image>) {
        self.commands.push(PaintCommand::DrawImage(rect, image));
    }
    pub fn texture(&mut self, rect: Rect, id: ExternalTextureId) {
        self.commands.push(PaintCommand::DrawTexture(rect, id));
    }
    /// Use the advance and metrics of the same shaped run for measurement and painting.
    pub fn text(
        &mut self,
        run: Arc<GlyphRun>,
        baseline: [f32; 2],
        color: Color,
        mode: TextRenderMode,
    ) {
        self.commands.push(PaintCommand::DrawGlyphRun {
            run,
            baseline,
            color,
            mode,
        });
    }
    fn group(&mut self, group: CanvasGroup, record: impl FnOnce(&mut Self)) {
        let mut child = Self::new();
        record(&mut child);
        let (commands, regions) = child.finish_with_hits();
        self.hits.group(&group, regions);
        self.commands.push(PaintCommand::Group(group, commands));
    }
    pub fn transformed(&mut self, transform: Affine, record: impl FnOnce(&mut Self)) {
        self.group(CanvasGroup::Transform(transform), record);
    }
    pub fn clipped(&mut self, clip: ClipShape, record: impl FnOnce(&mut Self)) {
        self.group(CanvasGroup::Clip(clip), record);
    }
    pub fn layer(&mut self, opacity: f32, record: impl FnOnce(&mut Self)) {
        self.group(CanvasGroup::Layer { opacity }, record);
    }
    /// Instance an already recorded subtree without copying its commands.
    pub fn draw(&mut self, transform: Affine, commands: Arc<[PaintCommand]>) {
        self.commands.push(PaintCommand::Group(
            CanvasGroup::Transform(transform),
            commands,
        ));
    }
    /// Keep the hit map for independent picking or use Document::bind_interactive_canvas.
    pub fn finish_with_hits(self) -> (Arc<[PaintCommand]>, HitRegions) {
        (self.commands.into(), self.hits)
    }
    /// Finish a paint-only recording, discarding any hit regions.
    pub fn finish(self) -> Arc<[PaintCommand]> {
        self.commands.into()
    }
    pub fn display_list(self, clear: Color) -> DisplayList {
        DisplayList {
            clear,
            commands: self.commands,
        }
    }
}
