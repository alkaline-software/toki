//! What the system hands Toki: a calendar file pressed in the Finder or in
//! a mail, and the address of a calendar to follow (`webcal:`). Nothing is
//! written before the person says so. One event opens in the editor, filled
//! in, on its day, to be saved in the calendar they choose; several are on a
//! card with one calendar for them all; an event already there is shown
//! where it is; and an address opens the card a calendar is followed from.

use std::path::PathBuf;
use std::rc::Rc;

use futures::StreamExt as _;
use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, Icon, Sizable as _, Theme};

use toki_core::agenda::{Moment, Source};
use toki_core::edit::{EventDraft, EventZone};
use toki_core::ics::{self, Clock, Incoming, When};

use crate::detail::Detail;
use crate::edit::{Draft, Target};
use crate::fonts::words;
use crate::i18n::{t, tf};
use crate::menu::{Entry, Menus};
use crate::sys::{day_text, time_text, when_seconds, Shape};
use crate::toki::Toki;
use crate::widgets::{anchor, choice_pill, hover_layer, lit, swallow_click, Anchors, Press};

/// A calendar file longer than this is not one a person was sent.
const MOST_BYTES: u64 = 32 << 20;
/// How many of a file's events its card names; the rest are counted.
const MOST_NAMED: usize = 200;
/// The list of calendars, and the pill it drops from.
pub(crate) const KEY: &str = "arrival-calendar";
const LIST_H: f32 = 252.;
const PAD: f32 = 16.;

/// What came and waits for the window, the calendars and an editor in use.
pub(crate) enum Arrived {
    Events(Vec<Incoming>),
    Follow(String),
}

/// Where the addresses the system hands over go: held until the app has
/// begun, which it has not when a file opens it.
pub(crate) type Door = futures::channel::mpsc::UnboundedReceiver<Vec<String>>;

/// The door, for as long as the app runs.
pub(crate) fn listen(mut door: Door, model: &Entity<Toki>, cx: &mut App) {
    let model = model.downgrade();
    cx.spawn(async move |cx| {
        while let Some(urls) = door.next().await {
            if model.update(cx, |m, cx| m.arrive(urls, cx)).is_err() {
                break;
            }
        }
    })
    .detach();
}

