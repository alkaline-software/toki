//! Dates and times written as the system writes them in the window's
//! language: the names of the months and of the days, their order, the
//! marks between them. The language is the window's and the region the
//! system's, so English in Australia puts the day before the month. A time is
//! on a clock of 12 or of 24 as the caller says (`sys::on_24`), written as the
//! language and the region write that one: 3:05 PM, 下午3:05, 15:05.
//!
//! The days handed here have no time zone, and neither do the formatters:
//! each is at UTC, where a day begins at its number times 86400.
//!
//! What was written is kept, since a list draws the same dates at every
//! frame, and let go when the language or the system's settings may have
//! changed (`forget`).

use std::cell::RefCell;
use std::collections::HashMap;

use objc2::rc::Retained;
use objc2_foundation::{NSCalendar, NSCalendarIdentifierGregorian, NSDate, NSDateComponentsFormatter, NSDateComponentsFormatterUnitsStyle, NSDateFormatter, NSLocale, NSLocaleCountryCode, NSString, NSTimeZone};
use toki_core::day::Day;

use super::Shape;

/// A time's templates, on each clock.
const ON_12: &str = "hmm";
const ON_24: &str = "Hmm";

#[derive(Default)]
struct Kept {
    locale: Option<Retained<NSLocale>>,
    formatters: HashMap<Shape, Retained<NSDateFormatter>>,
    written: HashMap<(Shape, i64), String>,
    /// Formatters of another calendar, by its identifier and the template.
    others: HashMap<(&'static str, &'static str), Retained<NSDateFormatter>>,
}

thread_local! {
    static KEPT: RefCell<Kept> = RefCell::default();
}

pub fn forget() {
    KEPT.take();
}

fn locale() -> Retained<NSLocale> {
    KEPT.with_borrow_mut(|k| {
        k.locale
            .get_or_insert_with(|| {
                let region = NSLocale::currentLocale().objectForKey(unsafe { NSLocaleCountryCode }).and_then(|c| c.downcast::<NSString>().ok());
                let lang = crate::i18n::lang();
                NSLocale::localeWithLocaleIdentifier(&NSString::from_str(&region.map_or(lang.to_string(), |r| format!("{lang}_{r}"))))
            })
            .clone()
    })
}

fn formatter(shape: Shape) -> Retained<NSDateFormatter> {
    if let Some(f) = KEPT.with_borrow(|k| k.formatters.get(&shape).cloned()) {
        return f;
    }
    let f = NSDateFormatter::new();
    f.setLocale(Some(&locale()));
    f.setCalendar(NSCalendar::calendarWithIdentifier(unsafe { NSCalendarIdentifierGregorian }).as_deref());
    f.setTimeZone(Some(&NSTimeZone::timeZoneForSecondsFromGMT(0)));
    f.setLocalizedDateFormatFromTemplate(&NSString::from_str(match shape {
        Shape::Month => "yMMMM",
        Shape::Long => "yMMMMEEEEd",
        Shape::Medium => "yMMMEd",
        Shape::Short => "MMMd",
        Shape::ShortYear => "yyMMMd",
        Shape::Time => ON_12,
        Shape::Time24 => ON_24,
        Shape::Hour => "h",
        Shape::Weekday => "EEEE",
        Shape::WeekdayShort => "EEE",
        Shape::Year => "y",
        Shape::MonthName => "MMMM",
    }));
    KEPT.with_borrow_mut(|k| k.formatters.insert(shape, f.clone()));
    f
}

fn written(shape: Shape, seconds: i64) -> String {
    if let Some(s) = KEPT.with_borrow(|k| k.written.get(&(shape, seconds)).cloned()) {
        return s;
    }
    let s = formatter(shape).stringFromDate(&NSDate::dateWithTimeIntervalSince1970(seconds as f64)).to_string();
    KEPT.with_borrow_mut(|k| k.written.insert((shape, seconds), s.clone()));
    s
}

