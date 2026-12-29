//! The calendar: a card hung from the menu bar item by an arrow, the month
//! at its top and under it what the chosen day holds, or, on its other tab,
//! every open reminder in its group.
//!
//! The window is gpui's pop-up panel, which does not make Toki the app in
//! front, borderless and at the floating level (`sys::float_card_window`),
//! with the card and its arrow drawn here (`bubble.rs`); Onyx's menu bar
//! note (`onyx/crates/onyx-app/src/menubar.rs`) is where that comes from. It
//! goes when another window or app takes the keyboard or a press lands in
//! another app, unless it is pinned. It opens on today.
//!
//! The card is as tall as what it holds: the month's own weeks, and the
//! day's list up to `MOST_H`, past which the list scrolls. It is never
//! shorter than the month over a day with nothing on it, on either tab.
//! What it holds is measured as it is drawn, and the card goes to its new
//! height over a moment, its top where it is (`Toki::fit`). The window
//! takes the larger height before the card grows and the smaller after it
//! has shrunk.
//!
//! A press on a row opens its details in a window beside the card
//! (`detail.rs`).
//!
//! The view (`Card`) draws the app's `Toki`, so every listener here is its
//! own. It is opened a moment after it is asked for: gpui draws a window as
//! it opens it, and a view drawn while it is being updated panics.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Root, Sizable as _, Theme};

use settings_panel::{Said, NOTE_FOR};
use toki_core::agenda::{groups, on_day, Access, Event, Every, Group, Item, Reminder};
use toki_core::day::Day;
use toki_core::config::Config;

use crate::bubble::{Bubble, Fade, Side, ARROW_H, ARROW_W, GO, RADIUS, SHADE};
use crate::fonts::{words, Words};
use crate::i18n::{t, tf};
use crate::sight::Rows;
use crate::sys::store::Kind;
use crate::sys::{day_text, time_text, Backing, Laid, Shape};
use crate::toki::{color, event_key, row_key, Escape, OpenSettings, Toki};
use crate::ui_state::UiState;
use crate::widgets::{Lights as _, edge_fade, hover_layer, lit, lively, mix, turned, next_frame, small_pill, swallow_click, tip, Press, PAGE_IN, SLIDE};

actions!(toki_card, [TogglePin, Today, MonthBefore, MonthAfter, DayBefore, DayAfter, WeekBefore, WeekAfter, CalendarTab, RemindersTab, UndoTick, RedoTick, NewThing]);

/// The calendar's own keys, bound only while its window has the keyboard.
pub const CONTEXT: &str = "Card";

/// A day's square, and the discs in it: the chosen day's, and today's a
/// little smaller, so a chosen today shows both.
const SQUARE_W: f32 = 48.;
const SQUARE_H: f32 = 44.;
const CHOSEN: f32 = 42.;
const TODAY: f32 = 37.;
/// The room at the card's sides.
const PAD: f32 = 14.;
pub const CARD_W: f32 = SQUARE_W * 7. + PAD * 2.;
/// The most the card is tall, on a screen with the room.
const MOST_H: f32 = 720.;
/// Room kept between the card and the screen's sides, and under the bar.
pub const SIDE: f32 = 8.;
const BELOW: f32 = 2.;
/// The row over everything: the tabs, this far in from the card's edges
/// all round, so their outer corners go round with the card's, and the
/// line under them.
const TAB_IN: f32 = 8.;
/// Each end of the head's row, the way to the main window and the pin: a
/// square as tall as the tabs.
const END_W: f32 = TAB_H;
/// A tab's corners, between the ends' outer ones and square.
const TAB_R: f32 = 6.;
const TAB_H: f32 = 30.;
const HEAD_H: f32 = TAB_IN * 2. + TAB_H + 1.;
/// The month but its weeks: its name's row, the days' letters, its foot.
const MONTH_HEAD: f32 = 44.;
const LETTERS_H: f32 = 18.;
const MONTH_FOOT: f32 = 8.;
/// The chosen day's name, over its list.
const DAY_HEAD: f32 = 38.;
/// What a list with nothing in it says, and the room under every list.
const NONE_H: f32 = 36.;
const LIST_FOOT: f32 = 12.;
const BUTTON: f32 = 28.;
/// The foot under both tabs: a hairline the list goes under, and its two
/// buttons for something new with the card's room on every side.
const NEW_H: f32 = 42.;
const FOOT_H: f32 = 1. + NEW_H;
/// The line that names another zone than the Mac's, over the foot.
const ZONE_H: f32 = 34.;
/// The column a row's time or day stands in: this wide, and wider for a
/// list with longer ones in it, up to a point (`Toki::when_width`).
const WHEN_W: f32 = 70.;
const WHEN_MOST: f32 = 128.;
const WHEN_PX: f32 = 11.;
const TICK: f32 = 16.;

/// The window's root: the app's `Toki`, drawn as the calendar.
pub struct Card(WeakEntity<Toki>);

impl Render for Card {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        match self.0.upgrade() {
            Some(m) => m.update(cx, |m, cx| m.render_card(window, cx)),
            None => div().into_any_element(),
        }
    }
}

// -- the window ----------------------------------------------------------------------

impl Toki {
    pub(crate) fn is_open(&self) -> bool {
        self.window.is_some() && !self.going
    }

    /// The item's click: the calendar opens, or goes.
    pub(crate) fn toggle(&mut self, cx: &mut Context<Self>) {
        if self.is_open() {
            self.close(cx);
        } else if !self.shut.is_some_and(|at| crate::sys::by_this_press(at.elapsed())) {
            self.open(cx);
        }
    }

    /// The window under the item, coming in on today; with the item out of
    /// sight, at the top of the first screen's middle.
    pub(crate) fn open(&mut self, cx: &mut Context<Self>) {
        self.open_as(false, cx);
    }

    /// The calendar shown while a setting that changes its look is moved:
    /// it comes without the keyboard, which stays with the settings, and
    /// goes by itself a while after the last call.
    pub(crate) fn show_look(&mut self, cx: &mut Context<Self>) {
        const LOOKED_AT: Duration = Duration::from_millis(2600);
        if !self.is_open() {
            self.open_as(true, cx);
        }
        self.looked = Instant::now();
        if self.looking && !self.looking_waits {
            self.looking_waits = true;
            cx.spawn(async move |this, cx| loop {
                let Ok(left) = this.update(cx, |this, _| LOOKED_AT.checked_sub(this.looked.elapsed())) else { break };
                if let Some(left) = left {
                    cx.background_executor().timer(left + Duration::from_millis(10)).await;
                    continue;
                }
                let _ = this.update(cx, |this, cx| {
                    this.looking_waits = false;
                    if std::mem::take(&mut this.looking) {
                        this.close(cx);
                    }
                });
                break;
            })
            .detach();
        }
    }

