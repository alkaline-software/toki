//! Dates and times written as the system writes them in the window's
//! language: the names of the months and of the days, their order, the
//! marks between them. The language is the window's and the region the
//! system's, so English in Australia puts the day before the month. The
//! clock goes to 12, whatever the system's setting.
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
        Shape::Time => "hmm",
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

pub fn time(minute: u16) -> String {
    written(Shape::Time, i64::from(minute) * 60)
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

/// An hour alone, its half of the day with it: 6 AM, 上午6时.
pub fn hour(hour: u16) -> String {
    written(Shape::Hour, i64::from(hour % 24) * 3600)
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
