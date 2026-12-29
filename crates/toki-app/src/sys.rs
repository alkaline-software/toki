//! What is asked of the system, one function a job with a body for each
//! system: nothing else in the app shells out to `open`, `osascript` or
//! `id`, and nothing else names a system's own API.

use toki_core::agenda::Moment;
use toki_core::day::Day;

/// Open a file or a link with the app the system gives it. A script's copy
/// says what it would open and opens nothing.
pub fn open(target: &str) {
    if std::env::var_os("TOKI_GO").is_some() {
        eprintln!("toki: opens {target}");
        return;
    }
    try_open(target.to_string());
}

static UNOPENED: std::sync::OnceLock<Box<dyn Fn(String) + Send + Sync>> = std::sync::OnceLock::new();

/// Hears of what no app took, or was not there (`try_open`).
pub fn on_unopened(tell: impl Fn(String) + Send + Sync + 'static) {
    let _ = UNOPENED.set(Box::new(tell));
}

/// Opened on a thread of its own: the system's `open` is waited for, which
/// says whether an app took it.
pub fn try_open(target: String) {
    std::thread::spawn(move || {
        if opener::open(&target).is_err() {
            if let Some(tell) = UNOPENED.get() {
                tell(target);
            }
        }
    });
}

/// A file or a folder shown in the system's file manager.
pub fn reveal(path: &std::path::Path) {
    if std::env::var_os("TOKI_GO").is_some() {
        eprintln!("toki: shows {}", path.display());
        return;
    }
    let path = path.to_path_buf();
    std::thread::spawn(move || {
        if cfg!(target_os = "macos") {
            let _ = toki_core::process::command("/usr/bin/open").arg("-R").arg(path).status();
        } else if let Some(folder) = path.parent() {
            let _ = opener::open(folder);
        }
    });
}

/// A file or a folder put in the trash.
#[cfg(target_os = "macos")]
pub fn trash(path: &std::path::Path) -> Result<(), String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&url, None).map_err(|e| e.localizedDescription().to_string())
}
#[cfg(not(target_os = "macos"))]
pub fn trash(_path: &std::path::Path) -> Result<(), String> {
    Err(crate::i18n::t("There is no trash here.").to_string())
}

/// Whether a script's copy stays out of the person's way (`TOKI_BEHIND`,
/// `docs/probing.md`): its windows past the screen's edge, no icon in the
/// Dock or the menu bar, and the keyboard left where it is (`sys/aside.rs`).
pub fn behind() -> bool {
    std::env::var_os("TOKI_BEHIND").is_some() && std::env::var_os("TOKI_GO").is_some()
}

/// Every window from here on held aside, for a copy that stays `behind`.
#[cfg(target_os = "macos")]
pub fn hold_aside() {
    if let Some(mtm) = objc2::MainThreadMarker::new() {
        aside::hold(mtm);
    }
}
#[cfg(not(target_os = "macos"))]
pub fn hold_aside() {}

/// A view that draws a frame when asked, for a window the system gives none.
#[cfg(target_os = "macos")]
pub struct Unseen(objc2::rc::Retained<objc2_app_kit::NSView>);
#[cfg(not(target_os = "macos"))]
pub struct Unseen;

/// A script's window that is covered (another product's copy on the same point,
/// an app over the whole screen), which the system asks for no frame: what it
/// is to draw them by itself with (`Unseen::frame`). None for one in sight.
#[cfg(target_os = "macos")]
pub fn unseen(window: &gpui::Window) -> Option<Unseen> {
    let view = ns_view(window)?;
    let seen = view.window()?.occlusionState().contains(objc2_app_kit::NSWindowOcclusionState::Visible);
    (!seen).then(|| Unseen(objc2::Message::retain(view)))
}
#[cfg(not(target_os = "macos"))]
pub fn unseen(_window: &gpui::Window) -> Option<Unseen> {
    None
}

impl Unseen {
    /// A frame drawn as the system would ask for one. Never inside an update,
    /// which a frame is one of its own.
    pub fn frame(&self) {
        // SAFETY: gpui's view answers its layer's delegate method, which reads
        // no argument, on the main thread.
        #[cfg(target_os = "macos")]
        unsafe {
            let none: *mut objc2::runtime::AnyObject = std::ptr::null_mut();
            let _: () = objc2::msg_send![&*self.0, displayLayer: none];
        }
    }
}

/// Where a window's top left stands on the screens; one held aside, where it
/// was asked to stand, so what opens beside it is laid out as the person sees it.
pub fn origin(window: &gpui::Window) -> gpui::Point<gpui::Pixels> {
    #[cfg(target_os = "macos")]
    if behind() {
        let asked = ns_view(window).and_then(|v| v.window()).zip(objc2::MainThreadMarker::new()).and_then(|(w, mtm)| aside::asked(&w, mtm));
        if let Some((x, y)) = asked {
            return gpui::point(gpui::px(x), gpui::px(y));
        }
    }
    window.bounds().origin
}

/// The Dock icon, for a bare binary run from `target/`. A bundle carries
/// the same picture as its `.icns` and is left to it: decoding the PNG
/// took 60 ms of every launch and held 32 MB for the app's life.
#[cfg(target_os = "macos")]
pub fn install_dock_icon() {
    use objc2::{AllocAnyThread as _, MainThreadMarker};
    use objc2_app_kit::{NSApplication, NSImage};
    use objc2_foundation::NSData;
    if objc2_foundation::NSBundle::mainBundle().bundleIdentifier().is_some() {
        return;
    }
    let Some(mtm) = MainThreadMarker::new() else { return };
    let data = NSData::with_bytes(include_bytes!("../assets/icon/icon-1024.png"));
    if let Some(image) = NSImage::initWithData(NSImage::alloc(), &data) {
        unsafe { NSApplication::sharedApplication(mtm).setApplicationIconImage(Some(&image)) };
    }
}
#[cfg(not(target_os = "macos"))]
pub fn install_dock_icon() {}

/// Whether the system has a font family of this name, asked for that
/// family alone. On the main thread. Elsewhere it is not asked so, and
/// the caller lists the families.
#[cfg(target_os = "macos")]
pub fn has_font_family(name: &str) -> Option<bool> {
    let mtm = objc2::MainThreadMarker::new()?;
    let fonts = objc2_app_kit::NSFontManager::sharedFontManager(mtm);
    Some(fonts.availableMembersOfFontFamily(&objc2_foundation::NSString::from_str(name)).is_some())
}
#[cfg(not(target_os = "macos"))]
pub fn has_font_family(_name: &str) -> Option<bool> {
    None
}

/// The native window's own ground, under everything the app draws. gpui
/// leaves it the system's, near white in the light appearance, and it
/// showed under a dark frame while the window was drawn or resized. Set
/// to the frame's color, whatever shows there is the frame.
#[cfg(target_os = "macos")]
pub fn set_window_ground(window: &gpui::Window, ground: gpui::Rgba) {
    use objc2_app_kit::{NSColor, NSView};
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    let Ok(handle) = HasWindowHandle::window_handle(window) else { return };
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return };
    let Some(view) = (unsafe { (handle.ns_view.as_ptr() as *const NSView).as_ref() }) else { return };
    if let Some(native) = view.window() {
        let color = NSColor::colorWithSRGBRed_green_blue_alpha(ground.r as f64, ground.g as f64, ground.b as f64, 1.);
        native.setBackgroundColor(Some(&color));
    }
}
#[cfg(not(target_os = "macos"))]
pub fn set_window_ground(_window: &gpui::Window, _ground: gpui::Rgba) {}

/// Every link in what a person wrote: the sites, emails and meetings the
/// core finds, and the phone numbers and street addresses the system does,
/// in the forms of every country it knows. A number is called and an
/// address is on the web's map.
pub fn links_in(text: &str) -> Vec<toki_core::agenda::Link> {
    toki_core::agenda::with_links(toki_core::agenda::links(text), phones_and_places(text))
}

#[cfg(target_os = "macos")]
fn phones_and_places(text: &str) -> Vec<toki_core::agenda::Link> {
    use objc2_foundation::{NSDataDetector, NSMatchingOptions, NSRange, NSString, NSTextCheckingType};
    use toki_core::agenda::{call_link, map_link, not_a_phone, Link};
    /// Made once: it reads its rules from the disk. It never changes after,
    /// so every thread asks the one.
    static DETECTOR: std::sync::OnceLock<Option<objc2::rc::Retained<NSDataDetector>>> = std::sync::OnceLock::new();
    if text.trim().is_empty() {
        return Vec::new();
    }
    let string = NSString::from_str(text);
    // Its places are in UTF-16.
    let mut at = Vec::with_capacity(text.len() + 1);
    for (i, c) in text.char_indices() {
        at.extend(std::iter::repeat_n(i, c.len_utf16()));
    }
    at.push(text.len());
    let detector = DETECTOR.get_or_init(|| NSDataDetector::dataDetectorWithTypes_error((NSTextCheckingType::PhoneNumber | NSTextCheckingType::Address).0).ok());
    let found = detector.as_ref().map(|d| d.matchesInString_options_range(&string, NSMatchingOptions::empty(), NSRange::new(0, string.length())));
    let mut out = Vec::new();
    for m in found.iter().flat_map(|f| f.iter()) {
        let r = m.range();
        let (Some(from), Some(to)) = (at.get(r.location), at.get(r.location + r.length)) else { continue };
        let Some(words) = text.get(*from..*to) else { continue };
        let url = match m.phoneNumber() {
            Some(_) if not_a_phone(&text[..*from]) => continue,
            Some(n) => call_link(&n.to_string()),
            None => map_link(words),
        };
        out.push(Link { at: *from..*to, url });
    }
    out
}
#[cfg(not(target_os = "macos"))]
fn phones_and_places(_text: &str) -> Vec<toki_core::agenda::Link> {
    Vec::new()
}

