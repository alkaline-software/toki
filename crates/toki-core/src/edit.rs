//! What a person writes into an event or a reminder of their own, as plain
//! values: the app's editor fills one, and the store writes it to the
//! system (`sys/store.rs` in the app crate). Only what differs from the
//! thing as it was is written, so a field the editor does not show (an
//! event's people, a second alarm, a place picked on a map) stays as it is.

use crate::agenda::{Due, Event, Every, Moment, Reminder};
use crate::day::Day;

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
    pub repeat: Option<(Every, u32)>,
    /// Minutes before it starts that the system reminds the person; for
    /// one that lasts all day, before its first midnight, so -540 is 9:00
    /// on the day.
    pub alert: Option<i32>,
}

/// How long a new event lasts, in minutes.
pub const NEW_LENGTH: u16 = 60;
/// The hour a new event on another day starts at, in minutes.
pub const FIRST_HOUR: u16 = 9 * 60;

impl EventDraft {
    pub fn of(e: &Event) -> Self {
        let to = if e.all_day { Moment { day: e.last_day(), minute: 0 } } else { e.to };
        Self { calendar: e.source.clone(), title: e.title.clone(), all_day: e.all_day, from: e.from, to, location: e.location.clone().unwrap_or_default(), notes: e.notes.clone().unwrap_or_default(), repeat: e.repeats, alert: e.alert }
    }

    /// A new event on `day`: today at the next whole hour that has room
    /// before midnight, another day at nine, an hour long.
    pub fn new_on(day: Day, now: Moment, calendar: String) -> Self {
        let hour = if day == now.day && now.minute < 23 * 60 { (now.minute / 60 + 1) * 60 } else { FIRST_HOUR };
        let from = Moment { day, minute: hour.min(23 * 60) };
        Self { calendar, title: String::new(), all_day: false, from, to: later(from, NEW_LENGTH), location: String::new(), notes: String::new(), repeat: None, alert: None }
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
            when: self.all_day != was.all_day || self.from != was.from || (if self.all_day { self.to.day != was.to.day } else { self.to != was.to }),
            location: self.location != was.location,
            notes: self.notes != was.notes,
            repeat: self.repeat != was.repeat,
            alert: self.alert != was.alert,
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
    pub repeat: bool,
    pub alert: bool,
}

impl Changed {
    /// Everything: a new thing has nothing to keep.
    pub fn all() -> Self {
        Self { calendar: true, title: true, when: true, location: true, notes: true, repeat: true, alert: true }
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
    pub repeat: Option<(Every, u32)>,
    /// 0 none, 1 high, 5 medium, 9 low, as the system has it.
    pub priority: u8,
    pub notes: String,
}

impl ReminderDraft {
    pub fn of(r: &Reminder) -> Self {
        Self { list: r.source.clone(), title: r.title.clone(), due: r.due, repeat: r.repeats, priority: r.priority, notes: r.notes.clone().unwrap_or_default() }
    }

    /// A new reminder, due on `day` with no time, or on none.
    pub fn new_on(day: Option<Day>, list: String) -> Self {
        Self { list, title: String::new(), due: day.map(|d| Due { year: d.year, month: d.month, day: d.day, time: None }), repeat: None, priority: 0, notes: String::new() }
    }

    pub fn changed(&self, was: &Self) -> Changed {
        Changed { calendar: self.list != was.list, title: self.title != was.title, when: self.due != was.due, location: false, notes: self.notes != was.notes, repeat: self.repeat != was.repeat || self.priority != was.priority, alert: false }
    }

    /// The day it is due set, its time kept; none takes the time and the
    /// repeat with it, which a reminder with no day cannot have.
    pub fn set_day(&mut self, day: Option<Day>) {
        match day {
            Some(d) => self.due = Some(Due { year: d.year, month: d.month, day: d.day, time: self.due.and_then(|d| d.time) }),
            None => {
                self.due = None;
                self.repeat = None;
            }
        }
    }

    /// The time it is due set, on its day.
    pub fn set_time(&mut self, minute: Option<u16>) {
        if let Some(d) = self.due.as_mut() {
            d.time = minute.map(|m| ((m / 60) as u8, (m % 60) as u8));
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
        e.alert = Some(10);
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
        r.repeat = Some((Every::Week, 1));
        assert_eq!(r.due.unwrap().time, Some((9, 30)));
        r.set_day(Some(Day::new(2026, 12, 25)));
        assert_eq!(r.due.unwrap().time, Some((9, 30)), "a new day keeps the time");
        r.set_day(None);
        assert_eq!((r.due, r.repeat), (None, None));
        r.set_time(Some(600));
        assert_eq!(r.due, None);
    }
}
