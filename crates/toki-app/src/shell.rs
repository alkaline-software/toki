//! The main window: Toki's calendar and reminders at full size, beside the
//! menu bar's card, which is the quick look. The frame is the studio's
//! (`../standards/template`, `shell.rs`): a graphite frame, a sidebar on it
//! that folds to a rail, and the content as a card with rounded corners
//! whose strip holds the way through the days and the views.
//!
//! The sidebar has a small month to go to any day, the calendars to show
//! or hide, and the reminders' lists. The card shows the month, the week,
//! the day or the reminders (`views.rs`, `tasks.rs`), and at its right the
//! day chosen, whole, in a panel that comes and goes.
//!
//! The window draws the app's one `Toki`, as the card and the settings do,
//! with a view of its own (`Main::day`, `Main::view`) so a step in it never
//! moves the card. Its rows open their details and the editor beside them
//! in the same window the card's do (`detail.rs`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Root, Sizable as _};

use toki_core::agenda::{on_day, Access, Item, Source};
use toki_core::almanac::{festivals, solar_term, Lunar};
use toki_core::config::Config;
use toki_core::day::{grid, month_from, Day};

use crate::card::{line, seen};
use crate::detail::Beside;
use crate::fonts::words;
use crate::i18n::{phrase, t};
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{almanac_text, color, event_key, row_key, OpenSettings, Toki};
use crate::ui_state::{Rect, UiState};
use crate::widgets::{hover_layer, lit, mix, next_frame, page_in, round_corners, swallow_click, tip, SLIDE};

actions!(toki_main, [ToggleSidebar, TogglePanel, ShowCalendar, ShowDay, ShowWeek, ShowMonth, ShowReminders, PageBefore, PageAfter, GoToday, DayBefore, DayAfter, WeekBefore, WeekAfter, OpenMain, NewCalendar, NewSubscription, NewList]);

/// The main window's own keys.
pub const CONTEXT: &str = "Main";

/// The window's ground shows this far around the card.
pub const FRAME: Pixels = px(4.);
/// The card's corner: the window's less the frame's band.
pub const CARD_R: Pixels = px(12.);
/// The card's top strip, where the traffic lights and the strip's buttons
/// stand on one line.
pub const TITLEBAR_H: Pixels = px(48.);
const TRAFFIC_W: Pixels = px(85.);
const STRIP_BTN: Pixels = px(26.);
pub const SIDEBAR_W: Pixels = px(268.);
/// The rail, the sidebar folded.
pub const RAIL_W: Pixels = px(56.);
const RAIL_ENTRY: Pixels = px(36.);
const RAIL_GAP: Pixels = px(4.);
const RAIL_TOP: Pixels = px(92.);
/// The sidebar's grid, from a card's inner edge (the standards'
/// `docs/design.md`, The sidebar's columns).
const SIDE_GUTTER: f32 = 8.;
const SIDE_LEAD: f32 = 7.;
const SIDE_COL: f32 = 22.;
const SIDE_GAP: f32 = 6.;
const SIDE_INSET: f32 = 4.;
const SIDE_BAND: f32 = 36.;
const PICTURE: f32 = 28.;
/// A row of the sidebar's cards, and an account's name over its group.
const ROW_H: f32 = 28.;
const GROUP_H: f32 = 26.;
/// How far the sidebar's card of what is not shown stands back.
const DIM: f32 = 0.6;
/// The least the window is dragged to.
pub const MIN_W: Pixels = px(820.);
pub const MIN_H: Pixels = px(560.);
/// The day's panel at the card's right.
const PANEL_W: f32 = 300.;
/// A day of the sidebar's month.
const MINI_W: f32 = 32.;
const MINI_H: f32 = 26.;

/// The main window's root: the app's `Toki`, drawn whole.
pub struct MainView(pub WeakEntity<Toki>);

impl Render for MainView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.0.upgrade() {
            Some(m) => m.update(cx, |m, cx| m.render_main(window, cx)),
            None => div().into_any_element(),
        }
    }
}

/// What the main window shows and how it stands.
pub(crate) struct Main {
    pub window: Option<WindowHandle<Root>>,
    /// `month`, `week`, `day` or `reminders`.
    pub view: &'static str,
    /// The calendar's last view, where Calendar goes back to.
    pub scale: &'static str,
    /// The sidebar's groups folded to their account's name:
    /// `cal:<account>`, `list:<account>`.
    pub folded: Vec<String>,
    /// The day chosen: the month, the week or the day around it is shown.
    pub day: Day,
    /// The list the reminders' view shows: `all`, `today`, `scheduled`,
    /// `done` or a list's identifier.
    pub list: String,
    /// The calendar chosen in the sidebar, where a new event goes; kept
    /// while the reminders are shown, to come back to.
    pub calendar: Option<String>,
    /// A calendar or a list to rename where it stands, once the window
    /// draws; the field then.
    pub rename_asked: Option<(bool, String)>,
    pub renaming: Option<crate::sources::Renaming>,
    pub side_open: bool,
    side_anim: Option<(bool, Instant)>,
    /// The day's panel at the card's right, and its coming or going.
    pub panel: bool,
    /// When the page last turned, and which way, so it slides in from
    /// that side.
    pub turned: Option<(Instant, f32)>,
    /// The month of the sidebar's small month, when it is not the day's.
    pub mini_month: Option<Day>,
    pub focus: FocusHandle,
    pub ground: Cell<Option<Hsla>>,
    pub bounds_saved: Option<Instant>,
    /// The window's top left on the screens, as last drawn.
    pub origin: Cell<Point<Pixels>>,
    /// Where each thing a press opens the details of was drawn, in the
    /// window, by its key.
    pub places: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    pub side_scroll: ScrollHandle,
    pub list_scroll: ScrollHandle,
    pub page_scroll: ScrollHandle,
    pub panel_scroll: ScrollHandle,
    /// The hours of the week and the day: scrolled to the morning once.
    pub hours_scroll: ScrollHandle,
    pub hours_set: bool,
    pub grid: Rc<Cell<Bounds<Pixels>>>,
}

impl Main {
    pub fn new(today: Day, cx: &mut App) -> Self {
        let _ = &cx;
        let ui = UiState::load();
        let view = match ui.view.as_deref() {
            Some("week") => "week",
            Some("day") => "day",
            Some("reminders") => "reminders",
            _ => "month",
        };
        let scale = match ui.scale.as_deref().unwrap_or(view) {
            "week" => "week",
            "day" => "day",
            _ => "month",
        };
        Self {
            window: None,
            view,
            scale,
            folded: ui.folded.clone(),
            day: today,
            list: ui.list.unwrap_or_else(|| "all".into()),
            calendar: ui.calendar.clone(),
            rename_asked: None,
            renaming: None,
            side_open: ui.sidebar_open.unwrap_or(true),
            side_anim: None,
            panel: ui.panel.unwrap_or(true),
            turned: None,
            mini_month: None,
            focus: cx.focus_handle(),
            ground: Cell::new(None),
            bounds_saved: None,
            origin: Cell::new(Point::default()),
            places: Rc::default(),
            side_scroll: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            page_scroll: ScrollHandle::new(),
            panel_scroll: ScrollHandle::new(),
            hours_scroll: ScrollHandle::new(),
            hours_set: false,
            grid: Rc::default(),
        }
    }
}

/// The remembered bounds, while their middle is still on a screen.
fn remembered(cx: &App) -> Option<Bounds<Pixels>> {
    let r = UiState::load().window?;
    let b = Bounds { origin: point(px(r.x), px(r.y)), size: size(px(r.w).max(MIN_W), px(r.h).max(MIN_H)) };
    let center = point(b.origin.x + b.size.width / 2., b.origin.y + b.size.height / 2.);
    cx.displays().into_iter().any(|d| d.bounds().contains(&center)).then_some(b)
}

impl Toki {
    // -- the window ------------------------------------------------------------------------

