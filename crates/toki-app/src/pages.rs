//! The main window's pages beside the calendar's and the reminders'
//! (`shell.rs`): the year, and the search.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use std::collections::HashMap;
use std::rc::Rc;

use toki_core::agenda::Event;
use toki_core::day::{grid, month_from, Day};

use crate::card::{named, seen};
use crate::fonts::words;
use crate::i18n::t;
use crate::sys::{day_text, time_text, Shape};
use crate::shown::Found;
use crate::toki::{color, Toki};
use crate::views::Owned;
use crate::widgets::{Lights as _, lighting, lit, next_frame, point_at, swallow_click};

/// A day of the year's page as it is painted: its place in the month's
/// grid, its number and ink, its disc (today, chosen, or under the
/// pointer) and the colors of what is on it.
/// The room between a month's weeks on the year's page.
const ROW_GAP: f32 = 2.;
/// A row of the search, and the room round them all.
const FOUND_H: f32 = 48.;
const FOUND_PAD: f32 = 8.;

struct YearCell {
    at: usize,
    number: SharedString,
    ink: Hsla,
    bold: bool,
    disc: Option<Hsla>,
    dots: Vec<Hsla>,
}

impl Toki {
    // -- the year ----------------------------------------------------------------------------

    /// The year: its twelve months, four to a row, each the small month's
    /// look (`render_mini`): its name, the accent's for the month of today,
    /// the days' letters, and the days, today on a disc of the accent, the
    /// day chosen on a plate, the colors of what is on a day in dots under
    /// it. A press on a day chooses it, two open it in the day's view (the
    /// month's while the day and the week are put away); a press on a
    /// month's name opens the month. Another year comes in the way it goes.
    pub(crate) fn render_year(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let year = self.main.day.year;
        let week_start = self.week_start();
        let (chosen, today) = (self.main.day, self.today);
        // The colors on each day, made once a change (`Toki::arrange`).
        if self.main.year_dots.as_ref().is_none_or(|(y, _)| *y != year) {
            let colors: HashMap<&str, Hsla> = self.calendars.iter().chain(&self.lists).map(|s| (s.id.as_str(), color(s))).collect();
            let months = (1..=12u8).map(|m| {
                grid(Day::new(year, m, 1), week_start).iter().map(|d| {
                    if d.month != m {
                        return Vec::new();
                    }
                    let mut from: Vec<&str> = Vec::new();
                    for item in self.on(*d) {
                        if !from.contains(&item.source()) && from.len() < 3 {
                            from.push(item.source());
                        }
                    }
                    from.into_iter().map(|id| colors.get(id).copied().unwrap_or(gpui::hsla(0., 0., 0.5, 1.))).collect()
                }).collect()
            }).collect();
            self.main.year_dots = Some((year, months));
        }
        let dots = self.main.year_dots.as_ref().map(|(_, d)| d.clone()).unwrap_or_default();
        let letters = crate::sys::weekday_letters();
        let (t_page, way, moving) = self.turning();
        let to_day = "day";
        // Its weeks as tall as the page has room for, the whole year in
        // view: the wheel turns the year, so nothing scrolls.
        let page_h = f32::from(self.main.page_at.get().size.height);
        // Three rows of months, each six weeks with five gaps between them.
        let row_h = if page_h > 0. { ((page_h - 28. - 36. - 3. * 46. - 3. * 5. * ROW_GAP) / 18.).clamp(16., 30.) } else { 25. };
        let pitch = row_h + ROW_GAP;
        let disc_d = (row_h - 3.).min(24.);
        let month = |this: &mut Self, m: u8, cx: &mut Context<Self>| -> AnyElement {
            let first = Day::new(year, m, 1);
            let now = today.year == year && today.month == m;
            let key = format!("main-year-month-{m}");
            let name = div()
                .id(ElementId::Name(key.clone().into()))
                .relative()
                .px(px(6.))
                .py(px(2.))
                .rounded(px(6.))
                .cursor_pointer()
                .lights(key, theme.foreground.opacity(0.06))
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if now { theme.link } else { theme.foreground })
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    let day = if month_from(this.main.day, 0) == first { this.main.day } else { first };
                    this.main_choose(day, cx);
                    this.main_show("month", cx);
                }))
                .child(words(day_text(Shape::MonthName, first)));
            let week = h_flex().children((0..7).map(|n| div().flex_1().flex().justify_center().text_size(px(11.)).text_color(theme.muted_foreground).child(words(letters.get((n + usize::from(week_start)) % 7).cloned().unwrap_or_default()))));
            // The days painted on one canvas, a month at a time: a frame
            // lays out twelve of them where it laid out five hundred cells.
            // The pointer's place picks the day it lights and presses.
            let days = grid(first, week_start);
            let weeks = days.len() / 7;
            let group: SharedString = format!("main-year-grid-{m}").into();
            let dark = theme.mode.is_dark();
            let mut lit_moving = false;
            let cells: Vec<YearCell> = days
                .iter()
                .enumerate()
                .filter(|(_, d)| d.month == m)
                .map(|(n, &day)| {
                    let (is_today, is_chosen) = (day == today, day == chosen);
                    let key = format!("main-year-{}", day.number());
                    let hover = lit(&key);
                    lit_moving |= lighting(&key);
                    let disc = if is_today {
                        Some(theme.primary)
                    } else if is_chosen {
                        Some(theme.primary.opacity(if dark { 0.26 } else { 0.16 }))
                    } else {
                        (hover > 0.).then(|| theme.foreground.opacity(0.07 * hover))
                    };
                    let dots = dots.get(m as usize - 1).and_then(|d| d.get(n)).into_iter().flatten().map(|c| if is_today { theme.primary_foreground } else { seen(*c, &theme) }).collect();
                    YearCell { at: n, number: day.day.to_string().into(), ink: if is_today { theme.primary_foreground } else { theme.foreground }, bold: is_today || is_chosen, disc, dots }
                })
                .collect();
            let bounds = std::rc::Rc::new(std::cell::Cell::new(Bounds::default()));
            let day_at = move |b: Bounds<Pixels>, p: Point<Pixels>| -> Option<Day> {
                if !b.contains(&p) {
                    return None;
                }
                let c = ((f32::from(p.x - b.origin.x) / f32::from(b.size.width) * 7.) as usize).min(6);
                let r = (f32::from(p.y - b.origin.y) / pitch) as usize;
                days.get(r * 7 + c).copied().filter(|d| d.month == m)
            };
            let (seen_at, moved_at, pressed_at) = (bounds.clone(), bounds.clone(), bounds);
            let (moved, pressed) = (day_at.clone(), day_at);
            let left = group.clone();
            let grid_el = div()
                .id(ElementId::Name(group.clone()))
                .relative()
                .w_full()
                .h(px(pitch * weeks as f32 - ROW_GAP))
                .cursor_pointer()
                .when(lit_moving, |d| d.child(next_frame()))
                .on_mouse_move(move |e: &MouseMoveEvent, window, _| {
                    let key = moved(moved_at.get(), e.position).map(|d| SharedString::from(format!("main-year-{}", d.number())));
                    point_at(&group, key, window);
                })
                .on_hover(move |on, window, _| {
                    if !on {
                        point_at(&left, None, window);
                    }
                })
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    let Some(day) = pressed(pressed_at.get(), e.position()) else { return };
                    swallow_click(window, cx);
                    this.main_choose(day, cx);
                    if e.click_count() == 2 {
                        this.main_show(to_day, cx);
                    }
                }))
                .child(
                    canvas(
                        move |b, _, _| seen_at.set(b),
                        move |b, _, window, cx| {
                            let w = f32::from(b.size.width) / 7.;
                            let style = window.text_style();
                            for cell in &cells {
                                let (r, c) = (cell.at / 7, cell.at % 7);
                                let (x, y) = (f32::from(b.origin.x) + c as f32 * w, f32::from(b.origin.y) + r as f32 * pitch);
                                if let Some(ink) = cell.disc {
                                    window.paint_quad(fill(Bounds::new(point(px(x + (w - disc_d) / 2.), px(y + 1.)), size(px(disc_d), px(disc_d))), ink).corner_radii(px(disc_d / 2.)));
                                }
                                let mut font = style.font();
                                if cell.bold {
                                    font.weight = FontWeight::SEMIBOLD;
                                }
                                let run = TextRun { len: cell.number.len(), font, color: cell.ink, background_color: None, underline: None, strikethrough: None };
                                let line = window.text_system().shape_line(cell.number.clone(), px(12.), &[run], None);
                                let _ = line.paint(point(px(x), px(y + 1.)), px(disc_d), TextAlign::Center, Some(px(w)), window, cx);
                                let n = cell.dots.len() as f32;
                                let left = x + (w - (n * 3. + (n - 1.).max(0.) * 2.)) / 2.;
                                for (k, ink) in cell.dots.iter().enumerate() {
                                    window.paint_quad(fill(Bounds::new(point(px(left + k as f32 * 5.), px(y + disc_d - 2.5)), size(px(3.), px(3.))), *ink).corner_radii(px(1.5)));
                                }
                            }
                        },
                    )
                    .size_full(),
                );
            let _ = this;
            v_flex().flex_1().min_w_0().gap(px(2.)).child(name).child(week).child(grid_el).into_any_element()
        };
        let mut grid_rows: Vec<AnyElement> = Vec::new();
        for row in 0..3u8 {
            let months: Vec<AnyElement> = (1..=4u8).map(|c| month(self, row * 4 + c, cx)).collect();
            grid_rows.push(h_flex().gap(px(28.)).items_start().children(months).into_any_element());
        }
        div()
            .relative()
            .size_full()
            .overflow_hidden()
            .child(v_flex().relative().top(px(way * 14. * (1. - t_page))).opacity(t_page).when(moving, |d| d.child(next_frame())).px(px(24.)).pt(px(4.)).pb(px(24.)).gap(px(18.)).children(grid_rows))
            .into_any_element()
    }

    // -- the search ----------------------------------------------------------------------------

    /// The search over the page, its field taking the keyboard; ⌘F or the
    /// sidebar's button opens it, Escape or a press beside it puts it away.
    pub(crate) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.main.search_input.is_none() {
            let input = cx.new(|cx| gpui_component::input::InputState::new(window, cx).placeholder(t("Search events and reminders")));
            cx.subscribe_in(&input, window, |this: &mut Self, _, ev: &gpui_component::input::InputEvent, window, cx| match ev {
                gpui_component::input::InputEvent::Change => {
                    this.search_go_to(0, cx);
                    this.run_search(cx);
                }
                gpui_component::input::InputEvent::PressEnter { .. } => this.search_take(None, window, cx),
                _ => {}
            })
            .detach();
            self.main.search_input = Some(input);
        }
        self.main.search_open = true;
        self.leave_detail(cx);
        if let Some(input) = self.main.search_input.clone() {
            input.update(cx, |s, cx| {
                s.focus(window, cx);
                s.select_all(window, cx);
            });
        }
        cx.notify();
    }

    /// What was found, as the list has it: the events from today on first, then
    /// those before, the latest first, then the reminders.
    /// Made once for an answer: a frame and a key ask for it, and five thousand
    /// reminders were gone through at each.
    fn search_found(&self, cx: &App) -> Rc<Vec<Owned>> {
        let of = (self.main.search_answers, self.reminders.change());
        if let Some((answers, change, list)) = self.main.search_list.borrow().as_ref() {
            if (*answers, *change) == of {
                return list.clone();
            }
        }
        let typed = self.main.search_input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
        let words = toki_core::agenda::search_words(&typed);
        let now = crate::sys::now();
        let mut events: Vec<&Event> = self.main.search_hits.iter().collect();
        events.sort_by(|a, b| (a.end < now).cmp(&(b.end < now)).then(if a.end < now { b.start.total_cmp(&a.start) } else { a.start.total_cmp(&b.start) }));
        let reminders = self.reminders.iter().filter(|r| !r.done && toki_core::agenda::matches(&[Some(r.title.as_str()), r.notes.as_deref()], &words));
        let list: Rc<Vec<Owned>> = Rc::new(events.into_iter().take(60).cloned().map(Owned::Event).chain(reminders.take(30).cloned().map(Owned::Reminder)).collect());
        *self.main.search_list.borrow_mut() = Some((of.0, of.1, list.clone()));
        list
    }

    /// The keys on the nth thing found, in sight.
    fn search_go_to(&mut self, n: usize, cx: &mut Context<Self>) {
        self.main.search_at = n;
        // Its rows are one height, and those out of sight are not drawn.
        let list = &self.main.search_scroll;
        let (room, down) = (f32::from(list.bounds().size.height), -f32::from(list.offset().y));
        let top = FOUND_PAD + n as f32 * FOUND_H;
        let to = if top - FOUND_PAD < down { top - FOUND_PAD } else { down.max(top + FOUND_H + FOUND_PAD - room) };
        if to != down && room > 0. {
            list.set_offset(point(px(0.), px(-to)));
        }
        cx.notify();
    }

    /// ↑ and ↓ among the things found, the field keeping the keyboard.
    pub(crate) fn search_step(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.search_found(cx).len();
        if n > 0 {
            let at = (self.main.search_at.min(n - 1) as isize + by).clamp(0, n as isize - 1);
            self.search_go_to(at as usize, cx);
        }
    }

    /// The thing the keys are on, or the nth, pressed: the search goes, and the
    /// thing itself is opened where it is on its page.
    pub(crate) fn search_take(&mut self, n: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(thing) = self.search_found(cx).get(n.unwrap_or(self.main.search_at)).cloned() else { return };
        self.close_search(window, cx);
        self.show_thing(true, Found::of(&thing), true, cx);
    }

    pub(crate) fn close_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.main.search_open = false;
        window.focus(&self.main.focus, cx);
        cx.notify();
    }

    /// The words typed, looked for in the events of two years back and two
    /// ahead on the store's thread; the reminders, all at hand, are looked
    /// through as the list is drawn. An answer to words since changed is
    /// let go.
    pub(crate) fn run_search(&mut self, cx: &mut Context<Self>) {
        let typed = self.main.search_input.as_ref().map(|i| i.read(cx).value().to_string()).unwrap_or_default();
        let words = toki_core::agenda::search_words(&typed);
        self.main.search_asked += 1;
        self.main.search_answers += 1;
        let asked = self.main.search_asked;
        let latest = self.main.search_latest.clone();
        latest.store(asked, std::sync::atomic::Ordering::Relaxed);
        let Some(store) = self.store.clone().filter(|_| !words.is_empty()) else {
            // Made-up days: what is at hand.
            self.main.search_hits = self.events.iter().filter(|e| toki_core::agenda::matches(&[Some(e.title.as_str()), e.location.as_deref(), e.notes.as_deref()], &words)).cloned().collect();
            cx.notify();
            return;
        };
        let now = crate::sys::now();
        let hidden = self.cfg.calendar.hidden_calendars.clone();
        // Typed on before the store came to it: the next one is looked for.
        let found = store.ask(move |s| if latest.load(std::sync::atomic::Ordering::Relaxed) == asked { s.search(&words, now - 2. * 365. * 86400., now + 2. * 365. * 86400., &hidden) } else { Vec::new() });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                if this.main.search_asked == asked {
                    this.main.search_hits = found.unwrap_or_default();
                    this.main.search_answers += 1;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The search's card at the top of the window: the field, and under it
    /// what was found, the events from today on first, then those before,
    /// and the reminders. A press on one goes to it.
    pub(crate) fn render_search(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let Some(input) = self.main.search_input.clone() else { return div().into_any_element() };
        let found = self.search_found(cx);
        // What was found is fewer than it was: the keys stay on one of it.
        self.main.search_at = self.main.search_at.min(found.len().saturating_sub(1));
        let mut rows = crate::sight::Rows::new(&self.main.search_scroll, FOUND_PAD, 0., FOUND_H);
        for (n, thing) in found.iter().enumerate() {
            if !rows.passes(Some(FOUND_H), false) {
                let (key, title, source, when, reminder) = match thing {
                    Owned::Event(e) => {
                        let when = if e.all_day { day_text(Shape::Medium, e.from.day) } else { format!("{}  {}", day_text(Shape::Medium, e.from.day), time_text(e.from.minute)) };
                        (format!("search-e-{}-{}", e.id, e.start as i64), named(e.title.clone()), e.source.clone(), when, false)
                    }
                    Owned::Reminder(r) => {
                        let when = r.due.map(|d| format!("{}{}", day_text(Shape::Medium, d.on()), d.minute().map(|m| format!("  {}", time_text(m))).unwrap_or_default())).unwrap_or_default();
                        (format!("search-r-{}", r.id), named(r.title.clone()), r.source.clone(), when, true)
                    }
                };
                let ink = self.source(&source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
                let place = self.source(&source).map(|s| s.title.clone()).unwrap_or_default();
                let mark = if reminder { Icon::default().path("icons/circle.svg").with_size(px(15.)).text_color(ink).into_any_element() } else { div().w(px(4.)).h(px(30.)).rounded(px(2.)).bg(ink).into_any_element() };
                rows.row(self.search_row(n, key, mark, title, when, place, &theme, cx));
            }
        }
        let rows = rows.done();
        let focus = input.read(cx).focus_handle(cx);
        self.main.scrollers.name_over(&self.main.search_scroll);
        let any = !rows.is_empty();
        crate::widgets::press_off(div().id("main-search-over"), cx.listener(|this, _, window, cx| this.close_search(window, cx)))
            .absolute()
            .inset_0()
            .bg(theme.overlay)
            .flex()
            .flex_col()
            .items_center()
            .pt(px(70.))
            .child(
                v_flex()
                    .id("main-search")
                    .occlude()
                    .on_click(|_, window, cx| swallow_click(window, cx))
                    .w(px(640.))
                    .max_w(relative(0.9))
                    // The field, nine things found whole, and the room at
                    // their ends.
                    .max_h(px(498.))
                    .rounded(px(16.))
                    .bg(theme.popover)
                    .border_1()
                    .border_color(theme.border)
                    .shadow(crate::widgets::float_shadow(&theme))
                    .overflow_hidden()
                    .child(
                        h_flex()
                            .h(px(52.))
                            .px(px(16.))
                            .gap(px(10.))
                            .flex_shrink_0()
                            .items_center()
                            .when(any, |d| d.border_b_1().border_color(theme.border))
                            .child(Icon::default().path("icons/search.svg").with_size(px(17.)).text_color(theme.muted_foreground))
                            // Before the field, whose own ↑ and ↓ go to its
                            // start and end.
                            .capture_action(cx.listener(|this, _: &gpui_component::input::MoveUp, _, cx| {
                                this.search_step(-1, cx);
                                cx.stop_propagation();
                            }))
                            .capture_action(cx.listener(|this, _: &gpui_component::input::MoveDown, _, cx| {
                                this.search_step(1, cx);
                                cx.stop_propagation();
                            }))
                            .child(div().id("main-search-field").track_focus(&focus).flex_1().min_w_0().text_size(px(15.)).child(gpui_component::input::Input::new(&input).appearance(false).bordered(false))),
                    )
                    .when(any, |d| d.child(v_flex().relative().flex_1().min_h_0().child(v_flex().id("main-search-hits").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.main.search_scroll).p(px(FOUND_PAD)).children(rows)).vertical_scrollbar(&self.main.search_scroll))),
            )
            .into_any_element()
    }

    /// One thing found: its mark, its name, when it is and where it is kept, on
    /// a plate while the keys or the pointer are on it: the pointer takes the
    /// keys' place along, so one is lit at a time.
    #[allow(clippy::too_many_arguments)]
    fn search_row(&mut self, n: usize, key: String, mark: AnyElement, title: String, when: String, place: String, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let on = self.motion.amount(&format!("main-search-on-{n}"), n == self.main.search_at, cx);
        let plate = on.unwrap_or(if n == self.main.search_at { 1. } else { 0. });
        h_flex()
            .id(ElementId::Name(key.into()))
            .relative()
            .h(px(FOUND_H))
            .flex_shrink_0()
            .px(px(10.))
            .gap(px(12.))
            .items_center()
            .rounded(px(9.))
            .cursor_pointer()
            .bg(theme.foreground.opacity(0.08 * plate))
            .when(on.is_some(), |d| d.child(next_frame()))
            .on_mouse_move(cx.listener(move |this, _, _, cx| {
                if this.main.search_at != n {
                    this.main.search_at = n;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.search_take(Some(n), window, cx);
            }))
            .child(div().w(px(16.)).flex_shrink_0().flex().justify_center().child(mark))
            .child(v_flex().flex_1().min_w_0().child(div().truncate().text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(words(title))).when(!when.is_empty(), |d| d.child(div().truncate().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(when)))))
            .child(div().flex_shrink_0().max_w(px(160.)).truncate().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(place)))
            .into_any_element()
    }
}
