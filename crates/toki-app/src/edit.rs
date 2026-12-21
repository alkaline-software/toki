//! Events and reminders of the person's own, made, changed and put away:
//! the editor in the details' window (`detail.rs`), what a right click on
//! the calendar offers (`card.rs`), and the writes with their ⌘Z.
//!
//! A write goes to the store's thread (`sys/store.rs`) and the calendar is
//! read again once the system has it. Only what the editor changed is
//! written (`toki_core::edit`). An event with people invited, and anything
//! in a calendar or a list that is only followed, is not changed here: the
//! system's own app is a press away.
//!
//! ⌘Z takes back a tick, a new thing, a change and a removal, in the order
//! they were done. A change to every future time of a repeating event is
//! not taken back, since what it replaced cannot be written again whole.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, Size, Theme};

use toki_core::agenda::{Event, Every, Moment, Reminder};
use toki_core::day::{grid, month_from, Day};
use toki_core::edit::{parse_time, EventDraft, ReminderDraft};

use crate::card::{group_name, seen};
use crate::detail::Detail;
use crate::fonts::words;
use crate::i18n::{phrase, t, tf};
use crate::menu::{Entry, Menus};
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{color, event_key, row_key, Toki};
use crate::widgets::{anchor, choice_pill, hover_layer, lit, swallow_click, Anchors, Press};

/// What an editor or a write is for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Target {
    NewEvent,
    NewReminder,
    /// The occurrence that starts at `start`.
    Event { id: String, start: f64, repeats: bool },
    Reminder { id: String },
}

impl Target {
    pub(crate) fn of_event(e: &Event) -> Self {
        Target::Event { id: e.id.clone(), start: e.start, repeats: e.repeats.is_some() }
    }

    fn is_new(&self) -> bool {
        matches!(self, Target::NewEvent | Target::NewReminder)
    }

    fn repeats(&self) -> bool {
        matches!(self, Target::Event { repeats: true, .. })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Draft {
    Event(EventDraft),
    Reminder(ReminderDraft),
}


/// Something written, which ⌘Z takes back and ⌘⇧Z does again.
pub(crate) enum Op {
    Tick(String, bool),
    /// Made: taken back by putting it away.
    Made { at: Target, draft: Draft },
    /// Changed from `before` to `after`: taken back by writing `before`.
    Changed { at: Target, before: Draft, after: Draft },
    /// Put away: taken back by making it again, where it is then.
    Gone { at: Option<Target>, draft: Draft },
}

/// A write for the store's thread.
enum Job {
    Save { at: Target, was: Option<Draft>, draft: Draft },
    Remove { at: Target },
}

/// Which way a write goes on the undo stacks.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// The person did it: it may be taken back, and what was undone is gone.
    Done,
    Undone,
    Redone,
}

impl Toki {
    // -- the menus a right click opens ---------------------------------------------------

    /// The day's menu: something new on it, its date to copy, today.
    pub(crate) fn day_menu(&mut self, day: Day, at: Point<Pixels>, cx: &mut Context<Self>) {
        let mut entries = self.new_entries(true);
        entries.extend([Entry::Rule, choice("copy-date", "icons/copy.svg", t("Copy Date"))]);
        if day != self.today {
            entries.push(choice("today", "icons/calendar.svg", t("Go to Today")));
        }
        self.menu_on = Some(MenuOn::Day(day));
        self.menus.show("card", at, entries);
        cx.notify();
    }

    /// Room with nothing in it: something new.
    pub(crate) fn list_menu(&mut self, at: Point<Pixels>, cx: &mut Context<Self>) {
        let calendar = self.tab == "calendar";
        let entries = self.new_entries(calendar);
        if entries.is_empty() {
            return;
        }
        self.menu_on = Some(MenuOn::Day(self.chosen));
        self.menus.show("card", at, entries);
        cx.notify();
    }

    fn new_entries(&self, events: bool) -> Vec<Entry> {
        let mut out = Vec::new();
        if events && self.writable(false) {
            out.push(choice("new-event", "icons/calendar-plus.svg", t("New Event")));
        }
        if self.writable(true) {
            out.push(choice("new-reminder", "icons/circle-plus.svg", t("New Reminder")));
        }
        out
    }

    /// A row's menu.
    pub(crate) fn row_menu(&mut self, key: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        let mut entries = Vec::new();
        if let Some(e) = self.events.iter().find(|e| event_key(e) == key) {
            let mine = !e.fixed;
            if mine {
                entries.push(choice("edit", "icons/pencil-simple.svg", t("Edit")));
            }
            entries.push(choice("copy", "icons/copy.svg", t("Copy")));
            entries.extend([Entry::Rule, choice("open", "icons/external-link.svg", t("Open in Calendar"))]);
            if mine {
                entries.extend([Entry::Rule, choice("delete", "icons/trash.svg", t("Delete Event"))]);
            }
        } else if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
            let mine = self.source(&r.source).is_none_or(|s| s.writable);
            let today = self.today;
            if mine {
                entries.push(if self.flips.get(&r.id).copied().unwrap_or(r.done) { choice("untick", "icons/circle.svg", t("Mark as Not Completed")) } else { choice("tick", "icons/circle-check.svg", t("Mark as Completed")) });
                entries.push(choice("edit", "icons/pencil-simple.svg", t("Edit")));
            }
            entries.push(choice("copy", "icons/copy.svg", t("Copy")));
            if mine && !r.done {
                entries.push(Entry::Rule);
                if r.due.is_none_or(|d| d.on() != today) {
                    entries.push(choice("due-today", "icons/calendar.svg", t("Due Today")));
                }
                if r.due.is_none_or(|d| d.on() != today.plus(1)) {
                    entries.push(choice("due-tomorrow", "icons/arrow-forward-up.svg", t("Due Tomorrow")));
                }
            }
            entries.extend([Entry::Rule, choice("open", "icons/external-link.svg", t("Open in Reminders"))]);
            if mine {
                entries.extend([Entry::Rule, choice("delete", "icons/trash.svg", t("Delete Reminder"))]);
            }
        } else {
            return;
        }
        self.menu_on = Some(MenuOn::Row(key));
        self.menus.show("card", at, entries);
        cx.notify();
    }

    /// A menu of the main window's sidebar, beside the row it is for.
    fn side_menu(&mut self, on: MenuOn, place: Option<String>, at: Point<Pixels>, entries: Vec<Entry>, cx: &mut Context<Self>) {
        if entries.is_empty() {
            return;
        }
        self.menu_on = Some(on);
        self.menu_place = place;
        self.menus.show("card", at, entries);
        if let Some(m) = self.menus.open.as_mut() {
            m.what = "main";
        }
        cx.notify();
    }

    /// A card's menu in the sidebar: what is new in it, and the calendars
    /// all shown.
    pub(crate) fn card_menu(&mut self, card: &'static str, at: Point<Pixels>, cx: &mut Context<Self>) {
        let calendars = card == "calendars";
        let mut entries = Vec::new();
        if calendars && self.writable(false) {
            entries.push(choice("new-event", "icons/calendar-plus.svg", t("New Event")));
        }
        if !calendars && self.writable(true) {
            entries.push(choice("new-reminder", "icons/circle-plus.svg", t("New Reminder")));
        }
        rule(&mut entries);
        entries.extend(self.making_entries(calendars));
        if calendars && !self.cfg.calendar.hidden_calendars.is_empty() {
            rule(&mut entries);
            entries.push(choice("show-all", "icons/eye.svg", t("Show All Calendars")));
        }
        self.side_menu(MenuOn::Card(card), Some(format!("main:head-{card}")), at, entries, cx);
    }

    /// A new calendar, one followed at an address, or a new list.
    fn making_entries(&self, events: bool) -> Vec<Entry> {
        let mut out = Vec::new();
        if events {
            if !self.accounts(true).is_empty() {
                out.push(choice("new-calendar", "icons/calendar-plus.svg", t("New Calendar")));
            }
            if self.events_access == toki_core::agenda::Access::Given || self.store.is_none() {
                out.push(choice("subscribe", "icons/rss.svg", t("New Calendar Subscription…")));
            }
        } else if !self.accounts(false).is_empty() {
            out.push(choice("new-list", "icons/circle-plus.svg", t("New List")));
        }
        out
    }