/// The system's calendars and reminders.
#[cfg(target_os = "macos")]
pub mod store;
#[cfg(not(target_os = "macos"))]
#[path = "sys/no_store.rs"]
pub mod store;

/// What is under a window over the desktop: the blur and the shadow.
#[cfg(target_os = "macos")]
mod backing;
#[cfg(not(target_os = "macos"))]
#[path = "sys/no_backing.rs"]
mod backing;
pub use backing::{Backing, Laid};

#[cfg(target_os = "macos")]
mod aside;
#[cfg(target_os = "macos")]
mod dates;
#[cfg(target_os = "macos")]
mod status_item;
#[cfg(target_os = "macos")]
mod paper;

// -- the clock and dates ------------------------------------------------------------

/// How a day or a time is written. The times are written by the system's
/// formatters on a Mac alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum Shape {
    /// December 2026
    Month,
    /// Sunday, December 20, 2026
    Long,
    /// Sun, Dec 20, 2026
    Medium,
    /// Dec 20
    Short,
    /// Dec 20, 26
    ShortYear,
    /// 9:00 AM
    Time,
    /// 09:00
    Time24,
    /// 9 AM
    Hour,
    /// Sunday
    Weekday,
    /// Sun
    WeekdayShort,
    /// 2026
    Year,
    /// December
    MonthName,
}

/// A day written in the window's language (`sys/dates.rs`).
#[cfg(target_os = "macos")]
pub fn day_text(shape: Shape, day: Day) -> String {
    dates::day(shape, day)
}
#[cfg(not(target_os = "macos"))]
pub fn day_text(shape: Shape, day: Day) -> String {
    match shape {
        Shape::Month => format!("{}-{:02}", day.year, day.month),
        Shape::Short => format!("{:02}-{:02}", day.month, day.day),
        _ => format!("{}-{:02}-{:02}", day.year, day.month, day.day),
    }
}

/// A day in another calendar, as the system writes it (`sys/dates.rs`).
#[cfg(target_os = "macos")]
pub fn other_date(id: &'static str, template: &'static str, day: Day) -> String {
    dates::other(id, template, day)
}
#[cfg(not(target_os = "macos"))]
pub fn other_date(_: &'static str, _: &'static str, _: Day) -> String {
    String::new()
}

/// A day's number in its month in another calendar.
#[cfg(target_os = "macos")]
pub fn other_day(id: &'static str, day: Day) -> Option<i64> {
    dates::other_day(id, day)
}
#[cfg(not(target_os = "macos"))]
pub fn other_day(_: &'static str, _: Day) -> Option<i64> {
    None
}

/// The clock the person chose for Toki (`CalendarConfig::clock`): 12 or 24, or
/// 0 for the system's.
static CLOCK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The clock every time is shown and typed on, as the settings have it.
pub fn set_clock(chosen: &str) {
    CLOCK.store(chosen.parse().unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
}

/// Whether times are on a clock of 24: as chosen, else as the Mac has it.
pub fn on_24() -> bool {
    match CLOCK.load(std::sync::atomic::Ordering::Relaxed) {
        12 => false,
        24 => true,
        _ => system_on_24(),
    }
}

/// Whether the system's own times are on a clock of 24. Asked again once the
/// system says its settings changed (`forget_dates`).
#[cfg(target_os = "macos")]
fn system_on_24() -> bool {
    kept("on 24", "", dates::system_on_24)
}
#[cfg(not(target_os = "macos"))]
fn system_on_24() -> bool {
    false
}

/// Whether nine in the morning is 09 on a clock of 24.
#[cfg(target_os = "macos")]
pub fn hour_padded() -> bool {
    kept("hour padded", "", dates::hour_padded)
}
#[cfg(not(target_os = "macos"))]
pub fn hour_padded() -> bool {
    true
}

/// A time, in minutes from the day's start, on the clock in use: 3:30 PM, or
/// 15:30.
#[cfg(target_os = "macos")]
pub fn time_text(minute: u16) -> String {
    dates::time(minute, on_24())
}
#[cfg(not(target_os = "macos"))]
pub fn time_text(minute: u16) -> String {
    let (h, m) = (minute / 60 % 24, minute % 60);
    if on_24() {
        return format!("{h:02}:{m:02}");
    }
    format!("{}:{m:02} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
}

/// Whether temperatures are in Fahrenheit: as System Settings has it
/// (Language & Region, Temperature), else by the region.
#[cfg(target_os = "macos")]
pub fn fahrenheit() -> bool {
    use objc2_foundation::{NSString, NSUserDefaults};
    kept("fahrenheit", "", || match NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("AppleTemperatureUnit")) {
        Some(unit) => unit.to_string() == "Fahrenheit",
        None => matches!(region().as_deref(), Some("US" | "LR" | "MM" | "BS" | "BZ" | "KY" | "PW")),
    })
}
#[cfg(not(target_os = "macos"))]
pub fn fahrenheit() -> bool {
    false
}

/// The Mac's region, two letters (`AU`).
#[cfg(target_os = "macos")]
pub fn region() -> Option<String> {
    use objc2_foundation::{NSLocale, NSLocaleCountryCode, NSString};
    // SAFETY: the key is the system's own constant.
    kept("region", "", || NSLocale::currentLocale().objectForKey(unsafe { NSLocaleCountryCode }).and_then(|c| c.downcast::<NSString>().ok()).map(|c| c.to_string()))
}
#[cfg(not(target_os = "macos"))]
pub fn region() -> Option<String> {
    None
}

/// An hour alone, on the clock in use: 6 AM, or 06:00.
#[cfg(target_os = "macos")]
pub fn hour_text(hour: u16) -> String {
    dates::hour(hour, on_24())
}
#[cfg(not(target_os = "macos"))]
pub fn hour_text(hour: u16) -> String {
    let h = hour % 24;
    if on_24() {
        return format!("{h:02}:00");
    }
    format!("{} {}", (h + 11) % 12 + 1, if h < 12 { "AM" } else { "PM" })
}

/// The words for the half of the day a time is in, AM or 下午; none on a clock
/// of 24, which has no halves.
pub fn half_text(minute: u16) -> Option<String> {
    if on_24() {
        return None;
    }
    let (am, pm) = day_halves();
    Some(if minute >= 720 { pm } else { am })
}

/// The words for the day's two halves: AM and PM, 上午 and 下午.
#[cfg(target_os = "macos")]
fn day_halves() -> (String, String) {
    kept("halves", "", dates::halves)
}
#[cfg(not(target_os = "macos"))]
fn day_halves() -> (String, String) {
    ("AM".into(), "PM".into())
}

/// The letter of each day of the week, from Sunday.
#[cfg(target_os = "macos")]
pub fn weekday_letters() -> Vec<String> {
    kept("weekday letters", "", dates::weekday_letters)
}
#[cfg(not(target_os = "macos"))]
pub fn weekday_letters() -> Vec<String> {
    ["S", "M", "T", "W", "T", "F", "S"].map(String::from).to_vec()
}

/// How long something lasts, in words.
#[cfg(target_os = "macos")]
pub fn lasting_text(seconds: f64) -> Option<String> {
    kept("lasting", &(seconds.round() as i64).to_string(), || dates::lasting(seconds))
}
#[cfg(not(target_os = "macos"))]
pub fn lasting_text(seconds: f64) -> Option<String> {
    Some(format!("{}:{:02}", seconds as u64 / 3600, seconds as u64 / 60 % 60))
}

/// A time in the file, in seconds since 1970.
pub fn when_seconds(w: &toki_core::ics::When) -> f64 {
    match &w.clock {
        _ if w.whole_day => begins(w.at.day),
        toki_core::ics::Clock::Utc => seconds_in(w.at, "UTC"),
        toki_core::ics::Clock::Zone(z) if zone_known(z) => seconds_in(w.at, z),
        _ => at(w.at),
    }
}

/// How many of a week's days a year's first week has at the least, as the
/// system's settings say: 1 in the United States, 4 in Europe.
#[cfg(target_os = "macos")]
pub fn least_days() -> u8 {
    kept("least days", "", || objc2_foundation::NSCalendar::currentCalendar().minimumDaysInFirstWeek().clamp(1, 7) as u8)
}
#[cfg(not(target_os = "macos"))]
pub fn least_days() -> u8 {
    4
}

/// Whether the person writes a date's day before its month.
#[cfg(target_os = "macos")]
pub fn day_first() -> bool {
    kept("day first", "", dates::day_first)
}
#[cfg(not(target_os = "macos"))]
pub fn day_first() -> bool {
    true
}

/// A zone's clocks through a year, for a file that carries them.
#[cfg(target_os = "macos")]
pub fn zone_clocks(name: &str, year: i32) -> toki_core::ics::Zone {
    use objc2_foundation::{NSDate, NSString, NSTimeZone};
    let begins = f64::from(Day::new(year, 1, 1).number()) * 86400.;
    let mut out = toki_core::ics::Zone { name: name.into(), offset: 0, turns: Vec::new() };
    let Some(zone) = NSTimeZone::timeZoneWithName(&NSString::from_str(name)) else { return out };
    let ahead = |at: f64| (zone.secondsFromGMTForDate(&NSDate::dateWithTimeIntervalSince1970(at)) / 60) as i32;
    out.offset = ahead(begins);
    let mut at = begins;
    while let Some(next) = zone.nextDaylightSavingTimeTransitionAfterDate(&NSDate::dateWithTimeIntervalSince1970(at)).map(|d| d.timeIntervalSince1970()).filter(|n| *n > at && *n < begins + 366. * 86400.) {
        let (before, after) = (ahead(next - 1.), ahead(next + 1.));
        // The hour on the clocks as they were.
        let minutes = (next / 60.).round() as i64 + i64::from(before);
        if before != after {
            out.turns.push(toki_core::ics::Turn { at: Moment { day: Day::from_number(minutes.div_euclid(1440) as i32), minute: minutes.rem_euclid(1440) as u16 }, before, after });
        }
        at = next;
    }
    out
}
#[cfg(not(target_os = "macos"))]
pub fn zone_clocks(name: &str, _: i32) -> toki_core::ics::Zone {
    toki_core::ics::Zone { name: name.into(), offset: 0, turns: Vec::new() }
}

/// The day a week starts on in the system's settings, 0 for Sunday.
#[cfg(target_os = "macos")]
pub fn first_weekday() -> u8 {
    kept("first weekday", "", dates::first_weekday)
}
#[cfg(not(target_os = "macos"))]
pub fn first_weekday() -> u8 {
    0
}

/// The dates written so far let go: the language changed, or the person
/// may have changed the system's clock or region since.
#[cfg(target_os = "macos")]
pub fn forget_dates() {
    dates::forget();
    ANSWERS.take();
}
#[cfg(not(target_os = "macos"))]
pub fn forget_dates() {
    ANSWERS.take();
}

thread_local! {
    /// What the system answered (a zone's name, its city, the languages,
    /// the first day of the week), by the question and what it was about:
    /// a frame asks the same many times over, and each answer is a call
    /// into the system. Let go with the dates (`forget_dates`), when the
    /// day, the zone, the language or the system's settings change.
    static ANSWERS: std::cell::RefCell<std::collections::HashMap<(&'static str, String), Box<dyn std::any::Any>>> = std::cell::RefCell::default();
}

/// The system's answer to `what` about `key`, asked once until forgotten.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn kept<T: Clone + 'static>(what: &'static str, key: &str, ask: impl FnOnce() -> T) -> T {
    if let Some(v) = ANSWERS.with_borrow(|a| a.get(&(what, key.to_string())).and_then(|v| v.downcast_ref::<T>()).cloned()) {
        return v;
    }
    let v = ask();
    ANSWERS.with_borrow_mut(|a| a.insert((what, key.to_string()), Box::new(v.clone())));
    v
}

/// Now, in seconds since 1970.
pub fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64())
}

