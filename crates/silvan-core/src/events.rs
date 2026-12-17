use crate::NodeId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Capture,
    Target,
    Bubble,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pointer {
    Mouse,
    Touch(u64),
}
/// Buttons recognized by the retained desktop and synthetic input paths.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum MouseButton {
    Primary,
    Middle,
    Secondary,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    Cancel,
}
#[derive(Debug, Clone, Default, Copy, PartialEq, Eq)]
pub struct Modifiers {
    pub shift: bool,
    pub shortcut: bool,
    pub alt: bool,
}

/// One logical-window input sample, shared by synthetic and desktop hosts.
/// Touch contacts use the primary button transition with their own pointer ID.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerInput {
    pub pointer: Pointer,
    pub position: [f32; 2],
    pub modifiers: Modifiers,
    pub action: PointerAction,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PointerAction {
    Down(MouseButton),
    Move,
    Up(MouseButton),
    /// Logical scroll distance, positive right and down.
    Wheel([f32; 2]),
    /// The contact or platform capture was lost. Do not commit a drag.
    Cancel,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerSampling {
    /// Preserve every delivered sample, for example when drawing freehand.
    #[default]
    EveryMove,
    /// The desktop host may retain just the latest position until a frame
    /// or an ordered event. Use only for absolute-position mouse drags.
    LatestPerFrame,
}

#[derive(Clone, Copy)]
pub(crate) enum CaptureRequest {
    Claim(PointerSampling),
    Release,
}

#[derive(Clone, Copy)]
pub(crate) struct Gesture {
    pub target: NodeId,
    pub pointer: Pointer,
    pub position: [f32; 2],
    pub auxiliary: bool,
    pub sampling: PointerSampling,
    pub context: EventContext,
}

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum EventData {
    None,
    Device(crate::devices::DeviceEvent),
    Pointer {
        pointer: Pointer,
        position: [f32; 2],
    },
    Key {
        key: String,
        modifiers: Modifiers,
        repeat: bool,
    },
    Value(String),
}

// Additional input context accompanies each dispatch.
#[derive(Default, Clone, Copy)]
pub(crate) struct EventContext {
    pub request: Option<CaptureRequest>,
    pub canvas_hit: Option<u64>,
    pub canvas_position: Option<[f32; 2]>,
    #[cfg(feature = "canvas")]
    pub canvas_pan: Option<[f32; 2]>,
    pub wheel: Option<([f32; 2], [f32; 2])>,
    pub modifiers: Modifiers,
    pub button: Option<MouseButton>,
    pub buttons: [bool; 3],
}

pub struct DomEvent {
    pub kind: &'static str,
    pub target: NodeId,
    pub current_target: NodeId,
    pub phase: Phase,
    pub data: EventData,
    pub(crate) context: EventContext,
    pub(crate) physical: Option<String>,
    pub(crate) key_modifiers: Option<crate::KeyModifiers>,
    pub(crate) prevented: bool,
    pub(crate) stopped: bool,
}
impl DomEvent {
    /// Native physical key identity when supplied by the keyboard host.
    pub fn physical_key(&self) -> Option<&str> {
        self.physical.as_deref()
    }
    /// Distinguishes Control, Meta and AltGraph even when the legacy shortcut flag is clear.
    pub fn key_modifiers(&self) -> Option<crate::KeyModifiers> {
        self.key_modifiers
    }
    /// The button that changed on mouse down or up. Moves, cancellation,
    /// wheel and touch events return `None`.
    pub fn button(&self) -> Option<MouseButton> {
        self.context.button
    }
    /// Whether this mouse button is held after the current change.
    pub fn button_held(&self, button: MouseButton) -> bool {
        self.context.buttons[button as usize]
    }
    /// Pointer or wheel position in logical window pixels.
    pub fn position(&self) -> Option<[f32; 2]> {
        match self.data {
            EventData::Pointer { position, .. } => Some(position),
            _ => self.context.wheel.map(|(position, _)| position),
        }
    }
    /// Requested scroll in logical window pixels, positive right and down.
    /// Available during wheel dispatch, before any ancestor consumes movement.
    pub fn wheel_delta(&self) -> Option<[f32; 2]> {
        self.context.wheel.map(|(_, delta)| delta)
    }
    /// Key, pointer or wheel modifiers. Empty when the host supplies none.
    pub fn modifiers(&self) -> Modifiers {
        match self.data {
            EventData::Key { modifiers, .. } => modifiers,
            _ => self.context.modifiers,
        }
    }
    /// Pointer, wheel or device sample position in the target canvas's intrinsic drawing coordinates.
    /// Captured events can lie outside the drawing. Other events return None.
    pub fn canvas_position(&self) -> Option<[f32; 2]> {
        self.context.canvas_position
    }
    /// Trackpad or two-contact pan in the target canvas's intrinsic units.
    /// The raw device event retains its logical window pixel delta.
    #[cfg(feature = "canvas")]
    pub fn canvas_pan(&self) -> Option<[f32; 2]> {
        self.context.canvas_pan
    }
    /// Frontmost keyed region of the interactive target canvas.
    pub fn canvas_hit(&self) -> Option<u64> {
        self.context.canvas_hit
    }
    /// Claim the current down for an application gesture on the event target.
    /// Subsequent moves and release stay routed there without native scrolling
    /// or an implicit click. Claiming does not stop propagation.
    pub fn claim_pointer(&mut self, sampling: PointerSampling) {
        if matches!(self.kind, "pointerdown" | "auxdown") {
            self.context.request = Some(CaptureRequest::Claim(sampling));
        }
    }
    /// Give up a drag during motion without generating a click or cancel event.
    pub fn release_pointer(&mut self) {
        if matches!(self.kind, "pointermove" | "auxmove") {
            self.context.request = Some(CaptureRequest::Release);
        }
    }
    pub fn prevent_default(&mut self) {
        self.prevented = true;
    }
    pub fn stop_propagation(&mut self) {
        self.stopped = true;
    }
    pub fn value(&self) -> Option<&str> {
        if let EventData::Value(value) = &self.data {
            Some(value)
        } else {
            None
        }
    }
}
/// A registration is scoped to one document and one generation of the target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ListenerId(pub(crate) NodeId, pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListenerPhase {
    Capture,
    Bubble,
}

/// Stopping propagation alone does not cancel the default action.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DispatchOutcome {
    pub default_prevented: bool,
    pub propagation_stopped: bool,
}

pub(crate) struct Listener {
    pub id: ListenerId,
    pub kind: &'static str,
    pub capture: bool,
    pub handler: Box<dyn FnMut(&mut DomEvent)>,
}
