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
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _, Size, Theme};

use toki_core::agenda::{Due, Event, Every, Moment, Reminder};
use toki_core::day::{grid, month_from, Day};
use toki_core::edit::{parse_time, EventDraft, EventZone, ReminderDraft};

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

    pub(crate) fn is_new(&self) -> bool {
        matches!(self, Target::NewEvent | Target::NewReminder)
    }

    pub(crate) fn repeats(&self) -> bool {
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
    /// A time of a repeating reminder put away, the reminder moved on to
    /// its next: taken back by its due again, which made-up days keep here.
    Skip(String, Option<Due>),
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
pub(crate) enum Way {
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
            if mine {
                entries.extend([Entry::Rule, danger("delete", "icons/trash.svg", t("Delete Event"))]);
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
            if mine {
                entries.extend([Entry::Rule, danger("delete", "icons/trash.svg", t("Delete Reminder"))]);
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

    /// Both sections, over the switch at the sidebar's foot, the one shown
    /// ticked; a press on the switch while they show puts them away.
    pub(crate) fn show_sections(&mut self, cx: &mut Context<Self>) {
        if self.menus.open.is_some() && matches!(self.menu_on, Some(MenuOn::Sections)) {
            self.menus.close(cx);
            self.menu_on = None;
            cx.notify();
            return;
        }
        let Some(over) = self.main.places.borrow().get("main:section-switch").copied() else { return };
        let shown = self.section();
        let entries = ["calendars", "reminders"].into_iter().map(|s| {
            let (icon, label) = crate::shell::section_look(s);
            Entry::Choice { id: s.into(), icon, label: t(label).into(), picture: false, chosen: s == shown }
        }).collect();
        self.menu_on = Some(MenuOn::Sections);
        self.menu_place = None;
        self.menus.show_over("card", over, entries);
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
                    entries.push(danger("stop-sharing", "icons/user-x.svg", t("Stop Sharing…")));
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
                entries.push(danger("unsubscribe", "icons/trash.svg", t("Unsubscribe")));
            } else if s.writable && s.mine() && s.owner.is_none() {
                entries.push(danger("delete-source", "icons/trash.svg", t("Delete")));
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
            (MenuOn::Sections, which) => self.go_section(which, cx),
            (MenuOn::Zone, "system") => self.set_zone(None, cx),
            (MenuOn::Zone, "more") => self.show_zones_all(cx),
            (MenuOn::Zone, zone) => self.set_zone(Some(zone.to_string()), cx),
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
                self.open_new_source(card == "calendars", None, false, None, place, cx)
            }
            (MenuOn::Group(events, account), "new-calendar" | "new-list") => {
                let place = self.main_anchor.clone().unwrap_or_else(|| "main:new".into());
                self.open_new_source(events, Some(account), false, None, place, cx)
            }
            (MenuOn::Card(_) | MenuOn::Group(..), "subscribe") => {
                let place = self.main_anchor.clone().unwrap_or_else(|| "main:new".into());
                self.open_new_source(true, None, true, None, place, cx)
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
        if let Some(other) = crate::second::full(self.second(), day) {
            words = format!("{words} {other}");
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
        if let Some((target, was, draft)) = self.edit_of(&key) {
            self.open_editor(key, target, was, draft, cx);
        }
    }

    /// What the editor holds for a row's event or reminder: where it
    /// writes, what it was, and the draft.
    pub(crate) fn edit_of(&self, key: &str) -> Option<(Target, Option<Draft>, Draft)> {
        if let Some(e) = self.events.iter().find(|e| event_key(e) == key && !e.fixed) {
            let d = crate::sys::event_draft(e);
            Some((Target::of_event(e), Some(Draft::Event(d.clone())), Draft::Event(d)))
        } else {
            self.reminders.iter().find(|r| row_key(r) == key).map(|r| {
                let d = ReminderDraft::of(r);
                (Target::Reminder { id: r.id.clone() }, Some(Draft::Reminder(d.clone())), Draft::Reminder(d))
            })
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
            let (at, draft) = (Target::of_event(e), Draft::Event(crate::sys::event_draft(e)));
            self.remove(at, draft, false, cx);
        } else if let Some(r) = self.reminders.iter().find(|r| row_key(r) == key) {
            if r.repeats.is_some() && r.due.is_some() && !r.done {
                self.open_asking(key, cx);
                return;
            }
            let (at, draft) = (Target::Reminder { id: r.id.clone() }, Draft::Reminder(ReminderDraft::of(r)));
            self.remove(at, draft, false, cx);
        }
    }

    /// This time of a repeating reminder put away, as the system's
    /// Reminders does: the reminder moved on to its next time. With `back`,
    /// the time skipped brought back (`back` holds its due for made-up
    /// days, which have no store to keep it).
    pub(crate) fn skip(&mut self, id: String, back: Option<Option<Due>>, way: Way, cx: &mut Context<Self>) {
        let Some(r) = self.reminders.iter().find(|r| r.id == id).cloned() else { return };
        self.writing = true;
        let was = r.due;
        let asked: Task<Result<(), String>> = match self.store.clone() {
            Some(store) => {
                let (id, undoing) = (id.clone(), back.is_some());
                let rx = store.ask(move |held| if undoing { held.unskip(&id) } else { held.skip(&id) });
                cx.background_spawn(async move { rx.await.unwrap_or_else(|_| Err("the calendar went away".into())) })
            }
            None => {
                let due = match back {
                    Some(due) => due,
                    None => r.due.zip(r.repeats).map(|(d, (every, n))| d.next(every, n)),
                };
                let mut now = self.reminders.clone();
                now.iter_mut().filter(|x| x.id == id).for_each(|x| x.due = due);
                self.reminders = now;
                Task::ready(Ok(()))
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
                    Ok(()) => {
                        let op = Op::Skip(id, was);
                        match way {
                            Way::Done => {
                                this.redo.clear();
                                this.undo.push(op);
                                this.notice = Some((t("Deleted. ⌘Z brings it back.").into(), Cell::default()));
                                this.notice_quiet = true;
                            }
                            Way::Undone => this.redo.push(op),
                            Way::Redone => this.undo.push(op),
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
            Some(Op::Skip(id, was)) => self.skip(id, Some(was), Way::Undone, cx),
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
            Some(Op::Skip(id, _)) => self.skip(id, None, Way::Redone, cx),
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
                let (start, end) = (seconds(d.from, d.all_day, &d.zone), seconds(if d.all_day { toki_core::edit::later(Moment { day: d.to.day, minute: 0 }, 1440) } else { d.to }, d.all_day, &d.zone));
                let zone = match &d.zone {
                    toki_core::edit::EventZone::In(z) => Some(z.clone()),
                    toki_core::edit::EventZone::Shown => Some(crate::sys::shown_zone()),
                    toki_core::edit::EventZone::Floating => None,
                };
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
                let e = Event { id: id.clone(), source: d.calendar.clone(), title: d.title.clone(), location: Some(d.location.clone()).filter(|l| !l.is_empty()), notes: Some(d.notes.clone()).filter(|n| !n.is_empty()), url: Some(d.url.clone()).filter(|u| !u.is_empty()), all_day: d.all_day, start, end, from: crate::sys::moment(start), to: crate::sys::moment(end), repeats: d.repeat, canceled: false, on_map: false, alerts: d.alerts.clone(), fixed: false, zone, invite: None, people: Vec::new(), meeting: None };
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
                let r = Reminder { id: id.clone(), source: d.list.clone(), title: d.title.clone(), notes: Some(d.notes.clone()).filter(|n| !n.is_empty()), url: Some(d.url.clone()).filter(|u| !u.is_empty()), priority: d.priority, due: d.due, repeats: d.repeat, alert: d.alert, done: false };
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

/// A moment of a draft in seconds since 1970, on the clocks of its zone; a
/// day that lasts all of it from its first moment.
fn seconds(m: Moment, all_day: bool, zone: &toki_core::edit::EventZone) -> f64 {
    if all_day { crate::sys::begins(m.day) } else { crate::sys::draft_seconds(m, zone) }
}

/// What the details' window draws from the calendar's state, taken once a
/// frame: the window's own context is borrowed while it draws.
pub(crate) struct Sources {
    pub calendars: Vec<toki_core::agenda::Source>,
    pub lists: Vec<toki_core::agenda::Source>,
    pub today: Day,
    /// The zones chosen last, for the short list of an event's zones.
    pub zones: Vec<String>,
    /// The second calendar, where it is shown.
    pub second: Option<crate::second::Second>,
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
    /// The switch at the sidebar's foot: the calendar or the reminders.
    Sections,
    /// The time zone the calendar is in.
    Zone,
}

/// The zones an event's hours may be in, few: the one the calendar is
/// shown in, its own and those chosen last, two besides, and More…, which
/// opens the whole table (`zone_table`).
fn zone_entries(current: &EventZone, recent: &[String]) -> Vec<Entry> {
    let shown = crate::sys::shown_zone();
    let lead = |z: &str| SharedString::from(crate::sys::offset_text(crate::sys::zone_offset(Some(z))));
    let is_shown = matches!(current, EventZone::Shown) || matches!(current, EventZone::In(z) if *z == shown);
    let mut entries = vec![Entry::Lead { id: "shown".into(), lead: lead(&shown), label: zone_words(&shown).0.into(), note: zone_words(&shown).1.into(), chosen: is_shown }];
    let own = match current {
        EventZone::In(z) => Some(z.clone()),
        _ => None,
    };
    let mut others: Vec<String> = Vec::new();
    for z in own.iter().chain(recent) {
        if *z != shown && !others.contains(z) {
            others.push(z.clone());
        }
    }
    others.truncate(2);
    entries.extend(others.into_iter().map(|z| Entry::Lead { lead: lead(&z), label: zone_words(&z).0.into(), note: zone_words(&z).1.into(), chosen: !is_shown && matches!(current, EventZone::In(c) if *c == z), id: z.into() }));
    entries.push(Entry::Rule);
    entries.push(Entry::Choice { id: "more".into(), icon: "icons/globe.svg", label: t("More…").into(), picture: false, chosen: false });
    entries
}

/// The whole table of zones, from More…: the one the calendar is shown in
/// at the top, then the world's, a city each, from the farthest behind UTC
/// to the farthest ahead.
fn zone_table(current: &EventZone) -> Vec<Entry> {
    let shown = crate::sys::shown_zone();
    let lead = |z: &str| SharedString::from(crate::sys::offset_text(crate::sys::zone_offset(Some(z))));
    let is_shown = matches!(current, EventZone::Shown) || matches!(current, EventZone::In(z) if *z == shown);
    let mut entries = vec![Entry::Lead { id: "shown".into(), lead: lead(&shown), label: zone_words(&shown).0.into(), note: zone_words(&shown).1.into(), chosen: is_shown }, Entry::Rule];
    let mut names: Vec<String> = crate::sys::ZONES.iter().map(|z| z.to_string()).filter(|z| *z != shown).collect();
    if let EventZone::In(z) = current {
        if !names.contains(z) && *z != shown {
            names.push(z.clone());
        }
    }
    names.sort_by_key(|z| crate::sys::zone_offset(Some(z)));
    entries.extend(names.into_iter().map(|z| Entry::Lead { lead: lead(&z), label: zone_words(&z).0.into(), note: zone_words(&z).1.into(), chosen: !is_shown && matches!(current, EventZone::In(c) if *c == z), id: z.into() }));
    entries
}

/// A zone's line in a menu: its city, then its name beside it; a zone with
/// no city (GMT, an offset alone) by its name alone.
pub(crate) fn zone_words(z: &str) -> (String, String) {
    match crate::sys::zone_city(Some(z)) {
        city if city.is_empty() => (crate::sys::zone_name(Some(z)), String::new()),
        city => (city, crate::sys::zone_name(Some(z))),
    }
}

/// An event's zone as its field reads: the city and how far it is from
/// UTC, or a zone with no city (GMT, an offset alone) by its name; floating,
/// the one the calendar is shown in, quiet beside its switch.
fn zone_label(zone: &EventZone) -> String {
    let named = |z: &str| match crate::sys::zone_city(Some(z)) {
        city if city.is_empty() => crate::sys::zone_name(Some(z)),
        city => format!("{city} · {}", crate::sys::offset_text(crate::sys::zone_offset(Some(z)))),
    };
    match zone {
        EventZone::Floating | EventZone::Shown => named(&crate::sys::shown_zone()),
        EventZone::In(z) => named(z),
    }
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

/// A choice that cannot be taken back, in red.
fn danger(id: &'static str, icon: &'static str, label: &'static str) -> Entry {
    Entry::Danger { id: id.into(), icon, label: label.into() }
}

/// The calendars (or the lists) an event (or a reminder) may be moved to,
/// by their account, each under its name, as the sidebar has them and the
/// system's Calendar does (`toki_core::agenda::in_order`); `chosen` ticked.
pub(crate) fn source_entries(toki: &Sources, event: bool, chosen: &str, theme: &Theme) -> Vec<Entry> {
    let sources: Vec<&toki_core::agenda::Source> = (if event { &toki.calendars } else { &toki.lists }).iter().filter(|s| s.writable).collect();
    let several = sources.iter().any(|s| s.account != sources[0].account);
    let mut entries: Vec<Entry> = Vec::new();
    for (n, s) in sources.iter().enumerate() {
        if several && (n == 0 || sources[n - 1].account != s.account) {
            if n > 0 {
                entries.push(Entry::Rule);
            }
            entries.push(Entry::Head(if s.account.is_empty() { t(if event { "Calendars" } else { "Lists" }).into() } else { s.account.clone().into() }));
        }
        entries.push(Entry::Dot { id: s.id.clone().into(), color: seen(color(s), theme), label: s.title.clone().into(), chosen: s.id == chosen });
    }
    entries
}

// -- the editor's window ---------------------------------------------------------------------

/// The card an alert of one's own is asked in: its width, and its height
/// without the line for the time on the day.
const CUSTOM_W: f32 = 300.;
const CUSTOM_H: f32 = 108.;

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
    /// The time of day an all-day event's own alert sounds at.
    Alert,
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

actions!(toki_clock, [ClockUp, ClockDown]);

/// The context round each of a time's two fields, where Up and Down step
/// it (bound over the field's own Up and Down, `main.rs`).
pub(crate) const CLOCK: &str = "Clock";

/// A time's two fields, the hour on a clock of 12 and the minute, each
/// taking digits alone.
#[derive(Clone)]
pub(crate) struct Clock {
    hour: Entity<InputState>,
    minute: Entity<InputState>,
}

impl Clock {
    fn new(minute: Option<u16>, window: &mut Window, cx: &mut Context<Detail>) -> Self {
        let digits = |placeholder: &'static str, value: String, window: &mut Window, cx: &mut Context<Detail>| cx.new(|cx| InputState::new(window, cx).placeholder(placeholder).validate(|t, _| t.len() <= 2 && t.chars().all(|c| c.is_ascii_digit())).default_value(value));
        let (h, m) = clock_words(minute);
        Self { hour: digits("--", h, window, cx), minute: digits("--", m, window, cx) }
    }
}

/// A time's two fields heard: the hour goes on to the minute once it can
/// only be whole (two digits, or one no hour of two begins with); one digit
/// alone is read after a moment; leaving, or Return, reads it.
fn watch_clock(clock: &Clock, field: Field, window: &mut Window, cx: &mut Context<Detail>) {
    // The hour goes on to the minute once it can only be whole: two
    // digits, or one that no hour of two begins with.
    let minute = clock.minute.clone();
    cx.subscribe_in(&clock.hour, window, move |this: &mut Detail, input, ev: &InputEvent, window, cx| match ev {
        InputEvent::Change => {
            let text = input.read(cx).value().to_string();
            if text.len() == 2 || text.parse::<u16>().is_ok_and(|h| h >= 2) {
                this.take_time(field, false, window, cx);
                let focus = minute.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
                minute.update(cx, |s, cx| s.select_all(window, cx));
            } else if text.len() == 1 {
                this.take_after_a_while(field, false, input.clone(), text, window, cx);
            }
        }
        InputEvent::Blur => this.take_time(field, false, window, cx),
        InputEvent::PressEnter { .. } => {
            this.take_time(field, false, window, cx);
            this.enter_in_clock(field, window, cx);
        }
        _ => {}
    })
    .detach();
    cx.subscribe_in(&clock.minute, window, move |this: &mut Detail, input, ev: &InputEvent, window, cx| match ev {
        InputEvent::Change => {
            let text = input.read(cx).value().to_string();
            if text.len() == 2 {
                this.take_time(field, true, window, cx);
                input.update(cx, |s, cx| s.select_all(window, cx));
            } else if text.len() == 1 {
                this.take_after_a_while(field, true, input.clone(), text, window, cx);
            }
        }
        InputEvent::Blur => this.take_time(field, true, window, cx),
        InputEvent::PressEnter { .. } => {
            this.take_time(field, true, window, cx);
            this.enter_in_clock(field, window, cx);
        }
        _ => {}
    })
    .detach();
}

/// A time's words in its two fields: 3 and 05; nothing, without a time.
pub(crate) fn clock_words(minute: Option<u16>) -> (String, String) {
    minute.map_or((String::new(), String::new()), |m| (((m / 60 % 24 + 11) % 12 + 1).to_string(), format!("{:02}", m % 60)))
}

/// The hour typed read against the time it had: 1 to 12 in the half of
/// the day it was in, 13 to 23 and 0 on a clock of 24.
fn typed_hour(text: &str, was: Option<u16>) -> Option<u16> {
    let h: u16 = text.parse().ok()?;
    let pm = was.is_some_and(|m| m >= 720);
    let h24 = match h {
        0 => 0,
        1..=12 => h % 12 + if pm { 12 } else { 0 },
        13..=23 => h,
        _ => return None,
    };
    Some(h24 * 60 + was.map_or(0, |m| m % 60))
}

/// The minute typed, 0 to 59, in the hour the time had.
fn typed_minute(text: &str, was: Option<u16>) -> Option<u16> {
    let m: u16 = text.parse().ok().filter(|m| *m < 60)?;
    Some(was.map_or(toki_core::edit::FIRST_HOUR / 60 * 60, |w| w / 60 * 60) + m)
}

/// The units an alert of its own is counted in.
#[derive(Clone, Copy, PartialEq)]
enum Unit {
    Minutes,
    Hours,
    Days,
    Weeks,
}

impl Unit {
    fn minutes(self) -> i32 {
        match self {
            Unit::Minutes => 1,
            Unit::Hours => 60,
            Unit::Days => 1440,
            Unit::Weeks => 10080,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Unit::Minutes => "minutes",
            Unit::Hours => "hours",
            Unit::Days => "days",
            Unit::Weeks => "weeks",
        }
    }
}

/// An alert of the person's own, from Custom… at the foot of the alerts:
/// so many minutes, hours, days or weeks before, and for one all day the
/// time on that day, in a small card over the line it sets.
#[derive(Clone)]
pub(crate) struct Custom {
    slot: &'static str,
    amount: Entity<InputState>,
    unit: Unit,
    all_day: bool,
    at: u16,
    clock: Clock,
    place: Point<Pixels>,
    above: bool,
    born: Rc<Cell<Option<Instant>>>,
}

/// An alert of its own as the card asks it: how many, of what, and for
/// one all day the time on that day.
fn custom_parts(alert: Option<i32>, all_day: bool) -> (i32, Unit, u16) {
    match (alert, all_day) {
        (None, true) => (1, Unit::Days, 540),
        (Some(m), true) => {
            let days = if m <= 0 { 0 } else { (m + 1439) / 1440 };
            let at = (days * 1440 - m) as u16;
            if days > 0 && days % 7 == 0 { (days / 7, Unit::Weeks, at) } else { (days, Unit::Days, at) }
        }
        (None, false) => (15, Unit::Minutes, 540),
        (Some(m), false) => {
            let m = m.max(0);
            let unit = [Unit::Weeks, Unit::Days, Unit::Hours].into_iter().find(|u| m > 0 && m % u.minutes() == 0).unwrap_or(Unit::Minutes);
            (m / unit.minutes(), unit, 540)
        }
    }
}

/// The minutes before its start an alert of its own stands at.
fn custom_alert(n: i32, unit: Unit, all_day: bool, at: u16) -> i32 {
    if all_day { n * unit.minutes() - i32::from(at) } else { n * unit.minutes() }
}

pub(crate) struct Editor {
    pub target: Target,
    pub was: Option<Draft>,
    pub draft: Draft,
    /// The draft as the editor opened with it.
    first: Draft,
    title: Entity<InputState>,
    place: Entity<InputState>,
    notes: Entity<TextareaState>,
    link: Entity<InputState>,
    from_time: Clock,
    to_time: Clock,
    /// A repeating event's change for every time after this one too.
    pub future: bool,
    /// Something new as the other kind, as it was before the last switch
    /// from it: switched back, what only it has (a place, a list) is there
    /// again.
    other: Option<Draft>,
    picking: Option<Picking>,
    picking_gone: Option<(Picking, Instant)>,
    pub(crate) menus: Menus,
    anchors: Anchors,
    /// Written or put away already: a key heard twice (⌘↩ by the field
    /// and by the window) writes once.
    done: bool,
    /// A line for one more alert, asked by its plus and not chosen yet.
    adding_alert: bool,
    /// Its place's and its link's fields, asked for by their marks while
    /// they are still empty.
    place_open: bool,
    link_open: bool,
    custom: Option<Custom>,
    custom_gone: Option<(Custom, Instant)>,
}

impl Editor {
    pub(crate) fn new(target: Target, was: Option<Draft>, draft: Draft, window: &mut Window, cx: &mut Context<Detail>) -> Self {
        let (title, place, notes, url) = match &draft {
            Draft::Event(d) => (d.title.clone(), d.location.clone(), d.notes.clone(), d.url.clone()),
            Draft::Reminder(d) => (d.title.clone(), String::new(), d.notes.clone(), d.url.clone()),
        };
        let (from, to) = match &draft {
            Draft::Event(d) => (d.from.minute, d.to.minute),
            Draft::Reminder(d) => (d.due.and_then(|d| d.minute()).unwrap_or(toki_core::edit::FIRST_HOUR), 0),
        };
        let named = if matches!(draft, Draft::Event(_)) { t("New Event") } else { t("New Reminder") };
        let title = cx.new(|cx| InputState::new(window, cx).placeholder(named).default_value(title));
        let place = cx.new(|cx| InputState::new(window, cx).placeholder(t("Add a place")).default_value(place));
        let notes = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 6).placeholder(t("Add notes")).default_value(notes));
        let link = cx.new(|cx| InputState::new(window, cx).placeholder(t("Add a link")).default_value(url));
        let untimed = matches!(&draft, Draft::Reminder(d) if d.due.is_none_or(|d| d.time.is_none()));
        let from_time = Clock::new((!untimed).then_some(from), window, cx);
        let to_time = Clock::new(Some(to), window, cx);
        for input in [&title, &place, &link] {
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
        for (clock, field) in [(&from_time, Field::From), (&to_time, Field::To)] {
            watch_clock(clock, field, window, cx);
        }
        Self { target, was, first: draft.clone(), draft, title, place, notes, link, from_time, to_time, future: false, other: None, picking: None, picking_gone: None, menus: Menus::default(), anchors: Anchors::default(), done: false, adding_alert: false, place_open: false, link_open: false, custom: None, custom_gone: None }
    }

    /// Whether anything in it was changed and is not saved: what is typed in
    /// a field of a time too, which the draft has only once it is left.
    pub(crate) fn written(&self, cx: &App) -> bool {
        let (from, to) = match &self.draft {
            Draft::Event(d) => (Some(d.from.minute), Some(d.to.minute)),
            Draft::Reminder(d) => (d.due.and_then(|d| d.minute()), None),
        };
        let typed = |clock: &Clock, m: Option<u16>| {
            let (h, mm) = clock_words(m);
            m.is_some() && (clock.hour.read(cx).value() != h || clock.minute.read(cx).value() != mm)
        };
        !self.done && (self.draft != self.first || typed(&self.from_time, from) || typed(&self.to_time, to))
    }

    pub(crate) fn focus_title(&self, window: &mut Window, cx: &mut App) {
        let focus = self.title.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
    }

    /// The keyboard in the field `which` names (`place`, `notes`, `link`),
    /// at its end, or `title`, all of the name chosen; else, for something
    /// new, in its empty name. Something
    /// that is there opens with no field taken and nothing chosen: the
    /// person may only look, or change another part.
    pub(crate) fn focus_field(&self, which: Option<&str>, window: &mut Window, cx: &mut App) {
        if which.is_none() && !self.target.is_new() {
            return;
        }
        match which {
            // From its name pressed in the details: all of it chosen.
            Some("title") => {
                self.focus_title(window, cx);
                self.title.update(cx, |s, cx| s.select_all(window, cx));
            }
            Some("place") if matches!(self.draft, Draft::Event(_)) => {
                let focus = self.place.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
            }
            Some("notes") => {
                let focus = self.notes.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
            }
            Some("link") => {
                let focus = self.link.read(cx).focus_handle(cx);
                window.focus(&focus, cx);
            }
            _ => self.focus_title(window, cx),
        }
    }
}

impl Detail {
    /// The words of the editor's fields into its draft, as they are typed.
    fn take_words(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        let (title, place, notes, url) = (e.title.read(cx).value().to_string(), e.place.read(cx).value().to_string(), e.notes.read(cx).value().to_string(), e.link.read(cx).value().to_string());
        match &mut e.draft {
            Draft::Event(d) => {
                (d.title, d.location, d.notes, d.url) = (title, place, notes, url);
            }
            Draft::Reminder(d) => {
                (d.title, d.notes, d.url) = (title, notes, url);
            }
        }
        cx.notify();
    }

    /// Something new made the other kind: what both have kept, and what only
    /// the other has as it was before the last switch from it.
    fn switch_kind(&mut self, reminder: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.as_ref().is_none_or(|e| !e.target.is_new() || matches!(e.draft, Draft::Reminder(_)) == reminder) {
            return;
        }
        self.take_words(cx);
        self.take_focused_time(window, cx);
        let Some(toki) = self.toki.upgrade() else { return };
        let (calendar, list, day) = {
            let m = toki.read(cx);
            let first = |sources: &[toki_core::agenda::Source], default: Option<String>| default.filter(|d| sources.iter().any(|s| s.id == *d && s.writable)).or_else(|| sources.iter().find(|s| s.writable).map(|s| s.id.clone())).unwrap_or_default();
            (first(&m.calendars, m.defaults.0.clone()), first(&m.lists, m.defaults.1.clone()), m.chosen)
        };
        self.shut_days(cx);
        let Some(e) = self.editor.as_mut() else { return };
        e.menus.close(cx);
        let other = e.other.take();
        let next = match (&e.draft, &other) {
            (Draft::Event(d), other) => Draft::Reminder(toki_core::edit::as_reminder(d, list, other.as_ref().and_then(|o| if let Draft::Reminder(r) = o { Some(r) } else { None }))),
            (Draft::Reminder(d), other) => Draft::Event(toki_core::edit::as_event(d, calendar, other.as_ref().and_then(|o| if let Draft::Event(e) = o { Some(e) } else { None }), day, crate::sys::moment(crate::sys::now()))),
        };
        e.other = Some(std::mem::replace(&mut e.draft, next));
        e.target = if reminder { Target::NewReminder } else { Target::NewEvent };
        let place = match &e.draft {
            Draft::Event(d) => Some(d.location.clone()),
            Draft::Reminder(_) => None,
        };
        let (title, place_input) = (e.title.clone(), e.place.clone());
        title.update(cx, |s, cx| s.set_placeholder(if reminder { t("New Reminder") } else { t("New Event") }, window, cx));
        if let Some(place) = place {
            place_input.update(cx, |s, cx| s.set_value(place, window, cx));
        }
        self.show_times(window, cx);
    }

    /// One digit typed and nothing after it for a moment: read as it is,
    /// a minute of 5 shown as 05, as the system's fields do.
    fn take_after_a_while(&mut self, field: Field, minute: bool, input: Entity<InputState>, text: String, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(900)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if *input.read(cx).value() == *text && input.read(cx).focus_handle(cx).is_focused(window) {
                    this.take_time(field, minute, window, cx);
                    input.update(cx, |s, cx| s.select_all(window, cx));
                }
            });
        })
        .detach();
    }

    /// Up or Down in a time's field: its hour an hour on or back, its
    /// minute to the next five or the last, round the day.
    fn step_time(&mut self, field: Field, minute: bool, up: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.take_time(field, minute, window, cx);
        let m = self.time_of(field).unwrap_or(toki_core::edit::FIRST_HOUR) as i32;
        let to = match (minute, up) {
            (false, true) => m + 60,
            (false, false) => m - 60,
            (true, true) => m - m % 5 + 5,
            (true, false) if m % 5 != 0 => m - m % 5,
            (true, false) => m - 5,
        };
        // A minute stays in its hour, as the hour stays in its day.
        let to = if minute { m / 60 * 60 + (to - m / 60 * 60).rem_euclid(60) } else { to.rem_euclid(1440) };
        self.set_time(field, to as u16, cx);
        self.show_times(window, cx);
        if let Some(clock) = self.clock_of(field) {
            let input = if minute { clock.minute } else { clock.hour };
            input.update(cx, |s, cx| s.select_all(window, cx));
        }
    }

    /// The other half of the day for a time: AM for PM, PM for AM.
    fn turn_half(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        self.take_focused_time(window, cx);
        let Some(m) = self.time_of(field) else { return };
        self.set_time(field, (m + 720) % 1440, cx);
        self.show_times(window, cx);
    }

    fn clock_of(&self, field: Field) -> Option<Clock> {
        let e = self.editor.as_ref()?;
        Some(match field {
            Field::To => e.to_time.clone(),
            Field::Alert => e.custom.as_ref()?.clock.clone(),
            _ => e.from_time.clone(),
        })
    }

    /// Return in a time's field: the editor saved, or an alert of one's
    /// own set.
    fn enter_in_clock(&mut self, field: Field, window: &mut Window, cx: &mut Context<Self>) {
        if field == Field::Alert {
            self.custom_done(window, cx);
        } else {
            self.save(window, cx);
        }
    }

    /// Custom… chosen in a line's alerts: the card that asks for one's own,
    /// over that line, inside the editor.
    fn open_custom(&mut self, slot: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let window_h = self.placed_h();
        let Some(e) = self.editor.as_ref() else { return };
        let (alert, all_day) = match &e.draft {
            Draft::Event(d) => (["alert0", "alert1", "alert2"].iter().position(|w| *w == slot).and_then(|i| d.alerts.get(i).copied()), d.all_day),
            Draft::Reminder(d) => (d.alert, false),
        };
        let Some(b) = e.anchors.borrow().get(slot).copied() else { return };
        let (n, unit, at) = custom_parts(alert, all_day);
        let amount = cx.new(|cx| InputState::new(window, cx).validate(|t, _| t.len() <= 3 && t.chars().all(|c| c.is_ascii_digit())).default_value(n.to_string()));
        cx.subscribe_in(&amount, window, |this: &mut Detail, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.custom_done(window, cx);
            }
        })
        .detach();
        let clock = Clock::new(Some(at), window, cx);
        watch_clock(&clock, Field::Alert, window, cx);
        // Under the line where the card has room, else over it.
        let tall = if all_day { CUSTOM_H + 44. } else { CUSTOM_H };
        let below = window_h - 8. - f32::from(b.bottom()) - 4.;
        let above = tall > below;
        // Its right edge no further than the content's, where the
        // calendar's chip ends.
        let right = e.anchors.borrow().get("calendar").map_or(b.right() + px(CUSTOM_W), |c| c.right());
        let left = b.origin.x.min(right - px(CUSTOM_W)).max(px(crate::bubble::SHADE + 8.));
        let place = if above { point(left, b.top() - px(4.)) } else { point(left, b.bottom() + px(4.)) };
        let focus = amount.read(cx).focus_handle(cx);
        if let Some(e) = self.editor.as_mut() {
            e.menus.close(cx);
            e.custom = Some(Custom { slot, amount: amount.clone(), unit, all_day, at, clock, place, above, born: Rc::default() });
        }
        window.focus(&focus, cx);
        amount.update(cx, |s, cx| s.select_all(window, cx));
        cx.notify();
    }

    pub(crate) fn shut_custom(&mut self, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        if let Some(c) = e.custom.take() {
            e.custom_gone = Some((c, Instant::now()));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(crate::widgets::MENU_OUT + Duration::from_millis(20)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        cx.notify();
    }

    pub(crate) fn editor_has_custom(&self) -> bool {
        self.editor.as_ref().is_some_and(|e| e.custom.is_some())
    }

    /// The card's alert set on its line.
    fn custom_done(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.take_focused_time(window, cx);
        let Some(c) = self.editor.as_ref().and_then(|e| e.custom.clone()) else { return };
        let n: i32 = c.amount.read(cx).value().parse().unwrap_or(0);
        let m = custom_alert(n, c.unit, c.all_day, c.at);
        self.shut_custom(cx);
        self.editor_pick(c.slot, m.to_string().into(), cx);
    }

    /// The time whose field has the keyboard, read as it is left.
    fn take_focused_time(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        for field in [Field::From, Field::To, Field::Alert] {
            let Some(clock) = self.clock_of(field) else { continue };
            let (hour, minute) = (clock.hour.read(cx).focus_handle(cx).is_focused(window), clock.minute.read(cx).focus_handle(cx).is_focused(window));
            if hour || minute {
                self.take_time(field, minute, window, cx);
            }
        }
    }

    /// The minute of the day a time field holds now, from the draft.
    fn time_of(&self, field: Field) -> Option<u16> {
        if field == Field::Alert {
            return self.editor.as_ref()?.custom.as_ref().map(|c| c.at);
        }
        match &self.editor.as_ref()?.draft {
            Draft::Event(d) if field == Field::To => Some(d.to.minute),
            Draft::Event(d) => Some(d.from.minute),
            Draft::Reminder(d) => d.due.and_then(|d| d.minute()),
        }
    }

    /// A time field read as it is left: an hour or a minute it understands
    /// is taken, and the fields are written again from the draft, so
    /// anything else goes back to what it had. A reminder's two fields
    /// left empty take its time away.
    fn take_time(&mut self, field: Field, minute: bool, window: &mut Window, cx: &mut Context<Self>) {
        let was = self.time_of(field);
        let Some(clock) = self.clock_of(field) else { return };
        let Some(e) = self.editor.as_ref() else { return };
        let (h, m) = (clock.hour.read(cx).value().to_string(), clock.minute.read(cx).value().to_string());
        if field != Field::Alert && matches!(e.draft, Draft::Reminder(_)) && h.is_empty() && m.is_empty() {
            self.edit(|d| if let Draft::Reminder(d) = d { if d.due.is_some() { d.set_time(None) } }, cx);
        } else if let Some(to) = if minute { typed_minute(&m, was) } else { typed_hour(&h, was) } {
            self.set_time(field, to, cx);
        }
        self.show_times(window, cx);
    }

    /// A time set: an event's start moving its end with it, its end alone,
    /// or a reminder's time on its day.
    fn set_time(&mut self, field: Field, minute: u16, cx: &mut Context<Self>) {
        let minute = minute % 1440;
        if field == Field::Alert {
            if let Some(c) = self.editor.as_mut().and_then(|e| e.custom.as_mut()) {
                c.at = minute;
            }
            cx.notify();
            return;
        }
        self.edit(
            |draft| match draft {
                Draft::Event(d) if field == Field::To => d.move_end(Moment { day: d.to.day, minute }),
                Draft::Event(d) => d.move_start(Moment { day: d.from.day, minute }),
                Draft::Reminder(d) => {
                    if d.due.is_some() {
                        d.set_time(Some(minute));
                    }
                }
            },
            cx,
        );
    }

    /// The time fields written again from the draft.
    fn show_times(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_ref() else { return };
        let (from, to) = match &e.draft {
            Draft::Event(d) => (Some(d.from.minute), Some(d.to.minute)),
            Draft::Reminder(d) => (d.due.and_then(|d| d.minute()), None),
        };
        let custom = e.custom.as_ref().map(|c| (c.clock.clone(), Some(c.at)));
        for (clock, m) in [(e.from_time.clone(), from), (e.to_time.clone(), to)].into_iter().chain(custom) {
            let (h, mm) = clock_words(m);
            for (input, text) in [(clock.hour, h), (clock.minute, mm)] {
                if input.read(cx).value() != text {
                    input.update(cx, |s, cx| s.set_value(text, window, cx));
                }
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
        self.take_focused_time(window, cx);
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
            (Draft::Event(d), "repeat") => {
                d.repeat = repeat_of(&id, d.repeat);
                // Another rule than the file's, which goes with its gaps.
                d.exact = None;
            }
            (Draft::Reminder(d), "repeat") => d.repeat = repeat_of(&id, d.repeat),
            // An event's alerts, a line each: none takes the line away,
            // and one it has on another line is left as it is.
            (Draft::Event(d), "alert0" | "alert1" | "alert2") => {
                let at = usize::from(what.as_bytes()[5] - b'0');
                let chosen: Option<i32> = id.parse().ok();
                match chosen {
                    None if at < d.alerts.len() => {
                        d.alerts.remove(at);
                    }
                    Some(m) if !d.alerts.iter().enumerate().any(|(i, a)| *a == m && i != at) => {
                        if at < d.alerts.len() {
                            d.alerts[at] = m;
                        } else if d.alerts.len() < toki_core::edit::MOST_ALERTS {
                            d.alerts.push(m);
                        }
                    }
                    _ => {}
                }
                e.adding_alert = false;
            }
            // Another zone keeps the hours as typed, on its clocks: a
            // ticket's time is read where the ticket is for.
            (Draft::Event(_), "zone" | "zone-all") if id == "more" => {
                let current = match &e.draft {
                    Draft::Event(d) => d.zone.clone(),
                    Draft::Reminder(_) => EventZone::Shown,
                };
                self.drop_list("zone-all", zone_table(&current), cx);
                return;
            }
            (Draft::Event(d), "zone" | "zone-all") => {
                d.zone = match id.as_str() {
                    "shown" => EventZone::Shown,
                    z if z == crate::sys::shown_zone() => EventZone::Shown,
                    z => EventZone::In(z.to_string()),
                };
                if let (EventZone::In(z), Some(toki)) = (&d.zone, self.toki.upgrade()) {
                    let z = z.clone();
                    toki.update(cx, |m, cx| m.remember_zone(z, cx));
                }
            }
            (Draft::Reminder(d), "alert") => d.alert = id.parse().ok(),
            (Draft::Reminder(d), "priority") => d.priority = id.parse().unwrap_or(0),
            _ => {}
        }
        cx.notify();
    }

    /// A list dropped from under a field, or put away by a second press.
    fn drop_list(&mut self, what: &'static str, entries: Vec<Entry>, cx: &mut Context<Self>) {
        self.shut_days(cx);
        let window_h = self.placed_h();
        let Some(e) = self.editor.as_mut() else { return };
        if e.menus.open.as_ref().is_some_and(|m| m.what == what) {
            e.menus.close(cx);
        } else if let Some(b) = e.anchors.borrow().get(if what == "zone-all" { "zone" } else { what }).copied() {
            let tall = crate::menu::height_of(&entries);
            e.menus.show_under(what, b, entries);
            // Inside the editor's card: under the control where it has the
            // room, else over it, else on the side with more, scrolling.
            let (top, foot) = (crate::bubble::SHADE + 8., window_h - 8.);
            let (below, above) = (foot - f32::from(b.bottom()) - 4., f32::from(b.top()) - 4. - top);
            if let Some(m) = e.menus.open.as_mut() {
                if tall > below {
                    let up = tall <= above || above > below;
                    if up {
                        m.at = point(b.origin.x, b.top() - px(4.));
                        m.above = true;
                        m.least = None;
                    }
                    let room = if up { above } else { below };
                    if tall > room {
                        m.most = Some(px(room - 10.));
                    }
                }
            }
            // The whole table of zones is long: a short list under a
            // scrollbar, the one chosen in its middle.
            if what == "zone-all" {
                if let Some(m) = e.menus.open.as_mut() {
                    // As far down as the window reaches, under the zone
                    // pinned on top and its rule.
                    let most = (window_h - f32::from(b.bottom()) - 72.).clamp(120., 230.);
                    m.most = Some(px(most));
                    m.pinned = true;
                    let at = m.entries.iter().position(|e| matches!(e, Entry::Lead { chosen: true, .. })).unwrap_or(0);
                    let y = ((at as f32 - 2.) * 32. - most / 2. + 16.).max(0.);
                    m.scroll.set_offset(point(px(0.), px(-y)));
                }
            }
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
            Field::Alert => return,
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
            "link" => {
                let link = e.link.clone();
                set(&link, value, window, cx);
                self.take_words(cx);
            }
            "place" => {
                let place = e.place.clone();
                set(&place, value, window, cx);
                self.take_words(cx);
            }
            "starts" | "ends" => {
                if let Some(m) = parse_time(value) {
                    self.set_time(if name == "ends" { Field::To } else { Field::From }, m, cx);
                }
                self.show_times(window, cx);
            }
            "allday" => self.edit(|d| if let Draft::Event(d) = d { d.all_day = !d.all_day }, cx),
            "repeat" => self.editor_pick("repeat", value.to_string().into(), cx),
            "alert" => self.editor_pick(if matches!(e.draft, Draft::Event(_)) { "alert0" } else { "alert" }, value.to_string().into(), cx),
            // One more alert's line, from its plus.
            "alertmore" => {
                if let Some(e) = self.editor.as_mut() {
                    e.adding_alert = true;
                }
                cx.notify();
            }
            "alert1" | "alert2" => self.editor_pick(if name == "alert1" { "alert1" } else { "alert2" }, value.to_string().into(), cx),
            "evzone" => self.editor_pick("zone", value.to_string().into(), cx),
            "zonelist" => {
                if let Draft::Event(d) = &e.draft {
                    let recent = self.toki.upgrade().map(|m| m.read(cx).cfg.calendar.recent_zones.clone()).unwrap_or_default();
                    let zones = if value == "all" { zone_table(&d.zone) } else { zone_entries(&d.zone, &recent) };
                    self.drop_list(if value == "all" { "zone-all" } else { "zone" }, zones, cx);
                }
            }
            "floating" => self.edit(|d| if let Draft::Event(d) = d { d.zone = if d.zone == EventZone::Floating { EventZone::Shown } else { EventZone::Floating } }, cx),
            "days" => self.drop_days(if matches!(e.draft, Draft::Reminder(_)) { Field::Due } else { Field::From }, cx),
            "focus" => eprintln!("toki: field {:?} has the keyboard", self.focused_field(window, cx)),
            "save" => self.save(window, cx),
            "cancel" => self.cancel(cx),
            "kind" => self.switch_kind(value == "reminder", window, cx),
            "draft" => eprintln!("toki: draft {:?}", e.draft),
            _ => {}
        }
    }

    /// The editor's fields in the order Tab goes through them: those that
    /// take words now.
    fn fields(&self) -> Vec<FocusHandleOf> {
        let Some(e) = self.editor.as_ref() else { return Vec::new() };
        match &e.draft {
            Draft::Event(d) if d.all_day => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Input(e.place.clone()), FocusHandleOf::Area(e.notes.clone()), FocusHandleOf::Input(e.link.clone())],
            Draft::Event(_) => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Input(e.from_time.hour.clone()), FocusHandleOf::Input(e.from_time.minute.clone()), FocusHandleOf::Input(e.to_time.hour.clone()), FocusHandleOf::Input(e.to_time.minute.clone()), FocusHandleOf::Input(e.place.clone()), FocusHandleOf::Area(e.notes.clone()), FocusHandleOf::Input(e.link.clone())],
            Draft::Reminder(d) if d.due.is_some() => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Input(e.from_time.hour.clone()), FocusHandleOf::Input(e.from_time.minute.clone()), FocusHandleOf::Area(e.notes.clone()), FocusHandleOf::Input(e.link.clone())],
            Draft::Reminder(_) => vec![FocusHandleOf::Input(e.title.clone()), FocusHandleOf::Area(e.notes.clone()), FocusHandleOf::Input(e.link.clone())],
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
        let anchors = e.anchors.clone();
        let dot = |id: &str| toki.source(id).map(|s| div().size(px(8.)).flex_shrink_0().rounded_full().bg(seen(color(s), theme)).into_any_element());
        // Something new is either kind, a switch away from the other, with
        // what both have kept (`toki_core::edit::as_event`, `as_reminder`).
        let kinds = e.target.is_new().then(|| {
            let current = if event { "event" } else { "reminder" };
            div().child(self.motion.segmented("kind", vec![("event", "icons/calendar.svg", t("Event").into()), ("reminder", "icons/circle-check.svg", t("Reminder").into())], current, true, Rc::new(|this: &mut Detail, key, window, cx| this.switch_kind(key == "reminder", window, cx)), cx))
        });
        let source_id = match &e.draft {
            Draft::Event(d) => d.calendar.clone(),
            Draft::Reminder(d) => d.list.clone(),
        };
        let sources: Vec<toki_core::agenda::Source> = (if event { &toki.calendars } else { &toki.lists }).iter().filter(|s| s.writable).cloned().collect();
        let source = toki.source(&source_id);
        let ink = source.map_or(theme.muted_foreground, |s| seen(color(s), theme));
        let entries = source_entries(toki, event, &source_id, theme);
        let light = !theme.mode.is_dark();
        let tile_bg: Hsla = if light { gpui::white().into() } else { theme.foreground.opacity(0.09) };
        // The head: a bar in its calendar's color, its name typed, its
        // calendar on a chip at the right that drops the others.
        let chip = {
            let id = "calendar";
            let key = format!("detail-{id}");
            let off = sources.len() < 2 && !e.target.is_new();
            let on = if off { 0. } else { lit(&key).0 };
            h_flex()
                .id(id)
                .relative()
                .flex_shrink_0()
                .max_w(px(150.))
                .h(px(26.))
                .px(px(10.))
                .gap(px(6.))
                .items_center()
                .rounded_full()
                .bg(theme.foreground.opacity(0.07 + 0.05 * on))
                .text_size(px(12.5))
                .child(anchor(&anchors, id))
                .when(!off, |d| d.cursor_pointer().child(hover_layer(key)))
                .children(dot(&source_id))
                .child(div().min_w_0().truncate().child(words(source.map(|s| s.title.clone()).unwrap_or_default())))
                .when(!off, |d| d.child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(11.)).text_color(theme.muted_foreground)))
                .when(!off, |d| d.on_click(cx.listener(move |this, _, _, cx| this.drop_list("calendar", entries.clone(), cx))))
        };
        let head = h_flex()
            .gap(px(10.))
            .items_center()
            .child(div().w(px(4.)).h(px(26.)).flex_shrink_0().rounded_full().bg(ink))
            .child(div().flex_1().min_w_0().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).child(Input::new(&e.title).appearance(false).bordered(false).px_0().with_size(Size::Large)))
            .child(chip);
        // A press that drops something, quiet until lit.
        let pressed = |id: &'static str, off: bool| -> Stateful<Div> {
            let key = format!("detail-{id}");
            let on = if off { 0. } else { lit(&key).0 };
            h_flex().id(id).relative().items_center().rounded(px(6.)).bg(theme.foreground.opacity(0.07 * on)).child(anchor(&anchors, id)).when(!off, |d| d.cursor_pointer().child(hover_layer(key))).when(off, |d| d.opacity(0.4))
        };
        // A time typed large on a tile of its own, its hour and its minute
        // apart, each stepped by Up and Down, its half of the day under
        // them, pressed for the other.
        let (am, pm) = crate::sys::day_halves();
        let hour = |clock: &Clock, field: Field, time: Option<u16>, off: bool, cx: &mut Context<Self>| -> AnyElement {
            let id = if field == Field::To { "to-time" } else { "from-time" };
            // The hour as wide as its digits, so a time of one stands in the
            // middle as one of two does. The minute is centered: a field
            // keeps room for its caret past words set left (ten points) and
            // scrolled them under the colon as it took the keyboard.
            let one = clock.hour.read(cx).value().len() == 1;
            let digits = |input: &Entity<InputState>, minute: bool, w: f32, cx: &mut Context<Self>| {
                div()
                    .key_context(CLOCK)
                    .on_action(cx.listener(move |this, _: &ClockUp, window, cx| this.step_time(field, minute, true, window, cx)))
                    .on_action(cx.listener(move |this, _: &ClockDown, window, cx| this.step_time(field, minute, false, window, cx)))
                    .child(Input::new(input).appearance(false).bordered(false).px_0().w(px(w)).h(px(26.)).text_size(px(20.)).line_height(px(26.)).font_weight(FontWeight::BOLD).text_align(if minute { TextAlign::Center } else { TextAlign::Right }).disabled(off))
            };
            let half_key = format!("detail-{id}-half");
            let half = time.map(|m| if m >= 720 { pm.clone() } else { am.clone() });
            v_flex()
                .id(id)
                .w(px(76.))
                .flex_shrink_0()
                .h(px(50.))
                .items_center()
                .justify_center()
                .rounded(px(9.))
                .bg(tile_bg)
                .border_1()
                .border_color(theme.foreground.opacity(0.09))
                .child(anchor(&anchors, id))
                .when(off, |d| d.opacity(0.4))
                .child(h_flex().items_center().child(digits(&clock.hour, false, if one { 16. } else { 29. }, cx)).child(div().text_size(px(20.)).font_weight(FontWeight::BOLD).pb(px(2.)).mr(px(-2.)).child(":")).child(digits(&clock.minute, true, 29., cx)))
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-half")))
                        .relative()
                        .h(px(16.))
                        .px(px(6.))
                        .rounded(px(5.))
                        .text_size(px(11.))
                        .line_height(px(16.))
                        .text_color(theme.muted_foreground)
                        .bg(theme.foreground.opacity(0.07 * lit(&half_key).0))
                        .when(!off && half.is_some(), |d| d.cursor_pointer().child(hover_layer(half_key)).on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            this.turn_half(field, window, cx);
                        })))
                        .child(words(half.unwrap_or_default())),
                )
                .into_any_element()
        };
        // On, a mark and its value on the accent's wash; off, its mark
        // alone, pressed to set it.
        let set = |id: &'static str, icon: &'static str, value: String| -> Stateful<Div> {
            let key = format!("detail-{id}");
            let on = lit(&key).0;
            h_flex().id(id).relative().h(px(30.)).px(px(10.)).gap(px(6.)).items_center().rounded(px(9.)).cursor_pointer().bg(theme.primary.opacity(0.11 + 0.06 * on)).text_size(px(13.)).text_color(theme.foreground).child(anchor(&anchors, id)).child(hover_layer(key)).child(Icon::default().path(icon).with_size(px(14.)).text_color(theme.link)).child(div().whitespace_nowrap().child(words(value)))
        };
        let unset = |id: &'static str, icon: &'static str, name: &'static str| -> Stateful<Div> {
            let key = format!("detail-{id}");
            let on = lit(&key).0;
            div().id(id).relative().size(px(30.)).flex().items_center().justify_center().rounded(px(9.)).cursor_pointer().border_1().border_color(theme.foreground.opacity(0.13)).bg(theme.foreground.opacity(0.06 * on)).child(anchor(&anchors, id)).child(hover_layer(key)).child(Icon::default().path(icon).with_size(px(14.)).text_color(theme.muted_foreground)).managed_tooltip(move |window, cx| crate::widgets::tip(t(name), window, cx))
        };
        let repeat_entries = |current: Option<(Every, u32)>| -> Vec<Entry> {
            let mut all: Vec<(String, String)> = vec![("never".into(), t("Never").into()), ("day".into(), t("Daily").into()), ("week".into(), t("Weekly").into()), ("month".into(), t("Monthly").into()), ("year".into(), t("Yearly").into())];
            if let Some((every, n)) = current.filter(|(_, n)| *n > 1) {
                all.push(("kept".into(), group_name(toki_core::agenda::Group::Each(every, n))));
            }
            let chosen = repeat_key(current);
            all.into_iter().map(|(id, label)| Entry::Choice { chosen: id == chosen, id: id.into(), icon: "icons/refresh.svg", label: label.into(), picture: false }).collect()
        };
        let mut tray: Vec<AnyElement> = Vec::new();
        let card: AnyElement;
        match &e.draft {
            Draft::Event(d) => {
                let all_day = d.all_day;
                let floating = d.zone == EventZone::Floating;
                // The day it starts on a calendar's page, a press dropping
                // the days; its hours beside it, how long, the day it ends
                // (pressed for another), how it is kept, and its zone.
                let page = pressed("from-day", false).rounded(px(12.)).child(leaf(d.from.day, ink, toki.second, toki.today, tile_bg, theme)).on_click(cx.listener(|this, _, _, cx| this.drop_days(Field::From, cx)));
                let hours = if all_day {
                    div().h(px(36.)).flex().items_center().text_size(px(22.)).font_weight(FontWeight::BOLD).child(words(t("All day"))).into_any_element()
                } else {
                    h_flex().gap(px(8.)).items_center().child(hour(&e.from_time, Field::From, Some(d.from.minute), false, cx)).child(Icon::default().path("icons/arrow-right.svg").with_size(px(15.)).text_color(theme.link)).child(hour(&e.to_time, Field::To, Some(d.to.minute), false, cx)).into_any_element()
                };
                let lasting = if all_day {
                    let n = d.to.day.number() - d.from.day.number() + 1;
                    (n > 0).then(|| crate::sys::lasting_text(f64::from(n) * 86400.)).flatten()
                } else {
                    let m = toki_core::edit::minutes_between(d.from, d.to);
                    (m > 0).then(|| crate::sys::lasting_text(m as f64 * 60.)).flatten()
                };
                let to_day = format!("{} {}", day_text(if d.to.day.year == toki.today.year { Shape::Short } else { Shape::ShortYear }, d.to.day), day_text(Shape::WeekdayShort, d.to.day));
                let ends = pressed("to-day", false).px(px(5.)).h(px(22.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(words(crate::i18n::tf("until {day}", &[("day", &to_day)]))).on_click(cx.listener(|this, _, _, cx| this.drop_days(Field::To, cx)));
                let current = if all_day { "all-day" } else if floating { "floating" } else { "timed" };
                let kept = self.motion.segmented("timing", vec![("timed", "", t("Timed").into()), ("all-day", "", t("All day").into()), ("floating", "", t("Floating").into())], current, true, Rc::new(|this: &mut Detail, key, _, cx| {
                    this.edit(|d| if let Draft::Event(d) = d {
                        d.all_day = key == "all-day";
                        if key == "floating" {
                            d.zone = EventZone::Floating;
                        } else if d.zone == EventZone::Floating {
                            d.zone = EventZone::Shown;
                        }
                    }, cx);
                }), cx);
                let zones = zone_entries(&d.zone, &toki.zones);
                let fixed = all_day || floating;
                let zone = pressed("zone", fixed).px(px(5.)).h(px(24.)).gap(px(6.)).text_size(px(12.5)).child(Icon::default().path("icons/globe.svg").with_size(px(13.)).text_color(theme.muted_foreground)).child(div().min_w_0().truncate().child(words(zone_label(&d.zone)))).child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(11.)).text_color(theme.muted_foreground)).when(!fixed, |p| p.on_click(cx.listener(move |this, _, _, cx| this.drop_list("zone", zones.clone(), cx))));
                card = h_flex()
                    .p(px(12.))
                    .gap(px(14.))
                    .items_start()
                    .rounded(px(14.))
                    .bg(theme.foreground.opacity(0.06))
                    .child(page)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(6.))
                            .child(hours)
                            .child(h_flex().gap(px(6.)).items_center().flex_wrap().children(lasting.map(|l| div().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(theme.link).child(words(l)))).child(ends))
                            .child(div().pt(px(2.)).child(kept))
                            .child(h_flex().ml(px(-5.)).child(zone)),
                    )
                    .into_any_element();
                // What else it has, on its marks: how it comes back, its
                // alerts (up to three), its place and its link.
                let repeats = repeat_entries(d.repeat);
                tray.push(match d.repeat {
                    Some(_) => set("repeat", "icons/refresh.svg", repeat_name(d.repeat)).on_click(cx.listener(move |this, _, _, cx| this.drop_list("repeat", repeats.clone(), cx))).into_any_element(),
                    None => unset("repeat", "icons/refresh.svg", phrase("Repeat")).on_click(cx.listener(move |this, _, _, cx| this.drop_list("repeat", repeats.clone(), cx))).into_any_element(),
                });
                for (at, a) in d.alerts.iter().enumerate().take(toki_core::edit::MOST_ALERTS) {
                    let what: &'static str = ["alert0", "alert1", "alert2"][at];
                    let alerts = alert_entries(Some(*a), all_day, false);
                    tray.push(set(what, "icons/bell.svg", alert_name(Some(*a), all_day)).on_click(cx.listener(move |this, _, _, cx| this.drop_list(what, alerts.clone(), cx))).into_any_element());
                }
                if d.alerts.len() < toki_core::edit::MOST_ALERTS {
                    let what: &'static str = ["alert0", "alert1", "alert2"][d.alerts.len()];
                    let alerts = alert_entries(None, all_day, false);
                    tray.push(unset(what, "icons/bell.svg", phrase("Add Alert")).on_click(cx.listener(move |this, _, _, cx| this.drop_list(what, alerts.clone(), cx))).into_any_element());
                }
                if d.location.trim().is_empty() && !e.place_open {
                    tray.push(unset("place-mark", "icons/map-pin.svg", phrase("Place")).on_click(cx.listener(|this, _, window, cx| this.open_field("place", window, cx))).into_any_element());
                }
            }
            Draft::Reminder(d) => {
                let dated = d.due.is_some();
                let timed = d.due.is_some_and(|d| d.time.is_some());
                let today = toki.today;
                let day = d.due.map_or(today, |d| d.on());
                let page = pressed("due-day", !dated).rounded(px(12.)).child(leaf(day, ink, toki.second, today, tile_bg, theme)).when(dated, |p| p.on_click(cx.listener(|this, _, _, cx| this.drop_days(Field::Due, cx))));
                let turn_date = self.motion.switch("dated", dated, Rc::new(move |this: &mut Detail, on, window, cx| {
                    this.edit(|d| if let Draft::Reminder(d) = d { d.set_day(on.then_some(today)) }, cx);
                    this.show_times(window, cx);
                }), cx);
                card = h_flex()
                    .p(px(12.))
                    .gap(px(14.))
                    .items_start()
                    .rounded(px(14.))
                    .bg(theme.foreground.opacity(0.06))
                    .child(page)
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap(px(8.))
                            .child(h_flex().gap(px(8.)).items_center().child(Icon::default().path("icons/clock.svg").with_size(px(15.)).text_color(theme.muted_foreground)).child(hour(&e.from_time, Field::Due, d.due.and_then(|d| d.minute()), !dated, cx)))
                            .child(h_flex().gap(px(8.)).items_center().text_size(px(12.5)).text_color(theme.muted_foreground).child(turn_date).child(words(t(phrase("Date"))))),
                    )
                    .into_any_element();
                let repeats = repeat_entries(d.repeat);
                if dated {
                    tray.push(match d.repeat {
                        Some(_) => set("repeat", "icons/refresh.svg", repeat_name(d.repeat)).on_click(cx.listener(move |this, _, _, cx| this.drop_list("repeat", repeats.clone(), cx))).into_any_element(),
                        None => unset("repeat", "icons/refresh.svg", phrase("Repeat")).on_click(cx.listener(move |this, _, _, cx| this.drop_list("repeat", repeats.clone(), cx))).into_any_element(),
                    });
                }
                if timed {
                    let alerts = alert_entries(d.alert, false, true);
                    tray.push(match d.alert {
                        Some(_) => set("alert", "icons/bell.svg", due_alert_name(d.alert)).on_click(cx.listener(move |this, _, _, cx| this.drop_list("alert", alerts.clone(), cx))).into_any_element(),
                        None => unset("alert", "icons/bell.svg", phrase("Alert")).on_click(cx.listener(move |this, _, _, cx| this.drop_list("alert", alerts.clone(), cx))).into_any_element(),
                    });
                }
                let priorities = priority_entries(d.priority);
                tray.push(if d.priority > 0 {
                    set("priority", "icons/flag.svg", priority_name(d.priority).to_string()).on_click(cx.listener(move |this, _, _, cx| this.drop_list("priority", priorities.clone(), cx))).into_any_element()
                } else {
                    unset("priority", "icons/flag.svg", phrase("Priority")).on_click(cx.listener(move |this, _, _, cx| this.drop_list("priority", priorities.clone(), cx))).into_any_element()
                });
            }
        }
        let url_empty = match &e.draft {
            Draft::Event(d) => d.url.trim().is_empty(),
            Draft::Reminder(d) => d.url.trim().is_empty(),
        };
        if url_empty && !e.link_open {
            tray.push(unset("link-mark", "icons/link.svg", phrase("Link")).on_click(cx.listener(|this, _, window, cx| this.open_field("link", window, cx))).into_any_element());
        }
        // Its place and its link, typed, once it has them or they are
        // asked for; its notes under them.
        let field = |icon: &'static str, input: &Entity<InputState>| h_flex().h(px(34.)).px(px(12.)).gap(px(8.)).items_center().child(Icon::default().path(icon).with_size(px(14.)).text_color(theme.muted_foreground)).child(div().flex_1().min_w_0().text_size(px(13.)).child(Input::new(input).appearance(false).bordered(false).px_0().with_size(Size::Small))).into_any_element();
        let mut fields: Vec<AnyElement> = Vec::new();
        if let Draft::Event(d) = &e.draft {
            if !d.location.trim().is_empty() || e.place_open {
                fields.push(field("icons/map-pin.svg", &e.place));
            }
        }
        if !url_empty || e.link_open {
            fields.push(field("icons/link.svg", &e.link));
        }
        fields.push(div().px(px(12.)).py(px(6.)).min_h(px(58.)).text_size(px(13.)).child(Textarea::new(&e.notes).appearance(false).bordered(false)).into_any_element());
        let ground = if light { gpui::white().opacity(0.75) } else { theme.foreground.opacity(0.06) };
        let fields = v_flex().rounded(px(12.)).bg(ground).overflow_hidden().children(fields.into_iter().enumerate().map(|(n, f)| div().when(n > 0, |d| d.border_t_1().border_color(theme.foreground.opacity(0.07))).child(f)));
        // A repeating event: this time alone, or it and every one after.
        let span = e.target.repeats().then(|| {
            let current = if e.future { "future" } else { "this" };
            h_flex().gap(px(10.)).items_center().child(div().flex_shrink_0().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(t(phrase("Changes"))))).child(div().flex_1().min_w_0().child(self.motion.segmented("span", vec![("this", "", t("This Event").into()), ("future", "", t("All Future Events").into())], current, true, Rc::new(|this: &mut Detail, key, _, cx| {
                if let Some(e) = this.editor.as_mut() {
                    e.future = key == "future";
                }
                cx.notify();
            }), cx)))
        });
        v_flex().px(px(16.)).pt(px(16.)).pb(px(6.)).gap(px(10.)).children(kinds).child(head).child(card).child(h_flex().flex_wrap().gap(px(6.)).items_center().children(tray)).children(span).child(fields)
    }

    /// A field asked for by its mark: shown, the keyboard in it.
    fn open_field(&mut self, which: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(e) = self.editor.as_mut() else { return };
        match which {
            "place" => e.place_open = true,
            _ => e.link_open = true,
        }
        e.focus_field(Some(which), window, cx);
        cx.notify();
    }

    /// The editor's foot, under what scrolls, always in view: Cancel and
    /// Save.
    pub(crate) fn editor_foot(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let Some(e) = self.editor.as_ref() else { return div() };
        let fits = match &e.draft {
            Draft::Event(d) => d.fits(),
            Draft::Reminder(_) => true,
        };
        h_flex()
            .h(px(EDITOR_FOOT_H))
            .flex_shrink_0()
            .px(px(16.))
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
            }))
    }

    /// The editor's lists over its window: the one dropped from a field,
    /// or the days.
    pub(crate) fn editor_overlays(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(e) = self.editor.as_ref() else { return Vec::new() };
        let mut out = Vec::new();
        let pick = Rc::new(|this: &mut Detail, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Detail>| {
            if id == "custom" {
                this.open_custom(what, window, cx);
            } else {
                this.editor_pick(what, id, cx);
            }
        });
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
            out.push(crate::menu::float(body, p.at, false, &p.born, going, close, cx));
        }
        let Some(e) = self.editor.as_ref() else { return out };
        let drawn = match (e.custom.clone(), e.custom_gone.clone()) {
            (Some(c), _) => Some((c, None)),
            (None, Some((c, at))) if at.elapsed() < crate::widgets::MENU_OUT => Some((c, Some(at.elapsed()))),
            _ => None,
        };
        if let Some((c, going)) = drawn {
            let body = self.custom_card(&c, going.is_none(), cx);
            let close = Rc::new(|this: &mut Detail, cx: &mut Context<Detail>| this.shut_custom(cx));
            out.push(crate::menu::float(body, c.place, c.above, &c.born, going, close, cx));
        }
        out
    }

    /// The card that asks for an alert of one's own: how many and of what,
    /// before; for one all day, the time on that day; Cancel and Done.
    fn custom_card(&mut self, c: &Custom, live: bool, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let units: Vec<Unit> = if c.all_day { vec![Unit::Days, Unit::Weeks] } else { vec![Unit::Minutes, Unit::Hours, Unit::Days, Unit::Weeks] };
        let options = units.iter().map(|u| (u.key(), "", SharedString::from(match u {
            Unit::Minutes => t("Minutes"),
            Unit::Hours => t("Hours"),
            Unit::Days => t("Days"),
            Unit::Weeks => t("Weeks"),
        }))).collect();
        let segments = self.motion.segmented("custom-unit", options, c.unit.key(), true, Rc::new(|this: &mut Detail, key, _, cx| {
            if let Some(c) = this.editor.as_mut().and_then(|e| e.custom.as_mut()) {
                c.unit = match key { "minutes" => Unit::Minutes, "hours" => Unit::Hours, "weeks" => Unit::Weeks, _ => Unit::Days };
            }
            cx.notify();
        }), cx);
        let field = |input: &Entity<InputState>, w: f32, align: TextAlign| div().w(px(w)).h(px(30.)).flex().items_center().justify_center().rounded(px(8.)).border_1().border_color(theme.foreground.opacity(0.14)).bg(theme.background).child(Input::new(input).appearance(false).bordered(false).px_0().w(px(w - 8.)).h(px(28.)).text_size(px(15.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_align(align));
        let amount = h_flex().gap(px(8.)).items_center().child(field(&c.amount, 52., TextAlign::Center)).child(div().flex_1().min_w_0().child(segments)).child(div().text_size(px(13.)).text_color(theme.muted_foreground).child(words(t("before"))));
        let (am, pm) = crate::sys::day_halves();
        let at = c.all_day.then(|| {
            let clock = c.clock.clone();
            // Both fields centered: a field leaves room for its caret past
            // the words only when centered, so its digits never move.
            let step = |input: &Entity<InputState>, minute: bool, w: f32, cx: &mut Context<Self>| {
                div()
                    .key_context(CLOCK)
                    .on_action(cx.listener(move |this, _: &ClockUp, window, cx| this.step_time(Field::Alert, minute, true, window, cx)))
                    .on_action(cx.listener(move |this, _: &ClockDown, window, cx| this.step_time(Field::Alert, minute, false, window, cx)))
                    .child(field(input, w, TextAlign::Center))
            };
            let key = "detail-custom-half";
            h_flex()
                .gap(px(6.))
                .items_center()
                .child(div().text_size(px(13.)).text_color(theme.muted_foreground).mr(px(2.)).child(words(t("At"))))
                .child(step(&clock.hour, false, 40., cx))
                .child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(":"))
                .child(step(&clock.minute, true, 40., cx))
                .child(
                    div()
                        .id("custom-half")
                        .relative()
                        .h(px(30.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(8.))
                        .cursor_pointer()
                        .text_size(px(13.))
                        .bg(theme.foreground.opacity(0.06 + 0.05 * lit(key).0))
                        .child(hover_layer(key))
                        .child(words(if c.at >= 720 { pm.clone() } else { am.clone() }))
                        .when(live, |d| d.on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.turn_half(Field::Alert, window, cx);
                        }))),
                )
        });
        let foot = h_flex()
            .justify_end()
            .gap(px(8.))
            .child(choice_pill("custom-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).when(live, |p| p.on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.shut_custom(cx);
            }))))
            .child(choice_pill("custom-done", "icons/check.svg", t("Done"), Press::Primary, false, &theme).when(live, |p| p.on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.custom_done(window, cx);
            }))));
        v_flex().w(px(CUSTOM_W)).p(px(12.)).gap(px(12.)).child(amount).children(at).child(foot)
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
                .child(div().relative().text_size(px(12.)).text_color(if on { theme.primary_foreground } else if here { theme.link } else { theme.foreground }).when(here && !on, |d| d.font_weight(FontWeight::BOLD)).when(!inside && !on, |d| d.opacity(0.4)).child(day.day.to_string()))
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

