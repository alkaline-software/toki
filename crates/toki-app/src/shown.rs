//! What was just written, brought back by ⌘Z or found by the search is shown
//! where it is: the page or the card goes to its day, or its list, and it is
//! marked for a moment. Something saved into another month, or into a calendar
//! left out, had simply disappeared, and ⌘Z said nothing of what it did (the
//! owner's decision, December 29, 2026).
//!
//! Here too is where something new goes by default, so that it is somewhere it
//! can be seen, and which calendars are.

use std::cell::Cell;
use std::time::{Duration, Instant};

use gpui::*;

use toki_core::agenda::{home_for, Reminder, Source};
use toki_core::day::Day;

use crate::edit::{Draft, Target};
use crate::toki::{event_key, row_key, Toki};
use crate::views::Owned;
use crate::widgets::{ease_out_cubic, next_frame};

/// The mark comes, stands and goes.
const COMES: f32 = 0.18;
const STANDS: f32 = 1.4;
const GOES: f32 = 0.6;
/// One whose thing was never drawn is let go.
const UNSEEN: Duration = Duration::from_secs(8);
/// How long a thing is kept in sight while its page settles, and how long one
/// that is still being read is waited for.
const SETTLES: Duration = Duration::from_millis(420);
const WAITS: Duration = Duration::from_secs(5);

/// The thing marked, and since when it has been drawn so.
pub(crate) struct Marked {
    key: String,
    asked: Instant,
    seen: Cell<Option<Instant>>,
}

impl Marked {
    pub fn new(key: String) -> Self {
        Self { key, asked: Instant::now(), seen: Cell::default() }
    }

    /// Whether it is on its thing still, or waits for it to be drawn.
    fn stands(&self) -> bool {
        self.seen.get().map_or(self.asked.elapsed() < UNSEEN, |seen| strength(seen.elapsed().as_secs_f32()).is_some())
    }

    /// How strong the mark on a thing is now: none for another, or once it has
    /// gone. It begins as the thing is first drawn.
    fn on(&self, key: &str) -> Option<f32> {
        if self.key != key {
            return None;
        }
        let seen = self.seen.get().unwrap_or_else(|| {
            let now = Instant::now();
            self.seen.set((self.asked.elapsed() < UNSEEN).then_some(now));
            now
        });
        self.seen.get().and_then(|_| strength(seen.elapsed().as_secs_f32()))
    }
}

/// The mark's strength so many seconds after it was first seen.
fn strength(age: f32) -> Option<f32> {
    match age {
        a if a < COMES => Some(ease_out_cubic(a / COMES)),
        a if a < COMES + STANDS => Some(1.),
        a if a < COMES + STANDS + GOES => Some(1. - ease_out_cubic((a - COMES - STANDS) / GOES)),
        _ => None,
    }
}

/// A thing brought into view in its list while the page settles, and then, for
/// one found by the search, its details opened beside it.
pub(crate) struct Reveal {
    key: String,
    day: Option<Day>,
    main: bool,
    open: bool,
    asked: Instant,
}

/// A thing by what finds it on the pages.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Found {
    Event { key: String, day: Day },
    Reminder { key: String, due: Option<Day>, list: String, done: bool },
}

impl Found {
    /// What a write made of a thing: where it is now, from its draft.
    pub fn written(at: &Target, draft: &Draft) -> Option<Self> {
        match (at, draft) {
            (Target::Event { id, start, .. }, _) => Some(Found::Event { key: format!("{id}@{start}"), day: crate::sys::moment(*start).day }),
            (Target::Reminder { id }, Draft::Reminder(d)) => Some(Found::Reminder { key: d.due.map_or(id.clone(), |d| format!("{id}@{}", d.on().number())), due: d.due.map(|d| d.on()), list: d.list.clone(), done: d.done }),
            _ => None,
        }
    }

    pub fn reminder(r: &Reminder) -> Self {
        Found::Reminder { key: row_key(r), due: r.due.map(|d| d.on()), list: r.source.clone(), done: r.done }
    }

    pub fn of(thing: &Owned) -> Self {
        match thing {
            Owned::Event(e) => Found::Event { key: event_key(e), day: e.from.day },
            Owned::Reminder(r) => Self::reminder(r),
        }
    }