    /// An account's menu in the sidebar, at its name: something new in it.
    pub(crate) fn group_menu(&mut self, events: bool, account: String, place: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        let mut entries = Vec::new();
        if self.accounts(events).iter().any(|(a, _)| *a == account) {
            entries.push(if events { choice("new-calendar", "icons/calendar-plus.svg", t("New Calendar")) } else { choice("new-list", "icons/circle-plus.svg", t("New List")) });
        }
        if events && (self.events_access == toki_core::agenda::Access::Given || self.store.is_none()) {
            entries.push(choice("subscribe", "icons/rss.svg", t("New Calendar Subscription…")));
        }
        self.side_menu(MenuOn::Group(events, account), Some(place), at, entries, cx);
    }

    /// A calendar's or a list's menu in the sidebar, as the system's
    /// Calendar has it: its info and its name; for one followed, its
    /// address; for one shared, its people; something new in it; which
    /// calendars are shown; putting it away; its color.
    pub(crate) fn source_menu(&mut self, events: bool, id: String, at: Point<Pixels>, cx: &mut Context<Self>) {
        let mut entries = Vec::new();
        let place = format!("main:side-{id}");
        let source = self.source_of(events, &id).cloned();
        if let Some(s) = &source {
            entries.push(choice("info", "icons/info.svg", t("Get Info")));
            if self.renamable(events, &id) {
                entries.push(choice("rename", "icons/pencil-simple.svg", t("Rename")));
            }
            rule(&mut entries);
            if s.subscribed {
                entries.push(choice("subscription", "icons/rss.svg", t("Subscription Settings…")));
                if s.url.is_some() {
                    entries.push(choice("copy-url", "icons/copy.svg", t("Copy URL to Clipboard")));
                }
            }
            if events && s.can_share && s.owner.is_none() && s.mine() {
                entries.push(choice("sharing", "icons/users.svg", t("Sharing Settings…")));
                if !s.sharees.is_empty() || s.public {
                    entries.push(choice("stop-sharing", "icons/user-x.svg", t("Stop Sharing…")));
                }
            }
            rule(&mut entries);
        }
        if events {
            let hidden = &self.cfg.calendar.hidden_calendars;
            let on = !hidden.contains(&id);
            if source.as_ref().is_some_and(|s| s.writable) {
                entries.extend([choice("new-event", "icons/calendar-plus.svg", t("New Event")), Entry::Rule]);
            }
            if self.calendars.len() > 1 {
                entries.push(choice("only", "icons/eye.svg", t("Show Only This Calendar")));
            }
            if !hidden.is_empty() {
                entries.push(choice("show-all", "icons/eye.svg", t("Show All Calendars")));
            }
            entries.push(if on { choice("hide", "icons/eye-off.svg", t("Hide This Calendar")) } else { choice("show", "icons/eye.svg", t("Show This Calendar")) });
        } else if self.writable(true) {
            entries.push(choice("new-reminder", "icons/circle-plus.svg", t("New Reminder")));
        }
        if let Some(s) = &source {
            rule(&mut entries);
            if s.subscribed && s.mine() {
                entries.push(choice("unsubscribe", "icons/trash.svg", t("Unsubscribe")));
            } else if s.writable && s.mine() && s.owner.is_none() {
                entries.push(choice("delete-source", "icons/trash.svg", t("Delete")));
            }
            if s.mine() {
                rule(&mut entries);
                entries.push(self.swatches(s.color));
                let own = !crate::sources::SWATCHES.iter().any(|c| crate::sources::same_color(*c, s.color));
                entries.push(Entry::Choice { id: "custom-color".into(), icon: "icons/palette.svg", label: t("Custom Color…").into(), picture: false, chosen: own });
            }
        }
        while matches!(entries.last(), Some(Entry::Rule)) {
            entries.pop();
        }
        self.side_menu(MenuOn::Source(events, id), Some(place), at, entries, cx);
    }

    /// A line chosen from one of the calendar's menus.
    pub(crate) fn card_pick(&mut self, id: &str, cx: &mut Context<Self>) {
        self.menus.close(cx);
        // A menu of the main window's: what it opens hangs beside the
        // place it was opened on.
        self.main_anchor = self.menu_place.take();
        self.pick_on(id, cx);
        self.main_anchor = None;
    }

