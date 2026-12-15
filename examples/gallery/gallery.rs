use silvan::{
    Cascade, Color, DisplayList, Document, Font, Interaction, LayoutTree, NodeId, TextRenderMode,
    css, css_file, html, signal,
};

pub struct Gallery {
    pub doc: Document,
    pub root: NodeId,
    pub layout: LayoutTree<'static>,
    pub viewport: [f32; 2],
    pub interaction: Interaction,
}
impl Gallery {
    pub fn new(viewport: [f32; 2]) -> silvan::Result<Self> {
        let reversed = signal(false);
        let classes = reversed.clone();
        let label = reversed.clone();
        let compact = signal(false);
        let panel_class = compact.clone();
        let panel_label = compact.clone();
        let mut doc = Document::new();
        let root = doc.mount(html! {
            <main id="gallery">
                <header><h1>"CSS gallery"</h1><p>"Resize the window to compare layouts. Scroll to explore the samples."</p></header>
                <article>
                    <section>
                        <div class="section-head"><h2>"Flexible widths"</h2>
                            <button on:click={move |_| reversed.update(|v| *v = !*v)}>
                                {move || if label.get() { "Restore order" } else { "Reverse order" }}
                            </button>
                        </div>
                        <p class="note">"The middle swatch receives twice the available space."</p>
                        <div class={move || if classes.get() { "strip reversed" } else { "strip" }}>
                            <div class="tile moss"><span>"1 share"</span><strong>"Moss"</strong></div>
                            <div class="tile sage" data-share="2"><span>"2 shares"</span><strong>"Sage"</strong></div>
                            <div class="tile sand"><span>"1 share"</span><strong>"Sand"</strong></div>
                        </div>
                    </section>
                    <div class="rule"/>
                    <section><h2>"Grid tracks"</h2><p class="note">"A fixed leading column and two fractional tracks."</p>
                        <div class="tracks"><div>"Fixed"</div><div>"1fr"</div><div class="wide">"2fr"</div></div>
                    </section>
                    <div class="rule"/>
                    <section>
                        <div class="section-head"><h2>"The cascade"</h2>
                            <button id="resize-panel" on:click={move |_| compact.update(|v| *v = !*v)}>
                                {move || if panel_label.get() { "Full width" } else { "Narrow panel" }}
                            </button>
                        </div>
                        <p class="note">"Each card shows its background source. Columns fit the panel with a 160px minimum."</p>
                        <div id="sources" class={move || if panel_class.get() { "cascade compact" } else { "cascade" }}>
                            <div class="chip">"Default"</div><div class="chip accent">"Class"</div>
                            <div class="chip accent" style="background: #e1b49a">"Inline"</div>
                            <div class="chip accent" data-fixed="" style="background: #e1b49a">"Important"</div>
                        </div>
                    </section>
                    <div class="rule"/>
                    <section><h2>"Nested scrolling"</h2><p class="note">"Scroll inside the panel. At its edge, scrolling continues on the page."</p>
                        <div class="samples"><p>"Moss green"</p><p class="alternate">"Sage leaf"</p><p>"Warm sand"</p><p class="alternate">"Terracotta"</p><p>"Graphite"</p><p class="alternate">"Parchment"</p></div>
                    </section>
                </article>
            </main>
        });
        let font = Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?;
        let defaults = css!(".chip { background: #e7e4d8; padding: 12px; }");
        let layout = LayoutTree::new(Cascade::new(&[defaults], &[css_file!("gallery.css")]), font);
        let mut gallery = Self {
            doc,
            root,
            layout,
            viewport,
            interaction: Interaction::default(),
        };
        gallery.update()?;
        Ok(gallery)
    }
    pub fn update(&mut self) -> Result<(), String> {
        self.layout
            .update(&self.doc, self.root, self.viewport, self.interaction)?;
        Ok(())
    }
    pub fn scene(&self) -> DisplayList {
        self.layout
            .display_list(Color([246, 244, 235, 255]), TextRenderMode::Raster)
    }
    pub fn button(&self, mut target: Option<NodeId>) -> Option<NodeId> {
        while let Some(id) = target {
            let n = self.doc.node(id)?;
            if n.tag() == Some("button") {
                return Some(id);
            }
            target = n.parent();
        }
        None
    }
}
