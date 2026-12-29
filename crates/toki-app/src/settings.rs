//! The settings window (⌘,): a window of its own, as the Mac's own
//! settings are. The rail of sections at its left under the traffic
//! lights; at its right the chosen section's name in the window's top,
//! level with the traffic lights, over its groups, each a card of rows
//! with a name at the left and a control at the right.
//!
//! The window draws the app's `Toki` (`SettingsView` renders
//! `Toki::render_settings`), so every listener on it is its own and a
//! change shows in the calendar at once. Toki is in the Dock while it is
//! open. It is built from the crate `settings-panel`, as every product's is.
//! Every section fits the window as it opens; the page scrolls only for a
//! window made smaller, or for more calendars than most people have.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use settings_panel::{group, line, line_noted, passing, rail_ground, APART, CONTROL_H, CONTROL_W, FOOT, LEAST, NOTE_FOR, PAGE_X, RAIL_ROW, RAIL_W, SIZE, TOP_H};
use toki_core::agenda::{Access, Source};
use toki_core::config::{Config, GLASS};
use toki_core::update;

use crate::i18n::{phrase, t, tf, weave};
use crate::menu::Entry;
use crate::sys::store::Kind;
use crate::toki::{color, Escape, OpenSettings, Outcome, Toki};
use crate::widgets::{choice_pill, hover_layer, kanji, lit, mix, page_in, round_pill, small_pill, swallow_click, tip, wordmark, Press};

/// About's name in kanji, for a product with a Japanese name (`Some("絵巻")`);
/// a product with an English name has none.
pub(crate) const KANJI: Option<&str> = Some("時");
/// The product's site, for About's first pill, once it has one.
const SITE: Option<&str> = None;
/// How long the settings take to fade into a new language.
const LANG_FADE: Duration = Duration::from_millis(240);
/// Controls whose words change with their state, each in one width that
/// holds its longest words in every language, so a press that changes the
/// words moves no edge (`docs/design.md`, A press moves nothing).
const UPDATE_W: Pixels = px(224.);
const LANG_W: Pixels = px(128.);
const ACCESS_W: Pixels = px(224.);
/// Between a control and the round way back before it, which stands left of the controls' line.
const RESET_GAP: Pixels = px(8.);
/// What a choice takes beside a switch, so it begins on the controls' line.
const BESIDE_SWITCH: Pixels = px(290.);
/// The glass's slider, its share of 100 after it.
const GLASS_W: f32 = 290.;
pub const SETTINGS_CONTEXT: &str = "Settings";

/// The sections in the rail's order: key, name, icon. What every product has
/// is the same in all of them (`settings_panel::amiss`).
pub const SECTIONS: &[(&str, &str, &str)] = &[
    ("general", phrase("General"), "icons/settings.svg"),
    ("fonts", phrase("Fonts"), "icons/typography.svg"),
    ("calendar", phrase("Calendar"), "icons/calendar.svg"),
    ("accounts", phrase("Accounts"), "icons/at.svg"),
    ("about", phrase("About"), "icons/info.svg"),
];

/// A section by its key, the first when there is none of that name. The names
/// from before lead where their rows went: Files' are in General.
pub fn section_named(key: &str) -> &'static str {
    let key = match key {
        "font" => "fonts",
        "calendars" => "accounts",
        _ => key,
    };
    SECTIONS.iter().find(|(k, _, _)| *k == key).map_or(SECTIONS[0].0, |(k, _, _)| k)
}

/// The settings window's root: `Toki`'s settings, drawn in a
/// window.
pub struct SettingsView {
    toki: WeakEntity<Toki>,
    focus: FocusHandle,
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let focus = self.focus.clone();
        match self.toki.upgrade() {
            Some(s) => s.update(cx, |s, cx| s.render_settings(focus, window, cx)),
            None => div().into_any_element(),
        }
    }
}

/// Show the settings: the window comes forward, or opens, centered as a
/// Mac's settings window opens. Toki is in the Dock while it is open.
pub fn open(toki: WeakEntity<Toki>, cx: &mut App) {
    let Some(m) = toki.upgrade() else { return };
    // In the Dock before the window opens, so it opens in front.
    crate::set_menus(cx);
    if let Some(handle) = m.read(cx).settings {
        if handle.update(cx, |_, window, _| window.activate_window()).is_ok() {
            cx.activate(true);
            return;
        }
    }
    // A new window: nothing in it is under the pointer yet.
    let bounds = Bounds::centered(None, SIZE, cx);
    let titlebar = if cfg!(target_os = "macos") {
        TitlebarOptions { title: Some(t("Settings").into()), appears_transparent: true, traffic_light_position: Some(point(px(17.), px(19.))) }
    } else {
        TitlebarOptions { title: Some(t("Settings").into()), appears_transparent: false, traffic_light_position: None }
    };
    let weak = toki.clone();
    let opened = cx.open_window_sync(
        WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: Some(titlebar),
            window_min_size: Some(LEAST),
            app_id: Some("Toki".into()),
            focus: true,
            // The top is the app's to drag by: left to AppKit, a press on
            // a control there moved the window.
            app_owns_titlebar_drag: true,
            ..Default::default()
        },
        move |window, cx| {
            window
                .observe_window_appearance(|window, cx| {
                    let appearance = Config::load().app.appearance;
                    crate::look::apply(&appearance, Some(window), cx);
                })
                .detach();
            crate::look::apply(&Config::load().app.appearance, Some(window), cx);
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            let view = cx.new(|cx| {
                if let Some(m) = weak.upgrade() {
                    cx.observe(&m, |_, _, cx| cx.notify()).detach();
                }
                // Each time the window comes in front: what the person may
                // have changed in System Settings meanwhile.
                let watched = weak.clone();
                cx.observe_window_activation(window, move |_, window, cx| {
                    if window.is_window_active() {
                        let _ = watched.update(cx, |m, cx| {
                            m.ask_at_login(cx);
                            m.read(true, cx);
                            cx.notify();
                        });
                    }
                })
                .detach();
                SettingsView { toki: weak.clone(), focus }
            });
            cx.new(|cx| gpui_component::Root::new(view, window, cx))
        },
    );
    match opened {
        Ok(handle) => {
            m.update(cx, |m, _| m.settings = Some(handle.into()));
            let _ = handle.update(cx, |_, window, cx| {
                let focus = window.focused(cx);
                m.update(cx, |m, _| m.settings_focus = focus);
            });
            let _ = handle.update(cx, |_, window, _| {
                if std::env::var_os("TOKI_GO").is_some() {
                    crate::sys::keep_on_top(window);
                }
                window.activate_window();
            });
            cx.activate(true);
        }
        Err(e) => eprintln!("toki: could not open the settings: {e}"),
    }
}

