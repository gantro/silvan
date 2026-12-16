//! Per-window command definitions. Only the input view can invoke a handler,
//! so buttons, accessibility actions and shortcuts share the same scope checks.
use crate::{InputView, Modifiers, NodeId, Signal, signal};
use std::{
    cell::RefCell,
    collections::HashMap,
    fmt,
    rc::Rc,
    time::{Duration, Instant},
};

/// Platform-independent shortcut modifiers. Primary is Control, or Meta on macOS.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Hash)]
pub struct KeyModifiers {
    pub control: bool,
    pub shift: bool,
    pub alt: bool,
    pub meta: bool,
    pub alt_graph: bool,
}
impl KeyModifiers {
    pub fn primary(self) -> bool {
        !self.alt_graph
            && if cfg!(target_os = "macos") {
                self.meta
            } else {
                self.control
            }
    }
    pub fn legacy(self) -> Modifiers {
        Modifiers {
            shortcut: self.primary() && (cfg!(target_os = "macos") || !self.alt),
            alt: self.alt,
            shift: self.shift,
        }
    }
}
impl From<Modifiers> for KeyModifiers {
    fn from(value: Modifiers) -> Self {
        Self {
            shift: value.shift,
            alt: value.alt,
            control: value.shortcut && !cfg!(target_os = "macos"),
            meta: value.shortcut && cfg!(target_os = "macos"),
            alt_graph: false,
        }
    }
}

