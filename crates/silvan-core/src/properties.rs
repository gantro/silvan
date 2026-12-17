//! Selection-scoped numeric properties. One controller owns one document's
//! overrides, history, drafts and in-flight validation request.
use crate::{Explorer, Signal, ValidatedInput, ValueFormat, reactive::untracked, signal};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
};

pub type PropertyId = u64;
type Part = u64;
type Key = (Vec<Part>, PropertyId);
type CheckPart = dyn Fn(Part, PropertyId, f64) -> Result<(), String>;

#[derive(Clone)]
pub struct PropertySpec {
    pub id: PropertyId,
    pub category: String,
    pub label: String,
    pub unit: String,
    pub read_only: bool,
    pub default: f64,
    format: ValueFormat,
}
impl PropertySpec {
    pub fn new(
        id: PropertyId,
        category: impl Into<String>,
        label: impl Into<String>,
        unit: impl Into<String>,
        default: f64,
        format: ValueFormat,
    ) -> Self {
        Self {
            id,
            category: category.into(),
            label: label.into(),
            unit: unit.into(),
            default,
            format,
            read_only: false,
        }
    }
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
    pub fn display(&self, n: f64) -> String {
        self.format.display(n)
    }
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PropertyValue {
    Unavailable,
    Mixed,
    Uniform(f64),
}
#[derive(Clone, Debug, Hash, PartialEq, Eq)]
pub enum PropertyRow {
    Category(String),
    Field(PropertyId, Vec<Part>, u64),
}
/// Snapshot of an unfinished edit whose original selection has lost a part.
/// The text is for recovery only. It is never applied to a smaller selection.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct OrphanedDraft {
    pub property: PropertyId,
    pub parts: Vec<u64>,
    pub text: String,
}
#[derive(Clone, Debug, PartialEq)]
pub struct ValidationRequest {
    pub property: PropertyId,
    pub parts: Vec<Part>,
    pub value: f64,
    pub revision: u64,
    selection: u64,
    serial: u64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValidationOutcome {
    Applied,
    Rejected,
    Stale,
}

struct Change {
    property: PropertyId,
    before: Vec<(Part, f64)>,
    after: f64,
}
#[derive(Default)]
struct Model {
    values: HashMap<(Part, PropertyId), f64>,
    undo: Vec<Change>,
    redo: Vec<Change>,
    pending: Option<ValidationRequest>,
}
struct Inner {
    parts: Explorer,
    initial: Box<dyn Fn(Part, PropertyId) -> Option<f64>>,
    validate: Box<CheckPart>,
    specs: RefCell<Vec<PropertySpec>>,
    model: RefCell<Model>,
    fields: RefCell<HashMap<Key, ValidatedInput>>,
    revision: Signal<u64>,
    layout: Signal<u64>,
    collapsed: RefCell<HashSet<String>>,
    start: Cell<usize>,
    page_size: usize,
    width: Signal<f32>,
}
/// Values come from an immutable application snapshot plus sparse edits. A
/// missing value on any selected part makes the property unavailable.
#[derive(Clone)]
pub struct PropertyGrid(Rc<Inner>);
impl PropertyGrid {
    pub fn new(
        parts: &Explorer,
        specs: Vec<PropertySpec>,
        page_size: usize,
        initial: impl Fn(Part, PropertyId) -> Option<f64> + 'static,
        validate: impl Fn(Part, PropertyId, f64) -> Result<(), String> + 'static,
    ) -> Result<Self, String> {
        if page_size == 0 || specs.is_empty() {
            return Err("Supply properties and a positive page size.".into());
        }
        let mut ids = HashSet::new();
        for s in &specs {
            if !ids.insert(s.id) || s.label.trim().is_empty() || s.category.trim().is_empty() {
                return Err("Use unique property IDs and nonempty labels and categories.".into());
            }
            s.format.check(s.default)?;
        }
        Ok(Self(Rc::new(Inner {
            parts: parts.clone(),
            initial: Box::new(initial),
            validate: Box::new(validate),
            specs: RefCell::new(specs),
            model: RefCell::default(),
            fields: RefCell::default(),
            revision: signal(0),
            layout: signal(0),
            collapsed: RefCell::default(),
            start: Cell::new(0),
            page_size,
            width: signal(40.),
        })))
    }
    pub fn selected(&self) -> Vec<Part> {
        let mut keys = self.0.parts.selected();
        keys.sort_unstable();
        keys
    }
    pub fn len(&self) -> usize {
        self.0.specs.borrow().len()
    }
    pub fn is_empty(&self) -> bool {
        self.0.specs.borrow().is_empty()
    }
    pub fn spec(&self, id: PropertyId) -> Option<PropertySpec> {
        self.0.layout.get();
        self.0.specs.borrow().iter().find(|s| s.id == id).cloned()
    }
    pub fn revision(&self) -> u64 {
        self.0.revision.get()
    }
    pub fn history_depth(&self) -> (usize, usize) {
        self.revision();
        let m = self.0.model.borrow();
        (m.undo.len(), m.redo.len())
    }
    /// Committed overrides in stable (part, property) order. Drafts and
    /// values restored to their original snapshot are excluded.
    pub fn overrides(&self) -> Vec<(Part, PropertyId, f64)> {
        self.revision();
        let mut values: Vec<_> = self
            .0
            .model
            .borrow()
            .values
            .iter()
            .map(|(&(part, id), &value)| (part, id, value))
            .collect();
        values.retain(|&(part, id, value)| (self.0.initial)(part, id) != Some(value));
        values.sort_unstable_by_key(|&(part, id, _)| (part, id));
        values
    }
    pub fn value(&self, part: Part, id: PropertyId) -> Option<f64> {
        self.revision();
        self.0
            .model
            .borrow()
            .values
            .get(&(part, id))
            .copied()
            .or_else(|| (self.0.initial)(part, id))
            .filter(|n| n.is_finite())
    }
    fn aggregate(&self, keys: &[Part], id: PropertyId) -> PropertyValue {
        let mut result = PropertyValue::Unavailable;
        for &key in keys {
            let Some(n) = self.value(key, id) else {
                return PropertyValue::Unavailable;
            };
            result = match result {
                PropertyValue::Unavailable => PropertyValue::Uniform(n),
                PropertyValue::Uniform(x) if x == n => result,
                _ => PropertyValue::Mixed,
            }
        }
        result
    }
    pub fn state(&self, id: PropertyId) -> PropertyValue {
        self.aggregate(&self.selected(), id)
    }
    /// Editable controller keyed by the whole selection, independent of row lifetime.
    pub fn field(&self, id: PropertyId) -> Option<ValidatedInput> {
        let key = (self.selected(), id);
        let spec = self.spec(id)?;
        if spec.read_only {
            return None;
        }
        untracked(|| {
            if let Some(field) = self.0.fields.borrow().get(&key) {
                return Some(field.clone());
            }
            let initial = match self.aggregate(&key.0, id) {
                PropertyValue::Uniform(n) => Some(n),
                PropertyValue::Mixed => None,
                PropertyValue::Unavailable => return None,
            };
            let mut field = ValidatedInput::custom(initial, spec.format).ok()?;
            let keys = key.0.clone();
            let owner = Rc::downgrade(&self.0);
            let history = owner.clone();
            let edit = owner.clone();
            field.bind_property(
                move |n| {
                    let grid = Self(owner.upgrade().ok_or("The document has closed.")?);
                    if grid.selected() != keys {
                        return Err("The selection has changed.".into());
                    }
                    grid.apply(id, n).map(|_| ())
                },
                move |redo| history.upgrade().is_some_and(|g| Self(g).history(redo)),
                move || {
                    if let Some(inner) = edit.upgrade() {
                        inner.model.borrow_mut().pending = None
                    }
                },
            );
            let mut fields = self.0.fields.borrow_mut();
            fields.retain(|_, f| f.retained());
            fields.insert(key, field.clone());
            Some(field)
        })
    }
    pub fn has_drafts(&self) -> bool {
        self.0
            .fields
            .borrow()
            .values()
            .any(ValidatedInput::is_dirty)
    }
    /// Drafts that cannot be reopened after replacing the explorer's forest.
    /// Filtering and collapsing a row do not remove it from the forest.
    pub fn orphaned_drafts(&self) -> Vec<OrphanedDraft> {
        // Replacement advances the selection generation even if all selected
        // parts survive. A draft may belong to a previously selected group.
        self.0.parts.selection_generation();
        let mut drafts = Vec::new();
        for ((parts, property), field) in self.0.fields.borrow().iter() {
            if !self.0.parts.contains_all(parts) && field.is_dirty() {
                drafts.push(OrphanedDraft {
                    property: *property,
                    parts: parts.clone(),
                    text: field.draft(),
                });
            }
        }
        drafts.sort_by(|a, b| (a.property, &a.parts).cmp(&(b.property, &b.parts)));
        drafts
    }
    /// Discard only the displayed draft. A stale prompt cannot discard new
    /// text or a draft whose original selection is available again.
    pub fn discard_orphaned_draft(&self, draft: &OrphanedDraft) -> bool {
        if self.0.parts.contains_all(&draft.parts) {
            return false;
        }
        let key = (draft.parts.clone(), draft.property);
        let Some(field) = self.0.fields.borrow().get(&key).cloned() else {
            return false;
        };
        if !field.is_dirty() || field.draft() != draft.text {
            return false;
        }
        field.sync_number(field.number_value(), false);
        true
    }
    /// Locate editable work after a canceled close. Prefer the active
    /// selection and restore its page even if the category was collapsed.
    /// Check [Self::orphaned_drafts] separately for removed parts.
    pub fn reveal_draft(&self) -> Option<PropertyId> {
        let current = self.selected();
        let (keys, id) = self
            .0
            .fields
            .borrow()
            .iter()
            .filter(|((keys, _), field)| field.is_dirty() && self.0.parts.contains_all(keys))
            .map(|(key, _)| key)
            .min_by_key(|(keys, id)| (keys != &current, *id, keys))
            .cloned()?;
        if keys != current {
            for (i, key) in keys.into_iter().enumerate() {
                self.0.parts.select(
                    key,
                    crate::Modifiers {
                        shortcut: i != 0,
                        ..Default::default()
                    },
                );
            }
        }
        let category = self.spec(id)?.category;
        if !self.expanded(&category) {
            self.toggle(&category);
        }
        let index = self.visible().iter().position(|&p| p == id)?;
        self.set_page(1 + index / self.0.page_size);
        Some(id)
    }
    pub fn reformat(&self, id: PropertyId, unit: &str, format: ValueFormat) -> Result<(), String> {
        let spec = self.spec(id).ok_or("Unknown property.")?;
        format.check(spec.default)?;
        let fields = self.0.fields.borrow();
        let affected = fields.iter().filter(|((_, p), _)| *p == id).map(|(_, f)| f);
        for f in affected.clone() {
            if f.is_dirty() {
                return Err("Apply or cancel the existing draft before changing units.".into());
            }
            if let Some(n) = f.number_value() {
                format.check(n)?;
            }
        }
        for f in affected {
            f.reformat(format.clone()).map_err(|e| e.to_string())?;
        }
        let mut specs = self.0.specs.borrow_mut();
        let s = specs.iter_mut().find(|s| s.id == id).unwrap();
        s.unit = unit.into();
        s.format = format;
        self.0.layout.update(|n| *n += 1);
        Ok(())
    }
    fn preflight(&self, id: PropertyId, value: f64) -> Result<Change, String> {
        let spec = self.spec(id).ok_or("Unknown property.")?;
        if spec.read_only {
            return Err("This property is read-only.".into());
        }
        spec.format.check(value)?;
        let keys = self.selected();
        if keys.is_empty() {
            return Err("Select a part.".into());
        }
        let mut before = Vec::with_capacity(keys.len());
        for key in keys {
            let old = self
                .value(key, id)
                .ok_or_else(|| format!("Property unavailable on part {key}."))?;
            (self.0.validate)(key, id, value).map_err(|reason| {
                let name = self.0.parts.row(key).map(|r| r.label).unwrap_or_default();
                format!("{name} (part {key}) — {reason}")
            })?;
            before.push((key, old));
        }
        Ok(Change {
            property: id,
            before,
            after: value,
        })
    }
    /// Validate every object before the first write. A no-op adds no undo entry.
    pub fn apply(&self, id: PropertyId, value: f64) -> Result<bool, String> {
        let change = self.preflight(id, value)?;
        let changed = change.before.iter().any(|(_, n)| *n != value);
        if changed {
            let mut m = self.0.model.borrow_mut();
            for &(key, _) in &change.before {
                m.values.insert((key, id), value);
            }
            m.undo.push(change);
            m.redo.clear();
        }
        self.sync(id, true, changed);
        Ok(changed)
    }
    pub fn reset(&self, id: PropertyId) -> Result<bool, String> {
        let result = self.apply(id, self.spec(id).ok_or("Unknown property.")?.default);
        if let Err(message) = &result
            && let Some(f) = self.field(id)
        {
            let _ = f.reject::<()>(message.clone());
        }
        result
    }
    fn sync(&self, id: PropertyId, applied: bool, changed: bool) {
        self.0.model.borrow_mut().pending = None;
        let selection = self.selected();
        for ((keys, p), field) in self.0.fields.borrow().iter() {
            if id != *p {
                continue;
            }
            let v = match self.aggregate(keys, id) {
                PropertyValue::Uniform(n) => Some(n),
                _ => None,
            };
            let keep = (!applied || keys != &selection) && field.is_dirty();
            field.sync_number(v, keep);
        }
        if changed {
            self.0.revision.update(|r| *r += 1);
        }
    }
    pub fn undo(&self) -> bool {
        self.history(false)
    }
    pub fn redo(&self) -> bool {
        self.history(true)
    }
    fn history(&self, redo: bool) -> bool {
        let mut m = self.0.model.borrow_mut();
        let Some(change) = (if redo { m.redo.pop() } else { m.undo.pop() }) else {
            return false;
        };
        let id = change.property;
        for &(key, old) in &change.before {
            m.values
                .insert((key, id), if redo { change.after } else { old });
        }
        if redo {
            m.undo.push(change)
        } else {
            m.redo.push(change)
        }
        drop(m);
        self.sync(id, false, true);
        true
    }
    /// Send this immutable request to the worker. Complete it on the UI thread.
    pub fn request_validation(&self, id: PropertyId) -> Result<ValidationRequest, String> {
        static SERIAL: AtomicU64 = AtomicU64::new(1);
        let field = self.field(id).ok_or("No editable value.")?;
        if !field.is_dirty() {
            return Err("Enter a new value.".into());
        }
        let value = self.spec(id).unwrap().format.parse(&field.draft())?;
        let request = ValidationRequest {
            property: id,
            parts: self.selected(),
            value,
            revision: self.revision(),
            selection: self.0.parts.selection_generation(),
            serial: SERIAL.fetch_add(1, Ordering::Relaxed),
        };
        self.0.model.borrow_mut().pending = Some(request.clone());
        Ok(request)
    }
    pub fn finish_validation(
        &self,
        request: ValidationRequest,
        result: Result<(), String>,
    ) -> ValidationOutcome {
        if self.0.model.borrow().pending.as_ref() != Some(&request) {
            return ValidationOutcome::Stale;
        }
        self.0.model.borrow_mut().pending = None;
        if request.selection != self.0.parts.selection_generation()
            || request.revision != self.revision()
            || request.parts != self.selected()
        {
            return ValidationOutcome::Stale;
        }
        let Some(field) = self.field(request.property) else {
            return ValidationOutcome::Stale;
        };
        if let Err(reason) = result {
            let _ = field.reject::<()>(reason);
            return ValidationOutcome::Rejected;
        }
        if field.apply_number(request.value).is_ok() {
            ValidationOutcome::Applied
        } else {
            ValidationOutcome::Rejected
        }
    }

