//! Only the native boundary knows about Winit axes and Windows pen masks.
use silvan_core::{
    PointerPhase,
    devices::{DeviceInput, ExtraButton},
};
use winit::event::{ElementState, MouseButton, MouseScrollDelta, TouchPhase, WindowEvent};

fn phase(t: TouchPhase) -> PointerPhase {
    match t {
        TouchPhase::Started => PointerPhase::Down,
        TouchPhase::Moved => PointerPhase::Move,
        TouchPhase::Ended => PointerPhase::Up,
        TouchPhase::Cancelled => PointerPhase::Cancel,
    }
}

#[derive(Default)]
pub(crate) struct NativeDevices {
    #[cfg(windows)]
    pen: pen::Frames,
}
impl NativeDevices {
    pub(crate) fn translate(
        &mut self,
        event: &WindowEvent,
        cursor: Option<[f64; 2]>,
        scale: f64,
    ) -> Option<DeviceInput> {
        if !scale.is_finite() || scale <= 0. {
            return None;
        }
        let logical = |p: [f64; 2]| p.map(|x| (x / scale) as f32);
        let pad = |t, pan, zoom| {
            Some(DeviceInput::Trackpad {
                position: logical(cursor?),
                phase: phase(t),
                pan,
                zoom,
            })
        };
        match event {
            WindowEvent::MouseInput { button, state, .. } => {
                let button = match button {
                    MouseButton::Back => ExtraButton::Back,
                    MouseButton::Forward => ExtraButton::Forward,
                    MouseButton::Other(id) => ExtraButton::Other(*id),
                    _ => return None,
                };
                Some(DeviceInput::Button {
                    position: logical(cursor?),
                    button,
                    pressed: *state == ElementState::Pressed,
                })
            }
            WindowEvent::Touch(t) => {
                let position = logical([t.location.x, t.location.y]);
                let phase = phase(t.phase);
                #[cfg(windows)]
                if let Some(p) = self.pen.sample(t.id, phase, position) {
                    return Some(p);
                }
                Some(DeviceInput::Touch {
                    id: t.id,
                    position,
                    phase,
                    pressure: t.force.map(|f| f.normalized() as f32),
                })
            }
            WindowEvent::PinchGesture { delta, phase, .. } => {
                pad(*phase, [0.; 2], 1. + *delta as f32)
            }
            WindowEvent::PanGesture { delta, phase, .. } => {
                pad(*phase, logical([delta.x as f64, delta.y as f64]), 1.)
            }
            // Precision scrolling on desktop often arrives as a pixel wheel. Keep
            // line notches on the ordinary wheel path and never send both events.
            WindowEvent::MouseWheel {
                delta: MouseScrollDelta::PixelDelta(p),
                phase,
                ..
            } => pad(*phase, logical([p.x, p.y]), 1.),
            _ => None,
        }
    }
}

#[cfg(windows)]
mod pen;

pub(crate) fn promoted(event: &WindowEvent) -> bool {
    #[cfg(windows)]
    if matches!(
        event,
        WindowEvent::MouseInput { .. } | WindowEvent::CursorMoved { .. }
    ) {
        // SAFETY: reads extra data for the current thread's message only.
        return is_pointer_mouse(unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::GetMessageExtraInfo()
        } as u32);
    }
    let _ = event;
    false
}
#[cfg(any(windows, test))]
fn is_pointer_mouse(tag: u32) -> bool {
    // MI_WP_SIGNATURE covers pen and touch promoted to mouse messages.
    tag & 0xffffff00 == 0xff515700
}

#[cfg(test)]
mod tests {
    use super::*;
    use winit::{dpi::PhysicalPosition, event::DeviceId};
    #[test]
    fn native_axes_and_promotion() {
        let device_id = DeviceId::dummy();
        let sample = |event| NativeDevices::default().translate(&event, Some([36., 45.]), 1.5);
        assert_eq!(
            sample(WindowEvent::PinchGesture {
                device_id,
                delta: 0.25,
                phase: TouchPhase::Started
            }),
            Some(DeviceInput::Trackpad {
                position: [24., 30.],
                phase: PointerPhase::Down,
                pan: [0.; 2],
                zoom: 1.25
            })
        );
        for e in [
            WindowEvent::PanGesture {
                device_id,
                delta: PhysicalPosition::new(-3., 6.),
                phase: TouchPhase::Moved,
            },
            WindowEvent::MouseWheel {
                device_id,
                delta: MouseScrollDelta::PixelDelta(PhysicalPosition::new(-3., 6.)),
                phase: TouchPhase::Moved,
            },
        ] {
            assert_eq!(
                sample(e),
                Some(DeviceInput::Trackpad {
                    position: [24., 30.],
                    phase: PointerPhase::Move,
                    pan: [-2., 4.],
                    zoom: 1.
                })
            );
        }
        assert_eq!(
            sample(WindowEvent::MouseWheel {
                device_id,
                delta: MouseScrollDelta::LineDelta(0., 1.),
                phase: TouchPhase::Moved
            }),
            None
        );
        for (button, expected) in [
            (MouseButton::Back, ExtraButton::Back),
            (MouseButton::Forward, ExtraButton::Forward),
            (MouseButton::Other(9), ExtraButton::Other(9)),
        ] {
            assert_eq!(
                sample(WindowEvent::MouseInput {
                    device_id,
                    state: ElementState::Pressed,
                    button
                }),
                Some(DeviceInput::Button {
                    position: [24., 30.],
                    button: expected,
                    pressed: true
                })
            );
        }
        assert!(is_pointer_mouse(0xff515780) && is_pointer_mouse(0xff515701));
        assert!(!is_pointer_mouse(0) && !is_pointer_mouse(0xff515601));
    }
}