/// The lists the settings drop, by what each is of.
const LISTS: [&str; 4] = ["language", "second", ALERT, ALL_DAY_ALERT];
/// The alert new events begin with, and the one all day.
const ALERT: &str = "first-alert";
const ALL_DAY_ALERT: &str = "first-all-day-alert";

/// A calendar's pill's height on its account's card.
const PILL_H: f32 = 28.;
/// The account's column at the left of its row.
const ACCOUNT_W: f32 = 140.;

impl Toki {
    pub(crate) fn render_settings(&mut self, focus: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::widgets::drawing(window, cx);
        self.settings_scrollers.begin();
        self.settings_scrollers.name(&self.settings_scroll);
        self.menus.name(&LISTS, &self.settings_scrollers);
        if self.faces.open() {
            self.settings_scrollers.name_over(&self.faces.scroll);
        }
        let theme = cx.theme().clone();
        // The native window's ground is the page's, or it shows near white
        // under a dark page while the window is drawn or resized.
        if self.ground.get() != Some(theme.popover) {
            self.ground.set(Some(theme.popover));
            crate::sys::set_window_ground(window, theme.popover.to_rgb());
        }
        let lang_fade = self.lang_at.map(|at| crate::widgets::run(at, LANG_FADE)).filter(|(_, moving)| *moving).map(|(t, _)| t);
        let section = self.settings_section;
        // The name's field belongs to this window, so it is made here.
        self.name_field(window, cx);
        let rows = match section {
            "about" => self.about_rows(cx),
            "fonts" => self.font_rows(cx),
            "calendar" => self.calendar_rows(cx),
            "accounts" => self.account_rows(cx),
            _ => self.general_rows(cx),
        };
        let title = SECTIONS.iter().find(|(k, _, _)| *k == section).map(|(_, name, _)| t(name)).unwrap_or(t("General"));
        let list = self.render_font_list(window, cx);
        let aside = match section {
            "general" => Some(self.language_pill(cx)),
            "fonts" => self.fetch_all_pill(cx),
            // The accounts are the system's: Toki cannot add one or take one
            // away, so the way to where they are. The lists of reminders are in
            // the same accounts.
            "accounts" => (self.events_access == Access::Given || self.reminders_access == Access::Given).then(|| {
                small_pill("accounts", "icons/external-link.svg", t("Add or Manage Accounts…"), Press::Quiet, false, &theme)
                    .h(CONTROL_H)
                    // A press on it is not a drag of the window's top.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(|_, _, _| crate::sys::open("x-apple.systempreferences:com.apple.Internet-Accounts-Settings.extension"))
                    .into_any_element()
            }),
            _ => None,
        };
        let pick = Rc::new(|this: &mut Self, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Self>| this.settings_pick(what, id, window, cx));
        let close = Rc::new(|this: &mut Self, cx: &mut Context<Self>| {
            this.menus.close(cx);
            cx.notify();
        });
        let menu = if self.menus.drawn().is_some_and(|m| LISTS.contains(&m.what)) { self.menus.render(pick, close, cx) } else { None };
        div()
            .id("settings-window")
            .key_context(SETTINGS_CONTEXT)
            .track_focus(&focus)
            .size_full()
            .relative()
            .bg(theme.popover)
            .text_color(theme.foreground)
            .text_size(px(13.))
            // Escape puts away a list open here, and with none open closes
            // the window, as ⌘W does.
            .on_action(cx.listener(|this, _: &Escape, window, cx| {
                if this.faces.open() {
                    this.font_list_close(window, cx);
                } else if this.menus.open.is_some() {
                    this.menus.close(cx);
                    cx.notify();
                } else {
                    window.remove_window();
                }
            }))
            .on_action(cx.listener(|_, _: &crate::CloseWindow, window, _| window.remove_window()))
            .on_action(cx.listener(|_, _: &OpenSettings, window, _| window.activate_window()))
            .child(crate::scroll::router(&self.settings_scrollers, cx.entity_id()))
            .child(
                h_flex()
                    .size_full()
                    .items_stretch()
                    // A new language is faded into, rail and page alike, off
                    // the change's own clock: an animation keyed on it gave
                    // every element of the settings a new id, and the page's
                    // own coming played again under the fade (`docs/design.md`,
                    // A motion keeps no id).
                    .when_some(lang_fade, |d, t| d.opacity(t).child(crate::widgets::next_frame()))
                    .child(self.settings_rail(cx))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .child(drag_region(settings_panel::top(
                                page_in(format!("title-{section}"), h_flex().h(TOP_H).flex_shrink_0().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title)),
                                aside,
                                crate::csd::room(window, cx).1,
                            )))
                            .child({
                                v_flex()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(v_flex().id("settings-body").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.settings_scroll).px(PAGE_X).pt(px(2.)).pb(FOOT).child(page_in(format!("page-{section}"), v_flex().gap(APART).children(rows))))
                                    .vertical_scrollbar(&self.settings_scroll)
                            }),
                    ),
            )
            .children(menu)
            .children(list)
            // What could not be done, over the page's foot for its time.
            .children(self.render_notice_in("settings-notice", 420., &theme, cx).map(|d| div().absolute().bottom(px(16.)).left(RAIL_W).right_0().flex().justify_center().child(d)))
            .children(crate::csd::chrome(window, TOP_H / 2. - px(12.), |window, _| window.remove_window(), cx))
            .into_any_element()
    }

    /// The rail of sections, under the traffic lights: an icon and a name
    /// a section, the chosen one on a plate. A section with something
    /// waiting wears a dot in the accent. Its empty room drags the window.
    fn settings_rail(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let current = self.settings_section;
        let waiting = |key: &str| match key {
            "accounts" => self.events_access == Access::Unasked || self.reminders_access == Access::Unasked,
            "about" => self.update.found.is_some(),
            _ => false,
        };
        drag_region(v_flex().w(RAIL_W).h_full().flex_shrink_0().pt(TOP_H).px(px(10.)).gap(px(2.)).bg(rail_ground(&theme)).border_r_1().border_color(theme.border))
            .children(SECTIONS.iter().map(|(key, label, icon)| {
                let active = *key == current;
                let key: &'static str = key;
                let dot = match self.motion.amount(&format!("dot-{key}"), waiting(key), cx) {
                    Some(at) => Some(div().size(px(7.)).rounded_full().bg(theme.primary).opacity(at).child(crate::widgets::next_frame())),
                    None => waiting(key).then(|| div().size(px(7.)).rounded_full().bg(theme.primary)),
                };
                // The chosen one's plate and the pointer's are one ground,
                // which a press takes from the one to the other.
                let hover = format!("set-nav-{key}");
                let chosen = self.motion.amount(&format!("nav-{key}"), active, cx);
                let plate = chosen.unwrap_or(if active { 1. } else { 0. }).max(0.6 * lit(&hover));
                h_flex()
                    .id(SharedString::from(format!("settings-nav-{key}")))
                    .relative()
                    .h(RAIL_ROW)
                    .px(px(10.))
                    .gap(px(9.))
                    .items_center()
                    .rounded(px(8.))
                    .cursor_pointer()
                    .bg(theme.sidebar_accent.opacity(plate))
                    .child(hover_layer(hover))
                    .when(chosen.is_some(), |d| d.child(crate::widgets::next_frame()))
                    // A press on a section is not a drag of the window.
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if this.settings_section != key {
                            this.settings_section = key;
                            this.settings_scroll.set_offset(point(px(0.), px(0.)));
                            this.menus.close(cx);
                            this.faces.shut();
                            let mut ui = crate::ui_state::UiState::load();
                            ui.settings_section = Some(key.to_string());
                            ui.save();
                        }
                        cx.notify();
                    }))
                    .child(Icon::default().path(*icon).with_size(px(15.)).text_color(if active { theme.foreground } else { theme.muted_foreground }))
                    .child(div().flex_1().text_size(px(13.)).when(active, |d| d.font_weight(FontWeight::MEDIUM)).text_color(if active { theme.foreground } else { theme.sidebar_foreground }).child(t(label)))
                    .children(dot)
            }))
            .into_any_element()
    }

    /// The theme, the accent, and how much shows through the calendar.
    fn look_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let looks = div().w(CONTROL_W).child(self.motion.segmented(
            "appearance",
            vec![("system", "icons/device-desktop.svg", t("System").into()), ("light", "icons/sun.svg", t("Light").into()), ("dark", "icons/moon.svg", t("Dark").into())],
            match self.cfg.app.appearance.as_str() {
                "light" => "light",
                "dark" => "dark",
                _ => "system",
            },
            true,
            Rc::new(|this: &mut Self, key, window, cx| {
                this.cfg.app.appearance = key.to_string();
                let done = Config::edit(|c| c.app.appearance = key.to_string());
                this.kept(done);
                crate::look::apply(key, Some(window), cx);
                cx.notify();
            }),
            cx,
        ));
        let dark = theme.mode.is_dark();
        let chosen = crate::look::accent(&self.cfg.app.accent).key;
        // The first and the last at the ends of the controls' room, as a
        // choice of three has its own.
        let swatches = h_flex().w(CONTROL_W).justify_between().children(crate::look::offered().map(|a| {
            let key = a.key;
            let name = a.name;
            let color = Rgba::try_from(crate::look::accent_hex(key, dark)).map(Hsla::from).unwrap_or(theme.primary);
            div()
                .id(SharedString::from(format!("accent-{key}")))
                .size(px(22.))
                .rounded_full()
                .bg(color)
                .cursor_pointer()
                .flex()
                .items_center()
                .justify_center()
                // The chosen one is marked by a ring inside it, so every
                // disc is one size and the row's ends are its first and last.
                .when(key == chosen, |d| d.child(div().size(px(14.)).rounded_full().border_2().border_color(Rgba::try_from(crate::look::accent_ink(key, dark)).map(Hsla::from).unwrap_or(theme.background))))
                // Its name where the pointer rests, the row saying none.
                .managed_tooltip(move |window, cx| tip(t(name), window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.cfg.app.accent = key.to_string();
                    let done = Config::edit(|c| c.app.accent = key.to_string());
                    this.kept(done);
                    crate::look::install(key, cx);
                    let appearance = this.cfg.app.appearance.clone();
                    crate::look::apply(&appearance, Some(window), cx);
                    cx.notify();
                }))
        }));
        // How much shows through the calendar, which comes while this is
        // moved, and before it the way back to where it began.
        let at = self.cfg.app.glass.min(100);
        let set = |this: &mut Self, to: u8, keep: bool, cx: &mut Context<Self>| {
            this.cfg.app.glass = to;
            if keep {
                let done = Config::edit(|c| c.app.glass = to);
                this.kept(done);
            }
            this.show_look(cx);
            cx.notify();
        };
        let slider = self.motion.slider("glass", f32::from(at) / 100., GLASS_W, Rc::new(move |this: &mut Self, to, done, cx| set(this, (to * 100.).round() as u8, done, cx)), cx);
        let moved = at != GLASS;
        let reset = round_pill("glass-reset", "icons/rotate.svg", !moved, &theme).managed_tooltip(|window, cx| tip(t("Reset"), window, cx)).when(moved, |d| {
            d.on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                set(this, GLASS, true, cx);
            }))
        });
        let glass = h_flex()
            .gap(RESET_GAP)
            .items_center()
            .child(reset)
            .child(h_flex().w(CONTROL_W).items_center().justify_between().child(slider).child(div().text_size(px(12.5)).text_color(theme.muted_foreground).child(format!("{at}%"))));
        vec![line(t("Theme"), None, looks.into_any_element(), &theme), line(t("Accent"), None, swatches.into_any_element(), &theme), line(t("Frosted glass"), None, glass.into_any_element(), &theme)]
    }

    fn general_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        // A refusal from the system is a mark before the switch, its words
        // in the mark's tooltip: a line under the name would grow the row.
        let login = self.motion.switch("login", self.at_login, Rc::new(|this: &mut Self, on, _, cx| this.set_launch_at_login(on, cx)), cx);
        let refused = self.login_said.clone().and_then(|why| {
            let why = SharedString::from(why);
            let mark = div().id("login-refused").child(Icon::default().path("icons/triangle-alert.svg").with_size(px(15.)).text_color(theme.warning)).managed_tooltip(move |window, cx| tip(why.clone(), window, cx));
            passing("login-refused", mark, &self.login_said_at, NOTE_FOR, cx)
        });
        let login = h_flex().gap(px(10.)).items_center().children(refused).child(login).into_any_element();
        // The calendar under an item in the menu bar; out, Toki is its
        // window and its Dock icon.
        let bar = self.motion.switch("menu-bar", self.cfg.app.menu_bar, Rc::new(|this: &mut Self, on, _, cx| {
            this.edit(|c| c.app.menu_bar = on, false, cx);
            crate::sys::set_menu_bar_shown(on);
            if !on {
                this.close(cx);
            }
        }), cx);
        // The picture at the start of the controls and what is done with
        // it after; a press on the picture chooses one too.
        let said = self.avatar_said.clone().and_then(|why| {
            let why = SharedString::from(why);
            let mark = div().id("avatar-refused").child(Icon::default().path("icons/triangle-alert.svg").with_size(px(15.)).text_color(theme.warning)).managed_tooltip(move |window, cx| tip(why.clone(), window, cx));
            passing("avatar-refused", mark, &self.avatar_said_at, NOTE_FOR, cx)
        });
        let picture = h_flex()
            .w(CONTROL_W)
            .gap(px(8.))
            .items_center()
            .child(self.avatar(28., cx).id("settings-avatar").relative().cursor_pointer().opacity(1. - 0.15 * lit("set-avatar")).child(hover_layer("set-avatar")).on_click(cx.listener(|this, _, _, cx| this.pick_avatar(cx))))
            .child(small_pill("avatar-choose", "icons/image.svg", t("Choose…"), Press::Quiet, false, &theme).h(CONTROL_H).on_click(cx.listener(|this, _, _, cx| this.pick_avatar(cx))))
            .when(self.you.picture.is_some(), |d| d.child(small_pill("avatar-remove", "icons/trash.svg", t("Remove"), Press::Quiet, false, &theme).h(CONTROL_H).on_click(cx.listener(|this, _, _, cx| this.use_avatar(None, cx)))))
            .children(said)
            .into_any_element();
        let name = match self.name_input.clone() {
            Some(input) => settings_panel::field(&theme).child(gpui_component::input::Input::new(&input).appearance(false).bordered(false).px_0().text_size(px(13.))).into_any_element(),
            None => div().w(CONTROL_W).h(CONTROL_H).into_any_element(),
        };
        vec![
            group(Some(t("You").into()), None, vec![line(t("Picture"), None, picture, &theme), line(t("Name"), None, name, &theme)], &theme),
            group(Some(t("Appearance").into()), None, self.look_rows(cx), &theme),
            group(Some(t("App").into()), None, vec![line(t("Open at login"), None, login, &theme), line(t("Show in menu bar"), None, bar, &theme), self.browser_row(cx)], &theme),
        ]
    }

    /// What asks for a file, the studio's panel or the system's, and before
    /// it what puts the folders pinned in the one back as they came.
    fn browser_row(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let browser = div().w(CONTROL_W).child(self.motion.segmented(
            "file-browser",
            vec![("builtin", "icons/folder-open.svg", t("Built-in").into()), (crate::browser::SYSTEM, "icons/device-desktop.svg", t("The System's").into())],
            if self.cfg.app.file_browser == crate::browser::SYSTEM { crate::browser::SYSTEM } else { "builtin" },
            true,
            Rc::new(|this: &mut Self, key, _, cx| {
                crate::browser::take(key);
                this.edit(|c| c.app.file_browser = key.to_string(), false, cx)
            }),
            cx,
        ));
        let made = file_browser::places_made(cx);
        let places = round_pill("places-reset", "icons/rotate.svg", !made, &theme).managed_tooltip(|window, cx| tip(t("Reset Pinned Folders"), window, cx)).when(made, |d| {
            d.on_click(cx.listener(|_, _, window, cx| {
                swallow_click(window, cx);
                file_browser::places_reset(cx);
                cx.notify();
            }))
        });
        line(t("File browser"), None, h_flex().gap(RESET_GAP).items_center().child(places).child(browser).into_any_element(), &theme)
    }

    /// Where the system has not given a kind of thing, the one thing to do
    /// about it: ask, or go to where a refusal is taken back. One width in
    /// both, so an answer moves nothing.
    fn permit(kind: Kind, given: Access, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (icon, word) = match given {
            Access::Refused => ("icons/external-link.svg", t("Open System Settings")),
            _ => ("icons/shield.svg", t("Allow")),
        };
        choice_pill(SharedString::from(format!("allow-{kind:?}")), icon, word, Press::Primary, false, &theme)
            .w(ACCESS_W)
            .justify_center()
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.allow(kind, false, cx);
            }))
            .into_any_element()
    }

    /// How the calendar is shown: its week, its clock, and what stands beside
    /// its days.
    fn shown_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let week = div().w(CONTROL_W).child(self.motion.segmented(
            "week-start",
            vec![("system", "", t("System").into()), ("sunday", "", t("Sunday").into()), ("monday", "", t("Monday").into())],
            match self.cfg.calendar.week_start.as_str() {
                "sunday" => "sunday",
                "monday" => "monday",
                _ => "system",
            },
            true,
            Rc::new(|this: &mut Self, key, _, cx| this.edit(|c| c.calendar.week_start = key.to_string(), false, cx)),
            cx,
        ));
        let clock = div().w(CONTROL_W).child(self.motion.segmented(
            "clock",
            vec![("system", "", t("System").into()), ("12", "", t("12-hour").into()), ("24", "", t("24-hour").into())],
            match self.cfg.calendar.clock.as_str() {
                "12" => "12",
                "24" => "24",
                _ => "system",
            },
            true,
            Rc::new(|this: &mut Self, key, _, cx| this.choose_clock(key, cx)),
            cx,
        ));
        let numbers = self.motion.switch("week-numbers", self.cfg.calendar.week_numbers, Rc::new(|this: &mut Self, on, _, cx| this.edit(|c| c.calendar.week_numbers = on, false, cx)), cx);
        // The weather's units: the system's, or one of the three ways
        // forecasts are told, beside whether it is shown.
        let units_key = match self.cfg.calendar.units.as_deref() {
            Some("metric") => "metric",
            Some("us") => "us",
            Some("uk") => "uk",
            _ => "system",
        };
        let weather_on = self.cfg.calendar.weather.unwrap_or(true);
        let units = div().w(BESIDE_SWITCH).child(self.motion.segmented(
            "units",
            vec![("system", "", t("System").into()), ("metric", "", t("Metric").into()), ("us", "", t("US").into()), ("uk", "", t("UK").into())],
            units_key,
            true,
            Rc::new(|this: &mut Self, key, _, cx| this.edit(|c| c.calendar.units = Some(key.to_string()), false, cx)),
            cx,
        ));
        let weather = self.motion.switch("weather", weather_on, Rc::new(|this: &mut Self, on, _, cx| this.edit(|c| c.calendar.weather = Some(on), false, cx)), cx);
        // The second calendar: which, on a pill that drops the list of them
        // (pale while none is shown), and its switch.
        let second_on = self.lunar();
        let second = crate::second::Second::of(self.cfg.calendar.second.as_deref().unwrap_or("chinese"));
        let second_pill = settings_panel::pick(None, second.name(), if second_on { lit("set-second") } else { 0. }, &theme).id("second-pill").w(BESIDE_SWITCH).child(crate::widgets::anchor(&self.anchors, "second-pill")).when(second_on, |d| {
            d.cursor_pointer().child(hover_layer("set-second")).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                let entries = crate::second::Second::ALL.iter().map(|s| Entry::Choice { id: s.key().into(), icon: "icons/calendar.svg", label: s.name().into(), picture: false, chosen: *s == second }).collect();
                match this.anchors.borrow().get("second-pill").copied() {
                    Some(b) => this.menus.show_under("second", b, entries),
                    None => this.menus.show("second", ev.position(), entries),
                }
                cx.notify();
            }))
        });
        let lunar = self.motion.switch("lunar", self.lunar(), Rc::new(|this: &mut Self, on, _, cx| this.edit(|c| c.calendar.lunar = Some(on), false, cx)), cx);
        let beside = |choice: AnyElement, on: bool, switch: AnyElement| h_flex().gap(px(10.)).items_center().child(crate::widgets::dimmed(choice, !on)).child(switch).into_any_element();
        vec![
            line(t("Week starts on"), None, week.into_any_element(), &theme),
            line(t("Time format"), None, clock.into_any_element(), &theme),
            line(t("Week numbers"), None, numbers, &theme),
            line(t("Second calendar"), None, beside(second_pill.into_any_element(), second_on, lunar), &theme),
            line(t("Weather"), None, beside(units.into_any_element(), weather_on, weather), &theme),
        ]
    }

    /// How the calendar is shown, and what a new event begins with.
    fn calendar_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let first = self.first_alerts();
        let new = vec![
            line(t("Alert"), None, self.alert_pill(ALERT, first.timed, cx), &theme),
            line(t("All-day alert"), None, self.alert_pill(ALL_DAY_ALERT, first.all_day, cx), &theme),
        ];
        vec![group(None, None, self.shown_rows(cx), &theme), group(Some(t("New events").into()), None, new, &theme)]
    }

    /// The alert a new event begins with, on a pill that drops the choices the
    /// editor has.
    fn alert_pill(&self, what: &'static str, alert: Option<i32>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let all_day = what == ALL_DAY_ALERT;
        settings_panel::pick(None, crate::edit::alert_name(alert, all_day), lit(what), &theme)
            .id(what)
            .w(CONTROL_W)
            .cursor_pointer()
            .child(crate::widgets::anchor(&self.anchors, what))
            .child(hover_layer(what))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                let entries = crate::edit::alert_choices(alert, all_day, false);
                match this.anchors.borrow().get(what).copied() {
                    Some(b) => this.menus.show_under(what, b, entries),
                    None => this.menus.show(what, ev.position(), entries),
                }
                cx.notify();
            }))
            .into_any_element()
    }

    /// Which calendars and which lists of reminders are shown, or where the
    /// system has to be asked first, the way to. Each account on a row of its
    /// own, in the sidebar's order: the account's sign, its name and how many
    /// of its own are shown, then its calendars, each a pill filled with its
    /// color while it is shown.
    fn account_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let (calendars, lists) = (self.calendars.clone(), self.lists.clone());
        let mut kind = |kind: Kind, name: &'static str, given: Access, all: Vec<Source>| {
            if given != Access::Given {
                return group(None, None, vec![line(t(name), None, Self::permit(kind, given, cx), &theme)], &theme);
            }
            let hidden = if kind == Kind::Events { &self.cfg.calendar.hidden_calendars } else { &self.cfg.calendar.hidden_lists };
            let mut accounts: Vec<(String, Vec<&Source>)> = Vec::new();
            for s in &all {
                match accounts.iter_mut().find(|(a, _)| *a == s.account) {
                    Some((_, list)) => list.push(s),
                    None => accounts.push((s.account.clone(), vec![s])),
                }
            }
            let rows = accounts.into_iter().map(|(account, list)| {
                let shown = list.iter().filter(|s| !hidden.contains(&s.id)).count();
                let sign = if list.iter().all(|s| s.subscribed) {
                    "icons/rss.svg"
                } else if account.eq_ignore_ascii_case("icloud") {
                    "icons/cloud.svg"
                } else if list.iter().all(|s| s.fixed || !s.writable) && list.iter().all(|s| s.url.is_none()) && !list.iter().any(|s| s.can_share) {
                    "icons/calendar.svg"
                } else {
                    "icons/at.svg"
                };
                // The account at the left on one line, its sign, its name and
                // how many of its own are shown; its calendars at the right as
                // pills, as many to a line as fit.
                let side = h_flex()
                    .w(px(ACCOUNT_W))
                    .flex_shrink_0()
                    .gap(px(6.))
                    .items_center()
                    .text_color(theme.muted_foreground)
                    .child(Icon::default().path(sign).with_size(px(14.)).flex_shrink_0())
                    .child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(account.clone()))
                    .child(div().flex_shrink_0().text_size(px(11.5)).child(format!("{shown}/{}", list.len())));
                let pills: Vec<AnyElement> = list.iter().map(|s| self.source_tick(kind, s, cx)).collect();
                settings_panel::row()
                    .child(side)
                    .child(h_flex().flex_1().min_w_0().flex_wrap().gap(px(8.)).children(pills))
                    .into_any_element()
            });
            group(Some(t(name).into()), None, rows.collect(), &theme)
        };
        vec![
            kind(Kind::Events, phrase("Calendars"), self.events_access, calendars),
            kind(Kind::Reminders, phrase("Reminders"), self.reminders_access, lists),
        ]
    }

    /// A calendar on its account's card, a pill a press shows it or hides
    /// with: shown, filled with its color, its dot and name in the ink that
    /// reads on it; hidden, edged in its color on the page's ground, its
    /// dot its color and its name quiet. The fill, the edge and the inks
    /// turn together.
    fn source_tick(&self, kind: Kind, s: &Source, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let hidden = if kind == Kind::Events { &self.cfg.calendar.hidden_calendars } else { &self.cfg.calendar.hidden_lists };
        let on = !hidden.contains(&s.id);
        let ink = crate::card::seen(color(s), &theme);
        let over = crate::card::on_color(ink);
        let filled = self.motion.amount(&format!("shown-{}", s.id), on, cx);
        let at = filled.unwrap_or(if on { 1. } else { 0. });
        let id = s.id.clone();
        let hover = format!("set-source-{}", s.id);
        h_flex()
            .id(ElementId::Name(format!("source-{}", s.id).into()))
            .relative()
            .max_w_full()
            .h(px(PILL_H))
            .pl(px(10.))
            .pr(px(13.))
            .gap(px(7.))
            .items_center()
            .rounded(px(PILL_H / 2.))
            .border(px(1.5))
            .border_color(mix(ink.opacity(0.55), ink, at))
            .bg(mix(theme.background, ink, at))
            .cursor_pointer()
            .child(div().absolute().inset_0().rounded(px(PILL_H / 2.)).bg(theme.foreground.opacity(0.07 * lit(&hover))))
            .child(hover_layer(hover))
            .on_click(cx.listener(move |this, _, _, cx| {
                let id = id.clone();
                this.edit(
                    move |c| {
                        let hidden = if kind == Kind::Events { &mut c.calendar.hidden_calendars } else { &mut c.calendar.hidden_lists };
                        match hidden.iter().position(|h| *h == id) {
                            Some(at) => {
                                hidden.remove(at);
                            }
                            None => hidden.push(id.clone()),
                        }
                    },
                    true,
                    cx,
                );
            }))
            .child(div().relative().flex_shrink_0().size(px(8.)).rounded_full().bg(mix(ink, over, at)))
            .child(div().relative().min_w_0().truncate().text_size(px(13.)).text_color(mix(theme.muted_foreground, over, at)).child(s.title.clone()))
            .when(filled.is_some(), |d| d.child(crate::widgets::next_frame()))
            .into_any_element()
    }

    /// About, the same in every product: the title card, set as a film's
    /// first one is, the pills to the source and the notes, and the updates.
    fn about_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let studio_lit = lit("set-studio");
        let studio = div()
            .id("studio-link")
            .relative()
            .cursor_pointer()
            .text_color(mix(theme.foreground, theme.link, studio_lit))
            .text_decoration_1()
            .text_decoration_color(mix(theme.foreground.opacity(0.35), theme.link, studio_lit))
            .child(hover_layer("set-studio"))
            .on_click(|_, _, _| crate::sys::open("https://github.com/alkaline-software"))
            .child("Alkaline Software")
            .into_any_element();
        let title = v_flex()
            .w_full()
            .items_center()
            .pt(px(30.))
            .pb(px(28.))
            .child(weave(&t("{studio} presents"), vec![("studio", studio)], h_flex().text_size(px(14.)).text_color(theme.muted_foreground).gap(px(0.))))
            // The icon and the name open the source, as the GitHub pill does.
            .child(div().id("about-icon").relative().mt(px(18.)).cursor_pointer().opacity(1. - 0.18 * lit("set-about-icon")).on_click(|_, _, _| crate::sys::open(&update::repo_page())).child(hover_layer("set-about-icon")).child(img("icon/icon-512.png").size(px(88.))))
            .child(h_flex().id("about-name").relative().mt(px(6.)).items_center().cursor_pointer().opacity(1. - 0.18 * lit("set-about-name")).on_click(|_, _, _| crate::sys::open(&update::repo_page())).child(hover_layer("set-about-name")).child(wordmark("Toki", 42., theme.link, cx)).when_some(KANJI, |d, k| d.child(kanji(k, 42., theme.primary, cx))))
            .child(div().mt(px(4.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(tf("Version {version}", &[("version", &update::current_version())])));
        let pills = h_flex()
            .w_full()
            .justify_center()
            .pt(px(4.))
            .gap(px(8.))
            .when_some(SITE, |d, url| d.child(small_pill("about-site", "icons/globe.svg", t("Website"), Press::Quiet, false, &theme).h(px(28.)).on_click(move |_, _, _| crate::sys::open(url))))
            .child(small_pill("about-source", "icons/github.svg", "GitHub", Press::Quiet, false, &theme).h(px(28.)).on_click(|_, _, _| crate::sys::open(&update::repo_page())))
            .child(small_pill("about-notes", "icons/file-text.svg", t("Release Notes"), Press::Quiet, false, &theme).h(px(28.)).on_click(|_, _, _| crate::sys::open(&update::release_page(update::current_version()))))
            .child(small_pill("about-licenses", "icons/book-open.svg", t("Licenses"), Press::Quiet, false, &theme).h(px(28.)).on_click(|_, _, _| crate::licenses::show()));
        // The button's words are where the update stands: "Check for
        // updates", then "Update to x" once a newer version waits, in one
        // width. What a check or an install found stands beside the row's
        // name, in room the row has in every state, and goes after
        // `NOTE_FOR`; a download's progress stays while it runs.
        let u = &self.update;
        let (said, why): (Option<String>, Option<String>) = if u.installing {
            (Some(match u.progress {
                Some(p) => tf("Downloading… {percent}%", &[("percent", &p)]),
                None => t("Installing… Toki restarts by itself.").to_string(),
            }), None)
        } else {
            match &u.outcome {
                Some(Outcome::InstallFailed(e)) => (Some(e.clone()), None),
                Some(Outcome::CheckFailed(why)) => (Some(t("Could not reach GitHub.").to_string()), Some(why.clone())),
                Some(Outcome::UpToDate) => (Some(t("Up to date.").to_string()), None),
                None => (None, None),
            }
        };
        let note: Option<AnyElement> = match (said, u.found.clone()) {
            // Cut to the room there is; the tooltip has its whole words, or
            // a failed check's reason.
            (Some(w), _) => {
                let whole = SharedString::from(why.unwrap_or_else(|| w.clone()));
                Some(div().id("update-said").min_w_0().truncate().managed_tooltip(move |window, cx| tip(whole.clone(), window, cx)).child(w).into_any_element())
            }
            (None, Some(v)) => {
                let (ink, notes_lit) = (theme.muted_foreground, lit("set-update-notes"));
                Some(
                    div()
                        .id("update-notes")
                        .relative()
                        .flex_shrink_0()
                        .cursor_pointer()
                        .text_color(mix(ink, theme.link, notes_lit))
                        .text_decoration_1()
                        .text_decoration_color(mix(ink.opacity(0.6), theme.link, notes_lit))
                        .child(hover_layer("set-update-notes"))
                        .on_click(move |_, _, _| crate::sys::open(&update::release_page(&v)))
                        .child(t("Release notes"))
                        .into_any_element(),
                )
            }
            (None, None) => None,
        };
        let note = match note {
            Some(n) if u.installing => Some(n),
            Some(n) => passing("update-note", n, &u.said, NOTE_FOR, cx),
            None => None,
        };
        let button = if u.installing {
            choice_pill("update", "icons/download.svg", t("Updating…"), Press::Quiet, true, &theme).w(UPDATE_W).justify_center().into_any_element()
        } else if let Some(v) = &u.found {
            choice_pill("update", "icons/download.svg", tf("Update to {version}", &[("version", v)]), Press::Primary, false, &theme).w(UPDATE_W).justify_center().on_click(cx.listener(|this, _, _, cx| this.install_update(cx))).into_any_element()
        } else {
            let checking = u.checking;
            choice_pill("update", "icons/refresh.svg", if checking { t("Checking…") } else { t("Check for updates") }, Press::Quiet, checking, &theme)
                .w(UPDATE_W)
                .justify_center()
                .when(!checking, |d| d.on_click(cx.listener(|this, _, _, cx| this.check_updates(true, cx))))
                .into_any_element()
        };
        let check = self.motion.switch(
            "check-updates",
            self.cfg.app.check_updates,
            Rc::new(|this: &mut Self, on, _, cx| {
                this.cfg.app.check_updates = on;
                let done = Config::edit(|c| c.app.check_updates = on);
                this.kept(done);
                cx.notify();
            }),
            cx,
        );
        let mut rows = vec![group(None, None, vec![title.into_any_element()], &theme), pills.into_any_element()];
        if !update::from_store() {
            rows.push(div().w_full().pt(px(12.)).child(group(None, None, vec![line_noted(t("Updates"), note, button, &theme), line(t("Check automatically"), None, check, &theme)], &theme)).into_any_element());
        }
        rows
    }

    /// The window's language, at the right of Appearance's name: the
    /// system's, or a language by its flag and letters, in a list that
    /// drops down.
    fn language_pill(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let chosen = crate::i18n::chosen(&self.cfg.app.language);
        let (icon, label, picture) = match crate::i18n::CHOICES.iter().find(|(c, _, _)| *c == chosen) {
            Some((_, flag, letters)) => (*flag, letters.to_string(), true),
            None => ("icons/globe.svg", t("System").to_string(), false),
        };
        let mark = if picture { img(icon).w(px(17.)).h(px(12.)).flex_shrink_0().into_any_element() } else { Icon::default().path(icon).with_size(px(14.)).text_color(theme.muted_foreground).into_any_element() };
        // One width for every language it can name: a pick from its list
        // changes its words and moves none of its edges.
        settings_panel::pick(Some(mark), label, lit("set-language"), &theme)
            .id("language-pill")
            .w(LANG_W)
            .cursor_pointer()
            .child(hover_layer("set-language"))
            // A press on it is not a drag of the window's top.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(crate::widgets::anchor(&self.anchors, "language-pill"))
            .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                let chosen = crate::i18n::chosen(&this.cfg.app.language);
                let mut entries = vec![Entry::Choice { id: "system".into(), icon: "icons/globe.svg", label: t("System").into(), picture: false, chosen: chosen == "system" }, Entry::Rule];
                entries.extend(crate::i18n::CHOICES.iter().map(|(code, flag, letters)| Entry::Choice { id: (*code).into(), icon: flag, label: (*letters).into(), picture: true, chosen: chosen == *code }));
                match this.anchors.borrow().get("language-pill").copied() {
                    Some(b) => this.menus.show_under("language", b, entries),
                    None => this.menus.show("language", ev.position(), entries),
                }
                cx.notify();
            }))
            .into_any_element()
    }

    fn settings_pick(&mut self, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if what == "second" {
            let key = id.to_string();
            self.edit(|c| c.calendar.second = Some(key.clone()), false, cx);
            self.arrange();
        }
        if what == ALERT || what == ALL_DAY_ALERT {
            let alert: Option<i32> = id.parse().ok();
            self.edit(move |c| *(if what == ALERT { &mut c.calendar.alert } else { &mut c.calendar.all_day_alert }) = alert, false, cx);
        }
        if what == "language" {
            let code = id.to_string();
            self.cfg.app.language = code.clone();
            let done = Config::edit(|c| c.app.language = code.clone());
            self.kept(done);
            // On a Mac the app's own `AppleLanguages` is the setting, which
            // System Settings writes too.
            crate::sys::set_own_language(if code == "system" { None } else { crate::i18n::LANGS.iter().find(|(c, _, _)| *c == code).map(|(_, _, bundle)| *bundle).or(Some("en")) });
            crate::i18n::set(&code);
            crate::sys::forget_dates();
            crate::set_menus(cx);
            self.name_menu();
            self.arrange();
            self.lang_at = Some(Instant::now());
            let _ = window;
        }
        self.menus.close(cx);
        cx.refresh_windows();
        cx.notify();
    }
}

