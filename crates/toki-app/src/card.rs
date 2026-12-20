//! The calendar: a card hung from the menu bar item by an arrow, the month
//! at its top and under it what the chosen day holds, or, on its other tab,
//! every open reminder in its group.
//!
//! The window is gpui's pop-up panel, which does not make Toki the app in
//! front, borderless and at the floating level (`sys::float_card_window`),
//! with the card, its arrow and its shadow drawn here; Onyx's menu bar note
//! (`onyx/crates/onyx-app/src/menubar.rs`) is where that comes from. It
//! goes when another window or app takes the keyboard or a press lands in
//! another app, unless it is pinned. It opens on today.
//!
//! The card is one size: the month is always six weeks, and what is under
//! it scrolls in its own room, so no day and no month moves anything.
//!
//! The view (`Card`) draws the app's `Toki`, so every listener here is its
//! own. It is opened a moment after it is asked for: gpui draws a window as
//! it opens it, and a view drawn while it is being updated panics.

use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Root, Sizable as _, Theme};

use toki_core::agenda::{groups, links, on_day, web_link, Access, Event, Every, Group, Item, Reminder};
use toki_core::almanac::{festivals, solar_term, Lunar};
use toki_core::config::Config;

use crate::i18n::{t, tf};
use crate::settings::passing;
use crate::sys::store::Kind;
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{almanac_text, color, row_key, Escape, OpenSettings, Toki};
use crate::ui_state::UiState;
use crate::widgets::{edge_fade, next_frame, small_pill, swallow_click, tip, waiting_dot, Press, PAGE_IN, SLIDE};

actions!(toki_card, [TogglePin, Today, MonthBefore, MonthAfter, DayBefore, DayAfter, WeekBefore, WeekAfter, CalendarTab, RemindersTab, UndoTick, RedoTick]);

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
pub const CARD_H: f32 = 640.;
/// The arrow under the item, from its tip to the card, and its width where
/// its sides run into the card's top: a round tip and sides that bend out
/// into the edge, as a popover's.
const ARROW_H: f32 = 10.;
const ARROW_W: f32 = 34.;
/// Room kept between the card and the screen's sides, and under the bar.
const SIDE: f32 = 8.;
const BELOW: f32 = 2.;
const RADIUS: f32 = 12.;
/// Room round the card for the shadow it casts, which it draws itself.
const SHADE: f32 = 32.;
const HEAD_H: f32 = 44.;
const BUTTON: f32 = 28.;
/// The column a row's time or day stands in.
const WHEN_W: f32 = 70.;
const TICK: f32 = 16.;
/// In and out, as a menu comes and goes.
const COME: Duration = Duration::from_millis(150);
const GO: Duration = Duration::from_millis(110);
/// A click on the item this soon after the calendar went for another
/// window is the one that took the keyboard from it: it stays shut.
const JUST_SHUT: Duration = Duration::from_millis(300);
/// The wheel's way to the first month of a gesture, and to each after it:
/// a flick goes a month, and a long one goes on.
const FIRST_STEP: f32 = 36.;
const NEXT_STEP: f32 = 240.;
/// Two notches of a mouse's wheel closer than this are one.
const NOTCH: Duration = Duration::from_millis(90);

/// The window fading in or out as a whole: from how much showed, to how
/// much will, over how long, from its first frame since the change.
#[derive(Clone, Copy, Default)]
pub(crate) struct Fade {
    from: f32,
    to: f32,
    since: Option<Instant>,
    over: Duration,
}

impl Fade {
    fn now(&self) -> f32 {
        let Some(at) = self.since else { return self.from };
        let t = (at.elapsed().as_secs_f32() / self.over.as_secs_f32().max(0.001)).min(1.);
        self.from + (self.to - self.from) * (1. - (1. - t).powi(3))
    }

