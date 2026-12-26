//! What a person writes into an event or a reminder of their own, as plain
//! values: the app's editor fills one, and the store writes it to the
//! system (`sys/store.rs` in the app crate). Only what differs from the
//! thing as it was is written, so a field the editor does not show (an
//! event's people, a second alarm, a place picked on a map) stays as it is.

use crate::agenda::{Due, Event, Moment, Reminder};
use crate::day::Day;
use crate::ics::Rule;

/// An event as the editor has it.
#[derive(Clone, Debug, PartialEq)]
pub struct EventDraft {
    pub calendar: String,
    pub title: String,
    pub all_day: bool,
    /// When it starts and ends. For one that lasts all day, the first day
    /// and the last, each whole, and the minutes are not read.
    pub from: Moment,
    pub to: Moment,
    pub location: String,
    pub notes: String,
    /// A link kept with it, as it is typed.
    pub url: String,
    /// How it repeats, whole: its days, its end and all.
    pub repeat: Option<Rule>,
    /// The times one from a calendar file does not happen at, in seconds
    /// since 1970.
    pub skips: Vec<f64>,
    /// Minutes before it starts that the system reminds the person, at
    /// most `MOST_ALERTS`, as the system's Calendar adds them; for one that
    /// lasts all day, before its first midnight, so -540 is 9:00 on the day.
    pub alerts: Vec<i32>,
    /// The time zone its hours are in: the one the calendar is shown in, a
    /// zone of its own (a flight, a ticket bought for a place), or none,
    /// floating at the same hour wherever the person is (a run at nine).
    pub zone: EventZone,
}

/// The time zone an event's hours are read in, as the system's Calendar
/// has them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum EventZone {
    /// The zone the calendar is shown in: a new event's.
    #[default]
    Shown,
    /// A zone of its own, by its name.
    In(String),
    /// None: the same hour in every zone.
    Floating,
}

/// How long a new event lasts, in minutes.
pub const NEW_LENGTH: u16 = 60;
/// The hour a new event on another day starts at, in minutes.
pub const FIRST_HOUR: u16 = 9 * 60;

impl EventDraft {
    pub fn of(e: &Event) -> Self {
        let to = if e.all_day { Moment { day: e.last_day(), minute: 0 } } else { e.to };
        Self { calendar: e.source.clone(), title: e.title.clone(), all_day: e.all_day, from: e.from, to, location: e.location.clone().unwrap_or_default(), notes: e.notes.clone().unwrap_or_default(), url: e.url.clone().unwrap_or_default(), repeat: e.rule.clone(), skips: Vec::new(), alerts: e.alerts.iter().copied().take(MOST_ALERTS).collect(), zone: e.zone.clone().map_or(EventZone::Floating, EventZone::In) }
    }

    /// A new event on `day`: today at the next whole hour that has room
    /// before midnight, another day at nine, an hour long.
    pub fn new_on(day: Day, now: Moment, calendar: String) -> Self {
        let hour = if day == now.day && now.minute < 23 * 60 { (now.minute / 60 + 1) * 60 } else { FIRST_HOUR };
        let from = Moment { day, minute: hour.min(23 * 60) };
        Self { calendar, title: String::new(), all_day: false, from, to: later(from, NEW_LENGTH), location: String::new(), notes: String::new(), url: String::new(), repeat: None, skips: Vec::new(), alerts: Vec::new(), zone: EventZone::Shown }
    }

    /// The start moved, the end with it by as much, so it lasts as long.
    pub fn move_start(&mut self, to: Moment) {
        let length = minutes_between(self.from, self.to);
        self.from = to;
        self.to = later(to, length.max(0) as u16);
    }

    /// The end moved; one before the start takes the start along, an hour
    /// before it, so the two never cross.
    pub fn move_end(&mut self, to: Moment) {
        self.to = to;
        if minutes_between(self.from, self.to) < 0 {
            self.from = earlier(to, NEW_LENGTH);
        }
    }

