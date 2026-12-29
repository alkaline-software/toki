//! The core's tests. Each points `TOKI_HOME` at a temp folder of its
//! own (`isolated`), so none reads or writes the person's files.

use std::sync::Mutex;

use toki_core::{config::Config, paths, update};

/// Tests run on threads of one process and share its environment.
static ENV: Mutex<()> = Mutex::new(());

fn isolated() -> (tempfile::TempDir, std::sync::MutexGuard<'static, ()>) {
    let guard = ENV.lock().unwrap_or_else(|e| e.into_inner());
    let dir = tempfile::tempdir().expect("a temp folder");
    std::env::set_var("TOKI_HOME", dir.path());
    std::env::remove_var("TOKI_APPEARANCE");
    (dir, guard)
}

#[test]
fn a_missing_or_broken_file_is_the_defaults() {
    let (_dir, _g) = isolated();
    assert_eq!(Config::load(), Config::default());
    std::fs::write(paths::config_file(), "{ not json").unwrap();
    assert_eq!(Config::load(), Config::default());
}

#[test]
fn a_file_with_a_field_missing_still_loads() {
    let (_dir, _g) = isolated();
    std::fs::write(paths::config_file(), r#"{"app": {"accent": "jade"}}"#).unwrap();
    let cfg = Config::load();
    assert_eq!(cfg.app.accent, "jade");
    assert_eq!(cfg.app.appearance, "system");
}

#[test]
fn a_file_from_before_the_clock_and_the_alerts_follows_the_system_and_gives_none() {
    let (_dir, _g) = isolated();
    std::fs::write(paths::config_file(), r#"{"app": {"accent": "jade"}, "calendar": {"week_start": "monday", "week_numbers": true, "hidden_calendars": ["a"]}}"#).unwrap();
    let cfg = Config::load().calendar;
    assert_eq!((cfg.week_start.as_str(), cfg.week_numbers, cfg.hidden_calendars.len()), ("monday", true, 1));
    assert_eq!((cfg.clock.as_str(), cfg.alert, cfg.all_day_alert), ("", None, None));
    Config::edit(|c| (c.calendar.clock, c.calendar.alert, c.calendar.all_day_alert) = ("24".into(), Some(15), Some(-540))).unwrap();
    let cfg = Config::load().calendar;
    assert_eq!((cfg.week_start.as_str(), cfg.clock.as_str(), cfg.alert, cfg.all_day_alert), ("monday", "24", Some(15), Some(-540)));
}

#[test]
fn an_override_is_never_written_back() {
    let (_dir, _g) = isolated();
    std::env::set_var("TOKI_APPEARANCE", "dark");
    assert_eq!(Config::load().app.appearance, "dark");
    Config::edit(|c| c.app.accent = "rose".into()).unwrap();
    std::env::remove_var("TOKI_APPEARANCE");
    let cfg = Config::load();
    assert_eq!(cfg.app.appearance, "system");
    assert_eq!(cfg.app.accent, "rose");
}

#[test]
fn a_write_leaves_no_temp_file() {
    let (dir, _g) = isolated();
    paths::write_json(&paths::state_dir().join("x.json"), &serde_json::json!({"a": 1})).unwrap();
    let names: Vec<String> = std::fs::read_dir(dir.path().join("state")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(names, ["x.json"]);
}

#[test]
fn the_version_is_read_off_the_redirect() {
    assert_eq!(update::version_from_location("https://github.com/o/r/releases/tag/v1.2.3").as_deref(), Some("1.2.3"));
    assert_eq!(update::version_from_location("https://github.com/o/r/releases/tag/1.2.3/").as_deref(), Some("1.2.3"));
    assert_eq!(update::version_from_location("https://github.com/o/r/releases"), None);
    assert!(update::is_newer("0.10.0", "0.9.9"));
    assert!(!update::is_newer("1.0", "1.0.0"));
}

#[test]
fn every_system_has_an_installer_name() {
    let name = update::asset_name().expect("this system has an installer");
    assert!(name.starts_with(update::APP), "{name}");
}

/// A folder of its own under the system's temporary one; never a home.
fn scratch() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn settle_moves_an_old_folder_whole() {
    let dir = scratch();
    let (new, old) = (dir.path().join(".alkaline/toki"), dir.path().join(".toki"));
    std::fs::create_dir_all(old.join("state")).unwrap();
    std::fs::write(old.join("config.json"), "{}").unwrap();
    assert_eq!(toki_core::paths::settle(&new, &[old.clone()]), new);
    assert_eq!(std::fs::read_to_string(new.join("config.json")).unwrap(), "{}");
    assert!(new.join("state").is_dir() && !old.exists());
}

#[test]
fn settle_keeps_a_new_folder_and_leaves_the_old() {
    let dir = scratch();
    let (new, old) = (dir.path().join("new"), dir.path().join("old"));
    std::fs::create_dir_all(&new).unwrap();
    std::fs::create_dir_all(&old).unwrap();
    assert_eq!(toki_core::paths::settle(&new, &[old.clone()]), new);
    assert!(old.exists());
}

#[test]
fn settle_with_nothing_to_move_is_the_new_folder() {
    let dir = scratch();
    let new = dir.path().join(".alkaline/toki");
    assert_eq!(toki_core::paths::settle(&new, &[dir.path().join(".toki")]), new);
    assert!(!new.exists());
}

#[test]
fn settle_uses_the_old_folder_when_the_move_fails() {
    let dir = scratch();
    // The studio's folder is a file, so nothing can be made in it.
    std::fs::write(dir.path().join(".alkaline"), "").unwrap();
    let (new, old) = (dir.path().join(".alkaline/toki"), dir.path().join(".toki"));
    std::fs::create_dir_all(&old).unwrap();
    assert_eq!(toki_core::paths::settle(&new, &[old.clone()]), old);
}