    fn done(&self) -> bool {
        self.since.is_some_and(|at| at.elapsed() >= self.over)
    }
}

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
        } else if !self.shut.is_some_and(|at| at.elapsed() < JUST_SHUT) {
            self.open(cx);
        }
    }

    /// The window under the item, coming in on today; with the item out of
    /// sight, at the top of the first screen's middle.
    pub(crate) fn open(&mut self, cx: &mut Context<Self>) {
        crate::sys::read_time_zone();
        crate::sys::forget_dates();
        if self.window.is_some() {
            if std::mem::take(&mut self.going) {
                // Back from as far as it had gone.
                self.fade = Fade { from: self.fade.now(), to: 1., since: Some(Instant::now()), over: COME };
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
        let Some((display, bounds, arrow_x)) = Self::place(cx) else { return };
        self.arrow_x = arrow_x;
        self.card_h = f32::from(bounds.size.height) - ARROW_H - SHADE;
        self.going = false;
        // From its first frame, so none of the fade is spent before it.
        self.fade = Fade { from: 0., to: 1., since: None, over: COME };
        self.mind_the_day(cx);
        if std::env::var_os("TOKI_GO").is_none() {
            self.go_today(cx);
            self.tab = "calendar";
        }
        (self.month_at, self.day_at, self.plate_from) = (None, None, None);
        self.list_scroll.set_offset(point(px(0.), px(0.)));
        self.read(true, cx);
        crate::sys::set_menu_bar_open(true);
        cx.spawn(async move |this, cx| {
            let weak = this.clone();
            let opened = cx.update(|cx| {
                cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: None,
                        focus: true,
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
                        let _ = weak.update(cx, |this, cx| this.pressed_away(cx));
                    }
                })
                .detach();
                window.focus(&focus, cx);
            });
            // Pinned past midnight, it goes on to the new day.
            loop {
                cx.background_executor().timer(Duration::from_secs(30)).await;
                match this.update(cx, |this, cx| {
                    this.mind_the_day(cx);
                    this.window == Some(handle)
                }) {
                    Ok(true) => {}
                    _ => break,
                }
            }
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

    /// Where the window goes: the display, its bounds there, and the
    /// arrow's place from the card's left. Centered under the item and kept
    /// `SIDE` in from the screen's sides, and no taller than the screen.
    fn place(cx: &App) -> Option<(DisplayId, Bounds<Pixels>, f32)> {
        let displays = cx.displays();
        let (middle, below, display) = match crate::sys::menu_bar_frame() {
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
        let room = f32::from(display.visible_bounds().bottom()) - below - ARROW_H - SIDE;
        let h = CARD_H.min(room.max(440.));
        // From the display's top left, grown by the shadow's room at the
        // sides and under the card.
        let origin = point(px(x - SHADE) - b.left(), px(below) - b.top());
        Some((display.id(), Bounds::new(origin, size(px(CARD_W + 2. * SHADE), px(h + ARROW_H + SHADE))), arrow_x))
    }

    /// Another app took the keyboard, or a press landed in another app.
    pub(crate) fn pressed_away(&mut self, cx: &mut Context<Self>) {
        if self.is_open() && !self.pinned && std::env::var_os("TOKI_GO").is_none() {
            self.shut = Some(Instant::now());
            self.close(cx);
        }
    }

    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if !self.is_open() {
            return;
        }
        self.going = true;
        self.fade = Fade { from: self.fade.now(), to: 0., since: Some(Instant::now()), over: GO };
        crate::sys::set_menu_bar_open(false);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(GO).await;
            let gone = this.update(cx, |this, _| if std::mem::take(&mut this.going) { (this.unfolded, this.notice) = (None, None); this.window.take() } else { None });
            if let Ok(Some(handle)) = gone {
                let _ = handle.update(cx, |_, window, _| window.remove_window());
            }
        })
        .detach();
        cx.notify();
    }

    fn toggle_pin(&mut self, cx: &mut Context<Self>) {
        self.pinned = !self.pinned;
        let mut ui = UiState::load();
        ui.pinned = self.pinned;
        ui.save();
        cx.notify();
    }

    fn show_tab(&mut self, tab: &'static str, cx: &mut Context<Self>) {
        if self.tab != tab {
            self.tab = tab;
            self.unfolded = None;
        }
        cx.notify();
    }

    /// The wheel over the month: down or to the right goes on a month, as
    /// a page would. A finger's gesture goes by how far it went, a mouse's
    /// wheel by its notches.
    fn turn_wheel(&mut self, e: &ScrollWheelEvent, cx: &mut Context<Self>) {
        let pause = self.wheel_at.map_or(Duration::MAX, |at| at.elapsed());
        self.wheel_at = Some(Instant::now());
        let along = |p: Point<f32>| if p.x.abs() > p.y.abs() { p.x } else { p.y };
        match e.delta {
            ScrollDelta::Lines(lines) => {
                let by = along(lines);
                if by != 0. && pause > NOTCH {
                    self.step_month(if by < 0. { 1 } else { -1 }, cx);
                }
            }
            ScrollDelta::Pixels(p) => {
                if e.touch_phase == TouchPhase::Started || pause > Duration::from_millis(150) {
                    (self.wheel, self.wheel_steps) = (0., 0);
                }
                self.wheel += along(p.map(f32::from));
                if self.wheel.abs() >= if self.wheel_steps == 0 { FIRST_STEP } else { NEXT_STEP } {
                    let on = self.wheel < 0.;
                    self.wheel = 0.;
                    self.wheel_steps += 1;
                    self.step_month(if on { 1 } else { -1 }, cx);
                }
            }
        }
    }
}

// -- the drawing ---------------------------------------------------------------------

/// The arrow's outline from its tip to `foot`, the card's edge: each side
/// bends out into the edge, and the tip is round. Filled, it closes under
/// the edge so the ground covers the card's edge there; drawn, it is the
/// two sides alone.
fn arrow_path(tip: Point<Pixels>, foot: Pixels, mut p: PathBuilder, filled: bool) -> Option<gpui::Path<Pixels>> {
    let at = |dx: f32, y: Pixels| point(tip.x + px(dx), y);
    let up = |dy: f32| tip.y + px(dy);
    let half = ARROW_W / 2.;
    p.move_to(at(-half, foot));
    p.cubic_bezier_to(at(-3., up(1.8)), at(-half * 0.56, foot), at(-5.2, up(3.6)));
    p.curve_to(at(3., up(1.8)), at(0., up(-0.4)));
    p.cubic_bezier_to(at(half, foot), at(5.2, up(3.6)), at(half * 0.56, foot));
    if filled {
        p.line_to(at(half, foot + px(1.5)));
        p.line_to(at(-half, foot + px(1.5)));
        p.close();
    }
    p.build().ok()
}