/// A time of the system's on the person's clock.
#[cfg(unix)]
pub fn moment(seconds: f64) -> Moment {
    let at = seconds.floor() as libc::time_t;
    // SAFETY: `localtime_r` fills the zeroed struct it is handed.
    let t = unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        libc::localtime_r(&at, &mut t);
        t
    };
    Moment { day: Day::new(t.tm_year + 1900, t.tm_mon as u8 + 1, t.tm_mday as u8), minute: (t.tm_hour * 60 + t.tm_min) as u16 }
}
#[cfg(not(unix))]
pub fn moment(seconds: f64) -> Moment {
    let minutes = (seconds / 60.).floor() as i64;
    Moment { day: Day::from_number(minutes.div_euclid(1440) as i32), minute: minutes.rem_euclid(1440) as u16 }
}

/// When a day begins on the person's clock, in seconds since 1970.
#[cfg(unix)]
pub fn begins(day: Day) -> f64 {
    // SAFETY: `mktime` reads the struct it is handed, whose other fields
    // are zero, and works out whether summer time holds (`tm_isdst` -1).
    unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        t.tm_year = day.year - 1900;
        t.tm_mon = i32::from(day.month) - 1;
        t.tm_mday = i32::from(day.day);
        t.tm_isdst = -1;
        libc::mktime(&mut t) as f64
    }
}
#[cfg(not(unix))]
pub fn begins(day: Day) -> f64 {
    f64::from(day.number()) * 86400.
}

/// A moment on the person's clock in seconds since 1970, summer time
/// worked out for its own hour (`mktime`, `tm_isdst` -1).
#[cfg(unix)]
pub fn at(m: Moment) -> f64 {
    // SAFETY: as `begins`, with the hour and the minute set too.
    unsafe {
        let mut t: libc::tm = std::mem::zeroed();
        t.tm_year = m.day.year - 1900;
        t.tm_mon = i32::from(m.day.month) - 1;
        t.tm_mday = i32::from(m.day.day);
        t.tm_hour = i32::from(m.minute / 60);
        t.tm_min = i32::from(m.minute % 60);
        t.tm_isdst = -1;
        libc::mktime(&mut t) as f64
    }
}
#[cfg(not(unix))]
pub fn at(m: Moment) -> f64 {
    begins(m.day) + f64::from(m.minute) * 60.
}

/// The zone the calendar is shown in, by its name: the one chosen in
/// Toki, else the Mac's.
#[cfg(target_os = "macos")]
pub fn shown_zone() -> String {
    objc2_foundation::NSTimeZone::defaultTimeZone().name().to_string()
}
#[cfg(not(target_os = "macos"))]
pub fn shown_zone() -> String {
    String::new()
}

/// A time's day and hour on the clocks of a zone.
#[cfg(target_os = "macos")]
pub fn moment_in(seconds: f64, zone: &str) -> Moment {
    use objc2_foundation::{NSCalendar, NSCalendarIdentifierGregorian, NSCalendarUnit, NSDate, NSString, NSTimeZone};
    let Some(z) = NSTimeZone::timeZoneWithName(&NSString::from_str(zone)) else { return moment(seconds) };
    // SAFETY: the identifier is the system's own constant.
    let Some(cal) = NSCalendar::calendarWithIdentifier(unsafe { NSCalendarIdentifierGregorian }) else { return moment(seconds) };
    cal.setTimeZone(&z);
    let c = cal.components_fromDate(NSCalendarUnit::Year | NSCalendarUnit::Month | NSCalendarUnit::Day | NSCalendarUnit::Hour | NSCalendarUnit::Minute, &NSDate::dateWithTimeIntervalSince1970(seconds));
    Moment { day: Day::new(c.year() as i32, c.month() as u8, c.day() as u8), minute: (c.hour() * 60 + c.minute()) as u16 }
}
#[cfg(not(target_os = "macos"))]
pub fn moment_in(seconds: f64, _: &str) -> Moment {
    moment(seconds)
}

/// When a day and hour on the clocks of a zone is, in seconds since 1970.
#[cfg(target_os = "macos")]
pub fn seconds_in(m: Moment, zone: &str) -> f64 {
    use objc2_foundation::{NSCalendar, NSCalendarIdentifierGregorian, NSDateComponents, NSString, NSTimeZone};
    let Some(z) = NSTimeZone::timeZoneWithName(&NSString::from_str(zone)) else { return at(m) };
    // SAFETY: the identifier is the system's own constant.
    let Some(cal) = NSCalendar::calendarWithIdentifier(unsafe { NSCalendarIdentifierGregorian }) else { return at(m) };
    cal.setTimeZone(&z);
    let c = NSDateComponents::new();
    c.setYear(m.day.year as isize);
    c.setMonth(isize::from(m.day.month));
    c.setDay(isize::from(m.day.day));
    c.setHour((m.minute / 60) as isize);
    c.setMinute((m.minute % 60) as isize);
    cal.dateFromComponents(&c).map_or_else(|| at(m), |d| d.timeIntervalSince1970())
}
#[cfg(not(target_os = "macos"))]
pub fn seconds_in(m: Moment, _: &str) -> f64 {
    at(m)
}

/// Whether the system has a zone of that name.
#[cfg(target_os = "macos")]
pub fn zone_known(zone: &str) -> bool {
    use objc2_foundation::{NSString, NSTimeZone};
    NSTimeZone::timeZoneWithName(&NSString::from_str(zone)).is_some()
}
#[cfg(not(target_os = "macos"))]
pub fn zone_known(_: &str) -> bool {
    false
}