pub fn day(shape: Shape, day: Day) -> String {
    written(shape, i64::from(day.number()) * 86400)
}

pub fn time(minute: u16, on_24: bool) -> String {
    written(if on_24 { Shape::Time24 } else { Shape::Time }, i64::from(minute) * 60)
}

/// The way a locale writes what a template asks for, without the words it puts
/// between the parts (HH 'Uhr').
fn pattern(template: &str, locale: &NSLocale) -> String {
    let whole = NSDateFormatter::dateFormatFromTemplate_options_locale(&NSString::from_str(template), 0, Some(locale)).map(|f| f.to_string()).unwrap_or_default();
    whole.split('\'').step_by(2).collect()
}

/// Whether a locale's hours go to 24: the person's own (`currentLocale`)
/// answers with System Settings' 24-hour time where it is set, else as the
/// region has it.
fn goes_to_24(locale: &NSLocale) -> bool {
    pattern("j", locale).contains(['H', 'k'])
}

pub fn system_on_24() -> bool {
    goes_to_24(&NSLocale::currentLocale())
}

/// Whether an hour of one digit is written with a zero before it on a clock of
/// 24: 09:30, and in Japanese or Spanish 9:30.
pub fn hour_padded() -> bool {
    pattern(ON_24, &locale()).contains("HH")
}

/// The system's calendar of an identifier, at UTC, where every day here is.
fn calendar_of(id: &'static str) -> Option<Retained<NSCalendar>> {
    let c = NSCalendar::calendarWithIdentifier(&NSString::from_str(id))?;
    c.setTimeZone(&NSTimeZone::timeZoneForSecondsFromGMT(0));
    Some(c)
}

/// A day in another calendar (`islamic-umalqura`, `persian`), as the system
/// writes it in the window's language from a template (`d`, `MMM`,
/// `GyMMMMd`).
pub fn other(id: &'static str, template: &'static str, day: Day) -> String {
    let f = KEPT.with_borrow(|k| k.others.get(&(id, template)).cloned()).or_else(|| {
        let f = NSDateFormatter::new();
        f.setLocale(Some(&locale()));
        let cal = calendar_of(id)?;
        f.setCalendar(Some(&cal));
        f.setTimeZone(Some(&NSTimeZone::timeZoneForSecondsFromGMT(0)));
        f.setLocalizedDateFormatFromTemplate(&NSString::from_str(template));
        KEPT.with_borrow_mut(|k| k.others.insert((id, template), f.clone()));
        Some(f)
    });
    f.map_or_else(String::new, |f| f.stringFromDate(&NSDate::dateWithTimeIntervalSince1970(f64::from(day.number()) * 86400.)).to_string())
}

/// A day's number in its month in another calendar.
pub fn other_day(id: &'static str, day: Day) -> Option<i64> {
    use objc2_foundation::NSCalendarUnit;
    Some(calendar_of(id)?.component_fromDate(NSCalendarUnit::Day, &NSDate::dateWithTimeIntervalSince1970(f64::from(day.number()) * 86400.)) as i64)
}

/// An hour alone, its half of the day with it: 6 AM, 上午6时. On a clock of 24
/// it has its minutes, 06:00: a 06 by itself does not say it is a time.
pub fn hour(hour: u16, on_24: bool) -> String {
    if on_24 { time(hour % 24 * 60, true) } else { written(Shape::Hour, i64::from(hour % 24) * 3600) }
}

/// The words for the two halves of the day: AM and PM, 上午 and 下午.
pub fn halves() -> (String, String) {
    let f = formatter(Shape::Time);
    (f.AMSymbol().to_string(), f.PMSymbol().to_string())
}

/// The letter over each column of a month, from Sunday.
/// Whether the day comes before the month in a date of numbers, by the
/// region the system is set to and never the window's language: that is how
/// the person's hand writes one.
pub fn day_first() -> bool {
    let order = NSDateFormatter::dateFormatFromTemplate_options_locale(&NSString::from_str("dM"), 0, Some(&NSLocale::currentLocale())).map(|f| f.to_string()).unwrap_or_default();
    order.find('d') < order.find(['M', 'L'])
}

