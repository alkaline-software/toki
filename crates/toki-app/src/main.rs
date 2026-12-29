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
mod begun;
mod browser;
mod bubble;
mod card;
mod carry;
mod cities;
mod csd;
mod days;
mod detail;
mod edit;
mod faces;
mod fonts;
mod goto;
mod i18n;
mod info;
mod licenses;
mod look;
mod menu;
mod over;
mod pages;
mod panel;
mod print;
mod sample;
mod shell;
mod tasks;
mod views;
mod weather;
mod week;
// The studio's router, the same file in every product: not each asks all of it.
#[allow(dead_code)]
mod scroll;
mod repeating;
mod second;
mod settings;
mod share;
mod shown;
mod sight;
mod sources;
mod stand;
mod sys;
mod toki;
mod ui_state;
mod widgets;

use gpui::*;

use i18n::t;
use toki::{Escape, OpenSettings, Toki};
use toki_core::config::Config;

actions!(toki_app, [Quit, CloseWindow, Hide, HideOthers, ShowAll, Minimize, Zoom, ToggleFullScreen, About, CheckUpdates, ReleaseNotes, ReportProblem]);

/// A shortcut is named as the Mac has it and bound as `secondary-<key>`,
/// which gpui makes ⌘ on a Mac and Ctrl elsewhere.
fn key_bindings() -> Vec<KeyBinding> {
    use gpui_component::input;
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
        KeyBinding::new("secondary-left", card::MonthBefore, on_card),
        KeyBinding::new("secondary-right", card::MonthAfter, on_card),
        KeyBinding::new("secondary-1", card::CalendarTab, on_card),
        KeyBinding::new("secondary-2", card::RemindersTab, on_card),
        // The main window's keys for the two, on the card too.
        KeyBinding::new("secondary-alt-1", card::CalendarTab, on_card),
        KeyBinding::new("secondary-alt-2", card::RemindersTab, on_card),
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
        // After ⌘⌫, which is the menu's: it shows an action's first key.
        KeyBinding::new("backspace", detail::DeleteThing, Some(detail::CONTEXT)),
        KeyBinding::new("delete", detail::DeleteThing, Some(detail::CONTEXT)),
        KeyBinding::new("escape", Escape, Some(settings::SETTINGS_CONTEXT)),
        KeyBinding::new("secondary-,", OpenSettings, None),
        // The views' are Apple's Calendar's; the two sections have the keys
        // the views had.
        KeyBinding::new("secondary-1", shell::ShowDay, on_main),
        KeyBinding::new("secondary-2", shell::ShowWeek, on_main),
        KeyBinding::new("secondary-3", shell::ShowMonth, on_main),
        KeyBinding::new("secondary-4", shell::ShowYear, on_main),
        KeyBinding::new("secondary-alt-1", shell::ShowCalendar, on_main),
        KeyBinding::new("secondary-alt-2", shell::ShowReminders, on_main),
        KeyBinding::new("secondary-f", shell::Search, on_main),
        KeyBinding::new("secondary-left", shell::PageBefore, on_main),
        KeyBinding::new("secondary-right", shell::PageAfter, on_main),
        KeyBinding::new("secondary-[", shell::PageBefore, on_main),
        KeyBinding::new("secondary-]", shell::PageAfter, on_main),
        KeyBinding::new("secondary-t", shell::GoToday, on_main),
        KeyBinding::new("secondary-shift-t", shell::GoToDate, on_main),
        KeyBinding::new("secondary-b", shell::ToggleSidebar, on_main),
        KeyBinding::new("secondary-shift-n", shell::NewReminder, on_main),
        KeyBinding::new("secondary-p", shell::Print, on_main),
        KeyBinding::new("secondary-shift-i", shell::Import, on_main),
        KeyBinding::new("secondary-shift-e", shell::Export, on_main),
        KeyBinding::new("secondary-shift-e", shell::Export, Some(detail::CONTEXT)),
        KeyBinding::new("secondary-d", shell::Duplicate, on_main),
        KeyBinding::new("secondary-d", shell::Duplicate, on_card),
        KeyBinding::new("secondary-d", shell::Duplicate, Some(detail::CONTEXT)),
        KeyBinding::new("secondary-e", shell::EditOpen, on_main),
        KeyBinding::new("secondary-e", shell::EditOpen, on_card),
        KeyBinding::new("secondary-backspace", shell::DeleteOpen, on_main),
        KeyBinding::new("secondary-backspace", shell::DeleteOpen, on_card),
        KeyBinding::new("backspace", shell::DeleteOpen, on_main),
        KeyBinding::new("backspace", shell::DeleteOpen, on_card),
        KeyBinding::new("delete", shell::DeleteOpen, on_main),
        KeyBinding::new("delete", shell::DeleteOpen, on_card),
        // The same actions as a field's, which has them first.
        KeyBinding::new("secondary-c", input::Copy, on_main),
        KeyBinding::new("secondary-c", input::Copy, on_card),
        KeyBinding::new("secondary-c", input::Copy, Some(detail::CONTEXT)),
        KeyBinding::new("secondary-v", input::Paste, on_main),
        KeyBinding::new("secondary-v", input::Paste, on_card),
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
        keys.extend([KeyBinding::new("secondary-h", Hide, None), KeyBinding::new("secondary-alt-h", HideOthers, None), KeyBinding::new("secondary-m", Minimize, None), KeyBinding::new("ctrl-secondary-f", ToggleFullScreen, None)]);
    }
    keys
}