    /// Whether it can be written: an end after its start, or on the same
    /// day or later for one all day.
    pub fn fits(&self) -> bool {
        if self.all_day { self.to.day >= self.from.day } else { minutes_between(self.from, self.to) >= 0 }
    }

    /// The parts that differ from `was`, by name.
    pub fn changed(&self, was: &Self) -> Changed {
        Changed {
            calendar: self.calendar != was.calendar,
            title: self.title != was.title,
            when: self.all_day != was.all_day || self.from != was.from || (if self.all_day { self.to.day != was.to.day } else { self.to != was.to }) || self.zone != was.zone,
            location: self.location != was.location,
            notes: self.notes != was.notes,
            url: self.url != was.url,
            repeat: self.repeat != was.repeat,
            alert: self.alerts != was.alerts,
        }
    }
}

/// Which parts of a draft differ from the thing as it was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Changed {
    pub calendar: bool,
    pub title: bool,
    pub when: bool,
    pub location: bool,
    pub notes: bool,
    pub url: bool,
    pub repeat: bool,
    pub alert: bool,
}

impl Changed {
    /// Everything: a new thing has nothing to keep.
    pub fn all() -> Self {
        Self { calendar: true, title: true, when: true, location: true, notes: true, url: true, repeat: true, alert: true }
    }

    pub fn any(self) -> bool {
        self != Self::default()
    }
}

/// A reminder as the editor has it.
#[derive(Clone, Debug, PartialEq)]
pub struct ReminderDraft {
    pub list: String,
    pub title: String,
    pub due: Option<Due>,
    pub repeat: Option<Rule>,
    /// 0 none, 1 high, 5 medium, 9 low, as the system has it.
    pub priority: u8,
    pub notes: String,
    pub url: String,
    /// Minutes before the time it is due that the system tells the person;
    /// none without a time.
    pub alert: Option<i32>,
}

impl ReminderDraft {
    pub fn of(r: &Reminder) -> Self {
        Self { list: r.source.clone(), title: r.title.clone(), due: r.due, repeat: r.rule.clone(), priority: r.priority, notes: r.notes.clone().unwrap_or_default(), url: r.url.clone().unwrap_or_default(), alert: r.alert }
    }

    /// A new reminder, due on `day` with no time, or on none.
    pub fn new_on(day: Option<Day>, list: String) -> Self {
        Self { list, title: String::new(), due: day.map(|d| Due { year: d.year, month: d.month, day: d.day, time: None }), repeat: None, priority: 0, notes: String::new(), url: String::new(), alert: None }
    }

    pub fn changed(&self, was: &Self) -> Changed {
        Changed { calendar: self.list != was.list, title: self.title != was.title, when: self.due != was.due, location: false, notes: self.notes != was.notes, url: self.url != was.url, repeat: self.repeat != was.repeat || self.priority != was.priority, alert: self.alert != was.alert }
    }

    /// The day it is due set, its time kept; none takes the time and the
    /// repeat with it, which a reminder with no day cannot have.
    pub fn set_day(&mut self, day: Option<Day>) {
        match day {
            Some(d) => self.due = Some(Due { year: d.year, month: d.month, day: d.day, time: self.due.and_then(|d| d.time) }),
            None => {
                self.due = None;
                self.repeat = None;
                self.alert = None;
            }
        }
    }

    /// The time it is due set, on its day. A time given where there was
    /// none is told at, as the system's Reminders has it; none takes the
    /// alert with it.
    pub fn set_time(&mut self, minute: Option<u16>) {
        if let Some(d) = self.due.as_mut() {
            let had = d.time.is_some();
            d.time = minute.map(|m| ((m / 60) as u8, (m % 60) as u8));
            match (had, minute) {
                (_, None) => self.alert = None,
                (false, Some(_)) => self.alert = self.alert.or(Some(0)),
                _ => {}
            }
        }
    }
}

/// The minutes from one moment to another, less than none when it is
/// before.
pub fn minutes_between(from: Moment, to: Moment) -> i64 {
    (i64::from(to.day.number()) - i64::from(from.day.number())) * 1440 + i64::from(to.minute) - i64::from(from.minute)
}

