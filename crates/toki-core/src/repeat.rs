//! How something repeats, worked out by itself: the days a rule falls on,
//! the rule that follows an event carried to another day, and the few
//! questions the editor asks of one (`ics::Rule`). The system does all of
//! this for the events it keeps; what is here is for what the system does not
//! say (the times a repeating event was taken out of) and for made-up days,
//! which have no system.

use crate::agenda::Every;
use crate::day::{month_from, Day};
use crate::ics::{End, Rule};

/// How far a rule is followed looking for its days, in turns: a rule for the
/// thirtieth of February has none.
const TURNS: i32 = 20_000;

impl Rule {
    /// Every `n` of `every`, with no more said.
    pub fn plain(every: Every, n: u32) -> Self {
        Self { every, interval: n.max(1), days: Vec::new(), month_days: Vec::new(), months: Vec::new(), picks: Vec::new(), end: None }
    }

    /// How often, and every how many.
    pub fn often(&self) -> (Every, u32) {
        (self.every, self.interval)
    }

    /// Its weekdays where it is no more than those, each week: Sunday 0.
    pub fn weekdays(&self) -> Option<Vec<u8>> {
        (self.every == Every::Week && self.month_days.is_empty() && self.months.is_empty()).then(|| {
            let mut days: Vec<u8> = self.days.iter().map(|d| d.1).collect();
            days.sort_unstable();
            days.dedup();
            days
        })
    }

    /// The days it falls on from its first, `start`, to `to`, in order. The
    /// first is one of them whatever the rule says, as the system has it. A
    /// week begins on Monday, as it does in a file that says no other.
    pub fn days_from(&self, start: Day, to: Day) -> Vec<Day> {
        let (most, last) = match &self.end {
            Some(End::After(n)) => (*n as usize, to),
            Some(End::Until(w)) => (usize::MAX, to.min(w.at.day)),
            None => (usize::MAX, to),
        };
        let mut out = vec![start];
        for turn in 0..TURNS {
            let step = turn * self.interval.max(1) as i32;
            let (first, mut found) = self.turn(start, step);
            if first > last || out.len() >= most {
                break;
            }
            found.sort_unstable();
            found.dedup();
            if !self.picks.is_empty() {
                let n = found.len() as i32;
                found = self.picks.iter().filter_map(|p| if *p > 0 { found.get(*p as usize - 1) } else { usize::try_from(n + p).ok().and_then(|i| found.get(i)) }.copied()).collect();
                found.sort_unstable();
            }
            out.extend(found.into_iter().filter(|d| *d > start && *d <= last));
        }
        out.truncate(most.max(1));
        out.retain(|d| *d <= last || *d == start);
        out
    }

    /// The day it falls on after `start`, its first.
    pub fn next(&self, start: Day) -> Option<Day> {
        let far = start.plus_months(12 * 12 * self.interval.max(1) as i32);
        // A year at a time for what comes soon, then all the way.
        [start.plus(400.min(far.number() - start.number())), far].into_iter().find_map(|to| self.days_from(start, to).get(1).copied())
    }

    /// The first day of the turn `step` on from `start`'s (a day, a week, a
    /// month, a year), and the days of it the rule falls on.
    fn turn(&self, start: Day, step: i32) -> (Day, Vec<Day>) {
        let on = |d: Day| self.days.is_empty() || self.days.iter().any(|w| w.1 == d.weekday());
        let in_months = |d: Day| self.months.is_empty() || self.months.contains(&d.month);
        match self.every {
            Every::Day => {
                let d = start.plus(step);
                (d, if on(d) && in_months(d) { vec![d] } else { Vec::new() })
            }
            Every::Week => {
                let monday = start.plus(-i32::from((start.weekday() + 6) % 7)).plus(7 * step);
                let days = (0..7).map(|n| monday.plus(n)).filter(|d| if self.days.is_empty() { d.weekday() == start.weekday() } else { on(*d) } && in_months(*d)).collect();
                (monday, days)
            }
            Every::Month => {
                let first = month_from(start, step);
                (first, if in_months(first) { self.of_month(first, start.day) } else { Vec::new() })
            }
            Every::Year => {
                let january = Day::new(start.year + step, 1, 1);
                let months: Vec<u8> = if self.months.is_empty() { vec![start.month] } else { self.months.clone() };
                // Which Monday of the year, where no month is said with it.
                let whole = self.months.is_empty() && self.days.iter().any(|w| w.0 != 0);
                let days = if whole { self.picked(january, Day::new(january.year + 1, 1, 1)) } else { months.into_iter().flat_map(|m| self.of_month(Day::new(january.year, m, 1), start.day)).collect() };
                (january, days)
            }
        }
    }

