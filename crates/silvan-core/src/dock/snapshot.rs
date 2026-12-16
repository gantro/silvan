use super::*;
use std::fmt::Write;
use std::str::{FromStr, SplitWhitespace};
const VERSION: u32 = 1;
struct Tokens<'a>(SplitWhitespace<'a>);
impl Tokens<'_> {
    fn read<T: FromStr>(&mut self) -> Result<T, DockError> {
        self.0
            .next()
            .and_then(|s| s.parse().ok())
            .ok_or(DockError::InvalidSnapshot)
    }
    fn count(&mut self) -> Result<usize, DockError> {
        let n = self.read()?;
        if n > MAX {
            return Err(DockError::InvalidSnapshot);
        }
        Ok(n)
    }
    fn slot(&mut self) -> Result<DockSlot, DockError> {
        Ok(DockSlot {
            panel: PanelId(self.read()?),
            group: self.count()?,
            index: self.count()?,
        })
    }
}
impl DockLayout {
    /// Stable text for application storage. Only layout data crosses this boundary.
    pub fn snapshot(&self) -> String {
        let mut out = format!("SILVAN {VERSION} {}\n", self.nodes.len());
        for node in &self.nodes {
            match node {
                DockNode::Split {
                    axis,
                    ratio,
                    first,
                    second,
                } => {
                    let direction = if *axis == Axis::Horizontal { 'H' } else { 'V' };
                    writeln!(out, "{direction} {ratio} {first} {second}").unwrap();
                }
                DockNode::Tabs { panels, active } => {
                    write!(out, "T {active} {}", panels.len()).unwrap();
                    for id in panels {
                        write!(out, " {}", id.0).unwrap();
                    }
                    out.push('\n');
                }
            }
        }
        writeln!(out, "{}", self.floating.len()).unwrap();
        for f in &self.floating {
            let DockSlot {
                panel,
                group,
                index,
            } = f.home;
            let Rect {
                x,
                y,
                width,
                height,
            } = f.bounds;
            writeln!(
                out,
                "{} {group} {index} {} {} {x} {y} {width} {height}",
                panel.0, f.window.0, f.monitor
            )
            .unwrap();
        }
        writeln!(out, "{}", self.closed.len()).unwrap();
        for s in &self.closed {
            writeln!(out, "{} {} {}", s.panel.0, s.group, s.index).unwrap();
        }
        out
    }

    pub(super) fn parse(source: &str) -> Result<Self, DockError> {
        if source.len() > 1024 * 1024 {
            return Err(DockError::InvalidSnapshot);
        }
        let mut t = Tokens(source.split_whitespace());
        if t.0.next() != Some("SILVAN") {
            return Err(DockError::InvalidSnapshot);
        }
        if t.read::<u32>()? != VERSION {
            return Err(DockError::Version);
        }
        let mut layout = Self::new(vec![]);
        let mut remaining = MAX;
        for _ in 0..t.count()? {
            let node = match t.0.next() {
                Some("T") => {
                    let active = t.count()?;
                    let count = t.count()?;
                    remaining = remaining
                        .checked_sub(count)
                        .ok_or(DockError::InvalidSnapshot)?;
                    let mut panels = Vec::new();
                    for _ in 0..count {
                        panels.push(PanelId(t.read()?))
                    }
                    DockNode::Tabs { panels, active }
                }
                Some(direction @ ("H" | "V")) => DockNode::Split {
                    axis: if direction == "H" {
                        Axis::Horizontal
                    } else {
                        Axis::Vertical
                    },
                    ratio: t.read()?,
                    first: t.count()?,
                    second: t.count()?,
                },
                _ => return Err(DockError::InvalidSnapshot),
            };
            layout.nodes.push(node);
        }
        for _ in 0..t.count()? {
            layout.floating.push(FloatingPanel {
                home: t.slot()?,
                window: DockWindowId(t.read()?),
                monitor: t.read()?,
                bounds: Rect::new(t.read()?, t.read()?, t.read()?, t.read()?),
            });
        }
        for _ in 0..t.count()? {
            layout.closed.push(t.slot()?);
        }
        if t.0.next().is_some() {
            return Err(DockError::InvalidSnapshot);
        }
        Ok(layout)
    }

    pub(super) fn normalize(
        &mut self,
        catalog: &Catalog,
        areas: &[WorkArea],
    ) -> Result<bool, DockError> {
        self.validate(catalog)?;
        let mut monitors = HashSet::new();
        if areas.iter().any(|m| {
            !valid_rect(m.bounds)
                || !m.scale.is_finite()
                || m.scale <= 0.
                || !monitors.insert(m.monitor)
        }) {
            return Err(DockError::InvalidDisplay);
        }
        let mut adjusted = false;
        for f in &mut self.floating {
            let monitor = areas
                .iter()
                .find(|m| m.monitor == f.monitor)
                .or(areas.first())
                .ok_or(DockError::InvalidDisplay)?;
            let r = monitor.bounds;
            let [w, h] = catalog[&f.home.panel].minimum;
            let mut b = f.bounds;
            b.width = b.width.max(w).min(r.width);
            b.height = b.height.max(h).min(r.height);
            b.x = b.x.clamp(r.x, (r.x + r.width - b.width).max(r.x));
            b.y = b.y.clamp(r.y, (r.y + r.height - b.height).max(r.y));
            adjusted |= b != f.bounds || f.monitor != monitor.monitor;
            f.bounds = b;
            f.monitor = monitor.monitor;
        }
        Ok(adjusted)
    }
}