/// So many minutes after a moment.
pub fn later(at: Moment, minutes: u16) -> Moment {
    let all = i64::from(at.day.number()) * 1440 + i64::from(at.minute) + i64::from(minutes);
    Moment { day: Day::from_number(all.div_euclid(1440) as i32), minute: all.rem_euclid(1440) as u16 }
}

/// So many minutes before a moment.
pub fn earlier(at: Moment, minutes: u16) -> Moment {
    let all = i64::from(at.day.number()) * 1440 + i64::from(at.minute) - i64::from(minutes);
    Moment { day: Day::from_number(all.div_euclid(1440) as i32), minute: all.rem_euclid(1440) as u16 }
}

/// So many minutes from a moment, before it for less than none.
pub fn moved(at: Moment, minutes: i64) -> Moment {
    let all = i64::from(at.day.number()) * 1440 + i64::from(at.minute) + minutes;
    Moment { day: Day::from_number(all.div_euclid(1440) as i32), minute: all.rem_euclid(1440) as u16 }
}

/// The part of a thing a hand has: all of it, or one of its ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    All,
    Start,
    End,
}

/// Where a hand is on a calendar's page: a day, and in its hours, the minute.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    pub day: Day,
    pub minute: Option<i32>,
}

/// What a time carried in the hours comes to rest on, in minutes.
pub const STEP: i64 = 15;

/// When a thing is, from `from` to `to` (its last day where it lasts all
/// day), once a hand that took hold of it at `grab` is at `now`: its hours go
/// by the quarter; carried from the hours to a day it lasts all of it, and
/// from the days into the hours it is there for an hour. An end never passes
/// the other.
pub fn carried(from: Moment, to: Moment, all_day: bool, hold: Hold, grab: Spot, now: Spot) -> (Moment, Moment, bool) {
    let at = |s: Spot, minute: i32| i64::from(s.day.number()) * 1440 + i64::from(minute);
    let whole = |m: Moment| i64::from(m.day.number()) * 1440 + i64::from(m.minute);
    let quarter = |all: i64| (all + STEP / 2).div_euclid(STEP) * STEP;
    let moment = |all: i64| Moment { day: Day::from_number(all.div_euclid(1440) as i32), minute: all.rem_euclid(1440) as u16 };
    match (hold, now.minute) {
        (Hold::All, None) if grab.minute.is_some() => {
            let day = Moment { day: now.day, minute: 0 };
            (day, day, true)
        }
        (Hold::All, None) => {
            let days = now.day.number() - grab.day.number();
            (Moment { day: from.day.plus(days), ..from }, Moment { day: to.day.plus(days), ..to }, all_day)
        }
        (Hold::All, Some(minute)) => match grab.minute {
            Some(held) => {
                // On the day the hand is on, from its first moment to its last.
                let start = quarter(whole(from) + at(now, minute) - at(grab, held)).clamp(at(now, 0), at(now, 1440) - STEP);
                (moment(start), moment(start + minutes_between(from, to)), false)
            }
            None => {
                let start = at(now, minute).div_euclid(STEP) * STEP;
                (moment(start), moment(start + i64::from(NEW_LENGTH)), false)
            }
        },
        (Hold::Start, None) => (Moment { day: now.day.min(to.day), ..from }, to, all_day),
        (Hold::End, None) => (from, Moment { day: now.day.max(from.day), ..to }, all_day),
        (Hold::Start, Some(minute)) => (moment(quarter(at(now, minute)).min(whole(to) - STEP)), to, false),
        (Hold::End, Some(minute)) => (from, moment(quarter(at(now, minute)).max(whole(from) + STEP)), false),
    }
}

impl EventDraft {
    /// The draft of an event shown from `was` to there, once it is shown from
    /// `from` to `to`: its hours go by as much on the clocks of its own zone.
    pub fn carry(&mut self, was: (Moment, Moment), (from, to, all_day): (Moment, Moment, bool)) {
        if all_day || self.all_day {
            (self.from, self.to) = (from, to);
            if self.all_day && !all_day {
                self.zone = EventZone::Shown;
            }
            self.all_day = all_day;
        } else {
            self.from = moved(self.from, minutes_between(was.0, from));
            self.to = moved(self.to, minutes_between(was.1, to));
        }
    }
}

