//! What the windows remember between launches: whether the calendar is
//! pinned, whether Toki was opened before, the main window's place, its
//! sidebar and its view, and what was begun in an editor and not saved.
//! `<home>/state/ui.json`, held in memory and written when any of it
//! changes, away from the window's thread. An unreadable
//! file means defaults, never a refusal to start.

use std::sync::{Condvar, Mutex, MutexGuard, OnceLock};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use toki_core::paths;

/// A window's place and size on the screens, in points.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiState {
    /// The main window's bounds, from `window_bounds()`.
    pub window: Option<Rect>,
    pub sidebar_open: Option<bool>,
    /// The main window's sidebar's width, as its edge was dragged.
    pub sidebar_w: Option<f32>,
    /// The main window's view: `month`, `week`, `day` or `reminders`.
    pub view: Option<String>,
    /// The calendar's last view, `month`, `week` or `day`, where Calendar
    /// goes back to from the reminders.
    pub scale: Option<String>,
    /// The sidebar's groups folded to their account's name:
    /// `cal:<account>`, `list:<account>`.
    pub folded: Vec<String>,
    /// The list the reminders' view shows, by its key (`all`, `today`, a
    /// list's identifier).
    pub list: Option<String>,
    /// The calendar chosen in the main window's sidebar.
    pub calendar: Option<String>,
    /// Opened before: the first launch shows the calendar, which is where
    /// the system's questions are asked from.
    pub opened: bool,
    /// The calendar stays when another app takes the keyboard.
    pub pinned: bool,
    /// An event or a reminder begun and not saved, on the card and in the main
    /// window (`begun.rs`).
    pub begun_card: Option<crate::begun::Begun>,
    pub begun_main: Option<crate::begun::Begun>,
    /// What the file panel remembers: how a folder shows, its columns and its
    /// places (`browser.rs`).
    pub browser: file_browser::Kept,
    /// The weather's card open at its whole, or closed to its line.
    pub weather_open: Option<bool>,
}

fn file() -> std::path::PathBuf {
    paths::state_dir().join("ui.json")
}

/// What is remembered, as it is now, and where its file is behind it.
struct Held {
    now: Option<UiState>,
    /// How many times it changed, and which of them the file has.
    changed: u64,
    written: u64,
    writing: bool,
}

static HELD: Mutex<Held> = Mutex::new(Held { now: None, changed: 0, written: 0, writing: false });
static DONE: Condvar = Condvar::new();
static UNKEPT: OnceLock<Box<dyn Fn(std::io::Error) + Send + Sync>> = OnceLock::new();

fn held() -> MutexGuard<'static, Held> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Hears of a write the disk would not take.
pub fn on_unkept(tell: impl Fn(std::io::Error) + Send + Sync + 'static) {
    let _ = UNKEPT.set(Box::new(tell));
}

/// Waits for what is still to be written, as Toki quits: a while at most.
pub fn finish() {
    let _ = DONE.wait_timeout_while(held(), Duration::from_secs(3), |h| h.writing);
}

impl UiState {
    pub fn load() -> Self {
        held().now.get_or_insert_with(|| paths::read_as(&file())).clone()
    }

    /// Kept at once, and written by a thread of its own: a write waits for
    /// the disk to have it whole, and most come with a press that sets a
    /// page moving. What is remembered already is not written again, and of
    /// several changes one on the other the last is.
    pub fn save(&self) {
        let mut h = held();
        if h.now.as_ref() == Some(self) {
            return;
        }
        h.now = Some(self.clone());
        h.changed += 1;
        if std::mem::replace(&mut h.writing, true) {
            return;
        }
        drop(h);
        std::thread::spawn(|| loop {
            let (now, change) = {
                let mut h = held();
                if h.written == h.changed {
                    h.writing = false;
                    DONE.notify_all();
                    return;
                }
                (h.now.clone().unwrap_or_default(), h.changed)
            };
            let done = serde_json::to_value(&now).map_err(std::io::Error::other).and_then(|v| paths::write_json(&file(), &v));
            held().written = change;
            if let (Err(why), Some(tell)) = (done, UNKEPT.get()) {
                tell(why);
            }
        });
    }
}
