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

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, IconName, Root, Sizable as _};

use toki_core::agenda::{Access, Source};
use toki_core::config::Config;
use toki_core::day::{grid, month_from, Day};

use crate::card::{line, seen};
use crate::detail::Beside;
use crate::fonts::words;
use crate::i18n::{phrase, t};
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{color, event_key, row_key, OpenSettings, Toki};
use crate::ui_state::{Rect, UiState};
use crate::widgets::{Lights as _, hover_layer, lit, mix, next_frame, page_in, round_corners, swallow_click, tip, Glide, SLIDE};

use gpui_component::input;

actions!(toki_main, [ToggleSidebar, ShowCalendar, ShowDay, ShowWeek, ShowMonth, ShowYear, ShowReminders, Search, PageBefore, PageAfter, GoToday, DayBefore, DayAfter, WeekBefore, WeekAfter, OpenMain, NewCalendar, NewSubscription, NewList, NewReminder, GoToDate, Import, Export, Print, Duplicate, EditOpen, DeleteOpen]);

/// The main window's own keys.
pub const CONTEXT: &str = "Main";

/// The window's ground shows this far around the card.
pub const FRAME: Pixels = px(4.);
/// The card's corner: the window's less the frame's band.
pub const CARD_R: Pixels = px(12.);
/// The card's top strip, where the traffic lights and the strip's buttons
/// stand on one line.
pub const TITLEBAR_H: Pixels = px(48.);
/// The head's line's ends, as far from the card's edge as its buttons
/// stand from its top.
const EDGE: f32 = 7.;
const TRAFFIC_W: Pixels = px(85.);
const STRIP_BTN: Pixels = px(26.);
pub const SIDEBAR_W: Pixels = px(268.);
/// The least and the most the sidebar's edge is dragged to, and where,
/// dragged on past the least, it folds to the rail (Onyx's).
const SIDEBAR_MIN: Pixels = px(240.);
const SIDEBAR_MAX: Pixels = px(400.);
const SIDEBAR_FOLD_AT: Pixels = px(170.);
/// The strip over the sidebar's edge that takes the drag.
const SIDEBAR_GRIP: Pixels = px(8.);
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
/// At a row's right, past the scroll bar's place (4 from the edge, 6 wide).
const SIDE_END: f32 = 8.;
const SIDE_BAND: f32 = 36.;
const PICTURE: f32 = 28.;
/// A calendar or a list being dragged in the sidebar, drawn under the
/// pointer as its dot and its name.
#[derive(Clone)]
pub(crate) struct SourceDrag {
    id: String,
    account: String,
    events: bool,
    name: SharedString,
    color: Hsla,
    /// As the row draws it: its tick filled (a calendar shown), or a dot
    /// (a list); the mark at its end; as wide as the row, where it was.
    tick: Option<bool>,
    kept: Option<&'static str>,
    width: f32,
    /// The sidebar's own colors: its row lifted, its edge, its words.
    ground: Hsla,
    edge: Hsla,
    ink: Hsla,
    muted: Hsla,
    font: Font,
}

impl Render for SourceDrag {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let ink = self.color;
        let mark = match self.tick {
            Some(on) => div()
                .size(px(14.))
                .rounded(px(4.))
                .border_2()
                .border_color(ink)
                .when(on, |d| d.bg(ink).flex().items_center().justify_center().child(Icon::default().path("icons/check.svg").with_size(px(10.)).text_color(crate::card::on_color(ink))))
                .into_any_element(),
            None => div().size(px(10.)).rounded_full().bg(ink).into_any_element(),
        };
        let _ = theme;
        // The row as the sidebar draws it, on a plate a little lighter
        // than the sidebar, lifted by its shadow.
        h_flex()
            .w(px(self.width))
            .h(px(ROW_H))
            .px(px(SIDE_LEAD - SIDE_INSET))
            .gap(px(SIDE_GAP))
            .items_center()
            .rounded(px(7.))
            .bg(self.ground)
            .border_1()
            .border_color(self.edge)
            .shadow_md()
            .font(self.font.clone())
            .text_size(px(13.))
            .text_color(self.ink)
            .child(div().w(px(SIDE_COL)).flex_shrink_0().flex().justify_center().child(mark))
            .child(div().flex_1().min_w_0().truncate().child(self.name.clone()))
            .children(self.kept.map(|icon| Icon::default().path(icon).with_size(px(13.)).text_color(self.muted)))
    }
}

/// A row of the sidebar's cards, and an account's name over its group.
const ROW_H: f32 = 28.;
const GROUP_H: f32 = 26.;
/// The narrowest the calendar is drawn: a week's seven columns with room
/// for a name in each, and the head's controls in one line.
pub const CONTENT_MIN: f32 = 600.;
/// The narrowest page the window lets itself down to: the year's twelve
/// months, four to a row, with their days apart, and a week's names whole
/// enough to read. Beside the sidebar and the panel the calendar may be as
/// narrow as `CONTENT_MIN` before they give way.
const PAGE_MIN: f32 = 760.;
/// The smallest window: the rail and that page, and the year's eighteen
/// weeks tall enough to hold a day's number and its dots.
pub const MIN_W: Pixels = px(56. + 4. + PAGE_MIN);
pub const MIN_H: Pixels = px(680.);
/// The day's panel at the card's right.
pub(crate) const PANEL_W: f32 = 300.;
/// The room between the rows of the day's panel.
const PANEL_ROW_GAP: f32 = 4.;
/// About how tall one is before it is drawn.
const PANEL_ROW_GUESS: f32 = 54.;
/// A day of the sidebar's month.
const MINI_H: f32 = 30.;
/// The small month's discs: today's, the chosen day's plate, a hover's.
const MINI_DISC: f32 = 27.;
/// Where every day's number's line stands in its row of the small month,
/// as the card's do: the ink of its digits (9 tall), a gap of 3 and the
/// room of its dots (3), in the disc's middle, as measured in a shot. A day
/// without dots keeps its number where its row's others are.
const MINI_NUMBER_TOP: f32 = MINI_H / 2. - 10.;
/// Where its dots stand under the number's line's top.
const MINI_DOTS_UNDER: f32 = 14.5;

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
    /// Where in the hours an event was last asked for: the day, how far across
    /// it, and how many hours down.
    pub(crate) asked_at: Option<(Day, f32, f32)>,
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
    /// A calendar or list being dragged: the row it would go beside, and
    /// whether above it.
    pub drop_at: Option<(String, bool)>,
    /// How much of the sidebar is out, on its way or at rest: 1 beside the
    /// content, 0 folded to its rail.
    side: Glide,
    /// The window too narrow for them: the day's panel put away, and then
    /// the sidebar folded to its rail, the person's choice kept for when it
    /// is wide again (`fit_width`).
    panel_squeezed: bool,
    side_squeezed: bool,
    /// The sidebar's width, and whether its edge is held.
    pub side_w: Pixels,
    pub side_drag: bool,
    /// The day's panel at the card's right, and its coming or going.
    /// When the page last turned, and which way, so it slides in from
    /// that side.
    pub turned: Option<(Instant, f32)>,
    /// The month of the sidebar's small month, when it is not the day's.
    pub mini_month: Option<Day>,
    /// The small month as last drawn, its month and the day on its plate,
    /// and since when its month turned (which way) and its plate slid
    /// (from which day), as the card's month has them.
    pub mini_shown: Option<(Day, Day)>,
    pub mini_turned: Option<(Instant, f32)>,
    pub mini_slid: Option<(Instant, Option<Day>)>,
    /// Its weeks' height, opening and shutting as a month has more or fewer.
    pub mini_h: crate::bubble::Grow,
    /// The colors of what is on each of its days, made once a change
    /// (`Toki::arrange`) and never as a frame is drawn.
    pub mini_dots: Option<(Day, Vec<Vec<Hsla>>)>,
    /// The same for each month of the year's page, by its year.
    pub year_dots: Option<(i32, Vec<Vec<Vec<Hsla>>>)>,
    /// The year's sums for the panel, made once a change (`panel.rs`).
    pub year_sums: Option<crate::panel::YearSums>,
    /// The search over the page, open, its field once made, what it found
    /// of the events for the words asked last, and its list's scroll.
    pub search_open: bool,
    pub search_input: Option<Entity<gpui_component::input::InputState>>,
    pub search_hits: Vec<toki_core::agenda::Event>,
    pub search_asked: u64,
    /// The same for the store's thread, which passes over a search that
    /// another letter has made old.
    pub search_latest: std::sync::Arc<std::sync::atomic::AtomicU64>,
    /// The list made of what was found (`pages.rs`), and of what: the answers
    /// so far and the reminders' last change.
    pub search_answers: u64,
    pub search_list: std::cell::RefCell<Option<(u64, u64, Rc<Vec<crate::views::Owned>>)>>,
    /// The reminders ticked off that the page's list has (`tasks.rs`), kept
    /// with what they were found by.
    pub done_list: std::cell::RefCell<Option<(crate::tasks::DoneOf, Rc<Vec<crate::tasks::Done>>)>>,
    pub search_scroll: ScrollHandle,
    /// Which of the things found the keys are on.
    pub search_at: usize,
    /// How tall each row of the panel's and the reminders' lists was, as last
    /// drawn, for those out of sight.
    pub tall: HashMap<String, f32>,
    /// The reminders ticked off show at their list's foot.
    pub completed: bool,
    /// The rail's section plate, by which of the sections it stands at or
    /// slides to; and the section's card flown out beside the rail.
    pub rail_at: Option<Glide>,
    pub rail_fly: bool,
    /// The day's panel, coming up whole as the day chosen changes.
    pub panel_day: crate::card::Comes<(&'static str, Day)>,
    /// This window's own router: with one for both, the card's drawing put
    /// its scrollers in this one's list, at the card's places.
    pub scrollers: Rc<crate::scroll::Scrollers>,
    pub focus: FocusHandle,
    pub ground: Cell<Option<Hsla>>,
    pub bounds_saved: Option<Instant>,
    /// The window's top left on the screens, as last drawn.
    pub origin: Cell<Point<Pixels>>,
    /// Where each thing a press opens the details of was drawn, in the
    /// window, by its key.
    pub places: crate::widgets::Places,
    pub side_scroll: ScrollHandle,
    pub list_scroll: ScrollHandle,
    pub page_scroll: ScrollHandle,
    pub panel_scroll: ScrollHandle,
    /// Where the day's rows begin in the panel's scrolled list, at its last
    /// frame: a row away from what shows is a box of its height.
    pub panel_rows_top: Rc<Cell<f32>>,
    pub grid: Rc<Cell<Bounds<Pixels>>>,
    /// The first hour the page of hours shows and how tall each is, its
    /// first and its last, and those kept while something is carried.
    pub hours: Cell<(u16, f32)>,
    pub hours_shown: Cell<(u16, u16)>,
    pub hours_held: Option<(u16, u16)>,
    /// What is in the hand (`carry.rs`); that a press was one that let go of
    /// it; and a repeating event let go, waiting on which of its times.
    /// Go to Date's card, and the one going (`goto.rs`).
    pub goto: Option<crate::goto::GoTo>,
    pub goto_gone: Option<(crate::goto::GoTo, Instant)>,
    pub carry: Option<crate::carry::Carry>,
    pub carried: bool,
    pub waiting: Option<crate::carry::Waiting>,
    /// How tall the window's inside was at its last frame.
    pub view_h: Cell<f32>,
    /// Where the calendar's page is, which the wheel turns, a page a
    /// stroke.
    pub page_at: Rc<Cell<Bounds<Pixels>>>,
    pub turns: crate::scroll::Turns,
    /// The weather beside the calendar (`weather.rs`), and its hours'
    /// scroller.
    pub weather: crate::weather::Weather,
    pub weather_scroll: ScrollHandle,
    /// The weather's card open at its whole, or closed to its line.
    pub weather_open: bool,
    /// The month the year's chart says the numbers of, under the pointer.
    pub climate_month: Option<usize>,
}