    fn pick_on(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(on) = self.menu_on.take() else { return };
        match (on, id) {
            (MenuOn::Day(day), "new-event") if self.main_anchor.is_some() => self.main_new(false, Some(day), cx),
            (MenuOn::Day(day), "new-reminder") if self.main_anchor.is_some() => self.main_new(true, Some(day), cx),
            (MenuOn::Day(day), "new-event") => self.begin_new(false, day, cx),
            (MenuOn::Day(day), "new-reminder") => self.begin_new(true, day, cx),
            (MenuOn::Day(day), "copy-date") => cx.write_to_clipboard(ClipboardItem::new_string(self.date_words(day))),
            (MenuOn::Day(_), "today") if self.main_anchor.is_some() => {
                let today = self.today;
                self.main_choose(today, cx);
            }
            (MenuOn::Day(_), "today") => self.go_today(cx),
            (MenuOn::Row(key), "edit") => self.begin_edit(key, cx),
            (MenuOn::Row(key), "copy") => {
                if let Some(text) = self.row_words(&key) {
                    cx.write_to_clipboard(ClipboardItem::new_string(text));
                }
            }
            (MenuOn::Row(key), "open") => self.open_elsewhere(&key),
            (MenuOn::Row(key), "delete") => self.ask_delete(key, cx),
            (MenuOn::Row(key), "tick" | "untick") => {
                if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
                    let id = r.id.clone();
                    self.tick(id, id_is_tick(&key, &self.reminders), cx);
                }
            }
            (MenuOn::Row(key), "due-today" | "due-tomorrow") => {
                let day = if id == "due-today" { self.today } else { self.today.plus(1) };
                if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
                    let was = ReminderDraft::of(r);
                    let mut draft = was.clone();
                    draft.set_day(Some(day));
                    self.write(Target::Reminder { id: r.id.clone() }, Some(Draft::Reminder(was)), Draft::Reminder(draft), false, cx);
                }
            }
            (MenuOn::Source(events, id), "new-event" | "new-reminder") => {
                let place = format!("main:side-{id}");
                self.main_new_in(!events, Some(id), place, cx);
            }
            (MenuOn::Card(card), "new-event" | "new-reminder") => self.main_new_in(card == "lists", None, "main:new".into(), cx),
            (MenuOn::Card(card), "new-calendar" | "new-list") => {
                let place = self.main_anchor.clone().unwrap_or_else(|| "main:new".into());
                self.open_new_source(card == "calendars", None, false, place, cx)
            }
            (MenuOn::Group(events, account), "new-calendar" | "new-list") => {
                let place = self.main_anchor.clone().unwrap_or_else(|| "main:new".into());
                self.open_new_source(events, Some(account), false, place, cx)
            }
            (MenuOn::Card(_) | MenuOn::Group(..), "subscribe") => {
                let place = self.main_anchor.clone().unwrap_or_else(|| "main:new".into());
                self.open_new_source(true, None, true, place, cx)
            }
            (MenuOn::Source(events, id), "info") => self.open_info(events, &id, None, crate::info::InfoFocus::Name, cx),
            (MenuOn::Source(events, id), "rename") => self.begin_rename(events, id, cx),
            (MenuOn::Source(events, id), "subscription") => self.open_info(events, &id, None, crate::info::InfoFocus::Address, cx),
            (MenuOn::Source(events, id), "sharing") => self.open_info(events, &id, None, crate::info::InfoFocus::Person, cx),
            (MenuOn::Source(events, id), "copy-url") => {
                if let Some(url) = self.source_of(events, &id).and_then(|s| s.url.clone()) {
                    cx.write_to_clipboard(ClipboardItem::new_string(url));
                }
            }
            (MenuOn::Source(events, id), "stop-sharing") => self.open_info(events, &id, Some(crate::info::Ask::StopSharing), crate::info::InfoFocus::Nothing, cx),
            (MenuOn::Source(events, id), "unsubscribe") => self.open_info(events, &id, Some(crate::info::Ask::Unsubscribe), crate::info::InfoFocus::Nothing, cx),
            (MenuOn::Source(events, id), "delete-source") => self.open_info(events, &id, Some(crate::info::Ask::Delete), crate::info::InfoFocus::Nothing, cx),
            (MenuOn::Source(events, id), "custom-color") => {
                if let Some(color) = self.source_of(events, &id).map(|s| s.color) {
                    self.open_info(events, &id, None, crate::info::InfoFocus::Nothing, cx);
                    self.pick_custom_color(color, cx);
                }
            }
            (MenuOn::Source(events, id), color) if color.starts_with("color-") => {
                if let Some(c) = color.strip_prefix("color-").and_then(|n| n.parse::<usize>().ok()).and_then(|n| crate::sources::SWATCHES.get(n)) {
                    self.recolor(events, id, *c, cx);
                }
            }
            (MenuOn::Source(_, id), "only") => {
                let others: Vec<String> = self.calendars.iter().filter(|s| s.id != id).map(|s| s.id.clone()).collect();
                self.edit(move |c| c.calendar.hidden_calendars = others.clone(), true, cx);
            }
            (MenuOn::Source(..) | MenuOn::Card(_), "show-all") => self.edit(|c| c.calendar.hidden_calendars.clear(), true, cx),
            (MenuOn::Source(_, cal), "hide" | "show") => {
                let show = id == "show";
                self.edit(
                    move |c| {
                        c.calendar.hidden_calendars.retain(|h| *h != cal);
                        if !show {
                            c.calendar.hidden_calendars.push(cal.clone());
                        }
                    },
                    true,
                    cx,
                );
            }
            _ => {}
        }
        cx.notify();
    }

    /// Whether there is a calendar (or with `lists`, a list) to make
    /// something new in.
    pub(crate) fn writable(&self, lists: bool) -> bool {
        let (sources, allowed) = if lists { (&self.lists, self.reminders_access) } else { (&self.calendars, self.events_access) };
        allowed == toki_core::agenda::Access::Given && sources.iter().any(|s| s.writable) || (!self.asks() && !sources.is_empty())
    }

    /// The date as it is copied: the day's name, and its lunar date where
    /// those are shown.
    fn date_words(&self, day: Day) -> String {
        let mut words = day_text(Shape::Long, day);
        if self.lunar() {
            if let Some(l) = toki_core::almanac::Lunar::of(day) {
                words = format!("{words} {}", crate::toki::almanac_text(&l.full()));
            }
        }
        words
    }

    /// A row as it is copied: its name, when, and where.
    fn row_words(&self, key: &str) -> Option<String> {
        if let Some(e) = self.events.iter().find(|e| event_key(e) == key) {
            let when = if e.all_day {
                let last = e.last_day();
                if last == e.from.day { format!("{}, {}", day_text(Shape::Medium, last), t("All day")) } else { format!("{} – {}", day_text(Shape::Medium, e.from.day), day_text(Shape::Medium, last)) }
            } else if e.from.day == e.to.day {
                format!("{} {} – {}", day_text(Shape::Medium, e.from.day), time_text(e.from.minute), time_text(e.to.minute))
            } else {
                format!("{} {} – {} {}", day_text(Shape::Medium, e.from.day), time_text(e.from.minute), day_text(Shape::Medium, e.to.day), time_text(e.to.minute))
            };
            let lines = [Some(crate::card::named(e.title.clone())), Some(when), e.location.clone()];
            return Some(lines.into_iter().flatten().collect::<Vec<_>>().join("\n"));
        }
        let r = self.reminders.iter().find(|r| row_key(r) == key)?;
        let due = r.due.map(|d| format!("{}{}", day_text(Shape::Medium, d.on()), d.minute().map(|m| format!(" {}", time_text(m))).unwrap_or_default()));
        Some([Some(crate::card::named(r.title.clone())), due].into_iter().flatten().collect::<Vec<_>>().join("\n"))
    }

    /// The system's own app, on the row's event or reminder.
    fn open_elsewhere(&self, key: &str) {
        if let Some(e) = self.events.iter().find(|e| event_key(e) == key) {
            crate::sys::open(&format!("ical://ekevent/{}?method=show&options=more", url_part(&e.id)));
        } else if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
            crate::sys::open(&format!("x-apple-reminderkit://REMCDReminder/{}", url_part(&r.id)));
        }
    }

    // -- the editor ------------------------------------------------------------------------

    /// Something new on `day`, in the editor beside its square or, for a
    /// reminder on its own tab, beside the list.
    pub(crate) fn begin_new(&mut self, reminder: bool, day: Day, cx: &mut Context<Self>) {
        let (calendar, list) = self.defaults.clone();
        let first = |sources: &[toki_core::agenda::Source], default: Option<String>| default.filter(|d| sources.iter().any(|s| s.id == *d && s.writable)).or_else(|| sources.iter().find(|s| s.writable).map(|s| s.id.clone())).unwrap_or_default();
        let (target, draft) = if reminder {
            let due = (self.tab == "calendar").then_some(day);
            (Target::NewReminder, Draft::Reminder(ReminderDraft::new_on(due, first(&self.lists, list))))
        } else {
            let now = crate::sys::moment(crate::sys::now());
            (Target::NewEvent, Draft::Event(EventDraft::new_on(day, now, first(&self.calendars, calendar))))
        };
        let place = if self.tab == "calendar" { format!("day-{}", day.number()) } else { "list-top".into() };
        self.open_editor(place, target, None, draft, cx);
    }

    /// The editor on a row's event or reminder, beside the row.
    pub(crate) fn begin_edit(&mut self, key: String, cx: &mut Context<Self>) {
        if let Some(e) = self.events.iter().find(|e| event_key(e) == key && !e.fixed) {
            let d = EventDraft::of(e);
            self.open_editor(key, Target::of_event(e), Some(Draft::Event(d.clone())), Draft::Event(d), cx);
        } else if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
            let d = ReminderDraft::of(r);
            self.open_editor(key, Target::Reminder { id: r.id.clone() }, Some(Draft::Reminder(d.clone())), Draft::Reminder(d), cx);
        }
    }

    /// A row put away: at once with ⌘Z to take it back, or for one time
    /// of a repeating event, once the details have asked which.
    pub(crate) fn ask_delete(&mut self, key: String, cx: &mut Context<Self>) {
        if let Some(e) = self.events.iter().find(|e| event_key(e) == key && !e.fixed) {
            if e.repeats.is_some() {
                self.open_asking(key, cx);
                return;
            }
            let (at, draft) = (Target::of_event(e), Draft::Event(EventDraft::of(e)));
            self.remove(at, draft, false, cx);
        } else if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
            let (at, draft) = (Target::Reminder { id: r.id.clone() }, Draft::Reminder(ReminderDraft::of(r)));
            self.remove(at, draft, false, cx);
        }
    }

    // -- writing ---------------------------------------------------------------------------

    /// What the editor holds written: made, or changed from `was`.
    pub(crate) fn write(&mut self, at: Target, was: Option<Draft>, draft: Draft, future: bool, cx: &mut Context<Self>) {
        self.run(Job::Save { at, was, draft }, future, Way::Done, cx);
    }

    /// A thing put away, `draft` kept to make it again with ⌘Z.
    pub(crate) fn remove(&mut self, at: Target, draft: Draft, future: bool, cx: &mut Context<Self>) {
        self.forget_row(&at);
        self.gone_draft = Some(draft);
        self.run(Job::Remove { at }, future, Way::Done, cx);
    }

    /// The last thing written taken back.
    pub(crate) fn undo(&mut self, cx: &mut Context<Self>) {
        if self.writing {
            return;
        }
        match self.undo.pop() {
            Some(Op::Tick(id, done)) => {
                self.redo.push(Op::Tick(id.clone(), done));
                self.complete(id, !done, cx);
            }
            Some(Op::Made { at, draft }) => {
                self.forget_row(&at);
                self.gone_draft = Some(draft);
                self.run(Job::Remove { at }, false, Way::Undone, cx);
            }
            Some(Op::Changed { at, before, after }) => self.run(Job::Save { at, was: Some(after), draft: before }, false, Way::Undone, cx),
            Some(Op::Gone { draft, .. }) => {
                let at = if matches!(draft, Draft::Event(_)) { Target::NewEvent } else { Target::NewReminder };
                self.run(Job::Save { at, was: None, draft }, false, Way::Undone, cx);
            }
            None => {}
        }
    }

    /// The last thing taken back done again.
    pub(crate) fn redo(&mut self, cx: &mut Context<Self>) {
        if self.writing {
            return;
        }
        match self.redo.pop() {
            Some(Op::Tick(id, done)) => {
                self.undo.push(Op::Tick(id.clone(), done));
                self.complete(id, done, cx);
            }
            Some(Op::Made { draft, .. }) => {
                let at = if matches!(draft, Draft::Event(_)) { Target::NewEvent } else { Target::NewReminder };
                self.run(Job::Save { at, was: None, draft }, false, Way::Redone, cx);
            }
            Some(Op::Changed { at, before, after }) => self.run(Job::Save { at, was: Some(before), draft: after }, false, Way::Redone, cx),
            Some(Op::Gone { at: Some(at), draft }) => {
                self.forget_row(&at);
                self.gone_draft = Some(draft);
                self.run(Job::Remove { at }, false, Way::Redone, cx);
            }
            Some(Op::Gone { at: None, .. }) | None => {}
        }
    }

    /// The row of a thing about to go: its details shut.
    fn forget_row(&mut self, at: &Target) {
        let key = match at {
            Target::Event { id, start, .. } => self.events.iter().find(|e| e.id == *id && e.start == *start).map(event_key),
            Target::Reminder { id } => self.reminders.iter().find(|r| r.id == *id).map(row_key),
            _ => None,
        };
        if key.is_some() && self.detail.as_ref().map(|d| &d.key) == key.as_ref() {
            self.detail_editing = false;
        }
    }

    fn run(&mut self, job: Job, future: bool, way: Way, cx: &mut Context<Self>) {
        self.writing = true;
        let gone = self.gone_draft.take();
        // What the undo stacks will hold once the system has it.
        let (made, was_draft) = match &job {
            Job::Save { at, was, draft } => (at.is_new(), Some((was.clone(), draft.clone(), at.clone()))),
            Job::Remove { .. } => (false, None),
        };
        let removing = matches!(job, Job::Remove { .. });
        let asked: Task<Result<Option<Target>, String>> = match self.store.clone() {
            Some(store) => {
                let rx = store.ask(move |held| match job {
                    Job::Save { at, was, draft: Draft::Event(d), .. } => {
                        let on = match &at {
                            Target::Event { id, start, .. } => Some((id.clone(), *start)),
                            _ => None,
                        };
                        let was = match was {
                            Some(Draft::Event(w)) => Some(w),
                            _ => None,
                        };
                        let repeats = d.repeat.is_some();
                        held.save_event(on, was, d, future).map(|(id, start)| Some(Target::Event { id, start, repeats }))
                    }
                    Job::Save { at, was, draft: Draft::Reminder(d), .. } => {
                        let id = match at {
                            Target::Reminder { id } => Some(id),
                            _ => None,
                        };
                        let was = match was {
                            Some(Draft::Reminder(w)) => Some(w),
                            _ => None,
                        };
                        held.save_reminder(id, was, d).map(|id| Some(Target::Reminder { id }))
                    }
                    Job::Remove { at: Target::Event { id, start, .. } } => held.remove_event(&id, start, future).map(|_| None),
                    Job::Remove { at: Target::Reminder { id } } => held.remove_reminder(&id).map(|_| None),
                    Job::Remove { .. } => Ok(None),
                });
                cx.background_spawn(async move { rx.await.unwrap_or_else(|_| Err("the calendar went away".into())) })
            }
            // Made-up days: written here.
            None => {
                let (before, were) = (self.events.clone(), self.reminders.clone());
                let done = self.write_here(job, future);
                self.fold_events(&before, cx);
                let now = std::mem::replace(&mut self.reminders, were);
                self.take_reminders(now, cx);
                Task::ready(done)
            }
        };
        cx.spawn(async move |this, cx| {
            let said = asked.await;
            let _ = this.update(cx, |this, cx| {
                this.writing = false;
                match said {
                    Err(why) => {
                        this.notice_quiet = false;
                        this.notice = Some((tf("It could not be written: {why}", &[("why", &why)]).into(), Cell::default()));
                    }
                    Ok(now) => {
                        // The stacks: what was done goes on the one, and its
                        // way back on the other.
                        let op = match (was_draft, now, removing) {
                            (Some((_, draft, _)), Some(at), _) if made => Some(Op::Made { at, draft }),
                            (Some((Some(was), draft, _)), Some(at), _) => Some(Op::Changed { at, before: was, after: draft }),
                            (_, _, true) => gone.map(|draft| Op::Gone { at: None, draft }),
                            _ => None,
                        };
                        // Made again from where it had gone, it is where the
                        // first op said, and the other stack's op knows where.
                        let op = match (op, way) {
                            (Some(Op::Made { at, draft }), Way::Undone) => Some(Op::Gone { at: Some(at), draft }),
                            (Some(Op::Gone { draft, .. }), Way::Undone) => Some(Op::Made { at: Target::NewEvent, draft }),
                            (op, _) => op,
                        };
                        if let Some(op) = op {
                            match way {
                                Way::Done if future => {
                                    this.undo.clear();
                                    this.redo.clear();
                                }
                                Way::Done => {
                                    this.redo.clear();
                                    this.undo.push(op);
                                }
                                Way::Undone => this.redo.push(op),
                                Way::Redone => this.undo.push(op),
                            }
                        }
                        if removing && way == Way::Done {
                            this.notice = Some((t("Deleted. ⌘Z brings it back.").into(), Cell::default()));
                            this.notice_quiet = true;
                        }
                    }
                }
                if this.store.is_some() {
                    this.read(true, cx);
                } else {
                    this.arrange();
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A write to made-up days, which have no store: for a script.
    fn write_here(&mut self, job: Job, future: bool) -> Result<Option<Target>, String> {
        let _ = future;
        match job {
            Job::Save { at, draft: Draft::Event(d), .. } => {
                let (start, end) = (seconds(d.from, d.all_day), seconds(if d.all_day { toki_core::edit::later(Moment { day: d.to.day, minute: 0 }, 1440) } else { d.to }, d.all_day));
                let id = match &at {
                    Target::Event { id, start, .. } => {
                        self.events.retain(|e| !(e.id == *id && e.start == *start));
                        id.clone()
                    }
                    _ => {
                        self.made += 1;
                        format!("made-{}", self.made)
                    }
                };
                let e = Event { id: id.clone(), source: d.calendar.clone(), title: d.title.clone(), location: Some(d.location.clone()).filter(|l| !l.is_empty()), notes: Some(d.notes.clone()).filter(|n| !n.is_empty()), url: None, all_day: d.all_day, start, end, from: crate::sys::moment(start), to: crate::sys::moment(end), repeats: d.repeat, canceled: false, on_map: false, alert: d.alert, fixed: false };
                self.events.push(e);
                self.events.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.total_cmp(&b.start)));
                Ok(Some(Target::Event { id, start, repeats: d.repeat.is_some() }))
            }
            Job::Save { at, draft: Draft::Reminder(d), .. } => {
                let id = match &at {
                    Target::Reminder { id } => id.clone(),
                    _ => {
                        self.made += 1;
                        format!("made-{}", self.made)
                    }
                };
                let r = Reminder { id: id.clone(), source: d.list.clone(), title: d.title.clone(), notes: Some(d.notes.clone()).filter(|n| !n.is_empty()), url: None, priority: d.priority, due: d.due, repeats: d.repeat, done: false };
                let mut now = self.reminders.clone();
                match now.iter_mut().find(|x| x.id == id) {
                    Some(x) => *x = Reminder { done: x.done, ..r },
                    None => now.push(r),
                }
                self.reminders = now;
                Ok(Some(Target::Reminder { id }))
            }
            Job::Remove { at: Target::Event { id, start, .. } } => {
                self.events.retain(|e| !(e.id == id && e.start == start));
                Ok(None)
            }
            Job::Remove { at: Target::Reminder { id } } => {
                self.reminders.retain(|r| r.id != id);
                Ok(None)
            }
            Job::Remove { .. } => Ok(None),
        }
    }
}

/// Whether a press on the row's menu ticks it (or takes its tick back).
fn id_is_tick(key: &str, reminders: &[Reminder]) -> bool {
    reminders.iter().find(|r| row_key(r) == key).is_some_and(|r| !r.done)
}

/// A moment on the person's clock in seconds since 1970; a day that lasts
/// all of it from its first moment.
fn seconds(m: Moment, all_day: bool) -> f64 {
    crate::sys::begins(m.day) + if all_day { 0. } else { f64::from(m.minute) * 60. }
}

/// What the details' window draws from the calendar's state, taken once a
/// frame: the window's own context is borrowed while it draws.
pub(crate) struct Sources {
    pub calendars: Vec<toki_core::agenda::Source>,
    pub lists: Vec<toki_core::agenda::Source>,
    pub today: Day,
}

impl Sources {
    pub(crate) fn source(&self, id: &str) -> Option<&toki_core::agenda::Source> {
        self.calendars.iter().chain(&self.lists).find(|s| s.id == id)
    }
}

/// A field of the editor's, of either kind.
pub(crate) enum FocusHandleOf {
    Input(Entity<InputState>),
    Area(Entity<TextareaState>),
}

impl FocusHandleOf {
    fn handle(&self, cx: &App) -> FocusHandle {
        match self {
            FocusHandleOf::Input(i) => i.read(cx).focus_handle(cx),
            FocusHandleOf::Area(a) => a.read(cx).focus_handle(cx),
        }
    }
}

/// What a menu of the calendar's is on.
pub(crate) enum MenuOn {
    Day(Day),
    Row(String),
    /// A calendar in the main window's sidebar (`true`) or a list of
    /// reminders, by its identifier or a smart list's key.
    Source(bool, String),
    /// One of the sidebar's cards: `calendars` or `lists`.
    Card(&'static str),
    /// An account's name over its calendars (`true`) or its lists.
    Group(bool, String),
}

/// A line between two groups of a menu, where the group before has any.
fn rule(entries: &mut Vec<Entry>) {
    if entries.last().is_some_and(|e| !matches!(e, Entry::Rule)) {
        entries.push(Entry::Rule);
    }
}

fn choice(id: &'static str, icon: &'static str, label: &'static str) -> Entry {
    Entry::Choice { id: id.into(), icon, label: label.into(), picture: false, chosen: false }
}

/// An identifier as a part of an address.
fn url_part(id: &str) -> String {
    id.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~') { c.to_string() } else { c.to_string().bytes().map(|b| format!("%{b:02X}")).collect() }).collect()
}

// -- the editor's window ---------------------------------------------------------------------

/// The column the names of the editor's lines stand in.
const LABEL_W: f32 = 68.;
const LINE_H: f32 = 34.;
const FIELD_H: f32 = 26.;
const TIME_W: f32 = 86.;
/// A day of the list of days the date fields drop.
const CELL_W: f32 = 30.;
const CELL_H: f32 = 28.;
/// The list of days, its room round the days and its edge in.
const DAYS_W: f32 = CELL_W * 7. + 16. + 2.;

/// Which of the editor's dates a list of days sets.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Field {
    From,
    To,
    Due,
}

/// The list of days a date field drops: which, the month it shows, where
/// it hangs, and when it came.
#[derive(Clone)]
pub(crate) struct Picking {
    field: Field,
    month: Day,
    at: Point<Pixels>,
    born: Rc<Cell<Option<Instant>>>,
}

pub(crate) struct Editor {
    pub target: Target,
    pub was: Option<Draft>,
    pub draft: Draft,
    title: Entity<InputState>,
    place: Entity<InputState>,
    notes: Entity<TextareaState>,
    from_time: Entity<InputState>,
    to_time: Entity<InputState>,
    /// A repeating event's change for every time after this one too.
    pub future: bool,
    picking: Option<Picking>,
    picking_gone: Option<(Picking, Instant)>,
    pub(crate) menus: Menus,
    anchors: Anchors,
    /// Written or put away already: a key heard twice (⌘↩ by the field
    /// and by the window) writes once.
    done: bool,
}

impl Editor {
    pub(crate) fn new(target: Target, was: Option<Draft>, draft: Draft, window: &mut Window, cx: &mut Context<Detail>) -> Self {
        let (title, place, notes) = match &draft {
            Draft::Event(d) => (d.title.clone(), d.location.clone(), d.notes.clone()),
            Draft::Reminder(d) => (d.title.clone(), String::new(), d.notes.clone()),
        };
        let (from, to) = match &draft {
            Draft::Event(d) => (d.from.minute, d.to.minute),
            Draft::Reminder(d) => (d.due.and_then(|d| d.minute()).unwrap_or(toki_core::edit::FIRST_HOUR), 0),
        };
        let named = if matches!(draft, Draft::Event(_)) { t("New Event") } else { t("New Reminder") };
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(named).default_value(title));
        let place = cx.new(|cx| InputState::new(window, cx).placeholder(t("Add a place")).default_value(place));
        let notes = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6).placeholder(t("Add notes")).default_value(notes));
        let from_time = cx.new(|cx| InputState::new(window, cx).default_value(time_text(from)));
        let to_time = cx.new(|cx| InputState::new(window, cx).default_value(time_text(to)));
        for input in [&title, &place] {
            cx.subscribe_in(input, window, |this: &mut Detail, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.take_words(cx),
                InputEvent::PressEnter { .. } => this.save(window, cx),
                _ => {}
            })
            .detach();
        }
        cx.subscribe_in(&notes, window, |this: &mut Detail, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.take_words(cx),
            InputEvent::PressEnter { secondary: true, .. } => this.save(window, cx),
            _ => {}
        })
        .detach();
        for (input, field) in [(&from_time, Field::From), (&to_time, Field::To)] {
            cx.subscribe_in(input, window, move |this: &mut Detail, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Blur => this.take_time(field, window, cx),
                InputEvent::PressEnter { .. } => {
                    this.take_time(field, window, cx);
                    this.save(window, cx);
                }
                _ => {}
            })
            .detach();
        }
        Self { target, was, draft, title, place, notes, from_time, to_time, future: false, picking: None, picking_gone: None, menus: Menus::default(), anchors: Anchors::default(), done: false }
    }

    pub(crate) fn focus_title(&self, window: &mut Window, cx: &mut App) {
        let focus = self.title.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.title.update(cx, |s, cx| s.select_all(window, cx));
    }
}

