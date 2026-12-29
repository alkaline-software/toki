//! Made-up days written in, in the system's place: a script's copy has no
//! store (`TOKI_GO=sample`), and what the person does with an event is tried
//! on these, with nothing of the person's calendar near. They do what the
//! system does: a repeating event has a time on every day its rule falls on,
//! one of them changed stands by itself, and a change from one on parts the
//! rest from those before it.

use toki_core::agenda::{Event, Moment, Reminder};
use toki_core::edit::{later, EventDraft, EventZone};

use crate::edit::{Draft, Job, Target};
use crate::toki::Toki;

/// How far a repeating event is followed, in days: past anything looked at.
const FAR: i32 = 800;

impl Toki {
    fn made_id(&mut self) -> String {
        self.made += 1;
        format!("made-{}", self.made)
    }

    /// What the store would do with a write; where what was written is now.
    pub(crate) fn write_here(&mut self, job: Job, future: bool) -> Result<Option<Target>, String> {
        match job {
            Job::Save { at, draft: Draft::Event(d), .. } => {
                let times = times(&d);
                let (start, repeats) = (times[0].start, d.repeat.is_some());
                let id = match &at {
                    Target::Event { id, start: was, repeats: true } if !future => {
                        // One of its times by itself: where it stood in the
                        // others' row is kept.
                        self.events.retain(|e| !(e.id == *id && e.start == *was));
                        self.events.push(Event { id: id.clone(), instead_of: Some(*was), ..times[0].clone() });
                        self.in_hours();
                        return Ok(Some(Target::Event { id: id.clone(), start, repeats }));
                    }
                    Target::Event { id, start: was, repeats: true } => {
                        let first = !self.events.iter().any(|e| e.id == *id && e.start < *was);
                        self.events.retain(|e| !(e.id == *id && e.start >= *was));
                        if first { id.clone() } else { self.made_id() }
                    }
                    Target::Event { id, start: was, .. } => {
                        self.events.retain(|e| !(e.id == *id && e.start == *was));
                        id.clone()
                    }
                    _ => self.made_id(),
                };
                self.events.extend(times.into_iter().map(|e| Event { id: id.clone(), ..e }));
                self.in_hours();
                Ok(Some(Target::Event { id, start, repeats }))
            }
            Job::Save { at, draft: Draft::Reminder(d), .. } => {
                let id = match &at {
                    Target::Reminder { id } => id.clone(),
                    _ => self.made_id(),
                };
                let some = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
                let r = Reminder { id: id.clone(), source: d.list.clone(), title: d.title.clone(), notes: some(&d.notes), url: some(&d.url), priority: d.priority, due: d.due, rule: d.repeat.clone(), alert: d.alert, done: d.done, done_at: d.done.then(crate::sys::now) };
                match self.reminders.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = Reminder { done: x.done, done_at: x.done_at, ..r },
                    None => self.reminders.push(r),
                }
                Ok(Some(Target::Reminder { id }))
            }
            Job::Remove { at: Target::Event { id, start, .. } } => {
                self.events.retain(|e| !(e.id == id && (e.start == start || future && e.start > start)));
                Ok(None)
            }
            Job::Remove { at: Target::Reminder { id } } => {
                self.reminders.retain(|r| r.id != id);
                Ok(None)
            }
            Job::Remove { .. } => Ok(None),
        }
    }

    fn in_hours(&mut self) {
        self.events.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.total_cmp(&b.start)));
    }
}

/// An event as its draft has it, on each day it falls on, with no identifier
/// yet.
fn times(d: &EventDraft) -> Vec<Event> {
    let days = d.repeat.as_ref().map_or_else(|| vec![d.from.day], |r| r.days_from(d.from.day, d.from.day.plus(FAR)));
    let long = d.to.day.number() - d.from.day.number();
    let some = |s: &str| Some(s.to_string()).filter(|s| !s.is_empty());
    let seconds = |m: Moment| if d.all_day { crate::sys::begins(m.day) } else { crate::sys::draft_seconds(m, &d.zone) };
    let zone = match &d.zone {
        EventZone::In(z) => Some(z.clone()),
        EventZone::Shown => Some(crate::sys::shown_zone()),
        EventZone::Floating => None,
    };
    days.into_iter()
        .map(|day| {
            let to = Moment { day: day.plus(long), minute: d.to.minute };
            let (start, end) = (seconds(Moment { day, ..d.from }), seconds(if d.all_day { later(Moment { minute: 0, ..to }, 1440) } else { to }));
            let mut e = Event { id: String::new(), source: d.calendar.clone(), title: d.title.clone(), location: some(&d.location), notes: some(&d.notes), url: some(&d.url), all_day: d.all_day, start, end, from: crate::sys::moment(start), to: crate::sys::moment(end), rule: d.repeat.clone(), instead_of: None, canceled: false, on_map: false, alerts: d.alerts.clone(), fixed: false, zone: zone.clone(), invite: None, people: Vec::new(), meeting: None };
            e.meeting = e.find_meeting();
            e
        })
        .enumerate()
        .filter(|(n, e)| *n == 0 || !d.skips.contains(&e.start))
        .map(|(_, e)| e)
        .collect()
}
