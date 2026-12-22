//! A day, with no clock and no time zone, and the month as it is drawn.

/// A day of the calendar the world shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day {
    pub year: i32,
    pub month: u8,
    pub day: u8,
}

impl Day {
    pub const fn new(year: i32, month: u8, day: u8) -> Self {
        Day { year, month, day }
    }

    /// Days since January 1, 1970 (Howard Hinnant's `days_from_civil`).
    pub fn number(self) -> i32 {
        let y = self.year - i32::from(self.month <= 2);
        let era = y.div_euclid(400);
        let of_era = y.rem_euclid(400);
        let month = (i32::from(self.month) + 9) % 12;
        let of_year = (153 * month + 2) / 5 + i32::from(self.day) - 1;
        era * 146097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719468
    }

    /// The day so many days from January 1, 1970.
    pub fn from_number(n: i32) -> Self {
        let z = n + 719468;
        let era = z.div_euclid(146097);
        let of_era = z.rem_euclid(146097);
        let year = (of_era - of_era / 1460 + of_era / 36524 - of_era / 146096) / 365;
        let of_year = of_era - (365 * year + year / 4 - year / 100);
        let month = (5 * of_year + 2) / 153;
        let m = (month + 2) % 12 + 1;
        Day { year: year + era * 400 + i32::from(m <= 2), month: m as u8, day: (of_year - (153 * month + 2) / 5 + 1) as u8 }
    }

    pub fn plus(self, days: i32) -> Self {
        Self::from_number(self.number() + days)
    }

    /// The same day of a month so many months on, or that month's last
    /// where it has no such day.
    pub fn plus_months(self, months: i32) -> Self {
        let first = month_from(self, months);
        let last = month_from(first, 1).plus(-1).day;
        Day { day: self.day.min(last), ..first }
    }

    /// 0 for Sunday to 6 for Saturday.
    pub fn weekday(self) -> u8 {
        (self.number() + 4).rem_euclid(7) as u8
    }
}

/// The first of the month so many months on from a day's.
pub fn month_from(day: Day, months: i32) -> Day {
    let n = day.year * 12 + i32::from(day.month) - 1 + months;
    Day::new(n.div_euclid(12), n.rem_euclid(12) as u8 + 1, 1)
}

/// The days a month is drawn with: its own weeks whole, from the first
/// day of a week (0 for Sunday), so the ends of the months beside it fill
/// the first and the last. Four weeks to six.
pub fn grid(month: Day, first: u8) -> Vec<Day> {
    let start = Day::new(month.year, month.month, 1);
    let before = i32::from((start.weekday() + 7 - first % 7) % 7);
    let days = month_from(start, 1).number() - start.number();
    let weeks = (before + days + 6) / 7;
    (0..weeks * 7).map(|i| start.plus(i - before)).collect()
}

/// The lane each span of days takes in a week, the first free from the
/// top, each `(from, to)` in the order given: two that share a day are
/// never in one lane.
pub fn lanes(spans: &[(usize, usize)]) -> Vec<usize> {
    let mut ends: Vec<usize> = Vec::new();
    spans
        .iter()
        .map(|&(from, to)| match ends.iter().position(|&end| end < from) {
            Some(l) => {
                ends[l] = to;
                l
            }
            None => {
                ends.push(to);
                ends.len() - 1
            }
        })
        .collect()
}
