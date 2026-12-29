//! Events put in and taken out: a calendar file chosen in the file browser,
//! an event or a whole calendar written as one, and an event copied, pasted
//! on another day, and duplicated. What comes in by a file goes the way of
//! one pressed in the Finder (`arrive.rs`): nothing is written before the
//! person says so.
//!
//! A copied event is its words to every other app and the event itself, as a
//! calendar file, to Toki, which pastes it on the day chosen, at its hour and
//! in its calendar.

use std::collections::{HashMap, HashSet};

use gpui::*;
use serde::{Deserialize, Serialize};

use toki_core::agenda::{Event, Moment};
use toki_core::day::Day;
use toki_core::ics::{self, Clock, Incoming, When, Zone};

use crate::arrive::{draft_of, Arrived};
use crate::card::named;
use crate::edit::{Draft, Target};
use crate::i18n::{t, tf};
use crate::toki::{event_key, row_key, Toki};

/// What goes with a copied event's words, for Toki alone.
#[derive(Serialize, Deserialize)]
struct Copied {
    toki: String,
    calendar: String,
}

/// How far back and on a calendar taken out whole is read, in years.
const YEARS: (i32, i32) = (20, 10);

/// An event as a file has one: its hours on the clocks of its own zone.
fn outgoing(e: &Event) -> Incoming {
    let when = |at: f64, shown: Moment| match &e.zone {
        _ if e.all_day => When { at: Moment { minute: 0, ..shown }, clock: Clock::Floating, whole_day: true },
        None => When { at: shown, clock: Clock::Floating, whole_day: false },
        Some(z) if matches!(z.as_str(), "GMT" | "UTC" | "Etc/UTC") => When { at: crate::sys::moment_in(at, "UTC"), clock: Clock::Utc, whole_day: false },
        Some(z) => When { at: crate::sys::moment_in(at, z), clock: Clock::Zone(z.clone()), whole_day: false },
    };
    Incoming {
        uid: format!("{}@toki", e.id),
        title: e.title.clone(),
        from: when(e.start, e.from),
        to: if e.all_day { When { at: Moment { day: e.last_day(), minute: 0 }, clock: Clock::Floating, whole_day: true } } else { when(e.end, e.to) },
        location: e.location.clone().unwrap_or_default(),
        notes: e.notes.clone().unwrap_or_default(),
        url: e.url.clone().unwrap_or_default(),
        rule: e.rule.clone(),
        skips: Vec::new(),
        alerts: e.alerts.clone(),
        instead_of: None,
        cancelled: e.canceled,
    }
}

/// A calendar's events as a file has them: one that repeats once, by its
/// first time, with the times it does not happen at, and a time of it that
/// was changed after it.
fn whole(events: &[Event]) -> Vec<Incoming> {
    let mut series: HashMap<&str, Vec<&Event>> = HashMap::new();
    let mut out = Vec::new();
    for e in events {
        if e.rule.is_some() || e.instead_of.is_some() {
            series.entry(e.id.as_str()).or_default().push(e);
        } else {
            out.push(outgoing(e));
        }
    }
    for times in series.into_values() {
        let (apart, along): (Vec<&Event>, Vec<&Event>) = times.into_iter().partition(|e| e.instead_of.is_some());
        let Some(first) = along.iter().min_by(|a, b| a.start.total_cmp(&b.start)) else {
            out.extend(apart.into_iter().map(|e| Incoming { rule: None, ..outgoing(e) }));
            continue;
        };
        let mut one = outgoing(first);
        // The days its rule falls on, less those it is there on: only where
        // the rule is one worked out here the same as the system has it.
        let at = |s: f64| Moment { day: crate::sys::moment(s).day, minute: first.from.minute };
        let there: HashSet<Day> = along.iter().map(|e| e.from.day).chain(apart.iter().filter_map(|e| e.instead_of).map(|s| at(s).day)).collect();
        let upto = there.iter().max().copied().unwrap_or(first.from.day);
        let falls: Vec<Day> = first.rule.as_ref().map(|r| r.days_from(first.from.day, upto)).unwrap_or_default();
        if there.iter().all(|d| falls.contains(d)) {
            let shift = |day: Day| {
                let shown = Moment { day, minute: first.from.minute };
                outgoing(&Event { start: if first.all_day { crate::sys::begins(day) } else { crate::sys::at(shown) }, from: shown, ..(*first).clone() }).from
            };
            one.skips = falls.into_iter().filter(|d| !there.contains(d)).map(shift).collect();
        }
        out.push(one);
        for e in apart {
            let was = e.instead_of.unwrap_or(e.start);
            let of = outgoing(&Event { start: was, from: crate::sys::moment(was), all_day: first.all_day, zone: first.zone.clone(), ..e.clone() }).from;
            out.push(Incoming { rule: None, instead_of: Some(of), ..outgoing(e) });
        }
    }
    out.sort_by_key(|e| (e.from.at, e.instead_of.is_some()));
    out
}