    /// The rule's days in the month that begins on `first`: those it names,
    /// or the day of the month it began on, where the month has it.
    fn of_month(&self, first: Day, day: u8) -> Vec<Day> {
        let next = month_from(first, 1);
        let long = next.number() - first.number();
        if !self.days.is_empty() {
            let mut days = self.picked(first, next);
            if !self.month_days.is_empty() {
                days.retain(|d| self.month_days.iter().any(|m| i32::from(*m) == i32::from(d.day) || i32::from(*m) == i32::from(d.day) - long - 1));
            }
            return days;
        }
        let named: Vec<i32> = if self.month_days.is_empty() { vec![i32::from(day)] } else { self.month_days.iter().map(|m| if *m < 0 { long + 1 + i32::from(*m) } else { i32::from(*m) }).collect() };
        named.into_iter().filter(|d| (1..=long).contains(d)).map(|d| first.plus(d - 1)).collect()
    }

    /// Its weekdays from `first` to before `end`: every one, or the ones
    /// counted from either end.
    fn picked(&self, first: Day, end: Day) -> Vec<Day> {
        let all: Vec<Day> = (0..end.number() - first.number()).map(|n| first.plus(n)).collect();
        self.days
            .iter()
            .flat_map(|(nth, weekday)| {
                let of: Vec<Day> = all.iter().copied().filter(|d| d.weekday() == *weekday).collect();
                match *nth {
                    0 => of,
                    n if n > 0 => of.get(n as usize - 1).copied().into_iter().collect(),
                    n => of.len().checked_sub(n.unsigned_abs() as usize).map(|i| of[i]).into_iter().collect(),
                }
            })
            .collect()
    }

    /// The rule for what began on `from` once it is carried to `to`, it and
    /// every time after it: the weekday, the day of the month or the month it
    /// was on is the new one. What it says of other days stays.
    pub fn carried(&self, from: Day, to: Day) -> Self {
        let mut r = self.clone();
        if from == to {
            return r;
        }
        let nth = |d: Day| -> i8 { (d.day - 1) as i8 / 7 + 1 };
        let last = |d: Day| d.plus(7).month != d.month;
        for w in r.days.iter_mut().filter(|w| w.1 == from.weekday()) {
            w.1 = to.weekday();
            // The last of its month stays the last where it lands on one.
            if w.0 > 0 || w.0 == -1 && !last(to) {
                w.0 = nth(to);
            }
        }
        r.days.sort_by_key(|w| (w.0, (w.1 + 6) % 7));
        r.days.dedup();
        for m in r.month_days.iter_mut().filter(|m| **m == from.day as i8) {
            *m = to.day as i8;
        }
        for m in r.months.iter_mut().filter(|m| **m == from.month) {
            *m = to.month;
        }
        r
    }

    /// Which weekday of its month a day is, counted from the end where it is
    /// the last: what "on the last Friday" is of a date.
    pub fn place_in_month(day: Day) -> (i8, u8) {
        (if day.plus(7).month != day.month { -1 } else { (day.day - 1) as i8 / 7 + 1 }, day.weekday())
    }