impl Main {
    pub fn new(today: Day, cx: &mut App) -> Self {
        let _ = &cx;
        let ui = UiState::load();
        let view = match ui.view.as_deref() {
            Some("week") => "week",
            Some("day") => "day",
            Some("reminders") => "reminders",
            Some("year") => "year",
            _ => "month",
        };
        let scale = match ui.scale.as_deref().unwrap_or(view) {
            "week" => "week",
            "day" => "day",
            "year" => "year",
            _ => "month",
        };
        Self {
            asked_at: None,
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
            drop_at: None,
            panel_squeezed: false,
            side_squeezed: false,
            side: Glide::rest(if ui.sidebar_open.unwrap_or(true) { 1. } else { 0. }, SLIDE),
            side_w: ui.sidebar_w.map(px).unwrap_or(SIDEBAR_W).clamp(SIDEBAR_MIN, SIDEBAR_MAX),
            side_drag: false,
            turned: None,
            mini_month: None,
            mini_shown: None,
            mini_turned: None,
            mini_slid: None,
            mini_h: crate::bubble::Grow::default(),
            mini_dots: None,
            year_dots: None,
            year_sums: None,
            panel_day: crate::card::Comes::new(("month", today)),
            rail_at: None,
            rail_fly: false,
            search_open: false,
            search_input: None,
            search_hits: Vec::new(),
            search_asked: 0,
            search_latest: Default::default(),
            search_answers: 0,
            search_list: Default::default(),
            done_list: Default::default(),
            search_scroll: ScrollHandle::new(),
            search_at: 0,
            tall: HashMap::new(),
            completed: false,
            scrollers: Rc::default(),
            focus: cx.focus_handle(),
            ground: Cell::new(None),
            bounds_saved: None,
            origin: Cell::new(Point::default()),
            places: Rc::default(),
            side_scroll: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            page_scroll: ScrollHandle::new(),
            panel_scroll: ScrollHandle::new(),
            panel_rows_top: Rc::default(),
            grid: Rc::default(),
            hours: Cell::new((0, 1.)),
            hours_shown: Cell::new((0, 24)),
            hours_held: None,
            goto: None,
            goto_gone: None,
            carry: None,
            carried: false,
            waiting: None,
            view_h: Cell::new(800.),
            page_at: Rc::default(),
            turns: Default::default(),
            weather: Default::default(),
            weather_scroll: ScrollHandle::new(),
            weather_open: ui.weather_open.unwrap_or(false),
            climate_month: None,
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
        crate::set_menus(cx);
        self.mind_the_day(cx);
        if let Some(h) = self.main.window {
            if h.update(cx, |_, window, _| window.activate_window()).is_ok() {
                cx.activate(true);
                return;
            }
        }
        let weak = cx.entity().downgrade();
        cx.defer(move |cx| {
            let bounds = remembered(cx).unwrap_or_else(|| Bounds::centered(None, size(px(1180.), px(780.)), cx));
            let opened = cx.open_window_sync(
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
                        // What the window remembers is written as it closes; that
                        // it has gone is heard for every way it goes (`main.rs`).
                        let asked = weak.clone();
                        window.on_window_should_close(cx, move |window, cx| {
                            let _ = asked.update(cx, |m, _| m.save_main(window));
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
    }

    /// The main window has gone. Toki stays, in the Dock and the menu bar,
    /// and a press on its Dock icon opens the window again: on today, with the
    /// search and all else asked for a moment put away. A person who opens a
    /// calendar expects today, and was shown the month they had looked at days
    /// before (the owner's decision, December 29, 2026).
    pub(crate) fn main_closed(&mut self, cx: &mut Context<Self>) {
        self.carry_back(cx);
        self.end_rename(true, false, cx);
        self.put_by(true, cx);
        let today = self.today;
        let m = &mut self.main;
        m.window = None;
        m.day = today;
        (m.mini_month, m.mini_shown, m.turned) = (None, None, None);
        // Their fields belong to the window that has gone.
        (m.search_open, m.search_input, m.search_at) = (false, None, 0);
        m.search_hits.clear();
        (*m.search_list.borrow_mut(), *m.done_list.borrow_mut()) = (None, None);
        (m.goto, m.goto_gone) = (None, None);
        (m.rail_fly, m.side_drag, m.completed) = (false, false, false);
        m.places.borrow_mut().clear();
        for scroll in [&m.list_scroll, &m.side_scroll, &m.page_scroll, &m.panel_scroll] {
            scroll.set_offset(point(px(0.), px(0.)));
        }
        if self.menus.open.as_ref().is_some_and(|m| m.what == "main") {
            self.menus.close(cx);
            self.menu_on = None;
        }
        cx.notify();
    }

    /// The window the details stand by closed, by a key pressed in them.
    pub(crate) fn close_beside(&mut self, cx: &mut Context<Self>) {
        if !self.detail.as_ref().is_some_and(|d| d.in_main()) {
            return self.close(cx);
        }
        let (Some(h), me) = (self.main.window, cx.weak_entity()) else { return };
        cx.defer(move |cx| {
            let _ = h.update(cx, |_, window, cx| {
                let _ = me.update(cx, |m, _| m.save_main(window));
                window.remove_window();
            });
        });
    }

    /// What the main window remembers, written now.
    pub(crate) fn save_main(&self, window: &Window) {
        let mut ui = UiState::load();
        if let WindowBounds::Windowed(b) = window.window_bounds() {
            ui.window = Some(Rect { x: f32::from(b.origin.x), y: f32::from(b.origin.y), w: f32::from(b.size.width), h: f32::from(b.size.height) });
        }
        ui.sidebar_open = Some(self.main.side_open);
        ui.sidebar_w = Some(f32::from(self.main.side_w));
        ui.view = Some(self.main.view.to_string());
        ui.list = Some(self.main.list.clone());
        ui.calendar = self.main.calendar.clone();
        ui.save();
    }

    pub(crate) fn remember_main(&self, cx: &mut Context<Self>) {
        let Some(h) = self.main.window else { return };
        let (side, side_w, view, scale, folded, list, calendar, weather_open) = (self.main.side_open, f32::from(self.main.side_w), self.main.view, self.main.scale, self.main.folded.clone(), self.main.list.clone(), self.main.calendar.clone(), self.main.weather_open);
        cx.defer(move |cx| {
            let _ = h.update(cx, |_, window, _| {
                let mut ui = UiState::load();
                if let WindowBounds::Windowed(b) = window.window_bounds() {
                    ui.window = Some(Rect { x: f32::from(b.origin.x), y: f32::from(b.origin.y), w: f32::from(b.size.width), h: f32::from(b.size.height) });
                }
                ui.sidebar_open = Some(side);
                ui.sidebar_w = Some(side_w);
                ui.view = Some(view.to_string());
                ui.scale = Some(scale.to_string());
                ui.folded = folded;
                ui.list = Some(list);
                ui.calendar = calendar;
                ui.weather_open = Some(weather_open);
                ui.save();
            });
        });
    }

    // -- going through the days ------------------------------------------------------------

    /// Another view: the month, the week, the day or the reminders.
    pub(crate) fn main_show(&mut self, view: &'static str, cx: &mut Context<Self>) {
        if matches!(view, "day" | "week" | "month" | "year") {
            self.main.scale = view;
        }
        if self.main.view != view {
            self.main.view = view;
            if view == "year" {
                let day = self.main.day;
                self.read_around(day, cx);
            }
            self.leave_detail(cx);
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
    /// No calendar chosen: a new event goes in the default one.
    fn choose_no_calendar(&mut self, cx: &mut Context<Self>) {
        if self.main.calendar.take().is_some() {
            self.remember_main(cx);
            cx.notify();
        }
    }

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

    /// The calendar's view: the last one chosen.
    pub(crate) fn scale(&self) -> &'static str {
        self.main.scale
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

    /// A day chosen in the main window, its page turned to it. A press on
    /// the day already chosen puts the details or the editor away, as one
    /// on any other day does; an editor with words in it stays.
    pub(crate) fn main_choose(&mut self, day: Day, cx: &mut Context<Self>) {
        if day == self.main.day {
            self.leave_detail(cx);
            return;
        }
        let page = |d: Day, v: &str| match v {
            "week" => d.plus(-i32::from((d.weekday() + 7 - self.week_start()) % 7)).number(),
            "day" => d.number(),
            "year" => d.year,
            _ => month_from(d, 0).number(),
        };
        let view = self.main.view;
        let (from, to) = (page(self.main.day, view), page(day, view));
        if from != to {
            self.main.turned = Some((Instant::now(), if to > from { 1. } else { -1. }));
        }
        self.main.day = day;
        self.main.mini_month = None;
        self.leave_detail(cx);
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
            "year" => {
                let m = month_from(Day::new(d.year + by, d.month, 1), 0);
                Day::new(m.year, m.month, d.day.min(month_from(m, 1).plus(-1).day))
            }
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

    /// The wheel over the calendar's page: down or to the right goes on a
    /// page, as the button after Today does, one a stroke.
    pub(crate) fn main_wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        if let Some(by) = self.main.turns.hear(e, true) {
            self.main_step(by, cx);
        }
    }

    /// What the window's width has room for. The calendar is never
    /// narrower than `CONTENT_MIN`: a window too narrow for it beside the
    /// sidebar and the day's panel puts the panel away first, then folds
    /// the sidebar to its rail, each with its own motion; widened again,
    /// each comes back. The window goes no narrower than the rail and the
    /// calendar (`MIN_W`). The person's own choices are left as they are.
    fn fit_width(&mut self, w: f32) {
        let (side, panel, frame) = (f32::from(self.main.side_w), PANEL_W, f32::from(FRAME));
        let open = self.main.side_open;
        let beside = if open { side } else { f32::from(RAIL_W) };
        self.main.panel_squeezed = w - beside - frame < CONTENT_MIN + panel;
        let squeezed = open && w - side - frame < CONTENT_MIN;
        if squeezed != self.main.side_squeezed {
            self.main.side_squeezed = squeezed;
            self.main.side.head(if squeezed { 0. } else { 1. });
        }
    }

    pub(crate) fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.main.rail_fly = false;
        // Folded by a narrow window: the window widens to hold it, where
        // the screen has the room.
        if self.main.side_open && self.main.side_squeezed {
            let need = self.main.side_w + FRAME + px(CONTENT_MIN);
            if let Some(h) = self.main.window {
                let _ = h.update(cx, |_, window, _| {
                    let now = window.bounds().size;
                    window.resize(size(now.width.max(need + px(1.)), now.height));
                });
            }
            return;
        }
        self.main.side_open = !self.main.side_open;
        self.main.side.head(if self.main.side_open { 1. } else { 0. });
        self.remember_main(cx);
        cx.notify();
    }


    /// The pointer moved with the sidebar's edge held: the sidebar is as
    /// wide as where the pointer is, between its least and most, and folds
    /// to the rail once the pointer is well left of the least; brought back
    /// out in the same drag, or dragged out from the rail, it is there
    /// again. Whether the move was the edge's.
    fn side_drag_to(&mut self, e: &MouseMoveEvent, cx: &mut Context<Self>) -> bool {
        if !self.main.side_drag {
            return false;
        }
        if e.pressed_button != Some(MouseButton::Left) {
            self.side_drag_end(cx);
            return false;
        }
        let open = e.position.x >= SIDEBAR_FOLD_AT;
        if open != self.main.side_open {
            self.toggle_sidebar(cx);
        }
        if open {
            self.main.side_w = e.position.x.clamp(SIDEBAR_MIN, SIDEBAR_MAX).round();
            cx.notify();
        }
        true
    }

    fn side_drag_end(&mut self, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.main.side_drag) {
            self.remember_main(cx);
            cx.notify();
        }
    }

    /// The strip over the sidebar's edge, or the rail's while it is folded,
    /// that takes the drag; a double click puts the sidebar back at its
    /// own width, out. A line of the accent lights on the edge under the
    /// pointer and while it is held, and the pointer keeps its look
    /// wherever the drag takes it.
    fn render_side_grip(&self, edge: Pixels, cx: &mut Context<Self>) -> impl IntoElement {
        let line = cx.theme().primary.opacity(0.55);
        let held = self.main.side_drag;
        let on = if held { 1. } else { lit("main-side-grip") };
        div()
            .id("main-side-grip")
            .absolute()
            .top(FRAME + CARD_R)
            .bottom(FRAME + CARD_R)
            .left(edge - SIDEBAR_GRIP / 2.)
            .w(SIDEBAR_GRIP)
            .occlude()
            .cursor(CursorStyle::ResizeLeftRight)
            .child(hover_layer("main-side-grip"))
            .on_mouse_down(MouseButton::Left, cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                if ev.click_count == 2 {
                    this.main.side_drag = false;
                    this.main.side_w = SIDEBAR_W;
                    if !this.main.side_open {
                        this.toggle_sidebar(cx);
                    }
                    this.remember_main(cx);
                } else {
                    this.main.side_drag = true;
                }
                cx.notify();
            }))
            .child(div().absolute().top_0().bottom_0().left(SIDEBAR_GRIP / 2. - px(1.)).w(px(2.)).rounded(px(1.)).bg(line.opacity(line.a * on)))
            .when(held, |d| d.child(canvas(|_, _, _| (), |_, _, window, _| window.set_window_cursor_style(CursorStyle::ResizeLeftRight)).absolute().size_0()))
    }

    /// How much of the sidebar is beside the content, from 0 to 1.
    fn side_t(&self) -> f32 {
        self.main.side.now()
    }

    /// The details beside a place the main window drew, on the screens.
    pub(crate) fn main_beside(&self, key: &str, cx: &App) -> Option<Beside> {
        let _ = (self.main.window?, cx);
        let at = self.main.places.borrow().get(key).copied()?;
        // The day's panel stands at the window's right: its things open
        // over the page.
        Some(Beside::main(self.main.origin.get(), at, key.starts_with("main:panel-")))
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
            let (accent, on) = crate::look::on_frame(&self.cfg.app.accent);
            theme.primary = Rgba::try_from(accent).map(Hsla::from).unwrap_or(theme.primary);
            theme.primary_foreground = Rgba::try_from(on).map(Hsla::from).unwrap_or(theme.primary_foreground);
            theme.link = theme.primary;
        }
        theme
    }

    /// The places of the last draw let go as another begins: a thing on the page
    /// before, or gone from this one, is none to stand by. How tall the rows
    /// were is kept.
    fn forget_places(&mut self) {
        let mut places = self.main.places.borrow_mut();
        for (key, b) in places.iter().filter(|(k, _)| k.starts_with("main:panel-") || k.starts_with("main:task-")) {
            let tall = f32::from(b.size.height);
            match self.main.tall.get_mut(key) {
                Some(was) => *was = tall,
                None => { self.main.tall.insert(key.clone(), tall); }
            }
        }
        places.clear();
    }

    pub(crate) fn render_main(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if self.main.rename_asked.is_some() {
            self.make_rename(window, cx);
        }
        crate::widgets::drawing(window, cx);
        self.main.scrollers.begin();
        self.forget_places();
        self.reveal_next(true, window, cx);
        if self.begun_waiting(true) {
            let me = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = me.update(cx, |this, cx| this.show_begun(true, cx));
            });
        }
        // A long menu's rows scroll under the wheel, over all else.
        self.menus.name(&["main"], &self.main.scrollers);
        let theme = cx.theme().clone();
        let frame = theme.title_bar;
        self.main.origin.set(crate::sys::origin(window));
        self.main.view_h.set(f32::from(window.viewport_size().height));
        if self.main.ground.get() != Some(frame) {
            self.main.ground.set(Some(frame));
            crate::sys::set_window_ground(window, frame.to_rgb());
        }
        self.fit_width(f32::from(window.viewport_size().width));
        let t_side = self.side_t();
        if !self.main.side.done() {
            window.request_animation_frame();
        }
        let full_w = self.main.side_w;
        let side_w = (full_w * t_side).round();
        crate::sys::fold_lights(window, t_side, f32::from(RAIL_W / 2.));
        let side_shown = ((t_side - 0.375) / 0.625).clamp(0., 1.);
        // The calendar's pages turn under the wheel, as the buttons beside
        // Today do: a notch or a gesture a page, never a slide through the
        // days. Named first, so whatever scrolls on the page has it first.
        if self.is_calendar() {
            let me = cx.entity().downgrade();
            self.main.scrollers.name_own(self.main.page_at.clone(), Rc::new(move |e: &ScrollEvent, _: &mut Window, cx: &mut App| {
                let _ = me.update(cx, |this, cx| this.main_wheel(e, cx));
            }));
        }
        // What the system handed over is shown beside something of this
        // window's, once that is laid out.
        if !self.arrived.is_empty() {
            let me = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = me.update(cx, |this, cx| this.show_arrived(cx));
            });
        }
        let page = match self.main.view {
            "reminders" => self.render_tasks(window, cx),
            "year" => self.render_year(window, cx),
            "week" => self.render_week_page(window, cx),
            "day" => self.render_day_page(window, cx),
            _ => self.render_month_page(window, cx),
        };
        let strip = self.render_card_strip(f32::from(window.viewport_size().width - side_w.max(RAIL_W) - FRAME), window, cx);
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
            .child(h_flex().flex_1().min_h_0().items_stretch().child(div().relative().flex_1().min_w_0().h_full().on_scroll(cx.listener(|this, e: &ScrollEvent, _, cx| {
                if this.is_calendar() {
                    this.main_wheel(e, cx);
                }
            })).child({
                let at = self.main.page_at.clone();
                canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().inset_0()
            }).child(page_in(format!("main-{}", self.main.view), v_flex().size_full().child(page)))).children(panel))
            .child(round_corners(CARD_R, frame))
            // What could not be done, over the page's foot for its time.
            .children(self.render_notice_in("main-notice", 420., &theme, cx).map(|d| div().absolute().bottom(px(16.)).left_0().right_0().flex().justify_center().child(d)));
        let pick = Rc::new(|this: &mut Self, _: &'static str, id: SharedString, _: &mut Window, cx: &mut Context<Self>| this.card_pick(&id, cx));
        let close = Rc::new(|this: &mut Self, cx: &mut Context<Self>| {
            this.menu_let_be(cx);
        });
        let ours = |m: &crate::menu::Menu| m.what == "main";
        let menu = if self.menus.drawn().is_some_and(ours) { self.menus.render(pick, close, cx) } else { None };
        let router = cx.entity().downgrade();
        let held = self.main.carry.as_ref().filter(|c| c.moving).map(|c| match (c.hold, self.main.view) {
            (toki_core::edit::Hold::All, _) => CursorStyle::ClosedHand,
            (_, "month") => CursorStyle::ResizeLeftRight,
            _ => CursorStyle::ResizeUpDown,
        });
        div()
            .id("main")
            .key_context(CONTEXT)
            .track_focus(&self.main.focus)
            .size_full()
            .relative()
            .bg(frame)
            .font(self.font.clone())
            .text_size(px(13.))
            .capture_key_down(cx.listener(|this, _, _, _| this.near_main = true))
            .on_action(cx.listener(|this, _: &crate::CloseWindow, window, _| {
                this.save_main(window);
                window.remove_window();
            }))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.near_main = true;
                this.main.carried = false;
                this.press_puts_away(cx)
            }))
            .on_action(cx.listener(|this, _: &ToggleSidebar, _, cx| this.toggle_sidebar(cx)))
            .on_action(cx.listener(|this, _: &ShowCalendar, _, cx| this.main_mode(false, cx)))
            .on_action(cx.listener(|this, _: &ShowDay, _, cx| this.main_show("day", cx)))
            .on_action(cx.listener(|this, _: &ShowWeek, _, cx| this.main_show("week", cx)))
            .on_action(cx.listener(|this, _: &ShowMonth, _, cx| this.main_show("month", cx)))
            .on_action(cx.listener(|this, _: &ShowYear, _, cx| this.main_show("year", cx)))
            .on_action(cx.listener(|this, _: &Search, window, cx| this.open_search(window, cx)))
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
            .on_action(cx.listener(|this, _: &NewCalendar, _, cx| this.open_new_source(true, None, false, None, "main:head-calendars".into(), cx)))
            .on_action(cx.listener(|this, _: &NewSubscription, _, cx| this.open_new_source(true, None, true, None, "main:head-calendars".into(), cx)))
            .on_action(cx.listener(|this, _: &NewList, _, cx| this.open_new_source(false, None, false, None, "main:head-lists".into(), cx)))
            .on_action(cx.listener(|this, _: &NewReminder, _, cx| this.main_new(true, None, cx)))
            .on_action(cx.listener(|this, _: &GoToDate, window, cx| this.go_to_date(window, cx)))
            .on_action(cx.listener(|this, _: &Import, _, cx| this.import(cx)))
            .on_action(cx.listener(|this, _: &Export, _, cx| this.export_open(cx)))
            .on_action(cx.listener(|this, _: &Print, window, cx| this.print_page(window, cx)))
            .on_action(cx.listener(|this, _: &Duplicate, _, cx| this.duplicate(None, cx)))
            .on_action(cx.listener(|this, _: &EditOpen, _, cx| this.edit_open(cx)))
            .on_action(cx.listener(|this, _: &DeleteOpen, _, cx| this.delete_open(cx)))
            .on_action(cx.listener(|this, _: &input::Copy, _, cx| {
                this.copy_thing(None, cx);
            }))
            .on_action(cx.listener(|this, _: &input::Paste, _, cx| {
                let day = this.main.day;
                this.paste_on(day, cx)
            }))
            .on_action(cx.listener(|this, _: &input::Undo, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &input::Redo, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &crate::card::UndoTick, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &crate::card::RedoTick, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &crate::toki::Escape, window, cx| {
                if this.carry_back(cx) {
                } else if this.main.search_open {
                    this.close_search(window, cx);
                } else if this.menus.open.is_some() {
                    this.menu_let_be(cx);
                } else {
                    this.end_detail(cx);
                }
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.open_settings(None, cx)))
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        // The sidebar's edge, once held, follows the pointer
                        // wherever it goes, and nothing under it hears the move.
                        let mover = router.clone();
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && mover.update(cx, |s, cx| s.side_drag_to(e, cx) || s.carry_to(e, cx)).unwrap_or(false) {
                                cx.stop_propagation();
                            }
                        });
                        let lifter = router.clone();
                        window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = lifter.update(cx, |s, cx| {
                                    s.side_drag_end(cx);
                                    s.carry_end(cx);
                                });
                            }
                        });
                        // The hand's own cursor, wherever it goes.
                        if let Some(cursor) = held {
                            window.set_window_cursor_style(cursor);
                        }
                        window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                let _ = router.update(cx, |s, cx| s.close_detail(cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            // The scroll router, before any scroller hears the wheel.
            .child(crate::scroll::router(&self.main.scrollers, cx.entity_id()))
            .child(
                h_flex()
                    .size_full()
                    .items_stretch()
                    .when(t_side > 0., |d| d.child(div().h_full().flex_shrink_0().w(side_w).overflow_hidden().child(div().h_full().w(full_w).opacity(side_shown).child(self.render_sidebar(cx)))))
                    .child(div().flex_1().min_w_0().h_full().pt(FRAME).pb(FRAME).pr(FRAME).pl((RAIL_W - side_w).max(px(0.))).child(card)),
            )
            .children(self.render_rail(cx))
            .child(self.render_side_grip(side_w.max(RAIL_W), cx))
            .children(self.render_rail_fly(window, cx))
            .child(self.render_strip(cx))
            .children(self.main.search_open.then(|| self.render_search(cx)))
            .children(self.render_goto(cx))
            .children(menu)
            .children(self.detail_tie(cx))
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
        let button = |ix: f32, id: &'static str, icon: &'static str, label: SharedString| {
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
                .bg(hover.opacity(hover.a * lit(&format!("main-strip-{id}"))))
                .child(hover_layer(format!("main-strip-{id}")))
                .map(|d| if folded { d.managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(label.clone(), window, cx)) } else { d.managed_tooltip(move |window, cx| tip(label.clone(), window, cx)) })
                .child(Icon::default().path(icon).with_size(icon_size).text_color(theme.muted_foreground))
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .child(button(0., "strip-sidebar", "icons/panel-left.svg", t("Sidebar (⌘B)").into()).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.toggle_sidebar(cx)
            })))
            .child(button(1., "strip-search", "icons/search.svg", t("Search (⌘F)").into()).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_search(window, cx)
            })))
    }

    /// The person's picture, which opens the settings on General, where it
    /// and the name are set; with a newer Toki waiting, a dot on it while
    /// the gear beside it is folded away.
    fn picture_button(&self, id: &'static str, dot: bool, at: gpui_component::Placement, cx: &mut Context<Self>) -> Stateful<Div> {
        let key = format!("main-{id}");
        let waiting = dot && self.update.found.is_some();
        let shown = self.motion.amount(&format!("{key}-dot"), waiting, cx);
        let primary = self.frame_theme(cx).primary;
        div()
            .id(id)
            .relative()
            .size(px(PICTURE))
            .flex_shrink_0()
            .child(self.avatar(PICTURE, cx))
            .cursor_pointer()
            .opacity(1. - 0.15 * lit(&key))
            .child(hover_layer(key))
            .managed_tooltip_at(at, |window, cx| tip(t("Your picture and name"), window, cx))
            .children(crate::widgets::waiting_dot(waiting, shown, primary))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_settings(Some("general"), cx)
            }))
    }

    /// The sidebar folded to a rail, Onyx's: the sidebar's and the search's
    /// buttons at its head (`render_strip`), then the sections one over the other on a quiet
    /// track, a plate under the one shown sliding to another as it is
    /// chosen; a press on one flies its card out beside the rail
    /// (`render_rail_fly`), and on the one whose card is out puts it away.
    /// At its foot the app's icon and the person's picture.
    fn render_rail(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = (1. - self.side_t() * 1.6).max(0.);
        if shown <= 0. {
            return None;
        }
        let theme = self.frame_theme(cx);
        let wash = theme.foreground.opacity(0.1);
        let mid = RAIL_W / 2.;
        let top = RAIL_TOP + (RAIL_ENTRY + RAIL_GAP) * 2. + px(12.);
        let rule = |y: Pixels| div().absolute().left(mid - px(12.)).top(y).w(px(24.)).h(px(1.)).bg(wash);
        // The sections on their track, the plate sliding to the one shown.
        const SEG: f32 = 30.;
        const PAD: f32 = 2.;
        const GAP: f32 = 2.;
        let sections = ["calendars", "reminders"];
        let at = sections.iter().position(|s| *s == self.section()).unwrap_or(0);
        let plate = self.main.rail_at.get_or_insert(Glide::rest(at as f32, SLIDE).soft());
        plate.head(at as f32);
        let (plate_y, moving) = (plate.now() * (SEG + GAP), !plate.done());
        let flown = self.main.rail_fly;
        let segment = |this: &mut Self, ix: usize, cx: &mut Context<Self>| {
            let section = sections[ix];
            let icon = section_look(section).0;
            let words = if section == "reminders" { t("Reminders (⌥⌘2)") } else { t("Calendars (⌥⌘1)") };
            let key = format!("main-rail-{section}");
            let open = ix == at;
            let sign = crate::widgets::turned(&key, icon, open);
            let ink = if open { theme.foreground } else { mix(theme.muted_foreground, theme.foreground, lit(&key)) };
            let _ = this;
            div()
                .id(ElementId::Name(key.clone().into()))
                .relative()
                .size(px(SEG))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .cursor_pointer()
                .bg(wash.opacity(wash.a * 0.6 * if open { 0. } else { lit(&key) }))
                .child(hover_layer(key))
                .managed_tooltip_at(gpui_component::Placement::Right, move |window, cx| tip(words, window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    // Its card out beside the rail; a press on the one out puts it away.
                    if this.main.rail_fly && this.section() == section {
                        this.main.rail_fly = false;
                    } else {
                        this.go_section(section, cx);
                        this.main.rail_fly = true;
                    }
                    cx.notify();
                }))
                .child(Icon::default().path(sign).with_size(px(17.)).text_color(ink))
                .into_any_element()
        };
        let segs: Vec<AnyElement> = (0..sections.len()).map(|ix| segment(self, ix, cx)).collect();
        let track_h = sections.len() as f32 * (SEG + GAP) - GAP + 2. * PAD;
        let track = div()
            .absolute()
            .left(mid - px(SEG / 2. + PAD))
            .top(top)
            .p(px(PAD))
            .rounded(px(10.))
            .bg(theme.foreground.opacity(0.035))
            .h(px(track_h))
            .child(v_flex().relative().gap(px(GAP)).child(div().absolute().left_0().top(px(plate_y)).size(px(SEG)).rounded(px(8.)).bg(theme.foreground.opacity(if flown { 0.17 } else { 0.13 }))).children(segs))
            .when(moving, |d| d.child(next_frame()));
        let icon = img("icon/icon-128.png").absolute().left(mid - px(16.)).bottom(px(60.)).size(px(32.));
        let picture = div().absolute().left(mid - px(PICTURE / 2.)).bottom(px(18.)).child(self.picture_button("rail-picture", true, gpui_component::Placement::Right, cx));
        Some(Self::drag_region(div()).absolute().top_0().left_0().h_full().w(RAIL_W).opacity(shown).child(rule(top - px(7.))).child(track).child(rule(px(0.)).top_auto().bottom(px(104.))).child(icon).child(picture).into_any_element())
    }

    /// The section's card flown out beside the rail, over the page, for a
    /// calendar or a list chosen without the sidebar; a press beside it
    /// lets it go, and so does the sidebar coming back.
    fn render_rail_fly(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let out = self.main.rail_fly && self.side_t() < 0.5;
        let moving = self.motion.amount("main-rail-fly", out, cx);
        let k = moving.unwrap_or(if out { 1. } else { 0. });
        if k <= 0. {
            return None;
        }
        let _ = window;
        let theme = self.frame_theme(cx);
        let ground = cx.theme().title_bar.blend(theme.foreground.opacity(0.03));
        let card = self.section_card(ground, &theme, cx).size_full().shadow(crate::widgets::float_shadow_at(&theme, k));
        let width = self.main.side_w - px(2. * SIDE_GUTTER);
        Some(
            crate::widgets::press_off(div().id("main-rail-fly-over"), cx.listener(|this, _, _, cx| {
                this.main.rail_fly = false;
                cx.notify();
            }))
            .absolute()
            .inset_0()
            .child(
                div()
                    .id("main-rail-fly")
                    .occlude()
                    .absolute()
                    .left(RAIL_W + px(4.))
                    .top(RAIL_TOP)
                    .bottom(FRAME + px(8.))
                    .w(width)
                    .opacity(k)
                    .text_color(theme.foreground)
                    .font(crate::fonts::system_font(cx))
                    .when(moving.is_some(), |d| d.child(next_frame()))
                    .child(card),
            )
            .into_any_element(),
        )
    }

    // -- the sidebar -------------------------------------------------------------------------

    /// The sidebar: the app's icon and name, a small month, the section
    /// shown on a card over the switch between the calendars and the
    /// reminders, and at its foot the person's picture and name and the
    /// way to the settings.
    fn render_sidebar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = self.frame_theme(cx);
        let frame = cx.theme().title_bar;
        let edge = theme.foreground.opacity(0.1);
        let ground = frame.blend(theme.foreground.opacity(0.03));
        let mini = self.render_mini(&theme, cx);
        let card = || v_flex().mx(px(SIDE_GUTTER)).rounded(px(10.)).border_1().border_color(edge).bg(ground).overflow_hidden();
        let month_card = card().mt(px(SIDE_GUTTER)).flex_shrink_0().child(mini);
        // One card, the section shown, down to the switch at the sidebar's
        // foot, which names the section and lists all three (Onyx's vault
        // and its switch).
        let section = self.section_card(ground, &theme, cx).mt(px(SIDE_GUTTER)).mb(px(SIDE_GUTTER)).mx(px(SIDE_GUTTER)).flex_1().min_h_0();
        let switch = self.section_switch(ground, &theme, cx);
        let gear_lit = lit("main-side-gear");
        let waiting = self.update.found.is_some();
        let gear_dot = self.motion.amount("main-gear-dot", waiting, cx);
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
            .child(div().flex_1().min_w_0().truncate().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(self.user_name()))
            .child(gear);
        // The app's own icon and its name, right of the window's buttons.
        let brand = h_flex().gap(px(5.)).items_center().child(img("icon/icon-128.png").size(px(31.)).flex_shrink_0()).child(crate::widgets::wordmark("Toki", 23.5, theme.link, cx));
        v_flex()
            .w(self.main.side_w)
            .h_full()
            .text_color(theme.foreground)
            .child(Self::drag_region(h_flex().h(TITLEBAR_H).flex_shrink_0().pt(px(2.) + FRAME).pr(px(16.)).justify_end().items_center()).child(brand))
            .child(month_card)
            // Under the month, the system's own face, whatever the
            // calendar is set in: names of calendars and lists, and the
            // person's, read as the system's lists do.
            .child(v_flex().flex_1().min_h_0().font(crate::fonts::system_font(cx)).child(section).child(switch).child(foot))
            .into_any_element()
    }

    /// The section shown: `calendars` or `reminders`.
    pub(crate) fn section(&self) -> &'static str {
        match self.main.view {
            "reminders" => "reminders",
            _ => "calendars",
        }
    }

    /// Whether the page is the calendar's, in any of its views.
    pub(crate) fn is_calendar(&self) -> bool {
        matches!(self.main.view, "day" | "week" | "month" | "year")
    }

    /// A section brought forward, as it was left (`come_back`).
    pub(crate) fn go_section(&mut self, which: &str, cx: &mut Context<Self>) {
        match which {
            "reminders" => self.come_back(true, cx),
            _ => self.come_back(false, cx),
        }
    }

    /// The section shown on its card: its head, the band of its name over
    /// a line of the accent, and its rows scrolling under it. A section
    /// coming fades up from a little under itself. The sidebar has it, and
    /// the rail flies it out beside itself.
    fn section_card(&mut self, ground: Hsla, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let section = self.section();
        self.main.scrollers.name(&self.main.side_scroll);
        self.main.scrollers.name(&self.main.list_scroll);
        let coming = self.motion.amount(&format!("main-section-{section}"), true, cx).unwrap_or(1.);
        let (rows, handle, id) = match section {
            "reminders" => (self.render_lists(theme, cx), self.main.list_scroll.clone(), "main-lists"),
            _ => (self.render_calendars(theme, cx), self.main.side_scroll.clone(), "main-calendars"),
        };
        let scroller = v_flex()
            .relative()
            .flex_1()
            .min_h_0()
            .opacity(0.35 + 0.65 * coming)
            .when(coming < 1., |d| d.child(next_frame()))
            .child(v_flex().id(id).flex_1().min_h_0().overflow_y_scroll().track_scroll(&handle).py(px(SIDE_INSET)).child(rows))
            .children(crate::widgets::edge_fade(&handle, ground, true, px(9.)))
            .children(crate::widgets::edge_fade(&handle, ground, false, px(9.)))
            .vertical_scrollbar(&handle);
        let head = match section {
            "reminders" => {
                let open_n = (self.reminders_access == Access::Given || (!self.asks() && !self.lists.is_empty())).then(|| self.reminders.iter().filter(|r| !r.done).count());
                let all_shown = self.main.list == "all";
                self.card_head("lists", "icons/circle-check.svg", t("Reminders").to_string(), open_n, all_shown, theme, cx)
            }
            _ => self.card_head("calendars", "icons/calendar.svg", t("Calendars").to_string(), None, false, theme, cx),
        };
        // A press on the calendars' card where no row is lets the calendar
        // chosen go, as the system's Calendar does.
        v_flex()
            .id("main-section-card")
            .relative()
            .rounded(px(10.))
            .border_1()
            .border_color(theme.foreground.opacity(0.1))
            .bg(ground)
            .overflow_hidden()
            .when(section == "calendars", |d| d.on_click(cx.listener(|this, _, _, cx| this.choose_no_calendar(cx))))
            .child(head)
            .child(scroller)
    }

    /// The section's head, Onyx's band of its vault: its icon on a tile of
    /// the accent in the first column, its name, the number open on a pill
    /// at its end, on a gray band over a line of the accent. A press shows
    /// the whole of the section (all the reminders, the calendar with none
    /// chosen); a right click has the section's menu. The reminders' head
    /// is the list of all of them: while that is the list chosen the band
    /// is lit.
    #[allow(clippy::too_many_arguments)]
    fn card_head(&mut self, card: &'static str, icon: &'static str, name: String, count: Option<usize>, plate: bool, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let key = format!("main-head-{card}");
        let plated = self.motion.amount(&format!("main-head-plate-{card}"), plate, cx);
        let ground = plated.unwrap_or(if plate { 1. } else { 0. });
        let gray = theme.foreground.opacity(if theme.mode.is_dark() { 0.035 } else { 0.05 });
        let band = h_flex()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .h(px(SIDE_BAND))
            .flex_shrink_0()
            .pl(px(SIDE_LEAD))
            .pr(px(SIDE_LEAD + 2.))
            .gap(px(SIDE_GAP))
            .items_center()
            .rounded_t(px(9.))
            .cursor_pointer()
            .bg(gray.blend(theme.foreground.opacity((0.04 * lit(&key)).max(0.06 * ground))))
            .child(hover_layer(key))
            .when(plated.is_some(), |d| d.child(next_frame()))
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
                crate::widgets::placed(&places, place)
            })
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.card_menu(card, e.position, cx);
            }))
            .child(div().w(px(SIDE_COL)).flex_shrink_0().flex().justify_center().child(section_mark(icon, 17., theme)))
            .child(div().flex_1().min_w_0().truncate().text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(theme.foreground).child(name))
            .children(count.filter(|n| *n > 0).map(|n| div().h(px(18.)).min_w(px(22.)).px(px(6.)).rounded_full().bg(theme.foreground.opacity(0.08)).flex().items_center().justify_center().text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(n.to_string())));
        // The line under the band: the card's edge, the accent over it.
        let line = div().h(px(1.)).w_full().flex_shrink_0().bg(theme.foreground.opacity(0.1)).child(div().size_full().bg(theme.primary.opacity(0.6)));
        v_flex().flex_shrink_0().child(band).child(line).into_any_element()
    }

    /// The section shown, at the sidebar's foot (Onyx's vault switch): a
    /// slim card with an edge, and in it one row, the section's mark, its
    /// name in the muted ink and the sign of a list, on a plate that lights
    /// under the pointer and while the list shows. A press lists both
    /// sections over it, as wide as it, and a press while they show puts
    /// them away; a section chosen comes as it was left (`come_back`).
    fn section_switch(&mut self, ground: Hsla, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let key = "main-section-switch";
        let listed = self.menus.open.is_some() && matches!(self.menu_on, Some(crate::edit::MenuOn::Sections));
        let lit_now = if listed { 1. } else { 0.6 * lit(key) };
        let (icon, name) = section_look(self.section());
        let dim = ground.l < 0.5;
        let face = ground.blend(theme.foreground.opacity(if dim { 0.05 } else { 0.035 }));
        let plate = div().absolute().left_0().right_0().top(px(2.)).bottom(px(2.)).rounded(px(7.)).bg(theme.foreground.opacity(0.07 * lit_now));
        let row = h_flex()
            .relative()
            .h(px(35.))
            .pl(px(5.))
            .pr(px(5.))
            .gap(px(6.))
            .items_center()
            .text_size(px(12.5))
            .child(plate)
            .child(div().w(px(22.)).flex_shrink_0().flex().justify_center().child(section_mark(icon, 16., theme)))
            .child(div().flex_1().min_w_0().truncate().child(name))
            .child(div().w(px(22.)).flex_shrink_0().flex().justify_center().child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(13.))));
        let (places, place) = (self.main.places.clone(), "main:section-switch".to_string());
        div()
            .id(key)
            .relative()
            .flex_shrink_0()
            .mx(px(SIDE_GUTTER))
            .mb(px(SIDE_GUTTER))
            .px(px(2.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme.foreground.opacity(0.1))
            .bg(face)
            .text_color(mix(theme.muted_foreground, theme.foreground, lit_now.max(lit(key))))
            .cursor_pointer()
            .child(hover_layer(key))
            .child(row)
            .child(crate::widgets::placed(&places, place))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.show_sections(cx);
            }))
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
            .pr(px(SIDE_END))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .lights(hover, theme.foreground.opacity(0.06))
            .child(crate::widgets::placed(&places, place))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.toggle_fold(&fold, cx);
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.group_menu(events, account.clone(), menu_place.clone(), e.position, cx);
            }))
            .child(div().flex_1().min_w_0().truncate().text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(name))
            .child(Icon::default().path("icons/chevron-down.svg").with_size(px(13.)).text_color(theme.muted_foreground).rotate(radians(-std::f32::consts::FRAC_PI_2 * (1. - at))));
        let body = match moving {
            Some(_) => Some(v_flex().h(px(ROW_H * n * at)).overflow_hidden().opacity(at).children(rows).child(next_frame())),
            None if open => Some(v_flex().children(rows)),
            None => None,
        };
        v_flex().child(caption).children(body).into_any_element()
    }

    /// The sidebar's small month, the card's in small: its name between
    /// the ways to the months beside it, a press on the name going to
    /// today; the days' letters; and the days, today on a disc of the
    /// accent, the day chosen on a plate that slides from the day before
    /// it, the week shown on a plate in the week's view, the colors of
    /// what is on a day in dots in its disc's foot, the number in the
    /// middle of the disc whatever is under it. Another month rises or
    /// sinks into place, the way the months go, and the weeks open or shut
    /// to as many as it has.
    fn render_mini(&mut self, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let month = self.main.mini_month.unwrap_or(month_from(self.main.day, 0));
        // The days fill the card's width, whatever the sidebar's.
        let cell = ((f32::from(self.main.side_w) - 2. * SIDE_GUTTER - 2. - 16.) / 7.).floor();
        let week_start = self.week_start();
        let (chosen, view, today) = (self.main.day, self.main.view, self.today);
        // What changed since the last frame starts its motion.
        match self.main.mini_shown {
            Some((m, c)) => {
                if m != month {
                    self.main.mini_turned = Some((Instant::now(), if month.number() > m.number() { 1. } else { -1. }));
                }
                if c != chosen {
                    self.main.mini_slid = Some((Instant::now(), (m == month).then_some(c)));
                }
            }
            None => self.main.mini_h.set(0., false),
        }
        self.main.mini_shown = Some((month, chosen));
        let days = grid(month, week_start);
        let weeks = days.len() / 7;
        self.main.mini_h.set(weeks as f32 * MINI_H, self.main.mini_turned.is_some());
        let ease = crate::widgets::run;
        let (t_month, month_moves) = self.main.mini_turned.map_or((1., false), |(at, _)| ease(at, crate::widgets::PAGE_IN));
        let way = self.main.mini_turned.map_or(0., |(_, w)| w);
        let coming = |d: Div| d.relative().top(px(way * 6. * (1. - t_month))).opacity(t_month).when(month_moves, |d| d.child(next_frame()));
        let wash = |key: &str| theme.foreground.opacity(0.08 * lit(key));
        let step = |id: &'static str, icon: &'static str, by: i32, label: &'static str, cx: &mut Context<Self>| {
            let key = format!("main-{id}");
            div()
                .id(id)
                .relative()
                .size(px(24.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.))
                .cursor_pointer()
                .bg(wash(&key))
                .child(hover_layer(key))
                .managed_tooltip(move |window, cx| tip(label, window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    let from = this.main.mini_month.unwrap_or(month_from(this.main.day, 0));
                    this.main.mini_month = Some(month_from(from, by));
                    cx.notify();
                }))
                .child(Icon::default().path(icon).with_size(px(13.)).text_color(theme.muted_foreground))
        };
        let title = div()
            .id("main-mini-title")
            .relative()
            .h(px(24.))
            .px(px(10.))
            .flex()
            .items_center()
            .rounded(px(6.))
            .cursor_pointer()
            .bg(wash("main-mini-title"))
            .child(hover_layer("main-mini-title"))
            .managed_tooltip(|window, cx| tip(t("Today (⌘T)"), window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                let today = this.today;
                this.main.mini_month = None;
                this.main_choose(today, cx);
                cx.notify();
            }))
            .child(coming(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(words(day_text(Shape::Month, month)))));
        // Each arrow's middle over the middle of its end's column.
        let head = h_flex()
            .h(px(SIDE_BAND))
            .px(px(8. + (cell - 24.) / 2.))
            .items_center()
            .justify_between()
            .child(step("mini-before", "icons/chevron-left.svg", -1, "⌘←", cx))
            .child(title)
            .child(step("mini-after", "icons/chevron-right.svg", 1, "⌘→", cx));
        let letters = crate::sys::weekday_letters();
        let week = h_flex().px(px(8.)).h(px(18.)).children((0..7).map(|n| div().w(px(cell)).flex().justify_center().text_size(px(10.5)).text_color(theme.muted_foreground).child(words(letters.get((n + usize::from(week_start)) % 7).cloned().unwrap_or_default()))));
        // The colors on each day, made once a change.
        if self.main.mini_dots.as_ref().is_none_or(|(m, _)| *m != month) {
            let colors: HashMap<&str, Hsla> = self.calendars.iter().chain(&self.lists).map(|s| (s.id.as_str(), color(s))).collect();
            let dots = days.iter().map(|d| {
                let mut from: Vec<&str> = Vec::new();
                for item in self.on(*d) {
                    if !from.contains(&item.source()) && from.len() < 3 {
                        from.push(item.source());
                    }
                }
                from.into_iter().map(|id| colors.get(id).copied().unwrap_or(gpui::hsla(0., 0., 0.5, 1.))).collect()
            }).collect();
            self.main.mini_dots = Some((month, dots));
        }
        let dots = self.main.mini_dots.as_ref().map(|(_, d)| d.clone()).unwrap_or_default();
        let week_of = |d: Day| d.plus(-i32::from((d.weekday() + 7 - week_start) % 7));
        // The chosen day's plate, sliding from the day before it.
        let at = |i: usize| ((i % 7) as f32 * cell + (cell - MINI_DISC) / 2., (i / 7) as f32 * MINI_H + (MINI_H - MINI_DISC) / 2.);
        let (t_slide, slides) = self.main.mini_slid.map_or((1., false), |(at, _)| ease(at, SLIDE));
        let from = self.main.mini_slid.and_then(|(_, f)| f).and_then(|f| days.iter().position(|d| *d == f));
        let plate = (view != "week").then(|| days.iter().position(|d| *d == chosen)).flatten().map(|to| {
            let (x, y) = at(to);
            let (x0, y0) = from.map_or((x, y), at);
            div()
                .absolute()
                .left(px(x0 + (x - x0) * t_slide))
                .top(px(y0 + (y - y0) * t_slide))
                .size(px(MINI_DISC))
                .rounded_full()
                .bg(theme.primary.opacity(if theme.mode.is_dark() { 0.26 } else { 0.18 }))
                .when(from.is_none() && slides, |d| d.opacity(t_slide))
                .when(slides, |d| d.child(next_frame()))
        });
        let rows = days.chunks(7).enumerate().map(|(r, row)| {
            // The week shown stands on one plate, from one week to the next.
            let in_week = view == "week" && row.first().is_some_and(|d| week_of(*d) == week_of(chosen));
            let k = self.motion.amount(&format!("main-mini-week-{}", row[0].number()), in_week, cx).unwrap_or(if in_week { 1. } else { 0. });
            h_flex().rounded(px(7.)).bg(theme.foreground.opacity(0.08 * k)).children(row.iter().enumerate().map(|(c, day)| {
                let day = *day;
                let key = format!("main-mini-{}", day.number());
                let (is_today, inside) = (day == today, day.month == month.month);
                let ground = if (day != chosen || view == "week") && !is_today { lit(&key) } else { 0. };
                let ink = if is_today { theme.primary_foreground } else { theme.foreground };
                let disc = |d: Div| d.absolute().top(px((MINI_H - MINI_DISC) / 2.)).left(px((cell - MINI_DISC) / 2.)).size(px(MINI_DISC)).rounded_full();
                div()
                    .id(("mini", day.number() as usize))
                    .relative()
                    .w(px(cell))
                    .h(px(MINI_H))
                    .cursor_pointer()
                    .child(hover_layer(key))
                    .when(ground > 0., |d| d.child(disc(div()).bg(theme.foreground.opacity(0.08 * ground))))
                    .when(is_today, |d| d.child(disc(div()).bg(theme.primary)))
                    .child(div().absolute().left_0().right_0().top(px(MINI_NUMBER_TOP)).h(px(14.)).flex().items_center().justify_center().text_size(px(12.)).line_height(px(14.)).text_color(ink).when(!inside && !is_today, |d| d.opacity(0.4)).child(day.day.to_string()))
                    .child(h_flex().absolute().left_0().right_0().top(px(MINI_NUMBER_TOP + MINI_DOTS_UNDER)).justify_center().gap(px(2.)).when(!inside && !is_today, |d| d.opacity(0.4)).children(dots.get(r * 7 + c).into_iter().flatten().map(|c| div().size(px(3.)).rounded_full().bg(if is_today { theme.primary_foreground } else { seen(*c, theme) }))))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        if this.main.view == "reminders" {
                            this.main.view = "day";
                        }
                        this.main_choose(day, cx);
                    }))
            }))
        });
        let grid_h = self.main.mini_h.now();
        let body = div().h(px(grid_h)).mx(px(8.)).when(self.main.mini_h.moving(), |d| d.overflow_hidden().child(next_frame())).child(coming(div().relative().children(plate).child(v_flex().children(rows))));
        v_flex().pb(px(8.)).child(head).child(week).child(body).into_any_element()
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
            // Counted in one going through: they are thousands for some.
            let today = self.today;
            let (mut due, mut scheduled, mut in_list) = (0, 0, HashMap::<String, usize>::new());
            for r in self.reminders.iter().filter(|r| !r.done) {
                due += usize::from(r.due.is_some_and(|d| d.on() <= today));
                scheduled += usize::from(r.due.is_some());
                match in_list.get_mut(&r.source) {
                    Some(n) => *n += 1,
                    None => { in_list.insert(r.source.clone(), 1); }
                }
            }
            let smart = [
                ("today", "icons/calendar.svg", phrase("Today"), due),
                ("scheduled", "icons/clock.svg", phrase("Scheduled"), scheduled),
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
                        let n = in_list.get(&s.id).copied().unwrap_or(0);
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

    /// What a calendar's or a list's row answers while it is dragged: as
    /// the system's Calendar has it, a row goes before or after another of
    /// its own account, and nowhere else (`Toki::move_source`). The one
    /// under the pointer takes the accent's wash.
    fn draggable(&self, row: Stateful<Div>, events: bool, s: &Source, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> Stateful<Div> {
        let hidden = if events { &self.cfg.calendar.hidden_calendars } else { &self.cfg.calendar.hidden_lists };
        let kept = if s.subscribed { Some("icons/rss.svg") } else if !s.sharees.is_empty() || s.owner.is_some() { Some("icons/users.svg") } else { None };
        let drag = SourceDrag { id: s.id.clone(), account: s.account.clone(), events, name: s.title.clone().into(), color: seen(color(s), theme), tick: events.then(|| !hidden.contains(&s.id)), kept: kept.filter(|_| events), width: f32::from(self.main.side_w) - SIDE_GUTTER * 2. - SIDE_INSET * 2. - 2., ground: cx.theme().title_bar.blend(theme.foreground.opacity(0.03)).blend(theme.foreground.opacity(0.12)), edge: theme.foreground.opacity(0.14), ink: theme.foreground.opacity(0.9), muted: theme.muted_foreground, font: crate::fonts::system_font(cx) };
        let account = s.account.clone();
        let fits = move |d: &SourceDrag| d.events == events && d.account == account;
        let (moved, dropped, onto, here) = (fits.clone(), fits, s.id.clone(), s.id.clone());
        // Where it would go: the line between two rows, above this one or
        // under it as the pointer is over its top half or its foot.
        let line = self.main.drop_at.as_ref().filter(|(id, _)| *id == s.id && cx.has_active_drag()).map(|(_, before)| *before);
        row.on_drag(drag, |d: &SourceDrag, _, _, cx| cx.new(|_| d.clone()))
            .on_drag_move::<SourceDrag>(cx.listener(move |this, e: &DragMoveEvent<SourceDrag>, _, cx| {
                if !e.bounds.contains(&e.event.position) || !moved(e.drag(cx)) {
                    return;
                }
                let at = Some((here.clone(), e.event.position.y < e.bounds.center().y));
                if this.main.drop_at != at {
                    this.main.drop_at = at;
                    cx.notify();
                }
            }))
            .on_drop(cx.listener(move |this, d: &SourceDrag, _, cx| {
                let before = this.main.drop_at.take().filter(|(id, _)| *id == onto).is_none_or(|(_, b)| b);
                if dropped(d) {
                    this.move_source(events, &d.id, &onto, before, cx);
                }
                cx.notify();
            }))
            .children(line.map(|before| {
                let ink = theme.primary;
                div()
                    .absolute()
                    .left(px(-2.))
                    .right(px(2.))
                    .h(px(8.))
                    .map(|d| if before { d.top(px(-4.)) } else { d.bottom(px(-4.)) })
                    .flex()
                    .items_center()
                    .child(div().size(px(8.)).flex_shrink_0().rounded_full().border_2().border_color(ink))
                    .child(div().flex_1().h(px(2.)).rounded_full().bg(ink))
            }))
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
        let over = lit(&key);
        let (places, place, menu_id) = (self.main.places.clone(), format!("main:side-{}", s.id), s.id.clone());
        // Chosen, as the system's Calendar has it: on a plate, its name in
        // the heavier weight; a new event goes in it.
        let picked = self.main.calendar.as_deref() == Some(s.id.as_str());
        let row_key = format!("main-source-{}", s.id);
        let plated = self.motion.amount(&format!("main-picked-{}", s.id), picked, cx);
        let plate = plated.unwrap_or(if picked { 1. } else { 0. });
        let pick = s.id.clone();
        let name = self.name_or_field(events, &s.id, s.title.clone(), if on { theme.foreground.opacity(0.9) } else { theme.muted_foreground }, picked, cx);
        // How it is kept, at its end: followed at an address, or shared.
        let kept = if s.subscribed { Some("icons/rss.svg") } else if !s.sharees.is_empty() || s.owner.is_some() { Some("icons/users.svg") } else { None };
        // Which calendars are shown is chosen once and seldom changed, so
        // the tick alone changes it, on a plate of its own under the
        // pointer; a press on the rest of the row chooses the calendar, and
        // two rename it.
        let row = h_flex().id(ElementId::Name(row_key.clone().into()));
        self.draggable(row, events, s, theme, cx)
            .relative()
            .h(px(ROW_H))
            .child(crate::widgets::placed(&places, place))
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
            .pl(px(SIDE_LEAD - SIDE_INSET))
            .pr(px(SIDE_END))
            .gap(px(SIDE_GAP))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .bg(theme.foreground.opacity((0.06 * lit(&row_key)).max(0.12 * plate)))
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
                    .cursor_pointer()
                    .child(hover_layer(key))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.turn_source(events, &id, !on, cx);
                    }))
                    .child(
                        div()
                            .relative()
                            .size(px(14.))
                            .rounded(px(4.))
                            .border_2()
                            // The row lights already: the box answers in its
                            // own color, as a reminder's ring does.
                            .border_color(mix(ink, crate::card::on_color(ink), 0.16 * over * at))
                            .bg(ink.opacity(0.2 * over))
                            .child(div().absolute().top(px(-2.)).left(px(-2.)).size(px(14.)).rounded(px(4.)).bg(mix(ink, crate::card::on_color(ink), 0.16 * over)).opacity(at).flex().items_center().justify_center().child(Icon::default().path("icons/check.svg").with_size(px(10.)).text_color(crate::card::on_color(ink))))
                            .when(filled.is_some(), |d| d.child(next_frame())),
                    ),
            )
            .child(name)
            .children(kept.map(|icon| Icon::default().path(icon).with_size(px(13.)).text_color(theme.muted_foreground)))
            .into_any_element()
    }

    /// A calendar's or a list's name in its row, or in its very place the
    /// field it is renamed in, with a line round it that takes no room.
    fn name_or_field(&self, events: bool, id: &str, name: String, ink: Hsla, heavy: bool, cx: &mut Context<Self>) -> AnyElement {
        let row = div().flex_1().min_w_0().text_color(ink).when(heavy, |d| d.font_weight(FontWeight::SEMIBOLD));
        let Some(r) = self.main.renaming.as_ref().filter(|r| r.events == events && r.id == id) else { return row.truncate().child(name).into_any_element() };
        row.relative()
            .cursor_text()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            // Escape leaves the name as it was; Return and a press away keep what is typed.
            .capture_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.end_rename(false, true, cx);
                }
            }))
            .child(div().absolute().top(px(-1.)).bottom(px(-1.)).left(px(-6.)).right(px(-4.)).rounded(px(5.)).border_1().border_color(gpui::hsla(0., 0., 0.5, 0.35)))
            // Past its end by the caret's own room.
            .child(div().mr(px(-2.)).child(gpui_component::input::Input::new(&r.input).in_place()))
            .into_any_element()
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
        let row = h_flex().id(ElementId::Name(hover.clone().into()));
        let row = match self.lists.iter().find(|s| own && s.id == key).cloned() {
            Some(s) => self.draggable(row, false, &s, theme, cx),
            None => row,
        };
        row
            .relative()
            .h(px(28.))
            .child(crate::widgets::placed(&places, place))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.source_menu(false, menu_id.clone(), e.position, cx);
            }))
            .mx(px(SIDE_INSET))
            .pl(px(SIDE_LEAD - SIDE_INSET))
            .pr(px(SIDE_END))
            .gap(px(SIDE_GAP))
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .bg(theme.foreground.opacity((0.08 * lit(&hover)).max(0.12 * plate)))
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
            .child(self.name_or_field(false, &key, name, theme.foreground.opacity(0.9), on, cx))
            .when(n > 0, |d| d.child(div().text_size(px(11.5)).text_color(theme.muted_foreground).child(n.to_string())))
            .into_any_element()
    }

    // -- the card's strip --------------------------------------------------------------------

    /// The card's head, one line: at its left Today between the ways to
    /// the pages beside, Today on the accent and larger than they, then the
    /// page's name large; at its right the calendar's views, the year with
    /// them, then the time zone the calendar is in.
    fn render_card_strip(&mut self, card_w: f32, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let view = self.main.view;
        let calendar = self.is_calendar();
        let named = |long: bool| {
            let d = self.main.day;
            match view {
                "day" if long => day_text(Shape::Long, d),
                "day" => day_text(Shape::Month, d),
                "year" => day_text(Shape::Year, d),
                "week" => day_text(Shape::Month, d.plus(-i32::from((d.weekday() + 7 - self.week_start()) % 7))),
                _ => day_text(Shape::Month, d),
            }
        };
        let scales: Vec<(&'static str, &'static str, SharedString)> = vec![("day", "", t("Day").into()), ("week", "", t("Week").into()), ("month", "", t("Month").into()), ("year", "", t("Year").into())];
        let zone_words = crate::sys::zone_name(self.cfg.calendar.time_zone.as_deref());
        // What the line holds, measured in its words. On a narrow window
        // the zone's button gives up its name first, then the views come
        // down a size, the gaps close and the day's long name gives way to
        // its month; last the name gives way whole, a lone ellipsis saying
        // nothing.
        let (zone_full, large, title_long, title_shown) = if calendar {
            let width = |text: &str, size: f32, weight: FontWeight| {
                let mut f = self.font.clone();
                f.weight = weight;
                f32::from(crate::fonts::Words::width(text, &f, px(size), window))
            };
            let views = |large: bool| {
                let (size, pad) = if large { (13., 30.) } else { (12.5, 22.) };
                scales.iter().map(|(_, _, w)| width(w, size, FontWeight::MEDIUM) + pad).sum::<f32>() + 2. * (scales.len() as f32 - 1.) + 6.
            };
            let today_w = width(&t("Today"), 14., FontWeight::SEMIBOLD);
            let nav = |tight: bool| if tight { 30. + 6. + 28. + today_w + 6. + 30. } else { 30. + 8. + 36. + today_w + 8. + 30. };
            let (long, short) = (width(&named(true), 20., FontWeight::BOLD), width(&named(false), 20., FontWeight::BOLD));
            let zone_named = (62. + width(&zone_words, 13., FontWeight::NORMAL)).min(240.);
            // A few points to spare: the parts' edges and rounded-up words come to a little more than is reckoned here, and a month's name was cut.
            let room = card_w - 2. * EDGE - 12.;
            // A line: the zone named, the views large, the name long, short
            // or none (2, 1, 0), the views in the middle.
            let fits = |named_zone: bool, large: bool, name: u8| {
                let gap = if large { 12. } else { 8. };
                let title = match name {
                    2 => gap + long,
                    1 => gap + short.min(long),
                    _ => 0.,
                };
                nav(!large) + title + views(large) + if named_zone { zone_named } else { 55. } + 3. * gap <= room
            };
            [(true, true, 2), (false, true, 2), (false, false, 1), (false, false, 0)]
                .into_iter()
                .find(|(z, l, n)| fits(*z, *l, *n))
                .map_or((false, false, false, false), |(z, l, n)| (z, l, n == 2, n > 0))
        } else {
            (true, true, true, true)
        };
        let tight = !large;
        let gap = if tight { 8. } else { 12. };
        let title = (calendar && title_shown).then(|| named(title_long));
        let views = calendar.then(|| self.motion.segmented_sized("main-scale", scales, view, false, large, Rc::new(|this: &mut Self, key, _, cx| this.main_show(key, cx)), cx));
        let zone = calendar.then(|| {
            let key = "main-zone";
            let listed = self.menus.open.is_some() && matches!(self.menu_on, Some(crate::edit::MenuOn::Zone));
            let on = if listed { 1. } else { lit(key) };
            let places = self.main.places.clone();
            h_flex()
                .id(key)
                .relative()
                .h(px(30.))
                .flex_shrink_0()
                .max_w(px(240.))
                .px(px(10.))
                .gap(px(7.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .border_1()
                .border_color(theme.foreground.opacity(0.12))
                .bg(theme.foreground.opacity(0.06 * on))
                .text_size(px(13.))
                .child(hover_layer(key))
                .child(crate::widgets::placed(&places, "main:zone"))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.show_zones(cx);
                }))
                .child(Icon::default().path("icons/globe.svg").with_size(px(14.)).text_color(theme.muted_foreground))
                .when(zone_full, |d| d.child(div().min_w_0().truncate().child(zone_words.clone())))
                .when(!zone_full, |d| {
                    let words = zone_words.clone();
                    d.managed_tooltip(move |window, cx| tip(words.clone(), window, cx))
                })
                .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(12.)).text_color(theme.muted_foreground))
        });
        let head = calendar.then(|| {
            let (t_page, way, moving) = self.turning();
            // The page's name, pressed for another date (`goto.rs`), lit
            // while that is asked.
            let (key, places) = ("main-title", self.main.places.clone());
            let asked = self.main.goto.is_some();
            let title = title.map(|title| {
                h_flex()
                    .id(key)
                    .relative()
                    .min_w_0()
                    .h(px(30.))
                    .px(px(8.))
                    .mx(px(-8.))
                    .rounded(px(8.))
                    .cursor_pointer()
                    .lights_or(key, asked, theme.foreground.opacity(0.06), theme.foreground.opacity(0.06))
                    .child(crate::widgets::placed(&places, "main:title"))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .when(!asked, |d| d.managed_tooltip(|window, cx| tip(crate::goto::tip_words(), window, cx)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.go_to_date(window, cx);
                    }))
                    .child(div().relative().min_w_0().truncate().top(px(way * 4. * (1. - t_page))).opacity(t_page).when(moving, |d| d.child(next_frame())).text_size(px(20.)).font_weight(FontWeight::BOLD).whitespace_nowrap().child(words(title)))
            });
            let nav = self.steps(false, tight, cx);
            (title, nav)
        });
        let (title, nav) = head.unzip();
        let title = title.flatten();
        // One line: the steps either side of Today and the page's name at
        // the left, as far from the card's edge as from its top; the views,
        // then the zone, at the right.
        Self::drag_region(h_flex().relative().h(TITLEBAR_H - FRAME).flex_shrink_0().px(px(EDGE)).gap(px(gap)).items_center())
            .children(nav)
            .children(title)
            .child(div().flex_1())
            .children(views.map(|v| div().flex_shrink_0().child(v)))
            .children(zone)
            .into_any_element()
    }

    /// The ways to the pages beside, either side of Today: at the left of the
    /// card's line, and the same again at the panel's foot (`foot`), in the
    /// card's lower right corner, whichever is nearer the hand.
    fn steps(&self, foot: bool, tight: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let at = if foot { "main-foot" } else { "main" };
        let step = |icon: &'static str, by: i32, keys: &'static str, cx: &mut Context<Self>| {
            let key = format!("{at}-{}", if by < 0 { "before" } else { "after" });
            div()
                .id(ElementId::Name(key.clone().into()))
                .relative()
                .size(px(30.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .bg(theme.foreground.opacity(0.05 + 0.06 * lit(&key)))
                .child(hover_layer(key))
                .managed_tooltip(move |window, cx| tip(keys, window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.main_step(by, cx);
                }))
                .child(Icon::default().path(icon).with_size(px(16.)).text_color(theme.foreground.opacity(0.7)))
        };
        let key = format!("{at}-today");
        let today = div()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .h(px(30.))
            .px(px(if tight { 14. } else { 18. }))
            .flex()
            .items_center()
            .rounded_full()
            .cursor_pointer()
            .bg(theme.primary.blend(theme.primary_foreground.opacity(0.12 * lit(&key))))
            .text_color(theme.primary_foreground)
            .text_size(px(14.))
            .font_weight(FontWeight::SEMIBOLD)
            .child(hover_layer(key))
            .managed_tooltip(|window, cx| tip("⌘T", window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                let today = this.today;
                this.main_choose(today, cx);
            }))
            .child(t("Today"));
        let places = self.main.places.clone();
        h_flex()
            .relative()
            .when(!foot, |d| d.child(crate::widgets::placed(&places, "main:nav")))
            .flex_shrink_0()
            .gap(px(if tight { 6. } else { 8. }))
            .items_center()
            .child(step("icons/chevron-left.svg", -1, "⌘←", cx))
            .child(today)
            .child(step("icons/chevron-right.svg", 1, "⌘→", cx))
            .into_any_element()
    }

    /// The card's lower right corner: the steps again, as far from its edges
    /// as those of the line are, in a room of their own under what scrolls,
    /// which fades out over it: a line drawn there showed them off the middle.
    /// They are the panel's, and go with it: in a window too narrow for it the
    /// calendar has the whole of the card.
    fn steps_foot(&self, cx: &mut Context<Self>) -> Div {
        h_flex().h(px(30. + 2. * EDGE)).flex_shrink_0().px(px(EDGE)).items_center().justify_end().child(self.steps(true, false, cx))
    }

    /// The time zones under the line's button, few: the Mac's own, the two
    /// chosen last besides it, and More…, which opens the whole table.
    pub(crate) fn show_zones(&mut self, cx: &mut Context<Self>) {
        if self.menus.open.is_some() && matches!(self.menu_on, Some(crate::edit::MenuOn::Zone)) {
            self.menus.close(cx);
            self.menu_on = None;
            cx.notify();
            return;
        }
        let Some(under) = self.main.places.borrow().get("main:zone").copied() else { return };
        let chosen = self.cfg.calendar.time_zone.clone();
        let mac = crate::sys::mac_zone();
        let lead = |z: Option<&str>| SharedString::from(crate::sys::offset_text(crate::sys::zone_offset(z)));
        let mut entries = vec![crate::menu::Entry::Lead { id: "system".into(), lead: lead(None), label: mac_zone_words().into(), note: crate::sys::zone_name(None).into(), chosen: chosen.is_none() }];
        // The one in use first among the others, then those chosen last.
        let mut others: Vec<String> = chosen.iter().chain(&self.cfg.calendar.recent_zones).filter(|z| Some(z.as_str()) != mac.as_deref()).cloned().collect();
        others.dedup();
        let mut seen = Vec::new();
        others.retain(|z| if seen.contains(z) { false } else { seen.push(z.clone()); true });
        others.truncate(2);
        entries.extend(others.into_iter().map(|z| crate::menu::Entry::Lead { lead: lead(Some(&z)), label: crate::edit::zone_words(&z).0.into(), note: crate::edit::zone_words(&z).1.into(), chosen: chosen.as_deref() == Some(z.as_str()), id: z.into() }));
        entries.push(crate::menu::Entry::Rule);
        entries.push(crate::menu::Entry::Choice { id: "more".into(), icon: "icons/globe.svg", label: t("More…").into(), picture: false, chosen: false });
        self.menu_on = Some(crate::edit::MenuOn::Zone);
        self.menu_place = None;
        self.menus.show_under("card", under, entries);
        if let Some(m) = self.menus.open.as_mut() {
            m.what = "main";
            m.least = None;
        }
        cx.notify();
    }

    /// The whole table of zones, from More…: the Mac's own at the top, then
    /// the world's, a city each, from the farthest behind UTC to the
    /// farthest ahead, under a scrollbar, the one chosen in view.
    pub(crate) fn show_zones_all(&mut self, cx: &mut Context<Self>) {
        let Some(under) = self.main.places.borrow().get("main:zone").copied() else { return };
        let chosen = self.cfg.calendar.time_zone.clone();
        let lead = |z: Option<&str>| SharedString::from(crate::sys::offset_text(crate::sys::zone_offset(z)));
        let mut entries = vec![crate::menu::Entry::Lead { id: "system".into(), lead: lead(None), label: mac_zone_words().into(), note: crate::sys::zone_name(None).into(), chosen: chosen.is_none() }, crate::menu::Entry::Rule];
        let mut names: Vec<&str> = crate::sys::ZONES.to_vec();
        if let Some(c) = chosen.as_deref().filter(|c| !names.contains(c)) {
            names.push(c);
        }
        names.sort_by_key(|z| crate::sys::zone_offset(Some(z)));
        entries.extend(names.into_iter().map(|z| crate::menu::Entry::Lead { id: z.to_string().into(), lead: lead(Some(z)), label: crate::edit::zone_words(z).0.into(), note: crate::edit::zone_words(z).1.into(), chosen: chosen.as_deref() == Some(z) }));
        self.menu_on = Some(crate::edit::MenuOn::Zone);
        self.menu_place = None;
        self.menus.show_under("card", under, entries);
        if let Some(m) = self.menus.open.as_mut() {
            m.what = "main";
            m.least = None;
            let most = (self.main.view_h.get() - f32::from(under.bottom()) - 80.).clamp(160., 288.);
            m.most = Some(px(most));
            m.pinned = true;
            let at = m.entries.iter().position(|e| matches!(e, crate::menu::Entry::Lead { chosen: true, .. })).unwrap_or(0);
            let y = ((at as f32 - 2.) * 32. - most / 2. + 16.).max(0.);
            m.scroll.set_offset(point(px(0.), px(-y)));
        }
        cx.notify();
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
        // A reminder asked for on a day is due on it.
        let asked = day;
        let day = day.unwrap_or(self.main.day);
        let home = self.home_for_new(reminder, source.as_deref(), true);
        let (target, draft) = if reminder {
            let today = source.as_deref().unwrap_or(&self.main.list) == "today";
            let d = toki_core::edit::ReminderDraft::new_on(asked.or(today.then_some(self.today)), home);
            (crate::edit::Target::NewReminder, crate::edit::Draft::Reminder(d))
        } else {
            let now = crate::sys::moment(crate::sys::now());
            let d = toki_core::edit::EventDraft::new_on(day, now, home, self.first_alerts());
            (crate::edit::Target::NewEvent, crate::edit::Draft::Event(d))
        };
        // Beside the place asked from, the day's place on the page, or the
        // button that asked.
        let place = place.into_iter().chain([format!("main:day-{}", day.number()), "main:new".to_string()]).find(|k| self.main.places.borrow().contains_key(k)).unwrap_or_else(|| "main:new".into());
        self.open_editor(place, target, None, draft, cx);
    }

    // -- the panel ----------------------------------------------------------------------------

    /// Beside each of the calendar's pages, at one width, what the page
    /// cannot show: for the day and the month the day chosen, whole; for
    /// the week and the year theirs, summed (`panel.rs`). It comes up
    /// whole as the card's list does at each other day, week or year.
    fn render_panel(&mut self, _: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let shown = self.is_calendar() && !self.main.panel_squeezed;
        let moving = self.motion.amount("main-panel-in", shown, cx);
        let at = moving.unwrap_or(if shown { 1. } else { 0. });
        if at <= 0. {
            return None;
        }
        let theme = cx.theme().clone();
        let d = self.main.day;
        // What it shows: the page's, or the last page's while it goes.
        let view = if shown { self.main.view } else { self.main.panel_day.day.0 };
        let key = match view {
            "week" => self.week_of(d),
            "year" => Day::new(d.year, 1, 1),
            _ => d,
        };
        self.main.panel_day.show((view, key));
        let (up, rising) = self.main.panel_day.now();
        let second = self.second();
        let head = match view {
            "week" => {
                let last = key.plus(6);
                crate::panel::head(&theme, Some(day_text(Shape::Month, key)), format!("{} – {}", key.day, last.day), None, false, None)
            }
            "year" => {
                let under = crate::second::year(second, d.year);
                crate::panel::head(&theme, None, day_text(Shape::Year, d), None, d.year == self.today.year, under)
            }
            _ => {
                let under = crate::second::full(second, d);
                crate::panel::head(&theme, Some(day_text(Shape::Month, d)), d.day.to_string(), Some(weekday_name(d)), d == self.today, under)
            }
        };
        // The weather at the head: the day's, or the week's days.
        let weather = match view {
            "week" => self.weather_week(key, cx),
            "year" => self.weather_year(d.year, cx),
            _ => self.weather_card(d, cx),
        };
        let mut sections: Vec<AnyElement> = weather.into_iter().collect();
        sections.extend(match view {
            "day" => self.day_sections(d, cx),
            "week" => self.week_sections(key, cx),
            "year" => self.year_sections(d.year, cx),
            _ => {
                let mut rows = crate::sight::Rows::new(&self.main.panel_scroll, self.main.panel_rows_top.get(), PANEL_ROW_GAP, PANEL_ROW_GUESS);
                for item in self.day_things(d) {
                    let key = match &item {
                        crate::views::Owned::Event(e) => event_key(e),
                        crate::views::Owned::Reminder(r) => row_key(r),
                    };
                    let open = self.reveals(&key) || self.detail.as_ref().is_some_and(|o| o.key == key);
                    let tall = self.main.tall.get(&format!("main:panel-{key}")).copied();
                    if !rows.passes(tall, open) {
                        rows.row(self.panel_row(item, &theme, cx));
                    }
                }
                let empty = rows.is_empty();
                let rows = rows.done();
                let (top_at, list) = (self.main.panel_rows_top.clone(), self.main.panel_scroll.clone());
                let mark = canvas(move |b, _, _| top_at.set(f32::from(b.origin.y - list.bounds().origin.y - list.offset().y)), |_, _, _, _| ()).absolute().top_0().left_0().size_0();
                vec![v_flex().relative().mx(px(-6.)).gap(px(PANEL_ROW_GAP)).child(mark).children(rows).when(empty, |l| l.child(div().px(px(6.)).py(px(4.)).text_color(theme.muted_foreground).child(words(t("Nothing on this day"))))).into_any_element()]
            }
        });
        self.main.scrollers.name(&self.main.panel_scroll);
        let body = v_flex()
            .id("main-panel-list")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.main.panel_scroll)
            .px(px(18.))
            .pt(px(6.))
            .pb(px(18.))
            .gap(px(18.))
            .children(sections);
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
                        .child(crate::widgets::placed(&places, "main:new").bottom_auto().h(px(60.)))
                        .child(v_flex().flex_1().min_h_0().opacity(up).when(rising, |d| d.child(next_frame())).child(head).child(v_flex().relative().flex_1().min_h_0().child(body).children(crate::widgets::edge_fade(&self.main.panel_scroll, theme.background, false, px(0.))).vertical_scrollbar(&self.main.panel_scroll)))
                        .child(self.steps_foot(cx)),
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
        let ground = mix(ink.opacity(if dark { 0.2 } else { 0.13 }), ink.opacity(if dark { 0.3 } else { 0.21 }), lit(&hover).max(shown));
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
            .child(crate::widgets::placed(&places, at))
            .children(self.mark(&key, ink, Corners::all(px(8.))))
            .child(div().absolute().left(px(5.)).top(px(6.)).bottom(px(6.)).w(px(3.)).rounded_full().bg(ink))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                if e.click_count() == 2 {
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

    /// A thing's details beside its place on the page, or, open, put away.
    pub(crate) fn main_open(&mut self, key: String, place: String, cx: &mut Context<Self>) {
        if !self.opens(&key, cx) {
            return;
        }
        let Some(beside) = self.main_beside(&place, cx) else { return };
        self.open_beside(key, beside, None, None, cx);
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



/// A section's icon and its name.
pub(crate) fn section_look(section: &str) -> (&'static str, &'static str) {
    match section {
        "reminders" => ("icons/circle-check.svg", t("Reminders")),
        _ => ("icons/calendar.svg", t("Calendars")),
    }
}

/// A section's mark, Onyx's vault's: its icon on a tile of the accent.
fn section_mark(icon: &'static str, size: f32, theme: &gpui_component::Theme) -> AnyElement {
    div().size(px(size)).flex_shrink_0().rounded(px(size * 0.28)).bg(theme.primary).flex().items_center().justify_center().child(Icon::default().path(icon).with_size(px(size * 0.66)).text_color(theme.primary_foreground)).into_any_element()
}

/// The Mac's own zone, as the list of zones and the card's way back to it have
/// it.
pub(crate) fn mac_zone_words() -> String {
    crate::i18n::tf("The Mac's ({zone})", &[("zone", &mac_place())])
}

/// The Mac's own zone as Follow the Mac names it: its city, or its name
/// when it has none (GMT, UTC).
fn mac_place() -> String {
    match crate::sys::zone_city(None) {
        city if city.is_empty() => crate::sys::zone_name(None),
        city => city,
    }
}