pub fn weekday_letters() -> Vec<String> {
    formatter(Shape::Month).veryShortStandaloneWeekdaySymbols().iter().map(|s| s.to_string()).collect()
}

/// How long something lasts: "1h 30m".
pub fn lasting(seconds: f64) -> Option<String> {
    let f = NSDateComponentsFormatter::new();
    let calendar = NSCalendar::calendarWithIdentifier(unsafe { NSCalendarIdentifierGregorian })?;
    calendar.setLocale(Some(&locale()));
    f.setCalendar(Some(&calendar));
    f.setUnitsStyle(NSDateComponentsFormatterUnitsStyle::Abbreviated);
    f.stringFromTimeInterval(seconds).map(|s| s.to_string())
}

/// The day a week starts on as the system has it, 0 for Sunday.
pub fn first_weekday() -> u8 {
    (NSCalendar::currentCalendar().firstWeekday().saturating_sub(1) % 7) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(id: &str) -> Retained<NSLocale> {
        NSLocale::localeWithLocaleIdentifier(&NSString::from_str(id))
    }

    /// Five past six and three in the afternoon, as a locale writes them. The
    /// thin space ICU puts before AM is a space here.
    fn both(id: &str, on_24: bool) -> [String; 2] {
        KEPT.with_borrow_mut(|k| *k = Kept { locale: Some(of(id)), ..Kept::default() });
        [6 * 60 + 5, 15 * 60].map(|m| time(m, on_24).replace(['\u{202f}', '\u{a0}'], " "))
    }

    #[test]
    fn a_time_is_written_as_its_place_writes_it_on_either_clock() {
        for (id, twelve, twenty_four) in [
            ("en_US", ["6:05 AM", "3:00 PM"], ["06:05", "15:00"]),
            ("en_AU", ["6:05 am", "3:00 pm"], ["06:05", "15:00"]),
            ("de_DE", ["6:05 AM", "3:00 PM"], ["06:05", "15:00"]),
            ("fr_FR", ["6:05 AM", "3:00 PM"], ["06:05", "15:00"]),
            ("es_ES", ["6:05 a. m.", "3:00 p. m."], ["6:05", "15:00"]),
            ("ja_JP", ["午前6:05", "午後3:00"], ["6:05", "15:00"]),
            ("ko_KR", ["오전 6:05", "오후 3:00"], ["06:05", "15:00"]),
        ] {
            assert_eq!(both(id, false), twelve, "{id}");
            assert_eq!(both(id, true), twenty_four, "{id}");
            assert_eq!(hour_padded(), twenty_four[0].starts_with('0'), "{id}");
            assert_eq!(hour(6, true), twenty_four[0].replace("05", "00"), "{id}");
            assert_eq!(hour(24, true).trim_start_matches('0'), ":00", "{id}");
        }
        // Chinese says which part of the day in words, and none on 24.
        for id in ["zh-Hans_CN", "zh-Hant_TW"] {
            assert!(both(id, false)[1].ends_with("3:00") && both(id, false)[1].starts_with("下午"));
            assert_eq!(both(id, true), ["06:05", "15:00"]);
        }
        forget();
    }

    #[test]
    fn the_clock_is_the_regions_unless_the_person_set_one() {
        for (id, to_24) in [("en_US", false), ("en_AU", false), ("en_GB", true), ("de_DE", true), ("fr_FR", true), ("zh-Hans_CN", true), ("ja_JP", true), ("ko_KR", false), ("de_AU", false)] {
            assert_eq!(goes_to_24(&of(id)), to_24, "{id}");
        }
        // What System Settings' switch does to the person's own locale.
        assert!(goes_to_24(&of("en_US@hours=h23")));
        assert!(!goes_to_24(&of("de_DE@hours=h12")));
    }
}
