use crate::{
    Cascade, Color, Document, Font, FontRegistry, InputView, LayoutTree, Stylesheet,
    TextRenderMode, View,
};

/// Configure one retained document and its initial window in logical pixels.
#[must_use]
pub struct App<'a> {
    title: String,
    size: [u32; 2],
    clear: Color,
    font: Option<FontRegistry>,
    mode: TextRenderMode,
    sheets: Vec<&'a Stylesheet>,
}

impl Default for App<'_> {
    fn default() -> Self {
        Self {
            title: "Silvan".into(),
            size: [800, 600],
            clear: Color([255; 4]),
            font: None,
            mode: if cfg!(all(feature = "slug", not(feature = "raster-text"))) {
                TextRenderMode::Slug
            } else {
                TextRenderMode::Raster
            },
            sheets: Vec::new(),
        }
    }
}

impl<'a> App<'a> {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }

    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.size = [width, height];
        self
    }

    pub fn clear_color(mut self, color: Color) -> Self {
        self.clear = color;
        self
    }

    /// Supply the face used for measurement and rendering.
    pub fn font(self, font: Font) -> Self {
        self.font_registry(font.into())
    }

    /// Supply named application faces in fallback order.
    pub fn font_registry(mut self, fonts: FontRegistry) -> Self {
        self.font = Some(fonts);
        self
    }

    pub fn text_mode(mut self, mode: TextRenderMode) -> Self {
        self.mode = mode;
        self
    }

    /// Append an author stylesheet in cascade order.
    pub fn stylesheet(mut self, sheet: &'a Stylesheet) -> Self {
        self.sheets.push(sheet);
        self
    }

    /// Mount the root once and compute its initial layout without opening a window.
    pub fn mount(self, root: impl FnOnce() -> View) -> crate::Result<InputView<'a>> {
        if self.size.contains(&0) {
            return Err("app size must be positive".into());
        }
        let font = self
            .font
            .ok_or("supply a font with App::font before mounting")?;
        #[cfg(feature = "macros")]
        let defaults = [crate::control_stylesheet()];
        #[cfg(not(feature = "macros"))]
        let defaults = [];
        let layout = LayoutTree::new(Cascade::new(&defaults, &self.sheets), font);
        let mut document = Document::new();
        let id = document.mount(root());
        Ok(InputView::new(
            document,
            id,
            layout,
            self.size.map(|n| n as f32),
            self.mode,
        )?)
    }

    #[cfg(feature = "desktop")]
    pub fn run(self, root: impl FnOnce() -> View) -> crate::Result<()> {
        self.run_with(root, |_| Ok(crate::WindowAction::Keep))
    }

    /// Run the document with a callback after every successful presentation.
    #[cfg(feature = "desktop")]
    pub fn run_with(
        mut self,
        root: impl FnOnce() -> View,
        presented: impl FnMut(&mut InputView<'a>) -> std::result::Result<crate::WindowAction, String>
        + 'a,
    ) -> crate::Result<()> {
        let title = std::mem::take(&mut self.title);
        let size = self.size;
        let clear = self.clear;
        crate::run_input_window_with(&title, size, self.mount(root)?, clear, presented)
    }
}
