//! The settings: defaults, then `~/.alkaline/toki/config.json`, then the
//! environment. Loading never fails; a file that does not parse is the
//! defaults. Every field has a default, so a file written by an older
//! version, or edited by hand with a field missing, still loads.

use serde::{Deserialize, Serialize};

use crate::paths;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct AppConfig {
    /// `system` follows the OS; `light` and `dark` pin one look.
    pub appearance: String,
    /// The accent, by its key in the app's `look::ACCENTS`.
    pub accent: String,
    /// `system`, or a language's code. On a Mac the app's own
    /// `AppleLanguages` is the setting and this is not read.
    pub language: String,
    /// Ask for the newest release once a day and say so in Settings.
    /// Nothing is installed without the person's press.
    pub check_updates: bool,
    /// How much shows through the calendar, blurred: 0 for none, to 100.
    pub glass: u8,
    /// The calendar under an item in the menu bar, beside the main window.
    /// Off, Toki is the main window and its Dock icon.
    pub menu_bar: bool,
    /// What asks for a file: `builtin`, the studio's panel, or `system`.
    pub file_browser: String,
    /// The name and the picture Toki kept before the studio kept the
    /// person once for every app (`you.rs`): handed there at launch and
    /// emptied (`avatar.rs`, `adopt_you`).
    pub user_name: String,
    pub avatar: String,
}

/// How much shows through the calendar until the person says.
pub const GLASS: u8 = 50;

/// What the calendar's words are set in, by the keys of the app's
/// `fonts::SERIFS`, `fonts::SANS` and `fonts::CJK`, or `custom` for a font
/// installed on the machine, named by its family; and which of the two
/// sets digits and symbols, `latin` or `cjk`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct FontConfig {
    pub latin: String,
    pub latin_custom: String,
    pub cjk: String,
    pub cjk_custom: String,
    pub marks: String,
}

impl Default for FontConfig {
    fn default() -> Self {
        Self { latin: "system".into(), latin_custom: String::new(), cjk: "auto".into(), cjk_custom: String::new(), marks: "latin".into() }
    }
}

/// What the calendar shows and how.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct CalendarConfig {
    /// `system`, `sunday` or `monday`.
    pub week_start: String,
    /// The clock times are shown and typed on: `system`, `12` or `24`.
    pub clock: String,
    /// The alert a new event begins with, in minutes before it, and one all
    /// day (`edit::FirstAlerts`); none until the person says.
    pub alert: Option<i32>,
    pub all_day_alert: Option<i32>,
    /// Each week's number before it, in the month and the week.
    pub week_numbers: bool,
    /// The lunar dates, solar terms and festivals. Until the person says,
    /// they are there for one who reads Chinese.
    pub lunar: Option<bool>,
    /// The calendars and the lists of reminders left out, by the system's
    /// identifiers. What is not here is shown, so a new one is.
    pub hidden_calendars: Vec<String>,
    pub hidden_lists: Vec<String>,
    /// The calendars left out before one was shown alone (`show_only`), for
    /// the same line pressed again; none while none is.
    pub hidden_before: Option<Vec<String>>,
    /// The time zone the calendar is shown and written in, by its name
    /// (`Asia/Shanghai`); none for the Mac's own.
    pub time_zone: Option<String>,
    /// The zones chosen last, the latest first, for the calendar or an
    /// event: the short list offers them before the whole table.
    pub recent_zones: Vec<String>,
    /// The calendars and lists in the order the person dragged them to in
    /// the sidebar, by their identifiers (`agenda::in_order`).
    pub order: Vec<String>,
    /// The weather beside the calendar, for the city of the zone it is
    /// shown in; until the person says, it is there.
    pub weather: Option<bool>,
    /// The second calendar's kind, when it is shown (`lunar`): `chinese`
    /// until the person picks another.
    pub second: Option<String>,
    /// The weather's units: `system`, `metric`, `us` or `uk`.
    pub units: Option<String>,
    /// The city the weather is for, as the person typed and chose it; none
    /// for the one of the time zone the calendar is shown in.
    pub city: Option<City>,
}

/// A city of the person's own choosing for the weather: what it is called and
/// where it is.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct City {
    pub name: String,
    /// What tells it from another of its name: its state, its country.
    pub region: String,
    pub lat: f64,
    pub lon: f64,
}