impl Detail {
    /// The words of the editor's fields into its draft, as they are typed.
    fn take_words(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        let (title, place, notes) = (e.title.read(cx).value().to_string(), e.place.read(cx).value().to_string(), e.notes.read(cx).value().to_string());
        match &mut e.draft {
            Draft::Event(d) => {
                (d.title, d.location, d.notes) = (title, place, notes);
            }
            Draft::Reminder(d) => {
                (d.title, d.notes) = (title, notes);
            }
        }
        cx.notify();
    }

    /// A time field read as it is left: a time it understands is taken and
    /// written back as the system writes it, and anything else goes back to
    /// the time it had.
    fn take_time(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        let input = if field == Field::To { e.to_time.clone() } else { e.from_time.clone() };
        let typed = parse_time(&input.read(cx).value());
        match &mut e.draft {
            Draft::Event(d) => {
                if let Some(m) = typed {
                    if field == Field::To {
                        d.move_end(Moment { day: d.to.day, minute: m });
                    } else {
                        d.move_start(Moment { day: d.from.day, minute: m });
                    }
                }
            }
            Draft::Reminder(d) => {
                if typed.is_some() && d.due.is_some() {
                    d.set_time(typed);
                }
            }
        }
        self.show_times(window, cx);
    }

    /// The time fields written again from the draft.
    fn show_times(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_ref() else { return };
        let (from, to) = match &e.draft {
            Draft::Event(d) => (d.from.minute, d.to.minute),
            Draft::Reminder(d) => (d.due.and_then(|d| d.minute()).unwrap_or(toki_core::edit::FIRST_HOUR), 0),
        };
        for (input, m) in [(e.from_time.clone(), from), (e.to_time.clone(), to)] {
            let text = time_text(m);
            if input.read(cx).value() != text {
                input.update(cx, |s, cx| s.set_value(text, window, cx));
            }
        }
        cx.notify();
    }

