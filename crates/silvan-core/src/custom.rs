//! Measured, document-owned Rust leaves. All sizes and pointer coordinates are logical pixels.
use crate::{Pointer, PointerPhase};
use silvan_schema::PaintCommand;

/// Space offered by the parent on one axis during intrinsic measurement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MeasureSpace {
    MinContent,
    MaxContent,
    Definite(f32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureConstraints {
    /// Content-box dimensions already assigned by the parent.
    pub known: [Option<f32>; 2],
    /// Intrinsic sizing request or remaining content space per axis.
    pub available: [MeasureSpace; 2],
}

/// A leaf paints in its own content box, with (0, 0) at the top left.
/// Change the revision when state affecting measurement or baselines changes.
pub trait CustomElement: 'static {
    fn revision(&self) -> u64 {
        0
    }
    fn measure(&self, constraints: MeasureConstraints) -> [f32; 2];
    /// Distance from the content top to the first and last baseline of this leaf.
    fn baseline(&self, _size: [f32; 2]) -> Option<f32> {
        None
    }
    fn paint(&self, size: [f32; 2], commands: &mut Vec<PaintCommand>);
    fn pointer(&self, _pointer: Pointer, _phase: PointerPhase, _position: [f32; 2]) {}
    /// Allow the desktop host to keep just the latest mouse position between
    /// redraws during primary capture. Opt in for absolute-position drags.
    /// Leave this off for freehand drawing or other path-dependent gestures.
    fn coalesce_mouse_moves(&self) -> bool {
        false
    }
    /// Interactive leaves expose the same activation to keyboard, pointer and accessibility.
    fn interactive(&self) -> bool {
        false
    }
    fn activate(&self) {}
}
