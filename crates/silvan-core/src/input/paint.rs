use super::*;
use crate::paragraph::text_style;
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
fn label(
    fonts: &mut FontRegistry,
    text: &str,
    style: &TextStyle,
    area: Rect,
    center: bool,
    color: Color,
    mode: TextRenderMode,
) -> Result<Vec<PaintCommand>, String> {
    let para = ShapedParagraph::new(fonts, &[Span { text, style }], false)?;
    let mut commands = vec![];
    for line in para.layout(area.width, false, false) {
        let x = area.x
            + if center {
                (area.width - line.width) / 2.
            } else {
                0.
            };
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
    Ok(commands)
}
impl InputView<'_> {
    pub(super) fn rebuild_visuals(&mut self) -> Result<(), String> {
        let colors = ControlColors::for_scheme(self.layout.theme());
        self.visuals.clear();
        self.options.clear();
        for id in self.document.subtree(self.root) {
            let kind = self.widget(id);
            if kind == Widget::Other {
                continue;
            }
            let Some(r) = self.layout.local_bounds(id) else {
                continue;
            };
            let style = self.layout.style(id).unwrap();
            let color = if self.attr(id, "disabled").is_some() {
                colors.muted
            } else {
                style.color()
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
                    if self.attr(id, "checked").is_some() {
                        let mark = if kind == Widget::Check { "✓" } else { "●" };
                        metrics.size = s;
                        metrics.line_height = s;
                        out.extend(label(
                            &mut self.layout.fonts(),
                            mark,
                            &metrics,
                            Rect::new(x, y, s, s),
                            true,
                            color,
                            self.mode,
                        )?);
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
                Widget::Text | Widget::Multiline => {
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
                    out.extend(self::label(
                        &mut self.layout.fonts(),
                        &label,
                        &metrics,
                        Rect::new(r.x + 8., r.y, r.width - 16., r.height),
                        false,
                        color,
                        self.mode,
                    )?);
                    if kind == Widget::Select {
                        out.extend(self::label(
                            &mut self.layout.fonts(),
                            "▾",
                            &metrics,
                            Rect::new(r.x + r.width - size - 5., r.y, size, r.height),
                            false,
                            color,
                            self.mode,
                        )?);
                    }
                }
                _ => {}
            }
            out.push(PaintCommand::PopClip);
            self.visuals.insert(id, v);
        }
        if let Some(id) = self.popup
            && let Some(r) = self.layout.bounds(id)
        {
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
            let current = opts
                .iter()
                .position(|&id| Some(id) == self.highlight)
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
                    if Some(opt) == self.highlight {
                        colors.selection
                    } else {
                        colors.surface
                    },
                );
                let text = self.text_content(opt).replace(['\r', '\n'], " ");
                let ink = if self.attr(opt, "disabled").is_some() {
                    colors.muted
                } else {
                    colors.ink
                };
                out.extend(label(
                    &mut self.layout.fonts(),
                    &text,
                    &metrics,
                    Rect::new(area.x + 8., area.y, area.width - 16., area.height),
                    false,
                    ink,
                    self.mode,
                )?);
                out.push(PaintCommand::PopClip);
                self.options.push((opt, area, out));
            }
        }
        Ok(())
    }
}
