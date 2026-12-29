//! An event or a reminder carried by hand on the main window's pages: to
//! another day, to another time of the week's and the day's hours, or one of
//! its ends pulled, so that it begins or ends elsewhere. With ⌥ held a copy
//! goes and it stays.
//!
//! What is carried is shown where it would be, on the page itself: the thing
//! stands in the calendar's days at its new time from the first step to the
//! last (`Carry::lay`), and everything the page draws of it goes along. Let
//! go, it is written, with ⌘Z to take it back; Escape puts it where it was. A
//! repeating event asks first which of its times (`detail.rs`), and is where
//! it was if that is let be.

use std::time::Duration;

use gpui::*;

use toki_core::agenda::{Due, Event, Reminder};
use toki_core::day::{grid, month_from, Day};
use toki_core::edit::{carried, Hold, Spot};

use crate::edit::{Draft, Target};
use crate::toki::{event_key, row_key, Toki};
use crate::views::Owned;

/// How far a press goes before it carries: a hand is not still.
const BEGINS: f32 = 4.;
/// How long the pointer stays past the hours shown before one more is.
const MORE: Duration = Duration::from_millis(420);

pub(crate) struct Carry {
    /// As it was, and what is on the page in its place: its key.
    thing: Owned,
    pub shown: String,
    pub hold: Hold,
    copies: bool,
    from: Point<Pixels>,
    grab: Spot,
    pub moving: bool,
    /// Past the hours' top or foot, which way.
    past: Option<bool>,
}

/// A repeating event let go elsewhere, until its details have asked which
/// of its times that is for.
pub(crate) struct Waiting {
    pub was: Event,
    pub shown: String,
    pub at: Target,
    pub before: Draft,
    pub after: Draft,
}

pub(crate) fn key_of(o: &Owned) -> String {
    match o {
        Owned::Event(e) => event_key(e),
        Owned::Reminder(r) => row_key(r),
    }
}

impl Toki {
    /// Whether a thing may be carried: the person's own to change.
    pub(crate) fn carriable(&self, o: &Owned) -> bool {
        let mine = |id: &str| self.source(id).is_none_or(|s| s.writable);
        match o {
            Owned::Event(e) => !e.fixed && mine(&e.source),
            Owned::Reminder(r) => !r.done && mine(&r.source),
        }
    }

    /// Whether it is the thing in the hand, for how it is drawn.
    pub(crate) fn is_carried(&self, key: &str) -> bool {
        self.main.carry.as_ref().is_some_and(|c| c.moving && c.shown == key)
    }

    /// A press on a thing: carried once it goes on.
    pub(crate) fn take_hold(&mut self, thing: &Owned, hold: Hold, day: Day, e: &MouseDownEvent) {
        self.main.carried = false;
        if self.writing || !self.carriable(thing) {
            return;
        }
        let grab = self.spot_at(e.position).unwrap_or(Spot { day, minute: None });
        self.main.carry = Some(Carry { shown: key_of(thing), thing: thing.clone(), hold, copies: false, from: e.position, grab, moving: false, past: None });
    }

    /// The days on the page now.
    fn days_shown(&self) -> Vec<Day> {
        match self.main.view {
            "month" => grid(month_from(self.main.day, 0), self.week_start()),
            "week" => (0..7).map(|n| self.week_of(self.main.day).plus(n)).collect(),
            "day" => vec![self.main.day],
            _ => Vec::new(),
        }
    }

    /// The day under a place on the page, and in the hours the minute.
    fn spot_at(&self, p: Point<Pixels>) -> Option<Spot> {
        let places = self.main.places.borrow();
        let days = self.days_shown();
        let hours = self.main.view != "month";
        let (h0, hour_h) = self.main.hours.get();
        let under = |b: &Bounds<Pixels>| b.left() <= p.x && p.x < b.right();
        for day in &days {
            if hours {
                let Some(b) = places.get(&format!("main:col-{}", day.number())).filter(|b| under(b)) else { continue };
                // Over the hours, a day of the week's head and of the row of
                // all day; the day's own page has neither.
                if p.y < self.main.grid.get().top() && days.len() > 1 {
                    return Some(Spot { day: *day, minute: None });
                }
                let minute = f32::from(h0) * 60. + f32::from(p.y - b.top()) / hour_h.max(1.) * 60.;
                return Some(Spot { day: *day, minute: Some(minute.round() as i32) });
            }
            if places.get(&format!("main:day-{}", day.number())).is_some_and(|b| b.contains(&p)) {
                return Some(Spot { day: *day, minute: None });
            }
        }
        None
    }

