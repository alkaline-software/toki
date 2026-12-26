//! Where the system has no calendar Toki reads: the same names, holding
//! nothing (`store.rs` has the Mac's).

use futures::channel::oneshot;
use toki_core::agenda::{Access, Event, Reminder, Source};
use toki_core::edit::{EventDraft, ReminderDraft};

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

    pub fn search(&self, _words: &[String], _start: f64, _end: f64, _hidden: &[String]) -> Vec<Event> {
        Vec::new()
    }

    pub fn events_of(&self, _id: &str, _from: toki_core::day::Day, _to: toki_core::day::Day) -> Vec<Event> {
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

    pub fn skip(&self, _id: &str) -> Result<(), String> {
        Err("not on this system".into())
    }

    pub fn unskip(&self, _id: &str) -> Result<(), String> {
        Err("not on this system".into())
    }

    pub fn defaults(&self) -> (Option<String>, Option<String>) {
        (None, None)
    }

    pub fn save_event(&self, _at: Option<(String, f64)>, _was: Option<EventDraft>, _draft: EventDraft, _future: bool) -> Result<(String, f64), String> {
        Err("not on this system".into())
    }

    pub fn remove_event(&self, _id: &str, _start: f64, _future: bool) -> Result<(), String> {
        Err("not on this system".into())
    }

    pub fn save_reminder(&self, _id: Option<String>, _was: Option<ReminderDraft>, _draft: ReminderDraft) -> Result<String, String> {
        Err("not on this system".into())
    }

    pub fn remove_reminder(&self, _id: &str) -> Result<(), String> {
        Err("not on this system".into())
    }
}

impl Held {
    pub fn accounts(&self, _kind: Kind) -> Vec<(String, String)> {
        Vec::new()
    }

    pub fn new_source(&self, _kind: Kind, _account: &str, _title: &str, _color: [f32; 3]) -> Result<String, String> {
        Err("not on this system".into())
    }

    pub fn subscribe(&self, _url: &str, _title: &str, _color: [f32; 3]) -> Result<String, String> {
        Err("not on this system".into())
    }

    pub fn change_source(&self, _id: &str, _change: toki_core::agenda::SourceChange) -> Result<(), String> {
        Err("not on this system".into())
    }

    pub fn remove_source(&self, _id: &str) -> Result<(), String> {
        Err("not on this system".into())
    }
}
