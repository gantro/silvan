//! An imperative recorder. Nested closures scope transforms, clips and opacity.
pub use silvan_schema::canvas::{
    Affine, CanvasGroup, ClipShape, ColorStop, ExternalTextureId, LinearGradient, Paint,
};
use silvan_schema::{
    Color, DisplayList, GlyphRun, Image, Outline, PaintCommand, Rect, TextRenderMode,
};
use std::sync::Arc;

#[derive(Default)]
pub struct Canvas {
    commands: Vec<PaintCommand>,
}
impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn fill_rect(&mut self, rect: Rect, paint: impl Into<Paint>) {
        self.commands
            .push(PaintCommand::PaintRect(rect, paint.into()));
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
        self.commands
            .push(PaintCommand::Group(group, child.finish()));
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
