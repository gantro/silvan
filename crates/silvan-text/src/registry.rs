use crate::{Font, paragraph::NumericSpacing};
#[cfg(feature = "system-fonts")]
mod system;

use silvan_schema::FaceId;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

// Shared registries can be extended or replaced between two view updates.
// Lazy realization of a face from the same catalog does not change its identity.
static NEXT_REVISION: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum FontStyle {
    #[default]
    Normal,
    Italic,
    Oblique,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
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
    generic: &'static str,
    weight: u16,
    style: FontStyle,
    font: Font,
    discovered: bool,
}

/// Explicit application fonts. Unnamed fallback families are tried in registration order.
pub struct FontRegistry {
    revision: u64,
    faces: Vec<Face>,
    #[cfg(feature = "system-fonts")]
    system: Option<system::SystemFonts>,
    instances: HashMap<(usize, u16), Font>,
    zero_widths: HashMap<(FontRequest, NumericSpacing), f32>,
}
impl From<Font> for FontRegistry {
    fn from(font: Font) -> Self {
        Self::new("sans-serif", font)
    }
}
impl FontRegistry {
    pub fn new(family: impl Into<String>, font: Font) -> Self {
        let mut registry = Self {
            revision: 0,
            faces: vec![],
            #[cfg(feature = "system-fonts")]
            system: None,
            instances: HashMap::new(),
            zero_widths: HashMap::new(),
        };
        registry.register(family, 400, FontStyle::Normal, font);
        registry
    }
    /// Cache key for shaping with the current set of available faces.
    pub fn revision(&self) -> u64 {
        self.revision
    }
    /// Append installed desktop faces as the last fallback tier. Explicit faces
    /// always have priority. The installed catalog is a snapshot per registry.
    #[cfg(feature = "system-fonts")]
    pub fn discover_system_fonts(&mut self) -> usize {
        if self.system.is_none() {
            self.revision = NEXT_REVISION.fetch_add(1, Ordering::Relaxed);
        }
        self.zero_widths.clear();
        self.system
            .get_or_insert_with(system::SystemFonts::discover)
            .len()
    }
    pub fn register(
        &mut self,
        family: impl Into<String>,
        weight: u16,
        style: FontStyle,
        font: Font,
    ) -> FaceId {
        self.revision = NEXT_REVISION.fetch_add(1, Ordering::Relaxed);
        self.zero_widths.clear();
        let id = font.id();
        self.faces.push(Face {
            generic: font.generic(),
            family: family.into().to_lowercase(),
            weight,
            style,
            font,
            discovered: false,
        });
        id
    }
    /// Advance of U+0030 in ems, with the CSS horizontal fallback for a missing glyph.
    pub fn zero_advance(&mut self, request: &FontRequest, numeric: NumericSpacing) -> f32 {
        let key = (request.clone(), numeric);
        if let Some(width) = self.zero_widths.get(&key) {
            return *width;
        }
        let (face, missing) = self.resolve(&self.candidates(request), request, "0");
        let width = if missing {
            0.5
        } else {
            self.instance(face, request.weight)
                .shape_directed("0", 1., None, "", "", numeric)
                .map_or(0.5, |r| r.advance[0])
        };
        self.zero_widths.insert(key, width);
        width
    }
    pub fn underline_thickness(&self, face: FaceId, size: f32) -> Option<f32> {
        self.faces
            .iter()
            .find(|f| f.font.id() == face)?
            .font
            .underline(size)
    }
    pub(crate) fn candidates(&self, request: &FontRequest) -> Vec<usize> {
        let mut order: Vec<_> = (0..self.faces.len())
            .filter(|&i| !self.faces[i].discovered)
            .collect();
        order.sort_by_key(|&i| {
            let face = &self.faces[i];
            let family = request
                .families
                .iter()
                .position(|s| {
                    s.eq_ignore_ascii_case(&face.family)
                        || s == face.generic
                        || (i == 0 && s == "system-ui")
                })
                .unwrap_or_else(|| {
                    request.families.len()
                        + self
                            .faces
                            .iter()
                            .position(|f| !f.discovered && f.family == face.family)
                            .unwrap()
                });
            (family, face_rank(request, face.style, face.weight))
        });
        order
    }
    pub(crate) fn resolve(
        &mut self,
        order: &[usize],
        _request: &FontRequest,
        cluster: &str,
    ) -> (usize, bool) {
        if let Some(&i) = order.iter().find(|&&i| self.faces[i].font.covers(cluster)) {
            (i, false)
        } else {
            #[cfg(feature = "system-fonts")]
            if let Some(system) = &mut self.system
                && let Some(index) = system.resolve(&mut self.faces, _request, cluster)
            {
                return (index, false);
            }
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

fn face_rank(request: &FontRequest, style: FontStyle, weight: u16) -> (u8, (u8, u16)) {
    let style = match (request.style, style) {
        (a, b) if a == b => 0,
        (_, FontStyle::Oblique) | (FontStyle::Oblique, FontStyle::Italic) => 1,
        _ => 2,
    };
    // CSS Fonts weight search prefers 500 over a lighter face for a 400 request.
    let (w, target) = (weight, request.weight);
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
    (style, rank)
}