    fn open_as(&mut self, looking: bool, cx: &mut Context<Self>) {
        self.looking = looking;
        if self.window.is_some() {
            if std::mem::take(&mut self.going) {
                // Back from as far as it had gone.
                self.fade = self.fade.turned(1.);
                crate::sys::set_menu_bar_open(true);
            }
            let focus = self.focus.clone();
            self.with_window(
                move |window, cx| {
                    window.activate_window();
                    window.focus(&focus, cx);
                },
                cx,
            );
            cx.notify();
            return;
        }
        crate::sys::heal_menu_bar();
        let Some((display, bounds, at, arrow_x)) = Self::place(cx) else { return };
        (self.card_at, self.arrow_x) = (at, arrow_x);
        self.room = f32::from(bounds.size.height) - ARROW_H - SHADE;
        self.tall = Default::default();
        self.window_h.set(f32::from(bounds.size.height));
        self.heights.borrow_mut().retain(|k, _| k != DAY_LIST && k != REMINDER_LIST);
        self.going = false;
        // Before the window, whose first frame makes the one it keeps.
        self.backing = None;
        // From the first frame that knows how tall the card is.
        self.fade = Fade::coming();
        self.mind_the_day(cx);
        if std::env::var_os("TOKI_GO").is_none() {
            self.check_updates_daily(cx);
            self.go_today(cx);
            self.tab = "calendar";
        }
        (self.month_at, self.day_at, self.plate_from) = (None, None, None);
        self.list_day = DayList::new(self.chosen);
        self.list_scroll.set_offset(point(px(0.), px(0.)));
        self.read(true, cx);
        crate::sys::set_menu_bar_open(true);
        cx.spawn(async move |this, cx| {
            let weak = this.clone();
            let opened = cx.update(|cx| {
                cx.open_window_sync(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: None,
                        focus: !looking,
                        show: true,
                        kind: WindowKind::PopUp,
                        is_movable: false,
                        is_resizable: false,
                        is_minimizable: false,
                        display_id: Some(display),
                        window_background: WindowBackgroundAppearance::Transparent,
                        app_id: Some("Toki".into()),
                        ..Default::default()
                    },
                    move |window, cx| {
                        crate::look::apply(&Config::load().app.appearance, Some(window), cx);
                        window
                            .observe_window_appearance(|window, cx| {
                                crate::look::apply(&Config::load().app.appearance, Some(window), cx);
                            })
                            .detach();
                        crate::sys::float_card_window(window);
                        let view = cx.new(|cx| {
                            if let Some(m) = weak.upgrade() {
                                cx.observe(&m, |_, _, cx| cx.notify()).detach();
                            }
                            Card(weak)
                        });
                        // The toolkit's root lays the theme's ground under the
                        // whole window; here the card and its arrow are the
                        // window's shape, and round them is nothing.
                        cx.new(|cx| Root::new(view, window, cx).bg(transparent_black()))
                    },
                )
            });
            let handle = match opened {
                Ok(handle) => handle,
                Err(e) => {
                    eprintln!("toki: the calendar could not open: {e}");
                    crate::sys::set_menu_bar_open(false);
                    return;
                }
            };
            let Ok(focus) = this.update(cx, |this, _| {
                this.window = Some(handle);
                this.alpha_set.set(None);
                this.focus.clone()
            }) else { return };
            let weak = this.clone();
            let _ = handle.update(cx, |_, window, cx| {
                // Another window or app took the keyboard: it goes, unless
                // it is pinned.
                cx.observe_window_activation(window, move |_, window, cx| {
                    if !window.is_window_active() {
                        let _ = weak.update(cx, |this, cx| this.lost_keyboard(cx));
                    } else {
                        let _ = weak.update(cx, |this, _| this.looking = false);
                    }
                })
                .detach();
                window.focus(&focus, cx);
            });
        })
        .detach();
        cx.notify();
    }

    /// Something done with the window a moment on, outside this update,
    /// which the window's own work may need.
    fn with_window(&self, f: impl FnOnce(&mut Window, &mut App) + 'static, cx: &mut Context<Self>) {
        let Some(handle) = self.window else { return };
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| f(window, cx));
        });
    }

    /// Where the window goes: the display, its bounds there, the card's own
    /// place on the screens, and the arrow's from the card's left. Centered
    /// under the item and kept `SIDE` in from the screen's sides, as tall
    /// as the card may grow there.
    #[allow(clippy::type_complexity)]
    fn place(cx: &App) -> Option<(DisplayId, Bounds<Pixels>, (f32, f32), f32)> {
        let displays = cx.displays();
        // A script puts the item where it likes, and the screen's foot with
        // it: `TOKI_ITEM=40` or `TOKI_ITEM=40,560`.
        let asked: Vec<f32> = std::env::var("TOKI_ITEM").unwrap_or_default().split(',').filter_map(|n| n.parse().ok()).collect();
        let frame = asked.first().map(|x| (*x - 11., 4., 22., 22.)).or_else(crate::sys::menu_bar_frame);
        let (middle, below, display) = match frame {
            Some((x, y, w, h)) => {
                let center = point(px(x + w / 2.), px(y + h / 2.));
                let d = displays.iter().find(|d| d.bounds().contains(&center)).or(displays.first())?.clone();
                (x + w / 2., y + h + BELOW, d)
            }
            None => {
                let d = cx.primary_display().or_else(|| displays.first().cloned())?;
                let b = d.bounds();
                (f32::from(b.left()) + f32::from(b.size.width) / 2., f32::from(d.visible_bounds().top()) + BELOW, d)
            }
        };
        let b = display.bounds();
        let (left, right) = (f32::from(b.left()) + SIDE, f32::from(b.right()) - SIDE - CARD_W);
        let x = (middle - CARD_W / 2.).clamp(left, right.max(left));
        let arrow_x = (middle - x).clamp(RADIUS + ARROW_W / 2., CARD_W - RADIUS - ARROW_W / 2.);
        let room = asked.get(1).copied().unwrap_or(f32::from(display.visible_bounds().bottom())) - below - ARROW_H - SIDE;
        let h = MOST_H.min(room.max(440.));
        // From the display's top left, grown by the shadow's room at the
        // sides and under the card.
        let origin = point(px(x - SHADE) - b.left(), px(below) - b.top());
        Some((display.id(), Bounds::new(origin, size(px(CARD_W + 2. * SHADE), px(h + ARROW_H + SHADE))), (x, below + ARROW_H), arrow_x))
    }

    /// One of the calendar's two windows no longer has the keyboard. When
    /// the other has it nothing happens; else another window or app has.
    pub(crate) fn lost_keyboard(&mut self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            // The system takes it from one before it gives it to the other.
            cx.background_executor().timer(Duration::from_millis(30)).await;
            let Ok(ours) = this.update(cx, |this, _| [this.window, this.detail.as_ref().and_then(|d| d.window)]) else { return };
            let held = cx.update(|cx| ours.into_iter().flatten().any(|w| w.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false)));
            if !held {
                let _ = this.update(cx, |this, cx| this.pressed_away(cx));
            }
        })
        .detach();
    }

    /// The person moved to another desktop: the card on the one left goes,
    /// pinned or not.
    pub(crate) fn desktop_moved(&mut self, cx: &mut Context<Self>) {
        if self.is_open() && !self.going {
            self.shut = Some(Instant::now());
            self.close(cx);
        }
    }

    /// Another app took the keyboard, or a press landed in another app.
    pub(crate) fn pressed_away(&mut self, cx: &mut Context<Self>) {
        // A script's copy stays, unless its steps say it `leaves`.
        let stays = std::env::var("TOKI_GO").is_ok_and(|g| !g.split(';').any(|s| s == "leaves"));
        if !self.is_open() || self.looking || stays {
            return;
        }
        if self.pinned {
            self.close_detail(cx);
        } else {
            self.shut = Some(Instant::now());
            self.close(cx);
        }
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.put_by(false, cx);
        self.menus.close(cx);
        self.going = true;
        self.looking = false;
        self.fade = self.fade.turned(0.);
        crate::sys::set_menu_bar_open(false);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GO).await;
            let gone = this.update(cx, |this, _| if std::mem::take(&mut this.going) { (this.notice, this.backing) = (None, None); this.window.take() } else { None });
            if let Ok(Some(handle)) = gone {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
        cx.notify();
    }

    /// From the card to the main window, what was begun on it with it.
    pub(crate) fn go_to_main(&mut self, cx: &mut Context<Self>) {
        self.close(cx);
        self.take_begun_along();
        self.open_main(cx);
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        let mut ui = UiState::load();
        ui.pinned = self.pinned;
        ui.save();
        cx.notify();
    }

    pub(crate) fn show_tab(&mut self, tab: &'static str, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.close_detail(cx);
        }
        cx.notify();
    }

    /// What a key does to the month or the day, only while they show.
    fn on_calendar(&mut self, step: impl FnOnce(&mut Self, &mut Context<Self>), cx: &mut Context<Self>) {
        if self.tab == "calendar" {
            step(self, cx);
        }
    }

    /// The wheel over the month: down or to the right goes on a month, as
    /// a page would, one a stroke.
    fn turn_wheel(&mut self, e: &ScrollEvent, cx: &mut Context<Self>) {
        if let Some(by) = self.turns.hear(e, true) {
            self.step_month(by, cx);
        }
    }
}

// -- the drawing ---------------------------------------------------------------------

/// How far a change begun at `at` has run over `over`, eased, and whether
/// it still runs.
/// How long the day's list takes to come up whole.
const LIST_IN: Duration = Duration::from_millis(160);
/// How far down the day's list starts as another day is chosen.
const LIST_FROM: f32 = 0.7;

/// The day's list as the day chosen changes: it shows the new day at once,
/// in its place, a little dim, and comes up whole over a moment. Chosen
/// again while it comes up, it goes on from where it stands, so a run of
/// presses holds it steady and never dims it at each one.
#[derive(Clone, Copy)]
pub(crate) struct Comes<K> {
    pub day: K,
    from: f32,
    at: Option<Instant>,
}

/// The day's list, coming up at each other day.
pub(crate) type DayList = Comes<Day>;

impl<K: PartialEq> Comes<K> {
    pub fn new(day: K) -> Self {
        Self { day, from: 1., at: None }
    }

    /// How far up it stands, and whether it moves.
    pub fn now(&self) -> (f32, bool) {
        let Some(at) = self.at else { return (1., false) };
        let (k, moving) = crate::widgets::run(at, LIST_IN);
        (self.from + (1. - self.from) * k, moving)
    }

    /// The day the list is to show.
    pub fn show(&mut self, day: K) {
        if day != self.day {
            let (v, moving) = self.now();
            (self.day, self.from, self.at) = (day, if moving { v } else { LIST_FROM }, Some(Instant::now()));
        }
    }
}

fn run(at: Option<Instant>, over: Duration) -> (f32, bool) {
    at.map_or((1., false), |at| crate::widgets::run(at, over))
}