/// An event's draft as a reminder's, for an editor switched from one to
/// the other: its name, notes and repeat kept, and when it starts, the day
/// and the time unless it lasts all day. The list and the priority are
/// those of `was`, the reminder's draft before an earlier switch, if there
/// was one.
pub fn as_reminder(e: &EventDraft, list: String, was: Option<&ReminderDraft>) -> ReminderDraft {
    let d = e.from.day;
    let time = (!e.all_day).then_some(((e.from.minute / 60) as u8, (e.from.minute % 60) as u8));
    ReminderDraft {
        list: was.map_or(list, |w| w.list.clone()),
        title: e.title.clone(),
        due: Some(Due { year: d.year, month: d.month, day: d.day, time }),
        repeat: e.repeat.clone(),
        priority: was.map_or(0, |w| w.priority),
        notes: e.notes.clone(),
        url: e.url.clone(),
        alert: (!e.all_day).then(|| told_at(e.alerts.first().copied())).flatten(),
    }
}

/// A reminder's draft as an event's, the way back: due at a time, it
/// starts then and lasts as long as `was` did, the event's draft before an
/// earlier switch, or an hour; due on a day alone, it lasts that day; due
/// on none, it keeps the times of `was`, or starts as a new event on `day`
/// does. The calendar, the place and the alert are those of `was`.
pub fn as_event(r: &ReminderDraft, calendar: String, was: Option<&EventDraft>, day: Day, now: Moment) -> EventDraft {
    let mut e = was.cloned().unwrap_or_else(|| EventDraft::new_on(day, now, calendar));
    let length = if e.all_day { NEW_LENGTH } else { minutes_between(e.from, e.to).clamp(0, i64::from(u16::MAX)) as u16 };
    if let Some(due) = r.due {
        match due.minute() {
            Some(minute) => {
                e.all_day = false;
                e.from = Moment { day: due.on(), minute };
                e.to = later(e.from, length);
            }
            None => {
                e.all_day = true;
                e.from = Moment { day: due.on(), minute: 0 };
                e.to = e.from;
            }
        }
        e.repeat = r.repeat.clone();
    }
    e.title = r.title.clone();
    e.notes = r.notes.clone();
    e.url = r.url.clone();
    // The alert the reminder was given from the event's leaves the event's
    // as it was; another one chosen there is taken.
    if r.due.is_some_and(|d| d.time.is_some()) && r.alert != told_at(e.alerts.first().copied()) {
        e.alerts = r.alert.into_iter().collect();
    }
    e
}

/// An event's alert as a reminder's: one before it starts is kept, and
/// none is the reminder's time, which the system's Reminders tells at.
fn told_at(alert: Option<i32>) -> Option<i32> {
    alert.filter(|m| *m >= 0).or(Some(0))
}

/// The most alerts an event is given, as the person asked: the system's
/// Calendar adds as many as one likes.
pub const MOST_ALERTS: usize = 3;