/// The menus at the screen's top, there while a window of Toki's is open and
/// it is in the Dock.
fn app_menus() -> Vec<Menu> {
    use gpui_component::input;
    let mac = cfg!(target_os = "macos");
    let mut app_items = vec![MenuItem::action(t("About Toki"), About)];
    // A store keeps its copy current itself.
    if !toki_core::update::from_store() {
        app_items.push(MenuItem::action(t("Check for Updates…"), CheckUpdates));
    }
    app_items.extend([MenuItem::separator(), MenuItem::action(t("Settings…"), OpenSettings), MenuItem::separator()]);
    if mac {
        app_items.extend([MenuItem::action(t("Hide Toki"), Hide), MenuItem::action(t("Hide Others"), HideOthers), MenuItem::action(t("Show All"), ShowAll), MenuItem::separator()]);
    }
    app_items.push(MenuItem::action(t("Quit Toki"), Quit));
    let menu = |name: &str, items: Vec<MenuItem>| Menu { name: name.to_string().into(), items, disabled: false };
    vec![
        menu("Toki", app_items),
        menu(
            t("File"),
            vec![
                MenuItem::action(t("New Event"), card::NewThing),
                MenuItem::action(t("New Reminder"), shell::NewReminder),
                MenuItem::separator(),
                MenuItem::action(t("New Calendar"), shell::NewCalendar),
                MenuItem::action(t("New Calendar Subscription…"), shell::NewSubscription),
                MenuItem::action(t("New List"), shell::NewList),
                MenuItem::separator(),
                MenuItem::action(t("Import…"), shell::Import),
                MenuItem::action(t("Export…"), shell::Export),
                MenuItem::action(t("Print…"), shell::Print),
                MenuItem::separator(),
                MenuItem::action(t("Close Window"), CloseWindow),
            ],
        ),
        menu(
            t("Edit"),
            vec![
                MenuItem::os_action(t("Undo"), input::Undo, OsAction::Undo),
                MenuItem::os_action(t("Redo"), input::Redo, OsAction::Redo),
                MenuItem::separator(),
                MenuItem::os_action(t("Cut"), input::Cut, OsAction::Cut),
                MenuItem::os_action(t("Copy"), input::Copy, OsAction::Copy),
                MenuItem::os_action(t("Paste"), input::Paste, OsAction::Paste),
                MenuItem::os_action(t("Select All"), input::SelectAll, OsAction::SelectAll),
                MenuItem::separator(),
                MenuItem::action(t("Edit Event"), shell::EditOpen),
                MenuItem::action(t("Duplicate"), shell::Duplicate),
                MenuItem::action(t("Delete"), shell::DeleteOpen),
                MenuItem::separator(),
                MenuItem::action(t("Search"), shell::Search),
            ],
        ),
        menu(
            t("View"),
            vec![
                MenuItem::action(t("Calendar"), shell::ShowCalendar),
                MenuItem::action(t("Reminders"), shell::ShowReminders),
                MenuItem::separator(),
                MenuItem::action(t("Day"), shell::ShowDay),
                MenuItem::action(t("Week"), shell::ShowWeek),
                MenuItem::action(t("Month"), shell::ShowMonth),
                MenuItem::action(t("Year"), shell::ShowYear),
                MenuItem::separator(),
                MenuItem::action(t("Today"), shell::GoToday),
                MenuItem::action(t("Go to Date…"), shell::GoToDate),
                MenuItem::action(t("Previous"), shell::PageBefore),
                MenuItem::action(t("Next"), shell::PageAfter),
                MenuItem::separator(),
                MenuItem::action(t("Sidebar"), shell::ToggleSidebar),
            ],
        ),
        menu(t("Window"), vec![MenuItem::action(t("Minimize"), Minimize), MenuItem::action(t("Zoom"), Zoom), MenuItem::action(t("Toggle Full Screen"), ToggleFullScreen), MenuItem::separator(), MenuItem::action(t("Open Toki"), shell::OpenMain)]),
        menu(t("Help"), vec![MenuItem::action(t("Release Notes"), ReleaseNotes), MenuItem::action(t("Report a Problem…"), ReportProblem)]),
    ]
}