/// The window's top and the rail's empty room drag the window: a drag
/// that began there. One begun on a control in them, which keeps its press
/// to itself, moves nothing.
fn drag_region(el: Div) -> Div {
    thread_local! {
        static HELD: Cell<bool> = const { Cell::new(false) };
    }
    el.on_mouse_down(MouseButton::Left, |ev, window, _| {
        HELD.set(true);
        if ev.click_count == 2 {
            window.titlebar_double_click();
        }
    })
    .on_mouse_move(|ev, window, _| {
        if ev.pressed_button != Some(MouseButton::Left) {
            HELD.set(false);
        } else if HELD.take() {
            window.start_window_move();
        }
    })
    .on_mouse_up(MouseButton::Left, |_, _, _| HELD.set(false))
}

#[cfg(test)]
mod tests {
    use super::{section_named, SECTIONS};

    /// The sections every product has are named, drawn and ordered as in the others.
    #[test]
    fn the_sections_are_the_studios() {
        assert_eq!(settings_panel::amiss(SECTIONS), Vec::<String>::new());
    }

    /// A name kept from before leads to where its rows are.
    #[test]
    fn an_old_name_leads_somewhere() {
        for (old, now) in [("font", "fonts"), ("calendars", "accounts"), ("files", "general"), ("about", "about")] {
            assert_eq!(section_named(old), now);
        }
    }
}
