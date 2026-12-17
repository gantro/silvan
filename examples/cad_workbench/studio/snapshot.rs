//! The versioned generator defines the base assembly. Keep immutable sparse
//! overrides in key order. No UI, paths, drafts or raw memory in a model file.
use super::*;
use std::{collections::BTreeMap, fs, io::Write, path::Path};

#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub groups: u64,
    pub revision: u64,
    pub values: BTreeMap<(u64, u64), f64>,
}
impl Snapshot {
    pub fn new(groups: u64) -> Self {
        Self {
            groups,
            revision: 0,
            values: BTreeMap::new(),
        }
    }
    pub fn sheet(&self, keys: &[u64]) -> Sheet {
        Sheet::from_snapshot(false, keys, self.groups, self.values.clone())
    }
    pub fn capture(&self, grid: &PropertyGrid) -> Self {
        let mut next = self.clone();
        next.revision += grid.revision();
        for (part, id, value) in grid.overrides() {
            let original = if id == WIDTH {
                10. + (part - 1000) as f64 / 10.
            } else {
                4. + id as f64
            };
            if value == original {
                next.values.remove(&(part, id));
            } else {
                next.values.insert((part, id), value);
            }
        }
        next
    }
    pub fn encode(&self) -> String {
        let mut text = format!("silvan-plates-1 {} {}\n", self.groups, self.revision);
        for ((part, id), n) in &self.values {
            text.push_str(&format!("{part} {id} {n}\n"));
        }
        text
    }
    pub fn hash(&self) -> u64 {
        self.encode().bytes().fold(0xcbf29ce484222325, |h, b| {
            (h ^ b as u64).wrapping_mul(0x100000001b3)
        })
    }
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines();
        let mut header = lines.next()?.split_whitespace();
        if header.next()? != "silvan-plates-1" {
            return None;
        }
        let mut s = Self::new(header.next()?.parse().ok()?);
        if !matches!(s.groups, 100 | 1000) {
            return None;
        }
        s.revision = header.next()?.parse().ok()?;
        for line in lines {
            let mut cells = line.split_whitespace();
            let k = cells.next()?.parse().ok()?;
            let id = cells.next()?.parse().ok()?;
            let n: f64 = cells.next()?.parse().ok()?;
            if !(1000..1000 + s.groups * 100).contains(&k)
                || !(1..=COUNT as u64).contains(&id)
                || matches!(id, 4 | 5)
                || !n.is_finite()
                || s.values.insert((k, id), n).is_some()
            {
                return None;
            }
        }
        (s.encode() == text).then_some(s)
    }
    pub fn load(path: &Path) -> silvan::Result<Self> {
        let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
        Self::parse(&text).ok_or_else(|| "Invalid assembly snapshot".into())
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        let mut temp = path.as_os_str().to_owned();
        temp.push(format!(".{}.tmp", std::process::id()));
        let mut out = fs::File::create_new(&temp)?;
        let result = out
            .write_all(self.encode().as_bytes())
            .and_then(|_| out.sync_all());
        drop(out);
        result
            .and_then(|_| fs::rename(&temp, path))
            .inspect_err(|_| {
                // Only remove the staging file created by this save.
                let _ = fs::remove_file(&temp);
            })
    }

    pub fn verify(&self, path: &Path) -> silvan::Result<()> {
        let reopened = Self::load(path)?;
        assert_eq!(self, &reopened);
        assert_eq!(self.hash(), reopened.hash());
        let sheet = reopened.sheet(&THREE);
        for (&(k, id), &value) in &self.values {
            assert_eq!(sheet.grid.value(k, id), Some(value));
        }
        assert_eq!(reopened.capture(&sheet.grid), *self);
        assert_eq!(sheet.grid.history_depth(), (0, 0));
        Ok(())
    }
}

