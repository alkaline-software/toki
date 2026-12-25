//! Toki (時, time): a calendar in the menu bar.
//!
//! An item in the menu bar and no Dock icon, except while the settings are
//! open. A click on the item opens the calendar under it (`card.rs`), drawn
//! from the app's one `Toki` (`toki.rs`), which reads the system's calendars
//! and reminders through `sys/store.rs`.

// A release build on Windows has no console window beside it.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod arrive;
mod assets;
mod avatar;
mod bubble;
mod card;
mod csd;
mod detail;
mod edit;
mod faces;
mod fonts;
mod i18n;
mod info;
mod licenses;
mod look;
mod menu;
mod pages;
mod panel;
mod sample;
mod shell;
mod tasks;
mod views;
mod weather;
mod week;
mod scroll;
mod second;
mod settings;
mod sources;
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
    let on_main = Some(shell::CONTEXT);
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
        KeyBinding::new("secondary-n", card::NewThing, on_card),
        KeyBinding::new("escape", Escape, Some(detail::CONTEXT)),
        KeyBinding::new("secondary-enter", detail::SaveEdit, Some(detail::CONTEXT)),
        // Up and Down step a time's field, over the field's own.
        KeyBinding::new("up", edit::ClockUp, Some("Clock > Input")),
        KeyBinding::new("down", edit::ClockDown, Some("Clock > Input")),
        KeyBinding::new("tab", detail::NextField, Some(detail::CONTEXT)),
        KeyBinding::new("shift-tab", detail::PrevField, Some(detail::CONTEXT)),
        KeyBinding::new("secondary-e", detail::EditThing, Some(detail::CONTEXT)),
        KeyBinding::new("secondary-backspace", detail::DeleteThing, Some(detail::CONTEXT)),
        KeyBinding::new("escape", Escape, Some(settings::SETTINGS_CONTEXT)),
        KeyBinding::new("secondary-,", OpenSettings, None),
        KeyBinding::new("secondary-1", shell::ShowCalendar, on_main),
        KeyBinding::new("secondary-2", shell::ShowReminders, on_main),
        KeyBinding::new("secondary-alt-1", shell::ShowDay, on_main),
        KeyBinding::new("secondary-alt-2", shell::ShowWeek, on_main),
        KeyBinding::new("secondary-alt-3", shell::ShowMonth, on_main),
        KeyBinding::new("secondary-alt-4", shell::ShowYear, on_main),
        KeyBinding::new("secondary-f", shell::Search, on_main),
        KeyBinding::new("secondary-[", shell::PageBefore, on_main),
        KeyBinding::new("secondary-]", shell::PageAfter, on_main),
        KeyBinding::new("secondary-t", shell::GoToday, on_main),
        KeyBinding::new("secondary-b", shell::ToggleSidebar, on_main),
        KeyBinding::new("secondary-n", card::NewThing, on_main),
        KeyBinding::new("secondary-z", card::UndoTick, on_main),
        KeyBinding::new("secondary-shift-z", card::RedoTick, on_main),
        KeyBinding::new("escape", Escape, on_main),
        KeyBinding::new("left", shell::DayBefore, on_main),
        KeyBinding::new("right", shell::DayAfter, on_main),
        KeyBinding::new("up", shell::WeekBefore, on_main),
        KeyBinding::new("down", shell::WeekAfter, on_main),
        KeyBinding::new("secondary-o", shell::OpenMain, on_card),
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
        Menu { name: t("File").into(), disabled: false, items: vec![MenuItem::action(t("New Event"), card::NewThing), MenuItem::separator(), MenuItem::action(t("New Calendar"), shell::NewCalendar), MenuItem::action(t("New Calendar Subscription…"), shell::NewSubscription), MenuItem::action(t("New List"), shell::NewList), MenuItem::separator(), MenuItem::action(t("Close Window"), CloseWindow)] },
        Menu {
            name: t("View").into(),
            disabled: false,
            items: [
                vec![MenuItem::action(t("Calendar"), shell::ShowCalendar), MenuItem::action(t("Reminders"), shell::ShowReminders), MenuItem::separator()],
                vec![MenuItem::action(t("Day"), shell::ShowDay), MenuItem::action(t("Week"), shell::ShowWeek)],
                vec![MenuItem::action(t("Month"), shell::ShowMonth), MenuItem::action(t("Year"), shell::ShowYear), MenuItem::separator()],
                vec![MenuItem::action(t("Today"), shell::GoToday), MenuItem::action(t("Search"), shell::Search), MenuItem::separator(), MenuItem::action(t("Sidebar"), shell::ToggleSidebar)],
            ]
            .into_iter()
            .flatten()
            .collect(),
        },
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
/// note gone), then quit. `TOKI_SHOT_FILM=<n>` takes so many, one every
/// `TOKI_SHOT_EVERY` milliseconds (20 unless it says), as `<file>-00.png`
/// and on, for a motion looked at frame by frame.
fn shoot_later(path: std::path::PathBuf, cx: &mut App) {
    let number = |name: &str, or: u64| std::env::var(name).ok().and_then(|w| w.parse::<u64>().ok()).unwrap_or(or);
    let (wait, film, every) = (number("TOKI_SHOT_WAIT", 900), number("TOKI_SHOT_FILM", 0), number("TOKI_SHOT_EVERY", 20));
    cx.spawn(async move |cx| {
        cx.background_executor().timer(std::time::Duration::from_millis(wait)).await;
        let frames: Vec<std::path::PathBuf> = if film == 0 {
            vec![path.clone()]
        } else {
            let stem = path.with_extension("");
            (0..film).map(|n| std::path::PathBuf::from(format!("{}-{n:02}.png", stem.display()))).collect()
        };
        for (n, frame) in frames.iter().enumerate() {
            if n > 0 {
                cx.background_executor().timer(std::time::Duration::from_millis(every)).await;
            }
            cx.update(|cx| {
                let model = toki::get(cx);
                let m = model.read(cx);
                // `TOKI_SHOT_OF=detail`: the details' window, the editor.
                let of = std::env::var("TOKI_SHOT_OF").unwrap_or_default();
                let detail = match of.as_str() {
                    "detail" => m.detail.as_ref().and_then(|d| d.window).map(Into::into),
                    // The list the details' calendar drops, in its window.
                    "sources" => m.detail.as_ref().and_then(|d| d.sources_window(cx)),
                    _ => None,
                };
                let main = m.main.window.map(Into::into).filter(|_| of == "main" || std::env::var_os("TOKI_MAIN").is_some() && of != "card" && of != "detail" && of != "sources");
                let shot = match detail.or(main).or(m.settings).or(m.window.map(Into::into)) {
                    Some(h) => h.update(cx, |_, w, _| sys::shoot_window(w, frame)).unwrap_or_else(|e| Err(e.to_string())),
                    None => Err("no window is open".into()),
                };
                if let Err(e) = shot {
                    eprintln!("toki: TOKI_SHOT: {e}");
                }
            });
        }
        cx.update(|cx| cx.quit());
    })
    .detach();
}