    /// What the editor holds, written: the details go once the system has it.
    pub(crate) fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_none_or(|e| e.done) {
            return;
        }
        self.take_words(cx);
        for field in [Field::From, Field::To] {
            let focused = self.editor.as_ref().is_some_and(|e| (if field == Field::To { &e.to_time } else { &e.from_time }).read(cx).focus_handle(cx).is_focused(window));
            if focused {
                self.take_time(field, window, cx);
            }
        }
        let Some(e) = self.editor.as_ref() else { return };
        let mut draft = e.draft.clone();
        // Nothing typed for a name: the name a new one is shown with.
        match &mut draft {
            Draft::Event(d) if d.title.trim().is_empty() => d.title = t("New Event").into(),
            Draft::Reminder(d) if d.title.trim().is_empty() => d.title = t("New Reminder").into(),
            _ => {}
        }
        if let Draft::Event(d) = &draft {
            if !d.fits() {
                return;
            }
        }
        let (target, was, future) = (e.target.clone(), e.was.clone(), e.future && e.target.repeats());
        if let Some(e) = self.editor.as_mut() {
            e.done = true;
        }
        // Nothing changed: nothing to write.
        let same = was.as_ref() == Some(&draft);
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                m.detail_editing = false;
                if !same {
                    m.write(target, was, draft, future, cx);
                }
                m.close_detail(cx);
            });
        });
    }

    /// The editor put away, nothing written.
    pub(crate) fn cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.editor.as_mut() {
            e.done = true;
        }
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                m.detail_editing = false;
                m.close_detail(cx);
            });
        });
    }

    fn edit(&mut self, change: impl FnOnce(&mut Draft), cx: &mut Context<Self>) {
        if let Some(e) = self.editor.as_mut() {
            change(&mut e.draft);
            cx.notify();
        }
    }

    /// A choice from one of the editor's lists.
    fn editor_pick(&mut self, what: &'static str, id: SharedString, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        e.menus.close(cx);
        let id = id.to_string();
        match (&mut e.draft, what) {
            (Draft::Event(d), "calendar") => d.calendar = id,
            (Draft::Reminder(d), "calendar") => d.list = id,
            (Draft::Event(d), "repeat") => d.repeat = repeat_of(&id, d.repeat),
            (Draft::Reminder(d), "repeat") => d.repeat = repeat_of(&id, d.repeat),
            (Draft::Event(d), "alert") => d.alert = id.parse().ok(),
            (Draft::Reminder(d), "priority") => d.priority = id.parse().unwrap_or(0),
            _ => {}
        }
        cx.notify();
    }

    /// A list dropped from under a field, or put away by a second press.
    fn drop_list(&mut self, what: &'static str, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.shut_days(cx);
        let Some(e) = self.editor.as_mut() else { return };
        if e.menus.open.as_ref().is_some_and(|m| m.what == what) {
            e.menus.close(cx);
        } else if let Some(b) = e.anchors.borrow().get(what).copied() {
            e.menus.show_under(what, b, entries);
        }
        cx.notify();
    }

    fn shut_days(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        if let Some(p) = e.picking.take() {
            e.picking_gone = Some((p, Instant::now()));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(crate::widgets::MENU_OUT + Duration::from_millis(20)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }

    /// The list of days under a date field, or put away by a second press.
    fn drop_days(&mut self, field: Field, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        e.menus.close(cx);
        if e.picking.as_ref().is_some_and(|p| p.field == field) {
            self.shut_days(cx);
            return;
        }
        let key = match field {
            Field::From => "from-day",
            Field::To => "to-day",
            Field::Due => "due-day",
        };
        let Some(b) = e.anchors.borrow().get(key).copied() else { return };
        let day = match (&e.draft, field) {
            (Draft::Event(d), Field::To) => d.to.day,
            (Draft::Event(d), _) => d.from.day,
            (Draft::Reminder(d), _) => d.due.map_or(self.today(cx), |d| d.on()),
        };
        self.shut_days(cx);
        if let Some(e) = self.editor.as_mut() {
            // Under the field, its right edge at the field's, so it stays
            // on the card.
            let left = (b.right() - px(DAYS_W)).max(px(8.));
            e.picking = Some(Picking { field, month: month_from(day, 0), at: point(left, b.bottom() + px(4.)), born: Rc::default() });
        }
        cx.notify();
    }

    pub(crate) fn editor_has_days(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.picking.is_some())
    }

    /// The editor's lists put away.
    pub(crate) fn shut_lists(&mut self, cx: &mut Context<Self>) {
        if let Some(e) = self.editor.as_mut() {
            e.menus.close(cx);
        }
        self.shut_days(cx);
        cx.notify();
    }

    /// For a script: the editor filled as a person fills it.
    pub(crate) fn probe(&mut self, name: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_ref() else { return };
        let set = |input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut Context<Self>| {
            let value = value.to_string();
            input.update(cx, |s, cx| s.set_value(value, window, cx));
        };
        match name {
            "type" => {
                let title = e.title.clone();
                set(&title, value, window, cx);
                self.take_words(cx);
            }
            "place" => {
                let place = e.place.clone();
                set(&place, value, window, cx);
                self.take_words(cx);
            }
            "starts" | "ends" => {
                let (input, field) = if name == "ends" { (e.to_time.clone(), Field::To) } else { (e.from_time.clone(), Field::From) };
                set(&input, value, window, cx);
                self.take_time(field, window, cx);
            }
            "allday" => self.edit(|d| if let Draft::Event(d) = d { d.all_day = !d.all_day }, cx),
            "repeat" => self.editor_pick("repeat", value.to_string().into(), cx),
            "alert" => self.editor_pick("alert", value.to_string().into(), cx),
            "days" => self.drop_days(if matches!(e.draft, Draft::Reminder(_)) { Field::Due } else { Field::From }, cx),
            "focus" => eprintln!("toki: field {:?} has the keyboard", self.focused_field(window, cx)),
            "save" => self.save(window, cx),
            "cancel" => self.cancel(cx),
            _ => {}
        }
    }

    /// The editor's fields in the order Tab goes through them: those that
    /// take words now.
    fn fields(&self) -> Vec<FocusHandleOf> {
        let Some(e) = self.editor.as_ref() else { return Vec::new() };
        match &e.draft {
            Draft::Event(d) if d.all_day => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Input(e.place.clone()), FocusHandleOf::Area(e.notes.clone())],
            Draft::Event(_) => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Input(e.from_time.clone()), FocusHandleOf::Input(e.to_time.clone()), FocusHandleOf::Input(e.place.clone()), FocusHandleOf::Area(e.notes.clone())],
            Draft::Reminder(d) if d.due.is_some_and(|d| d.time.is_some()) => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Input(e.from_time.clone()), FocusHandleOf::Area(e.notes.clone())],
            Draft::Reminder(_) => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Area(e.notes.clone())],
        }
    }

    /// Tab: the keyboard to the next field, or with ⇧ the one before, round
    /// and round. A time left is read as it goes (`take_time`).
    pub(crate) fn step_field(&mut self, by: i32, window: &mut Window, cx: &mut Context<Self>) {
        let all: Vec<FocusHandle> = self.fields().iter().map(|f| f.handle(cx)).collect();
        if all.is_empty() {
            return;
        }
        let at = all.iter().position(|f| f.is_focused(window)).map_or(0, |i| (i as i32 + by).rem_euclid(all.len() as i32) as usize);
        window.focus(&all[at], cx);
        cx.notify();
    }

    /// Which field has the keyboard, for a script: its place in Tab's order.
    pub(crate) fn focused_field(&self, window: &Window, cx: &App) -> Option<usize> {
        self.fields().iter().position(|f| f.handle(cx).is_focused(window))
    }

    fn today(&self, cx: &App) -> Day {
        self.toki.upgrade().map_or_else(|| crate::sys::moment(crate::sys::now()).day, |m| m.read(cx).today)
    }

    /// A day chosen from the list of days.
    fn pick_day(&mut self, field: Field, day: Day, cx: &mut Context<Self>) {
        self.edit(
            |draft| match (draft, field) {
                (Draft::Event(d), Field::To) => d.move_end(Moment { day, minute: d.to.minute }),
                (Draft::Event(d), _) => d.move_start(Moment { day, minute: d.from.minute }),
                (Draft::Reminder(d), _) => d.set_day(Some(day)),
            },
            cx,
        );
        self.shut_days(cx);
    }

    /// The editor: what it is called at the top, each thing it has on a
    /// line of its own under a name, and at its foot the way out and in.
    pub(crate) fn editor_content(&mut self, toki: &Sources, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let Some(e) = self.editor.as_ref() else { return div() };
        let event = matches!(e.draft, Draft::Event(_));
        let line = |name: &'static str, control: AnyElement| h_flex().h(px(LINE_H)).items_center().gap(px(10.)).child(div().w(px(LABEL_W)).flex_shrink_0().text_size(px(12.5)).text_color(theme.muted_foreground).truncate().child(words(t(name)))).child(h_flex().flex_1().min_w_0().items_center().gap(px(6.)).child(control));
        let anchors = e.anchors.clone();
        let pill = |id: &'static str, mark: Option<AnyElement>, label: String, off: bool| -> Stateful<Div> {
            let key = format!("detail-{id}");
            let lit = if off { 0. } else { lit(&key).0 };
            h_flex()
                .id(id)
                .relative()
                .h(px(FIELD_H))
                .min_w_0()
                .px(px(9.))
                .gap(px(6.))
                .items_center()
                .rounded(px(7.))
                .border_1()
                .border_color(theme.foreground.opacity(0.16))
                .bg(theme.foreground.opacity(0.06 * lit))
                .text_size(px(12.5))
                .child(anchor(&anchors, id))
                .when(!off, |d| d.cursor_pointer().child(hover_layer(key)))
                .when(off, |d| d.opacity(0.4))
                .children(mark)
                .child(div().min_w_0().truncate().child(words(label)))
                .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(12.)).text_color(theme.muted_foreground))
        };
        let field = |input: &Entity<InputState>, off: bool, w: Option<f32>| -> Div {
            div()
                .h(px(FIELD_H))
                .map(|d| match w {
                    Some(w) => d.w(px(w)).flex_shrink_0(),
                    None => d.flex_1().min_w_0(),
                })
                .px(px(8.))
                .flex()
                .items_center()
                .rounded(px(7.))
                .border_1()
                .border_color(theme.foreground.opacity(0.16))
                .text_size(px(12.5))
                .when(off, |d| d.opacity(0.4))
                .child(Input::new(input).appearance(false).bordered(false).px_0().with_size(Size::Small).disabled(off))
        };
        let dot = |id: &str| toki.source(id).map(|s| div().size(px(8.)).flex_shrink_0().rounded_full().bg(seen(color(s), theme)).into_any_element());
        let title = div().pb(px(6.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(Input::new(&e.title).appearance(false).bordered(false).px_0().with_size(Size::Large));
        let mut lines: Vec<AnyElement> = Vec::new();
        let source_id = match &e.draft {
            Draft::Event(d) => d.calendar.clone(),
            Draft::Reminder(d) => d.list.clone(),
        };
        let sources: Vec<toki_core::agenda::Source> = (if event { &toki.calendars } else { &toki.lists }).iter().filter(|s| s.writable).cloned().collect();
        let source_name = toki.source(&source_id).map(|s| s.title.clone()).unwrap_or_default();
        let entries: Vec<Entry> = sources.iter().map(|s| Entry::Dot { id: s.id.clone().into(), color: seen(color(s), theme), label: s.title.clone().into(), chosen: s.id == source_id }).collect();
        lines.push(
            line(
                if event { phrase("Calendar") } else { phrase("List") },
                pill("calendar", dot(&source_id), source_name, sources.len() < 2 && !e.target.is_new())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.drop_list("calendar", entries.clone(), cx);
                    }))
                    .into_any_element(),
            )
            .into_any_element(),
        );
        let repeat_entries = |current: Option<(Every, u32)>| -> Vec<Entry> {
            let mut all: Vec<(String, String)> = vec![("never".into(), t("Never").into()), ("day".into(), t("Daily").into()), ("week".into(), t("Weekly").into()), ("month".into(), t("Monthly").into()), ("year".into(), t("Yearly").into())];
            if let Some((every, n)) = current.filter(|(_, n)| *n > 1) {
                all.push(("kept".into(), group_name(toki_core::agenda::Group::Each(every, n))));
            }
            let chosen = repeat_key(current);
            all.into_iter().map(|(id, label)| Entry::Choice { chosen: id == chosen, id: id.into(), icon: "icons/refresh.svg", label: label.into(), picture: false }).collect()
        };
        match &e.draft {
            Draft::Event(d) => {
                let all_day = d.all_day;
                lines.push(line(phrase("All day"), self.motion.switch("all-day", all_day, Rc::new(|this: &mut Detail, on, _, cx| this.edit(|d| if let Draft::Event(d) = d { d.all_day = on }, cx)), cx)).into_any_element());
                for (name, f, day, input) in [(phrase("Starts"), Field::From, d.from.day, &e.from_time), (phrase("Ends"), Field::To, d.to.day, &e.to_time)] {
                    let key = if f == Field::To { "to-day" } else { "from-day" };
                    let date = pill(key, None, day_text(if day.year == toki.today.year { Shape::Short } else { Shape::ShortYear }, day), false).flex_1().on_click(cx.listener(move |this, _, _, cx| this.drop_days(f, cx)));
                    lines.push(line(name, h_flex().flex_1().min_w_0().gap(px(6.)).child(date).child(field(input, all_day, Some(TIME_W))).into_any_element()).into_any_element());
                }
                let repeats = repeat_entries(d.repeat);
                lines.push(line(phrase("Repeat"), pill("repeat", None, repeat_name(d.repeat), false).on_click(cx.listener(move |this, _, _, cx| this.drop_list("repeat", repeats.clone(), cx))).into_any_element()).into_any_element());
                let alerts = alert_entries(d.alert, all_day);
                lines.push(line(phrase("Alert"), pill("alert", None, alert_name(d.alert, all_day), false).on_click(cx.listener(move |this, _, _, cx| this.drop_list("alert", alerts.clone(), cx))).into_any_element()).into_any_element());
                lines.push(line(phrase("Place"), field(&e.place, false, None).into_any_element()).into_any_element());
            }
            Draft::Reminder(d) => {
                let dated = d.due.is_some();
                let timed = d.due.is_some_and(|d| d.time.is_some());
                let today = toki.today;
                let date = pill("due-day", None, d.due.map_or_else(|| day_text(Shape::Medium, today), |d| day_text(Shape::Medium, d.on())), !dated).flex_1().when(dated, |p| p.on_click(cx.listener(|this, _, _, cx| this.drop_days(Field::Due, cx))));
                let turn_date = self.motion.switch("dated", dated, Rc::new(move |this: &mut Detail, on, window, cx| {
                    this.edit(|d| if let Draft::Reminder(d) = d { d.set_day(on.then_some(today)) }, cx);
                    this.show_times(window, cx);
                }), cx);
                lines.push(line(phrase("Date"), h_flex().flex_1().min_w_0().gap(px(8.)).child(turn_date).child(date).into_any_element()).into_any_element());
                let turn_time = self.motion.switch("timed", timed, Rc::new(move |this: &mut Detail, on, window, cx| {
                    this.edit(|d| if let Draft::Reminder(d) = d { d.set_time(on.then_some(toki_core::edit::FIRST_HOUR)) }, cx);
                    this.show_times(window, cx);
                }), cx);
                let turn_time = div().when(!dated, |d| d.opacity(0.4)).child(turn_time);
                lines.push(line(phrase("Time"), h_flex().flex_1().min_w_0().gap(px(8.)).child(turn_time).child(field(&e.from_time, !timed, Some(TIME_W))).into_any_element()).into_any_element());
                let repeats = repeat_entries(d.repeat);
                lines.push(line(phrase("Repeat"), pill("repeat", None, repeat_name(d.repeat), !dated).when(dated, |p| p.on_click(cx.listener(move |this, _, _, cx| this.drop_list("repeat", repeats.clone(), cx)))).into_any_element()).into_any_element());
                let priorities = priority_entries(d.priority);
                lines.push(line(phrase("Priority"), pill("priority", None, priority_name(d.priority).to_string(), false).on_click(cx.listener(move |this, _, _, cx| this.drop_list("priority", priorities.clone(), cx))).into_any_element()).into_any_element());
            }
        }
        // A repeating event: this time alone, or it and every one after.
        if e.target.repeats() {
            let current = if e.future { "future" } else { "this" };
            let span = self.motion.segmented("span", vec![("this", "", t("This Event").into()), ("future", "", t("All Future Events").into())], current, true, Rc::new(|this: &mut Detail, key, _, cx| {
                if let Some(e) = this.editor.as_mut() {
                    e.future = key == "future";
                }
                cx.notify();
            }), cx);
            lines.push(line(phrase("Changes"), span).into_any_element());
        }
        let notes = div().mt(px(6.)).px(px(8.)).py(px(5.)).rounded(px(7.)).border_1().border_color(theme.foreground.opacity(0.16)).text_size(px(12.5)).child(Textarea::new(&e.notes).appearance(false).bordered(false));
        let fits = match &e.draft {
            Draft::Event(d) => d.fits(),
            Draft::Reminder(_) => true,
        };
        let foot = h_flex()
            .mt(px(14.))
            .gap(px(8.))
            .items_center()
            .child(div().flex_1())
            .child(choice_pill("editor-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, theme).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.cancel(cx);
            })))
            .child(choice_pill("editor-save", "icons/check.svg", t("Save"), Press::Primary, !fits, theme).when(fits, |p| {
                p.on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.save(window, cx);
                }))
            }));
        v_flex().p(px(16.)).child(title).child(div().h(px(1.)).mb(px(4.)).bg(crate::card::line(theme))).children(lines).child(notes).child(foot)
    }

    /// The editor's lists over its window: the one dropped from a field,
    /// or the days.
    pub(crate) fn editor_overlays(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(e) = self.editor.as_ref() else { return Vec::new() };
        let mut out = Vec::new();
        let pick = Rc::new(|this: &mut Detail, what: &'static str, id: SharedString, _: &mut Window, cx: &mut Context<Detail>| this.editor_pick(what, id, cx));
        let close = Rc::new(|this: &mut Detail, cx: &mut Context<Detail>| {
            if let Some(e) = this.editor.as_mut() {
                e.menus.close(cx);
            }
            cx.notify();
        });
        out.extend(e.menus.render(pick, close, cx));
        let today = self.today(cx);
        let week_start = self.toki.upgrade().map_or(1, |m| m.read(cx).week_start());
        let Some(e) = self.editor.as_ref() else { return out };
        let (open, gone) = (e.picking.clone(), e.picking_gone.clone());
        let chosen = |field: Field| match (&e.draft, field) {
            (Draft::Event(d), Field::To) => Some(d.to.day),
            (Draft::Event(d), _) => Some(d.from.day),
            (Draft::Reminder(d), _) => d.due.map(|d| d.on()),
        };
        let drawn = match (open, gone) {
            (Some(p), _) => Some((chosen(p.field), p, None)),
            (None, Some((p, at))) if at.elapsed() < crate::widgets::MENU_OUT => Some((chosen(p.field), p, Some(at.elapsed()))),
            _ => None,
        };
        if let Some((chosen, p, going)) = drawn {
            let body = days(&p, chosen, today, week_start, going.is_none(), cx);
            let close = Rc::new(|this: &mut Detail, cx: &mut Context<Detail>| {
                this.shut_days(cx);
                cx.notify();
            });
            out.push(crate::menu::float(body, p.at, &p.born, going, close, cx));
        }
        out
    }
}

