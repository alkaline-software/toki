//! The settings window (⌘,): a window of its own, as the Mac's own
//! settings are. The rail of sections at its left under the traffic
//! lights; at its right the chosen section's name in the window's top,
//! level with the traffic lights, over its groups, each a card of rows
//! with a name at the left and a control at the right.
//!
//! The window draws the app's `Toki` (`SettingsView` renders
//! `Toki::render_settings`), so every listener on it is its own and a
//! change shows in the calendar at once. Toki is in the Dock while it is
//! open. Every section fits the window as it opens; the page scrolls only
//! for a window made smaller, or for more calendars than most people have.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use toki_core::agenda::{Access, Source};
use toki_core::config::{Config, GLASS};
use toki_core::update;

use crate::i18n::{phrase, t, tf, weave};
use crate::menu::Entry;
use crate::sys::store::Kind;
use crate::toki::{color, Escape, OpenSettings, Outcome, Toki};
use crate::widgets::{Lights as _, choice_pill, hover_layer, kanji, lit, mix, page_in, small_pill, swallow_click, tip, wordmark, Press};

/// The window's size as it opens, and the least it is dragged to. It is
/// never narrower than it opens: the rows are laid out for that width,
/// and narrower, names broke mid-word. Shorter, the page scrolls.
pub const SETTINGS_W: Pixels = px(860.);
pub const SETTINGS_H: Pixels = px(600.);
/// About's name in kanji, for a product with a Japanese name (`Some("絵巻")`);
/// a product with an English name has none.
pub(crate) const KANJI: Option<&str> = Some("時");
/// The product's site, for About's first pill, once it has one.
const SITE: Option<&str> = None;
const SETTINGS_MIN: Size<Pixels> = Size { width: SETTINGS_W, height: px(460.) };
const RAIL_W: Pixels = px(190.);
/// How long the settings take to fade into a new language.
const LANG_FADE: Duration = Duration::from_millis(240);
const PAGE_X: Pixels = px(36.);
/// The window's top, clear for the traffic lights and dragged by.
const TOP_H: Pixels = px(52.);
/// What the widest controls at a row's right take, so those on a page
/// start and end together.
const CONTROL_W: Pixels = px(336.);
const CONTROL_H: Pixels = px(28.);
/// Controls whose words change with their state, each in one width that
/// holds its longest words in every language, so a press that changes the
/// words moves no edge (`docs/design.md`, A press moves nothing).
const UPDATE_W: Pixels = px(224.);
const LANG_W: Pixels = px(128.);
const ACCESS_W: Pixels = px(224.);
const CARD_R: Pixels = px(12.);
/// How long a note a press leaves stands before it goes, and how long it
/// takes to come and to go (`passing`).
pub const NOTE_FOR: Duration = Duration::from_secs(6);
const NOTE_FADE: Duration = Duration::from_millis(400);
pub const SETTINGS_CONTEXT: &str = "Settings";

/// The sections in the rail's order: key, name, icon. About is last.
pub const SECTIONS: &[(&str, &str, &str)] = &[
    ("general", phrase("General"), "icons/settings.svg"),
    ("font", phrase("Font"), "icons/a-large-small.svg"),
    ("calendars", phrase("Calendars"), "icons/calendar.svg"),
    ("files", phrase("Files"), "icons/folder-open.svg"),
    ("about", phrase("About"), "icons/info.svg"),
];

/// A section by its key, the first when there is none of that name.
pub fn section_named(key: &str) -> &'static str {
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
    let bounds = Bounds::centered(None, size(SETTINGS_W, SETTINGS_H), cx);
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
            window_min_size: Some(SETTINGS_MIN),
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

/// A group of the settings: its name over it, what belongs to the whole
/// group at the name's right, and its rows on one card.
pub(crate) fn group(title: Option<SharedString>, aside: Option<AnyElement>, rows: Vec<AnyElement>, theme: &gpui_component::Theme) -> AnyElement {
    let head = (title.is_some() || aside.is_some()).then(|| {
        h_flex()
            .min_h(px(20.))
            // In line with the rows' names and controls under it.
            .px(px(14.))
            .gap(px(12.))
            .items_center()
            .justify_between()
            .child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).children(title))
            .children(aside)
    });
    v_flex().gap(px(6.)).children(head).child(card(rows, theme)).into_any_element()
}