    /// The pointer moved with a thing in the hand: whether the move was its.
    pub(crate) fn carry_to(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        let Some(c) = &self.main.carry else { return false };
        if e.pressed_button != Some(MouseButton::Left) {
            self.carry_back(cx);
            return false;
        }
        let far = f32::from(e.position.x - c.from.x).hypot(f32::from(e.position.y - c.from.y));
        if !c.moving && far < BEGINS {
            return false;
        }
        if !c.moving {
            self.leave_detail(cx);
            let hours = self.main.hours_shown.get();
            self.main.hours_held = (self.main.view != "month").then_some(hours);
        }
        self.carry_at(e.position, e.modifiers.alt, cx);
        true
    }

    fn carry_at(&mut self, at: Point<Pixels>, copies: bool, cx: &mut Context<Self>) {
        let now = self.spot_at(at);
        // Past the hours' top or foot, an hour more is shown for as long as
        // the pointer stays there.
        let grid = self.main.grid.get();
        let past = (self.main.view != "month" && now.is_none_or(|s| s.minute.is_some())).then(|| if at.y < grid.top() + px(4.) { Some(false) } else if at.y > grid.bottom() - px(14.) { Some(true) } else { None }).flatten();
        self.menu_at = at;
        let Some(c) = self.main.carry.as_mut() else { return };
        c.moving = true;
        c.copies = copies && c.hold == Hold::All;
        if past.is_some() && c.past.is_none() {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor().timer(MORE).await;
                let on = this.update(cx, |this, cx| this.more_hours(at, copies, cx)).unwrap_or(false);
                if !on {
                    break;
                }
            })
            .detach();
        }
        c.past = past;
        if let Some(now) = now {
            let (h0, h1) = self.main.hours_held.unwrap_or((0, 24));
            // Nothing is let go past the hours the page shows.
            let now = Spot { minute: now.minute.map(|m| m.clamp(i32::from(h0) * 60, i32::from(h1) * 60)), ..now };
            self.lay(now);
        }
        self.arrange();
        cx.notify();
    }

    /// One more hour before or after those shown, while the pointer is past
    /// them; whether to ask again.
    fn more_hours(&mut self, at: Point<Pixels>, copies: bool, cx: &mut Context<Self>) -> bool {
        let Some(down) = self.main.carry.as_ref().and_then(|c| c.past) else { return false };
        let Some((h0, h1)) = self.main.hours_held else { return false };
        let to = if down { (h0, (h1 + 1).min(24)) } else { (h0.saturating_sub(1), h1) };
        if to == (h0, h1) {
            return false;
        }
        self.main.hours_held = Some(to);
        // It goes along to the new edge.
        let day = self.spot_at(at).map(|s| s.day);
        if let (Some(day), Some(c)) = (day, self.main.carry.as_mut()) {
            c.copies = copies && c.hold == Hold::All;
            self.lay(Spot { day, minute: Some(i32::from(if down { to.1 } else { to.0 }) * 60) });
        }
        self.arrange();
        cx.notify();
        true
    }

    /// The thing on the page as it is with the hand at `now`.
    fn lay(&mut self, now: Spot) {
        let Some(c) = &self.main.carry else { return };
        let (hold, grab, shown, copies, thing) = (c.hold, c.grab, c.shown.clone(), c.copies, c.thing.clone());
        let laid = match &thing {
            Owned::Event(e) => {
                self.events.retain(|x| event_key(x) != shown);
                let was = event_key(e);
                self.events.retain(|x| event_key(x) != was);
                let last = if e.all_day { toki_core::agenda::Moment { day: e.last_day(), minute: 0 } } else { e.to };
                let (from, to, all_day) = carried(e.from, last, e.all_day, hold, grab, now);
                let end = if all_day { crate::sys::begins(to.day.plus(1)) } else { crate::sys::at(to) };
                let start = if all_day { crate::sys::begins(from.day) } else { crate::sys::at(from) };
                let moved = Event { start, end, from: crate::sys::moment(start), to: crate::sys::moment(end), all_day, id: if copies { format!("{} copy", e.id) } else { e.id.clone() }, ..e.clone() };
                let key = event_key(&moved);
                self.events.push(moved);
                if copies {
                    self.events.push(e.clone());
                }
                self.events.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.total_cmp(&b.start)));
                key
            }
            Owned::Reminder(r) => {
                let Some(due) = r.due else { return };
                let minute = due.minute();
                let at = toki_core::agenda::Moment { day: due.on(), minute: minute.unwrap_or(0) };
                let (from, _, whole) = carried(at, at, minute.is_none(), Hold::All, grab, now);
                let time = (!whole).then_some(((from.minute / 60) as u8, (from.minute % 60) as u8));
                let moved = Reminder { due: Some(Due { year: from.day.year, month: from.day.month, day: from.day.day, time }), ..r.clone() };
                let key = row_key(&moved);
                self.reminders.iter_mut().filter(|x| x.id == r.id).for_each(|x| *x = moved.clone());
                key
            }
        };
        if let Some(c) = self.main.carry.as_mut() {
            c.shown = laid;
        }
    }

    /// The hand let go: written where it is, asked about first for one of a
    /// repeating event's times.
    pub(crate) fn carry_end(&mut self, cx: &mut Context<Self>) {
        let Some(c) = self.main.carry.take() else { return };
        self.main.hours_held = None;
        if !c.moving {
            return;
        }
        // The click this release becomes is not a press on it.
        self.main.carried = true;
        cx.notify();
        match &c.thing {
            Owned::Event(e) => {
                let Some(now) = self.events.iter().find(|x| event_key(x) == c.shown).cloned() else { return };
                let before = crate::sys::event_draft(e);
                let mut after = before.clone();
                let last = |e: &Event| if e.all_day { toki_core::agenda::Moment { day: e.last_day(), minute: 0 } } else { e.to };
                after.carry((e.from, last(e)), (now.from, last(&now), now.all_day));
                if after == before && !c.copies {
                    self.put_back(e, &c.shown);
                    return;
                }
                if c.copies {
                    after.repeat = None;
                    self.put_back(e, &c.shown);
                    self.write(Target::NewEvent, None, Draft::Event(after), false, cx);
                    return;
                }
                let at = Target::of_event(e);
                let (before, after) = (Draft::Event(before), Draft::Event(after));
                if at.repeats() {
                    let was = e.clone();
                    // Its details are open before it waits: what they put away
                    // as they come is no answer.
                    self.ask_carried(c.shown.clone(), cx);
                    self.main.waiting = Some(Waiting { was, shown: c.shown, at, before, after });
                    return;
                }
                // Made-up days are written on as they were; the system's own
                // are read again once it has them.
                if self.store.is_none() {
                    self.put_back(e, &c.shown);
                }
                self.write(at, Some(before), after, false, cx);
            }
            Owned::Reminder(r) => {
                let Some(due) = self.reminders.iter().find(|x| x.id == r.id).and_then(|x| x.due) else { return };
                let before = toki_core::edit::ReminderDraft::of(r);
                let mut after = before.clone();
                after.set_day(Some(due.on()));
                after.set_time(due.minute());
                self.reminders.iter_mut().filter(|x| x.id == r.id).for_each(|x| *x = r.clone());
                self.arrange();
                if after == before {
                    return;
                }
                if c.copies {
                    self.write(Target::NewReminder, None, Draft::Reminder(after), false, cx);
                } else {
                    self.write(Target::Reminder { id: r.id.clone() }, Some(Draft::Reminder(before)), Draft::Reminder(after), false, cx);
                }
            }
        }
    }

    /// Whether the click heard now is a thing's let go, and no press on what
    /// it was let go over.
    pub(crate) fn let_go(&self) -> bool {
        self.main.carried
    }

    /// The details of a repeating event let go elsewhere, beside it there,
    /// asking which of its times goes.
    fn ask_carried(&mut self, key: String, cx: &mut Context<Self>) {
        // An editor with words in it has the details' place: asked on a menu
        // where it was let go.
        if self.detail_holds(cx) {
            use crate::menu::Entry;
            let answers = vec![Entry::choice("carry-one", "icons/calendar.svg", crate::i18n::t("This Event")), Entry::choice("carry-future", "icons/repeat.svg", crate::i18n::t("All Future Events"))];
            return self.ask_on_menu(crate::edit::MenuOn::Carried, crate::i18n::t("This is a repeating event."), answers, cx);
        }
        let day = self.events.iter().find(|e| event_key(e) == key).map(|e| e.from.day);
        let place = self.place_of(&key, day);
        let Some(beside) = self.main_beside(&place, cx) else { return };
        self.open_beside(key, beside, None, Some(crate::detail::Asking::Carry), cx);
    }

    /// Escape, or a hand gone from the window: where it was.
    pub(crate) fn carry_back(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(c) = self.main.carry.take() else { return false };
        self.main.hours_held = None;
        if !c.moving {
            return false;
        }
        match &c.thing {
            Owned::Event(e) => self.put_back(e, &c.shown),
            Owned::Reminder(r) => {
                self.reminders.iter_mut().filter(|x| x.id == r.id).for_each(|x| *x = r.clone());
                self.arrange();
            }
        }
        self.main.carried = true;
        cx.notify();
        true
    }

    fn put_back(&mut self, was: &Event, shown: &str) {
        let key = event_key(was);
        self.events.retain(|x| event_key(x) != shown && event_key(x) != key);
        self.events.push(was.clone());
        self.events.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.total_cmp(&b.start)));
        self.arrange();
    }

    /// The question about a repeating event let go elsewhere answered: this
    /// one alone, it and all after it, or, with none, none.
    pub(crate) fn answer_carried(&mut self, future: Option<bool>, cx: &mut Context<Self>) {
        let Some(w) = self.main.waiting.take() else { return };
        let Some(future) = future else {
            self.put_back(&w.was, &w.shown);
            cx.notify();
            return;
        };
        if self.store.is_none() {
            self.put_back(&w.was, &w.shown);
        }
        self.write(w.at, Some(w.before), w.after, future, cx);
    }

    /// For a script: a thing of the day chosen, from its place on the page to
    /// another day and time (`carry=<nth>,<days>,<minutes>` with `end` or
    /// `start` for one of its ends, `copy`, and `hold` to stay in the hand).
    pub(crate) fn probe_carry(&mut self, value: &str, cx: &mut Context<Self>) {
        let parts: Vec<&str> = value.split(',').collect();
        let n = |i: usize| parts.get(i).and_then(|p| p.parse::<i32>().ok()).unwrap_or(0);
        let has = |w: &str| parts.contains(&w);
        let day = self.main.day;
        let Some(thing) = self.day_things(day).into_iter().nth(n(0) as usize) else { return };
        let hold = if has("end") { Hold::End } else if has("start") { Hold::Start } else { Hold::All };
        let minute = match &thing {
            Owned::Event(e) if !e.all_day && self.main.view != "month" => Some(i32::from(if hold == Hold::End { e.to.minute } else { e.from.minute })),
            Owned::Reminder(r) if self.main.view != "month" => r.due.and_then(|d| d.minute()).map(i32::from),
            _ => None,
        };
        let grab = Spot { day, minute };
        self.main.carry = Some(Carry { shown: key_of(&thing), thing, hold, copies: has("copy"), from: Point::default(), grab, moving: true, past: None });
        self.main.hours_held = (self.main.view != "month").then(|| self.main.hours_shown.get());
        self.menu_at = self.main.places.borrow().get(&format!("main:day-{}", day.plus(n(1)).number())).map_or(self.menu_at, |b| b.center());
        self.lay(Spot { day: day.plus(n(1)), minute: if has("allday") { None } else { minute.map(|m| m + n(2)).or(has("hours").then(|| n(2))) } });
        self.arrange();
        if !has("hold") {
            self.carry_end(cx);
        }
        cx.notify();
    }
}