/// The list of days a date field drops: its month's name between the ways
/// to the months beside it, the days' letters, and the days.
fn days(p: &Picking, chosen: Option<Day>, today: Day, week_start: u8, live: bool, cx: &mut Context<Detail>) -> Div {
    let theme = cx.theme().clone();
    let field = p.field;
    let month = p.month;
    let step = |id: &'static str, icon: &'static str, by: i32, cx: &mut Context<Detail>| {
        let key = format!("detail-{id}");
        div()
            .id(id)
            .relative()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .bg(theme.foreground.opacity(0.07 * lit(&key).0))
            .child(hover_layer(key))
            .when(live, |d| {
                d.on_click(cx.listener(move |this: &mut Detail, _, window, cx| {
                    swallow_click(window, cx);
                    if let Some(p) = this.editor.as_mut().and_then(|e| e.picking.as_mut()) {
                        p.month = month_from(p.month, by);
                    }
                    cx.notify();
                }))
            })
            .child(Icon::default().path(icon).with_size(px(13.)).text_color(theme.muted_foreground))
    };
    let head = h_flex().h(px(28.)).items_center().justify_between().child(step("days-before", "icons/chevron-left.svg", -1, cx)).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(words(day_text(Shape::Month, month)))).child(step("days-after", "icons/chevron-right.svg", 1, cx));
    let letters = crate::sys::weekday_letters();
    let week = h_flex().children((0..7).map(|n| div().w(px(CELL_W)).flex().justify_center().text_size(px(10.5)).text_color(theme.muted_foreground).child(words(letters.get((n + usize::from(week_start)) % 7).cloned().unwrap_or_default()))));
    let all = grid(month, week_start);
    let rows = all.chunks(7).map(|row| {
        h_flex().children(row.iter().map(|day| {
            let day = *day;
            let key = format!("detail-pick-{}", day.number());
            let (on, here, inside) = (chosen == Some(day), day == today, day.month == month.month);
            let ground = if on { theme.primary } else { theme.foreground.opacity(0.07 * lit(&key).0) };
            div()
                .id(("pick", day.number() as usize))
                .relative()
                .w(px(CELL_W))
                .h(px(CELL_H))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(hover_layer(key))
                .child(div().absolute().size(px(24.)).rounded_full().bg(ground))
                .child(div().relative().text_size(px(12.)).text_color(if on { theme.primary_foreground } else if here { theme.primary } else { theme.foreground }).when(here && !on, |d| d.font_weight(FontWeight::BOLD)).when(!inside && !on, |d| d.opacity(0.4)).child(day.day.to_string()))
                .when(live, |d| {
                    d.on_click(cx.listener(move |this: &mut Detail, _, window, cx| {
                        swallow_click(window, cx);
                        this.pick_day(field, day, cx);
                    }))
                })
        }))
    });
    v_flex().p(px(8.)).gap(px(2.)).child(head).child(week).children(rows)
}

