//! The second calendar: a day's date in another calendar under its number,
//! in full beside it, and the year's beside the year. The Chinese calendar
//! is Toki's own (`toki_core::almanac`), with its solar terms and festivals;
//! the others are the system's, written in the window's language.
//!
//! Only calendars whose days are not the Gregorian's are offered: one that
//! counts its years alone (the Japanese eras, the Buddhist, the Republic of
//! China's) would put the same number under every day.

use toki_core::almanac::{festivals, leap_month, solar_term, year_name, Lunar};
use toki_core::day::Day;

use crate::i18n::t;
use crate::toki::almanac_text;

/// A second calendar, in the order the settings offer them: by how many
/// people keep them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Second {
    Chinese,
    Islamic,
    Persian,
    Hebrew,
    Indian,
    Ethiopian,
    Coptic,
}

impl Second {
    pub const ALL: [Second; 7] = [Second::Chinese, Second::Islamic, Second::Persian, Second::Hebrew, Second::Indian, Second::Ethiopian, Second::Coptic];

    pub fn key(self) -> &'static str {
        match self {
            Second::Chinese => "chinese",
            Second::Islamic => "islamic",
            Second::Persian => "persian",
            Second::Hebrew => "hebrew",
            Second::Indian => "indian",
            Second::Ethiopian => "ethiopian",
            Second::Coptic => "coptic",
        }
    }

    pub fn of(key: &str) -> Self {
        Second::ALL.into_iter().find(|s| s.key() == key).unwrap_or(Second::Chinese)
    }

    pub fn name(self) -> &'static str {
        match self {
            Second::Chinese => t("Chinese lunar"),
            Second::Islamic => t("Islamic (Hijri)"),
            Second::Persian => t("Persian (Solar Hijri)"),
            Second::Hebrew => t("Hebrew"),
            Second::Indian => t("Indian national"),
            Second::Ethiopian => t("Ethiopian"),
            Second::Coptic => t("Coptic"),
        }
    }

    /// The system's identifier for it; the Chinese is Toki's own.
    fn system(self) -> &'static str {
        match self {
            Second::Chinese => "chinese",
            Second::Islamic => "islamic-umalqura",
            Second::Persian => "persian",
            Second::Hebrew => "hebrew",
            Second::Indian => "indian",
            Second::Ethiopian => "ethiopic",
            Second::Coptic => "coptic",
        }
    }
}

/// A day's one word under its number: in the Chinese calendar its festival
/// or its term, marked, else its lunar day; in another, its day, or its
/// month's name on its first.
pub(crate) fn short(second: Option<Second>, day: Day) -> Option<(String, bool)> {
    match second? {
        Second::Chinese => {
            if let Some(f) = festivals(day).first() {
                return Some((almanac_text(f), true));
            }
            if let Some(s) = solar_term(day) {
                return Some((almanac_text(s), true));
            }
            Lunar::of(day).map(|l| (almanac_text(&l.short()), false))
        }
        // The number alone (the system writes 13日 in Chinese, and the
        // square says its own day already), or the month's name on its
        // first.
        s => {
            let n = crate::sys::other_day(s.system(), day)?;
            Some((if n == 1 { crate::sys::other_date(s.system(), "MMM", day) } else { n.to_string() }, false))
        }
    }
}

/// A day's date whole: the lunar date with every festival and term on it,
/// or the date in the other calendar with its year.
pub(crate) fn full(second: Option<Second>, day: Day) -> Option<String> {
    match second? {
        Second::Chinese => {
            let mut all: Vec<String> = Lunar::of(day).map(|l| l.full()).into_iter().collect();
            all.extend(festivals(day).into_iter().map(String::from));
            all.extend(solar_term(day).map(String::from));
            (!all.is_empty()).then(|| almanac_text(&all.join(" · ")))
        }
        s => Some(crate::sys::other_date(s.system(), "GyMMMMd", day)),
    }
}

/// A year's name in the second calendar: the lunar year with its animal
/// and its leap month, or the other calendar's years it runs across.
pub(crate) fn year(second: Option<Second>, year: i32) -> Option<String> {
    match second? {
        Second::Chinese => {
            let mut almanac = vec![year_name(year)];
            almanac.extend(leap_month(year));
            Some(almanac_text(&almanac.join(" · ")))
        }
        s => {
            let (from, to) = (crate::sys::other_date(s.system(), "Gy", Day::new(year, 1, 1)), crate::sys::other_date(s.system(), "Gy", Day::new(year, 12, 31)));
            Some(if from == to { from } else { format!("{from} – {to}") })
        }
    }
}