// Render only the retained model. Compare samples inside, between, across
// and outside parts and reject any unexpected text, handle or overlay pixels.
pub fn export(model: &Snapshot, path: &Path) -> silvan::Result<()> {
    let layer = ui::drawing(&model.sheet(&THREE));
    let scene = layer.clipped_scene(Rect::new(2., 2., 48., 18.), ui::PAPER)?;
    let mut renderer = silvan::OffscreenRenderer::new(&scene)?;
    let pixels = renderer.render(100, 40, 2.)?;
    assert_eq!(pixels.len(), 100 * 40 * 4);
    let pixel = |x: usize, y: usize| &pixels[4 * (y * 100 + x)..4 * (y * 100 + x + 1)];
    assert_eq!(pixel(2, 2), ui::INK.0);
    assert_eq!(pixel(15, 2), ui::PAPER.0);
    assert_eq!(pixel(16, 16), ui::INK.0);
    let mut ppm = b"P6\n100 40\n255\n".to_vec();
    for y in 0..40 {
        for x in 0..100 {
            let p = pixel(x, y);
            if x >= 96 || y >= 36 {
                assert_eq!(p, ui::PAPER.0);
            }
            assert!(p == ui::INK.0 || p == ui::PAPER.0);
            ppm.extend_from_slice(&p[..3]);
        }
    }
    fs::write(path, ppm).map_err(|e| e.to_string())?;
    println!(
        "crop\t100x40\t2\t{:016x}\t{:?}",
        model.hash(),
        renderer.adapter_info().backend
    );
    Ok(())
}

pub fn fatal(path: &Path) -> silvan::Result<()> {
    if path.exists() {
        return Err("Choose a new recovery path.".into());
    }
    let base = Snapshot::new(100);
    let sheet = base.sheet(&THREE);
    sheet.grid.apply(WIDTH, 14.7)?;
    sheet.grid.undo();
    sheet.grid.redo();
    sheet.grid.apply(2, 9.)?;
    let s = base.capture(&sheet.grid);
    s.save(path).map_err(|e| e.to_string())?;
    println!("snapshot\t{:016x}\t{}", s.hash(), s.revision);
    std::io::stdout().flush().map_err(|e| e.to_string())?;
    // Terminate only the explicitly selected recovery writer. Bypass all
    // ordinary shutdown callbacks, without showing a platform crash dialog.
    std::process::exit(86)
}

pub fn recover(path: &Path) -> silvan::Result<()> {
    let mut expected = Snapshot::new(100);
    expected.revision = 4;
    for key in THREE {
        expected.values.insert((key, 1), 14.7);
        expected.values.insert((key, 2), 9.);
    }
    expected.verify(path)?;
    let sheet = Snapshot::load(path)?.sheet(&THREE);
    let mut v = desktop()?.mount(|| sheet.panel())?;
    let id = find(&v, "data-property-input", "1");
    v.focus_node(id)?;
    assert_eq!(v.focused(), Some(id));
    assert!(!sheet.grid.has_drafts());
    println!(
        "recovered\t{:016x}\t{}\twidth\t[0,0]",
        expected.hash(),
        expected.revision
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn file_round_trip_keeps_original_overrides_and_excludes_drafts() {
        let base = Snapshot::new(100);
        let sheet = base.sheet(&THREE);
        sheet.grid.apply(WIDTH, 14.7).unwrap();
        let first = base.capture(&sheet.grid);
        let reloaded = Snapshot::parse(&first.encode()).unwrap();
        assert_eq!(first, reloaded);
        let next = reloaded.sheet(&[1002]);
        next.grid.apply(2, 9.).unwrap();
        let value = reloaded.capture(&next.grid);
        assert_eq!(value.values.len(), 4);
        assert_eq!(value.values[&(1002, WIDTH)], 14.7);
        assert!(next.grid.undo());
        assert_eq!(reloaded.capture(&next.grid).values, first.values);
    }

    #[test]
    fn rejects_invalid_or_ambiguous_snapshots() {
        for row in [
            "1000 1 NaN",
            "1000 1 inf",
            "1000 1 1\n1000 1 2",
            "1000 4 2",
            "11000 1 2",
            "1000 201 1",
            "999 1 1",
            "1000 1 2 extra",
        ] {
            assert!(Snapshot::parse(&format!("silvan-plates-1 100 4\n{row}\n")).is_none());
        }
    }
}
