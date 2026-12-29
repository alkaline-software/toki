//! What is on each day, found once and kept until the events or the
//! reminders change. The month asks for forty-two days at every frame and
//! the year for each of its own as it turns; looked for in the whole list
//! each time, five thousand events were gone through as often.

use std::collections::HashMap;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::agenda::{on_day_of, Event, Item, Reminder};
use crate::day::Day;

/// A list that says when it may have changed: any way to it that could
/// change it gives it a new number, so nothing kept from it has to be let
/// go by hand.
#[derive(Debug)]
pub struct Watched<T> {
    list: Vec<T>,
    change: u64,
}

impl<T> Default for Watched<T> {
    fn default() -> Self {
        Self { list: Vec::new(), change: 0 }
    }
}

impl<T> Watched<T> {
    /// The number of its last change: what is worked out from the list holds
    /// while this is the same.
    pub fn change(&self) -> u64 {
        self.change
    }
}

impl<T> Deref for Watched<T> {
    type Target = Vec<T>;

    fn deref(&self) -> &Vec<T> {
        &self.list
    }
}

impl<T> DerefMut for Watched<T> {
    fn deref_mut(&mut self) -> &mut Vec<T> {
        // One count for every list, so two swapped are told apart.
        static CHANGES: AtomicU64 = AtomicU64::new(0);
        self.change = CHANGES.fetch_add(1, Ordering::Relaxed) + 1;
        &mut self.list
    }
}

/// An event of more days than this is not put on each of them.
const LONG: i32 = 62;

/// Which events and reminders each day has, by their places in the lists.
#[derive(Debug, Default)]
pub struct ByDay {
    made_of: Option<(u64, u64)>,
    events: HashMap<Day, Vec<usize>>,
    reminders: HashMap<Day, Vec<usize>>,
    /// Those of more than `LONG` days, looked at for every day.
    long: Vec<usize>,
    /// Every event of more than a day, in order.
    several: Vec<usize>,
}

impl ByDay {
    fn keep(&mut self, events: &Watched<Event>, reminders: &Watched<Reminder>) {
        let of = Some((events.change, reminders.change));
        if self.made_of == of {
            return;
        }
        *self = Self { made_of: of, ..Self::default() };
        for (n, e) in events.iter().enumerate() {
            let (first, last) = (e.from.day, e.last_day());
            if first != last {
                self.several.push(n);
            }
            if last.number() - first.number() > LONG {
                self.long.push(n);
                continue;
            }
            for day in first.number()..=last.number() {
                self.events.entry(Day::from_number(day)).or_default().push(n);
            }
        }
        for (n, r) in reminders.iter().enumerate() {
            if let Some(due) = r.due {
                self.reminders.entry(due.on()).or_default().push(n);
            }
        }
    }

    /// What `agenda::on_day` finds in the whole lists.
    pub fn on<'a>(&mut self, events: &'a Watched<Event>, reminders: &'a Watched<Reminder>, day: Day) -> Vec<Item<'a>> {
        self.keep(events, reminders);
        let mut on: Vec<usize> = self.events.get(&day).cloned().unwrap_or_default();
        if !self.long.is_empty() {
            on.extend(&self.long);
            on.sort_unstable();
        }
        let due = self.reminders.get(&day).map_or(&[][..], |r| r);
        on_day_of(on.into_iter().map(|n| &events[n]), due.iter().map(|n| &reminders[*n]), day)
    }

    /// The events of more than a day that touch the days from one to
    /// another.
    pub fn several<'a>(&mut self, events: &'a Watched<Event>, reminders: &Watched<Reminder>, first: Day, last: Day) -> Vec<&'a Event> {
        self.keep(events, reminders);
        self.several.iter().map(|n| &events[*n]).filter(|e| e.from.day <= last && e.last_day() >= first).collect()
    }
}
