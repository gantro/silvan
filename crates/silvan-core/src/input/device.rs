use super::*;
use crate::devices::{Capabilities, DeviceEvent, DeviceInput, Session, SixAxis, Source};
use PointerPhase::{Cancel, Down, Move, Up};

impl InputView<'_> {
    /// Only cursor-based tools lose their position on a mouse leave. A pen,
    /// touchscreen or controller has its own independent stream.
    pub fn device_uses_cursor(&self) -> bool {
        self.document
            .device
            .as_ref()
            .is_some_and(|session| matches!(session.source, Source::Button(_) | Source::Trackpad))
    }
    pub fn cancel_device_input(&mut self) -> Result<bool, String> {
        if self.document.cancel_device() {
            self.refresh_input(false)?;
            return Ok(true);
        }
        Ok(false)
    }
    pub fn device_capabilities(&self) -> Capabilities {
        self.devices.observed
    }

    /// Cancel pointer and tool capture before switching tools, changing
    /// monitor coordinates or retiring an input device. Idempotent.
    pub fn cancel_input(&mut self) -> Result<bool, String> {
        if self.captured().is_none() && !self.buttons.contains(&true) {
            return Ok(false);
        }
        self.cancel_capture();
        self.refresh_input(false)?;
        Ok(true)
    }

    /// Per-axis thresholds in [0, 1). Remaining travel is rescaled to full range.
    pub fn set_dead_zones(&mut self, zones: [f32; 6]) -> Result<(), String> {
        if !zones.iter().all(|v| (0.0..1.0).contains(v)) {
            return Err("Dead zones must be finite and in [0, 1).".into());
        }
        self.devices.dead_zones = zones;
        Ok(())
    }

    /// Only an eligible, focused device surface in the active window may orbit.
    /// A late motion packet cannot reconnect a detached device.
    pub fn handle_six_axis(&mut self, packet: SixAxis) -> Result<bool, String> {
        let active = self
            .document
            .device
            .as_ref()
            .is_some_and(Session::controller);
        let SixAxis::Motion(mut axes) = packet else {
            self.devices.observed.controller_connected = packet == SixAxis::Connected;
            if active {
                self.document.cancel_device();
            }
            self.refresh()?;
            return Ok(true);
        };
        if !self.devices.observed.controller_connected
            || self.devices.blurred
            || (!active && self.captured().is_some())
        {
            return Ok(false);
        }
        let Some(target) = self.focused().filter(|&id| {
            self.eligible(id) && self.document.listener_on_path(id, "device") == Some(id)
        }) else {
            return Ok(false);
        };
        if !axes.iter().all(|v| (-1.0..=1.0).contains(v)) {
            if active {
                return self.cancel_input();
            }
            return Ok(false);
        }
        for (v, z) in axes.iter_mut().zip(self.devices.dead_zones) {
            *v = v.signum() * (v.abs() - z).max(0.) / (1. - z);
        }
        if axes == [0.; 6] {
            if !active {
                return Ok(false);
            }
            self.document.device = None;
        } else {
            self.document.device = Some(Session {
                target,
                source: Source::Controller,
            });
        }
        self.document.dispatch(
            target,
            "device",
            EventData::Device(DeviceEvent::Motion(axes)),
        );
        self.refresh()?;
        Ok(true)
    }

    /// Offer a sample before ordinary pointer or wheel translation. None
    /// means use the legacy fallback. Some means consumed, with a redraw flag.
    pub fn handle_device(
        &mut self,
        input: DeviceInput,
        modifiers: Modifiers,
    ) -> Result<Option<bool>, String> {
        use DeviceInput::*;
        let position = input.position();
        self.modifiers = modifiers;
        if self.document.device.is_none() && self.captured().is_some() {
            return Ok(None);
        }
        if !input.valid() {
            return self.cancel_input().map(Some);
        }
        let mut output = DeviceEvent::Sample(input);
        let target;
        let mut end = false;
        let mut abort = false;
        if let Some(session) = &mut self.document.device {
            target = session.target;
            match (&mut session.source, input) {
                (
                    Source::Button(held),
                    Button {
                        button,
                        pressed: false,
                        ..
                    },
                ) if *held == button => end = true,
                (Source::Pen(id), Pen(p)) if *id == p.id && p.phase != Down => {
                    end = p.phase == Up;
                    abort = p.phase == Cancel;
                }
                (Source::Trackpad, Trackpad { phase, .. }) if phase != Down => {
                    end = phase == Up;
                    abort = phase == Cancel;
                }
                (Source::Touch(first, old), Touch { id, phase, .. })
                    if id == *first && phase != Down =>
                {
                    *old = position;
                    end = phase == Up;
                    abort = phase == Cancel;
                }
                (
                    Source::Touch(first, old),
                    Touch {
                        id, phase: Down, ..
                    },
                ) if id != *first => {
                    let pair = [(*first, *old), (id, position)];
                    let (center, _) = geometry(pair);
                    session.source = Source::Pair(pair);
                    self.devices.observed.two_contacts = true;
                    self.document.dispatch(
                        target,
                        "device",
                        EventData::Device(DeviceEvent::Cancel),
                    );
                    output = DeviceEvent::Transform {
                        phase: Down,
                        center,
                        pan: [0.; 2],
                        zoom: 1.,
                    };
                }
                (Source::Pair(pair), Touch { id, phase, .. }) if phase != Down => {
                    let Some(i) = pair.iter().position(|p| p.0 == id) else {
                        return Ok(Some(false));
                    };
                    let (before, old) = geometry(*pair);
                    pair[i].1 = position;
                    let (center, new) = geometry(*pair);
                    let pan = [center[0] - before[0], center[1] - before[1]];
                    let zoom = if old > 0. && new > 0. { new / old } else { 1. };
                    end = phase == Up;
                    abort =
                        phase == Cancel || !zoom.is_finite() || !pan.iter().all(|v| v.is_finite());
                    output = DeviceEvent::Transform {
                        phase,
                        center,
                        pan,
                        zoom,
                    };
                }
                _ => return Ok(Some(false)),
            }
            if abort || end {
                self.document.device = None;
            }
        } else {
            let source = match input {
                Button {
                    button,
                    pressed: true,
                    ..
                } => Some(Source::Button(button)),
                Pen(p) if p.phase == Down => Some(Source::Pen(p.id)),
                Touch {
                    id, phase: Down, ..
                } => Some(Source::Touch(id, position)),
                Trackpad { phase: Down, .. } => Some(Source::Trackpad),
                Trackpad { phase: Move, .. } => None,
                _ => return Ok(None),
            };
            let Some(id) = self
                .hit(position)
                .and_then(|hit| self.document.listener_on_path(hit, "device"))
                .filter(|&id| self.eligible(id))
            else {
                return Ok(None);
            };
            target = id;
            if self.devices.blurred {
                return Ok(Some(false));
            }
            if source.is_some() && self.focusable(id) {
                self.layout.keyboard_focus = false;
                self.focus(Some(id));
            }
            self.document.device = source.map(|source| Session { target, source });
        }
        let seen = &mut self.devices.observed;
        match input {
            Button { .. } => seen.extra_buttons = true,
            Pen(p) => {
                seen.pen = true;
                seen.pressure |= p.pressure.is_some();
                for (known, value) in seen.tilt.iter_mut().zip(p.tilt) {
                    *known |= value.is_some();
                }
            }
            Trackpad { pan, zoom, .. } => {
                seen.trackpad_pan |= pan != [0.; 2];
                seen.trackpad_zoom |= zoom != 1.;
            }
            Touch { .. } => {}
        }
        if abort {
            output = DeviceEvent::Cancel;
        }
        let context = self.event_context(target, position);
        #[cfg(feature = "canvas")]
        let context = {
            let mut context = context;
            if let DeviceEvent::Sample(Trackpad { pan, .. }) | DeviceEvent::Transform { pan, .. } =
                output
                && let Some(transform) = self.layout.canvas_to_window(target)
                && let Some(inverse) = silvan_vector::path::checked_inverse(transform)
            {
                // A displacement only uses the linear part of the inverse.
                let [a, b, c, d, _, _] = inverse.as_coeffs();
                context.canvas_pan =
                    crate::canvas::project(kurbo::Affine::new([a, b, c, d, 0., 0.]), pan);
            }
            context
        };
        self.document
            .dispatch_at(target, "device", EventData::Device(output), context);
        self.refresh_input(false)?;
        Ok(Some(true))
    }
}

fn geometry([(_, a), (_, b)]: [(u64, [f32; 2]); 2]) -> ([f32; 2], f32) {
    (
        [a[0] * 0.5 + b[0] * 0.5, a[1] * 0.5 + b[1] * 0.5],
        (b[0] - a[0]).hypot(b[1] - a[1]),
    )
}