    pub fn key(&self) -> &str {
        match self {
            Found::Event { key, .. } | Found::Reminder { key, .. } => key,
        }
    }
}

/// How far a list is scrolled for a row to be whole in its room, its top where
/// it is taller.
fn into_view(at: Bounds<Pixels>, room: Bounds<Pixels>, edge: Pixels) -> Pixels {
    let (over, under) = (room.top() + edge - at.top(), at.bottom() - (room.bottom() - edge));
    if over > px(0.) { over } else if under > px(0.) { -under.min(-over) } else { px(0.) }
}

impl Toki {
    /// Where something new goes: the one `asked` for by name, else in the main
    /// window the calendar chosen in the sidebar (or the list shown), else the
    /// system's own, one left out of sight never by default.
    pub(crate) fn home_for_new(&self, reminder: bool, asked: Option<&str>, main: bool) -> String {
        let c = &self.cfg.calendar;
        let (sources, hidden, own, chosen): (&[Source], _, _, _) = if reminder { (&self.lists, &c.hidden_lists, self.defaults.1.as_deref(), Some(self.main.list.as_str())) } else { (&self.calendars, &c.hidden_calendars, self.defaults.0.as_deref(), self.main.calendar.as_deref()) };
        // One pressed in the sidebar is chosen by hand, shown or not.
        let named = asked.or(chosen.filter(|_| main));
        if let Some(s) = named.and_then(|id| sources.iter().find(|s| s.id == id && s.writable)) {
            return s.id.clone();
        }
        home_for(sources, hidden, &[own]).map(|s| s.id.clone()).unwrap_or_default()
    }

    /// A calendar or a list shown or left out by hand. One left out is no
    /// longer the calendar chosen, or something new would go in it unseen.
    pub(crate) fn turn_source(&mut self, events: bool, id: &str, shown: bool, cx: &mut Context<Self>) {
        let of = id.to_string();
        self.edit(move |c| if events { c.calendar.turn_calendar(&of, shown) } else { c.calendar.turn_list(&of, shown) }, true, cx);
        if events && !shown {
            self.unchoose(|chosen| chosen == id, cx);
        }
    }

    /// One calendar alone shown, and pressed again those shown before.
    pub(crate) fn show_only(&mut self, id: &str, cx: &mut Context<Self>) {
        let all: Vec<String> = self.calendars.iter().map(|s| s.id.clone()).collect();
        let of = id.to_string();
        self.edit(move |c| c.calendar.show_only(&of, &all), true, cx);
        let hidden = self.cfg.calendar.hidden_calendars.clone();
        self.unchoose(|chosen| hidden.iter().any(|h| h == chosen), cx);
    }

    fn unchoose(&mut self, gone: impl Fn(&str) -> bool, cx: &mut Context<Self>) {
        if self.main.calendar.as_deref().is_some_and(gone) {
            self.main.calendar = None;
            self.remember_main(cx);
        }
    }

    /// The calendar or list something was just put in, shown if it was left
    /// out.
    pub(crate) fn bring_in_sight(&mut self, source: &str, cx: &mut Context<Self>) {
        let c = &self.cfg.calendar;
        if c.hidden_calendars.iter().chain(&c.hidden_lists).any(|h| h == source) {
            let of = source.to_string();
            self.edit(move |c| c.calendar.bring_in_sight(&of), false, cx);
        }
    }

    /// Whether what a key just did shows in the main window: where the hand
    /// last was, or the one of the two that is open.
    pub(crate) fn hand_in_main(&self) -> bool {
        self.main.window.is_some() && (self.near_main || !self.is_open())
    }

