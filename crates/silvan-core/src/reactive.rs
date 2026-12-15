use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::{Rc, Weak},
};

use crate::{Document, KeyConflict};
use silvan_schema::NodeId;

// The document owns live effects. Neither a signal nor a pending update prolongs a mount.
type Subscribers = RefCell<Vec<Weak<Effect>>>;
pub(crate) type Queue = RefCell<VecDeque<Weak<Effect>>>;
thread_local! {
    static ACTIVE: RefCell<Option<Rc<Effect>>> = const { RefCell::new(None) };
}

/// UI-thread reactive state. Clones refer to the same value.
pub struct Signal<T>(Rc<State<T>>);
struct State<T> {
    value: RefCell<T>,
    subscribers: Rc<Subscribers>,
}

pub fn signal<T>(value: T) -> Signal<T> {
    Signal(Rc::new(State {
        value: RefCell::new(value),
        subscribers: Rc::default(),
    }))
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T> Signal<T> {
    /// Reading inside a value binding subscribes that binding until its next evaluation.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        ACTIVE.with_borrow(|active| {
            if let Some(effect) = active {
                effect.subscribe(&self.0.subscribers);
            }
        });
        self.0.value.borrow().clone()
    }

    pub fn set(&self, value: T) {
        self.update(|v| *v = value);
    }

    pub fn update(&self, update: impl FnOnce(&mut T)) {
        update(&mut self.0.value.borrow_mut());
        for effect in self.0.subscribers.borrow().iter().filter_map(Weak::upgrade) {
            effect.enqueue();
        }
    }
}

pub(crate) type Update = Box<dyn FnMut(&mut Document, NodeId) -> Result<bool, KeyConflict>>;

pub(crate) struct Effect {
    pub node: NodeId,
    update: RefCell<Update>,
    dependencies: RefCell<Vec<Weak<Subscribers>>>,
    queue: Weak<Queue>,
    queued: Cell<bool>,
}

impl Effect {
    pub fn new(node: NodeId, update: Update, queue: &Rc<Queue>) -> Rc<Self> {
        Rc::new(Self {
            node,
            update: RefCell::new(update),
            dependencies: RefCell::default(),
            queue: Rc::downgrade(queue),
            queued: Cell::new(false),
        })
    }

    fn subscribe(self: &Rc<Self>, subscribers: &Rc<Subscribers>) {
        let mut deps = self.dependencies.borrow_mut();
        let source = Rc::downgrade(subscribers);
        if !deps.iter().any(|dep| dep.ptr_eq(&source)) {
            subscribers.borrow_mut().push(Rc::downgrade(self));
            deps.push(source);
        }
    }

    fn disconnect(&self) {
        for subscribers in self
            .dependencies
            .borrow_mut()
            .drain(..)
            .filter_map(|dep| dep.upgrade())
        {
            subscribers
                .borrow_mut()
                .retain(|effect| !std::ptr::eq(effect.as_ptr(), self));
        }
    }

    fn enqueue(self: &Rc<Self>) {
        if !self.queued.replace(true)
            && let Some(queue) = self.queue.upgrade()
        {
            queue.borrow_mut().push_back(Rc::downgrade(self));
        }
    }

    pub fn evaluate(self: &Rc<Self>, document: &mut Document) -> Result<bool, KeyConflict> {
        self.queued.set(false);
        self.disconnect();
        let scope = ActiveScope(ACTIVE.replace(Some(self.clone())));
        let outcome = (self.update.borrow_mut())(document, self.node);
        // A rejected staged child is about to lose all subscriptions. Let the
        // enclosing slot retry when just the child's invalid source is repaired.
        if outcome.is_err()
            && let Some(parent) = &scope.0
            && parent.queue.ptr_eq(&self.queue)
        {
            for source in self.dependencies.borrow().iter().filter_map(Weak::upgrade) {
                parent.subscribe(&source);
            }
        }
        outcome
    }
}

impl Drop for Effect {
    fn drop(&mut self) {
        self.disconnect();
    }
}

struct ActiveScope(Option<Rc<Effect>>);

// A new child's construction is independent of the enclosing slot's condition or keys.
pub(crate) fn untracked<T>(f: impl FnOnce() -> T) -> T {
    let _scope = ActiveScope(ACTIVE.take());
    f()
}
impl Drop for ActiveScope {
    fn drop(&mut self) {
        ACTIVE.set(self.0.take());
    }
}
