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

#[derive(Debug, Clone)]
#[non_exhaustive]
pub enum EventData {
    None,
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
#[derive(Default)]
pub(crate) struct EventContext {
    pub canvas_position: Option<[f32; 2]>,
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
    pub(crate) prevented: bool,
    pub(crate) stopped: bool,
}
impl DomEvent {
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
    /// Pointer or wheel position in the target canvas's intrinsic drawing coordinates.
    /// Captured events can lie outside the drawing. Other events return None.
    pub fn canvas_position(&self) -> Option<[f32; 2]> {
        self.context.canvas_position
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