/// When an event's start or end, as its draft has it on the clocks of its
/// zone, is.
pub fn draft_seconds(m: Moment, zone: &toki_core::edit::EventZone) -> f64 {
    match zone {
        toki_core::edit::EventZone::In(z) => seconds_in(m, z),
        _ => at(m),
    }
}

/// An event's draft, its hours on the clocks of its own zone.
pub fn event_draft(e: &toki_core::agenda::Event) -> toki_core::edit::EventDraft {
    let mut d = toki_core::edit::EventDraft::of(e);
    if let (toki_core::edit::EventZone::In(z), false) = (&d.zone, e.all_day) {
        if *z != shown_zone() {
            d.from = moment_in(e.start, z);
            d.to = moment_in(e.end, z);
        }
    }
    d
}

/// The time zones offered beside the Mac's own, one for each of the
/// world's main hours, west to east.
pub const ZONES: [&str; 30] = [
    "Pacific/Honolulu", "America/Anchorage", "America/Los_Angeles", "America/Denver", "America/Chicago", "America/New_York", "America/Caracas", "America/St_Johns", "America/Sao_Paulo", "Atlantic/Azores", "Europe/London", "Europe/Paris", "Africa/Cairo", "Europe/Moscow", "Asia/Tehran", "Asia/Dubai", "Asia/Kabul", "Asia/Karachi", "Asia/Kolkata", "Asia/Kathmandu", "Asia/Dhaka", "Asia/Yangon", "Asia/Bangkok", "Asia/Shanghai", "Asia/Tokyo", "Australia/Adelaide", "Australia/Brisbane", "Australia/Sydney", "Pacific/Auckland", "Pacific/Kiritimati",
];

/// The Mac's own zone, as its settings have it: the system's default zone
/// is set to the one chosen in Toki (`set_time_zone`), so it is read from
/// the link the system keeps (`/etc/localtime`, into `zoneinfo/`).
#[cfg(target_os = "macos")]
pub(crate) fn mac_zone() -> Option<String> {
    kept("mac zone", "", || {
        let to = std::fs::read_link("/etc/localtime").ok()?;
        let to = to.to_string_lossy();
        to.split_once("zoneinfo/").map(|(_, z)| z.to_string())
    })
}
#[cfg(not(target_os = "macos"))]
pub(crate) fn mac_zone() -> Option<String> {
    None
}

/// How far a zone (or the Mac's, with none) is ahead of UTC now, in
/// seconds, its summer time counted.
#[cfg(target_os = "macos")]
pub fn zone_offset(name: Option<&str>) -> i64 {
    // Kept for the hour: summer time begins with no notice.
    kept("zone offset", &format!("{name:?} {}", now() as i64 / 3600), || zone_offset_asked(name))
}
#[cfg(target_os = "macos")]
fn zone_offset_asked(name: Option<&str>) -> i64 {
    use objc2_foundation::{NSString, NSTimeZone};
    let zone = match name {
        Some(n) => NSTimeZone::timeZoneWithName(&NSString::from_str(n)),
        None => mac_zone().and_then(|n| NSTimeZone::timeZoneWithName(&NSString::from_str(&n))).or_else(|| Some(NSTimeZone::systemTimeZone())),
    };
    zone.map_or(0, |z| z.secondsFromGMT() as i64)
}
#[cfg(not(target_os = "macos"))]
pub fn zone_offset(_: Option<&str>) -> i64 {
    0
}

/// A zone's best-known city in the window's language (the zone's
/// exemplar city, as the system names it: 悉尼, Sydney).
#[cfg(target_os = "macos")]
pub fn zone_city(name: Option<&str>) -> String {
    kept("zone city", &format!("{name:?}"), || zone_city_asked(name))
}
#[cfg(target_os = "macos")]
fn zone_city_asked(name: Option<&str>) -> String {
    use objc2_foundation::{NSDate, NSDateFormatter, NSLocale, NSString, NSTimeZone};
    let zone = match name {
        Some(n) => NSTimeZone::timeZoneWithName(&NSString::from_str(n)),
        None => mac_zone().and_then(|n| NSTimeZone::timeZoneWithName(&NSString::from_str(&n))).or_else(|| Some(NSTimeZone::systemTimeZone())),
    };
    let Some(zone) = zone else { return name.unwrap_or("").to_string() };
    // A zone that is an offset alone (GMT-0800, Etc/GMT+8, as Exchange
    // writes one) has no city: the system names it Unknown Location, which
    // is not shown.
    let own = zone.name().to_string();
    if !own.contains('/') || own.starts_with("Etc/") {
        return String::new();
    }
    let f = NSDateFormatter::new();
    f.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&NSString::from_str(crate::i18n::lang()))));
    f.setTimeZone(Some(&zone));
    f.setDateFormat(Some(&NSString::from_str("VVV")));
    f.stringFromDate(&NSDate::now()).to_string()
}
/// The same in a language named, for a thread of its own: nothing is kept.
#[cfg(target_os = "macos")]
pub fn zone_city_in(zone: &str, lang: &str) -> String {
    use objc2_foundation::{NSDate, NSDateFormatter, NSLocale, NSString, NSTimeZone};
    let Some(zone) = NSTimeZone::timeZoneWithName(&NSString::from_str(zone)) else { return String::new() };
    let f = NSDateFormatter::new();
    f.setLocale(Some(&NSLocale::localeWithLocaleIdentifier(&NSString::from_str(lang))));
    f.setTimeZone(Some(&zone));
    f.setDateFormat(Some(&NSString::from_str("VVV")));
    f.stringFromDate(&NSDate::now()).to_string()
}
#[cfg(not(target_os = "macos"))]
pub fn zone_city_in(zone: &str, _lang: &str) -> String {
    zone_city(Some(zone))
}

/// A country by its two letters, in a language.
#[cfg(target_os = "macos")]
pub fn country_name(code: &str, lang: &str) -> String {
    use objc2_foundation::{NSLocale, NSString};
    NSLocale::localeWithLocaleIdentifier(&NSString::from_str(lang)).localizedStringForCountryCode(&NSString::from_str(code)).map_or(code.to_string(), |n| n.to_string())
}
#[cfg(not(target_os = "macos"))]
pub fn country_name(code: &str, _lang: &str) -> String {
    code.to_string()
}

/// Chinese in its traditional writing, or its simplified, as the system turns
/// the one into the other.
#[cfg(target_os = "macos")]
pub fn written_in(text: &str, traditional: bool) -> String {
    use objc2_foundation::NSString;
    let way = NSString::from_str(if traditional { "Hans-Hant" } else { "Hant-Hans" });
    let from = NSString::from_str(text);
    // SAFETY: NSString's own method, its answer autoreleased and kept here.
    let turned: Option<objc2::rc::Retained<NSString>> = unsafe { objc2::msg_send![&from, stringByApplyingTransform: &*way, reverse: false] };
    turned.map_or(text.to_string(), |t| t.to_string())
}
#[cfg(not(target_os = "macos"))]
pub fn written_in(text: &str, _traditional: bool) -> String {
    text.to_string()
}

#[cfg(not(target_os = "macos"))]
pub fn zone_city(name: Option<&str>) -> String {
    name.and_then(|n| n.rsplit('/').next()).unwrap_or("").replace('_', " ")
}

/// An offset from UTC as it is read: UTC+11, UTC+5:30, UTC−3, UTC+0.
pub fn offset_text(seconds: i64) -> String {
    let sign = if seconds < 0 { '−' } else { '+' };
    let minutes = seconds.abs() / 60;
    let (h, m) = (minutes / 60, minutes % 60);
    if m == 0 { format!("UTC{sign}{h}") } else { format!("UTC{sign}{h}:{m:02}") }
}

/// The calendar shown and written in the time zone named, or with none in
/// the Mac's own: the C library's clock, which every moment is read on
/// (`moment`, `begins`), and the system's default zone, which every date
/// written and every date's words are made in, both to it at once.
#[cfg(target_os = "macos")]
pub fn set_time_zone(name: Option<&str>) {
    use objc2_foundation::{NSString, NSTimeZone};
    let zone = name.and_then(|n| NSTimeZone::timeZoneWithName(&NSString::from_str(n)));
    match (&zone, name) {
        (Some(z), Some(n)) => {
            std::env::set_var("TZ", n);
            NSTimeZone::setDefaultTimeZone(z);
        }
        _ => {
            std::env::remove_var("TZ");
            NSTimeZone::resetSystemTimeZone();
            NSTimeZone::setDefaultTimeZone(&NSTimeZone::systemTimeZone());
        }
    }
    read_time_zone();
    forget_dates();
}
#[cfg(not(target_os = "macos"))]
pub fn set_time_zone(_name: Option<&str>) {}

