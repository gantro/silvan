use super::{Editor, stops};
use std::collections::VecDeque;

/// Typing can join an adjacent typing operation. Paste, cut, IME commits and
/// accessibility replacements each use their own Replace or SetValue command.
#[derive(Clone, Copy)]
pub enum Edit<'a> {
    Type(&'a str),
    Replace(&'a str),
    SetValue(&'a str),
    Delete { backwards: bool },
    Undo,
    Redo,
}

const LIMIT: usize = 1024 * 1024;

#[derive(Clone, Debug)]
struct Change {
    start: usize,
    removed: Box<str>,
    inserted: String,
    before: (usize, usize),
    after: usize, // replacements always collapse the selection
}

impl Change {
    fn bytes(&self) -> usize {
        size_of::<Self>() + self.removed.len() + self.inserted.capacity()
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct History {
    changes: VecDeque<Change>,
    applied: usize,
    bytes: usize,
    typing: bool,
}

impl History {
    fn record(&mut self, change: Change, typing: bool) {
        while self.changes.len() > self.applied {
            self.bytes -= self.changes.pop_back().unwrap().bytes();
        }
        if typing
            && self.typing
            && change.removed.is_empty()
            && let Some(last) = self.changes.back_mut()
            && last.start + last.inserted.len() == change.start
            && last.bytes() + change.inserted.len() <= LIMIT
        {
            self.bytes -= last.bytes();
            last.inserted.push_str(&change.inserted);
            if last.bytes() > LIMIT {
                last.inserted.shrink_to_fit();
            }
            last.after = change.after;
            self.bytes += last.bytes();
        } else {
            self.bytes += change.bytes();
            self.changes.push_back(change);
        }
        while self.bytes > LIMIT {
            self.bytes -= self.changes.pop_front().unwrap().bytes();
        }
        self.applied = self.changes.len();
        self.typing = typing;
    }
}

impl Editor {
    pub fn can_undo(&self) -> bool {
        self.history.as_ref().is_some_and(|h| h.applied > 0)
    }
    pub fn can_redo(&self) -> bool {
        self.history
            .as_ref()
            .is_some_and(|h| h.applied < h.changes.len())
    }
    /// Keep the next keystroke separate, for example at a save point.
    pub fn end_typing(&mut self) {
        if let Some(history) = &mut self.history {
            history.typing = false;
        }
    }
    pub fn clear_history(&mut self) {
        self.history = None;
    }

    /// Validate the proposed value before moving the history cursor or changing
    /// the selection. Byte splices can undo a combining mark inside a grapheme.
    pub fn apply(&mut self, edit: Edit<'_>, accept: impl FnOnce(&str) -> bool) -> bool {
        let mut range = self.selection();
        let mut replay = None;
        let text = match edit {
            Edit::Type(text) | Edit::Replace(text) => text,
            Edit::SetValue(text) => {
                range = 0..self.value.len();
                text
            }
            Edit::Delete { backwards } => {
                if range.is_empty() {
                    if backwards {
                        range.start = stops(&self.value)
                            .rev()
                            .find(|&p| p < self.caret)
                            .unwrap_or(0);
                    } else {
                        range.end = stops(&self.value)
                            .find(|&p| p > self.caret)
                            .unwrap_or(self.value.len());
                    }
                }
                ""
            }
            Edit::Undo | Edit::Redo => {
                let Some(history) = &self.history else {
                    return false;
                };
                if self.composing() {
                    return false;
                }
                if matches!(edit, Edit::Undo) {
                    let Some(i) = history.applied.checked_sub(1) else {
                        return false;
                    };
                    let change = &history.changes[i];
                    range = change.start..change.start + change.inserted.len();
                    replay = Some((i, change.before));
                    &change.removed
                } else {
                    let Some(change) = history.changes.get(history.applied) else {
                        return false;
                    };
                    range = change.start..change.start + change.removed.len();
                    replay = Some((history.applied + 1, (change.after, change.after)));
                    change.inserted.as_str()
                }
            }
        };
        let mut value = String::with_capacity(self.value.len() - range.len() + text.len());
        value.push_str(&self.value[..range.start]);
        value.push_str(text);
        value.push_str(&self.value[range.end..]);
        if !accept(&value) {
            return false;
        }
        if let Some((applied, selection)) = replay {
            let history = self.history.as_mut().unwrap();
            history.applied = applied;
            history.typing = false;
            (self.anchor, self.caret) = selection;
        } else {
            let end = range.start + text.len();
            let after = if end == value.len() {
                end
            } else {
                stops(&value).find(|&i| i >= end).unwrap_or(value.len())
            };
            if !self.password && self.value != value {
                if size_of::<Change>() + range.len() + text.len() > LIMIT {
                    // Earlier byte offsets are invalid across an unrecorded edit.
                    self.clear_history();
                } else {
                    let change = Change {
                        start: range.start,
                        removed: self.value[range].into(),
                        inserted: text.to_owned(),
                        before: (self.anchor, self.caret),
                        after,
                    };
                    self.history
                        .get_or_insert_with(Default::default)
                        .record(change, matches!(edit, Edit::Type(_)));
                }
            }
            self.caret = after;
            self.anchor = after;
        }
        self.value = value;
        self.cancel_preedit();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_budget_and_one_byte_over_preserve_only_replayable_edits() {
        let max = LIMIT - size_of::<Change>();
        for len in [max - 1, max, max + 1] {
            let mut editor = Editor::new(String::new());
            editor.replace("a");
            let text = "b".repeat(len);
            editor.replace(&text);
            assert_eq!(editor.value().len(), len + 1);
            assert_eq!(editor.can_undo(), len <= max);
            if len <= max {
                assert_eq!(
                    editor.history.as_ref().unwrap().bytes,
                    size_of::<Change>() + len
                );
                assert!(editor.apply(Edit::Undo, |_| true));
                assert_eq!(editor.value(), "a");
                assert!(!editor.can_undo());
                assert!(editor.apply(Edit::Redo, |_| true));
                assert_eq!(editor.caret(), len + 1);
            } else {
                assert!(!editor.can_redo());
                assert!(editor.history.is_none());
            }
        }
    }

    #[test]
    fn byte_limit_evicts_old_edits_and_oversize_changes_break_the_chain() {
        let mut e = Editor::new(String::new());
        let chunk = "a".repeat(LIMIT / 2);
        e.replace(&chunk);
        e.replace(&chunk);
        assert!(e.history.as_ref().unwrap().bytes <= LIMIT);
        assert!(e.apply(Edit::Undo, |_| true));
        assert_eq!(e.value(), chunk);
        assert!(!e.can_undo());
        assert!(e.can_redo());
        e.replace(&"b".repeat(LIMIT));
        assert!(!e.can_undo() && !e.can_redo());
    }
}