/// A calendar's pill's height on its account's card.
const PILL_H: f32 = 30.;
/// The account's column at the left of its card.
const ACCOUNT_W: f32 = 120.;

/// The ground of a group: a card a shade off the page, with a hairline
/// between its rows. A row that paints its own ground rounds it where it
/// meets the card's corners, by the card's radius less its border: a clip
/// in gpui is a rectangle.
fn card(rows: Vec<AnyElement>, theme: &gpui_component::Theme) -> Div {
    v_flex().w_full().rounded(CARD_R).border_1().border_color(theme.border).bg(card_ground(theme)).children(rows.into_iter().enumerate().map(|(i, row)| div().when(i > 0, |d| d.border_t_1().border_color(theme.border)).child(row)))
}

/// A card's ground: the muted shade thinned in the light appearance, the
/// sidebar's in the dark.
fn card_ground(theme: &gpui_component::Theme) -> Hsla {
    if theme.mode.is_dark() { theme.sidebar } else { theme.muted.opacity(0.4) }
}

/// A row of a card: its name, under it a line only where the name does
/// not say it all, and its control at the right. Every row is made here,
/// never laid out by hand.
pub(crate) fn line(title: SharedString, detail: Option<SharedString>, control: AnyElement, theme: &gpui_component::Theme) -> AnyElement {
    h_flex()
        .min_h(px(46.))
        .px(px(14.))
        .py(px(8.))
        .gap(px(16.))
        .items_center()
        .child(v_flex().flex_1().min_w_0().gap(px(1.)).child(div().text_size(px(13.)).child(title)).children(detail.map(|d| div().text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).child(d))))
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}

/// A row whose name has a note beside it, on the name's own line, in room
/// the row has in every state: the row is one height with the note or
/// without it. A line that came under the name after a press grew the row
/// and moved the card under it (`docs/design.md`, A press moves nothing).
fn line_noted(title: SharedString, note: Option<AnyElement>, control: AnyElement, theme: &gpui_component::Theme) -> AnyElement {
    h_flex()
        .min_h(px(46.))
        .px(px(14.))
        .py(px(8.))
        .gap(px(16.))
        .items_center()
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(10.))
                .items_baseline()
                .child(div().flex_shrink_0().text_size(px(13.)).child(title))
                .children(note.map(|n| div().min_w_0().flex().text_size(px(11.5)).text_color(theme.muted_foreground).child(n))),
        )
        .child(div().flex_shrink_0().child(control))
        .into_any_element()
}

/// Where a note a press left is in its time (`passing`): not drawn yet,
/// drawn since an instant, or fading out since one. `New` again at each
/// new saying.
#[derive(Clone, Copy, Default)]
pub(crate) enum Said {
    #[default]
    New,
    Since(Instant),
    Going(Instant),
}

/// A note a press left, fading in where it stands as it is first drawn,
/// standing `NOTE_FOR`, then fading out over `NOTE_FADE` from the first
/// frame after that; none once it has gone. A frame is asked for at each
/// end, since nothing else moves then. The fade out is timed from the
/// frame that starts it: the system wakes a timer of six seconds up to a
/// tenth of its wait late, to gather wakeups, and a fade timed from the
/// note's first drawing was cut to a frame or two.
pub(crate) fn passing(id: &str, note: impl IntoElement, said: &Cell<Said>, cx: &mut Context<Toki>) -> Option<AnyElement> {
    passing_lifted(id, note, said, None, cx)
}