/// How often a group's reminders repeat.
pub(crate) fn group_name(group: Group) -> String {
    match group {
        Group::Once => t("One-time").into(),
        Group::Overdue => t("Overdue").into(),
        Group::Later => t("Later").into(),
        Group::Each(Every::Day, 1) => t("Daily").into(),
        Group::Each(Every::Week, 1) => t("Weekly").into(),
        Group::Each(Every::Month, 1) => t("Monthly").into(),
        Group::Each(Every::Month, 3) => t("Quarterly").into(),
        Group::Each(Every::Year, 1) => t("Yearly").into(),
        Group::Each(Every::Day, n) => tf("Every {n} days", &[("n", &n)]),
        Group::Each(Every::Week, n) => tf("Every {n} weeks", &[("n", &n)]),
        Group::Each(Every::Month, n) => tf("Every {n} months", &[("n", &n)]),
        Group::Each(Every::Year, n) => tf("Every {n} years", &[("n", &n)]),
    }
}

/// What is measured of what the card holds (`Toki::measured`).
const DAY_LIST: &str = "day-list";
const REMINDER_LIST: &str = "reminder-list";
/// About how tall a row is, and a group's name, before they are drawn.
const ROW_GUESS: f32 = 48.;
const GROUP_GUESS: f32 = 29.;

/// How long a notice takes to come and to go.
const NOTICE_FADE: Duration = Duration::from_millis(400);

/// `settings_panel::passing` for a card that floats, with the card's shadow
/// laid under it at `radius`: the card is solid before its shadow comes and
/// the shadow goes first (`widgets::lift`).
fn passing_lifted(id: &str, note: impl IntoElement, said: &Cell<Said>, theme: Theme, radius: Pixels, cx: &mut Context<Toki>) -> Option<AnyElement> {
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
            wake(NOTICE_FADE, cx);
            true
        }
        Said::Going(t) if now.duration_since(t) < NOTICE_FADE => true,
        Said::Going(_) => return None,
    };
    let key = ElementId::Name(format!("{id}-{}", if out { "out" } else { "in" }).into());
    // It may shrink, so words cut to the room there is end in an ellipsis.
    Some(
        div()
            .min_w_0()
            .rounded(radius)
            .child(note)
            .with_animation(key, Animation::new(NOTICE_FADE).with_easing(ease_out_quint()), move |d, t| {
                let (solid, shadow) = crate::widgets::lift(if out { 1. - t } else { t });
                d.opacity(solid).shadow(crate::widgets::float_shadow_at(&theme, shadow))
            })
            .into_any_element(),
    )
}

impl Toki {
    /// The card's height from what it holds, as last measured: the window
    /// made to fit it, and how tall the card is in this frame.
    fn fit(&mut self, window: &mut Window, cx: &mut Context<Self>) -> f32 {
        let calendar = self.tab == "calendar";
        let weeks = (self.squares.len() / 7) as f32 * SQUARE_H;
        let list = self.heights.borrow().get(if calendar { DAY_LIST } else { REMINDER_LIST }).copied();
        let first = self.tall.to == 0.;
        if let Some(list) = list {
            let month = MONTH_HEAD + LETTERS_H + weeks + MONTH_FOOT + 1. + DAY_HEAD;
            // Never under the month with an empty day, so a few reminders
            // do not leave a sliver of a card.
            let whole = HEAD_H + if calendar { month + list.max(NONE_H + LIST_FOOT) } else { list.max(month + NONE_H + LIST_FOOT) } + self.foot_h();
            // Rows that fold take the list's height along by themselves.
            let folding = !self.left.is_empty() || !self.came_in.is_empty();
            self.tall.set(whole.ceil().min(self.room), !first && !folding);
            self.over = whole > self.room + 0.5;
            self.fade.begin();
        }
        self.weeks_h.set(weeks, !first && calendar);
        let want = if first && list.is_none() { self.window_h.get() } else { self.tall.most() + ARROW_H + SHADE };
        if self.window_h.replace(want) != want {
            let at = Bounds::new(point(px(self.card_at.0 - SHADE), px(self.card_at.1 - ARROW_H)), size(px(CARD_W + 2. * SHADE), px(want)));
            crate::sys::set_window_frame(window, at, cx);
        }
        if self.tall.moving() || !self.fade.done() {
            window.request_animation_frame();
        }
        self.tall.now()
    }