impl CalendarConfig {
    /// One calendar alone shown, or, pressed again on it, those shown before.
    /// Where it was the only one with none kept, all of them.
    pub fn show_only(&mut self, id: &str, all: &[String]) {
        if self.shows_only(id, all) {
            self.hidden_calendars = self.hidden_before.take().filter(|b| b.len() < all.len()).unwrap_or_default();
            return;
        }
        let before = std::mem::replace(&mut self.hidden_calendars, all.iter().filter(|a| *a != id).cloned().collect());
        self.hidden_before.get_or_insert(before);
    }

    /// Whether this calendar is the only one of `all` shown.
    pub fn shows_only(&self, id: &str, all: &[String]) -> bool {
        all.len() > 1 && all.iter().all(|a| (a == id) != self.hidden_calendars.contains(a))
    }

    /// A calendar shown, or left out, by the person's own hand: those shown
    /// before one was alone are let go.
    pub fn turn_calendar(&mut self, id: &str, shown: bool) {
        self.hidden_before = None;
        self.hidden_calendars.retain(|h| h != id);
        if !shown {
            self.hidden_calendars.push(id.to_string());
        }
    }

    /// The same for a list of reminders.
    pub fn turn_list(&mut self, id: &str, shown: bool) {
        self.hidden_lists.retain(|h| h != id);
        if !shown {
            self.hidden_lists.push(id.to_string());
        }
    }

    /// A calendar or a list something was just put in: in sight from here on,
    /// among those shown before one was alone too.
    pub fn bring_in_sight(&mut self, id: &str) {
        for hidden in [Some(&mut self.hidden_calendars), Some(&mut self.hidden_lists), self.hidden_before.as_mut()].into_iter().flatten() {
            hidden.retain(|h| h != id);
        }
    }
}

impl Default for AppConfig {
    fn default() -> Self {
        Self { appearance: "system".into(), accent: "peach".into(), language: "system".into(), check_updates: true, glass: GLASS, menu_bar: true, file_browser: "builtin".into(), user_name: String::new(), avatar: String::new() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Config {
    pub app: AppConfig,
    pub calendar: CalendarConfig,
    pub font: FontConfig,
}

impl Config {
    /// The settings as the app runs with them: the file, then the
    /// environment's overrides (`TOKI_APPEARANCE` for a probe).
    pub fn load() -> Config {
        let mut cfg = Self::on_disk();
        if let Ok(v) = std::env::var("TOKI_APPEARANCE") {
            if !v.is_empty() {
                cfg.app.appearance = v;
            }
        }
        cfg
    }

    fn on_disk() -> Config {
        paths::read_as(&paths::config_file())
    }

    /// Change the file on disk. It starts from the file, not from `load`,
    /// so an override in the environment is never written back.
    pub fn edit(change: impl FnOnce(&mut Config)) -> std::io::Result<()> {
        let mut cfg = Self::on_disk();
        change(&mut cfg);
        paths::ensure_dirs()?;
        paths::write_json(&paths::config_file(), &serde_json::to_value(&cfg)?)
    }
}

#[cfg(test)]
mod tests {
    use super::CalendarConfig;

    #[test]
    fn one_shown_alone_brings_the_others_back() {
        let all: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let mut c = CalendarConfig { hidden_calendars: vec!["d".into()], ..Default::default() };
        c.show_only("a", &all);
        assert!(c.shows_only("a", &all) && !c.shows_only("b", &all));
        // Another alone, then again: the set from before either.
        c.show_only("b", &all);
        assert!(c.shows_only("b", &all));
        c.show_only("b", &all);
        assert_eq!((c.hidden_calendars.clone(), c.hidden_before.clone()), (vec!["d".to_string()], None));
        // Turned by hand meanwhile, the set before is let go, and one that is
        // alone with none kept brings all of them.
        c.show_only("a", &all);
        c.turn_calendar("b", true);
        assert_eq!(c.hidden_before, None);
        c.turn_calendar("b", false);
        assert!(c.shows_only("a", &all));
        c.show_only("a", &all);
        assert!(c.hidden_calendars.is_empty());
        // The one brought in sight stays so once the others are back.
        c.hidden_calendars = vec!["d".into()];
        c.show_only("a", &all);
        c.bring_in_sight("d");
        assert_eq!(c.hidden_calendars, ["b", "c"]);
        c.show_only("a", &all);
        c.show_only("a", &all);
        assert!(c.hidden_calendars.is_empty());
    }

    #[test]
    fn one_calendar_is_never_only() {
        let c = CalendarConfig::default();
        assert!(!c.shows_only("a", &["a".into()]));
    }
}
