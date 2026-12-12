use super::{Face, Font, FontRequest, FontStyle, face_rank};
use fontdb::{Database, ID};
use lru::LruCache;
use read_fonts::{FontRef, TableProvider, tables::head::Flags};
use std::{collections::HashMap, num::NonZeroUsize};

pub(super) struct SystemFonts {
    catalog: Database,
    loaded: HashMap<ID, usize>,
    matches: LruCache<(FontRequest, String), Option<usize>>,
}
impl SystemFonts {
    pub fn discover() -> Self {
        let mut catalog = Database::new();
        catalog.load_system_fonts();
        Self {
            catalog,
            loaded: HashMap::new(),
            matches: LruCache::new(NonZeroUsize::new(1024).unwrap()),
        }
    }
    pub fn len(&self) -> usize {
        self.catalog.faces().count()
    }
    pub fn resolve(
        &mut self,
        faces: &mut Vec<Face>,
        request: &FontRequest,
        cluster: &str,
    ) -> Option<usize> {
        // Noncharacters have no assigned graphic. Some desktop fonts map whole
        // Unicode ranges to one placeholder. Preserve the application fallback.
        if cluster
            .chars()
            .any(|c| (0xfdd0..=0xfdef).contains(&(c as u32)) || c as u32 & 0xffff >= 0xfffe)
        {
            return None;
        }
        let key = (request.clone(), cluster.to_owned());
        if let Some(index) = self.matches.get(&key) {
            return *index;
        }
        let mut candidates: Vec<_> = self.catalog.faces().collect();
        candidates.sort_by_cached_key(|info| {
            let family = request
                .families
                .iter()
                .position(|s| {
                    let family = match s.as_str() {
                        "serif" => fontdb::Family::Serif,
                        "sans-serif" | "system-ui" => fontdb::Family::SansSerif,
                        "monospace" => fontdb::Family::Monospace,
                        "fantasy" => fontdb::Family::Fantasy,
                        "cursive" => fontdb::Family::Cursive,
                        _ => fontdb::Family::Name(s),
                    };
                    let name = self.catalog.family_name(&family);
                    info.families
                        .iter()
                        .any(|(candidate, _)| name.eq_ignore_ascii_case(candidate))
                })
                .unwrap_or(usize::MAX);
            (
                family,
                face_rank(request, font_style(info.style), info.weight.0),
                info.post_script_name.clone(),
                info.index,
            )
        });
        let found = candidates.into_iter().find_map(|info| {
            if let Some(&i) = self.loaded.get(&info.id) {
                return faces[i].font.covers(cluster).then_some(i);
            }
            // Probe the borrowed cmap before retaining an entire font or collection.
            let mut font = self.catalog.with_face_data(info.id, |bytes, index| {
                if !covers_system_grapheme(bytes, index, cluster) {
                    return None;
                }
                Font::from_bytes(bytes.to_vec(), index).ok()
            })??;
            if !font.covers(cluster) {
                return None;
            }
            let i = faces.len();
            faces.push(Face {
                family: info.families.first()?.0.to_lowercase(),
                weight: info.weight.0,
                style: font_style(info.style),
                generic: font.generic(),
                font,
                discovered: true,
            });
            self.loaded.insert(info.id, i);
            Some(i)
        });
        self.matches.put(key, found);
        found
    }
}
// Probe a borrowed collection face before retaining its bytes. OpenType head
// flag 14 denotes generic code-range symbols rather than glyph coverage.
fn covers_system_grapheme(bytes: &[u8], index: u32, cluster: &str) -> bool {
    let Ok(face) = FontRef::from_index(bytes, index) else {
        return false;
    };
    if !face
        .head()
        .is_ok_and(|head| !head.flags().contains(Flags::LAST_RESORT_FONT))
    {
        return false;
    }
    let Some((_, _, cmap)) = face.cmap().ok().and_then(|cmap| cmap.best_subtable()) else {
        return false;
    };
    cluster.chars().all(|c| {
        crate::shaping::ignorable(c) || cmap.map_codepoint(c).is_some_and(|g| g.to_u32() != 0)
    })
}

fn font_style(s: fontdb::Style) -> FontStyle {
    match s {
        fontdb::Style::Normal => FontStyle::Normal,
        fontdb::Style::Italic => FontStyle::Italic,
        fontdb::Style::Oblique => FontStyle::Oblique,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_last_resort_cmap_does_not_count_as_installed_character_coverage() {
        let fonts = SystemFonts::discover();
        let source = fonts.catalog.faces().find_map(|face| {
            fonts.catalog.with_face_data(face.id, |bytes, index| {
                covers_system_grapheme(bytes, index, "A").then(|| (bytes.to_vec(), index))
            })?
        });
        // An empty installation has no platform cmap that can mask fallback.
        let Some((mut fixture, index)) = source else {
            return;
        };
        let face = FontRef::from_index(&fixture, index).unwrap();
        let entry = face
            .table_directory()
            .table_records()
            .iter()
            .find(|entry| entry.tag() == harfrust::Tag::new(b"head"))
            .unwrap();
        let flags = entry.offset() as usize + 16;
        fixture[flags] |= 0x40;
        assert!(!covers_system_grapheme(&fixture, index, "A"));
    }
}
