//! Where the system has no calendar Toki reads: the same names, holding
//! nothing (`store.rs` has the Mac's).

use futures::channel::oneshot;
use toki_core::agenda::{Access, Event, Reminder, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Events,
    Reminders,
}

#[derive(Clone)]
pub struct Store;

impl Store {
    pub fn new(_changed: impl Fn() + Send + Sync + 'static) -> Self {
        Store
    }

    pub fn ask<T: Send + 'static>(&self, f: impl FnOnce(&Held) -> T + Send + 'static) -> oneshot::Receiver<T> {
        let (tx, rx) = oneshot::channel();
        let _ = tx.send(f(&Held));
        rx
    }

    pub fn request(&self, kind: Kind) -> oneshot::Receiver<Access> {
        self.ask(move |_| access(kind))
    }
}

pub fn access(_kind: Kind) -> Access {
    Access::Refused
}

pub struct Held;

impl Held {
    pub fn sources(&self, _kind: Kind) -> Vec<Source> {
        Vec::new()
    }

    pub fn events(&self, _start: f64, _end: f64, _hidden: &[String]) -> Vec<Event> {
        Vec::new()
    }

    pub fn reminders(&self, _hidden: &[String]) -> Vec<Reminder> {
        Vec::new()
    }

    pub fn complete(&self, _id: &str, _done: bool) -> Result<(), String> {
        Err("not on this system".into())
    }
}