    /// A thing shown where it is and marked for a moment.
    pub(crate) fn show_thing(&mut self, main: bool, thing: Found, open: bool, cx: &mut Context<Self>) {
        self.marked = Some(Marked::new(thing.key().to_string()));
        let key = thing.key().to_string();
        let day = match &thing {
            Found::Event { day, .. } => Some(*day),
            Found::Reminder { due, .. } => *due,
        };
        if main {
            match thing {
                Found::Reminder { due, list, done, .. } if self.main.view == "reminders" || due.is_none() || open => {
                    if !self.list_has(&self.main.list, due, &list) {
                        self.main.list = if self.lists.iter().any(|s| s.id == list) { list } else { "all".into() };
                    }
                    self.main.completed |= done;
                    self.main_show("reminders", cx);
                    self.remember_main(cx);
                }
                _ => {
                    // The year has room for a dot alone: what is to be opened is
                    // shown in the month.
                    let view = if open && self.scale() == "year" { "month" } else { self.scale() };
                    if self.main.view != view {
                        self.main_show(view, cx);
                    }
                    if let Some(day) = day {
                        self.main_choose(day, cx);
                    }
                }
            }
        } else {
            let reminder = matches!(thing, Found::Reminder { .. });
            match day {
                Some(day) if !(reminder && self.tab == "reminders") => {
                    self.show_tab("calendar", cx);
                    self.go_to_day(day, cx);
                }
                _ => self.show_tab("reminders", cx),
            }
        }
        self.reveal = Some(Reveal { key, day, main, open, asked: Instant::now() });
        cx.notify();
    }

    /// Whether the reminders' page with this list on it has a reminder.
    pub(crate) fn list_has(&self, list: &str, due: Option<Day>, source: &str) -> bool {
        match list {
            "all" => true,
            "today" => due.is_some_and(|d| d <= self.today),
            "scheduled" => due.is_some(),
            id => id == source,
        }
    }

    /// The day something was on, once it is there no more.
    pub(crate) fn show_day(&mut self, main: bool, day: Day, cx: &mut Context<Self>) {
        if !main {
            if self.tab == "calendar" {
                self.go_to_day(day, cx);
            }
        } else if self.is_calendar() {
            self.main_choose(day, cx);
        }
    }

    /// A day of the card's, its month with it.
    fn go_to_day(&mut self, day: Day, cx: &mut Context<Self>) {
        self.step_day(day.number() - self.chosen.number(), cx);
    }

    /// A reminder told to the system, shown once it has been read again: a tick
    /// taken back on one that repeats has it due on its old day.
    pub(crate) fn show_after(&mut self, cx: &mut Context<Self>) {
        let Some((id, main)) = self.shown_after.take() else { return };
        if let Some(found) = self.reminders.iter().find(|r| r.id == id).map(Found::reminder) {
            self.show_thing(main, found, false, cx);
        }
    }

    /// Whether a row is drawn though it is out of sight, to be brought in it.
    pub(crate) fn reveals(&self, key: &str) -> bool {
        self.reveal.as_ref().is_some_and(|r| r.key == key)
    }