/// Full keyboard sample. Physical names follow Winit KeyCode, e.g. "KeyY".
#[derive(Clone, Debug)]
pub struct KeyInput {
    pub key: String,
    pub physical: Option<String>,
    pub pressed: bool,
    pub repeat: bool,
    pub modifiers: KeyModifiers,
    pub text: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct Stroke {
    key: String,
    physical: bool,
    modifiers: KeyModifiers,
}

fn canonical(key: &str) -> String {
    if key == " " {
        "Space".into()
    } else if key.chars().count() == 1 {
        key.to_uppercase()
    } else {
        key.to_owned()
    }
}

/// Space-separated strokes, e.g. "Primary+K Primary+G" or "Alt+@KeyY".
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Shortcut(Vec<Stroke>);

impl std::str::FromStr for Shortcut {
    type Err = CommandError;
    fn from_str(value: &str) -> Result<Self, Self::Err> {
        let mut strokes = Vec::new();
        for stroke in value.split_whitespace() {
            let mut keys = stroke.split('+');
            let name = keys.next_back().unwrap();
            let physical = name.starts_with('@');
            let name = name.strip_prefix('@').unwrap_or(name);
            if name.is_empty()
                || name.starts_with('@')
                || matches!(
                    name,
                    "Shift"
                        | "Control"
                        | "Ctrl"
                        | "Alt"
                        | "Primary"
                        | "Meta"
                        | "Super"
                        | "AltGraph"
                        | "Command"
                )
            {
                return Err(CommandError::InvalidShortcut);
            }
            let mut modifiers = KeyModifiers::default();
            for modifier in keys {
                let flag = match modifier {
                    "Primary" if cfg!(target_os = "macos") => &mut modifiers.meta,
                    "Primary" | "Control" | "Ctrl" => &mut modifiers.control,
                    "Command" | "Meta" | "Super" => &mut modifiers.meta,
                    "Alt" => &mut modifiers.alt,
                    "Shift" => &mut modifiers.shift,
                    _ => return Err(CommandError::InvalidShortcut),
                };
                if *flag {
                    return Err(CommandError::InvalidShortcut);
                }
                *flag = true;
            }
            let key = if name == "Plus" {
                "+".to_owned()
            } else {
                canonical(name)
            };
            if !strokes.is_empty() && key == "Escape" {
                return Err(CommandError::InvalidShortcut);
            }
            strokes.push(Stroke {
                key,
                physical,
                modifiers,
            });
        }
        if strokes.is_empty() {
            return Err(CommandError::InvalidShortcut);
        }
        Ok(Self(strokes))
    }
}

impl fmt::Display for Shortcut {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, stroke) in self.0.iter().enumerate() {
            if index > 0 {
                write!(f, " ")?;
            }
            let m = stroke.modifiers;
            if m.control {
                write!(f, "Ctrl+")?;
            }
            if m.meta {
                write!(
                    f,
                    "{}+",
                    if cfg!(target_os = "macos") {
                        "Command"
                    } else {
                        "Meta"
                    }
                )?;
            }
            if m.alt {
                write!(f, "Alt+")?;
            }
            if m.shift {
                write!(f, "Shift+")?;
            }
            if stroke.physical {
                write!(f, "@")?;
            }
            write!(
                f,
                "{}",
                if stroke.key == "+" {
                    "Plus"
                } else {
                    &stroke.key
                }
            )?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CommandId(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CommandScope {
    Application,
    Document,
    Tool,
    Modal(NodeId),
}

#[derive(Clone, Debug)]
pub struct Command {
    pub id: CommandId,
    pub label: String,
    pub description: String,
    pub enabled: bool,
    pub checked: Option<bool>,
    pub hidden: bool,
    pub scope: CommandScope,
    pub shortcut: Option<Shortcut>,
}
impl Command {
    pub fn new(id: CommandId, label: impl Into<String>, scope: CommandScope) -> Self {
        Self {
            id,
            label: label.into(),
            description: String::new(),
            enabled: true,
            checked: None,
            hidden: false,
            scope,
            shortcut: None,
        }
    }
    pub fn with_shortcut(mut self, shortcut: Shortcut) -> Self {
        self.shortcut = Some(shortcut);
        self
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandError {
    Duplicate(CommandId),
    Missing(CommandId),
    Conflict(CommandId),
    InvalidShortcut,
}
impl fmt::Display for CommandError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidShortcut => write!(f, "invalid shortcut"),
            Self::Conflict(id) => write!(f, "shortcut conflicts with command {}", id.0),
            Self::Duplicate(id) => write!(f, "duplicate command {}", id.0),
            Self::Missing(id) => write!(f, "unknown command {}", id.0),
        }
    }
}
impl std::error::Error for CommandError {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandResult {
    Invoked(CommandId),
    Disabled(CommandId),
    Hidden(CommandId),
    OutOfScope(CommandId),
    Missing(CommandId),
    Pending,
    Cancelled,
    Unhandled,
}

type Handler = Rc<dyn Fn(&mut InputView<'_>)>;
struct Entry {
    command: Command,
    default: Option<Shortcut>,
    search: String,
    handler: Handler,
}

#[derive(Clone, Copy)]
enum Binding {
    Invoke(CommandId),
    Prefix(CommandId),
}
#[derive(Default)]
struct Keymap(HashMap<CommandScope, HashMap<Vec<Stroke>, Binding>>);
impl Keymap {
    fn check(&self, scope: CommandScope, shortcut: &Shortcut) -> Result<(), CommandError> {
        if let Some(table) = self.0.get(&scope) {
            for n in 1..=shortcut.0.len() {
                match table.get(&shortcut.0[..n]) {
                    Some(Binding::Invoke(id)) => return Err(CommandError::Conflict(*id)),
                    Some(Binding::Prefix(id)) if n == shortcut.0.len() => {
                        return Err(CommandError::Conflict(*id));
                    }
                    _ => {}
                }
            }
        }
        Ok(())
    }
    fn insert(&mut self, scope: CommandScope, id: CommandId, shortcut: &Shortcut) {
        let table = self.0.entry(scope).or_default();
        for n in 1..shortcut.0.len() {
            table.insert(shortcut.0[..n].to_vec(), Binding::Prefix(id));
        }
        table.insert(shortcut.0.clone(), Binding::Invoke(id));
    }
}

#[derive(Default)]
struct Registry {
    entries: HashMap<CommandId, Entry>,
    order: Vec<CommandId>,
    map: Keymap,
    defaults: Keymap,
    no_document: bool,
    tool: bool,
    generation: u64,
}

impl Registry {
    fn rebuild(&mut self) {
        self.defaults = Keymap::default();
        self.map = Keymap::default();
        for entry in self.entries.values() {
            let c = &entry.command;
            if let Some(s) = &c.shortcut {
                self.map.insert(c.scope, c.id, s);
            }
            if let Some(s) = &entry.default {
                self.defaults.insert(c.scope, c.id, s);
            }
        }
    }

    fn active(&self, scope: CommandScope, modal: Option<NodeId>) -> bool {
        if let Some(id) = modal {
            return scope == CommandScope::Modal(id);
        }
        match scope {
            CommandScope::Application => true,
            CommandScope::Document => !self.no_document,
            CommandScope::Tool => !self.no_document && self.tool,
            CommandScope::Modal(_) => false,
        }
    }
}

/// Clone to share a window's definitions with its mounted widgets. Registration
/// lasts until explicit removal or the last registry clone is dropped.
#[derive(Clone)]
pub struct Commands {
    inner: Rc<RefCell<Registry>>,
    revision: Signal<u64>,
    feedback: Signal<String>,
}
impl Default for Commands {
    fn default() -> Self {
        Self {
            inner: Default::default(),
            revision: signal(0),
            feedback: signal(String::new()),
        }
    }
}

impl Commands {
    pub fn new() -> Self {
        Self::default()
    }
    fn changed(&self) {
        let mut r = self.inner.borrow_mut();
        r.generation = r.generation.wrapping_add(1);
        let version = r.generation;
        drop(r);
        self.revision.set(version);
    }

    pub fn register(
        &self,
        command: Command,
        handler: impl Fn(&mut InputView<'_>) + 'static,
    ) -> Result<(), CommandError> {
        let mut r = self.inner.borrow_mut();
        let id = command.id;
        if r.entries.contains_key(&id) {
            return Err(CommandError::Duplicate(id));
        }
        if let Some(s) = &command.shortcut {
            r.map.check(command.scope, s)?;
            // A newly registered default must not break restore-defaults.
            r.defaults.check(command.scope, s)?;
            r.map.insert(command.scope, id, s);
            r.defaults.insert(command.scope, id, s);
        }
        let search = format!("{} {}", command.label, command.description).to_lowercase();
        r.order.push(id);
        r.entries.insert(
            id,
            Entry {
                default: command.shortcut.clone(),
                command,
                search,
                handler: Rc::new(handler),
            },
        );
        drop(r);
        self.changed();
        Ok(())
    }

    pub fn remove(&self, id: CommandId) -> bool {
        let mut r = self.inner.borrow_mut();
        let Some(removed) = r.entries.remove(&id) else {
            return false;
        };
        r.order.retain(|i| *i != id);
        r.rebuild();
        drop(r);
        drop(removed);
        self.changed();
        true
    }

    /// The new map is published only after every prefix has been checked.
    pub fn remap(&self, id: CommandId, next: Option<Shortcut>) -> Result<(), CommandError> {
        let mut r = self.inner.borrow_mut();
        let entry = r.entries.get(&id).ok_or(CommandError::Missing(id))?;
        let scope = entry.command.scope;
        if entry.command.shortcut == next {
            return Ok(());
        }
        if let Some(new) = &next {
            for e in r.entries.values() {
                let c = &e.command;
                if c.scope == scope
                    && c.id != id
                    && let Some(s) = &c.shortcut
                    && (new.0.starts_with(&s.0) || s.0.starts_with(&new.0))
                {
                    return Err(CommandError::Conflict(c.id));
                }
            }
        }
        r.entries.get_mut(&id).unwrap().command.shortcut = next;
        r.rebuild();
        drop(r);
        self.changed();
        Ok(())
    }
    pub fn restore_defaults(&self) {
        let mut r = self.inner.borrow_mut();
        for e in r.entries.values_mut() {
            e.command.shortcut.clone_from(&e.default);
        }
        r.rebuild();
        drop(r);
        self.changed();
    }

    pub fn get(&self, id: CommandId) -> Option<Command> {
        self.revision.get();
        self.inner
            .borrow()
            .entries
            .get(&id)
            .map(|e| e.command.clone())
    }
    /// Presentation state for command controls. InputView additionally checks
    /// the active modal and eligible subtree before dispatching an action.
    pub fn is_enabled(&self, id: CommandId) -> bool {
        self.revision.get();
        let r = self.inner.borrow();
        r.entries.get(&id).is_some_and(|e| {
            let c = &e.command;
            c.enabled
                && !c.hidden
                && (matches!(c.scope, CommandScope::Modal(_)) || r.active(c.scope, None))
        })
    }
    pub fn search(&self, query: &str) -> Vec<CommandId> {
        self.revision.get();
        let r = self.inner.borrow();
        let q = query.trim().to_lowercase();
        r.order
            .iter()
            .copied()
            .filter(|id| {
                let e = &r.entries[id];
                !e.command.hidden && e.search.contains(&q)
            })
            .collect()
    }
    fn edit(&self, id: CommandId, f: impl FnOnce(&mut Command)) -> Result<(), CommandError> {
        f(&mut self
            .inner
            .borrow_mut()
            .entries
            .get_mut(&id)
            .ok_or(CommandError::Missing(id))?
            .command);
        self.changed();
        Ok(())
    }
    pub fn set_enabled(&self, id: CommandId, value: bool) -> Result<(), CommandError> {
        self.edit(id, |c| c.enabled = value)
    }
    pub fn set_hidden(&self, id: CommandId, value: bool) -> Result<(), CommandError> {
        self.edit(id, |c| c.hidden = value)
    }
    pub fn set_checked(&self, id: CommandId, value: Option<bool>) -> Result<(), CommandError> {
        self.edit(id, |c| c.checked = value)
    }
    pub fn set_document_active(&self, active: bool) {
        self.inner.borrow_mut().no_document = !active;
        self.changed();
    }
    pub fn set_tool_active(&self, active: bool) {
        self.inner.borrow_mut().tool = active;
        self.changed();
    }
    pub fn status(&self) -> String {
        self.feedback.get()
    }
    pub fn set_status(&self, text: impl Into<String>) {
        self.feedback.set(text.into())
    }

    pub(crate) fn available(&self, id: CommandId, modal: Option<NodeId>) -> bool {
        let r = self.inner.borrow();
        r.entries.get(&id).is_some_and(|e| {
            e.command.enabled && !e.command.hidden && r.active(e.command.scope, modal)
        })
    }

    pub(crate) fn resolve(
        &self,
        id: CommandId,
        modal: Option<NodeId>,
    ) -> Result<(Handler, String), CommandResult> {
        let r = self.inner.borrow();
        let c = r.entries.get(&id).ok_or(CommandResult::Missing(id))?;
        if c.command.hidden {
            return Err(CommandResult::Hidden(id));
        }
        if !r.active(c.command.scope, modal) {
            return Err(CommandResult::OutOfScope(id));
        }
        if !c.command.enabled {
            return Err(CommandResult::Disabled(id));
        }
        Ok((c.handler.clone(), c.command.label.clone()))
    }
}

struct Pending {
    scope: CommandScope,
    strokes: Vec<Stroke>,
    generation: u64,
    started: Instant,
}

pub(crate) struct Router {
    pub commands: Commands,
    pub last: CommandResult,
    pub timeout: Duration,
    pending: Option<Pending>,
}
impl Default for Router {
    fn default() -> Self {
        Self {
            commands: Commands::new(),
            last: CommandResult::Unhandled,
            timeout: Duration::from_secs(1),
            pending: None,
        }
    }
}

pub(crate) enum Route {
    Pass,
    Consume,
    Invoke(CommandId),
}
impl Router {
    pub fn pending(&self) -> bool {
        self.pending.as_ref().is_some_and(|p| {
            p.generation == self.commands.inner.borrow().generation
                && p.started.elapsed() < self.timeout
        })
    }

    pub fn cancel(&mut self) {
        if self.pending.take().is_some() {
            self.last = CommandResult::Cancelled;
        }
    }

    pub fn route(&mut self, input: &KeyInput, modal: Option<NodeId>) -> Route {
        if !self.pending() {
            self.cancel();
        }
        if self.pending.is_some() && input.key == "Escape" {
            self.cancel();
            return Route::Consume;
        }
        if input.modifiers.alt_graph
            || matches!(
                input.key.as_str(),
                "Shift" | "Control" | "Meta" | "Super" | "Alt" | "AltGraph"
            )
        {
            return Route::Pass;
        }
        let r = self.commands.inner.borrow();
        if r.map.0.is_empty() {
            return Route::Pass;
        }
        let m = input.modifiers;
        let prior = self.pending.as_ref();
        let mut strokes = prior.map(|p| p.strokes.clone()).unwrap_or_default();
        let scopes = [
            CommandScope::Tool,
            CommandScope::Document,
            CommandScope::Application,
        ];
        let modal_scope = modal.map(CommandScope::Modal);
        let scopes = if let Some(scope) = &modal_scope {
            std::slice::from_ref(scope)
        } else {
            &scopes
        };
        let physical = input.physical.as_deref().map(|key| Stroke {
            key: canonical(key),
            physical: true,
            modifiers: m,
        });
        let logical = Stroke {
            key: canonical(&input.key),
            physical: false,
            modifiers: m,
        };
        for &scope in scopes {
            if !r.active(scope, modal) || prior.is_some_and(|p| p.scope != scope) {
                continue;
            }
            let Some(table) = r.map.0.get(&scope) else {
                continue;
            };
            for stroke in physical.iter().chain(std::iter::once(&logical)) {
                strokes.push(stroke.clone());
                if let Some(binding) = table.get(&strokes) {
                    if input.repeat {
                        return Route::Consume;
                    }
                    self.pending = None;
                    match *binding {
                        Binding::Invoke(id) => return Route::Invoke(id),
                        Binding::Prefix(_) => {
                            self.pending = Some(Pending {
                                scope,
                                strokes,
                                generation: r.generation,
                                started: Instant::now(),
                            });
                            self.last = CommandResult::Pending;
                            return Route::Consume;
                        }
                    }
                }
                strokes.pop();
            }
        }
        if prior.is_some() {
            drop(r);
            if !input.repeat {
                self.cancel();
            }
            return Route::Consume;
        }
        Route::Pass
    }
}