/// How far a change begun at `at` has run over `over`, eased, and whether
/// it still runs.
fn run(at: Option<Instant>, over: Duration) -> (f32, bool) {
    let t = at.map_or(1., |at| at.elapsed().as_secs_f32() / over.as_secs_f32());
    if t >= 1. { (1., false) } else { (ease_out_quint()(t), true) }
}

/// Words a person wrote, with each link in them one that opens.
fn written(id: String, words: &str, theme: &Theme) -> AnyElement {
    let found = links(words);
    if found.is_empty() {
        return div().child(words.to_string()).into_any_element();
    }
    let urls: Vec<String> = found.iter().map(|r| words[r.clone()].to_string()).collect();
    let style = HighlightStyle { color: Some(theme.link), underline: Some(UnderlineStyle { thickness: px(1.), color: Some(theme.link.opacity(0.4)), wavy: false }), ..Default::default() };
    InteractiveText::new(ElementId::Name(id.into()), StyledText::new(words.to_string()).with_highlights(found.iter().map(|r| (r.clone(), style)).collect::<Vec<_>>()))
        .on_click(found, move |n, window, cx| {
            swallow_click(window, cx);
            crate::sys::open(&urls[n]);
        })
        .into_any_element()
}

/// Notes with no room at their ends and one empty line at most between
/// two others.
fn plain(words: &str) -> String {
    let lines: Vec<&str> = words.trim().lines().map(str::trim_end).collect();
    let mut out: Vec<&str> = Vec::new();
    for l in lines {
        if !(l.is_empty() && out.last().is_some_and(|p| p.is_empty())) {
            out.push(l);
        }
    }
    out.join("\n")
}

/// The marks the system's own Reminders has for a priority.
fn priority(p: u8) -> &'static str {
    match p {
        1..=4 => "!!!",
        5 => "!!",
        6..=9 => "!",
        _ => "",
    }
}