/// The menus put in place, made again when the language changes, and the
/// Window and Help menus named to the system, which fills them in.
pub(crate) fn set_menus(cx: &mut App) {
    cx.set_menus(app_menus());
    sys::name_window_menu(t("Window"));
    sys::name_help_menu(t("Help"));
}

fn with_active_window(cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    let Some(w) = cx.active_window() else { return };
    cx.defer(move |cx| {
        w.update(cx, |_, window, _| f(window)).ok();
    });
}

/// Something asked of the main window from elsewhere: opened first where it
/// is not, and done once it has drawn.
fn in_main(cx: &mut App, f: impl FnOnce(&mut Toki, &mut Context<Toki>) + 'static) {
    let m = toki::get(cx);
    m.update(cx, |m, cx| {
        let there = m.main.window.is_some();
        m.open_main(cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(std::time::Duration::from_millis(if there { 0 } else { 350 })).await;
            let _ = this.update(cx, f);
        })
        .detach();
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
                    // The file browser's window.
                    "browser" => file_browser::browser(cx).and_then(|b| b.read(cx).window()),
                    _ => None,
                };
                let main = m.main.window.map(Into::into).filter(|_| of == "main" || std::env::var_os("TOKI_MAIN").is_some() && of != "card" && of != "detail" && of != "sources" && of != "browser");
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
    // A run a script drives leaves the person's clipboard alone.
    if std::env::var_os("TOKI_GO").is_some() {
        // SAFETY: nothing else has been started that reads the environment.
        unsafe { std::env::set_var("GPUI_OWN_PASTEBOARD", "1") };
    }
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
        // Before anything opens.
        if sys::behind() {
            cx.set_activation_policy(ActivationPolicy::Accessory);
            sys::hold_aside();
        }
        gpui_component::init(cx);
        gpui_component::tooltip::set_label(|text, window, cx| widgets::tip(text, window, cx));
        sys::install_dock_icon();
        sys::hover_only_in_sight();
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
        cx.on_action(|_: &Zoom, cx| with_active_window(cx, |w| w.zoom_window()));
        cx.on_action(|_: &ToggleFullScreen, cx| with_active_window(cx, |w| w.toggle_fullscreen()));
        cx.on_action(|_: &About, cx| toki::get(cx).update(cx, |m, cx| m.open_settings(Some("about"), cx)));
        cx.on_action(|_: &CheckUpdates, cx| toki::get(cx).update(cx, |m, cx| m.menu_pick("update", cx)));
        cx.on_action(|_: &ReleaseNotes, _| sys::open(&toki_core::update::release_page(toki_core::update::current_version())));
        cx.on_action(|_: &ReportProblem, _| sys::open(&format!("{}/issues", toki_core::update::repo_page())));
        // Heard here with the settings in front or no window open: the main
        // window hears its own first.
        cx.on_action(|_: &shell::OpenMain, cx| toki::get(cx).update(cx, |m, cx| m.open_main(cx)));
        cx.on_action(|_: &card::NewThing, cx| in_main(cx, |m, cx| m.main_new(false, None, cx)));
        cx.on_action(|_: &shell::NewReminder, cx| in_main(cx, |m, cx| m.main_new(true, None, cx)));
        cx.on_action(|_: &shell::Import, cx| toki::get(cx).update(cx, |m, cx| m.import(cx)));
        cx.on_action(|_: &Hide, cx| cx.hide());
        cx.on_action(|_: &HideOthers, cx| cx.hide_other_apps());
        cx.on_action(|_: &ShowAll, cx| cx.unhide_other_apps());
        cx.on_action(|_: &OpenSettings, cx| {
            let m = toki::get(cx);
            m.update(cx, |m, cx| m.open_settings(None, cx));
        });
        browser::take(&cfg.app.file_browser);
        browser::install(cx);
        cx.bind_keys(key_bindings());
        set_menus(cx);

        cx.on_app_quit(|cx| {
            // What is begun in an editor, as it is now.
            toki::get(cx).update(cx, |m, cx| m.write_begun(cx));
            ui_state::finish();
            async {}
        })
        .detach();

        // A window closed by any way (its button, ⌘W, Escape).
        cx.on_window_closed(|cx, id| {
            let m = toki::get(cx);
            if m.read(cx).settings.is_some_and(|h| h.window_id() == id) {
                m.update(cx, |m, cx| m.settings_closed(cx));
            }
            if m.read(cx).main.window.is_some_and(|h| h.window_id() == id) {
                m.update(cx, |m, cx| m.main_closed(cx));
            }
        })
        .detach();

        // A script's windows are drawn though they are covered, but for a look
        // at rest (`TOKI_STILL`), which this clock would be in.
        if sys::behind() && std::env::var_os("TOKI_STILL").is_none() {
            cx.spawn(async move |cx| loop {
                cx.background_executor().timer(std::time::Duration::from_millis(16)).await;
                let covered: Vec<sys::Unseen> = cx.update(|cx| cx.windows().into_iter().filter_map(|w| w.update(cx, |_, window, _| sys::unseen(window)).ok().flatten()).collect());
                for w in covered {
                    w.frame();
                }
            })
            .detach();
        }

        if probe {
            let clicks = go.as_deref().map_or(0, |g| g.split(';').filter(|s| *s == "click" && !sys::behind()).count());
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

#[cfg(test)]
mod tests {
    use super::{card, detail, key_bindings, shell};
    use gpui::Action;

    /// The Mac's Command, and what stands for it off one.
    const HELD: &str = if cfg!(target_os = "macos") { "cmd" } else { "ctrl" };

    /// The keys an action has in a window, in the order they are bound.
    fn keys(action: &dyn Action, window: &str) -> Vec<String> {
        let mine = |b: &gpui::KeyBinding| b.action().partial_eq(action) && b.predicate().is_some_and(|p| p.to_string() == window);
        key_bindings().iter().filter(|b| mine(b)).map(|b| b.keystrokes().iter().map(|k| k.unparse(gpui::OperatingSystem::Mac)).collect::<Vec<_>>().join(" ")).collect()
    }

    /// The views have the keys Apple's Calendar has them on, and no key is two
    /// things in a window.
    #[test]
    fn a_hand_from_apples_calendar_finds_its_keys() {
        let main = |a: &dyn Action| keys(a, shell::CONTEXT);
        assert_eq!([main(&shell::ShowDay), main(&shell::ShowWeek), main(&shell::ShowMonth), main(&shell::ShowYear)], ["1", "2", "3", "4"].map(|n| vec![format!("{HELD}-{n}")]));
        assert_eq!((main(&shell::PageBefore), main(&shell::PageAfter)), (["left", "["].map(|k| format!("{HELD}-{k}")).to_vec(), ["right", "]"].map(|k| format!("{HELD}-{k}")).to_vec()));
        let all = key_bindings();
        for (n, a) in all.iter().enumerate() {
            for b in &all[n + 1..] {
                let same = a.keystrokes().iter().map(|k| k.unparse(gpui::OperatingSystem::Mac)).eq(b.keystrokes().iter().map(|k| k.unparse(gpui::OperatingSystem::Mac))) && a.predicate().map(|p| p.to_string()) == b.predicate().map(|p| p.to_string());
                assert!(!same, "{:?} is {} and {}", a.keystrokes(), a.action().name(), b.action().name());
            }
        }
    }

    /// The Edit menu shows an action's first key, and takes it: Delete's is
    /// ⌘⌫, since a menu with a plain ⌫ would take it from every field.
    #[test]
    fn a_plain_delete_key_is_never_the_menus() {
        for keys in [keys(&shell::DeleteOpen, shell::CONTEXT), keys(&shell::DeleteOpen, card::CONTEXT), keys(&detail::DeleteThing, detail::CONTEXT)] {
            assert_eq!(keys, [format!("{HELD}-backspace"), "backspace".into(), "delete".into()]);
        }
    }
}