    fn render_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        crate::widgets::drawing(window, cx);
        self.scrollers.begin();
        self.menus.name(&["card"], &self.scrollers);
        let theme = cx.theme().clone();
        // Its tooltips stay on the card, out of the clear room round it.
        gpui_base::keep_tooltips_in(window, px(SHADE + 4.));
        // Where each thing was at the last draw is let go: what is not drawn now
        // is no place to stand by.
        self.places.borrow_mut().clear();
        let card_h = self.fit(window, cx);
        self.reveal_next(false, window, cx);
        if self.tall.to > 0. && !self.going && self.begun_waiting(false) {
            let me = cx.entity().downgrade();
            window.on_next_frame(move |_, cx| {
                let _ = me.update(cx, |this, cx| this.show_begun(false, cx));
            });
        }
        let calendar = self.tab == "calendar";
        let page = if calendar { self.render_calendar(window, cx) } else { self.render_reminders(window, cx) };
        let head = self.render_head(cx);
        let notice = self.render_notice(&theme, cx);
        let card = v_flex()
            .absolute()
            .top(px(ARROW_H))
            .left(px(SHADE))
            .w(px(CARD_W))
            .h(px(card_h))
            .overflow_hidden()
            .child(head)
            .child(crate::widgets::page_in(format!("card-{}", self.tab), v_flex().flex_1().min_h_0().child(page)))
            .children(self.render_zone(&theme, cx))
            .children(self.render_foot(&theme, cx))
            .children(notice);
        let shape = Bubble { x: SHADE, y: ARROW_H, w: CARD_W, h: card_h, side: Side::Top, at: self.arrow_x };
        let backing = self.backing.get_or_insert_with(|| Rc::new(Backing::new(window))).clone();
        let shape = lay(shape, (CARD_W + 2. * SHADE, self.window_h.get()), self.glass(), backing.as_ref().as_ref(), &theme);
        // The window fades as a whole, as the system composes it, its
        // shadow with it; the system is told only of a change.
        let alpha = self.fade.now();
        if self.alpha_set.replace(Some(alpha)) != Some(alpha) {
            crate::sys::set_window_alpha(window, alpha);
        }
        let router = cx.entity().downgrade();
        // The calendar's own menu: a right click's.
        let pick = Rc::new(|this: &mut Self, _: &'static str, id: SharedString, _: &mut Window, cx: &mut Context<Self>| this.card_pick(&id, cx));
        let close = Rc::new(|this: &mut Self, cx: &mut Context<Self>| {
            this.menus.close(cx);
            this.menu_on = None;
            cx.notify();
        });
        let ours = |m: &crate::menu::Menu| m.what == "card";
        let menu = if self.menus.drawn().is_some_and(ours) { self.menus.render(pick, close, cx) } else { None };
        div()
            .size_full()
            .relative()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .font(self.font.clone())
            .text_color(theme.foreground)
            .text_size(px(13.))
            // A press anywhere on the card puts a row's details away, and the
            // same press on their own row does not open them again.
            .capture_key_down(cx.listener(|this, _, _, _| this.near_main = false))
            .capture_any_mouse_down(cx.listener(|this, _, _, cx| {
                this.near_main = false;
                this.press_puts_away(cx);
            }))
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| this.toggle_pin(cx)))
            .on_action(cx.listener(|this, _: &Today, _, cx| {
                this.show_tab("calendar", cx);
                this.go_today(cx);
            }))
            .on_action(cx.listener(|this, _: &MonthBefore, _, cx| this.on_calendar(|this, cx| this.step_month(-1, cx), cx)))
            .on_action(cx.listener(|this, _: &MonthAfter, _, cx| this.on_calendar(|this, cx| this.step_month(1, cx), cx)))
            .on_action(cx.listener(|this, _: &DayBefore, _, cx| this.on_calendar(|this, cx| this.step_day(-1, cx), cx)))
            .on_action(cx.listener(|this, _: &DayAfter, _, cx| this.on_calendar(|this, cx| this.step_day(1, cx), cx)))
            .on_action(cx.listener(|this, _: &WeekBefore, _, cx| this.on_calendar(|this, cx| this.step_day(-7, cx), cx)))
            .on_action(cx.listener(|this, _: &WeekAfter, _, cx| this.on_calendar(|this, cx| this.step_day(7, cx), cx)))
            .on_action(cx.listener(|this, _: &CalendarTab, _, cx| this.show_tab("calendar", cx)))
            .on_action(cx.listener(|this, _: &RemindersTab, _, cx| this.show_tab("reminders", cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Duplicate, _, cx| this.duplicate(None, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::EditOpen, _, cx| this.edit_open(cx)))
            .on_action(cx.listener(|this, _: &crate::shell::DeleteOpen, _, cx| this.delete_open(cx)))
            .on_action(cx.listener(|this, _: &gpui_component::input::Copy, _, cx| {
                this.copy_thing(None, cx);
            }))
            .on_action(cx.listener(|this, _: &gpui_component::input::Paste, _, cx| {
                let day = this.chosen;
                this.paste_on(day, cx)
            }))
            .on_action(cx.listener(|this, _: &UndoTick, _, cx| this.undo(cx)))
            .on_action(cx.listener(|this, _: &RedoTick, _, cx| this.redo(cx)))
            .on_action(cx.listener(|this, _: &Escape, _, cx| {
                if this.menus.open.is_some() {
                    this.menus.close(cx);
                    this.menu_on = None;
                    cx.notify();
                } else if this.detail.is_some() && !this.detail_untouched(cx) {
                    this.end_detail(cx)
                } else {
                    // What came back from before and was not gone on with is
                    // put by again with the card.
                    this.close(cx)
                }
            }))
            .on_action(cx.listener(|this, _: &crate::shell::OpenMain, _, cx| this.go_to_main(cx)))
            .on_action(cx.listener(|this, _: &NewThing, _, cx| {
                let (reminder, day) = (this.tab == "reminders" || !this.writable(false), this.chosen);
                this.begin_new(reminder, day, cx);
            }))
            .on_action(cx.listener(|this, _: &crate::CloseWindow, _, cx| this.close(cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.open_settings(None, cx)))
            .child(shape)
            .child(card)
            .children(menu)
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        window.on_mouse_event(move |_: &ScrollEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture {
                                // The row goes from under its details' arrow.
                                let _ = router.update(cx, |s, cx| s.close_detail(cx));
                            }
                        });
                    },
                )
                .absolute()
                .size_0(),
            )
            // The scroll router, before any scroller hears the wheel.
            .child(crate::scroll::router(&self.scrollers, cx.entity_id()))
            .into_any_element()
    }

    /// The row over everything: at its ends the way to the main window and
    /// the pin, each a square with its outer corner going round with the
    /// card's, and between them the two tabs, their corners a little round,
    /// each with its icon before its name.
    fn render_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (accent, ink, pinned) = (theme.link, theme.foreground, self.pinned);
        let round = px(RADIUS - TAB_IN);
        let tab = |key: &'static str, icon: &'static str, label: &'static str, cx: &mut Context<Self>| {
            let on = self.tab == key;
            // The wash goes from one tab to the other where it stands.
            let moving = self.motion.amount(&format!("card-{key}"), on, cx);
            let at = moving.unwrap_or(if on { 1. } else { 0. });
            // The pointer's wash and the chosen one's are one ground, so
            // the press that chooses it takes the one into the other.
            let hover = format!("card-tab-{key}");
            let wash = if theme.mode.is_dark() { 0.2 } else { 0.14 } * at + 0.06 * lit(&hover) * (1. - at);
            let color = mix(ink.opacity(0.78), accent, at);
            let icon = turned(&hover, icon, on);
            div()
                .id(key)
                .relative()
                .flex_1()
                .h_full()
                .rounded(px(TAB_R))
                .flex()
                .gap(px(7.))
                .items_center()
                .justify_center()
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(color)
                .bg(accent.opacity(wash))
                .child(hover_layer(hover))
                .when(moving.is_some(), |d| d.child(next_frame()))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.show_tab(key, cx);
                }))
                .child(Icon::default().path(icon).with_size(px(15.)).text_color(color))
                .child(words(label))
        };
        // An end of the row: an icon on a cell as tall as the tabs, washed
        // whole under the pointer, its outer corner the card's.
        let end = |id: &'static str, left: bool| {
            let key = format!("card-{id}");
            div()
                .id(id)
                .relative()
                .w(px(END_W))
                .h_full()
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .rounded(px(TAB_R))
                .map(|d| if left { d.rounded_tl(round) } else { d.rounded_tr(round) })
                .lights(key, ink.opacity(0.07))
        };
        let calendar = tab("calendar", "icons/calendar.svg", t("Calendar"), cx);
        let reminders = tab("reminders", "icons/circle-check.svg", t("Reminders"), cx);
        let open = end("open-main", true)
            .managed_tooltip(|window, cx| tip(t("Open Toki (⌘O)"), window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.go_to_main(cx);
            }))
            .child(Icon::default().path(lively("card-open-main", "icons/app-window.svg")).with_size(px(16.)).text_color(theme.muted_foreground));
        let held = self.motion.amount("card-pinned", pinned, cx).unwrap_or(if pinned { 1. } else { 0. });
        let pin = end("pin", false)
            .managed_tooltip(move |window, cx| tip(if pinned { t("Auto-Hide Window (⌘⇧P)") } else { t("Pin the Window (⌘⇧P)") }, window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.toggle_pin(cx);
            }))
            .child(Icon::default().path(turned("card-pin", "icons/pin.svg", pinned)).with_size(px(15.)).text_color(mix(theme.muted_foreground, accent, held)))
            .when(held > 0. && held < 1., |d| d.child(next_frame()));
        // The line is a box of its own: a border on one side of a box with no
        // ground left a trace of itself along the other.
        v_flex()
            .h(px(HEAD_H))
            .flex_shrink_0()
            // Between the cells the room there is around them, so each
            // stands on its own.
            .child(h_flex().flex_1().min_h_0().p(px(TAB_IN)).gap(px(TAB_IN)).child(open).child(calendar).child(reminders).child(pin))
            .child(div().h(px(1.)).bg(line(&theme)))
            .into_any_element()
    }

    // -- the month -------------------------------------------------------------------

    fn render_calendar(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let month = self.render_month(cx);
        let day = self.render_day(window, cx);
        v_flex().size_full().child(month).child(div().mx(px(PAD)).h(px(1.)).flex_shrink_0().bg(line(&theme))).child(day).into_any_element()
    }

    fn render_month(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let wash = |key: &str| theme.foreground.opacity(0.07 * lit(key));
        let arrow = |id: &'static str, icon: &'static str, by: i32, label: &'static str, cx: &mut Context<Self>| {
            let hover = format!("card-{id}");
            div()
                .id(id)
                .relative()
                .size(px(BUTTON))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .cursor_pointer()
                .bg(wash(&hover))
                .child(hover_layer(hover))
                .managed_tooltip(move |window, cx| tip(label, window, cx))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.step_month(by, cx);
                }))
                .child(Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground))
        };
        let (t_month, month_moves) = run(self.month_at.map(|(at, _)| at), PAGE_IN);
        let way = self.month_at.map_or(0., |(_, way)| way);
        // What the change brings rises or sinks into its place, the way the
        // months go.
        let coming = |d: Div| d.relative().top(px(way * 8. * (1. - t_month))).opacity(t_month).when(month_moves, |d| d.child(next_frame()));
        let title = div()
            .id("month-title")
            .relative()
            .h(px(BUTTON))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .bg(wash("card-month-title"))
            .child(hover_layer("card-month-title"))
            .managed_tooltip(|window, cx| tip(t("Today (⌘T)"), window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.go_today(cx);
            }))
            .child(coming(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(words(day_text(Shape::Month, self.month)))));
        let head = h_flex()
            .h(px(MONTH_HEAD))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            // Each arrow's middle over the middle of its end's column.
            .px(px((SQUARE_W - BUTTON) / 2.))
            .child(arrow("month-before", "icons/chevron-left.svg", -1, "⌘←", cx))
            .child(title)
            .child(arrow("month-after", "icons/chevron-right.svg", 1, "⌘→", cx));
        let first = usize::from(self.week_start());
        let letters = crate::sys::weekday_letters();
        let week = h_flex().h(px(LETTERS_H)).flex_shrink_0().children((0..7).map(|n| {
            div().w(px(SQUARE_W)).flex().justify_center().text_size(px(11.)).text_color(theme.muted_foreground).child(words(letters.get((n + first) % 7).cloned().unwrap_or_default()))
        }));
        // The chosen day's plate, sliding from the day before it.
        let at = |i: usize| ((i % 7) as f32 * SQUARE_W + (SQUARE_W - CHOSEN) / 2., (i / 7) as f32 * SQUARE_H + (SQUARE_H - CHOSEN) / 2.);
        let (t_day, day_moves) = run(self.day_at, SLIDE);
        let plate = self.squares.iter().position(|s| s.day == self.chosen).map(|to| {
            let (x, y) = at(to);
            let (x0, y0) = self.plate_from.map_or((x, y), at);
            div()
                .absolute()
                .left(px(x0 + (x - x0) * t_day))
                .top(px(y0 + (y - y0) * t_day))
                .size(px(CHOSEN))
                .rounded_full()
                .bg(theme.primary.opacity(if theme.mode.is_dark() { 0.26 } else { 0.18 }))
                .when(self.plate_from.is_none() && day_moves, |d| d.opacity(t_day))
                .when(day_moves, |d| d.child(next_frame()))
        });
        let lunar = self.lunar();
        let squares = self.squares.iter().enumerate().map(|(i, s)| {
            let day = s.day;
            let (today, inside) = (day == self.today, day.month == self.month.month);
            let ink = if today { theme.primary_foreground } else { theme.foreground };
            let pale = if inside || today { 1. } else { 0.36 };
            let quiet = if today { theme.primary_foreground.opacity(0.85) } else { theme.muted_foreground };
            let hover = format!("card-day-{i}");
            let ground = if day != self.chosen && !today { lit(&hover) } else { 0. };
            div()
                .id(("day", i))
                .relative()
                .w(px(SQUARE_W))
                .h(px(SQUARE_H))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    this.choose(day, cx);
                    // Twice: something new on it.
                    if e.click_count() == 2 && this.writable(false) {
                        this.begin_new(false, day, cx);
                    }
                }))
                .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    this.choose(day, cx);
                    this.day_menu(day, e.position, cx);
                }))
                .child({
                    let (places, name) = (self.places.clone(), format!("day-{}", day.number()));
                    crate::widgets::placed(&places, name)
                })
                .child(hover_layer(hover))
                .when(ground > 0., |d| d.child(div().absolute().size(px(CHOSEN)).rounded_full().bg(theme.foreground.opacity(0.06 * ground))))
                .when(today, |d| d.child(div().absolute().size(px(TODAY)).rounded_full().bg(theme.primary)))
                .child(
                    v_flex()
                        .relative()
                        .items_center()
                        .opacity(pale)
                        .child(div().h(px(if lunar { 15. } else { 18. })).line_height(px(if lunar { 15. } else { 18. })).text_size(px(if lunar { 13. } else { 14.5 })).text_color(ink).child(words(day.day.to_string())))
                        .when(lunar, |d| d.child(div().h(px(11.)).line_height(px(11.)).text_size(px(9.)).text_color(quiet).whitespace_nowrap().children(s.under.clone().map(words))))
                        .child(h_flex().h(px(4.)).mt(px(if lunar { 1. } else { 2. })).gap(px(2.)).children(s.dots.iter().map(|c| div().size(px(4.)).rounded_full().bg(if today { theme.primary_foreground } else { seen(*c, &theme) })))),
                )
        });
        let mut rows: Vec<Vec<AnyElement>> = (0..self.squares.len() / 7).map(|_| Vec::new()).collect();
        for (i, s) in squares.enumerate() {
            rows[i / 7].push(s.into_any_element());
        }
        // Each week's number in the room at the card's left, where shown.
        let numbers: Vec<Option<u8>> = self.squares.chunks(7).map(|w| self.cfg.calendar.week_numbers.then(|| self.week_number(w[0].day))).collect();
        let grid = v_flex().children(rows.into_iter().zip(numbers).map(|(r, n)| h_flex().relative().children(n.map(|n| div().absolute().left(px(-PAD + 1.)).w(px(PAD + 2.)).h_full().flex().items_center().justify_center().text_size(px(8.5)).text_color(theme.muted_foreground.opacity(0.8)).child(n.to_string()))).children(r)));
        // The month turns at the wheel, and owns a gesture begun over it as
        // any scroller does (`scroll.rs`).
        let (place, entity) = (self.month_bounds.clone(), cx.entity().downgrade());
        self.scrollers.name_own(self.month_bounds.clone(), Rc::new(move |e, _, cx| {
            let _ = entity.update(cx, |this, cx| this.turn_wheel(e, cx));
        }));
        v_flex()
            .relative()
            .flex_shrink_0()
            .px(px(PAD))
            .pb(px(MONTH_FOOT))
            .on_scroll(cx.listener(|this, e, _, cx| this.turn_wheel(e, cx)))
            .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
            .child(head)
            .child(week)
            // A month of more weeks or fewer opens and shuts over the day's
            // name under it.
            .child(div().h(px(self.weeks_h.now())).when(self.weeks_h.moving(), |d| d.overflow_hidden()).child(coming(div().child(div().relative().children(plate).child(grid)))))
            .into_any_element()
    }

    // -- the day ---------------------------------------------------------------------

    fn render_day(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        // The day chosen, coming up whole (`DayList`).
        self.list_day.show(self.chosen);
        let (t_day, moving) = self.list_day.now();
        let day = self.list_day.day;
        // The second calendar's date whole, and in the Chinese every
        // festival and term on it: the square has room for one.
        let almanac = crate::second::full(self.second(), day);
        let head = h_flex()
            .flex_shrink_0()
            .h(px(DAY_HEAD))
            .pl(px(PAD))
            .pr(px(PAD))
            .pt(px(9.))
            .gap(px(8.))
            .items_center()
            .child(
                h_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(10.))
                    .items_baseline()
                    .child(div().flex_shrink_0().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(words(day_text(Shape::Long, day))))
                    .children(almanac.map(|w| div().flex_1().min_w_0().text_right().truncate().text_size(px(12.)).text_color(theme.muted_foreground).child(words(w)))),
            );
        let here: std::collections::HashSet<String> = self.on(day).into_iter().map(|i| match i {
            Item::Event(e) => event_key(e),
            Item::Reminder(r) => row_key(r),
        }).collect();
        // What has left the day is drawn a moment more, shrinking where it
        // stood: an event put away, a reminder put away or ticked that
        // repeats and is due another day now.
        let fold = crate::widgets::FOLD_ANIM;
        let gone_e: Vec<(Event, f32)> = self.left_events.iter().filter(|(k, (e, _))| !here.contains(*k) && e.is_on(day)).map(|(_, (e, at))| (e.clone(), 1. - run(Some(*at), fold).0)).collect();
        let gone_r: Vec<(Reminder, bool, f32)> = self.left.iter().filter(|(k, l)| !here.contains(*k) && l.reminder.due.is_some_and(|d| d.on() == day)).map(|(_, l)| (l.reminder.clone(), l.ticked, 1. - run(Some(l.at), fold).0)).collect();
        let (events, reminders): (std::borrow::Cow<[Event]>, std::borrow::Cow<[Reminder]>) = if gone_e.is_empty() && gone_r.is_empty() {
            (self.events.as_slice().into(), self.reminders.as_slice().into())
        } else {
            (self.events.iter().cloned().chain(gone_e.iter().map(|(e, _)| e.clone())).collect::<Vec<_>>().into(), self.reminders.iter().cloned().chain(gone_r.iter().map(|(r, _, _)| r.clone())).collect::<Vec<_>>().into())
        };
        // What has come grows in where it stands.
        let coming = |key: &str| self.came_in.get(key).map(|at| run(Some(*at), fold)).filter(|(_, moving)| *moving).map(|(t, _)| t);
        let items: Vec<(Owned, Option<f32>, bool)> = on_day(&events, &reminders, day)
            .into_iter()
            .map(|i| match i {
                Item::Event(e) => {
                    let key = event_key(e);
                    let leaving = (!here.contains(&key)).then(|| gone_e.iter().find(|(g, _)| event_key(g) == key).map(|(_, at)| *at)).flatten();
                    (Owned::Event(e.clone()), leaving.or_else(|| coming(&key)), false)
                }
                Item::Reminder(r) => {
                    let key = row_key(r);
                    match (!here.contains(&key)).then(|| gone_r.iter().find(|(g, _, _)| row_key(g) == key)).flatten() {
                        Some((_, ticked, at)) => (Owned::Reminder(r.clone()), Some(*at), *ticked),
                        None => (Owned::Reminder(r.clone()), coming(&key), r.done),
                    }
                }
            })
            .collect();
        let empty = items.is_empty();
        let whens: Vec<Vec<String>> = items
            .iter()
            .map(|(item, ..)| match item {
                Owned::Event(e) => match e.hours_on(day) {
                    (None, None) => vec![t("All day").to_string()],
                    (Some(from), Some(to)) if from == to && e.start == e.end => vec![time_text(from)],
                    (from, to) => vec![from.map_or("…".into(), time_text), to.map_or("…".into(), time_text)],
                },
                Owned::Reminder(r) => vec![r.due.and_then(|d| d.minute()).map_or_else(|| t("All day").to_string(), time_text)],
            })
            .collect();
        self.set_when_width(whens.iter().flatten(), window);
        let mut rows = Rows::new(&self.day_scroll, 0., 0., ROW_GUESS);
        for ((item, at, ticked), when) in items.into_iter().zip(whens) {
            let key = match &item {
                Owned::Event(e) => event_key(e),
                Owned::Reminder(r) => row_key(r),
            };
            if !rows.passes(self.row_h(&key), at.is_some() || self.reveals(&key)) {
                rows.row(match item {
                    Owned::Event(e) => self.render_event(&e, when, at, cx),
                    Owned::Reminder(r) => self.render_reminder(&r, when, ticked, at, cx),
                });
            }
        }
        let rows = rows.done();
        let asks = self.render_asks(&[(Kind::Events, self.events_access == Access::Unasked || self.events_access == Access::Refused && self.asks()), (Kind::Reminders, self.reminders_access == Access::Unasked)], cx);
        let none = (empty && asks.is_none()).then(|| nothing(t("No events"), &theme));
        self.scrollers.name(&self.day_scroll);
        let list = v_flex()
            .id("day-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.day_scroll)
            .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.list_menu(e.position, cx);
            }))
            .child(self.measured(DAY_LIST, v_flex().px(px(PAD)).pb(px(LIST_FOOT)).children(asks).children(none).children(rows), cx));
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .opacity(t_day)
                    .when(moving, |d| d.child(next_frame()))
                    .child(head)
                    .child(self.scroller(list.into_any_element(), &self.day_scroll, &theme)),
            )
            .into_any_element()
    }

    fn foot_h(&self) -> f32 {
        (if self.writable(false) || self.writable(true) { FOOT_H } else { 0. }) + if self.other_zone().is_some() { ZONE_H } else { 0. }
    }

    /// The zone the calendar is shown in, while it is another than the Mac's.
    fn other_zone(&self) -> Option<&str> {
        self.cfg.calendar.time_zone.as_deref().filter(|z| Some(*z) != crate::sys::mac_zone().as_deref())
    }

    /// While the calendar is on another zone than the Mac's, whose every hour
    /// and whose today the card shows: the zone, over the foot under both tabs,
    /// and at its end the way back to the Mac's, which a press anywhere on it
    /// takes. Someone who had looked at Tokyo's time once was on it from then
    /// on, with nothing on the card to say so (the owner's decision, December
    /// 29, 2026).
    fn render_zone(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let zone = self.other_zone().map(String::from);
        let moving = self.motion.amount("card-zone", zone.is_some(), cx);
        let at = moving.unwrap_or(if zone.is_some() { 1. } else { 0. });
        if at <= 0. {
            return None;
        }
        // Going, it says what it said.
        let zone = zone.or_else(|| self.cfg.calendar.recent_zones.first().cloned())?;
        let key = "card-zone";
        let foot = self.writable(false) || self.writable(true);
        let named = crate::edit::zone_words(&zone).0;
        let on = lit(key);
        Some(
            h_flex()
                .id(key)
                .relative()
                .flex_shrink_0()
                .h(px(ZONE_H * at))
                .overflow_hidden()
                .opacity(at)
                .px(px(PAD))
                .gap(px(8.))
                .items_center()
                .border_t_1()
                .border_color(line(theme))
                // The card's corners are its own where nothing is under it.
                .when(!foot, |d| d.rounded_b(px(RADIUS - 1.)))
                .bg(theme.link.opacity(0.07 + 0.07 * on))
                .text_size(px(12.5))
                .cursor_pointer()
                .child(hover_layer(key))
                .when(moving.is_some(), |d| d.child(next_frame()))
                .on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.set_zone(None, cx);
                }))
                .child(Icon::default().path(lively(key, "icons/globe.svg")).with_size(px(14.)).flex_shrink_0().text_color(theme.link))
                .child(div().min_w_0().truncate().font_weight(FontWeight::MEDIUM).child(words(named)))
                .child(div().flex_shrink_0().text_color(theme.muted_foreground).child(words(crate::sys::offset_text(crate::sys::zone_offset(Some(&zone))))))
                .child(div().flex_1())
                .child(h_flex().flex_shrink_0().max_w(px(170.)).gap(px(5.)).items_center().text_color(mix(theme.muted_foreground, theme.link, on)).child(Icon::default().path("icons/rotate.svg").with_size(px(12.)).flex_shrink_0()).child(div().min_w_0().truncate().child(words(crate::shell::mac_zone_words()))))
                .into_any_element(),
        )
    }

    /// The card's foot, the same under both tabs so nothing moves between
    /// them: the foot itself is two buttons, a new event and a new reminder,
    /// each half of it from edge to edge with the card's corner at its end and
    /// a hairline between them. The editor opens on the day chosen, with
    /// either one a switch away from the other.
    fn render_foot(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let both = [(false, "card-new-event", "icons/calendar-plus.svg", t("New Event")), (true, "card-new-reminder", "icons/circle-plus.svg", t("New Reminder"))];
        let ink = seen(theme.link, theme);
        let both: Vec<_> = both.into_iter().filter(|(reminder, ..)| self.writable(*reminder)).collect();
        let last = both.len().saturating_sub(1);
        let buttons: Vec<AnyElement> = both
            .into_iter()
            .enumerate()
            .map(|(ix, (reminder, key, icon, label))| {
                let lit = lit(key);
                let icon = lively(key, icon);
                h_flex()
                    .id(key)
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(px(NEW_H))
                    .gap(px(7.))
                    .px(px(10.))
                    .justify_center()
                    .items_center()
                    // The card's corners are its own: a clip is square.
                    .when(ix == 0, |d| d.rounded_bl(px(RADIUS - 1.)))
                    .when(ix == last, |d| d.rounded_br(px(RADIUS - 1.)))
                    .when(ix > 0, |d| d.border_l_1().border_color(line(theme)))
                    .cursor_pointer()
                    .bg(ink.opacity(0.13 * lit))
                    .child(hover_layer(key))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        let day = this.chosen;
                        this.begin_new(reminder, day, cx);
                    }))
                    .child(Icon::default().path(icon).with_size(px(16.)).text_color(ink))
                    .child(div().truncate().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(words(label)))
                    .into_any_element()
            })
            .collect();
        (!buttons.is_empty()).then(|| h_flex().flex_shrink_0().h(px(FOOT_H)).border_t_1().border_color(line(theme)).children(buttons).into_any_element())
    }

    /// A list in its room, what is cut fading at its edges, its foot round
    /// as the card's is where no buttons are under it.
    fn scroller(&self, list: AnyElement, handle: &ScrollHandle, theme: &Theme) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            // On its way to its height the card is shorter than its list for
            // a moment, and nothing is cut then.
            .when(self.over, |d| {
                let foot = if self.foot_h() > 0. { 0. } else { RADIUS - 1. };
                d.children(cut_edges(handle, self.glass(), (px(0.), px(foot)), theme)).vertical_scrollbar(handle)
            })
    }

    /// What the card's height is made from, its own height kept by name as
    /// it is drawn.
    fn measured(&self, name: &'static str, content: Div, cx: &mut Context<Self>) -> Div {
        let (heights, entity) = (self.heights.clone(), cx.entity().downgrade());
        let seen = canvas(
            move |b, _, cx| {
                let h = f32::from(b.size.height);
                if heights.borrow_mut().insert(name.into(), h).is_none_or(|was| (was - h).abs() > 0.5) {
                    let _ = entity.update(cx, |_, cx| cx.notify());
                }
            },
            |_, _, _, _| {},
        );
        content.relative().flex_shrink_0().child(seen.absolute().inset_0())
    }

    /// What the system has to be asked for, a row each, where it would
    /// stand once given. One refused says so too, and its button goes to
    /// where that is changed: an empty day would say there is nothing on it.
    /// Reminders refused are a choice, said in their own tab alone.
    pub(crate) fn render_asks(&mut self, kinds: &[(Kind, bool)], cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let rows: Vec<AnyElement> = kinds
            .iter()
            .filter(|(_, ask)| *ask)
            .map(|(kind, _)| {
                let kind = *kind;
                let refused = if kind == Kind::Events { self.events_access } else { self.reminders_access } == Access::Refused;
                let (icon, name, id) = if kind == Kind::Events { ("icons/calendar.svg", t("Calendars"), "allow-calendars") } else { ("icons/circle-check.svg", t("Reminders"), "allow-reminders") };
                h_flex()
                    .h(px(44.))
                    .gap(px(8.))
                    .items_center()
                    .child(Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground))
                    .child(div().flex_1().child(words(name)))
                    .child(small_pill(id, if refused { "icons/external-link.svg" } else { "icons/shield.svg" }, if refused { t("Open System Settings") } else { t("Allow") }, Press::Primary, false, &theme).on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.allow(kind, true, cx);
                    })))
                    .into_any_element()
            })
            .collect();
        (!rows.is_empty()).then(|| v_flex().children(rows).into_any_element())
    }

    // -- the reminders ---------------------------------------------------------------

    fn render_reminders(&mut self, window: &Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        // The open ones, and those leaving, each where it was.
        let mut all: Vec<Reminder> = self.reminders.iter().filter(|r| !r.done).cloned().collect();
        all.extend(self.left.values().map(|l| l.reminder.clone()));
        let found: Vec<(Group, Vec<Reminder>)> = groups(&all, self.today).into_iter().map(|(g, l)| (g, l.into_iter().cloned().collect())).collect();
        let this_year = self.today.year;
        let short = |d: toki_core::day::Day| day_text(if d.year == this_year { Shape::Short } else { Shape::ShortYear }, d);
        let empty = found.is_empty();
        let when = |r: &Reminder| {
            let mut when = match r.span() {
                None => vec![t("No date").to_string()],
                Some((first, last)) if first == last => vec![short(first)],
                Some((first, last)) => vec![format!("{} –", short(first)), short(last)],
            };
            when.extend(r.due.and_then(|d| d.minute()).map(time_text));
            when
        };
        self.set_when_width(all.iter().flat_map(when).collect::<Vec<_>>().iter(), window);
        let mut rows = Rows::new(&self.list_scroll, 4., 0., ROW_GUESS);
        for (group, list) in found {
            // A group's name goes with its last row and comes with its first.
            let mut name_at: Option<f32> = Some(0.);
            let mut moving: Vec<(Option<f32>, bool)> = Vec::with_capacity(list.len());
            for r in &list {
                let key = row_key(r);
                let (at, ticked) = match self.left.get(&key) {
                    Some(l) => (Some(1. - run(Some(l.at), crate::widgets::FOLD_ANIM).0), l.ticked),
                    None => (self.came_in.get(&key).map(|at| run(Some(*at), crate::widgets::FOLD_ANIM)).filter(|(_, moving)| *moving).map(|(t, _)| t), false),
                };
                moving.push((at, ticked));
                name_at = match (name_at, at) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
            }
            let name = div().pt(px(10.)).pb(px(4.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(if group == Group::Overdue { theme.danger } else { theme.muted_foreground }).child(words(group_name(group)));
            let key = format!("group-{group:?}");
            if !rows.passes(self.heights.borrow().get(&key).copied().or(Some(GROUP_GUESS)), name_at.is_some()) {
                rows.row(self.folding(&key, name_at, name, cx));
            }
            for (r, (at, ticked)) in list.into_iter().zip(moving) {
                if !rows.passes(self.row_h(&row_key(&r)), at.is_some() || self.reveals(&row_key(&r))) {
                    rows.row(self.render_reminder(&r, when(&r), ticked, at, cx));
                }
            }
        }
        let rows = rows.done();
        let asks = self.render_asks(&[(Kind::Reminders, self.reminders_access == Access::Unasked || self.reminders_access == Access::Refused && self.asks())], cx);
        // In the middle of the card, which is taller than these words need.
        let none = (empty && asks.is_none()).then(|| div().absolute().inset_0().flex().items_center().justify_center().child(nothing(t("No reminders"), &theme)));
        self.scrollers.name(&self.list_scroll);
        let top = {
            let places = self.places.clone();
            crate::widgets::placed(&places, "list-top").bottom_auto().h(px(40.))
        };
        let list = v_flex()
            .id("reminder-list")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.list_scroll)
            .on_mouse_down(MouseButton::Right, cx.listener(|this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.list_menu(e.position, cx);
            }))
            .child(top)
            .child(self.measured(REMINDER_LIST, v_flex().px(px(PAD)).pt(px(4.)).pb(px(LIST_FOOT)).children(asks).children(rows), cx));
        v_flex().size_full().child(self.scroller(list.into_any_element(), &self.list_scroll, &theme).children(none)).into_any_element()
    }

    // -- a row -----------------------------------------------------------------------

    /// Something whose room runs up from nothing or down to it: `at` is how
    /// far in it stands, none at rest. It keeps its own height, cut by the
    /// box, and says how tall it is as it is drawn. The box has no id, so
    /// what is in it keeps its own.
    pub(crate) fn folding(&self, key: &str, at: Option<f32>, content: Div, cx: &mut Context<Self>) -> AnyElement {
        let (heights, entity, key) = (self.heights.clone(), cx.entity().downgrade(), key.to_string());
        let tall = heights.borrow().get(&key).copied().unwrap_or(0.);
        let moving = at.is_some();
        let measured = canvas(
            move |b, _, cx| {
                let h = f32::from(b.size.height);
                let was = heights.borrow_mut().insert(key.clone(), h);
                if moving && was.is_none_or(|w| (w - h).abs() > 0.5) {
                    let _ = entity.update(cx, |_, cx| cx.notify());
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();
        let wrap = div().flex().flex_col().flex_shrink_0().overflow_hidden().child(content.relative().flex_shrink_0().child(measured));
        match at {
            Some(at) => wrap.h(px(tall * at)).opacity(at).child(next_frame()).into_any_element(),
            None => wrap.into_any_element(),
        }
    }

    /// How wide a list's column of times is: as its longest line needs, so
    /// none runs into the plate beside it, whatever the language, the clock
    /// and the font, and no less than most lists need, so a day and the
    /// next have it at one width.
    fn set_when_width<'a>(&mut self, lines: impl Iterator<Item = &'a String>, window: &Window) {
        // Many lines are the same: each is measured once.
        let lines: std::collections::HashSet<&String> = lines.collect();
        let most = lines.into_iter().map(|l| f32::from(Words::width(l, &self.font, px(WHEN_PX), window))).fold(0., f32::max);
        let w = (most + 8.).ceil().clamp(WHEN_W, WHEN_MOST);
        if w != self.when_w {
            self.when_w = w;
            self.forget_rows();
        }
    }

    /// How tall the rows were is no longer so: their font or their room is
    /// another.
    pub(crate) fn forget_rows(&self) {
        self.heights.borrow_mut().retain(|k, _| !k.starts_with("row-"));
    }

    /// How tall a row was when it was last drawn.
    fn row_h(&self, key: &str) -> Option<f32> {
        self.heights.borrow().get(&format!("row-{key}")).copied()
    }

    /// A row: when, and at its right a plate in its calendar's color with
    /// what it is, which a press opens the details of.
    #[allow(clippy::too_many_arguments)]
    fn render_row(&mut self, key: String, when: Vec<String>, ink: Hsla, mark: Option<AnyElement>, title: String, struck: bool, notes: Option<&str>, join: Option<String>, at: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let hover = format!("card-row-{key}");
        // Lit under the pointer and while its details are open, and each
        // comes and goes over a moment.
        let shown = self.motion.amount(&format!("open-{key}"), open, cx).unwrap_or(if open { 1. } else { 0. });
        let ground = mix(ink.opacity(if theme.mode.is_dark() { 0.2 } else { 0.13 }), ink.opacity(if theme.mode.is_dark() { 0.27 } else { 0.19 }), lit(&hover).max(shown));
        let opening = shown > 0. && shown < 1.;
        let pale = if struck { 0.5 } else { 1. };
        // A meeting's notes are its invitation's words: Join stands in
        // their place.
        let short = notes.filter(|_| join.is_none()).map(|n| toki_core::agenda::notes(n).0).map(|n| n.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|n| !n.is_empty()).map(|n| {
            div().pt(px(1.)).text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).opacity(pale).line_clamp(2).text_ellipsis().child(words(n))
        });
        let (places, place_of, pressed, menu_key) = (self.places.clone(), key.clone(), key.clone(), key.clone());
        let plate = h_flex()
            .id(ElementId::Name(format!("row-{key}").into()))
            .relative()
            .flex_1()
            .min_w_0()
            .items_start()
            .gap(px(8.))
            .pl(px(13.))
            .pr(px(10.))
            .py(px(6.))
            .rounded(px(8.))
            .bg(ground)
            .cursor_pointer()
            .child(hover_layer(hover))
            .when(opening, |d| d.child(next_frame()))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                // Twice: the editor on it.
                if e.click_count() == 2 {
                    this.pressed = None;
                    this.begin_edit(pressed.clone(), cx);
                } else if this.opens(&pressed, cx) {
                    this.open_detail(pressed.clone(), cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.row_menu(menu_key.clone(), e.position, cx);
            }))
            // Where it stands, for its details' arrow.
            .child(crate::widgets::placed(&places, place_of))
            .children(self.mark(&key, ink, Corners::all(px(8.))))
            // The color whole, a bar inside the plate's corners.
            .child(div().absolute().left(px(5.)).top(px(6.)).bottom(px(6.)).w(px(3.)).rounded_full().bg(ink))
            .children(mark)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(13.)).line_height(px(17.)).opacity(pale).when(struck, |d| d.line_through()).line_clamp(2).text_ellipsis().child(words(named(title))))
                    .children(short),
            )
            // An online meeting not over yet: Join, at the row's end.
            .children(join.map(|url| {
                crate::widgets::small_pill(ElementId::Name(format!("join-{key}").into()), "icons/video.svg", t("Join"), crate::widgets::Press::Tinted(ink), false, &theme)
                    .flex_shrink_0()
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |_, window, cx| {
                        swallow_click(window, cx);
                        crate::sys::open(&url);
                    })
            }));
        let when = v_flex().w(px(self.when_w)).flex_shrink_0().pt(px(6.)).pr(px(6.)).text_size(px(WHEN_PX)).line_height(px(15.)).text_color(theme.muted_foreground).children(when.into_iter().map(|l| div().truncate().child(words(l))));
        // The air between two rows is inside each, so it goes with it.
        self.folding(&format!("row-{key}"), at, div().py(px(2.5)).child(h_flex().items_start().child(when).child(plate)), cx)
    }

    fn render_event(&mut self, e: &Event, when: Vec<String>, at: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = event_key(e);
        let source = self.source(&e.source).cloned();
        let ink = source.as_ref().map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let join = e.meeting.as_ref().filter(|_| !e.canceled && e.end > crate::sys::now()).map(|m| m.url.clone());
        self.render_row(key, when, ink, None, e.title.clone(), e.canceled, e.notes.as_deref(), join, at, cx)
    }

    fn render_reminder(&mut self, r: &Reminder, when: Vec<String>, ticked: bool, at: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = row_key(r);
        let source = self.source(&r.source).cloned();
        let ink = source.as_ref().map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let done = self.flips.get(&r.id).copied().unwrap_or(ticked);
        let filling = self.motion.amount(&format!("tick-{}", r.id), done, cx).unwrap_or(if done { 1. } else { 0. });
        let id = r.id.clone();
        let hover = format!("card-tick-{key}");
        let ring = lit(&hover);
        let mark = div()
            .id(ElementId::Name(format!("tick-{key}").into()))
            .relative()
            // Pressed a little beyond the ring, which is small.
            .m(px(-4.))
            .p(px(4.))
            .flex_shrink_0()
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.tick(id.clone(), !done, cx);
            }))
            .child(hover_layer(hover))
            .child(
                div()
                    .relative()
                    .size(px(TICK))
                    .rounded_full()
                    .border_2()
                    .border_color(ink.opacity(0.75 + 0.25 * ring))
                    .bg(ink.opacity(0.2 * ring))
                    .when(filling > 0., |d| {
                        d.child(div().absolute().top(px(-2.)).left(px(-2.)).size(px(TICK)).rounded_full().bg(ink).opacity(filling).flex().items_center().justify_center().child(Icon::default().path("icons/check.svg").with_size(px(11.)).text_color(on_color(ink))))
                    })
                    .when(filling > 0. && filling < 1., |d| d.child(next_frame())),
            )
            .into_any_element();
        self.render_row(key, when, ink, Some(mark), marked_title(r), done, r.notes.as_deref(), None, at, cx)
    }

    /// What could not be done, over the card's foot for its time.
    fn render_notice(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.render_notice_in("card-notice", CARD_W - PAD * 2., theme, cx).map(|d| div().absolute().bottom(px(12.)).left_0().right_0().px(px(PAD)).flex().justify_center().child(d).into_any_element())
    }

    /// The same, in a window `room` wide, for the window to place.
    pub(crate) fn render_notice_in(&mut self, id: &'static str, room: f32, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (words, said) = self.notice.take()?;
        let whole = words.clone();
        let quiet = self.notice_quiet;
        let ink = if quiet { theme.foreground } else { theme.danger };
        let pill = div()
            .id(id)
            .max_w(px(room))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(10.))
            .border_1()
            .border_color(if quiet { theme.border } else { theme.danger.opacity(0.35) })
            .bg(theme.popover)
            .occlude()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(ink)
            .line_clamp(2)
            .when(!quiet, |d| d.managed_tooltip(move |window, cx| tip(whole.clone(), window, cx)))
            .child(crate::widgets::key_text(&words));
        let drawn = passing_lifted(id, pill, &said, theme.clone(), px(10.), cx);
        if drawn.is_some() {
            self.notice = Some((words, said));
        }
        drawn
    }

    /// For a script: the key of the row at this place on the tab showing.
    pub(crate) fn nth_row(&self, n: usize) -> Option<String> {
        if self.tab == "calendar" {
            return self.on(self.chosen).get(n).map(|i| match i {
                Item::Event(e) => event_key(e),
                Item::Reminder(r) => row_key(r),
            });
        }
        groups(&self.reminders, self.today).into_iter().flat_map(|(_, l)| l).nth(n).map(row_key)
    }
}