/// A time zone's name in the window's language (`澳大利亚东部时间`), the
/// Mac's own with none.
#[cfg(target_os = "macos")]
pub fn zone_name(name: Option<&str>) -> String {
    kept("zone name", &format!("{name:?}"), || zone_name_asked(name))
}
#[cfg(target_os = "macos")]
fn zone_name_asked(name: Option<&str>) -> String {
    use objc2_foundation::{NSLocale, NSString, NSTimeZone, NSTimeZoneNameStyle};
    let zone = match name {
        Some(n) => NSTimeZone::timeZoneWithName(&NSString::from_str(n)),
        None => mac_zone().and_then(|n| NSTimeZone::timeZoneWithName(&NSString::from_str(&n))).or_else(|| Some(NSTimeZone::systemTimeZone())),
    };
    let locale = NSLocale::localeWithLocaleIdentifier(&NSString::from_str(crate::i18n::lang()));
    zone.and_then(|z| z.localizedName_locale(NSTimeZoneNameStyle::Generic, Some(&locale))).map(|s| s.to_string()).or_else(|| name.map(String::from)).unwrap_or_default()
}
#[cfg(not(target_os = "macos"))]
pub fn zone_name(name: Option<&str>) -> String {
    name.unwrap_or("").to_string()
}

/// The time zone read again: the person may have traveled since.
#[cfg(unix)]
pub fn read_time_zone() {
    extern "C" {
        fn tzset();
    }
    // SAFETY: it takes nothing and sets the C library's own zone.
    unsafe { tzset() };
}
#[cfg(not(unix))]
pub fn read_time_zone() {}

// -- the menu bar, the Dock, login ---------------------------------------------------

