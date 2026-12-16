use super::*;
use crate::{CommandId, CommandResult, Commands, KeyInput, commands::Route};

impl InputView<'_> {
    /// Connect the same per-window registry used to build the command widgets.
    pub fn set_commands(&mut self, commands: Commands) -> Result<(), String> {
        self.router.cancel();
        self.router.commands = commands;
        self.router.last = CommandResult::Unhandled;
        self.refresh()
    }
    pub fn commands(&self) -> &Commands {
        &self.router.commands
    }
    pub fn set_chord_timeout(&mut self, timeout: std::time::Duration) {
        // Increasing the timeout must never revive an expired chord.
        let previously_pending = self.router.pending();
        self.router.timeout = timeout;
        if !previously_pending || !self.router.pending() {
            self.router.cancel();
        }
    }
    pub fn chord_pending(&self) -> bool {
        self.router.pending()
    }
    pub fn cancel_chord(&mut self) {
        self.router.cancel();
    }
    pub fn last_command(&self) -> CommandResult {
        if self.router.last == CommandResult::Pending && !self.chord_pending() {
            CommandResult::Cancelled
        } else {
            self.router.last
        }
    }

    pub(super) fn command_id(&self, id: NodeId) -> Option<CommandId> {
        self.attr(id, "data-command")?.parse().ok().map(CommandId)
    }

    /// Run the same guarded action as an enabled button. A direct caller should
    /// refresh after invocation. Input dispatch already does so automatically.
    pub fn invoke_command(&mut self, id: CommandId) -> CommandResult {
        self.router.cancel();
        let result = match self.router.commands.resolve(id, self.modal()) {
            Err(outcome) => outcome,
            Ok((handler, label)) => {
                // Release both registry and popup before calling application code.
                // Handlers can unregister themselves or open another menu.
                self.dismiss_popup();
                self.router.commands.set_status(label);
                handler(self);
                CommandResult::Invoked(id)
            }
        };
        self.router.last = result;
        result
    }

    pub(super) fn shortcut(&mut self, input: &KeyInput, target: NodeId) -> bool {
        let m = input.modifiers;
        if m.alt_graph {
            self.router.cancel();
            return false;
        }
        if self.editors.contains_key(&target) {
            // Editing commands, navigation and unmodified typing stay local,
            // even when an undo stack is empty or text is read-only.
            let local = m.legacy().shortcut
                && matches!(
                    input.key.to_ascii_lowercase().as_str(),
                    "a" | "c" | "v" | "x" | "y" | "z"
                );
            let editing = !m.control
                && !m.meta
                && !m.alt
                && (input.key.chars().count() == 1
                    || matches!(
                        input.key.as_str(),
                        "Backspace"
                            | "Delete"
                            | "Enter"
                            | "Home"
                            | "End"
                            | "ArrowUp"
                            | "ArrowDown"
                            | "ArrowLeft"
                            | "ArrowRight"
                    ));
            if local || editing && !self.chord_pending() {
                self.router.cancel();
                return false;
            }
        }
        match self.router.route(input, self.modal()) {
            Route::Pass => false,
            Route::Consume => true,
            Route::Invoke(id) => {
                self.invoke_command(id);
                true
            }
        }
    }
}