    /// As a calendar file writes it.
    pub fn text(&self) -> String {
        const DAYS: [&str; 7] = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"];
        let mut out = format!("FREQ={}", match self.every {
            Every::Day => "DAILY",
            Every::Week => "WEEKLY",
            Every::Month => "MONTHLY",
            Every::Year => "YEARLY",
        });
        let mut part = |name: &str, all: Vec<String>| {
            if !all.is_empty() {
                out.push_str(&format!(";{name}={}", all.join(",")));
            }
        };
        part("INTERVAL", (self.interval > 1).then(|| self.interval.to_string()).into_iter().collect());
        part("BYMONTH", self.months.iter().map(|m| m.to_string()).collect());
        part("BYMONTHDAY", self.month_days.iter().map(|m| m.to_string()).collect());
        part("BYDAY", self.days.iter().map(|(n, d)| format!("{}{}", if *n == 0 { String::new() } else { n.to_string() }, DAYS[usize::from(d % 7)])).collect());
        part("BYSETPOS", self.picks.iter().map(|p| p.to_string()).collect());
        if let Some(End::After(n)) = &self.end {
            part("COUNT", vec![n.to_string()]);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agenda::Moment;
    use crate::ics::{Clock, When};

    fn d(y: i32, m: u8, day: u8) -> Day {
        Day::new(y, m, day)
    }

    fn days(r: &Rule, start: Day, n: usize) -> Vec<(u8, u8)> {
        r.days_from(start, start.plus(3000)).into_iter().take(n).map(|d| (d.month, d.day)).collect()
    }

    #[test]
    fn a_rule_falls_on_its_days() {
        // Every other week on Monday and Wednesday, from a Wednesday.
        let r = Rule { days: vec![(0, 1), (0, 3)], ..Rule::plain(Every::Week, 2) };
        assert_eq!(days(&r, d(2027, 1, 6), 5), [(1, 6), (1, 18), (1, 20), (2, 1), (2, 3)]);
        // The thirty-first, only in the months that have one.
        assert_eq!(days(&Rule::plain(Every::Month, 1), d(2027, 1, 31), 4), [(1, 31), (3, 31), (5, 31), (7, 31)]);
        // The last Friday, and the second Tuesday.
        assert_eq!(days(&Rule { days: vec![(-1, 5)], ..Rule::plain(Every::Month, 1) }, d(2027, 1, 29), 3), [(1, 29), (2, 26), (3, 26)]);
        assert_eq!(days(&Rule { days: vec![(2, 2)], ..Rule::plain(Every::Month, 3) }, d(2027, 1, 12), 3), [(1, 12), (4, 13), (7, 13)]);
        // The last weekday of a month, by its place among them.
        let r = Rule { days: (1..=5).map(|w| (0, w)).collect(), picks: vec![-1], ..Rule::plain(Every::Month, 1) };
        assert_eq!(days(&r, d(2027, 1, 29), 3), [(1, 29), (2, 26), (3, 31)]);
        // A leap day, every four years.
        assert_eq!(Rule::plain(Every::Year, 1).next(d(2028, 2, 29)), Some(d(2032, 2, 29)));
        // Thanksgiving.
        assert_eq!(Rule { months: vec![11], days: vec![(4, 4)], ..Rule::plain(Every::Year, 1) }.next(d(2026, 11, 26)), Some(d(2027, 11, 25)));
    }

    #[test]
    fn a_rule_ends_where_it_says() {
        let mut r = Rule { end: Some(End::After(3)), ..Rule::plain(Every::Day, 2) };
        assert_eq!(days(&r, d(2027, 1, 1), 9), [(1, 1), (1, 3), (1, 5)]);
        r.end = Some(End::Until(When { at: Moment { day: d(2027, 1, 7), minute: 0 }, clock: Clock::Floating, whole_day: true }));
        assert_eq!(days(&r, d(2027, 1, 1), 9), [(1, 1), (1, 3), (1, 5), (1, 7)]);
        assert_eq!(Rule { end: Some(End::After(1)), ..Rule::plain(Every::Day, 1) }.next(d(2027, 1, 1)), None);
    }

    #[test]
    fn a_rule_goes_along_with_what_is_carried() {
        // From Monday to Thursday, its Wednesday kept.
        let r = Rule { days: vec![(0, 1), (0, 3)], ..Rule::plain(Every::Week, 1) };
        assert_eq!(r.carried(d(2027, 1, 4), d(2027, 1, 7)).days, [(0, 3), (0, 4)]);
        // From the second Tuesday to the third Wednesday.
        let r = Rule { days: vec![(2, 2)], ..Rule::plain(Every::Month, 1) };
        assert_eq!(r.carried(d(2027, 1, 12), d(2027, 1, 20)).days, [(3, 3)]);
        let r = Rule { month_days: vec![5], ..Rule::plain(Every::Month, 1) };
        assert_eq!(r.carried(d(2027, 1, 5), d(2027, 1, 9)).month_days, [9]);
        assert_eq!(Rule::place_in_month(d(2027, 1, 29)), (-1, 5));
        assert_eq!(Rule::place_in_month(d(2027, 1, 12)), (2, 2));
    }

    #[test]
    fn a_rule_is_written_as_a_file_has_it() {
        for text in ["FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,WE", "FREQ=MONTHLY;BYDAY=-1FR;COUNT=10", "FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", "FREQ=MONTHLY;BYMONTHDAY=-1", "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "FREQ=DAILY"] {
            let read = crate::ics::read(&format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270105T100000Z\nRRULE:{text}\nEND:VEVENT\nEND:VCALENDAR"));
            assert_eq!(read[0].rule.as_ref().unwrap().text(), text);
        }
    }
}