/// The zones the events are told by, each with its clocks in the year of the
/// first of them that is.
fn zones(events: &[Incoming]) -> Vec<Zone> {
    let mut seen: Vec<Zone> = Vec::new();
    for w in events.iter().flat_map(|e| [&e.from, &e.to]) {
        if let Clock::Zone(z) = &w.clock {
            if !seen.iter().any(|s| s.name == *z) {
                seen.push(crate::sys::zone_clocks(z, w.at.day.year));
            }
        }
    }
    seen
}

fn file(name: Option<&str>, events: &[Incoming]) -> String {
    ics::write(name, events, &zones(events), crate::sys::moment_in(crate::sys::now(), "UTC"))
}

/// A name a file can have.
fn file_name(title: &str) -> String {
    let clean: String = title.chars().map(|c| if matches!(c, '/' | '\\' | ':') || c.is_control() { ' ' } else { c }).collect();
    let clean: String = clean.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect();
    format!("{}.ics", clean.trim_start_matches('.').trim())
}

impl Toki {
    /// The thing whose details are open: what a key does is done to it.
    fn open_thing(&self) -> Option<String> {
        self.detail.as_ref().filter(|_| !self.detail_editing).map(|d| d.key.clone())
    }

    /// Calendar files chosen, and what is in them shown.
    pub(crate) fn import(&mut self, cx: &mut Context<Self>) {
        let chosen = crate::browser::calendars(cx);
        cx.spawn(async move |this, cx| {
            let Some(files) = chosen.await else { return };
            let _ = this.update(cx, |this, cx| this.arrive(files.into_iter().map(|f| f.to_string_lossy().into_owned()).collect(), cx));
        })
        .detach();
    }

    /// The event whose details are open written as a calendar file.
    pub(crate) fn export_open(&mut self, cx: &mut Context<Self>) {
        match self.open_thing() {
            Some(key) => self.export_event(&key, cx),
            None => {
                // With none open, the calendar chosen in the sidebar.
                if let Some(id) = self.main.calendar.clone().or_else(|| self.calendars.first().map(|c| c.id.clone())) {
                    self.export_calendar(id, cx);
                }
            }
        }
    }

    pub(crate) fn export_event(&mut self, key: &str, cx: &mut Context<Self>) {
        let Some(e) = self.events.iter().find(|e| event_key(e) == key) else { return };
        let (name, text) = (file_name(&named(e.title.clone())), file(None, &[outgoing(e)]));
        self.put_out(name, Task::ready(Some(text)), cx);
    }

    /// A calendar written whole.
    pub(crate) fn export_calendar(&mut self, id: String, cx: &mut Context<Self>) {
        let Some(title) = self.source(&id).map(|s| s.title.clone()) else { return };
        let today = self.today;
        let (from, to) = (Day::new(today.year - YEARS.0, 1, 1), Day::new(today.year + YEARS.1, 12, 31));
        let found = match self.store.clone() {
            Some(store) => {
                let asked = store.ask(move |held| held.events_of(&id, from, to));
                cx.background_spawn(async move { asked.await.ok() })
            }
            None => Task::ready(Some(self.events.iter().filter(|e| e.source == id).cloned().collect())),
        };
        let name = title.clone();
        let text = cx.background_spawn(async move {
            let events: Vec<Event> = found.await?;
            Some(file(Some(&name), &whole(&events)))
        });
        self.put_out(file_name(&title), text, cx);
    }

