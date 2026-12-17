use super::{DocumentId, ViewId};
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};

/// Application view state is independent of the panel or window showing it.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewState {
    pub document: DocumentId,
    pub center: [f64; 2],
    pub zoom: f64,
    pub tool: String,
}
impl ViewState {
    pub fn new(document: DocumentId) -> Self {
        Self {
            document,
            center: [0.; 2],
            zoom: 1.,
            tool: String::new(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDecision {
    Closed,
    Missing,
    Pending,
    Prompt { document: DocumentId, revision: u64 },
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    Saved,
    Closed(ViewId),
    Failed,
    Stale,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaveTicket {
    pub document: DocumentId,
    pub revision: u64,
    manager: u64,
    nonce: u64,
}
struct Entry<T> {
    value: T,
    saved: T,
    undo: Vec<T>,
    redo: Vec<T>,
    revision: u64,
    pending: Option<(SaveTicket, T)>,
    close_after_save: Option<ViewId>,
}
/// In-memory histories. Give a worker the returned ticket and immutable value.
/// Complete writes on the UI thread. At most one write per document is in flight.
pub struct Documents<T> {
    manager: u64,
    docs: HashMap<DocumentId, Entry<T>>,
    views: HashMap<ViewId, ViewState>,
    next: u64,
}
impl<T> Default for Documents<T> {
    fn default() -> Self {
        // Worker replies can outlive the manager that issued the ticket.
        // Document IDs and revision counters are only unique within a manager.
        static NEXT_MANAGER: AtomicU64 = AtomicU64::new(1);
        Self {
            manager: NEXT_MANAGER.fetch_add(1, Ordering::Relaxed),
            docs: HashMap::new(),
            views: HashMap::new(),
            next: 0,
        }
    }
}

impl<T: Clone + PartialEq> Documents<T> {
    fn serial(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
    pub fn open(&mut self, id: DocumentId, value: T) -> bool {
        if self.docs.contains_key(&id) {
            return false;
        }
        let revision = self.serial();
        self.docs.insert(
            id,
            Entry {
                saved: value.clone(),
                value,
                undo: vec![],
                redo: vec![],
                revision,
                pending: None,
                close_after_save: None,
            },
        );
        true
    }
    pub fn attach(&mut self, id: ViewId, state: ViewState) -> bool {
        if !self.docs.contains_key(&state.document) || self.views.contains_key(&id) {
            return false;
        }
        self.views.insert(id, state);
        true
    }
    pub fn view(&self, id: ViewId) -> Option<&ViewState> {
        self.views.get(&id)
    }
    pub fn update_view(&mut self, id: ViewId, next: ViewState) -> bool {
        if !self
            .views
            .get(&id)
            .is_some_and(|s| s.document == next.document)
        {
            return false;
        }
        self.views.insert(id, next);
        true
    }
    pub fn value(&self, id: DocumentId) -> Option<&T> {
        self.docs.get(&id).map(|e| &e.value)
    }
    pub fn dirty(&self, id: DocumentId) -> bool {
        self.docs.get(&id).is_some_and(|e| e.value != e.saved)
    }
    pub fn revision(&self, id: DocumentId) -> Option<u64> {
        self.docs.get(&id).map(|e| e.revision)
    }
    pub fn pending(&self, id: DocumentId) -> Option<SaveTicket> {
        self.docs.get(&id)?.pending.as_ref().map(|p| p.0)
    }
    pub fn edit(&mut self, id: DocumentId, value: T) -> bool {
        let revision = self.serial();
        let Some(e) = self.docs.get_mut(&id) else {
            return false;
        };
        if e.value == value {
            return false;
        }
        e.undo.push(std::mem::replace(&mut e.value, value));
        e.redo.clear();
        e.revision = revision;
        true
    }
    pub fn undo(&mut self, id: DocumentId) -> bool {
        self.history(id, false)
    }
    pub fn redo(&mut self, id: DocumentId) -> bool {
        self.history(id, true)
    }
    fn history(&mut self, id: DocumentId, redo: bool) -> bool {
        let revision = self.serial();
        let Some(e) = self.docs.get_mut(&id) else {
            return false;
        };
        let (from, to) = if redo {
            (&mut e.redo, &mut e.undo)
        } else {
            (&mut e.undo, &mut e.redo)
        };
        let Some(value) = from.pop() else {
            return false;
        };
        to.push(std::mem::replace(&mut e.value, value));
        e.revision = revision;
        true
    }
    fn last(&self, id: DocumentId) -> bool {
        self.views.values().filter(|v| v.document == id).count() == 1
    }
    pub fn close(&mut self, view: ViewId) -> CloseDecision {
        let Some(id) = self.view(view).map(|s| s.document) else {
            return CloseDecision::Missing;
        };
        if self.last(id) {
            if self.pending(id).is_some() {
                return CloseDecision::Pending;
            }
            if self.dirty(id) {
                return CloseDecision::Prompt {
                    document: id,
                    revision: self.docs[&id].revision,
                };
            }
            self.docs.remove(&id);
        } else if self.docs[&id].close_after_save == Some(view) {
            // A view that later reuses this ID did not request this close.
            self.docs.get_mut(&id).unwrap().close_after_save = None;
        }
        self.views.remove(&view);
        CloseDecision::Closed
    }
    /// Discard only the exact revision shown by the close prompt.
    pub fn discard(&mut self, view: ViewId, revision: u64) -> bool {
        let Some(id) = self.view(view).map(|s| s.document) else {
            return false;
        };
        if self.revision(id) != Some(revision) || self.pending(id).is_some() || !self.last(id) {
            return false;
        }
        self.views.remove(&view);
        self.docs.remove(&id);
        true
    }
    pub fn save(&mut self, id: DocumentId) -> Option<(SaveTicket, T)> {
        self.start(id, None)
    }
    pub fn save_and_close(&mut self, view: ViewId, revision: u64) -> Option<(SaveTicket, T)> {
        let id = self.view(view)?.document;
        if self.revision(id) != Some(revision) || !self.last(id) {
            return None;
        }
        self.start(id, Some(view))
    }
    fn start(&mut self, id: DocumentId, close: Option<ViewId>) -> Option<(SaveTicket, T)> {
        let nonce = self.serial();
        let e = self.docs.get_mut(&id)?;
        if e.pending.is_some() {
            return None;
        }
        let ticket = SaveTicket {
            document: id,
            revision: e.revision,
            manager: self.manager,
            nonce,
        };
        e.pending = Some((ticket, e.value.clone()));
        e.close_after_save = close;
        Some((ticket, e.value.clone()))
    }
    pub fn finish_save(&mut self, ticket: SaveTicket, success: bool) -> SaveOutcome {
        let id = ticket.document;
        let Some(e) = self.docs.get_mut(&id) else {
            return SaveOutcome::Stale;
        };
        if e.pending.as_ref().map(|p| p.0) != Some(ticket) {
            return SaveOutcome::Stale;
        }
        let (_, written) = e.pending.take().unwrap();
        let close = e.close_after_save.take();
        if !success {
            return SaveOutcome::Failed;
        }
        // A successful write advances the saved baseline even if more edits
        // arrived. It must never approve closing the newer revision.
        e.saved = written;
        if e.revision != ticket.revision {
            return SaveOutcome::Stale;
        }
        if let Some(view) = close
            && self.view(view).is_some_and(|s| s.document == id)
            && self.last(id)
        {
            self.views.remove(&view);
            self.docs.remove(&id);
            return SaveOutcome::Closed(view);
        }
        SaveOutcome::Saved
    }
}