/// A time as a person types it, in minutes since midnight: `9`, `930`,
/// `9:30`, `09.30`, `21:05`, `9pm`, `9:30 am`, `下午3点`, `15時`. None for
/// what is no time.
pub fn parse_time(text: &str) -> Option<u16> {
    let t = text.trim().to_lowercase();
    if t.is_empty() {
        return None;
    }
    let pm = t.contains("pm") || t.contains("p.m") || t.contains("下午") || t.contains("晚上") || t.contains("午後");
    let am = t.contains("am") || t.contains("a.m") || t.contains("上午") || t.contains("早上") || t.contains("午前");
    let digits: Vec<String> = t.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(String::from).collect();
    let (h, m): (u32, u32) = match digits.as_slice() {
        [one] if one.len() <= 2 => (one.parse().ok()?, 0),
        [one] if one.len() <= 4 => {
            let (h, m) = one.split_at(one.len() - 2);
            (h.parse().ok()?, m.parse().ok()?)
        }
        [h, m] if m.len() <= 2 => (h.parse().ok()?, m.parse().ok()?),
        _ => return None,
    };
    // Half past, in Chinese and Japanese.
    let m = if m == 0 && (t.contains('半')) { 30 } else { m };
    if m > 59 {
        return None;
    }
    // With a half of the day named, the hour is one of twelve.
    let h = match (h, pm, am) {
        (13.., true, _) | (13.., _, true) => return None,
        (12, false, true) => 0,
        (1..=11, true, _) => h + 12,
        (0..=23, _, _) => h,
        _ => return None,
    };
    Some((h * 60 + m) as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u8, d: u8, h: u16, mi: u16) -> Moment {
        Moment { day: Day::new(y, mo, d), minute: h * 60 + mi }
    }

    #[test]
    fn another_zone_or_floating_is_a_change_of_when() {
        let was = EventDraft::new_on(Day::new(2026, 12, 21), at(2026, 12, 21, 8, 0), "c".into());
        assert_eq!(was.zone, EventZone::Shown);
        let mut d = was.clone();
        d.zone = EventZone::In("Asia/Tokyo".into());
        assert!(d.changed(&was).when);
        d.zone = EventZone::Floating;
        assert!(d.changed(&was).when);
        assert!(!was.changed(&was).when);
    }

    #[test]
    fn a_switch_between_event_and_reminder_keeps_what_both_have() {
        let now = at(2026, 12, 21, 8, 0);
        let mut e = EventDraft::new_on(Day::new(2026, 12, 24), now, "cal".into());
        (e.title, e.notes, e.location) = ("Dinner".into(), "Bring wine".into(), "Mia's".into());
        e.move_start(at(2026, 12, 24, 18, 30));
        e.move_end(at(2026, 12, 24, 21, 0));
        let r = as_reminder(&e, "list".into(), None);
        assert_eq!((r.title.as_str(), r.notes.as_str(), r.list.as_str()), ("Dinner", "Bring wine", "list"));
        assert_eq!(r.due, Some(Due { year: 2026, month: 12, day: 24, time: Some((18, 30)) }));
        // Back unchanged: the event as it was, its place and length too.
        assert_eq!(as_event(&r, "other".into(), Some(&e), now.day, now), e);
        // The reminder moved to nine on Christmas: the event follows, as long as it was.
        let mut later_r = r.clone();
        later_r.set_day(Some(Day::new(2026, 12, 25)));
        later_r.set_time(Some(9 * 60));
        let back = as_event(&later_r, "other".into(), Some(&e), now.day, now);
        assert_eq!((back.from, back.to, back.location.as_str(), back.calendar.as_str()), (at(2026, 12, 25, 9, 0), at(2026, 12, 25, 11, 30), "Mia's", "cal"));
        // Due on a day alone: all that day. Due on none: the times it had.
        later_r.set_time(None);
        let day = as_event(&later_r, "c".into(), None, now.day, now);
        assert!(day.all_day && day.from.day == Day::new(2026, 12, 25) && day.to.day == day.from.day);
        later_r.set_day(None);
        assert_eq!(as_event(&later_r, "c".into(), Some(&e), now.day, now).from, e.from);
        // An event all day becomes a reminder due that day with no time.
        let mut whole = e.clone();
        whole.all_day = true;
        assert_eq!(as_reminder(&whole, "l".into(), Some(&r)).due.and_then(|d| d.time), None);
    }

    #[test]
    fn a_reminder_with_a_time_is_told_at_it_and_keeps_its_alert_through_a_switch() {
        let now = at(2026, 12, 21, 8, 0);
        let mut e = EventDraft::new_on(Day::new(2026, 12, 24), now, "cal".into());
        e.url = "https://example.com".into();
        // An event with no alert: the reminder is told at its time, and
        // back again the event has none still.
        let mut r = as_reminder(&e, "list".into(), None);
        assert_eq!((r.alert, r.url.as_str()), (Some(0), "https://example.com"));
        assert_eq!(as_event(&r, "c".into(), Some(&e), now.day, now).alerts, Vec::<i32>::new());
        // Another alert chosen on the reminder is the event's.
        r.alert = Some(15);
        assert_eq!(as_event(&r, "c".into(), Some(&e), now.day, now).alerts, vec![15]);
        // A reminder given a time is told at it; without one, it is told at none.
        let mut plain = ReminderDraft::new_on(Some(Day::new(2026, 12, 24)), "list".into());
        assert_eq!(plain.alert, None);
        plain.set_time(Some(9 * 60));
        assert_eq!(plain.alert, Some(0));
        plain.alert = Some(30);
        plain.set_time(Some(10 * 60));
        assert_eq!(plain.alert, Some(30));
        plain.set_time(None);
        assert_eq!(plain.alert, None);
    }

    #[test]
    fn what_is_carried_goes_by_the_quarter_and_keeps_its_length() {
        let spot = |d: u8, minute: Option<i32>| Spot { day: Day::new(2026, 12, d), minute };
        let (from, to) = (at(2026, 12, 28, 10, 0), at(2026, 12, 28, 11, 30));
        // Held forty minutes in, let go a day on at 14:07 on the page.
        assert_eq!(carried(from, to, false, Hold::All, spot(28, Some(640)), spot(29, Some(887))), (at(2026, 12, 29, 14, 0), at(2026, 12, 29, 15, 30), false));
        // Over midnight, both ways.
        assert_eq!(carried(from, to, false, Hold::All, spot(28, Some(600)), spot(28, Some(1410))).1, at(2026, 12, 29, 1, 0));
        // On the month's page the hours stay.
        assert_eq!(carried(from, to, false, Hold::All, spot(28, None), spot(31, None)), (at(2026, 12, 31, 10, 0), at(2026, 12, 31, 11, 30), false));
        // To the row of all day, and out of it.
        let day = |d: u8| at(2026, 12, d, 0, 0);
        assert_eq!(carried(from, to, false, Hold::All, spot(28, Some(640)), spot(30, None)), (day(30), day(30), true));
        assert_eq!(carried(day(28), day(29), true, Hold::All, spot(28, None), spot(30, Some(613))), (at(2026, 12, 30, 10, 0), at(2026, 12, 30, 11, 0), false));
        // Its ends, which never pass each other.
        assert_eq!(carried(from, to, false, Hold::End, spot(28, Some(690)), spot(28, Some(772))).1, at(2026, 12, 28, 12, 45));
        assert_eq!(carried(from, to, false, Hold::End, spot(28, Some(690)), spot(28, Some(300))).1, at(2026, 12, 28, 10, 15));
        assert_eq!(carried(from, to, false, Hold::Start, spot(28, Some(600)), spot(28, Some(900))).0, at(2026, 12, 28, 11, 15));
        assert_eq!(carried(day(28), day(28), true, Hold::End, spot(28, None), spot(31, None)), (day(28), day(31), true));
        assert_eq!(carried(day(28), day(30), true, Hold::Start, spot(28, None), spot(31, None)).0, day(30));
    }

    #[test]
    fn what_is_in_a_zone_of_its_own_is_carried_on_its_clocks() {
        let mut d = EventDraft::new_on(Day::new(2026, 12, 28), at(2026, 12, 27, 8, 0), "c".into());
        d.zone = EventZone::In("Asia/Tokyo".into());
        // Shown from 11 to 12 where the calendar is; 9 to 10 in its own.
        let was = (at(2026, 12, 28, 11, 0), at(2026, 12, 28, 12, 0));
        d.carry(was, (at(2026, 12, 29, 13, 30), at(2026, 12, 29, 14, 45), false));
        assert_eq!((d.from, d.to), (at(2026, 12, 29, 11, 30), at(2026, 12, 29, 12, 45)));
        assert_eq!(d.zone, EventZone::In("Asia/Tokyo".into()));
        d.carry(was, (at(2026, 12, 30, 0, 0), at(2026, 12, 30, 0, 0), true));
        assert!(d.all_day && d.from.day == Day::new(2026, 12, 30));
    }

    #[test]
    fn times_are_read_as_people_type_them() {
        for (typed, minute) in [("9", 540), ("09", 540), ("930", 570), ("0930", 570), ("9:30", 570), ("09.30", 570), ("21:05", 1265), ("9pm", 1260), ("9:30 PM", 1290), ("12am", 0), ("12 pm", 720), ("0:00", 0), ("下午3点", 900), ("下午3点半", 930), ("15時", 900), ("午前9時15分", 555)] {
            assert_eq!(parse_time(typed), Some(minute), "{typed}");
        }
        for typed in ["", "abc", "25:00", "9:75", "13pm", "1:2:3", "12345"] {
            assert_eq!(parse_time(typed), None, "{typed}");
        }
    }

    #[test]
    fn a_new_event_starts_at_the_next_hour_today_and_at_nine_another_day() {
        let now = at(2026, 12, 21, 14, 20);
        let today = EventDraft::new_on(now.day, now, "c".into());
        assert_eq!((today.from, today.to), (at(2026, 12, 21, 15, 0), at(2026, 12, 21, 16, 0)));
        let other = EventDraft::new_on(Day::new(2026, 12, 24), now, "c".into());
        assert_eq!((other.from, other.to), (at(2026, 12, 24, 9, 0), at(2026, 12, 24, 10, 0)));
        // Late at night it starts at eleven and runs past midnight.
        let late = EventDraft::new_on(now.day, at(2026, 12, 21, 22, 50), "c".into());
        assert_eq!((late.from, late.to), (at(2026, 12, 21, 23, 0), at(2026, 12, 22, 0, 0)));
    }

    #[test]
    fn the_end_keeps_its_distance_and_never_comes_before_the_start() {
        let mut d = EventDraft::new_on(Day::new(2026, 12, 24), at(2026, 12, 21, 8, 0), "c".into());
        d.move_start(at(2026, 12, 24, 23, 30));
        assert_eq!(d.to, at(2026, 12, 25, 0, 30));
        d.move_end(at(2026, 12, 24, 20, 0));
        assert_eq!((d.from, d.to), (at(2026, 12, 24, 19, 0), at(2026, 12, 24, 20, 0)));
        assert!(d.fits());
        d.to = at(2026, 12, 24, 18, 0);
        assert!(!d.fits());
        d.all_day = true;
        assert!(d.fits(), "the same day, all of it");
    }

    #[test]
    fn only_what_was_changed_is_said() {
        let d = EventDraft::new_on(Day::new(2026, 12, 24), at(2026, 12, 21, 8, 0), "c".into());
        let mut e = d.clone();
        assert!(!e.changed(&d).any());
        e.title = "Lunch".into();
        e.alerts = vec![10, 60];
        assert_eq!(e.changed(&d), Changed { title: true, alert: true, ..Changed::default() });
        // An all-day event's minutes are not read.
        let (mut a, mut b) = (d.clone(), d.clone());
        a.all_day = true;
        b.all_day = true;
        b.to.minute = 300;
        assert!(!b.changed(&a).any());
    }

    #[test]
    fn a_reminder_with_no_day_has_no_time_or_repeat() {
        let mut r = ReminderDraft::new_on(Some(Day::new(2026, 12, 24)), "l".into());
        r.set_time(Some(570));
        r.repeat = Some(Rule::plain(crate::agenda::Every::Week, 1));
        assert_eq!(r.due.unwrap().time, Some((9, 30)));
        r.set_day(Some(Day::new(2026, 12, 25)));
        assert_eq!(r.due.unwrap().time, Some((9, 30)), "a new day keeps the time");
        r.set_day(None);
        assert!(r.due.is_none() && r.repeat.is_none());
        r.set_time(Some(600));
        assert_eq!(r.due, None);
    }
}
