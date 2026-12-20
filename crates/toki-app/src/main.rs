//! Toki (時, time): a calendar in the menu bar.
//!
//! An item in the menu bar and no Dock icon, except while the settings are
//! open. A click on the item opens the calendar under it (`card.rs`), drawn
//! from the app's one `Toki` (`toki.rs`), which reads the system's calendars
//! and reminders through `sys/store.rs`.

// A release build on Windows has no console window beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod assets;
mod bubble;
mod card;
mod csd;
mod detail;
mod faces;
mod fonts;
mod i18n;
mod look;
mod menu;
mod sample;
mod scroll;
mod settings;
mod sys;
mod toki;
mod ui_state;
mod widgets;

use gpui::*;

use i18n::t;
use toki::{Escape, OpenSettings, Toki};
use toki_core::config::Config;

actions!(toki_app, [Quit, CloseWindow, Hide, HideOthers, ShowAll, Minimize]);

/// A shortcut is named as the Mac has it and bound as `secondary-<key>`,
/// which gpui makes ⌘ on a Mac and Ctrl elsewhere.
fn key_bindings() -> Vec<KeyBinding> {
    let on_card = Some(card::CONTEXT);
    let mut keys = vec![
        KeyBinding::new("escape", Escape, on_card),
        KeyBinding::new("left", card::DayBefore, on_card),
        KeyBinding::new("right", card::DayAfter, on_card),
        KeyBinding::new("up", card::WeekBefore, on_card),
        KeyBinding::new("down", card::WeekAfter, on_card),
        KeyBinding::new("secondary-[", card::MonthBefore, on_card),
        KeyBinding::new("secondary-]", card::MonthAfter, on_card),
        KeyBinding::new("secondary-t", card::Today, on_card),
        KeyBinding::new("secondary-1", card::CalendarTab, on_card),
        KeyBinding::new("secondary-2", card::RemindersTab, on_card),
        KeyBinding::new("secondary-shift-p", card::TogglePin, on_card),
        KeyBinding::new("secondary-z", card::UndoTick, on_card),
        KeyBinding::new("secondary-shift-z", card::RedoTick, on_card),
        KeyBinding::new("escape", Escape, Some(detail::CONTEXT)),
        KeyBinding::new("escape", Escape, Some(settings::SETTINGS_CONTEXT)),
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-w", CloseWindow, None),
        KeyBinding::new("secondary-q", Quit, None),
    ];
    if cfg!(target_os = "macos") {
        keys.extend([KeyBinding::new("secondary-h", Hide, None), KeyBinding::new("secondary-alt-h", HideOthers, None), KeyBinding::new("secondary-m", Minimize, None)]);
    }
    keys
}

/// The menus at the screen's top, there while the settings are open and
/// Toki is in the Dock, made again when the language changes.
pub(crate) fn app_menus() -> Vec<Menu> {
    let mac = cfg!(target_os = "macos");
    let mut app_items = vec![MenuItem::action(t("Settings…"), OpenSettings), MenuItem::separator()];
    if mac {
        app_items.extend([MenuItem::action(t("Hide Toki"), Hide), MenuItem::action(t("Hide Others"), HideOthers), MenuItem::action(t("Show All"), ShowAll), MenuItem::separator()]);
    }
    app_items.push(MenuItem::action(t("Quit Toki"), Quit));
    vec![
        Menu { name: "Toki".into(), items: app_items, disabled: false },
        Menu { name: t("File").into(), disabled: false, items: vec![MenuItem::action(t("Close Window"), CloseWindow)] },
        Menu { name: t("Window").into(), disabled: false, items: vec![MenuItem::action(t("Minimize"), Minimize)] },
    ]
}

fn with_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    let Some(w) = cx.active_window() else { return };
    cx.defer(move |cx| {
        w.update(cx, |_, window, _| f(window)).ok();
    });
}

/// For a script: a picture of the settings when they are open, else of the
/// calendar, once it is drawn or after `TOKI_SHOT_WAIT` milliseconds (a
/// note gone), then quit.
fn shoot_later(path: std::path::PathBuf, cx: &mut App) {
    let wait = std::env::var("TOKI_SHOT_WAIT").ok().and_then(|w| w.parse::<u64>().ok()).unwrap_or(900);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(wait)).await;
        cx.update(|cx| {
            let model = toki::get(cx);
            let m = model.read(cx);
            let shot = match m.settings.or(m.window.map(Into::into)) {
                Some(h) => h.update(cx, |_, w, _| sys::shoot_window(w, &path)).unwrap_or_else(|e| Err(e.to_string())),
                None => Err("no window is open".into()),
            };
            if let Err(e) = shot {
                eprintln!("toki: TOKI_SHOT: {e}");
            }
            cx.quit();
        });
    })
    .detach();
}