/// A day's thing held while its row is drawn, which the model is borrowed
/// for whole.
enum Owned {
    Event(Event),
    Reminder(Reminder),
}

/// A reminder's name after the marks the system's own Reminders has for
/// its priority.
pub(crate) fn marked_title(r: &Reminder) -> String {
    let title = named(r.title.clone());
    match marks(r.priority) {
        "" => title,
        marks => format!("{marks} {title}"),
    }
}

/// What a reminder's priority says before its name; nothing, without one.
pub(crate) fn marks(priority: u8) -> &'static str {
    match priority {
        1..=4 => "!!!",
        5 => "!!",
        6..=9 => "!",
        _ => "",
    }
}

/// What something with no name of its own is called.
pub(crate) fn named(title: String) -> String {
    let title = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if title.is_empty() { t("Untitled").into() } else { title }
}

/// A list with nothing in it, as tall as a row.
fn nothing(said: &'static str, theme: &Theme) -> Div {
    div().h(px(NONE_H)).flex().items_center().justify_center().text_color(theme.muted_foreground).child(words(said))
}

/// A hairline on the card: of the ink, so it is as strong over whatever
/// shows through.
pub(crate) fn line(theme: &Theme) -> Hsla {
    theme.foreground.opacity(if theme.mode.is_dark() { 0.14 } else { 0.11 })
}

