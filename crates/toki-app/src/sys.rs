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
    let _ = opener::open(target);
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
mod dates;
#[cfg(target_os = "macos")]
mod status_item;

// -- the clock and dates ------------------------------------------------------------

/// How a day or a time is written.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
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
    /// Sunday
    Weekday,
    /// Sun
    WeekdayShort,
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

/// A time, in minutes from the day's start, as the person's clock has it.
#[cfg(target_os = "macos")]
pub fn time_text(minute: u16) -> String {
    dates::time(minute)
}
#[cfg(not(target_os = "macos"))]
pub fn time_text(minute: u16) -> String {
    format!("{:02}:{:02}", minute / 60, minute % 60)
}

/// The letter of each day of the week, from Sunday.
#[cfg(target_os = "macos")]
pub fn weekday_letters() -> Vec<String> {
    dates::weekday_letters()
}
#[cfg(not(target_os = "macos"))]
pub fn weekday_letters() -> Vec<String> {
    ["S", "M", "T", "W", "T", "F", "S"].map(String::from).to_vec()
}

/// How long something lasts, in words.
#[cfg(target_os = "macos")]
pub fn lasting_text(seconds: f64) -> Option<String> {
    dates::lasting(seconds)
}
#[cfg(not(target_os = "macos"))]
pub fn lasting_text(seconds: f64) -> Option<String> {
    Some(format!("{}:{:02}", seconds as u64 / 3600, seconds as u64 / 60 % 60))
}

/// The day a week starts on in the system's settings, 0 for Sunday.
#[cfg(target_os = "macos")]
pub fn first_weekday() -> u8 {
    dates::first_weekday()
}
#[cfg(not(target_os = "macos"))]
pub fn first_weekday() -> u8 {
    0
}

/// The dates written so far let go: the language changed, or the person
/// may have changed the system's clock since.
#[cfg(target_os = "macos")]
pub fn forget_dates() {
    dates::forget();
}
#[cfg(not(target_os = "macos"))]
pub fn forget_dates() {}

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
    let all = languages::system();
    if all.is_empty() { sys_locale::get_locales().collect() } else { all }
}
#[cfg(not(target_os = "macos"))]
pub fn system_languages() -> Vec<String> {
    sys_locale::get_locales().collect()
}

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
    let Some(mtm) = MainThreadMarker::new() else { return };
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