/// The menu bar item: a left click opens the calendar or puts it away, a
/// right click shows the menu.
fn install_item(model: &Entity<Toki>, cx: &mut App) {
    model.read(cx).name_menu();
    let Some(mut picks) = sys::install_menu_bar() else { return };
    let m = model.clone();
    cx.spawn(async move |cx| {
        use futures::StreamExt as _;
        while let Some(pick) = picks.next().await {
            m.update(cx, |m, cx| match pick {
                sys::ItemPick::Calendar => m.toggle(cx),
                sys::ItemPick::Menu | sys::ItemPick::Away => m.pressed_away(cx),
                sys::ItemPick::Line(key) => m.menu_pick(&key, cx),
            });
        }
    })
    .detach();
}

fn main() {
    // Velopack's installer runs the app with a hook to answer before
    // anything else.
    #[cfg(windows)]
    velopack::VelopackApp::build().run();
    let app = gpui_platform::application().with_assets(assets::Assets);
    // Opened again from Finder or Spotlight while running: the calendar.
    app.on_reopen(|cx| {
        if cx.try_global::<toki::Global_>().is_some() {
            let m = toki::get(cx);
            m.update(cx, |m, cx| if m.settings.is_some() { m.open_settings(None, cx) } else { m.open(cx) });
        }
    });
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        gpui_component::tooltip::set_label(|text, window, cx| widgets::tip(text, window, cx));
        sys::install_dock_icon();
        sys::stay_in_menu_bar();
        let cfg = Config::load();
        i18n::set(&i18n::chosen(&cfg.app.language));
        fonts::install(cx);
        look::install(&cfg.app.accent, cx);
        look::apply(&cfg.app.appearance, None, cx);

        // For a script: what the system's calendar answers, as counts alone.
        #[cfg(target_os = "macos")]
        if let Some(path) = std::env::var_os("TOKI_STORE").filter(|p| !p.is_empty()) {
            sys::store::probe(path.into());
            return;
        }

        // A copy with steps or a picture to take is a script's, with no
        // item in the menu bar unless a step clicks it.
        let go = std::env::var("TOKI_GO").ok();
        let section = std::env::var("TOKI_SETTINGS").ok();
        let shot = std::env::var_os("TOKI_SHOT").filter(|p| !p.is_empty());
        let probe = go.is_some() || section.is_some() || shot.is_some();
        let model = cx.new(|cx| Toki::new(probe, cx));
        cx.set_global(toki::Global_(model.clone()));

        cx.on_action(|_: &Quit, cx| cx.quit());
        cx.on_action(|_: &CloseWindow, cx| with_active_window(cx, |w| w.remove_window()));
        cx.on_action(|_: &Minimize, cx| with_active_window(cx, |w| w.minimize_window()));
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|_: &OpenSettings, cx| {
            let m = toki::get(cx);
            m.update(cx, |m, cx| m.open_settings(None, cx));
        });
        cx.bind_keys(key_bindings());
        cx.set_menus(app_menus());

        // A window closed by any way (its button, ⌘W, Escape).
        cx.on_window_closed(|cx, id| {
            let m = toki::get(cx);
            if m.read(cx).settings.is_some_and(|h| h.window_id() == id) {
                m.update(cx, |m, cx| m.settings_closed(cx));
            }
        })
        .detach();

        if probe {
            let clicks = go.as_deref().map_or(0, |g| g.split(';').filter(|s| *s == "click").count());
            model.update(cx, |m, cx| {
                if let Some(steps) = go.as_deref() {
                    // What follows a `later` is done with the window open, a
                    // moment after what came before it, so a picture can be
                    // taken of the motion it starts.
                    let mut parts = steps.split(";later;").map(String::from).collect::<Vec<_>>().into_iter();
                    m.go(&parts.next().unwrap_or_default(), cx);
                    cx.spawn(async move |this, cx| {
                        for part in parts {
                            cx.background_executor().timer(std::time::Duration::from_millis(1200)).await;
                            let _ = this.update(cx, |m, cx| m.go(&part, cx));
                        }
                    })
                    .detach();
                }
                match section.as_deref() {
                    Some(s) => m.open_settings(Some(settings::section_named(s)), cx),
                    None if clicks > 0 => {}
                    None => m.open(cx),
                }
            });
            // The calendar opened from an item, and put away by it.
            if clicks > 0 {
                install_item(&model, cx);
                cx.spawn(async move |cx| {
                    for _ in 0..clicks {
                        cx.background_executor().timer(std::time::Duration::from_millis(800)).await;
                        sys::click_menu_bar();
                    }
                })
                .detach();
            }
            if let Some(path) = shot {
                shoot_later(path.into(), cx);
            }
            return;
        }

        install_item(&model, cx);
        // Once the bar has settled: the item in sight, and at the first
        // launch the calendar under it.
        let m = model.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(900)).await;
            sys::heal_menu_bar();
            let mut ui = ui_state::UiState::load();
            if !ui.opened {
                ui.opened = true;
                ui.save();
                m.update(cx, |m, cx| m.open(cx));
            }
        })
        .detach();
    });
}