/// `passing` for a card that floats, with the card's shadow laid under it
/// at `radius`: the card is solid before its shadow comes and the shadow
/// goes first (`widgets::lift`).
pub(crate) fn passing_lifted(id: &str, note: impl IntoElement, said: &Cell<Said>, lifted: Option<(gpui_component::Theme, Pixels)>, cx: &mut Context<Toki>) -> Option<AnyElement> {
    fn wake(wait: Duration, cx: &mut Context<Toki>) {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        })
        .detach();
    }
    let now = Instant::now();
    let out = match said.get() {
        Said::New => {
            said.set(Said::Since(now));
            wake(NOTE_FOR, cx);
            false
        }
        Said::Since(t) if now.duration_since(t) < NOTE_FOR => false,
        Said::Since(_) => {
            said.set(Said::Going(now));
            wake(NOTE_FADE, cx);
            true
        }
        Said::Going(t) if now.duration_since(t) < NOTE_FADE => true,
        Said::Going(_) => return None,
    };
    let key = ElementId::Name(format!("{id}-{}", if out { "out" } else { "in" }).into());
    // It may shrink, so words cut to the room there is end in an ellipsis.
    Some(
        div()
            .min_w_0()
            .when_some(lifted.as_ref().map(|(_, r)| *r), |d, r| d.rounded(r))
            .child(note)
            .with_animation(key, Animation::new(NOTE_FADE).with_easing(ease_out_quint()), move |d, t| {
                let t = if out { 1. - t } else { t };
                match &lifted {
                    Some((theme, _)) => {
                        let (solid, shadow) = crate::widgets::lift(t);
                        d.opacity(solid).shadow(crate::widgets::float_shadow_at(theme, shadow))
                    }
                    None => d.opacity(t),
                }
            })
            .into_any_element(),
    )
}

impl Toki {
    pub(crate) fn render_settings(&mut self, focus: FocusHandle, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::widgets::drawing(window, cx);
        self.settings_scrollers.begin();
        self.settings_scrollers.name(&self.settings_scroll);
        self.menus.name(&["language", "second"], &self.settings_scrollers);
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
            "font" => self.font_rows(cx),
            "calendars" => self.calendar_rows(cx),
            "files" => self.file_rows(cx),
            _ => self.general_rows(cx),
        };
        let title = SECTIONS.iter().find(|(k, _, _)| *k == section).map(|(_, name, _)| t(name)).unwrap_or(t("General"));
        let list = self.render_font_list(window, cx);
        let aside = match section {
            "general" => Some(self.language_pill(cx)),
            "font" => self.fetch_all_pill(cx),
            _ => None,
        };
        let pick = Rc::new(|this: &mut Self, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Self>| this.settings_pick(what, id, window, cx));
        let close = Rc::new(|this: &mut Self, cx: &mut Context<Self>| {
            this.menus.close(cx);
            cx.notify();
        });
        let menu = if self.menus.drawn().is_some_and(|m| m.what == "language" || m.what == "second") { self.menus.render(pick, close, cx) } else { None };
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
                            // The title, and at its right what the section offers. Where a
                            // language's words leave no room for both, what is offered goes
                            // under the title whole: it never meets the title, and never
                            // leaves the page.
                            .child(
                                drag_region(h_flex().min_h(TOP_H).flex_wrap().flex_shrink_0().w_full().pl(PAGE_X).pr(PAGE_X + crate::csd::room(window, cx).1).items_center())
                                    .child(page_in(format!("title-{section}"), h_flex().h(TOP_H).flex_shrink_0().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(title)))
                                    .when_some(aside, |d, l| d.child(div().flex_1().min_w(px(20.))).child(h_flex().h(px(40.)).flex_shrink_0().child(l))),
                            )
                            .child({
                                v_flex()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(v_flex().id("settings-body").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.settings_scroll).px(PAGE_X).pt(px(2.)).pb(px(24.)).child(page_in(format!("page-{section}"), v_flex().gap(px(18.)).children(rows))))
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
            "general" | "calendars" => self.events_access == Access::Unasked || self.reminders_access == Access::Unasked,
            "about" => self.update.found.is_some(),
            _ => false,
        };
        drag_region(v_flex().w(RAIL_W).h_full().flex_shrink_0().pt(TOP_H).px(px(10.)).gap(px(2.)).bg(if theme.mode.is_dark() { theme.sidebar } else { theme.muted.opacity(0.5) }).border_r_1().border_color(theme.border))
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
                    .h(px(30.))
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

