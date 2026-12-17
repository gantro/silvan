//! Extended input for surfaces with an `on:device` handler.
//! All positions and distances are in logical window pixels.
use crate::{Document, EventData, NodeId, PointerPhase};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraButton {
    Back,
    Forward,
    Other(u16),
}

/// Experimental pen input. Pressure is normalized to 0..=1. Each tilt component is in degrees
/// from the perpendicular. Missing axes are independent of measured zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PenSample {
    pub id: u64,
    pub phase: PointerPhase,
    pub position: [f32; 2],
    pub pressure: Option<f32>,
    pub tilt: [Option<f32>; 2],
}

/// Raw input supplied by a native host or a replay. A trackpad update
/// without a preceding Down is a discrete delta, with no persistent capture.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DeviceInput {
    Button {
        button: ExtraButton,
        pressed: bool,
        position: [f32; 2],
    },
    /// Experimental pen pressure and tilt. Available channels depend on the host.
    Pen(PenSample),
    /// Experimental direct touch input, including two-contact gestures.
    Touch {
        id: u64,
        phase: PointerPhase,
        position: [f32; 2],
        pressure: Option<f32>,
    },
    /// Experimental trackpad pan and pinch.
    Trackpad {
        phase: PointerPhase,
        position: [f32; 2],
        pan: [f32; 2],
        zoom: f32,
    },
}
impl DeviceInput {
    pub fn position(self) -> [f32; 2] {
        match self {
            Self::Button { position, .. }
            | Self::Touch { position, .. }
            | Self::Trackpad { position, .. } => position,
            Self::Pen(p) => p.position,
        }
    }
    pub(crate) fn valid(self) -> bool {
        let pressure = |p: Option<f32>| p.is_none_or(|n| (0.0..=1.0).contains(&n));
        self.position().iter().all(|n| n.is_finite())
            && match self {
                Self::Button { .. } => true,
                Self::Touch { pressure: p, .. } => pressure(p),
                Self::Pen(p) => {
                    pressure(p.pressure)
                        && p.tilt.iter().flatten().all(|v| (-90.0..=90.0).contains(v))
                }
                Self::Trackpad { pan, zoom, .. } => {
                    pan.iter().all(|v| v.is_finite()) && zoom.is_finite() && zoom > 0.
                }
            }
    }
}

/// Surface events delivered through normal capture, target and bubble listeners.
/// Zoom is a multiplicative scale and pan is a relative displacement. A
/// second contact cancels the single-contact tool before starting a transform.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DeviceEvent {
    Sample(DeviceInput),
    Transform {
        phase: PointerPhase,
        center: [f32; 2],
        pan: [f32; 2],
        zoom: f32,
    },
    /// Translation XYZ followed by rotation XYZ. Zero ends the current motion.
    Motion([f32; 6]),
    /// Roll back the active tool without committing a final sample.
    Cancel,
}

/// One logical controller per window. The application owns discovery, device
/// identity, calibration and the SDK thread. Forward packets in source order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SixAxis {
    Connected,
    /// Six finite, normalized axes in -1..=1.
    Motion([f32; 6]),
    Disconnected,
}

/// Observed channels in this view. A false observation is not a hardware probe.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Capabilities {
    pub extra_buttons: bool,
    pub pen: bool,
    pub pressure: bool,
    pub tilt: [bool; 2],
    pub trackpad_pan: bool,
    pub trackpad_zoom: bool,
    pub two_contacts: bool,
    pub controller_connected: bool,
}

pub(crate) struct State {
    pub observed: Capabilities,
    pub dead_zones: [f32; 6],
    pub blurred: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            observed: Default::default(),
            dead_zones: [0.05; 6],
            blurred: false,
        }
    }
}

pub(crate) struct Session {
    pub target: NodeId,
    pub source: Source,
}
impl Session {
    pub fn controller(&self) -> bool {
        matches!(self.source, Source::Controller)
    }
}
pub(crate) enum Source {
    Pen(u64),
    Button(ExtraButton),
    Touch(u64, [f32; 2]),
    Pair([(u64, [f32; 2]); 2]),
    Trackpad,
    Controller,
}

impl Document {
    pub(crate) fn cancel_device(&mut self) -> bool {
        if let Some(session) = self.device.take() {
            self.dispatch(
                session.target,
                "device",
                EventData::Device(DeviceEvent::Cancel),
            );
            true
        } else {
            false
        }
    }
}