fn repeat_key(r: Option<(Every, u32)>) -> &'static str {
    match r {
        None => "never",
        Some((_, n)) if n > 1 => "kept",
        Some((Every::Day, _)) => "day",
        Some((Every::Week, _)) => "week",
        Some((Every::Month, _)) => "month",
        Some((Every::Year, _)) => "year",
    }
}

fn repeat_of(key: &str, was: Option<(Every, u32)>) -> Option<(Every, u32)> {
    match key {
        "day" => Some((Every::Day, 1)),
        "week" => Some((Every::Week, 1)),
        "month" => Some((Every::Month, 1)),
        "year" => Some((Every::Year, 1)),
        "kept" => was,
        _ => None,
    }
}

fn repeat_name(r: Option<(Every, u32)>) -> String {
    match r {
        None => t("Never").into(),
        Some((every, n)) => group_name(toki_core::agenda::Group::Each(every, n)),
    }
}

/// The alerts the editor offers, in minutes before an event: for one all
/// day, nine on its day and nine on the day before.
const ALERTS: [i32; 7] = [0, 5, 10, 15, 30, 60, 1440];
const ALL_DAY_ALERTS: [i32; 2] = [-540, 900];

fn alert_entries(current: Option<i32>, all_day: bool) -> Vec<Entry> {
    let mut all: Vec<Option<i32>> = vec![None];
    all.extend(if all_day { ALL_DAY_ALERTS.to_vec() } else { ALERTS.to_vec() }.into_iter().map(Some));
    if current.is_some() && !all.contains(&current) {
        all.push(current);
    }
    all.into_iter().map(|a| Entry::Choice { id: a.map_or("none".into(), |m| m.to_string()).into(), icon: "icons/bell.svg", label: alert_name(a, all_day).into(), picture: false, chosen: a == current }).collect()
}