    fn look_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let looks = div().w(px(CONTROL_W.into())).child(self.motion.segmented(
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
        let swatches = h_flex().gap(px(10.)).children(crate::look::offered().map(|a| {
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
        // moved. The way back to where it began is there while it is
        // elsewhere, in room the row always has.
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
        let slider = self.motion.slider("glass", f32::from(at) / 100., 200., Rc::new(move |this: &mut Self, to, done, cx| set(this, (to * 100.).round() as u8, done, cx)), cx);
        let moved = at != GLASS;
        let moving = self.motion.amount("glass-reset", moved, cx);
        let lit_reset = lit("set-glass-reset");
        let reset = div().size(px(24.)).flex_shrink_0().when(moved || moving.is_some(), |d| {
            d.child(
                div()
                    .id("glass-reset")
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .bg(theme.foreground.opacity(0.07 * lit_reset))
                    .text_color(mix(theme.muted_foreground, theme.foreground, lit_reset))
                    .child(hover_layer("set-glass-reset"))
                    .managed_tooltip(|window, cx| tip(t("Reset"), window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        set(this, GLASS, true, cx);
                    }))
                    .child(Icon::default().path("icons/undo-2.svg").with_size(px(14.)))
                    .when_some(moving, |d, k| d.opacity(k).child(crate::widgets::next_frame())),
            )
        });
        let glass = h_flex().gap(px(10.)).items_center().child(reset).child(div().w(px(38.)).text_right().text_size(px(12.5)).text_color(theme.muted_foreground).child(format!("{at}%"))).child(slider);
        vec![line(t("Appearance").into(), None, looks.into_any_element(), &theme), line(t("Accent").into(), None, swatches.into_any_element(), &theme), line(t("Frosted glass").into(), None, glass.into_any_element(), &theme)]
    }

    fn general_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        let numbers = self.motion.switch("week-numbers", self.cfg.calendar.week_numbers, Rc::new(|this: &mut Self, on, _, cx| this.edit(|c| c.calendar.week_numbers = on, false, cx)), cx);
        // The weather's units: the system's, or one of the three ways
        // forecasts are told; under its name, what the one chosen is.
        let units_key = match self.cfg.calendar.units.as_deref() {
            Some("metric") => "metric",
            Some("us") => "us",
            Some("uk") => "uk",
            _ => "system",
        };
        let units = div().w(CONTROL_W).child(self.motion.segmented(
            "units",
            vec![("system", "", t("System").into()), ("metric", "", t("Metric").into()), ("us", "", t("US").into()), ("uk", "", t("UK").into())],
            units_key,
            true,
            Rc::new(|this: &mut Self, key, _, cx| this.edit(|c| c.calendar.units = Some(key.to_string()), false, cx)),
            cx,
        )).into_any_element();
        let weather = self.motion.switch("weather", self.cfg.calendar.weather.unwrap_or(true), Rc::new(|this: &mut Self, on, _, cx| this.edit(|c| c.calendar.weather = Some(on), false, cx)), cx);
        // The second calendar: which, on a pill that drops the list of them
        // (pale while none is shown), and its switch.
        let second_on = self.lunar();
        let second = crate::second::Second::of(self.cfg.calendar.second.as_deref().unwrap_or("chinese"));
        let second_pill = h_flex()
            .id("second-pill")
            .relative()
            .w(px(200.))
            .h(CONTROL_H)
            .px(px(12.))
            .gap(px(7.))
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(theme.foreground.opacity(0.16))
            .text_size(px(12.5))
            .bg(theme.foreground.opacity(0.06 * lit("set-second")))
            .child(crate::widgets::anchor(&self.anchors, "second-pill"))
            .when(second_on, |d| {
                d.cursor_pointer().child(hover_layer("set-second")).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                    let entries = crate::second::Second::ALL.iter().map(|s| Entry::Choice { id: s.key().into(), icon: "icons/calendar.svg", label: s.name().into(), picture: false, chosen: *s == second }).collect();
                    match this.anchors.borrow().get("second-pill").copied() {
                        Some(b) => this.menus.show_under("second", b, entries),
                        None => this.menus.show("second", ev.position(), entries),
                    }
                    cx.notify();
                }))
            })
            .when(!second_on, |d| d.opacity(0.4))
            .child(div().flex_1().min_w_0().truncate().child(second.name()))
            .child(Icon::default().path("icons/chevron-down.svg").with_size(px(12.)).text_color(theme.muted_foreground));
        let lunar = self.motion.switch("lunar", self.lunar(), Rc::new(|this: &mut Self, on, _, cx| this.edit(|c| c.calendar.lunar = Some(on), false, cx)), cx);
        // A refusal from the system is a mark before the switch, its words
        // in the mark's tooltip: a line under the name would grow the row.
        let login = self.motion.switch("login", self.at_login, Rc::new(|this: &mut Self, on, _, cx| this.set_launch_at_login(on, cx)), cx);
        let refused = self.login_said.clone().and_then(|why| {
            let why = SharedString::from(why);
            let mark = div().id("login-refused").child(Icon::default().path("icons/triangle-alert.svg").with_size(px(15.)).text_color(theme.warning)).managed_tooltip(move |window, cx| tip(why.clone(), window, cx));
            passing("login-refused", mark, &self.login_said_at, cx)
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
            passing("avatar-refused", mark, &self.avatar_said_at, cx)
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
            Some(input) => div()
                .w(CONTROL_W)
                .h(CONTROL_H)
                .px(px(9.))
                .flex()
                .items_center()
                .rounded(px(7.))
                .bg(gpui_component::input::ground(&theme))
                .text_size(px(13.))
                .child(gpui_component::input::Input::new(&input).appearance(false).bordered(false).px_0())
                .into_any_element(),
            None => div().w(CONTROL_W).h(CONTROL_H).into_any_element(),
        };
        vec![
            group(Some(t("You").into()), None, vec![line(t("Picture").into(), None, picture, &theme), line(t("Name").into(), None, name, &theme)], &theme),
            group(
                None,
                None,
                vec![
                    line(t("Week starts on").into(), None, week.into_any_element(), &theme),
                    line(t("Week numbers").into(), None, numbers, &theme),
                    line(t("Second calendar").into(), None, h_flex().gap(px(10.)).items_center().child(second_pill).child(lunar).into_any_element(), &theme),
                    line(t("Weather").into(), None, weather, &theme),
                    line(t("Units").into(), None, units, &theme),
                    line(t("Show in menu bar").into(), None, bar, &theme),
                    line(t("Open at login").into(), None, login, &theme),
                ],
                &theme,
            ),
            group(None, None, self.look_rows(cx), &theme),
            group(
                Some(t("Permissions").into()),
                None,
                vec![
                    line(t("Calendars").into(), None, Self::permit(Kind::Events, self.events_access, cx), &theme),
                    line(t("Reminders").into(), None, Self::permit(Kind::Reminders, self.reminders_access, cx), &theme),
                ],
                &theme,
            ),
        ]
    }