/// The file an address names, its percent signs undone.
fn path_of(url: &str) -> PathBuf {
    let Some(rest) = url.strip_prefix("file://") else { return PathBuf::from(url) };
    let rest = rest.strip_prefix("localhost").unwrap_or(rest).as_bytes();
    let mut out = Vec::with_capacity(rest.len());
    let mut ix = 0;
    while ix < rest.len() {
        let pair = (rest[ix] == b'%').then(|| rest.get(ix + 1..ix + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(pair.unwrap_or(rest[ix]));
        ix += if pair.is_some() { 3 } else { 1 };
    }
    PathBuf::from(String::from_utf8_lossy(&out).into_owned())
}

/// An event of a file as the editor has one: its hours on the clocks of its
/// own zone, or on the person's where the file has them for the world.
pub(crate) fn draft_of(e: &Incoming, calendar: String) -> EventDraft {
    let shown = crate::sys::shown_zone();
    let (from, to, zone) = if e.from.whole_day {
        (e.from.at, e.to.at, EventZone::Shown)
    } else {
        let zone = match &e.from.clock {
            Clock::Zone(z) if *z != shown && crate::sys::zone_known(z) => EventZone::In(z.clone()),
            Clock::Floating => EventZone::Floating,
            _ => EventZone::Shown,
        };
        let on = |w: &When| match &zone {
            EventZone::In(z) => crate::sys::moment_in(when_seconds(w), z),
            EventZone::Floating => w.at,
            EventZone::Shown => crate::sys::moment(when_seconds(w)),
        };
        (on(&e.from), on(&e.to), zone)
    };
    EventDraft {
        calendar,
        title: e.title.clone(),
        all_day: e.from.whole_day,
        from,
        to,
        location: e.location.clone(),
        notes: e.notes.clone(),
        url: e.url.clone(),
        repeat: e.rule.clone(),
        skips: e.skips.iter().map(when_seconds).collect(),
        alerts: e.alerts.iter().copied().take(toki_core::edit::MOST_ALERTS).collect(),
        alerts_given: false,
        zone,
    }
}

/// The events of a file, each to be written by itself: a time of a
/// repeating event that was moved is an event of its own, and the
/// repeating one does not happen then. What was called off is left out.
fn apart(mut events: Vec<Incoming>) -> Vec<Incoming> {
    let moved: Vec<(String, When)> = events.iter().filter_map(|e| Some((e.uid.clone(), e.instead_of.clone()?))).collect();
    for e in events.iter_mut().filter(|e| e.instead_of.is_none() && e.rule.is_some()) {
        e.skips.extend(moved.iter().filter(|(uid, _)| *uid == e.uid).map(|(_, at)| at.clone()));
    }
    events.retain(|e| !e.cancelled);
    events
}

/// When an event is, in a line.
fn time_of(e: &Incoming) -> String {
    let day = |m: Moment| day_text(Shape::Medium, m.day);
    if e.from.whole_day {
        return if e.to.at.day == e.from.at.day { day(e.from.at) } else { format!("{} – {}", day(e.from.at), day(e.to.at)) };
    }
    let (from, to) = (crate::sys::moment(when_seconds(&e.from)), crate::sys::moment(when_seconds(&e.to)));
    if from == to {
        format!("{} {}", day(from), time_text(from.minute))
    } else if from.day == to.day {
        format!("{} {} – {}", day(from), time_text(from.minute), time_text(to.minute))
    } else {
        format!("{} {} – {} {}", day(from), time_text(from.minute), day(to), time_text(to.minute))
    }
}

impl Toki {
    /// Addresses the system hands over: files, and calendars to follow.
    pub(crate) fn arrive(&mut self, urls: Vec<String>, cx: &mut Context<Self>) {
        self.open_main(cx);
        for url in urls {
            if ["webcal://", "webcals://"].iter().any(|s| url.starts_with(s)) {
                self.arrived.push_back(Arrived::Follow(url));
                continue;
            }
            let path = path_of(&url);
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let read = cx.background_spawn(async move {
                let size = std::fs::metadata(&path).map_err(|e| e.to_string())?.len();
                if size > MOST_BYTES {
                    return Err(t("It is too large.").to_string());
                }
                std::fs::read(&path).map(|b| ics::read(&String::from_utf8_lossy(&b))).map_err(|e| e.to_string())
            });
            cx.spawn(async move |this, cx| {
                let found = read.await;
                let _ = this.update(cx, |this, cx| {
                    match found {
                        Err(why) => this.arrival_said(tf("“{name}” could not be read: {why}", &[("name", &name), ("why", &why)]), cx),
                        Ok(all) if all.is_empty() => this.arrival_said(tf("There is no event in “{name}”.", &[("name", &name)]), cx),
                        Ok(all) => {
                            let off = all.iter().find(|e| e.cancelled).map(|e| e.title.clone());
                            match (apart(all), off) {
                                (left, Some(title)) if left.is_empty() => this.arrival_said(tf("“{title}” was called off.", &[("title", &title)]), cx),
                                (left, _) => this.arrived.push_back(Arrived::Events(left)),
                            }
                        }
                    }
                    this.show_arrived(cx);
                });
            })
            .detach();
        }
        self.show_arrived(cx);
    }

    fn arrival_said(&mut self, words: String, cx: &mut Context<Self>) {
        self.say(words);
        cx.notify();
    }

    /// The next thing that came, once there is a window to show it in, the
    /// calendars are read, and nothing is being written in: asked when any of
    /// those changes.
    pub(crate) fn show_arrived(&mut self, cx: &mut Context<Self>) {
        if self.arrived.is_empty() || self.showing_arrived || self.main.window.is_none() || self.detail_editing || !self.main.places.borrow().contains_key("main:new") {
            return;
        }
        if self.calendars.is_empty() {
            return;
        }
        let Some(next) = self.arrived.pop_front() else { return };
        if self.main.view == "reminders" {
            self.main_show("month", cx);
        }
        match next {
            Arrived::Follow(url) => self.open_new_source(true, None, true, Some(url), "main:new".into(), cx),
            Arrived::Events(events) => {
                let Some(calendar) = self.calendar_for_new() else {
                    return self.arrival_said(t("There is no calendar that can be written in.").into(), cx);
                };
                match <[Incoming; 1]>::try_from(events) {
                    Ok([one]) => self.arrive_one(one, calendar, cx),
                    Err(many) => {
                        let day = crate::sys::moment(when_seconds(&many[0].from)).day;
                        self.main_choose(day, cx);
                        self.arriving = Some(Seed { events: many, calendar });
                        self.open_arrival(cx);
                    }
                }
            }
        }
    }

    /// The calendar something new goes in.
    pub(crate) fn calendar_for_new(&self) -> Option<String> {
        let writable = |id: &String| self.calendars.iter().any(|s| s.id == *id && s.writable);
        self.main.calendar.clone().filter(writable).or_else(|| self.defaults.0.clone().filter(writable)).or_else(|| self.calendars.iter().find(|s| s.writable).map(|s| s.id.clone()))
    }

    /// One event: on its day, in the editor; or where it is, already there.
    fn arrive_one(&mut self, e: Incoming, calendar: String, cx: &mut Context<Self>) {
        let start = when_seconds(&e.from);
        let title = e.title.trim().to_string();
        let draft = draft_of(&e, calendar);
        let day = crate::sys::moment(start).day;
        self.main_choose(day, cx);
        let asked = self.store.clone().map(|store| store.ask(move |held| held.events(start - 1., start + 1., &[]).into_iter().any(|e| e.title.trim() == title && (e.start - start).abs() < 1.)));
        self.showing_arrived = true;
        cx.spawn(async move |this, cx| {
            let there = match asked {
                Some(asked) => asked.await.unwrap_or(false),
                None => false,
            };
            let _ = this.update(cx, |this, cx| {
                this.showing_arrived = false;
                if there {
                    this.arrival_said(tf("“{title}” is already in the calendar.", &[("title", &draft.title.trim())]), cx);
                } else {
                    let place = [format!("main:day-{}", day.number()), "main:new".to_string()].into_iter().find(|k| this.main.places.borrow().contains_key(k)).unwrap_or_else(|| "main:new".into());
                    this.open_editor(place, Target::NewEvent, None, Draft::Event(draft), cx);
                }
                this.show_arrived(cx);
            });
        })
        .detach();
    }

    /// Every event of a card, written in the calendar chosen, each to be
    /// taken back with ⌘Z.
    fn write_arrived(&mut self, events: Vec<Incoming>, calendar: String, cx: &mut Context<Self>) {
        for e in events {
            let mut draft = draft_of(&e, calendar.clone());
            if draft.title.trim().is_empty() {
                draft.title = t("New Event").into();
            }
            self.write(Target::NewEvent, None, Draft::Event(draft), false, cx);
        }
    }
}

/// What the card of several events is opened with.
pub(crate) struct Seed {
    events: Vec<Incoming>,
    calendar: String,
}

/// The card of several events.
pub(crate) struct Arrival {
    events: Vec<Incoming>,
    times: Vec<String>,
    calendar: String,
    pub(crate) menus: Menus,
    anchors: Anchors,
    pub(crate) scroll: ScrollHandle,
    done: bool,
}

impl Arrival {
    pub(crate) fn new(seed: Seed) -> Self {
        let times = seed.events.iter().take(MOST_NAMED).map(time_of).collect();
        Self { times, events: seed.events, calendar: seed.calendar, menus: Menus::default(), anchors: Anchors::default(), scroll: ScrollHandle::new(), done: false }
    }
}

impl Detail {
    pub(crate) fn arrival_content(&mut self, calendars: &[Source], theme: &Theme, cx: &mut Context<Self>) -> Div {
        let Some(a) = self.arrival.as_ref() else { return div() };
        let ink = theme.foreground;
        let more = a.events.len().saturating_sub(MOST_NAMED);
        let rows = a.events.iter().zip(&a.times).map(|(e, time)| {
            let title = if e.title.trim().is_empty() { t("New Event").to_string() } else { e.title.trim().to_string() };
            v_flex()
                .py(px(5.))
                .child(div().truncate().text_size(px(13.)).child(words(title)))
                .child(div().truncate().text_size(px(11.5)).text_color(theme.muted_foreground).child(words(time.clone())))
        });
        let chosen = calendars.iter().find(|s| s.id == a.calendar);
        let entries: Vec<Entry> = calendars.iter().filter(|s| s.writable).map(|s| Entry::Choice { id: s.id.clone().into(), icon: "icons/calendar.svg", label: s.title.clone().into(), picture: false, chosen: s.id == a.calendar }).collect();
        let pill = h_flex()
            .id(KEY)
            .relative()
            .h(px(26.))
            .min_w_0()
            .px(px(9.))
            .gap(px(6.))
            .items_center()
            .rounded(px(7.))
            .border_1()
            .border_color(ink.opacity(0.16))
            .bg(ink.opacity(0.06 * lit(KEY)))
            .text_size(px(12.5))
            .cursor_pointer()
            .child(anchor(&a.anchors, KEY))
            .child(hover_layer(KEY))
            .children(chosen.map(|s| div().size(px(9.)).flex_shrink_0().rounded_full().bg(crate::sources::hsla(s.color))))
            .child(div().min_w_0().truncate().child(words(chosen.map(|s| s.title.clone()).unwrap_or_default())))
            .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(12.)).text_color(theme.muted_foreground))
            .on_click(cx.listener(move |this, _, _, cx| {
                let window_h = this.placed_h();
                let Some(a) = this.arrival.as_mut() else { return };
                if a.menus.open.is_some() {
                    a.menus.close(cx);
                } else if let Some(b) = a.anchors.borrow().get(KEY).copied() {
                    a.menus.show_under(KEY, b, entries.clone());
                    a.menus.fit(b, crate::bubble::SHADE + 8., window_h - 8.);
                }
                cx.notify();
            }));
        v_flex()
            .p(px(PAD))
            .child(div().pt(px(4.)).pb(px(6.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(words(tf("{n} Events", &[("n", &a.events.len())]))))
            .child(
                div()
                    .relative()
                    .child(
                        v_flex()
                            .id("arrival-list")
                            .max_h(px(LIST_H))
                            .overflow_y_scroll()
                            .track_scroll(&a.scroll)
                            .children(rows)
                            .when(more > 0, |d| d.child(div().py(px(5.)).text_size(px(12.)).text_color(theme.muted_foreground).child(words(tf("and {n} more", &[("n", &more)]))))),
                    )
                    // In the card's own padding, clear of the words.
                    .child(div().absolute().top_0().bottom_0().left_0().right(px(-PAD)).flashing_scrollbar(&a.scroll)),
            )
            .child(h_flex().mt(px(10.)).min_h(px(34.)).items_center().gap(px(10.)).child(div().w(px(68.)).flex_shrink_0().text_size(px(12.5)).text_color(theme.muted_foreground).truncate().child(words(t("Calendar")))).child(pill))
            .child(
                h_flex()
                    .mt(px(12.))
                    .gap(px(8.))
                    .child(div().flex_1())
                    .child(choice_pill("arrival-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, theme).on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.arrival_end(false, cx);
                    })))
                    .child(choice_pill("arrival-add", "icons/plus.svg", t("Add"), Press::Primary, false, theme).on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.arrival_end(true, cx);
                    }))),
            )
    }

    pub(crate) fn arrival_overlays(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(a) = self.arrival.as_ref() else { return Vec::new() };
        let pick = Rc::new(|this: &mut Detail, _: &'static str, id: SharedString, _: &mut Window, cx: &mut Context<Detail>| {
            if let Some(a) = this.arrival.as_mut() {
                a.calendar = id.to_string();
                a.menus.close(cx);
            }
            cx.notify();
        });
        let close = Rc::new(|this: &mut Detail, cx: &mut Context<Detail>| {
            if let Some(a) = this.arrival.as_mut() {
                a.menus.close(cx);
            }
            cx.notify();
        });
        a.menus.render(pick, close, cx).into_iter().collect()
    }

    /// The card put away: its events written, or none of them. Escape shuts
    /// its list first.
    pub(crate) fn arrival_end(&mut self, add: bool, cx: &mut Context<Self>) {
        let Some(a) = self.arrival.as_mut() else { return };
        if !add && a.menus.open.is_some() {
            a.menus.close(cx);
            return cx.notify();
        }
        if std::mem::replace(&mut a.done, true) {
            return;
        }
        let (events, calendar) = (std::mem::take(&mut a.events), a.calendar.clone());
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                m.detail_editing = false;
                if add {
                    m.write_arrived(events, calendar, cx);
                }
                m.close_detail(cx);
                m.show_arrived(cx);
            });
        });
    }
}

