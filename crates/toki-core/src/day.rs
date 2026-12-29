//! A day, with no clock and no time zone, and the month as it is drawn.

/// A day of the calendar the world shares.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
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

impl Day {
    /// The number of the week it is in, where a week begins on `start` (0 for
    /// Sunday) and a year's first week is the first with `least` of its days
    /// in the year: 4 and Monday are the world's standard, 1 and Sunday the
    /// United States'.
    pub fn week(self, start: u8, least: u8) -> u8 {
        let begins = |d: Day| d.plus(-i32::from((d.weekday() + 7 - start % 7) % 7));
        let first_of = |year: i32| {
            let monday = begins(Day::new(year, 1, 1));
            // How many days of the year are in the week of its first.
            if monday.plus(7).number() - Day::new(year, 1, 1).number() >= i32::from(least) { monday } else { monday.plus(7) }
        };
        let of = begins(self);
        let first = [self.year + 1, self.year, self.year - 1].into_iter().map(first_of).find(|f| *f <= of).unwrap_or(of);
        ((of.number() - first.number()) / 7 + 1) as u8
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

/// A day as a person types one: `14`, `3/14`, `14.3.2027`, `2027-03-14`,
/// `20270314`, `March 14`, `14 mars 2027`, `3月14日`, `2027`. A month not said is
/// `near`'s, the page's, and a day or a month with no year is the one nearest
/// it: 5 January, typed on December 29, is a week on. `day_first` says which of
/// two numbers is the day; `months` are their names, in any language, January
/// first.
pub fn parse_day(text: &str, near: Day, day_first: bool, months: &[Vec<String>]) -> Option<Day> {
    let text = text.trim().to_lowercase();
    let year_of = |n: u32| i32::try_from(if n < 100 { 2000 + n } else { n }).ok().filter(|y| (1901..2100).contains(y));
    let made = |y: i32, m: u32, d: u32| {
        let day = Day::new(y, u8::try_from(m).ok()?, u8::try_from(d).ok()?);
        ((1..=12).contains(&m) && d >= 1 && Day::from_number(day.number()) == day).then_some(day)
    };
    // The nearest to the page of a day in every year, the one ahead where two
    // are as far; the 29th of February is in one year of four, or of eight.
    let nearest = |m: u32, d: u32| (near.year - 8..=near.year + 8).filter_map(|y| made(y, m, d)).min_by_key(|day| ((day.number() - near.number()).abs(), std::cmp::Reverse(*day)));
    // Its numbers, each with what follows it, and its words.
    let mut numbers: Vec<(u32, String, char)> = Vec::new();
    let mut words: Vec<String> = Vec::new();
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let from = i;
        if chars[i].is_ascii_digit() {
            while i < chars.len() && chars[i].is_ascii_digit() {
                i += 1;
            }
            let digits: String = chars[from..i].iter().collect();
            numbers.push((digits.parse().ok()?, digits, chars.get(i).copied().unwrap_or(' ')));
        } else if chars[i].is_alphabetic() {
            while i < chars.len() && chars[i].is_alphabetic() {
                i += 1;
            }
            words.push(chars[from..i].iter().collect());
        } else {
            i += 1;
        }
    }
    // Written out in Chinese, Japanese and Korean: each number says what it is.
    let marked = |marks: &[char]| numbers.iter().find(|n| marks.contains(&n.2)).map(|n| n.0);
    let (y, m, d) = (marked(&['年', '년']), marked(&['月', '월']), marked(&['日', '号', '號', '일']));
    if y.is_some() || m.is_some() || d.is_some() {
        let year = match y {
            Some(y) => Some(year_of(y)?),
            None => None,
        };
        // A number last with no mark is the day: 3月14.
        let d = d.or_else(|| numbers.last().filter(|n| m.is_some() && n.2 == ' ').map(|n| n.0));
        let month = m.unwrap_or(if y.is_some() && d.is_none() { 1 } else { near.month.into() });
        let day = d.unwrap_or(1);
        return match year {
            Some(year) => made(year, month, day),
            None if m.is_some() => nearest(month, day),
            None => made(near.year, month, day),
        };
    }
    let named = words.iter().find_map(|w| months.iter().position(|names| names.iter().any(|n| { let n = n.to_lowercase(); n == *w || w.chars().count() >= 3 && n.starts_with(w.as_str()) })));
    if let Some(month) = named {
        let month = month as u32 + 1;
        return match numbers.as_slice() {
            [] => nearest(month, 1),
            [a] if a.1.len() == 4 => made(year_of(a.0)?, month, 1),
            [a] => nearest(month, a.0),
            [a, b] if a.1.len() == 4 => made(year_of(a.0)?, month, b.0),
            [a, b] => made(year_of(b.0)?, month, a.0),
            _ => None,
        };
    }
    // A word that is no month's is no date.
    if words.iter().any(|w| w.chars().count() > 2) {
        return None;
    }
    let order = |a: u32, b: u32| if day_first { (b, a) } else { (a, b) };
    match numbers.as_slice() {
        [a] if a.1.len() == 8 => made(year_of(a.0 / 10_000)?, a.0 / 100 % 100, a.0 % 100),
        [a] if a.1.len() == 4 => made(year_of(a.0)?, 1, 1),
        [a] => made(near.year, near.month.into(), a.0),
        [a, b] if a.1.len() == 4 => made(year_of(a.0)?, b.0, 1),
        [a, b] if b.1.len() == 4 => made(year_of(b.0)?, a.0, 1),
        [a, b] => {
            let (m, d) = order(a.0, b.0);
            // The only way it can be read, where the usual one is no day.
            nearest(m, d).or_else(|| nearest(d, m))
        }
        [a, b, c] if a.1.len() == 4 => made(year_of(a.0)?, b.0, c.0),
        [a, b, c] => {
            let (m, d) = order(a.0, b.0);
            let y = year_of(c.0)?;
            made(y, m, d).or_else(|| made(y, d, m))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_day, Day};

    #[test]
    fn a_day_is_read_as_people_type_it() {
        let months: Vec<Vec<String>> = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"].iter().zip(["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"]).map(|(a, b)| vec![a.to_string(), b.to_string()]).collect();
        let read = |t: &str, day_first| parse_day(t, Day::new(2026, 12, 27), day_first, &months).map(|d| (d.year, d.month, d.day));
        for (typed, is) in [("14", (2026, 12, 14)), ("2027-03-14", (2027, 3, 14)), ("2027/3/14", (2027, 3, 14)), ("20270314", (2027, 3, 14)), ("14 March", (2027, 3, 14)), ("mar 14, 2027", (2027, 3, 14)), ("14 mars 27", (2027, 3, 14)), ("décembre 2027", (2027, 12, 1)), ("Jun", (2027, 6, 1)), ("2027年3月14日", (2027, 3, 14)), ("3月14", (2027, 3, 14)), ("3月", (2027, 3, 1)), ("14日", (2026, 12, 14)), ("2027년 3월 14일", (2027, 3, 14)), ("2027", (2027, 1, 1)), ("2027-03", (2027, 3, 1)), ("3/2027", (2027, 3, 1))] {
            assert_eq!(read(typed, true), Some(is), "{typed}");
            assert_eq!(read(typed, false), Some(is), "{typed}");
        }
        assert_eq!((read("3/4/27", true), read("3/4/27", false)), (Some((2027, 4, 3)), Some((2027, 3, 4))));
        // Only one way to read it.
        assert_eq!((read("3/14", true), read("14.3.2027", false)), (Some((2027, 3, 14)), Some((2027, 3, 14))));
        for typed in ["", "31", "30 Feb", "2027-13-01", "tomato", "1/2/3/4", "3000"] {
            let is = if typed == "31" { Some((2026, 12, 31)) } else { None };
            assert_eq!(read(typed, true), is, "{typed}");
        }
    }

    #[test]
    fn a_day_with_no_year_is_the_nearest() {
        let months: Vec<Vec<String>> = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().map(|m| vec![m.to_string()]).collect();
        let read = |t: &str, near: (i32, u8, u8)| parse_day(t, Day::new(near.0, near.1, near.2), true, &months).map(|d| (d.year, d.month, d.day));
        for typed in ["5 Jan", "5/1", "1月5日", "1月5"] {
            assert_eq!(read(typed, (2026, 12, 29)), Some((2027, 1, 5)), "{typed}");
            assert_eq!(read(typed, (2026, 2, 1)), Some((2026, 1, 5)), "{typed}");
        }
        // Behind too, and a year said is that year.
        assert_eq!(read("30 Dec", (2027, 1, 3)), Some((2026, 12, 30)));
        assert_eq!(read("5 Jan 2026", (2026, 12, 29)), Some((2026, 1, 5)));
        // Only its month missing, a day is the page's month's.
        assert_eq!(read("5", (2026, 12, 29)), Some((2026, 12, 5)));
        // A leap day is in the nearest year that has one.
        assert_eq!(read("29 Feb", (2026, 12, 29)), Some((2028, 2, 29)));
        assert_eq!(read("30 Feb", (2026, 12, 29)), None);
    }

    #[test]
    fn a_week_has_the_number_its_country_gives_it() {
        let week = |y, m, d| (Day::new(y, m, d).week(1, 4), Day::new(y, m, d).week(0, 1));
        // The world's, then the United States'.
        assert_eq!(week(2026, 12, 27), (52, 1));
        assert_eq!(week(2027, 1, 1), (53, 1));
        assert_eq!(week(2027, 1, 4), (1, 2));
        assert_eq!(week(2024, 12, 30), (1, 1));
        assert_eq!(week(2021, 1, 3), (53, 2));
        assert_eq!(week(2026, 7, 1), (27, 27));
    }
}