/// An alert in words.
pub(crate) fn alert_name(alert: Option<i32>, all_day: bool) -> String {
    let Some(m) = alert else { return t("None").into() };
    if all_day && m <= 0 {
        return tf("On the day at {time}", &[("time", &time_text((-m) as u16))]);
    }
    if all_day && m < 1440 {
        return tf("The day before at {time}", &[("time", &time_text((1440 - m) as u16))]);
    }
    match m {
        0 => t("At the time").into(),
        m if m < 0 => tf("{n} minutes after", &[("n", &-m)]),
        60 => t("1 hour before").into(),
        1440 => t("1 day before").into(),
        m if m % 1440 == 0 => tf("{n} days before", &[("n", &(m / 1440))]),
        m if m % 60 == 0 => tf("{n} hours before", &[("n", &(m / 60))]),
        m => tf("{n} minutes before", &[("n", &m)]),
    }
}

fn priority_entries(current: u8) -> Vec<Entry> {
    [0u8, 9, 5, 1].into_iter().map(|p| Entry::Choice { id: p.to_string().into(), icon: "icons/flag.svg", label: priority_name(p).into(), picture: false, chosen: priority_name(p) == priority_name(current) }).collect()
}

fn priority_name(p: u8) -> &'static str {
    match p {
        1..=4 => t("High"),
        5 => t("Medium"),
        6..=9 => t("Low"),
        _ => t("None"),
    }
}