    /// Asked as a window draws: at the next frame the thing to be seen is
    /// brought into view, for as long as its page settles.
    pub(crate) fn reveal_next(&self, main: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.reveal.as_ref().is_some_and(|r| r.main == main) {
            let me = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = me.update(cx, |this, cx| this.reveal_now(cx));
            });
        }
    }

    fn reveal_now(&mut self, cx: &mut Context<Self>) {
        let Some(r) = &self.reveal else { return };
        let lists: Vec<(String, &ScrollHandle)> = if r.main { vec![(format!("main:task-{}", r.key), &self.main.page_scroll), (format!("main:panel-{}", r.key), &self.main.panel_scroll)] } else { vec![(r.key.clone(), if self.tab == "calendar" { &self.day_scroll } else { &self.list_scroll })] };
        let places = if r.main { &self.main.places } else { &self.places };
        let mut there = false;
        for (place, list) in lists {
            let Some(at) = places.borrow().get(&place).copied() else { continue };
            there = true;
            let by = into_view(at, list.bounds(), px(10.));
            if by != px(0.) {
                let to = (list.offset().y + by).min(px(0.));
                list.set_offset(point(list.offset().x, to));
            }
        }
        cx.notify();
        let age = r.asked.elapsed();
        // One in a month not read yet is on its way.
        if age < SETTLES || !there && age < WAITS && self.is_reading() {
            return;
        }
        let Some(r) = self.reveal.take() else { return };
        if r.open && !self.detail_holds(cx) {
            let place = self.place_of(&r.key, r.day);
            if let Some(beside) = self.main_beside(&place, cx) {
                self.open_beside(r.key, beside, None, None, cx);
            }
        }
    }

    /// Where a thing stands on the main window's page: its own place there, on
    /// its day before another of its days, else in the panel, else its day.
    pub(crate) fn place_of(&self, key: &str, day: Option<Day>) -> String {
        let places = self.main.places.borrow();
        let on = day.map(|d| d.number());
        let own = |suffix: Option<i32>| {
            places.keys().find(|p| ["main:chip-", "main:block-"].iter().any(|kind| p.strip_prefix(kind).and_then(|p| p.strip_prefix(key)).and_then(|rest| rest.strip_prefix('-')).is_some_and(|n| suffix.is_none_or(|d| n == d.to_string())))).cloned()
        };
        let days = on.into_iter().flat_map(|n| [format!("main:day-{n}"), format!("main:col-{n}")]);
        own(on)
            .or_else(|| own(None))
            .or_else(|| [format!("main:task-{key}"), format!("main:panel-{key}")].into_iter().chain(days).find(|p| places.contains_key(p)))
            .unwrap_or_else(|| "main:new".into())
    }

    /// The mark over a thing just shown, laid in what draws it: a ring of its
    /// color and a wash, with the thing's own corners, and nothing under it
    /// moves.
    pub(crate) fn mark(&self, key: &str, ink: Hsla, corners: Corners<Pixels>) -> Option<AnyElement> {
        let k = self.marked.as_ref()?.on(key)?;
        let mut ring = div().absolute().inset_0().border_2().border_color(ink.opacity(0.9 * k)).bg(ink.opacity(0.16 * k));
        let round = &mut ring.style().corner_radii;
        (round.top_left, round.top_right) = (Some(corners.top_left.into()), Some(corners.top_right.into()));
        (round.bottom_left, round.bottom_right) = (Some(corners.bottom_left.into()), Some(corners.bottom_right.into()));
        Some(ring.child(next_frame()).into_any_element())
    }

    /// The thing marked, while its mark stands: a day of thousands is looked
    /// through for it then alone.
    pub(crate) fn marked_now(&self) -> Option<&str> {
        self.marked.as_ref().filter(|m| m.stands()).map(|m| m.key.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::{into_view, strength, Found, COMES, GOES, STANDS};
    use crate::edit::{Draft, Target};
    use gpui::{point, px, size, Bounds};
    use toki_core::day::Day;
    use toki_core::edit::ReminderDraft;

    #[test]
    fn a_mark_comes_stands_and_goes() {
        assert_eq!(strength(0.), Some(0.));
        assert_eq!(strength(COMES + STANDS / 2.), Some(1.));
        let going = strength(COMES + STANDS + GOES / 2.).unwrap();
        assert!(going > 0. && going < 1.);
        assert_eq!(strength(COMES + STANDS + GOES), None);
    }

    #[test]
    fn a_row_is_scrolled_no_further_than_it_needs() {
        let row = |y: f32, h: f32| Bounds::new(point(px(0.), px(y)), size(px(300.), px(h)));
        let room = row(100., 400.);
        assert_eq!(into_view(row(200., 50.), room, px(10.)), px(0.));
        assert_eq!(into_view(row(80., 50.), room, px(10.)), px(30.));
        assert_eq!(into_view(row(480., 50.), room, px(10.)), px(-40.));
        // Taller than the room: its top stays in it.
        assert_eq!(into_view(row(120., 900.), room, px(10.)), px(-10.));
    }

    #[test]
    fn a_reminder_written_is_known_by_its_row() {
        let at = Target::Reminder { id: "a".into() };
        let day = Day::new(2026, 12, 29);
        let of = |due| Found::written(&at, &Draft::Reminder(ReminderDraft::new_on(due, "l".into())));
        assert_eq!(of(Some(day)).unwrap().key(), format!("a@{}", day.number()));
        assert_eq!(of(None).unwrap(), Found::Reminder { key: "a".into(), due: None, list: "l".into(), done: false });
    }
}