    /// The main window, in front: opened, or brought forward.
    pub fn open_main(&mut self, cx: &mut Context<Self>) {
        cx.set_menus(crate::app_menus(self.day_and_week()));
        if !self.day_and_week() && matches!(self.main.view, "day" | "week") {
            self.main.view = "month";
        }
        if let Some(h) = self.main.window {
            if h.update(cx, |_, window, _| window.activate_window()).is_ok() {
                cx.activate(true);
                return;
            }
        }
        let weak = cx.entity().downgrade();
        cx.defer(move |cx| {
            let bounds = remembered(cx).unwrap_or_else(|| Bounds::centered(None, size(px(1180.), px(780.)), cx));
            let opened = cx.open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    titlebar: Some(TitlebarOptions { title: Some("Toki".into()), appears_transparent: true, traffic_light_position: Some(point(px(crate::sys::LIGHTS_ROW.0), px(crate::sys::LIGHTS_ROW.1))) }),
                    window_min_size: Some(size(MIN_W, MIN_H)),
                    app_id: Some("Toki".into()),
                    app_owns_titlebar_drag: true,
                    focus: true,
                    ..Default::default()
                },
                {
                    let weak = weak.clone();
                    move |window, cx| {
                        window
                            .observe_window_appearance(|window, cx| {
                                crate::look::apply(&Config::load().app.appearance, Some(window), cx);
                            })
                            .detach();
                        crate::look::apply(&Config::load().app.appearance, Some(window), cx);
                        if let Some(m) = weak.upgrade() {
                            let focus = m.read(cx).main.focus.clone();
                            window.focus(&focus, cx);
                        }
                        let view = cx.new(|cx| {
                            if let Some(m) = weak.upgrade() {
                                cx.observe(&m, |_, _, cx| cx.notify()).detach();
                            }
                            // The bounds written as they change, at most every
                            // two seconds.
                            let saving = weak.clone();
                            cx.observe_window_bounds(window, move |_, window, cx| {
                                let _ = saving.update(cx, |m, _| {
                                    if m.main.bounds_saved.is_none_or(|at| at.elapsed() > Duration::from_secs(2)) {
                                        m.main.bounds_saved = Some(Instant::now());
                                        m.save_main(window);
                                    }
                                });
                            })
                            .detach();
                            // The person read again as the window comes to the
                            // front: another app may have changed them.
                            let looking = weak.clone();
                            cx.observe_window_activation(window, move |_, window, cx| {
                                if window.is_window_active() {
                                    let _ = looking.update(cx, |m, cx| m.read_you(cx));
                                }
                            })
                            .detach();
                            MainView(weak.clone())
                        });
                        // What the window remembers is written as it closes.
                        let asked = weak.clone();
                        window.on_window_should_close(cx, move |window, cx| {
                            let _ = asked.update(cx, |m, cx| {
                                m.save_main(window);
                                m.main_closed(cx);
                            });
                            true
                        });
                        cx.new(|cx| Root::new(view, window, cx))
                    }
                },
            );
            match opened {
                Ok(handle) => {
                    let _ = weak.update(cx, |m, cx| {
                        m.main.window = Some(handle);
                        m.read(true, cx);
                        cx.notify();
                    });
                    cx.activate(true);
                }
                Err(e) => eprintln!("toki: the main window could not open: {e}"),
            }
        });
        crate::widgets::forget_hovers("main-");
    }

    /// The main window has gone. Toki stays, in the Dock and the menu bar,
    /// and a press on its Dock icon opens the window again.
    pub(crate) fn main_closed(&mut self, cx: &mut Context<Self>) {
        self.main.window = None;
        self.end_detail(cx);
    }

    /// What the main window remembers, written now.
    pub(crate) fn save_main(&self, window: &Window) {
        let mut ui = UiState::load();
        if let WindowBounds::Windowed(b) = window.window_bounds() {
            ui.window = Some(Rect { x: f32::from(b.origin.x), y: f32::from(b.origin.y), w: f32::from(b.size.width), h: f32::from(b.size.height) });
        }
        ui.sidebar_open = Some(self.main.side_open);
        ui.view = Some(self.main.view.to_string());
        ui.list = Some(self.main.list.clone());
        ui.calendar = self.main.calendar.clone();
        ui.panel = Some(self.main.panel);
        ui.save();
    }

    pub(crate) fn remember_main(&self, cx: &mut Context<Self>) {
        let Some(h) = self.main.window else { return };
        let (side, view, scale, folded, list, panel, calendar) = (self.main.side_open, self.main.view, self.main.scale, self.main.folded.clone(), self.main.list.clone(), self.main.panel, self.main.calendar.clone());
        cx.defer(move |cx| {
            let _ = h.update(cx, |_, window, _| {
                let mut ui = UiState::load();
                if let WindowBounds::Windowed(b) = window.window_bounds() {
                    ui.window = Some(Rect { x: f32::from(b.origin.x), y: f32::from(b.origin.y), w: f32::from(b.size.width), h: f32::from(b.size.height) });
                }
                ui.sidebar_open = Some(side);
                ui.view = Some(view.to_string());
                ui.scale = Some(scale.to_string());
                ui.folded = folded;
                ui.list = Some(list);
                ui.calendar = calendar;
                ui.panel = Some(panel);
                ui.save();
            });
        });
    }

    // -- going through the days ------------------------------------------------------------

    /// Another view: the month, the week, the day or the reminders. The
    /// day and the week are there while the setting has them.
    pub(crate) fn main_show(&mut self, view: &'static str, cx: &mut Context<Self>) {
        if matches!(view, "day" | "week") && !self.day_and_week() {
            return;
        }
        if view != "reminders" {
            self.main.scale = view;
        }
        if self.main.view != view {
            self.main.view = view;
            self.main.hours_set = false;
            self.end_detail(cx);
            self.remember_main(cx);
        }
        cx.notify();
    }

    /// The calendar, in the view it was last in, or the reminders.
    pub(crate) fn main_mode(&mut self, reminders: bool, cx: &mut Context<Self>) {
        let view = if reminders { "reminders" } else { self.scale() };
        self.main_show(view, cx);
    }

    /// The calendar or the reminders brought forward from the sidebar, as
    /// they were left: the list shown then, or the calendar chosen then.
    /// One gone since is the card's own page, all the reminders or no
    /// calendar chosen.
    pub(crate) fn come_back(&mut self, reminders: bool, cx: &mut Context<Self>) {
        if reminders {
            let list = self.main.list.clone();
            if !matches!(list.as_str(), "all" | "today" | "scheduled") && !self.lists.iter().any(|s| s.id == list) {
                self.main.list = "all".into();
            }
        } else if self.main.calendar.as_ref().is_some_and(|id| !self.calendars.iter().any(|s| s.id == *id)) {
            self.main.calendar = None;
        }
        self.main_mode(reminders, cx);
        self.remember_main(cx);
    }

    /// The calendar's view: the last one chosen, or the month alone when
    /// the day and the week are put away.
    pub(crate) fn scale(&self) -> &'static str {
        if self.day_and_week() { self.main.scale } else { "month" }
    }

    /// Whether the main window offers the day and the week beside the month.
    pub(crate) fn day_and_week(&self) -> bool {
        self.cfg.calendar.day_and_week.unwrap_or(true)
    }

    /// The day and the week offered or put away; put away while one of
    /// them is shown, the month takes its place.
    pub(crate) fn set_day_and_week(&mut self, on: bool, cx: &mut Context<Self>) {
        self.edit(move |c| c.calendar.day_and_week = Some(on), false, cx);
        if !on && matches!(self.main.view, "day" | "week") {
            self.main_show("month", cx);
        }
        cx.set_menus(crate::app_menus(on));
        cx.notify();
    }

    /// An account's group in the sidebar folded to its name, or opened.
    pub(crate) fn toggle_fold(&mut self, group: &str, cx: &mut Context<Self>) {
        match self.main.folded.iter().position(|c| c == group) {
            Some(at) => {
                self.main.folded.remove(at);
            }
            None => self.main.folded.push(group.to_string()),
        }
        self.remember_main(cx);
        cx.notify();
    }

    /// A day chosen in the main window, its page turned to it.
    pub(crate) fn main_choose(&mut self, day: Day, cx: &mut Context<Self>) {
        if day == self.main.day {
            return;
        }
        let page = |d: Day, v: &str| match v {
            "week" => d.plus(-i32::from((d.weekday() + 7 - self.week_start()) % 7)).number(),
            "day" => d.number(),
            _ => month_from(d, 0).number(),
        };
        let view = self.main.view;
        let (from, to) = (page(self.main.day, view), page(day, view));
        if from != to {
            self.main.turned = Some((Instant::now(), if to > from { 1. } else { -1. }));
        }
        self.main.day = day;
        self.main.mini_month = None;
        self.end_detail(cx);
        self.read_around(day, cx);
        cx.notify();
    }

    /// The arrows: the day so many on, on a page of days.
    pub(crate) fn main_move(&mut self, by: i32, cx: &mut Context<Self>) {
        if self.main.view != "reminders" {
            let to = self.main.day.plus(by);
            self.main_choose(to, cx);
        }
    }

    /// The page before or after: a month, a week or a day.
    pub(crate) fn main_step(&mut self, by: i32, cx: &mut Context<Self>) {
        let d = self.main.day;
        let to = match self.main.view {
            "week" => d.plus(7 * by),
            "day" => d.plus(by),
            _ => {
                let m = month_from(d, by);
                let last = month_from(m, 1).plus(-1).day;
                Day::new(m.year, m.month, d.day.min(last))
            }
        };
        if (1901..2100).contains(&to.year) {
            self.main_choose(to, cx);
        }
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        let begun = match self.main.side_anim {
            Some((_, at)) if at.elapsed() < SLIDE => Instant::now() - (SLIDE - at.elapsed()),
            _ => Instant::now(),
        };
        self.main.side_open = !self.main.side_open;
        self.main.side_anim = Some((self.main.side_open, begun));
        self.remember_main(cx);
        cx.notify();
    }

    pub(crate) fn toggle_panel(&mut self, cx: &mut Context<Self>) {
        self.main.panel = !self.main.panel;
        self.remember_main(cx);
        cx.notify();
    }

    /// How much of the sidebar is beside the content, from 0 to 1.
    fn side_t(&self) -> f32 {
        match self.main.side_anim {
            Some((coming, at)) if at.elapsed() < SLIDE => {
                let t = ease_out_quint()(at.elapsed().as_secs_f32() / SLIDE.as_secs_f32());
                if coming { t } else { 1. - t }
            }
            _ => {
                if self.main.side_open {
                    1.
                } else {
                    0.
                }
            }
        }
    }

    /// The details beside a place the main window drew, on the screens.
    pub(crate) fn main_beside(&self, key: &str, cx: &App) -> Option<Beside> {
        let _ = (self.main.window?, cx);
        let at = self.main.places.borrow().get(key).copied()?;
        let origin = self.main.origin.get();
        let (left, right) = (f32::from(origin.x + at.left()), f32::from(origin.x + at.right()));
        let row = f32::from(origin.y + at.center().y);
        // The day's panel stands at the window's right: its things open
        // over the page.
        let leftward = key.starts_with("main:panel-");
        Some(Beside { left, right, row, middle: point(origin.x + at.center().x, origin.y + at.center().y), leftward })
    }

    // -- the frame ---------------------------------------------------------------------------

    /// The frame's theme: the sidebar stands on the frame, a dark graphite
    /// in both appearances, so it draws with a dark theme's inks.
    fn frame_theme(&self, cx: &App) -> gpui_component::Theme {
        let mut theme = cx.theme().clone();
        // The ground is the frame's: a calendar's color is made to stand
        // out from it (`card::seen`), and against the page's white, in the
        // dark frame's mode, every color was lightened to white.
        theme.background = theme.title_bar;
        if !theme.mode.is_dark() {
            theme.foreground = rgb(0xF3F1EA).into();
            theme.muted_foreground = rgb(0xA09D94).into();
            theme.mode = gpui_component::theme::ThemeMode::Dark;
            theme.primary = Rgba::try_from(crate::look::accent_hex(&self.cfg.app.accent, true)).map(Hsla::from).unwrap_or(theme.primary);
        }
        theme
    }

    pub(crate) fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.main.rename_asked.is_some() {
            self.make_rename(window, cx);
        }
        self.scrollers.begin();
        let theme = cx.theme().clone();
        let frame = theme.title_bar;
        self.main.origin.set(window.bounds().origin);
        if self.main.ground.get() != Some(frame) {
            self.main.ground.set(Some(frame));
            crate::sys::set_window_ground(window, frame.to_rgb());
        }
        let t_side = self.side_t();
        if self.main.side_anim.is_some_and(|(_, at)| at.elapsed() < SLIDE) {
            window.request_animation_frame();
        }
        let side_w = (SIDEBAR_W * t_side).round();
        crate::sys::fold_lights(window, t_side, f32::from(RAIL_W / 2.));
        let side_shown = ((t_side - 0.375) / 0.625).clamp(0., 1.);
        let page = match self.main.view {
            "reminders" => self.render_tasks(window, cx),
            "week" => self.render_hours(7, window, cx),
            "day" => self.render_hours(1, window, cx),
            _ => self.render_month_page(window, cx),
        };
        let strip = self.render_card_strip(cx);
        let panel = self.render_panel(window, cx);
        let card = v_flex()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .rounded(CARD_R)
            .bg(theme.background)
            .text_color(theme.foreground)
            .overflow_hidden()
            .child(strip)
            .child(h_flex().flex_1().min_h_0().items_stretch().child(div().flex_1().min_w_0().h_full().child(page_in(format!("main-{}", self.main.view), v_flex().size_full().child(page)))).children(panel))
            .child(round_corners(CARD_R, frame, None))
            // What could not be done, over the page's foot for its time.
            .children(self.render_notice_in("main-notice", 420., &theme, cx).map(|d| div().absolute().bottom(px(16.)).left_0().right_0().flex().justify_center().child(d)));
        let pick = Rc::new(|this: &mut Self, _: &'static str, id: SharedString, _: &mut Window, cx: &mut Context<Self>| this.card_pick(&id, cx));
        let close = Rc::new(|this: &mut Self, cx: &mut Context<Self>| {
            this.menus.close(cx);
            this.menu_on = None;
            cx.notify();
        });
        let ours = |m: &crate::menu::Menu| m.what == "main";
        let menu = if self.menus.open.as_ref().is_some_and(ours) || self.menus.gone.as_ref().is_some_and(|(m, _)| ours(m)) { self.menus.render(pick, close, cx) } else { None };
        let router = cx.entity().downgrade();
        div()
            .id("main")
            .key_context(CONTEXT)
            .track_focus(&self.main.focus)
            .size_full()
            .relative()
            .bg(frame)
            .font(self.font.clone())
            .text_size(px(13.))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| this.close_detail(cx)))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &TogglePanel, _, cx| this.toggle_panel(cx)))
            .on_action(cx.listener(|this, _: &ShowCalendar, _, cx| this.main_mode(false, cx)))
            .on_action(cx.listener(|this, _: &ShowDay, _, cx| this.main_show("day", cx)))
            .on_action(cx.listener(|this, _: &ShowWeek, _, cx| this.main_show("week", cx)))
            .on_action(cx.listener(|this, _: &ShowMonth, _, cx| this.main_show("month", cx)))
            .on_action(cx.listener(|this, _: &ShowReminders, _, cx| this.main_show("reminders", cx)))
            .on_action(cx.listener(|this, _: &DayBefore, _, cx| this.main_move(-1, cx)))
            .on_action(cx.listener(|this, _: &DayAfter, _, cx| this.main_move(1, cx)))
            .on_action(cx.listener(|this, _: &WeekBefore, _, cx| this.main_move(-7, cx)))
            .on_action(cx.listener(|this, _: &WeekAfter, _, cx| this.main_move(7, cx)))
            .on_action(cx.listener(|this, _: &PageBefore, _, cx| this.main_step(-1, cx)))
            .on_action(cx.listener(|this, _: &PageAfter, _, cx| this.main_step(1, cx)))
            .on_action(cx.listener(|this, _: &GoToday, _, cx| {
                let today = this.today;
                this.main_choose(today, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::card::NewThing, _, cx| this.main_new(this.main.view == "reminders", None, cx)))
            .on_action(cx.listener(|this, _: &NewCalendar, _, cx| this.open_new_source(true, None, false, "main:head-calendars".into(), cx)))
            .on_action(cx.listener(|this, _: &NewSubscription, _, cx| this.open_new_source(true, None, true, "main:head-calendars".into(), cx)))
            .on_action(cx.listener(|this, _: &NewList, _, cx| this.open_new_source(false, None, false, "main:head-lists".into(), cx)))
            .on_action(cx.listener(|this, _: &crate::card::UndoTick, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &crate::card::RedoTick, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &crate::toki::Escape, _, cx| {
                if this.menus.open.is_some() {
                    this.menus.close(cx);
                    this.menu_on = None;
                } else {
                    this.end_detail(cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.open_settings(None, cx)))
            // The scroll router, before any scroller hears the wheel.
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = router.update(cx, |s, cx| s.close_detail(cx));
                                match router.update(cx, |s, _| s.scrollers.route(e)) {
                                    Ok(crate::scroll::Route::Stop) => {
                                        cx.stop_propagation();
                                        let _ = router.update(cx, |_, cx| cx.notify());
                                    }
                                    Ok(crate::scroll::Route::Give(wheel)) => {
                                        cx.stop_propagation();
                                        wheel(e, window, cx);
                                    }
                                    _ => {}
                                }
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            .child(
                h_flex()
                    .size_full()
                    .items_stretch()
                    .when(t_side > 0., |d| d.child(div().h_full().flex_shrink_0().w(side_w).overflow_hidden().child(div().h_full().w(SIDEBAR_W).opacity(side_shown).child(self.render_sidebar(cx)))))
                    .child(div().flex_1().min_w_0().h_full().pt(FRAME).pb(FRAME).pr(FRAME).pl((RAIL_W - side_w).max(px(0.))).child(card)),
            )
            .children(self.render_rail(cx))
            .child(self.render_strip(cx))
            .children(menu)
            .into_any_element()
    }

    /// The window's top is the app's to drag by.
    fn drag_region(el: Div) -> Div {
        el.on_mouse_down(MouseButton::Left, |ev, window, _| {
            if ev.click_count == 2 {
                window.titlebar_double_click();
            }
        })
        .on_mouse_move(|ev, window, _| {
            if ev.pressed_button == Some(MouseButton::Left) {
                window.start_window_move();
            }
        })
    }

    /// The strip's two buttons over the window, beside the traffic lights
    /// with the sidebar there and at the rail's head without it.
    fn render_strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let k = self.side_t();
        let theme = self.frame_theme(cx);
        let size = STRIP_BTN + (RAIL_ENTRY - STRIP_BTN) * (1. - k);
        let icon_size = px(16. + 2. * (1. - k));
        let folded = k < 0.5;
        let left = TRAFFIC_W + px(2.);
        let row = px(1.) + FRAME / 2. + (TITLEBAR_H - STRIP_BTN) / 2.;
        let button = |ix: f32, id: &'static str, icon: IconName, label: SharedString| {
            let hover = theme.foreground.opacity(0.07);
            let (x, y) = (left + STRIP_BTN * ix, row);
            let (rx, ry) = (RAIL_W / 2. - RAIL_ENTRY / 2., RAIL_TOP + (RAIL_ENTRY + RAIL_GAP) * ix);
            div()
                .id(id)
                .absolute()
                .left(rx + (x - rx) * k)
                .top(ry + (y - ry) * k)
                .size(size)
                .rounded(px(6. + 2. * (1. - k)))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(hover.opacity(hover.a * lit(&format!("main-strip-{id}")).0))
                .child(hover_layer(format!("main-strip-{id}")))
                .map(|d| if folded { d.managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(label.clone(), window, cx)) } else { d.managed_tooltip(move |window, cx| tip(label.clone(), window, cx)) })
                .child(Icon::new(icon).with_size(icon_size).text_color(theme.muted_foreground))
        };
        div().absolute().top_0().left_0().child(button(0., "strip-sidebar", IconName::PanelLeft, t("Sidebar (⌘B)").into()).on_click(cx.listener(|this, _, window, cx| {
            swallow_click(window, cx);
            this.toggle_sidebar(cx)
        })))
    }

    /// The person's picture, which opens the settings on General, where it
    /// and the name are set; with a newer Toki waiting, a dot on it while
    /// the gear beside it is folded away.
    fn picture_button(&self, id: &'static str, dot: bool, at: gpui_component::Placement, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = format!("main-{id}");
        let waiting = dot && self.update.found.is_some();
        let shown = self.motion.presence(&format!("{key}-dot"), waiting, cx);
        let primary = self.frame_theme(cx).primary;
        div()
            .id(id)
            .relative()
            .size(px(PICTURE))
            .flex_shrink_0()
            .child(self.avatar(PICTURE, cx))
            .cursor_pointer()
            .opacity(1. - 0.15 * lit(&key).0)
            .child(hover_layer(key))
            .managed_tooltip_at(at, |window, cx| tip(t("Your picture and name"), window, cx))
            .children(crate::widgets::waiting_dot(waiting, shown, primary))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_settings(Some("general"), cx)
            }))
    }

    /// The sidebar folded: the way back to it, and the settings at its foot.
    fn render_rail(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = (1. - self.side_t() * 1.6).max(0.);
        if shown <= 0. {
            return None;
        }
        let theme = self.frame_theme(cx);
        let wash = theme.foreground.opacity(0.1);
        let mid = RAIL_W / 2.;
        let top = RAIL_TOP + (RAIL_ENTRY + RAIL_GAP) + px(12.);
        let rule = div().absolute().left(mid - px(12.)).top(top - px(7.)).w(px(24.)).h(px(1.)).bg(wash);
        let entry = |ix: f32, id: &'static str, icon: &'static str, label: &'static str, reminders: bool, cx: &mut Context<Self>| {
            let on = (self.main.view == "reminders") == reminders;
            div()
                .id(id)
                .absolute()
                .left(mid - RAIL_ENTRY / 2.)
                .top(top + (RAIL_ENTRY + RAIL_GAP) * ix)
                .size(RAIL_ENTRY)
                .rounded(px(9.))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .bg(wash.opacity(wash.a * (lit(&format!("main-rail-{id}")).0).max(if on { 0.8 } else { 0. })))
                .child(hover_layer(format!("main-rail-{id}")))
                .managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(t(label), window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.main_mode(reminders, cx)
                }))
                .child(Icon::default().path(icon).with_size(px(18.)).text_color(if on { theme.foreground } else { theme.muted_foreground }))
        };
        let calendar = entry(0., "rail-calendar", "icons/calendar.svg", "Calendar", false, cx);
        let reminders = entry(1., "rail-reminders", "icons/circle-check.svg", "Reminders", true, cx);
        let icon = img("icon/icon-128.png").absolute().left(mid - px(16.)).bottom(px(60.)).size(px(32.));
        let picture = div().absolute().left(mid - px(PICTURE / 2.)).bottom(px(18.)).child(self.picture_button("rail-picture", true, gpui_component::Placement::Right, cx));
        Some(Self::drag_region(div()).absolute().top_0().left_0().h_full().w(RAIL_W).opacity(shown).child(rule).child(calendar).child(reminders).child(icon).child(picture).into_any_element())
    }

    // -- the sidebar -------------------------------------------------------------------------

    /// The sidebar: the app's icon and name, a small month, the calendars
    /// and the lists of reminders each on a card of its own, and at its
    /// foot the person's picture and name and the way to the settings.
    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.frame_theme(cx);
        let frame = cx.theme().title_bar;
        let edge = theme.foreground.opacity(0.1);
        let ground = frame.blend(theme.foreground.opacity(0.03));
        let mini = self.render_mini(&theme, cx);
        let card = || v_flex().mx(px(SIDE_GUTTER)).rounded(px(10.)).border_1().border_color(edge).bg(ground).overflow_hidden();
        let month_card = card().mt(px(SIDE_GUTTER)).flex_shrink_0().child(mini);
        // Each card's rows scroll under its head; the cards are as tall as
        // what they hold, the reminders up to half the room, and both give
        // way when there is not room for all.
        // The card of what is not shown stands back whole, its rows with
        // its head, and comes forward as it is chosen. While it stands back
        // it is one thing to the pointer: the pointer over it lights it all,
        // and a press anywhere on it brings it forward as it was left, its
        // calendar or its list chosen again. Nothing in it is changed by
        // that press: which calendars are shown is not what it is after.
        let scroller = |id: &'static str, handle: &ScrollHandle, rows: AnyElement, seen: f32| {
            v_flex()
                .relative()
                .flex_initial()
                .min_h_0()
                .opacity(seen)
                .child(v_flex().id(id).flex_initial().min_h_0().overflow_y_scroll().track_scroll(handle).pb(px(SIDE_INSET)).child(rows))
                .children(crate::widgets::edge_fade(handle, ground, true, px(9.)))
                .children(crate::widgets::edge_fade(handle, ground, false, px(9.)))
                .vertical_scrollbar(handle)
        };
        let veil = |card: &'static str, on: f32, cx: &mut Context<Self>| {
            let key = format!("main-veil-{card}");
            (on < 1.).then(|| {
                div()
                    .id(ElementId::Name(key.clone().into()))
                    .absolute()
                    .inset_0()
                    .occlude()
                    .cursor_pointer()
                    .rounded(px(10.))
                    .bg(theme.foreground.opacity(0.06 * lit(&key).0 * (1. - on)))
                    .child(hover_layer(key))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.come_back(card == "lists", cx);
                    }))
                    .into_any_element()
            })
        };
        self.scrollers.name(&self.main.side_scroll);
        self.scrollers.name(&self.main.list_scroll);
        let calendars = self.render_calendars(&theme, cx);
        let lists = self.render_lists(&theme, cx);
        let reminders = self.main.view == "reminders";
        let chosen = |this: &mut Self, card: &str, on: bool, cx: &mut Context<Self>| this.motion.amount(&format!("main-head-on-{card}"), on, cx).unwrap_or(if on { 1. } else { 0. });
        let (cal_on, list_on) = (chosen(self, "calendars", !reminders, cx), chosen(self, "lists", reminders, cx));
        // The pointer over a card standing back brings it some way forward.
        let lift = |card: &str, on: f32| 0.3 * lit(&format!("main-veil-{card}")).0 * (1. - on);
        let (cal_lift, list_lift) = (lift("calendars", cal_on), lift("lists", list_on));
        let seen = |on: f32, lift: f32| (DIM + (1. - DIM) * on + lift).min(1.);
        let open_n = (self.reminders_access == Access::Given || (!self.asks() && !self.lists.is_empty())).then(|| self.reminders.iter().filter(|r| !r.done).count());
        let all_shown = self.main.list == "all";
        let calendar_head = self.card_head("calendars", "icons/calendar.svg", t("Calendars").to_string(), !reminders, cal_lift, None, false, &theme, cx);
        let list_head = self.card_head("lists", "icons/circle-check.svg", t("Reminders").to_string(), reminders, list_lift, open_n, all_shown, &theme, cx);
        let calendar_veil = veil("calendars", cal_on, cx);
        let list_veil = veil("lists", list_on, cx);
        let calendar_card = card().relative().mt(px(SIDE_GUTTER)).flex_initial().min_h(px(SIDE_BAND * 2.)).child(calendar_head).child(scroller("main-calendars", &self.main.side_scroll, calendars, seen(cal_on, cal_lift))).children(calendar_veil);
        let list_card = card().relative().mt(px(SIDE_GUTTER)).flex_initial().min_h(px(SIDE_BAND * 2.)).max_h(relative(0.5)).child(list_head).child(scroller("main-lists", &self.main.list_scroll, lists, seen(list_on, list_lift))).children(list_veil);
        let gear_lit = lit("main-side-gear").0;
        let waiting = self.update.found.is_some();
        let gear_dot = self.motion.presence("main-gear-dot", waiting, cx);
        let gear = div()
            .id("side-gear")
            .relative()
            .size(px(26.))
            .flex_shrink_0()
            .rounded(px(6.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .bg(theme.foreground.opacity(0.07 * gear_lit))
            .child(hover_layer("main-side-gear"))
            .managed_tooltip(|window, cx| tip(t("Settings (⌘,)"), window, cx))
            .child(Icon::new(IconName::Settings).with_size(px(16.)).text_color(theme.muted_foreground))
            .children(crate::widgets::waiting_dot(waiting, gear_dot, theme.primary))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_settings(None, cx)
            }));
        let foot = h_flex()
            .flex_shrink_0()
            // The picture's middle on the middle of the cards' icons.
            .pl(px(SIDE_GUTTER + 1. + SIDE_LEAD + SIDE_COL / 2. - PICTURE / 2.))
            .pr(px(14.))
            .py(px(10.))
            .gap(px(10.))
            .items_center()
            .border_t_1()
            .border_color(edge)
            .child(self.picture_button("side-picture", false, gpui_component::Placement::Top, cx))
            .child(div().flex_1().min_w_0().child(crate::widgets::wordmark(self.user_name(), 16., theme.foreground, cx)))
            .child(gear);
        // The app's own icon and its name, right of the window's buttons.
        let brand = h_flex().gap(px(5.)).items_center().child(img("icon/icon-128.png").size(px(31.)).flex_shrink_0()).child(crate::widgets::wordmark("Toki", 23.5, theme.primary, cx));
        v_flex()
            .w(SIDEBAR_W)
            .h_full()
            .text_color(theme.foreground)
            .child(Self::drag_region(h_flex().h(TITLEBAR_H).flex_shrink_0().pt(px(2.) + FRAME).pr(px(16.)).justify_end().items_center()).child(brand))
            .child(month_card)
            .child(calendar_card)
            .child(list_card)
            .child(Self::drag_region(div().flex_1().min_h(px(SIDE_GUTTER))))
            .child(foot)
            .into_any_element()
    }

    /// A card's head: its icon in the rows' column of marks and its name.
    /// A press shows what the card holds, the calendar or the reminders,
    /// and its words are in the ink while that is shown; a right click has
    /// the card's menu.
    #[allow(clippy::too_many_arguments)]
    fn card_head(&mut self, card: &'static str, icon: &'static str, name: String, chosen: bool, lift: f32, count: Option<usize>, plate: bool, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let key = format!("main-head-{card}");
        let shown = self.motion.amount(&format!("main-head-on-{card}"), chosen, cx);
        let on = (shown.unwrap_or(if chosen { 1. } else { 0. }) + lift).min(1.);
        let ink = mix(theme.muted_foreground, theme.foreground, on);
        // The reminders' head is the list of all of them, on the plate a
        // chosen list stands on while it is shown.
        let plated = self.motion.amount(&format!("main-head-plate-{card}"), plate, cx);
        let ground = plated.unwrap_or(if plate { 1. } else { 0. });
        h_flex()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .h(px(SIDE_BAND - 4.))
            .my(px(2.))
            .flex_shrink_0()
            .mx(px(SIDE_INSET))
            .px(px(SIDE_LEAD - SIDE_INSET))
            .gap(px(SIDE_GAP))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .bg(theme.foreground.opacity((0.06 * lit(&key).0).max(0.12 * ground)))
            .child(hover_layer(key))
            .when(shown.is_some() || plated.is_some(), |d| d.child(next_frame()))
            // Pressed while what it holds is shown: the card's own page, all
            // the reminders, or the calendar with none chosen.
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                if card == "lists" {
                    this.main.list = "all".into();
                } else {
                    this.main.calendar = None;
                }
                this.main_mode(card == "lists", cx);
                this.remember_main(cx);
            }))
            .child({
                let (places, place) = (self.main.places.clone(), format!("main:head-{card}"));
                canvas(move |b, _, _| { places.borrow_mut().insert(place, b); }, |_, _, _, _| ()).absolute().inset_0()
            })
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.card_menu(card, e.position, cx);
            }))
            .child(div().w(px(SIDE_COL)).flex_shrink_0().flex().justify_center().child(Icon::default().path(icon).with_size(px(15.)).text_color(ink)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(words(name)))
            .children(count.filter(|n| *n > 0).map(|n| div().pr(px(SIDE_LEAD - SIDE_INSET)).text_size(px(11.5)).text_color(theme.muted_foreground).child(n.to_string())))
            .into_any_element()
    }

    /// A group of the sidebar, under its account's name: the name a press
    /// that folds the group to it and opens it again, a chevron at its end
    /// saying which; the rows close from their height and open to it, all
    /// rows being one height.
    fn group(&mut self, key: String, name: String, account: String, first: bool, rows: Vec<AnyElement>, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let open = !self.main.folded.contains(&key);
        let moving = self.motion.amount(&format!("main-group-{key}"), open, cx);
        let at = moving.unwrap_or(if open { 1. } else { 0. });
        let hover = format!("main-caption-{key}");
        let n = rows.len() as f32;
        let fold = key.clone();
        let events = key.starts_with("cal:");
        let (places, place) = (self.main.places.clone(), format!("main:group-{key}"));
        let menu_place = place.clone();
        let caption = h_flex()
            .id(ElementId::Name(hover.clone().into()))
            .relative()
            .h(px(GROUP_H))
            .mt(px(if first { 0. } else { 6. }))
            .mx(px(SIDE_INSET))
            .pl(px(SIDE_LEAD - SIDE_INSET))
            .pr(px(6.))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .bg(theme.foreground.opacity(0.06 * lit(&hover).0))
            .child(hover_layer(hover))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(place, b); }, |_, _, _, _| ()).absolute().inset_0())
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.toggle_fold(&fold, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.group_menu(events, account.clone(), menu_place.clone(), e.position, cx);
            }))
            .child(div().flex_1().min_w_0().truncate().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(words(name)))
            .child(Icon::default().path("icons/chevron-down.svg").with_size(px(13.)).text_color(theme.muted_foreground).rotate(radians(-std::f32::consts::FRAC_PI_2 * (1. - at))));
        let body = match moving {
            Some(_) => Some(v_flex().h(px(ROW_H * n * at)).overflow_hidden().opacity(at).children(rows).child(next_frame())),
            None if open => Some(v_flex().children(rows)),
            None => None,
        };
        v_flex().child(caption).children(body).into_any_element()
    }

    /// The sidebar's small month: its name between the ways to the months
    /// beside it, the days' letters, and the days, the week or the day
    /// shown marked, each with a dot where something is on it.
    fn render_mini(&mut self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let month = self.main.mini_month.unwrap_or(month_from(self.main.day, 0));
        let week_start = self.week_start();
        let step = |id: &'static str, icon: &'static str, by: i32, cx: &mut Context<Self>| {
            let key = format!("main-{id}");
            div()
                .id(id)
                .relative()
                .size(px(24.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .bg(theme.foreground.opacity(0.08 * lit(&key).0))
                .child(hover_layer(key))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    let from = this.main.mini_month.unwrap_or(month_from(this.main.day, 0));
                    this.main.mini_month = Some(month_from(from, by));
                    cx.notify();
                }))
                .child(Icon::default().path(icon).with_size(px(13.)).text_color(theme.muted_foreground))
        };
        let head = h_flex()
            .h(px(SIDE_BAND))
            .px(px(SIDE_LEAD))
            .items_center()
            .justify_between()
            .child(div().pl(px(4.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(words(day_text(Shape::Month, month))))
            .child(h_flex().gap(px(2.)).child(step("mini-before", "icons/chevron-left.svg", -1, cx)).child(step("mini-after", "icons/chevron-right.svg", 1, cx)));
        let letters = crate::sys::weekday_letters();
        let week = h_flex().px(px(8.)).children((0..7).map(|n| div().w(px(MINI_W)).flex().justify_center().text_size(px(10.5)).text_color(theme.muted_foreground).child(words(letters.get((n + usize::from(week_start)) % 7).cloned().unwrap_or_default()))));
        let (chosen, view, today) = (self.main.day, self.main.view, self.today);
        let week_of = |d: Day| d.plus(-i32::from((d.weekday() + 7 - week_start) % 7));
        let days = grid(month, week_start);
        let busy: Vec<bool> = days.iter().map(|d| !on_day(&self.events, &self.reminders, *d).is_empty()).collect();
        let rows = days.chunks(7).enumerate().map(|(r, row)| {
            // The week shown stands on one plate.
            let in_week = view == "week" && row.first().is_some_and(|d| week_of(*d) == week_of(chosen));
            h_flex().mx(px(8.)).rounded(px(7.)).when(in_week, |d| d.bg(theme.foreground.opacity(0.08))).children(row.iter().enumerate().map(|(c, day)| {
                let day = *day;
                let key = format!("main-mini-{}", day.number());
                let (is_chosen, is_today, inside) = (day == chosen && view != "week", day == today, day.month == month.month);
                let disc = if is_today { Some(theme.primary) } else if is_chosen { Some(theme.foreground.opacity(0.16)) } else { None };
                div()
                    .id(("mini", day.number() as usize))
                    .relative()
                    .w(px(MINI_W))
                    .h(px(MINI_H))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .child(hover_layer(key.clone()))
                    .child(div().absolute().top(px(2.)).left(px((MINI_W - 22.) / 2.)).size(px(22.)).rounded_full().bg(disc.unwrap_or(theme.foreground.opacity(0.08 * lit(&key).0))))
                    .child(div().relative().text_size(px(11.5)).line_height(px(14.)).text_color(if is_today { theme.primary_foreground } else { theme.foreground }).when(!inside, |d| d.opacity(0.4)).child(day.day.to_string()))
                    .child(div().relative().size(px(3.)).mt(px(1.)).rounded_full().when(busy[r * 7 + c] && !is_today, |d| d.bg(theme.muted_foreground)))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        if this.main.view == "reminders" {
                            this.main.view = "day";
                        }
                        this.main_choose(day, cx);
                    }))
            }))
        });
        v_flex().pb(px(8.)).child(head).child(week).children(rows).into_any_element()
    }

    /// The calendars by their account, each shown or not; the button to
    /// allow them while the system has not been asked.
    fn render_calendars(&mut self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut out: Vec<AnyElement> = Vec::new();
        if self.events_access == Access::Given {
            let mut accounts: Vec<String> = Vec::new();
            for s in &self.calendars {
                if !accounts.contains(&s.account) {
                    accounts.push(s.account.clone());
                }
            }
            for (n, account) in accounts.into_iter().enumerate() {
                let mine: Vec<Source> = self.calendars.iter().filter(|s| s.account == account).cloned().collect();
                let rows: Vec<AnyElement> = mine.iter().map(|s| self.source_row(true, s, theme, cx)).collect();
                let name = if account.is_empty() { t("Calendars").to_string() } else { account.clone() };
                let id = mine.first().map(|s| s.account_id.clone()).unwrap_or_default();
                out.push(self.group(format!("cal:{account}"), name, id, n == 0, rows, theme, cx));
            }
        }
        let ask = self.events_access == Access::Unasked || (self.events_access == Access::Refused && self.asks());
        if let Some(asks) = self.render_asks(&[(crate::sys::store::Kind::Events, ask)], cx) {
            out.push(div().px(px(SIDE_LEAD + SIDE_INSET)).child(asks).into_any_element());
        }
        v_flex().children(out).into_any_element()
    }

    /// The lists of reminders, those of all of them first, each with what
    /// is open in it; the button to allow them while the system has not
    /// been asked.
    fn render_lists(&mut self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let mut out: Vec<AnyElement> = Vec::new();
        if self.reminders_access == Access::Given || (!self.asks() && !self.lists.is_empty()) {
            let open: Vec<toki_core::agenda::Reminder> = self.reminders.iter().filter(|r| !r.done).cloned().collect();
            let today = self.today;
            let smart = [
                ("today", "icons/calendar.svg", phrase("Today"), open.iter().filter(|r| r.due.is_some_and(|d| d.on() <= today)).count()),
                ("scheduled", "icons/clock.svg", phrase("Scheduled"), open.iter().filter(|r| r.due.is_some()).count()),
            ];
            for (key, icon, name, n) in smart {
                out.push(self.list_row(key.to_string(), Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground).into_any_element(), t(name).to_string(), n, false, theme, cx));
            }
            // The lists by their account, as the calendars are.
            let lists = self.lists.clone();
            let mut accounts: Vec<String> = Vec::new();
            for s in &lists {
                if !accounts.contains(&s.account) {
                    accounts.push(s.account.clone());
                }
            }
            for account in accounts {
                let id = lists.iter().find(|s| s.account == account).map(|s| s.account_id.clone()).unwrap_or_default();
                let rows: Vec<AnyElement> = lists
                    .iter()
                    .filter(|s| s.account == account)
                    .map(|s| {
                        let n = open.iter().filter(|r| r.source == s.id).count();
                        let dot = div().size(px(10.)).rounded_full().bg(seen(color(s), theme)).into_any_element();
                        self.list_row(s.id.clone(), dot, s.title.clone(), n, true, theme, cx)
                    })
                    .collect();
                let name = if account.is_empty() { t("Lists").to_string() } else { account.clone() };
                out.push(self.group(format!("list:{account}"), name, id, false, rows, theme, cx));
            }
        }
        let ask = self.reminders_access == Access::Unasked || (self.reminders_access == Access::Refused && self.asks());
        if let Some(asks) = self.render_asks(&[(crate::sys::store::Kind::Reminders, ask)], cx) {
            out.push(div().px(px(SIDE_LEAD + SIDE_INSET)).child(asks).into_any_element());
        }
        v_flex().children(out).into_any_element()
    }

    /// A calendar: its tick in its color, filled while it is shown.
    fn source_row(&mut self, events: bool, s: &Source, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let hidden = if events { &self.cfg.calendar.hidden_calendars } else { &self.cfg.calendar.hidden_lists };
        let on = !hidden.contains(&s.id);
        let ink = seen(color(s), theme);
        let filled = self.motion.amount(&format!("main-shown-{}", s.id), on, cx);
        let at = filled.unwrap_or(if on { 1. } else { 0. });
        let id = s.id.clone();
        let key = format!("main-tick-{}", s.id);
        let (places, place, menu_id) = (self.main.places.clone(), format!("main:side-{}", s.id), s.id.clone());
        // Chosen, as the system's Calendar has it: on a plate, its name in
        // the heavier weight; a new event goes in it.
        let picked = self.main.calendar.as_deref() == Some(s.id.as_str());
        let row_key = format!("main-source-{}", s.id);
        let plated = self.motion.amount(&format!("main-picked-{}", s.id), picked, cx);
        let plate = plated.unwrap_or(if picked { 1. } else { 0. });
        let pick = s.id.clone();
        let name = self.rename_field(events, &s.id, cx).unwrap_or_else(|| div().flex_1().min_w_0().truncate().text_color(if on { theme.foreground.opacity(0.9) } else { theme.muted_foreground }).when(picked, |d| d.font_weight(FontWeight::SEMIBOLD)).child(words(s.title.clone())).into_any_element());
        // How it is kept, at its end: followed at an address, or shared.
        let kept = if s.subscribed { Some("icons/rss.svg") } else if !s.sharees.is_empty() || s.owner.is_some() { Some("icons/users.svg") } else { None };
        // Which calendars are shown is chosen once and seldom changed, so
        // the tick alone changes it, on a plate of its own under the
        // pointer; a press on the rest of the row chooses the calendar, and
        // two rename it.
        h_flex()
            .id(ElementId::Name(row_key.clone().into()))
            .relative()
            .h(px(ROW_H))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(place, b); }, |_, _, _, _| ()).absolute().inset_0())
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.source_menu(events, menu_id.clone(), e.position, cx);
            }))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                if e.click_count() == 2 {
                    this.begin_rename(true, pick.clone(), cx);
                } else {
                    this.main.calendar = Some(pick.clone());
                    this.remember_main(cx);
                    cx.notify();
                }
            }))
            .mx(px(SIDE_INSET))
            .px(px(SIDE_LEAD - SIDE_INSET))
            .gap(px(SIDE_GAP))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .bg(theme.foreground.opacity((0.06 * lit(&row_key).0).max(0.12 * plate)))
            .child(hover_layer(row_key))
            .when(plated.is_some(), |d| d.child(next_frame()))
            .child(
                div()
                    .id(ElementId::Name(key.clone().into()))
                    .relative()
                    .w(px(SIDE_COL))
                    .h(px(SIDE_COL))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .bg(theme.foreground.opacity(0.1 * lit(&key).0))
                    .child(hover_layer(key))
                    .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                let id = id.clone();
                this.edit(
                    move |c| {
                        let hidden = if events { &mut c.calendar.hidden_calendars } else { &mut c.calendar.hidden_lists };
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
                    .child(
                        div()
                            .relative()
                            .size(px(14.))
                            .rounded(px(4.))
                            .border_2()
                            .border_color(ink)
                            .child(div().absolute().top(px(-2.)).left(px(-2.)).size(px(14.)).rounded(px(4.)).bg(ink).opacity(at).flex().items_center().justify_center().child(Icon::default().path("icons/check.svg").with_size(px(10.)).text_color(crate::card::on_color(ink))))
                            .when(filled.is_some(), |d| d.child(next_frame())),
                    ),
            )
            .child(name)
            .children(kept.map(|icon| Icon::default().path(icon).with_size(px(13.)).text_color(theme.muted_foreground)))
            .into_any_element()
    }

    /// The field a calendar or a list is renamed in, where its name stands.
    fn rename_field(&self, events: bool, id: &str, cx: &mut Context<Self>) -> Option<AnyElement> {
        let r = self.main.renaming.as_ref().filter(|r| r.events == events && r.id == id)?;
        Some(
            div()
                .flex_1()
                .min_w_0()
                .h(px(22.))
                .px(px(5.))
                .flex()
                .items_center()
                .rounded(px(5.))
                .border_1()
                .border_color(gpui::hsla(0., 0., 0.5, 0.35))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                // Escape leaves the name as it was; Return and a press away keep what is typed.
                .capture_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                    if e.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.end_rename(false, cx);
                    }
                }))
                .child(gpui_component::input::Input::new(&r.input).appearance(false).bordered(false).px_0().with_size(gpui_component::Size::Small))
                .into_any_element(),
        )
    }

    /// A list of reminders, or one of all of them: chosen, the reminders'
    /// view shows it.
    fn list_row(&mut self, key: String, mark: AnyElement, name: String, n: usize, own: bool, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        // The list chosen keeps its plate while the calendar is shown: it
        // is what a press on the card brings back.
        let on = self.main.list == key;
        let hover = format!("main-list-{key}");
        let chosen = self.motion.amount(&format!("main-list-on-{key}"), on, cx);
        let plate = chosen.unwrap_or(if on { 1. } else { 0. });
        let pick = key.clone();
        let (places, place, menu_id) = (self.main.places.clone(), format!("main:side-{key}"), key.clone());
        h_flex()
            .id(ElementId::Name(hover.clone().into()))
            .relative()
            .h(px(28.))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(place, b); }, |_, _, _, _| ()).absolute().inset_0())
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.source_menu(false, menu_id.clone(), e.position, cx);
            }))
            .mx(px(SIDE_INSET))
            .px(px(SIDE_LEAD - SIDE_INSET))
            .gap(px(SIDE_GAP))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .bg(theme.foreground.opacity((0.08 * lit(&hover).0).max(0.12 * plate)))
            .child(hover_layer(hover))
            .when(chosen.is_some(), |d| d.child(next_frame()))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                if e.click_count() == 2 && own {
                    this.begin_rename(false, pick.clone(), cx);
                    return;
                }
                this.main.list = pick.clone();
                this.main_show("reminders", cx);
                this.remember_main(cx);
            }))
            .child(div().w(px(SIDE_COL)).flex_shrink_0().flex().justify_center().child(mark))
            .child(self.rename_field(false, &key, cx).unwrap_or_else(|| div().flex_1().min_w_0().truncate().text_color(theme.foreground.opacity(0.9)).when(on, |d| d.font_weight(FontWeight::SEMIBOLD)).child(words(name)).into_any_element()))
            .when(n > 0, |d| d.child(div().text_size(px(11.5)).text_color(theme.muted_foreground).child(n.to_string())))
            .into_any_element()
    }

    // -- the card's strip --------------------------------------------------------------------

    /// The card's strip: where the page is and the way to the pages beside
    /// it, Today, the views, something new, and the day's panel.
    fn render_card_strip(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view = self.main.view;
        let reminders = view == "reminders";
        let d = self.main.day;
        let title = match view {
            // The list's name stands over the list itself.
            "reminders" => String::new(),
            "day" => day_text(Shape::Long, d),
            "week" => {
                let first = d.plus(-i32::from((d.weekday() + 7 - self.week_start()) % 7));
                day_text(Shape::Month, first)
            }
            _ => day_text(Shape::Month, d),
        };
        let step = |id: &'static str, icon: &'static str, by: i32, tipped: &'static str, cx: &mut Context<Self>| {
            let key = format!("main-{id}");
            div()
                .id(id)
                .relative()
                .size(px(28.))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .cursor_pointer()
                .bg(theme.foreground.opacity(0.07 * lit(&key).0))
                .child(hover_layer(key))
                .managed_tooltip(move |window, cx| tip(tipped, window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.main_step(by, cx);
                }))
                .child(Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground))
        };
        let today_on = !reminders;
        let today = crate::widgets::small_pill("main-today", "icons/calendar.svg", t("Today"), crate::widgets::Press::Quiet, !today_on, &theme).when(today_on, |p| {
            p.managed_tooltip(|window, cx| tip(t("Today (⌘T)"), window, cx)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                let today = this.today;
                this.main_choose(today, cx);
            }))
        });
        let nav = h_flex()
            .gap(px(4.))
            .items_center()
            .when(!reminders, |d| d.child(step("main-before", "icons/chevron-left.svg", -1, "⌘[", cx)).child(step("main-after", "icons/chevron-right.svg", 1, "⌘]", cx)))
            .child(div().pl(px(6.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).whitespace_nowrap().child(words(title)));
        // Calendar and Reminders, as the menu bar's card has them; and
        // beside them, while the setting offers them, the calendar's
        // views, quiet while the reminders are shown and a press from
        // them back to the calendar.
        let mode = self.motion.segmented(
            "main-mode",
            vec![("calendar", "", t("Calendar").into()), ("reminders", "", t("Reminders").into())],
            if reminders { "reminders" } else { "calendar" },
            false,
            Rc::new(|this: &mut Self, key, _, cx| this.main_mode(key == "reminders", cx)),
            cx,
        );
        let scales = self.day_and_week().then(|| {
            let quiet = self.motion.amount("main-scales-quiet", reminders, cx);
            let at = quiet.unwrap_or(if reminders { 1. } else { 0. });
            div()
                .opacity(1. - 0.55 * at)
                .when(quiet.is_some(), |d| d.child(next_frame()))
                .child(self.motion.segmented(
                    "main-scale",
                    vec![("day", "", t("Day").into()), ("week", "", t("Week").into()), ("month", "", t("Month").into())],
                    self.main.scale,
                    false,
                    Rc::new(|this: &mut Self, key, _, cx| this.main_show(key, cx)),
                    cx,
                ))
        });
        // One width for both its words, in every language: the button
        // and those right of it stand where they are as the view changes.
        let turned = self.motion.amount("main-new-words", reminders, cx);
        let k = turned.unwrap_or(if reminders { 1. } else { 0. });
        let new = crate::widgets::steady_pill("main-new", "icons/plus.svg", vec![(t("New Event").into(), 1. - k), (t("New Reminder").into(), k)], crate::widgets::Press::Quiet, false, &theme)
            .when(turned.is_some(), |d| d.child(next_frame()))
            .managed_tooltip(|window, cx| tip(t("New (⌘N)"), window, cx))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.main_new(reminders, None, cx);
            }));
        let panel = self.motion.strip_button("main-panel", "icons/panel-right.svg", t("Day panel (⌥⌘I)"), self.main.panel, !reminders, |this: &mut Self, _, cx| this.toggle_panel(cx), cx);
        Self::drag_region(h_flex().h(TITLEBAR_H - FRAME).flex_shrink_0().px(px(10.)).gap(px(10.)).items_center().border_b_1().border_color(line(&theme)))
            .child(nav)
            .child(div().flex_1())
            .children(scales)
            .child(today)
            .child(mode)
            .child(new)
            .child(panel)
            .into_any_element()
    }

    /// A list's name in the reminders' view.
    pub(crate) fn list_name(&self, key: &str) -> String {
        match key {
            "today" => t("Today").into(),
            "scheduled" => t("Scheduled").into(),
            "all" => t("All").into(),
            id => self.lists.iter().find(|s| s.id == id).map_or_else(|| t("All").into(), |s| s.title.clone()),
        }
    }

    /// Something new from the main window: an event on `day` (the day
    /// chosen), or a reminder in the list shown, beside where it goes.
    pub(crate) fn main_new(&mut self, reminder: bool, day: Option<Day>, cx: &mut Context<Self>) {
        self.main_new_with(reminder, day, None, None, cx);
    }

    /// Something new in that calendar or list, from the sidebar's menu,
    /// beside its row there.
    pub(crate) fn main_new_in(&mut self, reminder: bool, source: Option<String>, place: String, cx: &mut Context<Self>) {
        self.main_new_with(reminder, None, source, Some(place), cx);
    }

    fn main_new_with(&mut self, reminder: bool, day: Option<Day>, source: Option<String>, place: Option<String>, cx: &mut Context<Self>) {
        let day = day.unwrap_or(self.main.day);
        let (calendar, list) = self.defaults.clone();
        let first = |sources: &[Source], default: Option<String>| default.filter(|d| sources.iter().any(|s| s.id == *d && s.writable)).or_else(|| sources.iter().find(|s| s.writable).map(|s| s.id.clone())).unwrap_or_default();
        let (target, draft) = if reminder {
            let chosen = source.clone().unwrap_or_else(|| self.main.list.clone());
            let mut d = toki_core::edit::ReminderDraft::new_on((chosen == "today").then_some(self.today), first(&self.lists, list));
            if self.lists.iter().any(|s| s.id == chosen && s.writable) {
                d.list = chosen;
            }
            (crate::edit::Target::NewReminder, crate::edit::Draft::Reminder(d))
        } else {
            let now = crate::sys::moment(crate::sys::now());
            let mut d = toki_core::edit::EventDraft::new_on(day, now, first(&self.calendars, calendar));
            // In the calendar asked for, else the one chosen in the sidebar.
            if let Some(id) = source.or_else(|| self.main.calendar.clone()).filter(|id| self.calendars.iter().any(|s| s.id == *id && s.writable)) {
                d.calendar = id;
            }
            (crate::edit::Target::NewEvent, crate::edit::Draft::Event(d))
        };
        // Beside the place asked from, the day's place on the page, or the
        // button that asked.
        let place = place.into_iter().chain([format!("main:day-{}", day.number()), "main:new".to_string()]).find(|k| self.main.places.borrow().contains_key(k)).unwrap_or_else(|| "main:new".into());
        self.open_editor(place, target, None, draft, cx);
    }

    // -- the day's panel ---------------------------------------------------------------------

    /// The day chosen, whole: its name, its lunar date with its festivals
    /// and term, and everything on it.
    fn render_panel(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.main.panel && self.main.view != "reminders";
        let moving = self.motion.amount("main-panel-in", shown, cx);
        let at = moving.unwrap_or(if shown { 1. } else { 0. });
        if at <= 0. {
            return None;
        }
        let theme = cx.theme().clone();
        let d = self.main.day;
        let mut almanac: Vec<String> = Lunar::of(d).map(|l| l.full()).into_iter().collect();
        almanac.extend(festivals(d).into_iter().map(String::from));
        almanac.extend(solar_term(d).map(String::from));
        let lunar = self.lunar();
        let head = v_flex()
            .px(px(18.))
            .pt(px(16.))
            .pb(px(10.))
            .gap(px(2.))
            .child(div().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(day_text(Shape::Month, d))))
            .child(h_flex().gap(px(10.)).items_baseline().child(div().text_size(px(34.)).line_height(px(40.)).font_weight(FontWeight::SEMIBOLD).text_color(if d == self.today { theme.primary } else { theme.foreground }).child(d.day.to_string())).child(div().text_size(px(14.)).text_color(theme.muted_foreground).child(words(weekday_name(d)))))
            .when(lunar && !almanac.is_empty(), |h| h.child(div().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(almanac_text(&almanac.join(" · "))))));
        let items: Vec<crate::views::Owned> = on_day(&self.events, &self.reminders, d).into_iter().map(|i| match i {
            Item::Event(e) => crate::views::Owned::Event(e.clone()),
            Item::Reminder(r) => crate::views::Owned::Reminder(r.clone()),
        }).collect();
        let rows: Vec<AnyElement> = items.into_iter().map(|i| self.panel_row(i, &theme, cx)).collect();
        let empty = rows.is_empty();
        self.scrollers.name(&self.main.panel_scroll);
        let list = v_flex()
            .id("main-panel-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.main.panel_scroll)
            .px(px(12.))
            .pb(px(16.))
            .gap(px(4.))
            .children(rows)
            .when(empty, |l| l.child(div().px(px(6.)).py(px(10.)).text_color(theme.muted_foreground).child(words(t("Nothing on this day")))));
        let places = self.main.places.clone();
        Some(
            div()
                .w(px(PANEL_W * at))
                .h_full()
                .flex_shrink_0()
                .overflow_hidden()
                .border_l_1()
                .border_color(line(&theme))
                .when(moving.is_some(), |d| d.child(next_frame()))
                .child(
                    v_flex()
                        .w(px(PANEL_W))
                        .h_full()
                        .opacity(at)
                        .child(canvas(move |b, _, _| { places.borrow_mut().insert("main:new".into(), Bounds::new(b.origin, size(b.size.width, px(60.)))); }, |_, _, _, _| ()).absolute().inset_0())
                        .child(head)
                        .child(list),
                )
                .into_any_element(),
        )
    }

    /// A row of the day's panel: when, a bar in its calendar's color, its
    /// name and place; a reminder with its tick.
    fn panel_row(&mut self, item: crate::views::Owned, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let (key, title, when, ink, place, struck) = match &item {
            crate::views::Owned::Event(e) => {
                let ink = self.source(&e.source).map_or(theme.muted_foreground, |s| seen(color(s), theme));
                let when = match e.hours_on(self.main.day) {
                    (None, None) => t("All day").to_string(),
                    (Some(a), Some(b)) if a != b => format!("{} – {}", time_text(a), time_text(b)),
                    (Some(a), _) => time_text(a),
                    (None, Some(b)) => format!("… {}", time_text(b)),
                };
                (event_key(e), crate::card::named(e.title.clone()), when, ink, e.location.clone(), e.canceled)
            }
            crate::views::Owned::Reminder(r) => {
                let ink = self.source(&r.source).map_or(theme.muted_foreground, |s| seen(color(s), theme));
                let when = r.due.and_then(|d| d.minute()).map_or_else(|| t("All day").to_string(), time_text);
                (row_key(r), crate::card::marked_title(r), when, ink, None, r.done)
            }
        };
        self.thing_plate(format!("main:panel-{key}"), key, title, Some(when), ink, place, struck, theme, cx)
    }

    /// A thing on the page that opens its details at a press, its editor at
    /// two, and its menu at a right click: a plate in its calendar's color.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn thing_plate(&mut self, place: String, key: String, title: String, when: Option<String>, ink: Hsla, sub: Option<String>, struck: bool, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let hover = format!("main-thing-{place}");
        let shown = self.motion.amount(&format!("main-open-{place}"), open, cx).unwrap_or(if open { 1. } else { 0. });
        let dark = theme.mode.is_dark();
        let ground = mix(ink.opacity(if dark { 0.2 } else { 0.13 }), ink.opacity(if dark { 0.3 } else { 0.21 }), lit(&hover).0.max(shown));
        let (places, at, pressed, menu_key) = (self.main.places.clone(), place.clone(), key.clone(), key.clone());
        let anchor = place.clone();
        h_flex()
            .id(ElementId::Name(place.clone().into()))
            .relative()
            .items_start()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(8.))
            .py(px(6.))
            .rounded(px(8.))
            .bg(ground)
            .cursor_pointer()
            .child(hover_layer(hover))
            .when(shown > 0. && shown < 1., |d| d.child(next_frame()))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(at, b); }, |_, _, _, _| ()).absolute().inset_0())
            .child(div().absolute().left(px(5.)).top(px(6.)).bottom(px(6.)).w(px(3.)).rounded_full().bg(ink))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                if e.click_count() == 2 {
                    this.end_detail(cx);
                    this.main_edit(pressed.clone(), anchor.clone(), cx);
                } else {
                    this.main_open(pressed.clone(), anchor.clone(), cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.row_menu(menu_key.clone(), e.position, cx);
                if let Some(m) = this.menus.open.as_mut() {
                    m.what = "main";
                }
            }))
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(13.)).line_height(px(17.)).when(struck, |d| d.line_through().opacity(0.5)).line_clamp(2).text_ellipsis().child(words(title)))
                    .children(when.map(|w| div().text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).child(words(w))))
                    .children(sub.map(|s| div().text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).truncate().child(words(s)))),
            )
            .into_any_element()
    }

    /// A thing's details beside its place on the page.
    pub(crate) fn main_open(&mut self, key: String, place: String, cx: &mut Context<Self>) {
        if self.detail.as_ref().is_some_and(|d| d.key == key) {
            self.end_detail(cx);
            return;
        }
        let Some(beside) = self.main_beside(&place, cx) else { return };
        self.end_detail(cx);
        self.open_beside(key, beside, None, false, cx);
    }

    /// A thing's editor beside its place on the page.
    pub(crate) fn main_edit(&mut self, key: String, place: String, cx: &mut Context<Self>) {
        self.main_anchor = Some(place);
        self.begin_edit(key, cx);
        self.main_anchor = None;
    }
}

/// A day's name of the week, in the window's language.
pub(crate) fn weekday_name(d: Day) -> String {
    day_text(Shape::Weekday, d)
}


