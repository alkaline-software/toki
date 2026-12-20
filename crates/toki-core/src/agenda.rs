//! What the system's calendar holds, as plain values: the app reads them
//! from the system (`sys/store.rs` in the app crate) and everything that
//! decides what is shown works on these, with no system asked.

use crate::day::Day;

/// A time on a clock in the person's own time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub day: Day,
    /// Minutes since the day began.
    pub minute: u16,
}

/// A calendar or a list of reminders.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub id: String,
    pub title: String,
    /// Red, green and blue, 0 to 1.
    pub color: [f32; 3],
    /// False for one that is only followed (a holiday calendar).
    pub writable: bool,
}

/// One occurrence of an event; a repeating event is one of these a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The same for every occurrence of a repeating event: an occurrence
    /// is known by this and its start.
    pub id: String,
    pub source: String,
    pub title: String,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub url: Option<String>,
    pub all_day: bool,
    /// Seconds since 1970.
    pub start: f64,
    pub end: f64,
    /// The same two as the person's clock has them.
    pub from: Moment,
    pub to: Moment,
}

impl Event {
    /// The last day it is on. One that ends as a day begins was over the
    /// day before.
    pub fn last_day(&self) -> Day {
        if self.to.minute == 0 && self.to.day > self.from.day { self.to.day.plus(-1) } else { self.to.day }
    }

    pub fn is_on(&self, day: Day) -> bool {
        self.from.day <= day && day <= self.last_day()
    }

    /// When it starts and when it ends, each only on the day it does:
    /// neither for an event that lasts all day, or on a day it only runs
    /// through.
    pub fn hours_on(&self, day: Day) -> (Option<u16>, Option<u16>) {
        if self.all_day {
            return (None, None);
        }
        ((self.from.day == day).then_some(self.from.minute), (self.last_day() == day).then_some(self.to.minute))
    }
}

/// When a reminder is due, as the person set it: a day, and a time only
/// when they gave one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Due {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub time: Option<(u8, u8)>,
}

impl Due {
    pub fn on(self) -> Day {
        Day::new(self.year, self.month, self.day)
    }

    pub fn minute(self) -> Option<u16> {
        self.time.map(|(h, m)| u16::from(h) * 60 + u16::from(m))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub id: String,
    pub source: String,
    pub title: String,
    pub notes: Option<String>,
    pub url: Option<String>,
    /// 0 none, 1 high, 5 medium, 9 low, as the system has it.
    pub priority: u8,
    pub due: Option<Due>,
    /// How often it repeats, and every how many.
    pub repeats: Option<(Every, u32)>,
    /// Ticked off.
    pub done: bool,
}

impl Reminder {
    /// The days it is for: the day it is due, or for one that repeats, from
    /// that day to the one before it is due again.
    pub fn span(&self) -> Option<(Day, Day)> {
        let first = self.due?.on();
        let last = match self.repeats {
            Some((Every::Day, n)) => first.plus(n as i32 - 1),
            Some((Every::Week, n)) => first.plus(7 * n as i32 - 1),
            Some((Every::Month, n)) => first.plus_months(n as i32).plus(-1),
            Some((Every::Year, n)) => first.plus_months(12 * n as i32).plus(-1),
            None => first,
        };
        Some((first, last))
    }
}

/// Something on a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item<'a> {
    Event(&'a Event),
    Reminder(&'a Reminder),
}

impl<'a> Item<'a> {
    pub fn source(self) -> &'a str {
        match self {
            Item::Event(e) => &e.source,
            Item::Reminder(r) => &r.source,
        }
    }
}

/// What a day holds, in the order it is shown: what has no time first,
/// then by the time each starts.
pub fn on_day<'a>(events: &'a [Event], reminders: &'a [Reminder], day: Day) -> Vec<Item<'a>> {
    let mut found: Vec<(Option<u16>, Item)> = events.iter().filter(|e| e.is_on(day)).map(|e| (e.hours_on(day).0, Item::Event(e))).collect();
    found.extend(reminders.iter().filter_map(|r| r.due.filter(|d| d.on() == day).map(|d| (d.minute(), Item::Reminder(r)))));
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, item)| item).collect()
}

/// A group of the list of open reminders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Those that do not repeat, with no day or one not yet past.
    Once,
    /// Those whose days are all past.
    Overdue,
    /// Those that repeat this often, in the days they are for now.
    Each(Every, u32),
    /// Those that repeat and are not due yet.
    Later,
}

/// Every open reminder in its group, the groups in the order they are
/// shown, none of them empty.
pub fn groups(reminders: &[Reminder], today: Day) -> Vec<(Group, Vec<&Reminder>)> {
    let mut found: Vec<((u8, u32, Every), Group, &Reminder)> = reminders
        .iter()
        .filter(|r| !r.done)
        .map(|r| {
            let group = match (r.span(), r.repeats) {
                (Some((_, last)), _) if last < today => Group::Overdue,
                (Some((first, _)), Some(_)) if first > today => Group::Later,
                (Some(_), Some((every, n))) => Group::Each(every, n),
                _ => Group::Once,
            };
            let place = match group {
                Group::Once => (0, 0, Every::Day),
                Group::Overdue => (1, 0, Every::Day),
                // The oftener first. A month is told from 4 weeks by its
                // length, and a year from 12 months by its kind.
                Group::Each(every, n) => (2, n * [1, 7, 30, 365][every as usize], every),
                Group::Later => (3, 0, Every::Day),
            };
            (place, group, r)
        })
        .collect();
    // With no day first, then by the day and the time.
    found.sort_by_key(|(place, _, r)| (*place, r.due));
    let mut out: Vec<(Group, Vec<&Reminder>)> = Vec::new();
    for (_, group, r) in found {
        match out.last_mut() {
            Some((g, list)) if *g == group => list.push(r),
            _ => out.push((group, vec![r])),
        }
    }
    out
}

/// A piece of what a person wrote: where it is in the text, and the link
/// it is, when it is one.
pub fn links(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(at) = text[from..].find("http").map(|i| i + from) {
        let rest = &text[at..];
        if !(rest.starts_with("http://") || rest.starts_with("https://")) {
            from = at + 4;
            continue;
        }
        let end = rest.find(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '"' | '，' | '。' | '、' | '；' | '）' | '】' | '」')).unwrap_or(rest.len());
        // A sentence's mark after a link is the sentence's, and so is the
        // bracket round it, unless the link opened one itself.
        let mut link = &rest[..end];
        while let Some(c) = link.chars().next_back() {
            let closes = c == ')' && link.matches(')').count() > link.matches('(').count();
            if !(closes || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | ']' | '}')) {
                break;
            }
            link = &link[..link.len() - c.len_utf8()];
        }
        if link.split_once("//").is_some_and(|(_, host)| !host.is_empty()) {
            found.push(at..at + link.len());
        }
        from = at + link.len().max(4);
    }
    found
}

/// A link as a browser opens it: one written with no scheme is the web's.
/// Another scheme (`tel:`, `zoommtg:`) is left as it is.
pub fn web_link(url: &str) -> String {
    let url = url.trim();
    let scheme = url.split_once(':').is_some_and(|(s, rest)| !s.is_empty() && !s.contains(['.', '/']) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-')) && !rest.is_empty());
    if scheme { url.to_string() } else { format!("https://{}", url.trim_start_matches('/')) }
}

/// Whether the system lets the app read a kind of thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// The person has not been asked.
    Unasked,
    /// Refused, kept from the person by a profile, or given for writing alone.
    Refused,
    Given,
}
