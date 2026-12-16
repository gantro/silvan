//! Winit delivers WM_POINTER positions oldest first. Pair those positions
//! with historical pen masks instead of copying the most recent pressure to
//! every sample. Never synthesize a second position from the native history.
use super::*;
use silvan_core::devices::PenSample;
use windows_sys::Win32::UI::{Input::Pointer::*, WindowsAndMessaging::*};

#[derive(Default, Clone, Copy)]
struct Reading {
    pressure: Option<f32>,
    tilt: [Option<f32>; 2],
    canceled: bool,
}

impl From<&POINTER_PEN_INFO> for Reading {
    fn from(p: &POINTER_PEN_INFO) -> Self {
        Self {
            pressure: (p.penMask & PEN_MASK_PRESSURE != 0).then_some(p.pressure as f32 / 1024.),
            tilt: [
                (p.penMask & PEN_MASK_TILT_X != 0).then_some(p.tiltX as f32),
                (p.penMask & PEN_MASK_TILT_Y != 0).then_some(p.tiltY as f32),
            ],
            canceled: p.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED != 0,
        }
    }
}

#[derive(Default)]
pub(super) struct Frames {
    active: Option<u64>,
    batch: Option<(u32, u32)>,
    pending: Vec<Reading>,
}

impl Frames {
    pub fn sample(
        &mut self,
        id: u64,
        phase: PointerPhase,
        position: [f32; 2],
    ) -> Option<DeviceInput> {
        let pointer = u32::try_from(id).ok()?;
        let mut latest = POINTER_PEN_INFO::default();
        // SAFETY: Winit supplies the native pointer ID. The out buffer is
        // initialized and writable and no OS handle is retained.
        let available = unsafe { GetPointerPenInfo(pointer, &mut latest) } != 0;
        if phase == PointerPhase::Down && available {
            self.active = Some(id);
            self.batch = None;
            self.pending.clear();
        }
        if self.active != Some(id) {
            return None;
        }
        let key = (pointer, latest.pointerInfo.frameId);
        if available && self.batch != Some(key) {
            self.batch = Some(key);
            self.pending.clear();
            let mut count = latest.pointerInfo.historyCount;
            if count <= 1 {
                self.pending.push(Reading::from(&latest));
            } else if count <= 4096 {
                let mut frames = vec![POINTER_PEN_INFO::default(); count as usize];
                // SAFETY: count is the exact number of allocated entries.
                // Use only a complete batch for this pointer and frame.
                if unsafe { GetPointerPenInfoHistory(pointer, &mut count, frames.as_mut_ptr()) }
                    != 0
                    && frames.len() == count as usize
                    && frames[0].pointerInfo.frameId == key.1
                {
                    self.pending.extend(frames.iter().map(Reading::from));
                }
            }
        }
        // A lookup can fail on release. Still retire the same pen, without
        // inventing readings or routing its final sample to a touch handler.
        let axis = self.pending.pop().unwrap_or_default();
        let phase = if axis.canceled
            || (available
                && latest.pointerInfo.pointerFlags & POINTER_FLAG_CANCELED != 0
                && self.pending.is_empty())
        {
            PointerPhase::Cancel
        } else {
            phase
        };
        if matches!(phase, PointerPhase::Cancel | PointerPhase::Up) {
            *self = Self::default();
        }
        Some(DeviceInput::Pen(PenSample {
            id,
            position,
            phase,
            pressure: axis.pressure,
            tilt: axis.tilt,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_masks_zeros_and_order() {
        let zero = POINTER_PEN_INFO {
            penMask: PEN_MASK_PRESSURE | PEN_MASK_TILT_Y,
            ..Default::default()
        };
        let latest = POINTER_PEN_INFO {
            pressure: 512,
            tiltX: -45,
            penMask: PEN_MASK_PRESSURE | PEN_MASK_TILT_X,
            ..Default::default()
        };
        let mut reports = vec![Reading::from(&latest), Reading::from(&zero)];
        let first = reports.pop().unwrap();
        assert_eq!((first.pressure, first.tilt), (Some(0.), [None, Some(0.)]));
        let second = reports.pop().unwrap();
        assert_eq!(
            (second.pressure, second.tilt),
            (Some(0.5), [Some(-45.), None])
        );
        assert!(
            Reading::from(&POINTER_PEN_INFO::default())
                .pressure
                .is_none()
        );
    }
}
