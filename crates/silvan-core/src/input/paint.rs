use super::*;
use crate::paragraph::{aligned_offset, text_options, text_style};
use silvan_schema::css::Property as P;
use silvan_text::paragraph::TextOptions;
use silvan_text::{
    FontRegistry,
    paragraph::{ShapedParagraph, Span, TextStyle},
};

pub(super) struct ControlColors {
    pub selection: Color,
    pub muted: Color,
    surface: Color,
    ink: Color,
}
impl ControlColors {
    pub fn for_scheme(scheme: crate::ColorScheme) -> Self {
        match scheme {
            crate::ColorScheme::Light => Self {
                selection: Color([155, 201, 225, 255]),
                muted: Color([100, 111, 118, 255]),
                surface: Color([249, 251, 248, 255]),
                ink: Color([27, 45, 54, 255]),
            },
            crate::ColorScheme::Dark => Self {
                selection: Color([39, 87, 110, 255]),
                muted: Color([161, 170, 174, 255]),
                surface: Color([38, 45, 49, 255]),
                ink: Color([237, 242, 244, 255]),
            },
        }
    }
}
fn fill(out: &mut Vec<PaintCommand>, r: Rect, color: Color) {
    out.push(PaintCommand::FillRect(r, color));
}
// Text and artwork (e.g. the select arrow) can coexist on a single control.
#[derive(Default)]
pub(super) struct Labels(HashMap<(NodeId, bool), Label>);
struct Label {
    fonts: u64,
    text: String,
    metrics: TextStyle,
    options: TextOptions,
    paragraph: ShapedParagraph,
}
impl Labels {
    pub(super) fn get(
        &mut self,
        key: (NodeId, bool),
        fonts: &mut FontRegistry,
        text: &str,
        style: &TextStyle,
        options: TextOptions,
    ) -> Result<&ShapedParagraph, String> {
        if !self.0.get(&key).is_some_and(|l| {
            l.fonts == fonts.revision()
                && l.text == text
                && l.metrics == *style
                && l.options == options
        }) {
            self.0.insert(
                key,
                Label {
                    fonts: fonts.revision(),
                    text: text.to_owned(),
                    metrics: style.clone(),
                    options,
                    paragraph: ShapedParagraph::styled(
                        fonts,
                        &[Span { text, style }],
                        &[options],
                        false,
                    )?,
                },
            );
        }
        Ok(&self.0[&key].paragraph)
    }
}
fn label(
    para: &ShapedParagraph,
    area: Rect,
    align: Option<&str>,
    color: Color,
    mode: TextRenderMode,
) -> Vec<PaintCommand> {
    let mut commands = vec![];
    for line in para.layout(area.width, false, false) {
        let x = area.x + aligned_offset(align, line.rtl, (area.width - line.width).max(0.));
        let top = area.y + (area.height - line.height) / 2.;
        for f in line.fragments {
            if !f.blank {
                commands.push(PaintCommand::DrawGlyphRun {
                    run: f.run,
                    baseline: [x + f.x, top + f.baseline],
                    color,
                    mode,
                });
            }
        }
    }
    commands
}
impl InputView<'_> {
    pub(super) fn rebuild_visuals(&mut self) -> Result<(), String> {
        #[cfg(feature = "canvas")]
        self.layout.invalidate_controls();
        self.labels
            .0
            .retain(|(id, _), _| self.document.node(*id).is_some());
        self.visuals.clear();
        self.options.clear();
        for index in 0..self.controls.len() {
            let id = self.controls[index];
            let kind = self.widget(id);
            if kind == Widget::Other {
                continue;
            }
            let Some(r) = self.layout.local_bounds(id) else {
                continue;
            };
            let style = self.layout.style(id).unwrap();
            let colors = ControlColors::for_scheme(style.scheme);
            let color = if self.disabled(id) {
                colors.muted
            } else {
                let ink = self.layout.paint_color(id);
                if matches!(kind, Widget::Check | Widget::Radio | Widget::Range) {
                    style
                        .get(&P::AccentColor)
                        .and_then(|v| v.used_color(ink))
                        .unwrap_or(ink)
                } else {
                    ink
                }
            };
            let mut metrics = text_style(style);
            let size = metrics.size.max(1.);
            let mut v = Visual::default();
            let out = &mut v.commands;
            out.push(PaintCommand::PushClip(r));
            match kind {
                Widget::Check | Widget::Radio => {
                    let s = r.width.min(r.height).min(20.);
                    let x = r.x + (r.width - s) / 2.;
                    let y = r.y + (r.height - s) / 2.;
                    if self.document.is_checked(id) {
                        let mark = if kind == Widget::Check { "✓" } else { "●" };
                        metrics.size = s;
                        metrics.line_height = s;
                        let para = self.labels.get(
                            (id, true),
                            &mut self.layout.fonts(),
                            mark,
                            &metrics,
                            TextOptions::default(),
                        )?;
                        out.extend(label(
                            para,
                            Rect::new(x, y, s, s),
                            Some("center"),
                            color,
                            self.mode,
                        ));
                    }
                }
                Widget::Range => {
                    let (min, max, _, value) = self.range(id);
                    let width = (r.width - 16.).max(0.);
                    let x = r.x + 8.;
                    let y = r.y + r.height / 2.;
                    let t = if max > min {
                        ((value - min) / (max - min)) as f32
                    } else {
                        0.
                    };
                    fill(out, Rect::new(x, y - 2., width, 4.), colors.muted);
                    fill(out, Rect::new(x, y - 2., t * width, 4.), color);
                    fill(out, Rect::new(x + t * width - 5., y - 8., 10., 16.), color);
                }
                Widget::Text | Widget::Password | Widget::Multiline => {
                    let visual = self.editor_visual(id, r, kind == Widget::Multiline, color)?;
                    self.visuals.insert(id, visual);
                    continue;
                }
                Widget::Select | Widget::Button
                    if kind == Widget::Select || self.tag(id) == Some("input") =>
                {
                    let label = if kind == Widget::Select {
                        self.selected(id)
                            .map(|o| self.text_content(o))
                            .unwrap_or_default()
                    } else {
                        self.attr(id, "value").unwrap_or_default().to_owned()
                    };
                    let label = label.replace(['\r', '\n'], " ");
                    let mut area = self.layout.content_box(id, r);
                    out.push(PaintCommand::PushClip(area));
                    if let Some((root, key)) = self.explorer_item(id)
                        && let Some(row) = self.document.explorers[&root].row(key)
                    {
                        explorer::decorate(&row, &mut area, color, out);
                    }
                    if kind == Widget::Select {
                        let rtl = style.word(P::Direction) == Some("rtl");
                        let slot = size.min(area.width);
                        area.width -= slot;
                        let x = if rtl { area.x } else { area.x + area.width };
                        if rtl {
                            area.x += slot;
                        }
                        let arrow = self.labels.get(
                            (id, true),
                            &mut self.layout.fonts(),
                            "\u{25be}",
                            &metrics,
                            TextOptions::default(),
                        )?;
                        out.extend(self::label(
                            arrow,
                            Rect::new(x, area.y, slot, area.height),
                            Some("center"),
                            color,
                            self.mode,
                        ));
                    }
                    out.push(PaintCommand::PushClip(area));
                    let para = self.labels.get(
                        (id, false),
                        &mut self.layout.fonts(),
                        &label,
                        &metrics,
                        text_options(style),
                    )?;
                    out.extend(self::label(
                        para,
                        area,
                        style.word(P::TextAlign),
                        color,
                        self.mode,
                    ));
                    out.extend([PaintCommand::PopClip, PaintCommand::PopClip]);
                }
                _ => {}
            }
            out.push(PaintCommand::PopClip);
            self.visuals.insert(id, v);
        }
        if let Some(id) = self.popup
            && let Some(r) = self.layout.bounds(id)
        {
            let colors = ControlColors::for_scheme(self.layout.style(id).unwrap().scheme);
            let metrics = text_style(self.layout.style(id).unwrap());
            let size = metrics.size.max(1.);
            let opts = self.options_for(id);
            let h = (size * 1.8).max(24.);
            let below = (self.viewport[1] - r.y - r.height).max(0.);
            let above = r.y.max(0.);
            let opens_below = below >= opts.len() as f32 * h || below >= above;
            let rows = (((if opens_below { below } else { above }) / h).floor() as usize)
                .max(1)
                .min(opts.len());
            let highlighted = self.highlighted(id);
            let current = opts
                .iter()
                .position(|&id| Some(id) == highlighted)
                .unwrap_or(0);
            let start = (current + 1).saturating_sub(rows);
            let y = if opens_below {
                r.y + r.height
            } else {
                r.y - rows as f32 * h
            };
            for (i, opt) in opts.into_iter().skip(start).take(rows).enumerate() {
                let area = Rect::new(r.x, y + i as f32 * h, r.width, h);
                let mut out = vec![PaintCommand::PushClip(area)];
                fill(
                    &mut out,
                    area,
                    if Some(opt) == highlighted {
                        colors.selection
                    } else {
                        colors.surface
                    },
                );
                let text = self.text_content(opt).replace(['\r', '\n'], " ");
                let ink = if self.disabled(opt) {
                    colors.muted
                } else {
                    colors.ink
                };
                let style = self.layout.style(id).unwrap();
                let para = self.labels.get(
                    (opt, false),
                    &mut self.layout.fonts(),
                    &text,
                    &metrics,
                    text_options(style),
                )?;
                out.extend(label(
                    para,
                    Rect::new(area.x + 8., area.y, (area.width - 16.).max(0.), area.height),
                    style.word(P::TextAlign),
                    ink,
                    self.mode,
                ));
                out.push(PaintCommand::PopClip);
                self.options.push((opt, area, out));
            }
        }
        Ok(())
    }
}
