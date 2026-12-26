//! What the windows remember between launches: whether the calendar is
//! pinned, the settings' section, whether Toki was opened before, and the
//! main window's place, its sidebar and its view.
//! `<home>/state/ui.json`, written when any of it changes. An unreadable
//! file means defaults, never a refusal to start.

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
    /// The settings' section last shown, where they open again.
    pub settings_section: Option<String>,
    /// What the file panel remembers: how a folder shows, its columns and its
    /// places (`browser.rs`).
    pub browser: file_browser::Kept,
    /// The weather's card open at its whole, or closed to its line.
    pub weather_open: Option<bool>,
}

fn file() -> std::path::PathBuf {
    paths::state_dir().join("ui.json")
}

impl UiState {
    pub fn load() -> Self {
        paths::read_as(&file())
    }

    /// Written now. What a person chose by a press says so where it was
    /// not (`Toki::kept`); a window's place is written again by the next move.
    pub fn save(&self) -> std::io::Result<()> {
        paths::write_json(&file(), &serde_json::to_value(self)?)
    }
}