/// How often a group's reminders repeat.
fn group_name(group: Group) -> String {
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

/// A line of an open row's details: its icon, and what it says.
fn detail(icon: &'static str, words: AnyElement, theme: &Theme) -> Div {
    h_flex().items_start().gap(px(6.)).child(div().flex_shrink_0().pt(px(2.)).child(Icon::default().path(icon).with_size(px(12.5)).text_color(theme.muted_foreground))).child(div().flex_1().min_w_0().child(words))
}

impl Toki {
    fn render_card(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        self.scrollers.begin();
        let theme = cx.theme().clone();
        let ground = theme.background;
        let dark = theme.mode.is_dark();
        // The card's edge, a hairline: its shadow darkens the outside of it
        // already, and the theme's border beside that read as a double line.
        let edge = theme.foreground.opacity(if dark { 0.13 } else { 0.07 });
        let arrow_x = self.arrow_x;
        let calendar = self.tab == "calendar";
        let page = if calendar { self.render_calendar(cx) } else { self.render_reminders(cx) };
        let head = self.render_head(cx);
        let notice = self.render_notice(&theme, cx);
        // A popover's shadow: a soft wide one a little under it and a close
        // one that holds its edge, deeper in the dark.
        let shade = |a: f32, y: f32, blur: f32| BoxShadow { color: gpui::black().opacity(a), offset: point(px(0.), px(y)), blur_radius: px(blur), spread_radius: px(0.), inset: false };
        let card = v_flex()
            .absolute()
            .top(px(ARROW_H))
            .left(px(SHADE))
            .w(px(CARD_W))
            .h(px(self.card_h))
            .rounded(px(RADIUS))
            .shadow(vec![shade(if dark { 0.34 } else { 0.10 }, 8., 22.), shade(if dark { 0.24 } else { 0.05 }, 1., 3.)])
            .bg(ground)
            .border_1()
            .border_color(edge)
            .overflow_hidden()
            .child(head)
            .child(crate::widgets::page_in(format!("card-{}", self.tab), v_flex().flex_1().min_h_0().child(page)))
            .children(notice);
        // The ground filled over the card's edge where the two meet, then
        // the arrow's sides in the edge's color, running on into the card's.
        let arrow = canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                let tip = point(b.origin.x + px(arrow_x), b.origin.y);
                let foot = b.origin.y + px(ARROW_H + 0.5);
                if let Some(p) = arrow_path(tip, foot, PathBuilder::fill(), true) {
                    window.paint_path(p, ground);
                }
                if let Some(p) = arrow_path(tip, foot, PathBuilder::stroke(px(1.)), false) {
                    window.paint_path(p, edge);
                }
            },
        )
        .absolute()
        .top_0()
        .left(px(SHADE))
        .w(px(CARD_W))
        .h(px(ARROW_H + 3.));
        // The window fades as a whole, as the system composes it, its
        // shadow with it; the system is told only of a change.
        if self.fade.since.is_none() {
            self.fade.since = Some(Instant::now());
        }
        let alpha = self.fade.now();
        if self.alpha_set.replace(Some(alpha)) != Some(alpha) {
            crate::sys::set_window_alpha(window, alpha);
        }
        if !self.fade.done() {
            window.request_animation_frame();
        }
        let router = cx.entity().downgrade();
        div()
            .size_full()
            .relative()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .font_family(theme.font_family.clone())
            .text_color(theme.foreground)
            .text_size(px(13.))
            .on_action(cx.listener(|this, _: &TogglePin, _, cx| this.toggle_pin(cx)))
            .on_action(cx.listener(|this, _: &Today, _, cx| {
                this.show_tab("calendar", cx);
                this.go_today(cx);
            }))
            .on_action(cx.listener(|this, _: &MonthBefore, _, cx| this.step_month(-1, cx)))
            .on_action(cx.listener(|this, _: &MonthAfter, _, cx| this.step_month(1, cx)))
            .on_action(cx.listener(|this, _: &DayBefore, _, cx| this.step_day(-1, cx)))
            .on_action(cx.listener(|this, _: &DayAfter, _, cx| this.step_day(1, cx)))
            .on_action(cx.listener(|this, _: &WeekBefore, _, cx| this.step_day(-7, cx)))
            .on_action(cx.listener(|this, _: &WeekAfter, _, cx| this.step_day(7, cx)))
            .on_action(cx.listener(|this, _: &CalendarTab, _, cx| this.show_tab("calendar", cx)))
            .on_action(cx.listener(|this, _: &RemindersTab, _, cx| this.show_tab("reminders", cx)))
            .on_action(cx.listener(|this, _: &UndoTick, _, cx| this.undo_tick(cx)))
            .on_action(cx.listener(|this, _: &RedoTick, _, cx| this.redo_tick(cx)))
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.close(cx)))
            .on_action(cx.listener(|this, _: &crate::CloseWindow, _, cx| this.close(cx)))
            .on_action(cx.listener(|this, _: &OpenSettings, _, cx| this.open_settings(None, cx)))
            .child(card)
            .child(arrow)
            // The scroll router, a raw listener in the capture phase,
            // registered at paint, before any scroller hears the wheel.
            .child(
                canvas(
                    |_, _, _| (),
                    move |_, _, window, _| {
                        window.on_mouse_event(move |e: &ScrollWheelEvent, phase, window, cx| {
                            if phase == DispatchPhase::Capture {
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
            .into_any_element()
    }

    /// The row over everything: the two tabs, the way to the settings, the
    /// pin.
    fn render_head(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (accent, hover, pinned) = (theme.primary, theme.foreground.opacity(0.07), self.pinned);
        let tabs = self.motion.segmented(
            "card-tab",
            vec![("calendar", "icons/calendar.svg", t("Calendar").into()), ("reminders", "icons/circle-check.svg", t("Reminders").into())],
            self.tab,
            true,
            Rc::new(|this: &mut Self, key, _, cx| this.show_tab(key, cx)),
            cx,
        );
        let button = |id: &'static str, icon: &'static str, ink: Hsla, label: SharedString| {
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
                .hover(move |s| s.bg(hover))
                .managed_tooltip(move |window, cx| tip(label.clone(), window, cx))
                .child(Icon::default().path(icon).with_size(px(15.)).text_color(ink))
        };
        let waiting = self.update.found.is_some();
        let dot = self.motion.presence("gear-dot", waiting, cx);
        h_flex()
            .h(px(HEAD_H))
            .flex_shrink_0()
            .pl(px(8.))
            .pr(px(8.))
            .gap(px(4.))
            .items_center()
            .border_b_1()
            .border_color(theme.border)
            .child(div().flex_1().min_w_0().mr(px(4.)).child(tabs))
            .child(button("card-settings", "icons/settings.svg", theme.muted_foreground, t("Settings (⌘,)").into()).children(waiting_dot(waiting, dot, accent)).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.open_settings(None, cx);
            })))
            .child(
                button("card-pin", if pinned { "icons/pin-filled.svg" } else { "icons/pin.svg" }, if pinned { accent } else { theme.muted_foreground }, if pinned { t("Auto-Hide Window (⌘⇧P)").into() } else { t("Pin the Window (⌘⇧P)").into() })
                    .when(pinned, |d| d.bg(accent.opacity(0.12)))
                    .on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.toggle_pin(cx);
                    })),
            )
            .into_any_element()
    }

    // -- the month -------------------------------------------------------------------

    fn render_calendar(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let month = self.render_month(cx);
        let day = self.render_day(cx);
        v_flex().size_full().child(month).child(div().mx(px(PAD)).h(px(1.)).flex_shrink_0().bg(theme.border)).child(day).into_any_element()
    }

    fn render_month(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let wash = theme.foreground.opacity(0.07);
        let arrow = |id: &'static str, icon: &'static str, by: i32, label: &'static str, cx: &mut Context<Self>| {
            div()
                .id(id)
                .size(px(BUTTON))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .cursor_pointer()
                .hover(move |s| s.bg(wash))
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
            .h(px(BUTTON))
            .px(px(12.))
            .flex()
            .items_center()
            .rounded(px(7.))
            .cursor_pointer()
            .hover(move |s| s.bg(wash))
            .managed_tooltip(|window, cx| tip(t("Today (⌘T)"), window, cx))
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.go_today(cx);
            }))
            .child(coming(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(day_text(Shape::Month, self.month))));
        let head = h_flex()
            .h(px(44.))
            .flex_shrink_0()
            .items_center()
            .justify_between()
            // Each arrow's middle over the middle of its end's column.
            .px(px((SQUARE_W - BUTTON) / 2.))
            .child(arrow("month-before", "icons/chevron-left.svg", -1, "⌘[", cx))
            .child(title)
            .child(arrow("month-after", "icons/chevron-right.svg", 1, "⌘]", cx));
        let first = usize::from(self.week_start());
        let letters = crate::sys::weekday_letters();
        let week = h_flex().h(px(18.)).flex_shrink_0().children((0..7).map(|n| {
            div().w(px(SQUARE_W)).flex().justify_center().text_size(px(11.)).text_color(theme.muted_foreground).child(letters.get((n + first) % 7).cloned().unwrap_or_default())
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
            div()
                .id(("day", i))
                .relative()
                .w(px(SQUARE_W))
                .h(px(SQUARE_H))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .group("day")
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.choose(day, cx);
                }))
                .child(div().absolute().size(px(CHOSEN)).rounded_full().when(day != self.chosen && !today, |d| d.group_hover("day", |s| s.bg(theme.foreground.opacity(0.06)))))
                .when(today, |d| d.child(div().absolute().size(px(TODAY)).rounded_full().bg(theme.primary)))
                .child(
                    v_flex()
                        .relative()
                        .items_center()
                        .opacity(pale)
                        .child(div().h(px(if lunar { 15. } else { 18. })).line_height(px(if lunar { 15. } else { 18. })).text_size(px(if lunar { 13. } else { 14.5 })).text_color(ink).child(day.day.to_string()))
                        .when(lunar, |d| d.child(div().h(px(11.)).line_height(px(11.)).text_size(px(9.)).text_color(quiet).whitespace_nowrap().children(s.under.clone())))
                        .child(h_flex().h(px(4.)).mt(px(if lunar { 1. } else { 2. })).gap(px(2.)).children(s.dots.iter().map(|c| div().size(px(4.)).rounded_full().bg(if today { theme.primary_foreground } else { seen(*c, &theme) })))),
                )
        });
        let mut rows: Vec<Vec<AnyElement>> = (0..6).map(|_| Vec::new()).collect();
        for (i, s) in squares.enumerate() {
            rows[i / 7].push(s.into_any_element());
        }
        let grid = v_flex().children(rows.into_iter().map(|r| h_flex().children(r)));
        // The month turns at the wheel, and owns a gesture begun over it as
        // any scroller does (`scroll.rs`).
        let (place, entity) = (self.month_bounds.clone(), cx.entity().downgrade());
        self.scrollers.name_own(self.month_bounds.clone(), Rc::new(move |e, _, cx| {
            let _ = entity.update(cx, |this, cx| this.turn_wheel(e, cx));
        }));
        v_flex()
            .relative()
            .flex_shrink_0()
            .px(px(PAD - 1.))
            .pb(px(8.))
            .on_scroll_wheel(cx.listener(|this, e, _, cx| this.turn_wheel(e, cx)))
            .child(canvas(move |b, _, _| place.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full())
            .child(head)
            .child(week)
            .child(coming(div().child(div().relative().children(plate).child(grid))))
            .into_any_element()
    }

    // -- the day ---------------------------------------------------------------------

    fn render_day(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (t_day, moving) = run(self.day_at, PAGE_IN);
        let words = self.lunar().then(|| {
            // The lunar date whole, and every festival and term on it: the
            // square has room for one.
            let mut all: Vec<String> = Lunar::of(self.chosen).map(|l| l.full()).into_iter().collect();
            all.extend(festivals(self.chosen).into_iter().map(String::from));
            all.extend(solar_term(self.chosen).map(String::from));
            almanac_text(&all.join(" · "))
        });
        let head = h_flex()
            .flex_shrink_0()
            .px(px(PAD))
            .pt(px(12.))
            .pb(px(8.))
            .gap(px(10.))
            .items_baseline()
            .child(div().flex_shrink_0().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(day_text(Shape::Long, self.chosen)))
            .children(words.map(|w| div().flex_1().min_w_0().text_right().truncate().text_size(px(12.)).text_color(theme.muted_foreground).child(w)));
        let items: Vec<Item> = on_day(&self.events, &self.reminders, self.chosen);
        let here: Vec<String> = items.iter().map(|i| match i {
            Item::Event(e) => event_key(e),
            Item::Reminder(r) => row_key(r),
        }).collect();
        // One that repeats, once ticked, is due another day: its row goes.
        let gone: Vec<(Reminder, bool, f32)> = self.left.iter().filter(|(k, l)| !here.contains(k) && l.reminder.due.is_some_and(|d| d.on() == self.chosen)).map(|(_, l)| (l.reminder.clone(), l.ticked, 1. - run(Some(l.at), crate::widgets::FOLD_ANIM).0)).collect();
        let items: Vec<(Owned, Option<f32>, bool)> = items
            .into_iter()
            .map(|i| match i {
                Item::Event(e) => (Owned::Event(e.clone()), None, false),
                Item::Reminder(r) => (Owned::Reminder(r.clone()), None, r.done),
            })
            .chain(gone.into_iter().map(|(r, ticked, at)| (Owned::Reminder(r), Some(at), ticked)))
            .collect();
        let empty = items.is_empty();
        let rows: Vec<AnyElement> = items
            .into_iter()
            .map(|(item, at, ticked)| match item {
                Owned::Event(e) => self.render_event(&e, cx),
                Owned::Reminder(r) => {
                    let when = match r.due.and_then(|d| d.minute()) {
                        Some(m) => vec![time_text(m)],
                        None => vec![t("All day").to_string()],
                    };
                    self.render_reminder(&r, when, ticked, at, cx)
                }
            })
            .collect();
        let asks = self.render_asks(&[(Kind::Events, self.events_access == Access::Unasked), (Kind::Reminders, self.reminders_access == Access::Unasked)], cx);
        let none = (empty && asks.is_none()).then(|| div().absolute().inset_0().pb(px(24.)).flex().items_center().justify_center().text_color(theme.muted_foreground).child(t("No events")));
        self.scrollers.name(&self.day_scroll);
        let list = v_flex().id("day-list").size_full().overflow_y_scroll().track_scroll(&self.day_scroll).child(v_flex().px(px(PAD)).pb(px(12.)).children(asks).children(rows));
        v_flex()
            .flex_1()
            .min_h_0()
            .child(
                v_flex()
                    .flex_1()
                    .min_h_0()
                    .relative()
                    .top(px(6. * (1. - t_day)))
                    .opacity(t_day)
                    .when(moving, |d| d.child(next_frame()))
                    .child(head)
                    .child(self.scroller(list.into_any_element(), &self.day_scroll, &theme).children(none)),
            )
            .into_any_element()
    }

    /// A list in its room, what is cut fading at its edges, its foot round
    /// as the card's is.
    fn scroller(&self, list: AnyElement, handle: &ScrollHandle, theme: &Theme) -> Div {
        div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(list)
            .children(edge_fade(handle, theme.background, true, px(0.)))
            .children(edge_fade(handle, theme.background, false, px(RADIUS - 1.)))
            .vertical_scrollbar(handle)
    }

    /// What the system has to be asked for, a row each, where it would
    /// stand once given.
    fn render_asks(&mut self, kinds: &[(Kind, bool)], cx: &mut Context<Self>) -> Option<AnyElement> {
        let theme = cx.theme().clone();
        let rows: Vec<AnyElement> = kinds
            .iter()
            .filter(|(_, ask)| *ask)
            .map(|(kind, _)| {
                let kind = *kind;
                let (icon, name, id) = if kind == Kind::Events { ("icons/calendar.svg", t("Calendars"), "allow-calendars") } else { ("icons/circle-check.svg", t("Reminders"), "allow-reminders") };
                h_flex()
                    .h(px(44.))
                    .gap(px(8.))
                    .items_center()
                    .child(Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground))
                    .child(div().flex_1().child(name))
                    .child(small_pill(id, "icons/shield.svg", t("Allow"), Press::Primary, false, &theme).on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.allow(kind, true, cx);
                    })))
                    .into_any_element()
            })
            .collect();
        (!rows.is_empty()).then(|| v_flex().children(rows).into_any_element())
    }

    // -- the reminders ---------------------------------------------------------------

    fn render_reminders(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        // The open ones, and those leaving, each where it was.
        let mut all: Vec<Reminder> = self.reminders.iter().filter(|r| !r.done).cloned().collect();
        all.extend(self.left.values().map(|l| l.reminder.clone()));
        let found: Vec<(Group, Vec<Reminder>)> = groups(&all, self.today).into_iter().map(|(g, l)| (g, l.into_iter().cloned().collect())).collect();
        let this_year = self.today.year;
        let short = |d: toki_core::day::Day| day_text(if d.year == this_year { Shape::Short } else { Shape::ShortYear }, d);
        let mut rows: Vec<AnyElement> = Vec::new();
        let empty = found.is_empty();
        for (group, list) in found {
            // A group's name goes with its last row and comes with its first.
            let mut name_at: Option<f32> = Some(0.);
            let mut drawn: Vec<AnyElement> = Vec::new();
            for r in list {
                let key = row_key(&r);
                let (at, ticked) = match self.left.get(&key) {
                    Some(l) => (Some(1. - run(Some(l.at), crate::widgets::FOLD_ANIM).0), l.ticked),
                    None => (self.came_in.get(&key).map(|at| run(Some(*at), crate::widgets::FOLD_ANIM)).filter(|(_, moving)| *moving).map(|(t, _)| t), false),
                };
                name_at = match (name_at, at) {
                    (Some(a), Some(b)) => Some(a.max(b)),
                    _ => None,
                };
                let mut when = match r.span() {
                    None => vec![t("No date").to_string()],
                    Some((first, last)) if first == last => vec![short(first)],
                    Some((first, last)) => vec![format!("{} –", short(first)), short(last)],
                };
                when.extend(r.due.and_then(|d| d.minute()).map(time_text));
                drawn.push(self.render_reminder(&r, when, ticked, at, cx));
            }
            let name = div().pt(px(10.)).pb(px(4.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(if group == Group::Overdue { theme.danger } else { theme.muted_foreground }).child(group_name(group));
            rows.push(self.folding(&format!("group-{group:?}"), name_at, name, cx));
            rows.extend(drawn);
        }
        let asks = self.render_asks(&[(Kind::Reminders, self.reminders_access != Access::Given && self.has_store())], cx);
        let none = (empty && asks.is_none()).then(|| div().absolute().inset_0().pb(px(24.)).flex().items_center().justify_center().text_color(theme.muted_foreground).child(t("No reminders")));
        self.scrollers.name(&self.list_scroll);
        let list = v_flex().id("reminder-list").size_full().overflow_y_scroll().track_scroll(&self.list_scroll).child(v_flex().px(px(PAD)).pt(px(4.)).pb(px(12.)).children(asks).children(rows));
        v_flex().size_full().child(self.scroller(list.into_any_element(), &self.list_scroll, &theme).children(none)).into_any_element()
    }

    // -- a row -----------------------------------------------------------------------

    /// Something whose room runs up from nothing or down to it: `at` is how
    /// far in it stands, none at rest. It keeps its own height, cut by the
    /// box, and says how tall it is as it is drawn. The box has no id, so
    /// what is in it keeps its own.
    fn folding(&self, key: &str, at: Option<f32>, content: Div, cx: &mut Context<Self>) -> AnyElement {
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

    /// A row: when, and at its right a plate in its calendar's color with
    /// what it is, which a press opens to its details.
    #[allow(clippy::too_many_arguments)]
    fn render_row(&mut self, key: String, when: Vec<String>, ink: Hsla, mark: Option<AnyElement>, title: SharedString, struck: bool, notes: Option<String>, details: Vec<Div>, at: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let open = self.unfolded.as_ref() == Some(&key);
        let moving = self.motion.amount(&format!("open-{key}"), open, cx);
        let wash = ink.opacity(if theme.mode.is_dark() { 0.2 } else { 0.13 });
        let lit = ink.opacity(if theme.mode.is_dark() { 0.27 } else { 0.19 });
        let pale = if struck { 0.5 } else { 1. };
        // The two lines of notes the row shows shut go as the whole of them
        // comes.
        let short = notes.map(|n| {
            let words = div().pt(px(1.)).text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).opacity(pale).line_clamp(2).text_ellipsis().child(n.split_whitespace().collect::<Vec<_>>().join(" "));
            let shut = match moving {
                Some(t) => Some(1. - t),
                None => open.then_some(0.),
            };
            self.folding(&format!("short-{key}"), shut, div().child(words), cx)
        });
        let whole = (open || moving.is_some()).then(|| {
            let lines = v_flex().pt(px(5.)).gap(px(4.)).text_size(px(11.5)).line_height(px(16.)).text_color(theme.foreground.opacity(0.82)).children(details);
            self.folding(&format!("whole-{key}"), moving, lines, cx)
        });
        // Opening past the list's foot, the row takes the list along, as far
        // as its own top allows.
        if open && moving.is_some() {
            let list = if self.tab == "calendar" { &self.day_scroll } else { &self.list_scroll };
            let (row, room) = (self.row_at.get(), list.bounds());
            let by = (row.bottom() + px(18.) - room.bottom()).min(row.top() - room.top() - px(26.));
            if row.size.height > px(0.) && by > px(0.) {
                list.set_offset(point(list.offset().x, list.offset().y - by));
            }
        }
        let place = open.then(|| {
            let at = self.row_at.clone();
            canvas(move |b, _, _| at.set(b), |_, _, _, _| ()).absolute().top_0().left_0().size_full()
        });
        let pressed = key.clone();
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
            .bg(wash)
            .cursor_pointer()
            .hover(move |s| s.bg(lit))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.row_at.set(Bounds::default());
                this.unfolded = if this.unfolded.as_ref() == Some(&pressed) { None } else { Some(pressed.clone()) };
                cx.notify();
            }))
            // The color whole, a bar inside the plate's corners.
            .child(div().absolute().left(px(5.)).top(px(6.)).bottom(px(6.)).w(px(3.)).rounded_full().bg(ink))
            .children(place)
            .children(mark)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_size(px(13.)).line_height(px(17.)).opacity(pale).when(struck, |d| d.line_through()).child(title))
                    .children(short)
                    .children(whole),
            );
        let when = v_flex().w(px(WHEN_W)).flex_shrink_0().pt(px(6.)).text_size(px(11.)).line_height(px(15.)).text_color(theme.muted_foreground).whitespace_nowrap().children(when);
        // The air between two rows is inside each, so it goes with it.
        self.folding(&format!("row-{key}"), at, div().py(px(2.5)).child(h_flex().items_start().child(when).child(plate)), cx)
    }

    fn render_event(&mut self, e: &Event, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = event_key(e);
        let source = self.source(&e.source).cloned();
        let ink = source.as_ref().map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let when = match e.hours_on(self.chosen) {
            (None, None) => vec![t("All day").to_string()],
            (Some(from), Some(to)) if from == to && e.start == e.end => vec![time_text(from)],
            (from, to) => vec![from.map_or("…".into(), time_text), to.map_or("…".into(), time_text)],
        };
        let last = e.last_day();
        let medium = |d| day_text(Shape::Medium, d);
        let whole = match (e.all_day, e.from.day == last) {
            (true, true) => medium(last),
            (true, false) => format!("{} – {}", medium(e.from.day), medium(last)),
            (false, one) => {
                let long = crate::sys::lasting_text(e.end - e.start).map(|l| format!(" ({l})")).unwrap_or_default();
                let (from, to) = (time_text(e.from.minute), time_text(e.to.minute));
                // The day on a line of its own and the hours under it, or
                // each end on its own.
                match one {
                    _ if e.end <= e.start => format!("{}\n{from}", medium(last)),
                    true => format!("{}\n{from} – {to}{long}", medium(last)),
                    false => format!("{} {from} –\n{} {to}{long}", medium(e.from.day), medium(e.to.day)),
                }
            }
        };
        let mut details = vec![detail("icons/clock.svg", div().child(whole).into_any_element(), &theme)];
        details.extend(e.location.as_ref().map(|l| detail("icons/map-pin.svg", written(format!("where-{key}"), &l.replace('\n', " "), &theme), &theme)));
        let notes = e.notes.as_deref().map(plain).filter(|n| !n.is_empty());
        details.extend(self.written_details(&key, notes.as_deref(), e.url.as_deref(), &theme));
        details.extend(source.map(|s| detail("icons/calendar.svg", div().child(s.title).into_any_element(), &theme)));
        self.render_row(key, when, ink, None, e.title.clone().into(), false, notes, details, None, cx)
    }

    /// The notes whole and the link, the same for both kinds.
    fn written_details(&self, key: &str, notes: Option<&str>, url: Option<&str>, theme: &Theme) -> Vec<Div> {
        let mut found: Vec<Div> = notes.map(|n| detail("icons/file-text.svg", written(format!("notes-{key}"), n, theme), theme)).into_iter().collect();
        // Many programs write the same link in the notes and as the link.
        if let Some(url) = url.map(web_link).filter(|u| !notes.is_some_and(|n| n.contains(u.as_str()))) {
            let (ink, shown) = (theme.link, url.clone());
            found.push(detail(
                "icons/link.svg",
                div().id(ElementId::Name(format!("link-{key}").into())).truncate().cursor_pointer().text_color(ink).text_decoration_1().text_decoration_color(ink.opacity(0.4)).hover(move |s| s.text_decoration_color(ink)).on_click(move |_, window, cx| {
                    swallow_click(window, cx);
                    crate::sys::open(&url);
                }).child(shown).into_any_element(),
                theme,
            ));
        }
        found
    }

    fn render_reminder(&mut self, r: &Reminder, when: Vec<String>, ticked: bool, at: Option<f32>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = row_key(r);
        let source = self.source(&r.source).cloned();
        let ink = source.as_ref().map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let done = self.flips.get(&r.id).copied().unwrap_or(ticked);
        let filling = self.motion.amount(&format!("tick-{}", r.id), done, cx).unwrap_or(if done { 1. } else { 0. });
        let id = r.id.clone();
        let mark = div()
            .id(ElementId::Name(format!("tick-{key}").into()))
            .relative()
            // Pressed a little beyond the ring, which is small.
            .m(px(-4.))
            .p(px(4.))
            .flex_shrink_0()
            .cursor_pointer()
            .group("tick")
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.tick(id.clone(), !done, cx);
            }))
            .child(
                div()
                    .relative()
                    .size(px(TICK))
                    .rounded_full()
                    .border_2()
                    .border_color(ink.opacity(0.75))
                    .group_hover("tick", |s| s.border_color(ink).bg(ink.opacity(0.2)))
                    .when(filling > 0., |d| {
                        d.child(div().absolute().top(px(-2.)).left(px(-2.)).size(px(TICK)).rounded_full().bg(ink).opacity(filling).flex().items_center().justify_center().child(Icon::default().path("icons/check.svg").with_size(px(11.)).text_color(on_color(ink))))
                    })
                    .when(filling > 0. && filling < 1., |d| d.child(next_frame())),
            )
            .into_any_element();
        let mut details: Vec<Div> = Vec::new();
        if let Some(d) = r.due {
            let time = d.minute().map(|m| format!(" {}", time_text(m))).unwrap_or_default();
            details.push(detail("icons/clock.svg", div().child(format!("{}{time}", day_text(Shape::Medium, d.on()))).into_any_element(), &theme));
        }
        if let Some((every, n)) = r.repeats {
            details.push(detail("icons/refresh.svg", div().child(group_name(Group::Each(every, n))).into_any_element(), &theme));
        }
        let notes = r.notes.as_deref().map(plain).filter(|n| !n.is_empty());
        details.extend(self.written_details(&key, notes.as_deref(), r.url.as_deref(), &theme));
        details.extend(source.map(|s| detail("icons/list-bullets.svg", div().child(s.title).into_any_element(), &theme)));
        let marks = priority(r.priority);
        let title = if marks.is_empty() { r.title.clone() } else { format!("{marks} {}", r.title) };
        self.render_row(key, when, ink, Some(mark), title.into(), done, notes, details, at, cx)
    }

    /// What could not be done, over the card's foot for its time.
    fn render_notice(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (words, said) = self.notice.take()?;
        let whole = words.clone();
        let pill = div()
            .id("card-notice")
            .max_w(px(CARD_W - PAD * 2.))
            .px(px(12.))
            .py(px(7.))
            .rounded(px(10.))
            .border_1()
            .border_color(theme.danger.opacity(0.35))
            .bg(theme.popover)
            .shadow(crate::widgets::float_shadow(theme))
            .occlude()
            .text_size(px(12.))
            .line_height(px(16.))
            .text_color(theme.danger)
            .line_clamp(2)
            .managed_tooltip(move |window, cx| tip(whole.clone(), window, cx))
            .child(words.clone());
        let drawn = passing("card-notice", pill, &said, cx);
        if drawn.is_some() {
            self.notice = Some((words, said));
        }
        drawn.map(|d| div().absolute().bottom(px(12.)).left_0().right_0().px(px(PAD)).flex().justify_center().child(d).into_any_element())
    }

    /// For a script: the key of the row at this place on the tab showing.
    pub(crate) fn nth_row(&self, n: usize) -> Option<String> {
        if self.tab == "calendar" {
            return on_day(&self.events, &self.reminders, self.chosen).get(n).map(|i| match i {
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

/// Every occurrence of a repeating event has the event's identifier.
fn event_key(e: &Event) -> String {
    format!("{}@{}", e.id, e.start)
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
