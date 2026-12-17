use std::{
    cell::{Cell, RefCell},
    collections::VecDeque,
    rc::{Rc, Weak},
};

use crate::{Document, KeyConflict};
use silvan_schema::{NodeId, profile::Counter};
use slotmap::{DefaultKey, SlotMap};

// The document owns live effects. Neither a signal nor a pending update prolongs a mount.
type Subscribers = RefCell<Subscriptions>;

// Reusing a vacant slot must not change dispatch order. Link live slots in
// subscription order and keep the generational removal key on the effect.
#[derive(Default)]
struct Subscriptions {
    slots: SlotMap<DefaultKey, Link>,
    first: Option<DefaultKey>,
    last: Option<DefaultKey>,
}
struct Link {
    effect: Weak<Effect>,
    previous: Option<DefaultKey>,
    next: Option<DefaultKey>,
}
impl Subscriptions {
    fn append(&mut self, effect: &Rc<Effect>) -> DefaultKey {
        let key = self.slots.insert(Link {
            effect: Rc::downgrade(effect),
            previous: self.last,
            next: None,
        });
        Counter::DependencyAdds.at(effect.node, 1);
        if let Some(last) = self.last.replace(key) {
            self.slots[last].next = Some(key);
            Counter::DependencyInspections.at(effect.node, 1);
        } else {
            self.first = Some(key);
        }
        key
    }

    fn remove(&mut self, key: DefaultKey, id: NodeId) {
        let link = self.slots.remove(key).expect("live subscription");
        Counter::DependencyRemovals.at(id, 1);
        Counter::DependencyInspections.at(
            id,
            1 + u64::from(link.previous.is_some()) + u64::from(link.next.is_some()),
        );
        if let Some(previous) = link.previous {
            self.slots[previous].next = link.next;
        } else {
            self.first = link.next;
        }
        if let Some(next) = link.next {
            self.slots[next].previous = link.previous;
        } else {
            self.last = link.previous;
        }
    }
}

struct Dependency {
    source: Weak<Subscribers>,
    key: DefaultKey,
}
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
        let subscriptions = self.0.subscribers.borrow();
        let mut next = subscriptions.first;
        while let Some(key) = next {
            let link = &subscriptions.slots[key];
            next = link.next;
            if let Some(effect) = link.effect.upgrade() {
                Counter::DependencyInspections.at(effect.node, 1);
                effect.enqueue();
            }
        }
    }
}

pub(crate) type Update = Box<dyn FnMut(&mut Document, NodeId) -> Result<bool, KeyConflict>>;

pub(crate) struct Effect {
    pub node: NodeId,
    update: RefCell<Update>,
    dependencies: RefCell<Vec<Dependency>>,
    queue: Weak<Queue>,
    queued: Cell<bool>,
}

impl Effect {
    #[cfg(feature = "devtools")]
    pub(crate) fn subscriptions(&self) -> usize {
        self.dependencies.borrow().len()
    }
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
        for dep in deps.iter() {
            Counter::DependencyInspections.at(self.node, 1);
            if dep.source.ptr_eq(&source) {
                return;
            }
        }
        let key = subscribers.borrow_mut().append(self);
        deps.push(Dependency { source, key });
    }

    fn disconnect(&self) {
        Counter::EffectCleanupNs.measure(self.node, || {
            for dep in self.dependencies.borrow_mut().drain(..) {
                Counter::DependencyInspections.at(self.node, 1);
                if let Some(subscribers) = dep.source.upgrade() {
                    subscribers.borrow_mut().remove(dep.key, self.node);
                }
            }
        });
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
        Counter::EffectEvaluations.at(self.node, 1);
        self.disconnect();
        let scope = ActiveScope(ACTIVE.replace(Some(self.clone())));
        let outcome = (self.update.borrow_mut())(document, self.node);
        // A rejected staged child is about to lose all subscriptions. Let the
        // enclosing slot retry when just the child's invalid source is repaired.
        if outcome.is_err()
            && let Some(parent) = &scope.0
            && parent.queue.ptr_eq(&self.queue)
        {
            for dep in self.dependencies.borrow().iter() {
                Counter::DependencyInspections.at(self.node, 1);
                if let Some(source) = dep.source.upgrade() {
                    parent.subscribe(&source);
                }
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