    /// What asks for a file: the studio's panel or the system's, and the
    /// folders pinned in the one.
    fn file_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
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
        let places = choice_pill("places-reset", "icons/rotate.svg", t("Reset"), Press::Quiet, !made, &theme).when(made, |d| {
            d.on_click(cx.listener(|_, _, _, cx| {
                file_browser::places_reset(cx);
                cx.notify();
            }))
        });
        vec![group(Some(t("File browser").into()), None, vec![line(t("Open and save with").into(), None, browser.into_any_element(), &theme), line(t("Pinned folders").into(), None, places.into_any_element(), &theme)], &theme)]
    }

    /// What the system has said to a kind of thing: that it is given, or the
    /// one thing to do about it. One width in all three, so an answer moves
    /// nothing.
    fn permit(kind: Kind, given: Access, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (icon, word) = match given {
            Access::Given => {
                return h_flex()
                    .w(ACCESS_W)
                    .h(CONTROL_H)
                    .gap(px(6.))
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .bg(theme.success.opacity(0.1))
                    .text_size(px(12.5))
                    .text_color(theme.success)
                    .child(Icon::default().path("icons/check.svg").with_size(px(14.)))
                    .child(t("Allowed"))
                    .into_any_element()
            }
            Access::Refused => ("icons/external-link.svg", t("Open System Settings")),
            Access::Unasked => ("icons/shield.svg", t("Allow")),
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

    /// Which calendars and which lists of reminders are shown, or where the
    /// system has to be asked first, the way to. Each account on a card of
    /// its own, in the sidebar's order: a head with the account's sign, its
    /// name and how many of its own are shown, then its calendars two to a
    /// row, each a tile washed in its color while it is shown.
    fn calendar_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let (calendars, lists) = (self.calendars.clone(), self.lists.clone());
        let mut kind = |kind: Kind, name: &'static str, given: Access, all: Vec<Source>| {
            if given != Access::Given {
                return group(None, None, vec![line(t(name).into(), None, Self::permit(kind, given, cx), &theme)], &theme);
            }
            let hidden = if kind == Kind::Events { &self.cfg.calendar.hidden_calendars } else { &self.cfg.calendar.hidden_lists };
            let mut accounts: Vec<(String, Vec<&Source>)> = Vec::new();
            for s in &all {
                match accounts.iter_mut().find(|(a, _)| *a == s.account) {
                    Some((_, list)) => list.push(s),
                    None => accounts.push((s.account.clone(), vec![s])),
                }
            }
            let cards = accounts.into_iter().map(|(account, list)| {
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
                // The account at the left, its sign and name over how many
                // of its own are shown; its calendars at the right as pills,
                // as many to a line as fit.
                let side = v_flex()
                    .w(px(ACCOUNT_W))
                    .flex_shrink_0()
                    .pt(px(5.))
                    .gap(px(3.))
                    .child(h_flex().gap(px(6.)).items_center().text_color(theme.muted_foreground).child(Icon::default().path(sign).with_size(px(14.))).child(div().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(account.clone())))
                    .child(div().text_size(px(11.5)).text_color(theme.muted_foreground).child(tf("{shown} / {all} shown", &[("shown", &shown.to_string()), ("all", &list.len().to_string())])));
                let pills: Vec<AnyElement> = list.iter().map(|s| self.source_tick(kind, s, cx)).collect();
                h_flex()
                    .px(px(16.))
                    .py(px(14.))
                    .gap(px(16.))
                    .items_start()
                    .rounded(CARD_R)
                    .border_1()
                    .border_color(theme.border)
                    .bg(card_ground(&theme))
                    .child(side)
                    .child(h_flex().flex_1().min_w_0().flex_wrap().gap(px(8.)).children(pills))
                    .into_any_element()
            });
            // The accounts are the system's: Toki cannot add one or take
            // one away, so the way to where they are, beside the calendars'
            // name. The lists are in the same accounts.
            let accounts_pill = (kind == Kind::Events).then(|| {
                small_pill("accounts", "icons/external-link.svg", t("Add or Manage Accounts…"), Press::Quiet, false, &theme)
                    .on_click(|_, _, _| crate::sys::open("x-apple.systempreferences:com.apple.Internet-Accounts-Settings.extension"))
                    .into_any_element()
            });
            v_flex()
                .gap(px(6.))
                .child(h_flex().min_h(px(20.)).px(px(14.)).items_center().justify_between().child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(t(name))).children(accounts_pill))
                .child(v_flex().gap(px(10.)).children(cards))
                .into_any_element()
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
            Some(n) => passing("update-note", n, &u.said, cx),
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
            rows.push(div().w_full().pt(px(12.)).child(group(None, None, vec![line_noted(t("Updates").into(), note, button, &theme), line(t("Check automatically").into(), None, check, &theme)], &theme)).into_any_element());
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
        // One width for every language it can name: a pick from its list
        // changes its words and moves none of its edges.
        h_flex()
            .id("language-pill")
            .relative()
            .w(LANG_W)
            .justify_center()
            .h(CONTROL_H)
            .px(px(12.))
            .gap(px(7.))
            .items_center()
            .rounded_full()
            .border_1()
            .border_color(theme.foreground.opacity(0.16))
            .text_size(px(12.5))
            .cursor_pointer()
            .lights("set-language", theme.foreground.opacity(0.06))
            // A press on it is not a drag of the window's top.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .relative()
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
            .map(|d| if picture { d.child(img(icon).w(px(17.)).h(px(12.))) } else { d.child(Icon::default().path(icon).with_size(px(14.))) })
            .child(label)
            .child(Icon::default().path("icons/chevron-down.svg").with_size(px(12.)).text_color(theme.muted_foreground))
            .into_any_element()
    }

    fn settings_pick(&mut self, what: &'static str, id: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if what == "second" {
            let key = id.to_string();
            self.edit(|c| c.calendar.second = Some(key.clone()), false, cx);
            self.arrange();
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