/// What is at the edges of a list that goes on past them. On a whole ground
/// it fades into it; where something shows through there is no one color to
/// fade into, and a hairline at the top says the list goes under what is
/// over it.
pub(crate) fn cut_edges(handle: &ScrollHandle, glass: f32, (top, foot): (Pixels, Pixels), theme: &Theme) -> Vec<AnyElement> {
    if glass > 0. {
        let gone = handle.offset().y < px(-1.);
        return gone.then(|| div().absolute().top_0().left_0().right_0().h(px(1.)).bg(line(theme)).into_any_element()).into_iter().filter(|_| top == px(0.)).collect();
    }
    [edge_fade(handle, theme.background, true, top), edge_fade(handle, theme.background, false, foot)].into_iter().flatten().collect()
}

/// How much of its ground a window keeps with this much showing through:
/// whole with none, and never less than its words need.
pub(crate) fn ground_of(glass: f32) -> f32 {
    1. - 0.85 * glass
}

/// The window's shape as it is now, laid under what gpui draws, or drawn
/// by gpui where the system lays nothing.
pub(crate) fn lay(shape: Bubble, size: (f32, f32), glass: f32, backing: Option<&Backing>, theme: &Theme) -> AnyElement {
    let dark = theme.mode.is_dark();
    // The edge is a hairline: the shadow darkens the outside of it already.
    let edge = theme.foreground.opacity(if dark { 0.16 } else { 0.10 });
    if let Some(b) = backing {
        b.lay(Laid { bubble: shape, size, dark, glass: glass > 0., ground: theme.background.opacity(ground_of(glass)), edge });
        return div().into_any_element();
    }
    // With nothing under it to let through, the ground is whole.
    shape.draw(theme.background, edge).into_any_element()
}

