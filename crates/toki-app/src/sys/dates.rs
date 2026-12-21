//! Dates and times written as the system writes them in the window's
//! language: the names of the months and of the days, their order, the
//! marks between them. The language is the window's and the region the
//! system's, so English in Australia puts the day before the month. Whether
//! the clock goes to 12 or 24 is the person's setting.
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

#[derive(Default)]
struct Kept {
    locale: Option<Retained<NSLocale>>,
    formatters: HashMap<Shape, Retained<NSDateFormatter>>,
    written: HashMap<(Shape, i64), String>,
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

/// Whether the person's clock goes to 24: "j" stands for the hour as they
/// have it, and comes back with an "a" for a clock of 12. A script says
/// which (`TOKI_CLOCK=12`).
fn to_24() -> bool {
    if let Ok(clock) = std::env::var("TOKI_CLOCK") {
        return clock != "12";
    }
    NSDateFormatter::dateFormatFromTemplate_options_locale(&NSString::from_str("j"), 0, Some(&NSLocale::currentLocale())).is_some_and(|f| !f.to_string().contains('a'))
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
        Shape::Time if to_24() => "Hmm",
        Shape::Time => "hmm",
        Shape::Weekday => "EEEE",
        Shape::WeekdayShort => "EEE",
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

pub fn time(minute: u16) -> String {
    written(Shape::Time, i64::from(minute) * 60)
}

/// The letter over each column of a month, from Sunday.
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