/// The editor's foot, under what scrolls.
pub(crate) const EDITOR_FOOT_H: f32 = 54.;


/// The alerts the editor offers, in minutes before an event: for one all
/// day, nine on its day and nine on the day before.
const ALERTS: [i32; 10] = [0, 5, 10, 15, 30, 60, 120, 1440, 2880, 10080];
/// An all-day event's, in minutes before its day begins: at 9 AM on the
/// day, then on the day before, two days before and a week before.
const ALL_DAY_ALERTS: [i32; 4] = [-540, 900, 2340, 9540];

fn alert_entries(current: Option<i32>, all_day: bool, due: bool) -> Vec<Entry> {
    let mut all: Vec<Option<i32>> = vec![None];
    all.extend(if all_day { ALL_DAY_ALERTS.to_vec() } else { ALERTS.to_vec() }.into_iter().map(Some));
    if current.is_some() && !all.contains(&current) {
        all.push(current);
    }
    let mut entries: Vec<Entry> = all.into_iter().map(|a| Entry::Choice { id: a.map_or("none".into(), |m| m.to_string()).into(), icon: "icons/bell.svg", label: if due { due_alert_name(a) } else { alert_name(a, all_day) }.into(), picture: false, chosen: a == current }).collect();
    entries.push(Entry::Rule);
    entries.push(Entry::Choice { id: "custom".into(), icon: "icons/settings.svg", label: t("Custom…").into(), picture: false, chosen: false });
    entries
}