    pub fn label_width(&self) -> f32 {
        self.0.width.get()
    }
    pub fn set_label_width(&self, percent: f32) {
        if percent.is_finite() {
            self.0.width.set(percent.clamp(20., 65.));
        }
    }
    fn visible(&self) -> Vec<PropertyId> {
        let collapsed = self.0.collapsed.borrow();
        self.0
            .specs
            .borrow()
            .iter()
            .filter(|s| !collapsed.contains(&s.category))
            .map(|s| s.id)
            .collect()
    }
    pub fn expanded(&self, category: &str) -> bool {
        self.0.layout.get();
        !self.0.collapsed.borrow().contains(category)
    }
    pub fn toggle(&self, category: &str) {
        let mut collapsed = self.0.collapsed.borrow_mut();
        if !collapsed.remove(category) {
            collapsed.insert(category.into());
        }
        self.0.start.set(0);
        self.0.layout.update(|n| *n += 1);
    }
    pub fn page(&self) -> (usize, usize) {
        self.0.layout.get();
        (
            self.0.start.get() / self.0.page_size + 1,
            self.visible().len().div_ceil(self.0.page_size).max(1),
        )
    }
    pub fn set_page(&self, page: usize) {
        let page = page.clamp(1, self.page().1);
        if page != self.page().0 {
            self.0.start.set((page - 1) * self.0.page_size);
            self.0.layout.update(|n| *n += 1);
        }
    }
    pub fn rows(&self) -> Vec<PropertyRow> {
        let version = self.0.layout.get();
        let keys = self.selected();
        let start = self.0.start.get();
        let mut i = 0;
        let mut rows = vec![];
        let mut seen = HashSet::new();
        for s in self.0.specs.borrow().iter() {
            let open = !self.0.collapsed.borrow().contains(&s.category);
            if !open {
                if start == 0 && seen.insert(s.category.clone()) {
                    rows.push(PropertyRow::Category(s.category.clone()));
                }
                continue;
            }
            if i >= start && i < start.saturating_add(self.0.page_size) {
                if seen.insert(s.category.clone()) {
                    rows.push(PropertyRow::Category(s.category.clone()));
                }
                rows.push(PropertyRow::Field(s.id, keys.clone(), version));
            }
            i += 1;
        }
        rows
    }
}
