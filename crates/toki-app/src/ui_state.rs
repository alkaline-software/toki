//! What the windows remember between launches: whether the calendar is
//! pinned, the settings' section, whether Toki was opened before.
//! `<home>/state/ui.json`, written when any of it changes. An unreadable
//! file means defaults, never a refusal to start.

use serde::{Deserialize, Serialize};
use toki_core::paths;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct UiState {
    /// Opened before: the first launch shows the calendar, which is where
    /// the system's questions are asked from.
    pub opened: bool,
    /// The calendar stays when another app takes the keyboard.
    pub pinned: bool,
    /// The settings' section last shown, where they open again.
    pub settings_section: Option<String>,
}

fn file() -> std::path::PathBuf {
    paths::state_dir().join("ui.json")
}

impl UiState {
    pub fn load() -> Self {
        paths::read_json(&file()).and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
    }

    pub fn save(&self) {
        if let Ok(v) = serde_json::to_value(self) {
            let _ = paths::write_json(&file(), &v);
        }
    }
}