/// A reminder's alert in words: at its time is when it is due.
pub(crate) fn due_alert_name(alert: Option<i32>) -> String {
    if alert == Some(0) { t("When it is due").into() } else { alert_name(alert, false) }
}

/// An alert in words.
pub(crate) fn alert_name(alert: Option<i32>, all_day: bool) -> String {
    let Some(m) = alert else { return t("None").into() };
    if all_day && m <= 0 {
        return tf("On the day at {time}", &[("time", &time_text((-m) as u16))]);
    }
    if all_day {
        // So many days before, at the time it is on that day.
        let days = (m + 1439) / 1440;
        let time = time_text((days * 1440 - m) as u16);
        return match days {
            1 => tf("The day before at {time}", &[("time", &time)]),
            7 => tf("1 week before at {time}", &[("time", &time)]),
            n if n % 7 == 0 => tf("{n} weeks before at {time}", &[("n", &(n / 7)), ("time", &time)]),
            n => tf("{n} days before at {time}", &[("n", &n), ("time", &time)]),
        };
    }
    match m {
        0 => t("At the time").into(),
        m if m < 0 => tf("{n} minutes after", &[("n", &-m)]),
        60 => t("1 hour before").into(),
        1440 => t("1 day before").into(),
        10080 => t("1 week before").into(),
        m if m % 10080 == 0 => tf("{n} weeks before", &[("n", &(m / 10080))]),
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


/// A day on a calendar's page: its month on a band in its calendar's
/// color, its number large, its weekday, and its festival, term or lunar
/// day where those are shown.
pub(crate) fn leaf(day: Day, ink: Hsla, second: Option<crate::second::Second>, today: Day, ground: Hsla, theme: &Theme) -> Div {
    let month = if day.year == today.year { day_text(Shape::MonthName, day) } else { day_text(Shape::Month, day) };
    let word = crate::views::day_word(second, day);
    let band_ink: Hsla = if ink.l > 0.62 { gpui::black().opacity(0.8) } else { gpui::white().into() };
    v_flex()
        .w(px(LEAF_W))
        .flex_shrink_0()
        .items_center()
        .rounded(px(LEAF_R))
        .bg(ground)
        .border_1()
        .border_color(theme.foreground.opacity(0.1))
        .child(div().w_full().py(px(3.)).bg(ink).rounded_t(px(LEAF_R - 1.)).text_center().text_size(px(11.5)).text_color(band_ink).truncate().child(words(month)))
        .child(div().pt(px(4.)).text_size(px(36.)).line_height(px(42.)).font_weight(FontWeight::BOLD).child(day.day.to_string()))
        .child(div().text_size(px(12.)).text_color(theme.muted_foreground).child(words(day_text(Shape::WeekdayShort, day))))
        .child(div().h(px(18.)).pb(px(4.)).text_size(px(11.)).truncate().children(word.map(|(w, marked)| div().text_color(if marked { theme.link } else { theme.muted_foreground }).child(words(w)))))
        .child(div().h(px(4.)))
}

/// How wide a calendar's page is, and its corners. Its band is rounded at
/// the page's corners itself, by the radius less the border: gpui clips to
/// a rectangle, and a band left square stood past the page's curve.
pub(crate) const LEAF_W: f32 = 84.;
const LEAF_R: f32 = 12.;

#[cfg(test)]
mod tests {
    use super::{clock_words, custom_alert, custom_parts, typed_hour, typed_minute, Unit};

    #[test]
    fn a_typed_hour_keeps_its_half_of_the_day() {
        // 10:30 AM and 10:30 PM, an hour of 1 to 12 typed over each.
        assert_eq!(typed_hour("3", Some(630)), Some(3 * 60 + 30));
        assert_eq!(typed_hour("3", Some(1350)), Some(15 * 60 + 30));
        assert_eq!(typed_hour("12", Some(630)), Some(30));
        assert_eq!(typed_hour("12", Some(1350)), Some(12 * 60 + 30));
        // On a clock of 24, the half follows.
        assert_eq!(typed_hour("15", Some(630)), Some(15 * 60 + 30));
        assert_eq!(typed_hour("0", Some(1350)), Some(30));
        assert_eq!(typed_hour("24", Some(630)), None);
        assert_eq!(typed_hour("", Some(630)), None);
        assert_eq!(typed_hour("9", None), Some(9 * 60));
    }

    #[test]
    fn a_typed_minute_stays_in_its_hour() {
        assert_eq!(typed_minute("45", Some(15 * 60 + 5)), Some(15 * 60 + 45));
        assert_eq!(typed_minute("5", Some(600)), Some(605));
        assert_eq!(typed_minute("60", Some(600)), None);
        assert_eq!(typed_minute("", Some(600)), None);
    }

    #[test]
    fn a_time_is_written_on_a_clock_of_12() {
        assert_eq!(clock_words(Some(0)), ("12".into(), "00".into()));
        assert_eq!(clock_words(Some(9 * 60 + 5)), ("9".into(), "05".into()));
        assert_eq!(clock_words(Some(12 * 60 + 30)), ("12".into(), "30".into()));
        assert_eq!(clock_words(Some(23 * 60 + 59)), ("11".into(), "59".into()));
        assert_eq!(clock_words(None), (String::new(), String::new()));
    }

    #[test]
    fn an_alert_of_ones_own_comes_back_as_it_was_asked() {
        // An event at its time: two hours, three days, two weeks before.
        for m in [120, 4320, 20160, 45] {
            let (n, unit, at) = custom_parts(Some(m), false);
            assert_eq!(custom_alert(n, unit, false, at), m);
        }
        assert!(matches!(custom_parts(Some(20160), false), (2, Unit::Weeks, _)));
        // One all day: on the day at 9, three days before at 8:30, two
        // weeks before at 9.
        for m in [-540, 3 * 1440 - 510, 14 * 1440 - 540] {
            let (n, unit, at) = custom_parts(Some(m), true);
            assert_eq!(custom_alert(n, unit, true, at), m);
        }
        assert!(matches!(custom_parts(Some(14 * 1440 - 540), true), (2, Unit::Weeks, 540)));
        assert!(matches!(custom_parts(None, true), (1, Unit::Days, 540)));
    }
}