#[cfg(test)]
mod tests {
    // Not all of it: gpui's own `test` would come too.
    use super::{apart, draft_of, path_of, PathBuf};
    use toki_core::ics;

    #[test]
    fn a_moved_time_stands_alone_and_leaves_its_gap() {
        let text = "BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:Weekly\nDTSTART:20270104T100000Z\nDTEND:20270104T110000Z\nRRULE:FREQ=WEEKLY\nEND:VEVENT\nBEGIN:VEVENT\nUID:a\nSUMMARY:Weekly\nRECURRENCE-ID:20270111T100000Z\nDTSTART:20270112T100000Z\nDTEND:20270112T110000Z\nEND:VEVENT\nBEGIN:VEVENT\nUID:b\nSTATUS:CANCELLED\nDTSTART:20270104T100000Z\nEND:VEVENT\nEND:VCALENDAR";
        let all = apart(ics::read(text));
        assert_eq!(all.len(), 2);
        let d = draft_of(&all[0], "c".into());
        assert_eq!(d.skips.len(), 1);
        assert!(draft_of(&all[1], "c".into()).repeat.is_none());
        // An hour long, whatever zone this machine is in.
        assert_eq!(toki_core::edit::minutes_between(d.from, d.to), 60);
    }

    #[test]
    fn an_event_of_a_file_keeps_its_own_alerts() {
        let of = |alarm: &str| draft_of(&ics::read(&format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nUID:a\nSUMMARY:Flight\nDTSTART:20270104T100000Z\nDTEND:20270104T110000Z\n{alarm}END:VEVENT\nEND:VCALENDAR"))[0], "c".into());
        let first = toki_core::edit::FirstAlerts { timed: Some(15), all_day: Some(-540) };
        for (alarm, alerts) in [("", vec![]), ("BEGIN:VALARM\nACTION:DISPLAY\nTRIGGER:-PT30M\nEND:VALARM\n", vec![30])] {
            let mut d = of(alarm);
            assert_eq!(d.alerts, alerts);
            // Made all day in the editor, it is given none of the settings'.
            d.set_all_day(true, first);
            assert_eq!(d.alerts, alerts);
        }
    }

    #[test]
    fn a_file_is_known_by_its_address() {
        assert_eq!(path_of("file:///Users/x/%E4%BC%9A%20100%25.ics"), PathBuf::from("/Users/x/会 100%.ics"));
        assert_eq!(path_of("/tmp/a.ics"), PathBuf::from("/tmp/a.ics"));
    }
}
