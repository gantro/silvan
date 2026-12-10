use super::component::counter;
use silvan::{Color, DisplayList, Document, Font, NodeId, PaintCommand, Rect, TextRenderMode};

pub const SIZE: [u32; 2] = [360, 260];
const BUTTON: Rect = Rect::new(32., 176., 154., 48.);
const INK: Color = Color([26, 48, 40, 255]);
const PAPER: Color = Color([247, 247, 239, 255]);

/// Fixed logical geometry for this example. The painted button is also its hit region.
pub struct Screen {
    doc: Document,
    button: NodeId,
    value: NodeId,
    font: Font,
    number_command: usize,
    pub scene: DisplayList,
    pressed: bool,
}

fn text_command(
    font: &mut Font,
    text: &str,
    size: f32,
    baseline: [f32; 2],
    color: Color,
) -> Result<PaintCommand, String> {
    Ok(PaintCommand::DrawGlyphRun {
        run: font.shape(text, size)?.into(),
        baseline,
        color,
        mode: TextRenderMode::Raster,
    })
}

fn number(font: &mut Font, doc: &Document, id: NodeId) -> Result<PaintCommand, String> {
    text_command(
        font,
        doc.node(id).unwrap().text().unwrap(),
        72.,
        [32., 143.],
        INK,
    )
}

impl Screen {
    pub fn new() -> Result<Self, String> {
        let mut doc = Document::new();
        let root = doc.mount(counter());
        let &[heading, span, button] = doc.node(root).unwrap().children() else {
            return Err("expected a heading, value and button".into());
        };
        let child = |id| doc.node(id).unwrap().children()[0];
        let value = child(span);
        let mut font = Font::from_bytes(
            include_bytes!("../../assets/fonts/InterVariable.ttf").to_vec(),
            0,
        )?;
        let mut commands = vec![
            text_command(
                &mut font,
                doc.node(child(heading)).unwrap().text().unwrap(),
                24.,
                [32., 53.],
                INK,
            )?,
            PaintCommand::FillRect(BUTTON, Color([30, 89, 65, 255])),
            text_command(
                &mut font,
                doc.node(child(button)).unwrap().text().unwrap(),
                19.,
                [BUTTON.x + 28., BUTTON.y + 31.],
                PAPER,
            )?,
        ];
        let number_command = commands.len();
        commands.push(number(&mut font, &doc, value)?);
        Ok(Self {
            doc,
            button,
            value,
            font,
            number_command,
            scene: DisplayList {
                clear: PAPER,
                commands,
            },
            pressed: false,
        })
    }

    pub fn displayed(&self) -> &str {
        self.doc.node(self.value).unwrap().text().unwrap()
    }

    pub fn cancel_press(&mut self) {
        self.pressed = false;
    }

    /// A click requires both primary-button transitions to hit the mounted button.
    pub fn pointer_button(&mut self, down: bool, point: Option<[f64; 2]>) -> Result<bool, String> {
        let inside = point.is_some_and(|[x, y]| {
            (f64::from(BUTTON.x)..f64::from(BUTTON.x + BUTTON.width)).contains(&x)
                && (f64::from(BUTTON.y)..f64::from(BUTTON.y + BUTTON.height)).contains(&y)
        });
        if down {
            self.pressed = inside;
            return Ok(false);
        }
        if std::mem::take(&mut self.pressed)
            && inside
            && self.doc.click(self.button).contains(&self.value)
        {
            self.scene.commands[self.number_command] =
                number(&mut self.font, &self.doc, self.value)?;
            return Ok(true);
        }
        Ok(false)
    }
}
