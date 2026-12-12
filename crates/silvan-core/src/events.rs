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

pub struct DomEvent {
    pub kind: &'static str,
    pub target: NodeId,
    pub current_target: NodeId,
    pub phase: Phase,
    pub data: EventData,
    pub(crate) canvas_position: Option<[f32; 2]>,
    pub(crate) prevented: bool,
    pub(crate) stopped: bool,
}
impl DomEvent {
    /// Pointer position in the target canvas's intrinsic drawing coordinates.
    /// Captured events can lie outside the drawing. Other events return None.
    pub fn canvas_position(&self) -> Option<[f32; 2]> {
        self.canvas_position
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
pub(crate) struct Listener {
    pub kind: &'static str,
    pub capture: bool,
    pub handler: Box<dyn FnMut(&mut DomEvent)>,
}
