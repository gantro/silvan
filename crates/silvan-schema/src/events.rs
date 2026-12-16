//! Names shared by both template parsers and the retained event dispatcher.

/// A built-in event or an explicitly namespaced application event.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct EventName(&'static str);

macro_rules! events {
    ($($name:ident => $text:literal),+ $(,)?) => {
        impl EventName {
            $(pub const $name: Self = Self($text);)+
            pub const BUILT_INS: &'static [Self] = &[$(Self::$name),+];
            pub fn is_supported(name: &str) -> bool {
                matches!(name, $($text)|+) || custom_name(name)
            }
        }
    };
}

events! {
    CLICK => "click", INPUT => "input", BEFORE_INPUT => "beforeinput", CHANGE => "change",
    FOCUS => "focus", BLUR => "blur", KEY_DOWN => "keydown", KEY_UP => "keyup",
    POINTER_DOWN => "pointerdown", POINTER_UP => "pointerup", POINTER_MOVE => "pointermove",
    POINTER_CANCEL => "pointercancel", WHEEL => "wheel",
    DEVICE => "device",
    AUX_DOWN => "auxdown", AUX_MOVE => "auxmove", AUX_UP => "auxup", AUX_CANCEL => "auxcancel",
    CANCEL => "cancel", CLOSE => "close", COMPOSITION_START => "compositionstart",
    COMPOSITION_UPDATE => "compositionupdate", COMPOSITION_END => "compositionend",
}

fn custom_name(name: &str) -> bool {
    name.strip_prefix("custom-").is_some_and(|tail| {
        tail.split('-').all(|part| {
            let mut bytes = part.bytes();
            bytes.next().is_some_and(|c| c.is_ascii_lowercase())
                && bytes.all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
    })
}

impl EventName {
    /// Use the same lowercase, hyphen-separated name as in `on:custom-save`.
    pub fn custom(name: &'static str) -> Option<Self> {
        custom_name(name).then_some(Self(name))
    }

    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl From<EventName> for &'static str {
    fn from(name: EventName) -> Self {
        name.as_str()
    }
}