/// A line of the menu bar item's menu: its key, its words, its picture's
/// SVG and its shortcut as a menu takes it (the character and the modifier
/// flags), or a line between groups.
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum ItemLine {
    Item { key: String, title: String, icon: &'static [u8], keys: (String, u64) },
    Gap,
}

/// What the menu bar item sent: a click that opens or closes the calendar,
/// one that shows the menu, or an item of the menu by its key.
#[derive(Debug, Clone)]
#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
pub enum ItemPick {
    Calendar,
    Menu,
    Line(String),
    /// A press in another app while the calendar is open: on the menu bar
    /// (another app's item, a menu's title, its empty room), which takes
    /// no keyboard from it, or on another app's window.
    Away,
}

/// The item in the menu bar, and what is chosen from it. Elsewhere there
/// is none.
#[cfg(target_os = "macos")]
pub fn install_menu_bar() -> Option<futures::channel::mpsc::UnboundedReceiver<ItemPick>> {
    status_item::install()
}
#[cfg(not(target_os = "macos"))]
pub fn install_menu_bar() -> Option<futures::channel::mpsc::UnboundedReceiver<ItemPick>> {
    None
}

/// The item's picture turned inside out while the calendar is open.
#[cfg(target_os = "macos")]
pub fn set_menu_bar_open(open: bool) {
    status_item::set_open(open);
}
#[cfg(not(target_os = "macos"))]
pub fn set_menu_bar_open(_open: bool) {}

/// The menu's lines from now on, built when it is next shown.
#[cfg(target_os = "macos")]
pub fn set_menu_bar_lines(lines: Vec<ItemLine>) {
    status_item::set_lines(lines);
}
#[cfg(not(target_os = "macos"))]
pub fn set_menu_bar_lines(_lines: Vec<ItemLine>) {}

/// Where the item stands, from the top left of the first screen: x, y,
/// width, height. None while it is off every screen, or nowhere.
#[cfg(target_os = "macos")]
pub fn menu_bar_frame() -> Option<(f32, f32, f32, f32)> {
    status_item::frame()
}
#[cfg(not(target_os = "macos"))]
pub fn menu_bar_frame() -> Option<(f32, f32, f32, f32)> {
    None
}

/// The item in the menu bar, or out of it, kept.
#[cfg(target_os = "macos")]
pub fn set_menu_bar_shown(shown: bool) {
    status_item::set_shown(shown);
}
#[cfg(not(target_os = "macos"))]
pub fn set_menu_bar_shown(_shown: bool) {}

/// The item put back in sight when a menu bar manager left it off the
/// screen.
#[cfg(target_os = "macos")]
pub fn heal_menu_bar() {
    status_item::heal();
}
#[cfg(not(target_os = "macos"))]
pub fn heal_menu_bar() {}

/// For a script: the item pressed.
#[cfg(target_os = "macos")]
pub fn click_menu_bar() {
    status_item::click();
}
#[cfg(not(target_os = "macos"))]
pub fn click_menu_bar() {}

/// The calendar's window over every app's, at the floating level, and
/// borderless: gpui's panel is titled, and the system drew a titled
/// window's rim and backing round the whole of it, the arrow's strip too,
/// with a square shadow. Borderless, its shape and its shadow are its own
/// (`bubble.rs`), the shadow in room the window keeps round the card.
#[cfg(target_os = "macos")]
pub fn float_card_window(window: &gpui::Window) {
    use objc2_app_kit::NSWindowStyleMask;
    let Some(view) = ns_view(window) else { return };
    if let Some(native) = view.window() {
        // Unseen first, before the new style mask rebuilds its frame.
        native.setAlphaValue(0.);
        native.setStyleMask(NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel);
        native.setLevel(objc2_app_kit::NSFloatingWindowLevel);
        // On the desktop it was opened on, over a full screen app too: a
        // card on every desktop came along to the next one, and is put away
        // once the move is done (`Toki::desktop_moved`).
        native.setCollectionBehavior(objc2_app_kit::NSWindowCollectionBehavior::FullScreenAuxiliary);
        native.setOpaque(false);
        // Its shadow is its own (`Backing`): the system's for a window
        // with the keyboard is deep, a popover's is light.
        native.setHasShadow(false);
        // Faded in from its first frame by its owner (`set_window_alpha`);
        // the system's own motion for a window coming would run over that.
        native.setAnimationBehavior(objc2_app_kit::NSWindowAnimationBehavior::None);
        // A new style mask rebuilds the window's frame and leaves the
        // window itself answering keys: gpui's view is made the one again,
        // or no key reaches it while a click still does.
        native.makeFirstResponder(Some(view));
    }
}
#[cfg(not(target_os = "macos"))]
pub fn float_card_window(_window: &gpui::Window) {}

/// `told` each time the person has moved to another desktop, once the
/// motion is done.
#[cfg(target_os = "macos")]
pub fn on_desktop_moved(told: impl Fn() + 'static) {
    use objc2_app_kit::{NSWorkspace, NSWorkspaceActiveSpaceDidChangeNotification};
    hear(&NSWorkspace::sharedWorkspace().notificationCenter(), unsafe { NSWorkspaceActiveSpaceDidChangeNotification }, told);
}
#[cfg(not(target_os = "macos"))]
pub fn on_desktop_moved(_told: impl Fn() + 'static) {}

/// `told` each time the day changes, at midnight, or at waking when it
/// changed while the Mac slept; each time the time zone changes; and each
/// time the system's region or its formats change (Language & Region). The
/// system says so: nothing is asked of the clock meanwhile.
#[cfg(target_os = "macos")]
pub fn on_day_changed(told: impl Fn() + 'static) {
    use objc2_foundation::{NSCalendarDayChangedNotification, NSCurrentLocaleDidChangeNotification, NSNotificationCenter, NSSystemTimeZoneDidChangeNotification};
    let told = std::rc::Rc::new(told);
    let center = NSNotificationCenter::defaultCenter();
    for name in unsafe { [NSCalendarDayChangedNotification, NSSystemTimeZoneDidChangeNotification, NSCurrentLocaleDidChangeNotification] } {
        let told = told.clone();
        hear(&center, name, move || told());
    }
}
#[cfg(not(target_os = "macos"))]
pub fn on_day_changed(_told: impl Fn() + 'static) {}

/// The system's notice of a new day posted in the app, for a script.
#[cfg(target_os = "macos")]
pub fn tell_day_changed() {
    unsafe { objc2_foundation::NSNotificationCenter::defaultCenter().postNotificationName_object(objc2_foundation::NSCalendarDayChangedNotification, None) };
}
#[cfg(not(target_os = "macos"))]
pub fn tell_day_changed() {}

/// `told` at each of a center's notices named `name`, on the main thread,
/// for as long as the app runs.
#[cfg(target_os = "macos")]
fn hear(center: &objc2_foundation::NSNotificationCenter, name: &objc2_foundation::NSNotificationName, told: impl Fn() + 'static) {
    use objc2_foundation::{NSNotification, NSOperationQueue};
    let block = block2::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| told());
    let heard = unsafe { center.addObserverForName_object_queue_usingBlock(Some(name), None, Some(&NSOperationQueue::mainQueue()), &block) };
    std::mem::forget(heard);
}

/// One of Toki's windows, held to put another over it (`hold_over`).
#[cfg(target_os = "macos")]
pub struct Native(objc2::rc::Retained<objc2_app_kit::NSWindow>);
#[cfg(not(target_os = "macos"))]
pub struct Native;

#[cfg(target_os = "macos")]
pub fn native(window: &gpui::Window) -> Option<Native> {
    ns_view(window).and_then(|v| v.window()).map(Native)
}
#[cfg(not(target_os = "macos"))]
pub fn native(_window: &gpui::Window) -> Option<Native> {
    None
}

/// A window made a part of `under`: kept over it, at its level and on its
/// desktop, and behind another app's window with it. A floating card over
/// a normal window floated over every app, and on every desktop.
#[cfg(target_os = "macos")]
pub fn hold_over(window: &gpui::Window, under: &Native) {
    let Some(native) = ns_view(window).and_then(|v| v.window()) else { return };
    native.setLevel(under.0.level());
    native.setCollectionBehavior(under.0.collectionBehavior());
    unsafe { under.0.addChildWindow_ordered(&native, objc2_app_kit::NSWindowOrderingMode::Above) };
}
#[cfg(not(target_os = "macos"))]
pub fn hold_over(_window: &gpui::Window, _under: &Native) {}

/// A window's place and size, from the top left of the first screen. Said
/// once the app is done with the frame it is drawing: the system tells
/// gpui of the new size as it takes it, and gpui is busy until then.
#[cfg(target_os = "macos")]
pub fn set_window_frame(window: &gpui::Window, at: gpui::Bounds<gpui::Pixels>, cx: &mut gpui::App) {
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    let Some(native) = ns_view(window).and_then(|v| v.window()) else { return };
    cx.spawn(async move |_| {
        let Some(mtm) = objc2::MainThreadMarker::new() else { return };
        let Some(first) = objc2_app_kit::NSScreen::screens(mtm).firstObject() else { return };
        let (w, h) = (f64::from(at.size.width), f64::from(at.size.height));
        let foot = first.frame().size.height - f64::from(at.origin.y) - h;
        native.setFrame_display(NSRect::new(NSPoint::new(f64::from(at.origin.x), foot), NSSize::new(w, h)), true);
    })
    .detach();
}
#[cfg(not(target_os = "macos"))]
pub fn set_window_frame(window: &gpui::Window, at: gpui::Bounds<gpui::Pixels>, cx: &mut gpui::App) {
    let handle = window.window_handle();
    cx.defer(move |cx| {
        let _ = handle.update(cx, |_, window, _| window.resize(at.size));
    });
}

/// How much of a window shows, 0 to 1, as the system composes it: the
/// whole window, its shadow with it, with nothing drawn again.
#[cfg(target_os = "macos")]
pub fn set_window_alpha(window: &gpui::Window, alpha: f32) {
    if let Some(native) = ns_view(window).and_then(|v| v.window()) {
        native.setAlphaValue(alpha.clamp(0., 1.) as f64);
    }
}
#[cfg(not(target_os = "macos"))]
pub fn set_window_alpha(_window: &gpui::Window, _alpha: f32) {}

/// Where gpui puts the traffic lights' row on the main window: the close
/// button's top left, from the window's top left (`main.rs`).
pub const LIGHTS_ROW: (f32, f32) = (17., 20.);

/// The main window's traffic lights between gpui's row (`k` 1) and a
/// column at the rail's head about `mid` (`k` 0), as the sidebar folds
/// (`Shell::render_rail`). gpui puts them back in its row at a resize,
/// a change of key window or of appearance and more, so each button and
/// their container are watched, and moved again whenever anything moves
/// them.
#[cfg(target_os = "macos")]
pub fn fold_lights(window: &gpui::Window, k: f32, mid: f32) {
    let Some(native) = ns_view(window).and_then(|v| v.window()) else { return };
    lights::FOLD.set((k, mid));
    lights::watch(&native);
    lights::place(&native);
}
#[cfg(not(target_os = "macos"))]
pub fn fold_lights(_: &gpui::Window, _: f32, _: f32) {}

#[cfg(target_os = "macos")]
mod lights {
    use std::cell::{Cell, RefCell};
    use std::ptr::NonNull;

    use objc2::rc::{Retained, Weak};
    use objc2::runtime::ProtocolObject;
    use objc2::Message as _;
    use objc2_app_kit::{NSButton, NSView, NSViewFrameDidChangeNotification, NSWindow, NSWindowButton, NSWindowStyleMask};
    use objc2_foundation::{NSNotification, NSNotificationCenter, NSObjectProtocol, NSPoint, NSRect, NSSize};

    thread_local! {
        pub(super) static FOLD: Cell<(f32, f32)> = const { Cell::new((1., 0.)) };
        /// The distance from one button to the next in the system's row,
        /// read while they stand in it.
        static PITCH: Cell<Option<f64>> = const { Cell::new(None) };
        /// Set while the lights are being moved here, so the moves they
        /// post are not answered.
        static MOVING: Cell<bool> = const { Cell::new(false) };
        static WATCHING: RefCell<(usize, Vec<Retained<ProtocolObject<dyn NSObjectProtocol>>>)> = const { RefCell::new((0, Vec::new())) };
    }

    fn buttons(native: &NSWindow) -> Option<[Retained<NSButton>; 3]> {
        Some([
            native.standardWindowButton(NSWindowButton::CloseButton)?,
            native.standardWindowButton(NSWindowButton::MiniaturizeButton)?,
            native.standardWindowButton(NSWindowButton::ZoomButton)?,
        ])
    }

    /// The view the buttons stand in, and the title bar's container
    /// around it, which gpui sizes to the row.
    fn holders(close: &NSButton) -> (Option<Retained<NSView>>, Option<Retained<NSView>>) {
        // SAFETY: the button is the window's own, from
        // `standardWindowButton`, and each view is returned retained.
        let view = unsafe { close.superview() };
        let container = view.as_ref().and_then(|v| unsafe { v.superview() });
        (view, container)
    }

    /// Each button and their container post their moves to `place`.
    /// AppKit can make the buttons anew, and new ones are watched then.
    pub(super) fn watch(native: &NSWindow) {
        let Some(b) = buttons(native) else { return };
        let key = Retained::as_ptr(&b[0]) as usize;
        if WATCHING.with_borrow(|w| w.0 == key) {
            return;
        }
        let center = NSNotificationCenter::defaultCenter();
        WATCHING.with_borrow_mut(|w| {
            for old in w.1.drain(..) {
                unsafe { center.removeObserver(AsRef::<objc2::runtime::AnyObject>::as_ref(&*old)) };
            }
        });
        let weak = Weak::from_retained(&native.retain());
        let block = block2::RcBlock::new(move |_: NonNull<NSNotification>| {
            if let Some(native) = weak.load() {
                place(&native);
            }
        });
        let container = holders(&b[0]).1;
        let views: Vec<Retained<NSView>> = b.iter().map(|b| Retained::into_super(Retained::into_super(b.clone()))).chain(container).collect();
        let tokens = views
            .iter()
            .map(|v| {
                v.setPostsFrameChangedNotifications(true);
                unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSViewFrameDidChangeNotification), Some(v), None, &block) }
            })
            .collect();
        WATCHING.set((key, tokens));
    }

    /// The buttons where the fold puts them. In full screen they are the
    /// system's, as gpui leaves them.
    pub(super) fn place(native: &NSWindow) {
        if MOVING.get() || native.styleMask().contains(NSWindowStyleMask::FullScreen) {
            return;
        }
        let Some(b) = buttons(native) else { return };
        let (Some(view), Some(container)) = holders(&b[0]) else { return };
        let (close, mini) = (b[0].frame(), b[1].frame());
        if (close.origin.y - mini.origin.y).abs() < 0.01 && mini.origin.x > close.origin.x {
            PITCH.set(Some(mini.origin.x - close.origin.x));
        }
        let Some(pitch) = PITCH.get() else { return };
        let (k, mid) = FOLD.get();
        let (k, mid) = (k as f64, mid as f64);
        let (row_x, row_y) = (super::LIGHTS_ROW.0 as f64, super::LIGHTS_ROW.1 as f64);
        let (w, h) = (close.size.width, close.size.height);
        let col_x = mid - w / 2.;
        // Each button's left and its top under the window's top.
        let at = |i: f64| (col_x + (row_x + pitch * i - col_x) * k, row_y + pitch * i * (1. - k));
        // The container holds the buttons, which take a click only
        // inside it: as tall as the column. It stays the window's width,
        // as gpui leaves it: on some systems it draws the window's rim
        // and corner at its own edge, which narrower stood as a notch
        // and a line on the rail. A click on the card under it passes
        // through to the window, as it does under gpui's own row.
        let window = native.frame().size;
        let height = at(2.).1 + h + row_y;
        MOVING.set(true);
        let mut moved = false;
        let mut frame: NSRect = container.frame();
        if (frame.size.height - height).abs() > 0.01 || (frame.origin.y - (window.height - height)).abs() > 0.01 || (frame.size.width - window.width).abs() > 0.01 || frame.origin.x.abs() > 0.01 {
            frame.size = NSSize::new(window.width, height);
            frame.origin.x = 0.;
            frame.origin.y = window.height - height;
            container.setFrame(frame);
            moved = true;
        }
        let (flipped, inside) = (view.isFlipped(), view.bounds().size.height);
        for (i, button) in b.iter().enumerate() {
            let (x, y) = at(i as f64);
            let origin = NSPoint::new(x, if flipped { y } else { inside - y - h });
            let now = button.frame().origin;
            if (now.x - origin.x).abs() > 0.01 || (now.y - origin.y).abs() > 0.01 {
                button.setFrameOrigin(origin);
                button.updateTrackingAreas();
                moved = true;
            }
        }
        if moved {
            container.updateTrackingAreas();
        }
        MOVING.set(false);
    }
}

