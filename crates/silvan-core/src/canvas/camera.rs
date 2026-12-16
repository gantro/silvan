use super::{Affine, Rect};
use kurbo::Point;
use silvan_vector::path::checked_inverse;

/// Optional model-to-drawing transform. Distances for pan and zoom anchors
/// are in intrinsic drawing units. Invalid operations leave the camera intact.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera(Affine);

impl Default for Camera {
    fn default() -> Self {
        Self(Affine::IDENTITY)
    }
}

pub(crate) fn project(transform: Affine, point: [f32; 2]) -> Option<[f32; 2]> {
    let result = project_f64(transform, point.map(f64::from))?.map(|v| v as f32);
    result.iter().all(|v| v.is_finite()).then_some(result)
}

pub(crate) fn project_f64(transform: Affine, [x, y]: [f64; 2]) -> Option<[f64; 2]> {
    let p = transform * Point::new(x, y);
    p.is_finite().then_some([p.x, p.y])
}

impl Camera {
    pub fn from_transform(transform: Affine) -> Option<Self> {
        checked_inverse(transform)?;
        Some(Self(transform))
    }
    pub fn transform(self) -> Affine {
        self.0
    }
    pub fn model_to_drawing(self, point: [f32; 2]) -> Option<[f32; 2]> {
        project(self.0, point)
    }
    pub fn drawing_to_model(self, point: [f32; 2]) -> Option<[f32; 2]> {
        project(checked_inverse(self.0)?, point)
    }
    pub fn model_to_drawing_f64(self, point: [f64; 2]) -> Option<[f64; 2]> {
        project_f64(self.0, point)
    }
    pub fn drawing_to_model_f64(self, point: [f64; 2]) -> Option<[f64; 2]> {
        project_f64(checked_inverse(self.0)?, point)
    }
    /// Transform a layer whose coordinates are relative to a nearby model origin.
    /// Subtract that origin in f64 before recording any f32 geometry.
    pub fn rebased_transform(self, [x, y]: [f64; 2]) -> Option<Affine> {
        Self::from_transform(self.0 * Affine::translate((x, y))).map(Self::transform)
    }
    /// Install an invertible transform atomically.
    pub fn set_transform(&mut self, transform: Affine) -> bool {
        let Some(next) = Self::from_transform(transform) else {
            return false;
        };
        *self = next;
        true
    }
    pub fn pan(&mut self, delta: [f32; 2]) -> bool {
        self.pan_f64(delta.map(f64::from))
    }
    pub fn pan_f64(&mut self, [x, y]: [f64; 2]) -> bool {
        self.set_transform(Affine::translate((x, y)) * self.0)
    }
    pub fn zoom_at(&mut self, anchor: [f32; 2], factor: f64) -> bool {
        self.zoom_at_f64(anchor.map(f64::from), factor)
    }
    pub fn zoom_at_f64(&mut self, [x, y]: [f64; 2], factor: f64) -> bool {
        if factor <= 0. || !factor.is_finite() {
            return false;
        }
        let anchor = Affine::translate((x, y));
        self.set_transform(anchor * Affine::scale(factor) * anchor.inverse() * self.0)
    }
    /// Replace rotation and pan with a centered, uniform fit.
    pub fn fit(&mut self, bounds: Rect, [w, h]: [f32; 2]) -> bool {
        if [bounds.width, bounds.height, w, h]
            .iter()
            .any(|v| !v.is_finite() || *v <= 0.)
        {
            return false;
        }
        let scale =
            (f64::from(w) / f64::from(bounds.width)).min(f64::from(h) / f64::from(bounds.height));
        let center = (
            f64::from(bounds.x) + f64::from(bounds.width) * 0.5,
            f64::from(bounds.y) + f64::from(bounds.height) * 0.5,
        );
        self.set_transform(
            Affine::translate((f64::from(w) * 0.5, f64::from(h) * 0.5))
                * Affine::scale(scale)
                * Affine::translate((-center.0, -center.1)),
        )
    }
    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

/// Opt-in two-contact camera math for synthetic traces. Supply positions
/// already mapped into drawing coordinates. No native gestures are installed.
#[derive(Default)]
pub struct TwoContact {
    contacts: [Option<(u64, [f32; 2])>; 2],
}

impl TwoContact {
    /// True when both tracked IDs own the sample. A lone contact is available
    /// for ordinary editing. Cancel clears the pair, and a third ID is ignored.
    pub fn update(
        &mut self,
        id: u64,
        phase: crate::PointerPhase,
        position: [f32; 2],
        camera: &mut Camera,
    ) -> bool {
        use crate::PointerPhase::*;
        let slot = self
            .contacts
            .iter()
            .position(|v| v.is_some_and(|(key, _)| key == id));
        let before = self.pair();
        if phase == Cancel && slot.is_some() {
            self.contacts = [None; 2];
            return before.is_some();
        }
        if phase == Up
            && let Some(i) = slot
        {
            self.contacts[i] = None;
            return before.is_some();
        }
        if !position.iter().all(|n| n.is_finite()) {
            return false;
        }
        match (phase, slot) {
            (Down, None) => {
                let Some(i) = self.contacts.iter().position(Option::is_none) else {
                    return false;
                };
                self.contacts[i] = Some((id, position));
            }
            (Move, Some(i)) => self.contacts[i] = Some((id, position)),
            _ => return false,
        }
        let Some((center, distance)) = self.pair() else {
            return false;
        };
        if let Some((old, span)) = before {
            let mut next = *camera;
            if span > 0. && distance > 0. && !next.zoom_at(old, distance / span) {
                return true;
            }
            if next.pan([center[0] - old[0], center[1] - old[1]]) {
                *camera = next;
            }
        }
        true
    }

    fn pair(&self) -> Option<([f32; 2], f64)> {
        let [Some((_, a)), Some((_, b))] = self.contacts else {
            return None;
        };
        Some((
            [a[0].midpoint(b[0]), a[1].midpoint(b[1])],
            (f64::from(a[0]) - f64::from(b[0])).hypot(f64::from(a[1]) - f64::from(b[1])),
        ))
    }
}