/// The menu bar item: a left click opens the calendar or puts it away, a
/// right click shows the menu.
fn install_item(model: &Entity<Toki>, cx: &mut App) {
    model.read(cx).name_menu();
    // Out of the menu bar where the person put it out; made all the same.
    sys::set_menu_bar_shown(model.read(cx).cfg.app.menu_bar);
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
            m.update(cx, |m, cx| m.open_main(cx));
        }
    });
    // A calendar file or address the system hands over, before the app has
    // begun too: it opens the app.
    let (hand, door) = futures::channel::mpsc::unbounded();
    app.on_open_urls(move |urls| {
        let _ = hand.unbounded_send(urls);
    });
    app.run(move |cx: &mut App| {
        gpui_component::init(cx);
        gpui_component::tooltip::set_label(|text, window, cx| widgets::tip(text, window, cx));
        sys::install_dock_icon();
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
        arrive::listen(door, &model, cx);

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
                    // `TOKI_MAIN=1`: the main window in the card's place.
                    None if std::env::var_os("TOKI_MAIN").is_some() => m.open_main(cx),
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
        // The main window, as an app with one opens; opened at login, Toki
        // starts in the menu bar alone (as Onyx does). Its first launch
        // asks for the calendar from there.
        // Either way the calendar is read once at launch: by the main
        // window as it opens, or so the card's first opening has its days.
        if sys::launched_at_login() {
            model.update(cx, |m, cx| m.read(true, cx));
        } else {
            model.update(cx, |m, cx| m.open_main(cx));
        }
        let mut ui = ui_state::UiState::load();
        if !ui.opened {
            ui.opened = true;
            ui.save();
        }
        // Once the bar has settled: the item in sight.
        cx.spawn(async move |cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(900)).await;
            sys::heal_menu_bar();
        })
        .detach();
    });
}