/// Whether the system opened Toki at login: its launch event says so
/// while it is still the current one. Such a launch starts in the menu
/// bar, with no window (as Onyx's does).
#[cfg(target_os = "macos")]
pub fn launched_at_login() -> bool {
    use objc2::runtime::AnyObject;
    use objc2::{class, msg_send};
    const fn four(code: &[u8; 4]) -> u32 {
        u32::from_be_bytes(*code)
    }
    unsafe {
        let manager: *mut AnyObject = msg_send![class!(NSAppleEventManager), sharedAppleEventManager];
        if manager.is_null() {
            return false;
        }
        let event: *mut AnyObject = msg_send![manager, currentAppleEvent];
        if event.is_null() {
            return false;
        }
        let prop: *mut AnyObject = msg_send![event, paramDescriptorForKeyword: four(b"prdt")];
        if prop.is_null() {
            return false;
        }
        let value: u32 = msg_send![prop, enumCodeValue];
        value == four(b"lgit")
    }
}
#[cfg(not(target_os = "macos"))]
pub fn launched_at_login() -> bool {
    false
}

/// The first of the account's names, for the sidebar's foot until the
/// person gives one; the account's short name when it has no full one.
#[cfg(target_os = "macos")]
pub fn user_first_name() -> String {
    let full = objc2_foundation::NSFullUserName().to_string();
    let name = full.split_whitespace().next().map(str::to_string).filter(|s| !s.is_empty()).unwrap_or_else(|| objc2_foundation::NSUserName().to_string());
    capitalized(&name)
}
#[cfg(not(target_os = "macos"))]
pub fn user_first_name() -> String {
    capitalized(&std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_default())
}

fn capitalized(name: &str) -> String {
    let mut chars = name.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

/// Whether the app is in a bundle. A bare executable is nobody's app, and
/// the system ends one that asks for the calendar with no words for its
/// question.
#[cfg(target_os = "macos")]
pub fn bundled() -> bool {
    objc2_foundation::NSBundle::mainBundle().bundleIdentifier().is_some()
}
#[cfg(not(target_os = "macos"))]
pub fn bundled() -> bool {
    false
}

/// Whether Toki opens when the person logs in, as System Settings' Login
/// Items has it: the system keeps it, and Toki never writes it down.
/// Elsewhere no.
#[cfg(target_os = "macos")]
pub fn launches_at_login() -> bool {
    use objc2_service_management::{SMAppService, SMAppServiceStatus};
    unsafe { SMAppService::mainAppService().status() == SMAppServiceStatus::Enabled }
}
#[cfg(not(target_os = "macos"))]
pub fn launches_at_login() -> bool {
    false
}

#[cfg(target_os = "macos")]
pub fn set_launch_at_login(on: bool) -> Result<(), String> {
    use objc2_service_management::SMAppService;
    let service = unsafe { SMAppService::mainAppService() };
    let done = unsafe { if on { service.registerAndReturnError() } else { service.unregisterAndReturnError() } };
    done.map_err(|e| e.localizedDescription().to_string())
}
#[cfg(not(target_os = "macos"))]
pub fn set_launch_at_login(_on: bool) -> Result<(), String> {
    Err("not on this system".into())
}

#[cfg(target_os = "macos")]
mod languages {
    use objc2::runtime::AnyObject;
    use objc2_foundation::{NSArray, NSBundle, NSString, NSUserDefaults};

    const KEY: &str = "AppleLanguages";

    /// `AppleLanguages` as one domain of the defaults has it, alone: not
    /// the search list's, which falls back from the app's to the system's.
    fn list(domain: &str) -> Vec<String> {
        let defaults = NSUserDefaults::standardUserDefaults();
        let Some(dict) = defaults.persistentDomainForName(&NSString::from_str(domain)) else { return Vec::new() };
        let Some(value) = dict.objectForKey(&NSString::from_str(KEY)) else { return Vec::new() };
        let Ok(all) = value.downcast::<NSArray>() else { return Vec::new() };
        all.iter().filter_map(|o| o.downcast::<NSString>().ok().map(|s| s.to_string())).collect()
    }

    pub fn system() -> Vec<String> {
        list("NSGlobalDomain")
    }

    /// A bare executable has no bundle and so no domain of its own: it
    /// follows the system's.
    pub fn own() -> Option<String> {
        let id = NSBundle::mainBundle().bundleIdentifier()?;
        list(&id.to_string()).into_iter().next()
    }

    pub fn set_own(code: Option<&str>) {
        if NSBundle::mainBundle().bundleIdentifier().is_none() {
            return;
        }
        let defaults = NSUserDefaults::standardUserDefaults();
        let key = NSString::from_str(KEY);
        match code {
            Some(code) => {
                let one = NSArray::from_retained_slice(&[NSString::from_str(code)]);
                let one: &AnyObject = &one;
                unsafe { defaults.setObject_forKey(Some(one), &key) };
            }
            None => defaults.removeObjectForKey(&key),
        }
    }
}

/// The system's preferred languages, in its order, apart from any the app
/// was given of its own.
#[cfg(target_os = "macos")]
pub fn system_languages() -> Vec<String> {
    kept("system languages", "", || {
        let all = languages::system();
        if all.is_empty() { sys_locale::get_locales().collect() } else { all }
    })
}
#[cfg(not(target_os = "macos"))]
pub fn system_languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}

/// The window hears of the pointer only where the window is what the
/// pointer is over. AppKit sends every move to the active window, wherever
/// the pointer is, and what opens from another app's menu bar icon (a
/// calendar, a list) does not take that from it: with the pointer on such
/// a panel, what lay under it in the window lit up and showed its label.
/// The window server is asked which window is in front at that point, of
/// any app. When it is not this one the window is told once that the
/// pointer is far outside it, and nothing more until it is back. A move
/// with a button down is another event, and a drag goes on.
#[cfg(target_os = "macos")]
pub fn hover_only_in_sight() {
    use objc2::rc::Retained;
    use objc2_app_kit::{NSEvent, NSEventMask, NSEventType, NSWindow};
    use objc2_foundation::NSPoint;
    use std::ptr::NonNull;
    thread_local! {
        /// The window last told so, by its number.
        static TOLD: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
    }
    let seen = block2::RcBlock::new(|event: NonNull<NSEvent>| -> *mut NSEvent {
        let as_it_is = event.as_ptr();
        let Some(mtm) = objc2::MainThreadMarker::new() else { return as_it_is };
        let event = unsafe { event.as_ref() };
        let Some(window) = event.window(mtm) else { return as_it_is };
        let (ours, at) = (window.windowNumber(), window.convertPointToScreen(event.locationInWindow()));
        if NSWindow::windowNumberAtPoint_belowWindowWithWindowNumber(at, 0, mtm) == ours {
            TOLD.set(0);
            return as_it_is;
        }
        if TOLD.replace(ours) == ours {
            return std::ptr::null_mut();
        }
        let out = NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
            NSEventType::MouseMoved,
            NSPoint::new(-10000., -10000.),
            event.modifierFlags(),
            event.timestamp(),
            ours,
            None,
            0,
            0,
            0.,
        );
        out.map_or(as_it_is, Retained::autorelease_return)
    });
    // Kept for as long as the app runs.
    std::mem::forget(unsafe { NSEvent::addLocalMonitorForEventsMatchingMask_handler(NSEventMask::MouseMoved, &seen) });
}
#[cfg(not(target_os = "macos"))]
pub fn hover_only_in_sight() {}

/// The language the app was given of its own, if any: by its setting or
/// by System Settings, Language & Region, Applications, which write the
/// same key. Elsewhere the settings file keeps it.
#[cfg(target_os = "macos")]
pub fn own_language() -> Option<String> {
    languages::own()
}
#[cfg(not(target_os = "macos"))]
pub fn own_language() -> Option<String> {
    None
}

/// Give the app a language of its own (a bundle's code, `zh-Hans`), or
/// none, to follow the system's.
#[cfg(target_os = "macos")]
pub fn set_own_language(code: Option<&str>) {
    languages::set_own(code);
}
#[cfg(not(target_os = "macos"))]
pub fn set_own_language(_code: Option<&str>) {}

#[cfg(target_os = "macos")]
fn ns_view(window: &gpui::Window) -> Option<&objc2_app_kit::NSView> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return None };
    unsafe { (handle.ns_view.as_ptr() as *const objc2_app_kit::NSView).as_ref() }
}