    /// A place asked for, and the file written there.
    fn put_out(&mut self, name: String, text: Task<Option<String>>, cx: &mut Context<Self>) {
        self.leave_detail(cx);
        let chosen = crate::browser::save_calendar(&name, cx);
        cx.spawn(async move |this, cx| {
            let Some(to) = chosen.await else { return };
            let name = to.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let done = match text.await {
                Some(text) => cx.background_spawn(async move { toki_core::paths::write_atomic(&to, text.as_bytes()).map_err(|e| e.to_string()) }).await,
                None => Err(t("The calendar did not answer.").to_string()),
            };
            let _ = this.update(cx, |this, cx| {
                match done {
                    Ok(()) => this.say_quietly(tf("“{name}” is written.", &[("name", &name)])),
                    Err(why) => this.say(tf("“{name}” could not be written: {why}", &[("name", &name), ("why", &why)])),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The thing whose details are open, or the row a menu is on, to the
    /// clipboard: its words, and with them the event.
    pub(crate) fn copy_thing(&mut self, key: Option<String>, cx: &mut Context<Self>) -> bool {
        let Some(key) = key.or_else(|| self.open_thing()) else { return false };
        let Some(text) = self.row_words(&key) else { return false };
        let event = self.events.iter().find(|e| event_key(e) == key).and_then(|e| {
            let one = Incoming { rule: None, ..outgoing(e) };
            serde_json::to_string(&Copied { toki: file(None, &[one]), calendar: e.source.clone() }).ok()
        });
        cx.write_to_clipboard(match event {
            Some(event) => ClipboardItem::new_string_with_metadata(text, event),
            None => ClipboardItem::new_string(text),
        });
        true
    }

    /// What is on the clipboard put on a day: an event copied here at its
    /// hour, in its calendar; a calendar file, or the words of one, shown
    /// first.
    pub(crate) fn paste_on(&mut self, day: Day, cx: &mut Context<Self>) {
        let Some(item) = cx.read_from_clipboard() else { return };
        for entry in item.entries() {
            match entry {
                ClipboardEntry::String(s) => {
                    let ours = s.metadata_json::<Copied>();
                    let events = ics::read(ours.as_ref().map_or(s.text(), |c| &c.toki));
                    let Some(first) = events.first().map(|e| crate::sys::moment(crate::sys::when_seconds(&e.from)).day) else { continue };
                    let Some(ours) = ours else {
                        self.arrived.push_back(Arrived::Events(events));
                        self.show_arrived(cx);
                        return;
                    };
                    let calendar = self.calendars.iter().find(|s| s.id == ours.calendar && s.writable).map(|s| s.id.clone()).or_else(|| self.calendar_for_new());
                    let Some(calendar) = calendar else {
                        self.say(t("There is no calendar that can be written in."));
                        cx.notify();
                        return;
                    };
                    let by = day.number() - first.number();
                    let things = events.iter().map(|e| {
                        let mut draft = draft_of(e, calendar.clone());
                        (draft.from.day, draft.to.day) = (draft.from.day.plus(by), draft.to.day.plus(by));
                        (Target::NewEvent, Draft::Event(draft))
                    }).collect();
                    self.show_next = Some(self.hand_in_main());
                    self.run_together(things, false, crate::edit::Way::Done, cx);
                    return;
                }
                ClipboardEntry::ExternalPaths(paths) => {
                    let files: Vec<String> = paths.paths().iter().filter(|p| p.file_name().is_some_and(|n| crate::browser::is_calendar(&n.to_string_lossy()))).map(|p| p.to_string_lossy().into_owned()).collect();
                    if !files.is_empty() {
                        return self.arrive(files, cx);
                    }
                }
                _ => {}
            }
        }
    }

    /// The same again, beside it: one time of a repeating event, by itself.
    pub(crate) fn duplicate(&mut self, key: Option<String>, cx: &mut Context<Self>) {
        let Some(key) = key.or_else(|| self.open_thing()) else { return };
        let made = if let Some(e) = self.events.iter().find(|e| event_key(e) == key) {
            let mut d = crate::sys::event_draft(e);
            d.repeat = None;
            if self.source(&d.calendar).is_some_and(|s| !s.writable) {
                let Some(calendar) = self.calendar_for_new() else { return };
                d.calendar = calendar;
            }
            (Target::NewEvent, Draft::Event(d))
        } else if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
            (Target::NewReminder, Draft::Reminder(toki_core::edit::ReminderDraft { done: false, ..toki_core::edit::ReminderDraft::of(r) }))
        } else {
            return;
        };
        self.leave_detail(cx);
        self.show_next = Some(self.hand_in_main());
        self.write(made.0, None, made.1, false, cx);
    }

    /// The thing whose details are open put away, or its editor opened.
    /// Asked by ⌫, ⌦ and ⌘⌫ too, which a field with nothing left of its caret
    /// hands on: while one is open here they are its own.
    pub(crate) fn delete_open(&mut self, cx: &mut Context<Self>) {
        if self.main.search_open || self.main.renaming.is_some() || self.main.goto.is_some() {
            return;
        }
        if let Some(key) = self.open_thing() {
            self.main_anchor = self.anchor_of(&key);
            self.ask_delete(key, cx);
            self.main_anchor = None;
        }
    }

    pub(crate) fn edit_open(&mut self, cx: &mut Context<Self>) {
        if let Some(key) = self.open_thing() {
            self.edit_in_place(key, None, cx);
        }
    }

    /// The place in the main window a thing's details hang beside.
    fn anchor_of(&self, key: &str) -> Option<String> {
        self.main.window.filter(|_| !self.is_open())?;
        let day = self.events.iter().find(|e| event_key(e) == key).map(|e| e.from.day).or_else(|| self.reminders.iter().find(|r| row_key(r) == key).and_then(|r| r.due).map(|d| d.on()));
        Some(self.place_of(key, day))
    }

    /// An invitation answered: the system lets no other app do it ("EventKit
    /// cannot add participants to an event nor change participant
    /// information", its documentation of `EKParticipant`), so its own
    /// Calendar is opened on the event.
    pub(crate) fn answer_in_calendar(e: &Event) {
        let at = crate::sys::moment_in(e.start, "UTC");
        let when = if e.rule.is_some() { format!("{:04}{:02}{:02}T{:02}{:02}00Z/", at.day.year, at.day.month, at.day.day, at.minute / 60, at.minute % 60) } else { String::new() };
        crate::sys::open(&format!("ical://ekevent/{when}{}?method=show&options=more", e.id));
    }
}

#[cfg(test)]
mod tests {
    // By name: gpui's own `test` would come with the rest.
    use super::{draft_of, file, file_name, ics, outgoing, whole, Day, Event, Moment};
    use toki_core::agenda::Every;
    use toki_core::ics::Rule;

    fn event(id: &str, day: Day, rule: Option<Rule>) -> Event {
        let (from, to) = (Moment { day, minute: 600 }, Moment { day, minute: 660 });
        Event { id: id.into(), source: "c".into(), title: "Yoga, late".into(), location: None, notes: None, url: None, all_day: false, start: crate::sys::at(from), end: crate::sys::at(to), from, to, rule, instead_of: None, canceled: false, on_map: false, alerts: vec![10], fixed: false, zone: None, invite: None, people: Vec::new(), meeting: None }
    }

    #[test]
    fn an_event_taken_out_comes_back_in_as_it_was() {
        let e = event("a", Day::new(2027, 1, 4), Some(Rule { days: vec![(0, 1), (0, 3)], ..Rule::plain(Every::Week, 1) }));
        let read = ics::read(&file(None, &[outgoing(&e)]));
        let d = draft_of(&read[0], "c".into());
        assert_eq!(d, crate::sys::event_draft(&e));
    }

    #[test]
    fn a_calendar_taken_out_whole_has_a_repeating_event_once() {
        let weekly = Rule::plain(Every::Week, 1);
        let day = |n| Day::new(2027, 1, 4).plus(7 * n);
        // Six weeks: the third put away, the fourth moved a day on.
        let mut all: Vec<Event> = [0, 1, 4, 5].map(|n| event("a", day(n), Some(weekly.clone()))).to_vec();
        all.push(Event { instead_of: Some(event("a", day(3), None).start), ..event("a", day(3).plus(1), Some(weekly.clone())) });
        all.push(event("b", day(2), None));
        let out = whole(&all);
        assert_eq!(out.len(), 3);
        assert_eq!((out[0].rule.clone(), out[0].skips.iter().map(|s| s.at.day).collect::<Vec<_>>()), (Some(weekly), vec![day(2)]));
        let moved = out.iter().find(|e| e.instead_of.is_some()).unwrap();
        assert_eq!((moved.instead_of.as_ref().unwrap().at.day, moved.from.at.day, moved.rule.is_none()), (day(3), day(3).plus(1), true));
    }

    #[test]
    fn a_name_is_one_a_file_can_have() {
        assert_eq!(file_name("Q1/Q2: plan\n"), "Q1 Q2 plan.ics");
        assert_eq!(file_name("..hidden"), "hidden.ics");
    }
}