/// A calendar's color where it can be told from the card: a dark blue on
/// the dark card and a yellow on the light one are each taken toward the
/// ink until they can.
pub(crate) fn seen(mut c: Hsla, theme: &Theme) -> Hsla {
    let light = |c: Hsla| {
        let c = c.to_rgb();
        let part = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
        0.2126 * part(c.r) + 0.7152 * part(c.g) + 0.0722 * part(c.b) + 0.05
    };
    let (dark, ground) = (theme.mode.is_dark(), light(theme.background));
    let least = if dark { 3.4 } else { 1.9 };
    for _ in 0..24 {
        let l = light(c);
        if l.max(ground) / l.min(ground) >= least {
            break;
        }
        c.l = (c.l + if dark { 0.02 } else { -0.02 }).clamp(0., 1.);
    }
    c
}

/// What is drawn on a calendar's color: white, or near black on a light
/// one.
pub(crate) fn on_color(c: Hsla) -> Hsla {
    let c = c.to_rgb();
    if 0.299 * c.r + 0.587 * c.g + 0.114 * c.b > 0.72 { rgb(0x1F1E1D).into() } else { white() }
}

#[cfg(test)]
mod tests {
    use super::{DayList, LIST_FROM, LIST_IN};
    use std::time::Duration;
    use toki_core::day::Day;

    #[test]
    fn the_days_list_comes_up_from_where_it_stands() {
        let (a, b, c) = (Day::new(2026, 12, 21), Day::new(2026, 12, 22), Day::new(2026, 12, 23));
        let mut list = DayList::new(a);
        assert_eq!(list.now(), (1., false));
        // Another day: shown at once, a little dim.
        list.show(b);
        assert!(list.day == b && (list.now().0 - LIST_FROM).abs() < 0.05);
        // Another while it comes up: on from where it stands, no dimmer.
        // The clock is set and not waited for: a busy computer sleeps past the whole of it.
        list.at = std::time::Instant::now().checked_sub(LIST_IN / 3);
        let (v, moving) = list.now();
        assert!(moving && v > LIST_FROM + 0.1);
        list.show(c);
        assert!(list.day == c && list.now().0 >= v - 0.01);
        list.at = std::time::Instant::now().checked_sub(LIST_IN + Duration::from_millis(20));
        assert_eq!(list.now(), (1., false));
    }
}