/// A picture of the app's own window, written to `path` as a PNG, for
/// looking at a state from a script (`TOKI_SHOT`). A process may capture
/// its own windows without Screen Recording access, which the terminal
/// that runs a probe usually lacks. `CGWindowListCreateImage` is looked
/// up by name: newer SDKs mark it unavailable in favor of
/// ScreenCaptureKit, which wants that access, while the function itself
/// is still there and still captures a window of the caller's own.
#[cfg(target_os = "macos")]
pub fn shoot_window(window: &gpui::Window, path: &std::path::Path) -> Result<(), String> {
    use std::ffi::{c_char, c_void, CString};
    use std::os::unix::ffi::OsStrExt;

    use objc2_app_kit::NSView;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};

    #[repr(C)]
    struct Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
    }
    type Capture = unsafe extern "C" fn(Rect, u32, u32, u32) -> *mut c_void;
    #[link(name = "ImageIO", kind = "framework")]
    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn dlsym(handle: *mut c_void, symbol: *const c_char) -> *mut c_void;
        fn CFURLCreateFromFileSystemRepresentation(alloc: *const c_void, path: *const u8, len: isize, is_dir: u8) -> *mut c_void;
        fn CFStringCreateWithCString(alloc: *const c_void, text: *const c_char, encoding: u32) -> *mut c_void;
        fn CGImageDestinationCreateWithURL(url: *mut c_void, kind: *mut c_void, count: usize, options: *const c_void) -> *mut c_void;
        fn CGImageDestinationAddImage(dest: *mut c_void, image: *mut c_void, properties: *const c_void);
        fn CGImageDestinationFinalize(dest: *mut c_void) -> u8;
        fn CFRelease(obj: *mut c_void);
    }

    let handle = HasWindowHandle::window_handle(window).map_err(|e| e.to_string())?;
    let RawWindowHandle::AppKit(handle) = handle.as_raw() else { return Err("not an AppKit window".into()) };
    let view = unsafe { (handle.ns_view.as_ptr() as *const NSView).as_ref() }.ok_or("no view")?;
    let number = view.window().ok_or("the view has no window")?.windowNumber();
    let bytes = path.as_os_str().as_bytes();
    unsafe {
        // RTLD_DEFAULT, then: no rectangle (the window's own bounds),
        // only this window, without its shadow.
        let capture = dlsym(-2isize as *mut c_void, c"CGWindowListCreateImage".as_ptr());
        if capture.is_null() {
            return Err("this system has no CGWindowListCreateImage".into());
        }
        let capture: Capture = std::mem::transmute(capture);
        let null = Rect { x: f64::INFINITY, y: f64::INFINITY, w: 0.0, h: 0.0 };
        // `TOKI_SHOT_FRAME=1` keeps what the system draws around the
        // window, its shadow and its rim.
        let framing = if std::env::var_os("TOKI_SHOT_FRAME").is_some() { 0 } else { 1 };
        let image = capture(null, 1 << 3, number as u32, framing);
        if image.is_null() {
            return Err("the window could not be captured".into());
        }
        let url = CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 0);
        let png = CString::new("public.png").unwrap();
        let kind = CFStringCreateWithCString(std::ptr::null(), png.as_ptr(), 0x0800_0100);
        let dest = CGImageDestinationCreateWithURL(url, kind, 1, std::ptr::null());
        let written = if dest.is_null() {
            false
        } else {
            CGImageDestinationAddImage(dest, image, std::ptr::null());
            let ok = CGImageDestinationFinalize(dest) != 0;
            CFRelease(dest);
            ok
        };
        CFRelease(kind);
        CFRelease(url);
        CFRelease(image);
        if written { Ok(()) } else { Err(format!("could not write {}", path.display())) }
    }
}
#[cfg(not(target_os = "macos"))]
pub fn shoot_window(_window: &gpui::Window, _path: &std::path::Path) -> Result<(), String> {
    Err("a picture of the window is only taken on macOS".into())
}

/// The person's paper and the system's printing (`sys/paper.rs`).
#[cfg(target_os = "macos")]
pub use paper::{paper, print};
#[cfg(not(target_os = "macos"))]
pub fn paper() -> (f32, f32) {
    (595., 842.)
}
#[cfg(not(target_os = "macos"))]
pub fn print(_window: &gpui::Window, _sheets: &crate::print::Sheets) -> Result<(), String> {
    Err(crate::i18n::t("There is no printing here.").to_string())
}

/// The menu of that name is the one the system lists the open windows in.
/// gpui names it by the English word alone.
#[cfg(target_os = "macos")]
pub fn name_window_menu(name: &str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let menu = app.mainMenu().and_then(|m| m.itemWithTitle(&objc2_foundation::NSString::from_str(name))).and_then(|i| i.submenu());
    if let Some(menu) = menu {
        app.setWindowsMenu(Some(&menu));
    }
}
#[cfg(not(target_os = "macos"))]
pub fn name_window_menu(_: &str) {}

/// The menu of that name is the system's Help menu, which has a search of every
/// menu at its head.
#[cfg(target_os = "macos")]
pub fn name_help_menu(name: &str) {
    use objc2::MainThreadMarker;
    use objc2_app_kit::NSApplication;
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let menu = app.mainMenu().and_then(|m| m.itemWithTitle(&objc2_foundation::NSString::from_str(name))).and_then(|i| i.submenu());
    if let Some(menu) = menu {
        app.setHelpMenu(Some(&menu));
    }
}
#[cfg(not(target_os = "macos"))]
pub fn name_help_menu(_: &str) {}

/// The window kept over every other app's, for a probe.
#[cfg(target_os = "macos")]
pub fn keep_on_top(window: &gpui::Window) {
    if let Some(native) = ns_view(window).and_then(|v| v.window()) {
        native.setLevel(objc2_app_kit::NSFloatingWindowLevel);
    }
}
#[cfg(not(target_os = "macos"))]
pub fn keep_on_top(_window: &gpui::Window) {}


/// The system's panel of colors, opened on `start`: each color chosen in it
/// is told to `changed`, until the panel is opened again for another.
#[cfg(target_os = "macos")]
pub fn pick_color(start: [f32; 3], changed: impl Fn([f32; 3]) + 'static) {
    use block2::RcBlock;
    use objc2::rc::Retained;
    use objc2::runtime::{NSObjectProtocol, ProtocolObject};
    use objc2::MainThreadMarker;
    use objc2_app_kit::{NSApplication, NSColor, NSColorPanel, NSColorPanelColorDidChangeNotification, NSColorSpace};
    use objc2_foundation::{NSNotification, NSNotificationCenter};
    thread_local! {
        static HEARD: std::cell::RefCell<Option<Retained<ProtocolObject<dyn NSObjectProtocol>>>> = const { std::cell::RefCell::new(None) };
    }
    let Some(mtm) = MainThreadMarker::new().filter(|_| !behind()) else { return };
    let panel = NSColorPanel::sharedColorPanel(mtm);
    let center = NSNotificationCenter::defaultCenter();
    HEARD.with(|h| {
        if let Some(old) = h.borrow_mut().take() {
            unsafe { center.removeObserver(old.as_ref()) };
        }
    });
    panel.setShowsAlpha(false);
    let [r, g, b] = start;
    panel.setColor(&NSColor::colorWithSRGBRed_green_blue_alpha(r.into(), g.into(), b.into(), 1.));
    let seen = panel.clone();
    let told = RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        if let Some(c) = seen.color().colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()) {
            changed([c.redComponent() as f32, c.greenComponent() as f32, c.blueComponent() as f32]);
        }
    });
    let heard = unsafe { center.addObserverForName_object_queue_usingBlock(Some(NSColorPanelColorDidChangeNotification), Some(&panel), None, &told) };
    HEARD.with(|h| *h.borrow_mut() = Some(heard));
    NSApplication::sharedApplication(mtm).activate();
    panel.makeKeyAndOrderFront(None);
}

#[cfg(not(target_os = "macos"))]
pub fn pick_color(_start: [f32; 3], _changed: impl Fn([f32; 3]) + 'static) {}

/// Whether what went `ago` went by the press now being let go: a press on the
/// menu bar item takes the keyboard from the window it opened, which goes, and
/// the click that follows is not to open it again, however long the button was
/// held. A press older than two seconds is no click's (the item pressed by
/// VoiceOver).
pub fn by_this_press(ago: std::time::Duration) -> bool {
    use std::time::Duration;
    #[cfg(target_os = "macos")]
    let since = {
        #[link(name = "CoreGraphics", kind = "framework")]
        extern "C" {
            fn CGEventSourceSecondsSinceLastEventType(state: i32, event: u32) -> f64;
        }
        // The session's own state, and the left button going down.
        // SAFETY: it reads a clock the system keeps.
        let s = unsafe { CGEventSourceSecondsSinceLastEventType(0, 1) };
        Duration::try_from_secs_f64(s).unwrap_or_default().min(Duration::from_secs(2))
    };
    #[cfg(not(target_os = "macos"))]
    let since = Duration::from_millis(300);
    ago <= since + Duration::from_millis(20)
}
