use crate::Font;
use silvan_schema::FaceId;
use std::collections::HashMap;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FontRequest {
    pub families: Vec<String>,
    pub weight: u16,
    pub style: FontStyle,
}
impl Default for FontRequest {
    fn default() -> Self {
        Self {
            families: vec![],
            weight: 400,
            style: FontStyle::Normal,
        }
    }
}

struct Face {
    family: String,
    weight: u16,
    style: FontStyle,
    font: Font,
}

/// Explicit application fonts. Unnamed fallback families are tried in registration order.
pub struct FontRegistry {
    faces: Vec<Face>,
    instances: HashMap<(usize, u16), Font>,
}
impl From<Font> for FontRegistry {
    fn from(font: Font) -> Self {
        Self::new("sans-serif", font)
    }
}
impl FontRegistry {
    pub fn new(family: impl Into<String>, font: Font) -> Self {
        let mut registry = Self {
            faces: vec![],
            instances: HashMap::new(),
        };
        registry.register(family, 400, FontStyle::Normal, font);
        registry
    }
    pub fn register(
        &mut self,
        family: impl Into<String>,
        weight: u16,
        style: FontStyle,
        font: Font,
    ) -> FaceId {
        let id = font.id();
        self.faces.push(Face {
            family: family.into().to_lowercase(),
            weight,
            style,
            font,
        });
        id
    }
    pub(crate) fn candidates(&self, request: &FontRequest) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.faces.len()).collect();
        order.sort_by_key(|&i| {
            let face = &self.faces[i];
            let family = request
                .families
                .iter()
                .position(|s| s.eq_ignore_ascii_case(&face.family))
                .unwrap_or_else(|| {
                    request.families.len()
                        + self
                            .faces
                            .iter()
                            .position(|f| f.family == face.family)
                            .unwrap()
                });
            let style = match (request.style, face.style) {
                (a, b) if a == b => 0,
                (_, FontStyle::Oblique) | (FontStyle::Oblique, FontStyle::Italic) => 1,
                _ => 2,
            };
            // CSS Fonts weight search prefers 500 over a lighter face for a 400 request.
            let (w, target) = (face.weight, request.weight);
            let rank = if target < 400 {
                (u8::from(w > target), w.abs_diff(target))
            } else if target > 500 {
                (u8::from(w < target), w.abs_diff(target))
            } else {
                (
                    if (target..=500).contains(&w) {
                        0
                    } else if w < target {
                        1
                    } else {
                        2
                    },
                    w.abs_diff(target),
                )
            };
            (family, style, rank)
        });
        order
    }
    pub(crate) fn resolve(&self, order: &[usize], cluster: &str) -> (usize, bool) {
        if let Some(&i) = order.iter().find(|&&i| self.faces[i].font.covers(cluster)) {
            (i, false)
        } else {
            (order[0], true)
        }
    }
    pub(crate) fn instance(&mut self, index: usize, weight: u16) -> &mut Font {
        self.instances.entry((index, weight)).or_insert_with(|| {
            self.faces[index]
                .font
                .with_variations(&[(*b"wght", f32::from(weight))])
        })
    }
}
