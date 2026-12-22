//! The main window's pages beside the calendar's and the reminders'
//! (`shell.rs`): the year, and the search.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use std::collections::HashMap;

use toki_core::agenda::on_day;
use toki_core::day::{grid, month_from, Day};

use crate::card::seen;
use crate::fonts::words;
use crate::i18n::t;
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{color, Toki};
use crate::widgets::{hover_layer, lit, next_frame, swallow_click};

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
                    for item in on_day(&self.events, &self.reminders, *d) {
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
        let to_day = if self.day_and_week() { "day" } else { "month" };
        // Its weeks as tall as the page has room for, the whole year in
        // view: the wheel turns the year, so nothing scrolls.
        let page_h = f32::from(self.main.page_at.get().size.height);
        let row_h = if page_h > 0. { ((page_h - 28. - 36. - 3. * 46.) / 18.).clamp(16., 30.) } else { 25. };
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
                .bg(theme.foreground.opacity(0.06 * lit(&key).0))
                .child(hover_layer(key))
                .text_size(px(15.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(if now { theme.primary } else { theme.foreground })
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    let day = if month_from(this.main.day, 0) == first { this.main.day } else { first };
                    this.main_choose(day, cx);
                    this.main_show("month", cx);
                }))
                .child(words(day_text(Shape::MonthName, first)));
            let week = h_flex().children((0..7).map(|n| div().flex_1().flex().justify_center().text_size(px(11.)).text_color(theme.muted_foreground).child(words(letters.get((n + usize::from(week_start)) % 7).cloned().unwrap_or_default()))));
            let days = grid(first, week_start);
            let rows = days.chunks(7).enumerate().map(|(r, row)| {
                h_flex().children(row.iter().enumerate().map(|(c, day)| {
                    let day = *day;
                    if day.month != m {
                        return div().flex_1().h(px(row_h)).into_any_element();
                    }
                    let key = format!("main-year-{}", day.number());
                    let (is_today, is_chosen) = (day == today, day == chosen);
                    let hover = if is_today || is_chosen { 0. } else { lit(&key).0 };
                    let disc = |d: Div| d.absolute().top(px(1.)).left(relative(0.5)).ml(px(-disc_d / 2.)).size(px(disc_d)).rounded_full();
                    div()
                        .id(ElementId::Name(key.clone().into()))
                        .relative()
                        .flex_1()
                        .h(px(row_h))
                        .cursor_pointer()
                        .child(hover_layer(key))
                        .when(hover > 0., |d| d.child(disc(div()).bg(theme.foreground.opacity(0.07 * hover))))
                        .when(is_chosen && !is_today, |d| d.child(disc(div()).bg(theme.primary.opacity(if theme.mode.is_dark() { 0.26 } else { 0.16 }))))
                        .when(is_today, |d| d.child(disc(div()).bg(theme.primary)))
                        .child(div().absolute().top(px(1.)).left_0().right_0().h(px(disc_d)).flex().items_center().justify_center().text_size(px(12.)).text_color(if is_today { theme.primary_foreground } else { theme.foreground }).when(is_today || is_chosen, |d| d.font_weight(FontWeight::SEMIBOLD)).child(day.day.to_string()))
                        .child(h_flex().absolute().left_0().right_0().top(px(disc_d - 2.5)).justify_center().gap(px(2.)).children(dots.get(m as usize - 1).and_then(|d| d.get(r * 7 + c)).into_iter().flatten().map(|c| div().size(px(3.)).rounded_full().bg(if is_today { theme.primary_foreground } else { seen(*c, &theme) }))))
                        .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                            swallow_click(window, cx);
                            this.main_choose(day, cx);
                            if e.click_count() == 2 {
                                this.main_show(to_day, cx);
                            }
                        }))
                        .into_any_element()
                }))
            });
            let _ = this;
            v_flex().flex_1().min_w_0().gap(px(2.)).child(name).child(week).children(rows).into_any_element()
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
            cx.subscribe_in(&input, window, |this: &mut Self, _, ev: &gpui_component::input::InputEvent, _, cx| {
                if matches!(ev, gpui_component::input::InputEvent::Change) {
                    this.run_search(cx);
                }
            })
            .detach();
            self.main.search_input = Some(input);
        }
        self.main.search_open = true;
        self.end_detail(cx);
        if let Some(input) = self.main.search_input.clone() {
            input.update(cx, |s, cx| {
                s.focus(window, cx);
                s.select_all(window, cx);
            });
        }
        cx.notify();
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
        let asked = self.main.search_asked;
        let Some(store) = self.store.clone().filter(|_| !words.is_empty()) else {
            // Made-up days: what is at hand.
            self.main.search_hits = self.events.iter().filter(|e| toki_core::agenda::matches(&[Some(e.title.as_str()), e.location.as_deref(), e.notes.as_deref()], &words)).cloned().collect();
            cx.notify();
            return;
        };
        let now = crate::sys::now();
        let hidden = self.cfg.calendar.hidden_calendars.clone();
        let found = store.ask(move |s| s.search(&words, now - 2. * 365. * 86400., now + 2. * 365. * 86400., &hidden));
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                if this.main.search_asked == asked {
                    this.main.search_hits = found.unwrap_or_default();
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
        let typed = input.read(cx).value().to_string();
        let words = toki_core::agenda::search_words(&typed);
        let now = crate::sys::now();
        let mut events = self.main.search_hits.clone();
        events.sort_by(|a, b| (a.end < now).cmp(&(b.end < now)).then(if a.end < now { b.start.total_cmp(&a.start) } else { a.start.total_cmp(&b.start) }));
        events.truncate(60);
        let reminders: Vec<toki_core::agenda::Reminder> = self.reminders.iter().filter(|r| !r.done && toki_core::agenda::matches(&[Some(r.title.as_str()), r.notes.as_deref()], &words)).take(30).cloned().collect();
        let mut rows: Vec<AnyElement> = Vec::new();
        for e in &events {
            let ink = self.source(&e.source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
            let when = if e.all_day { day_text(Shape::Medium, e.from.day) } else { format!("{}  {}", day_text(Shape::Medium, e.from.day), time_text(e.from.minute)) };
            let day = e.from.day;
            let place = self.source(&e.source).map(|s| s.title.clone()).unwrap_or_default();
            rows.push(self.search_row(format!("search-e-{}-{}", e.id, e.start as i64), div().w(px(4.)).h(px(30.)).rounded(px(2.)).bg(ink).into_any_element(), e.title.clone(), when, place, &theme, cx, move |this, window, cx| {
                this.close_search(window, cx);
                this.main_choose(day, cx);
                if !this.is_calendar() {
                    let scale = this.scale();
                    this.main_show(scale, cx);
                }
            }));
        }
        for r in &reminders {
            let ink = self.source(&r.source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
            let when = r.due.map(|d| format!("{}{}", day_text(Shape::Medium, d.on()), d.minute().map(|m| format!("  {}", time_text(m))).unwrap_or_default())).unwrap_or_default();
            let list = r.source.clone();
            let place = self.source(&r.source).map(|s| s.title.clone()).unwrap_or_default();
            rows.push(self.search_row(format!("search-r-{}", r.id), Icon::default().path("icons/circle.svg").with_size(px(15.)).text_color(ink).into_any_element(), r.title.clone(), when, place, &theme, cx, move |this, window, cx| {
                this.close_search(window, cx);
                this.main.list = list.clone();
                this.main_show("reminders", cx);
            }));
        }
        let focus = input.read(cx).focus_handle(cx);
        self.scrollers.name(&self.main.search_scroll);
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
                    .max_h(px(520.))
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
                            .child(div().id("main-search-field").track_focus(&focus).flex_1().min_w_0().text_size(px(15.)).child(gpui_component::input::Input::new(&input).appearance(false).bordered(false))),
                    )
                    .when(any, |d| d.child(v_flex().relative().flex_1().min_h_0().child(v_flex().id("main-search-hits").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.main.search_scroll).p(px(8.)).children(rows)).vertical_scrollbar(&self.main.search_scroll))),
            )
            .into_any_element()
    }

    /// One thing found: its mark, its name, when it is and where it is
    /// kept; a press does `go`.
    #[allow(clippy::too_many_arguments)]
    fn search_row(&mut self, key: String, mark: AnyElement, title: String, when: String, place: String, theme: &gpui_component::Theme, cx: &mut Context<Self>, go: impl Fn(&mut Self, &mut Window, &mut Context<Self>) + 'static) -> AnyElement {
        h_flex()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .h(px(48.))
            .px(px(10.))
            .gap(px(12.))
            .items_center()
            .rounded(px(9.))
            .cursor_pointer()
            .bg(theme.foreground.opacity(0.06 * lit(&key).0))
            .child(hover_layer(key))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                go(this, window, cx);
            }))
            .child(div().w(px(16.)).flex_shrink_0().flex().justify_center().child(mark))
            .child(v_flex().flex_1().min_w_0().child(div().truncate().text_size(px(14.)).font_weight(FontWeight::MEDIUM).child(words(title))).child(div().truncate().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(when))))
            .child(div().flex_shrink_0().max_w(px(160.)).truncate().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(place)))
            .into_any_element()
    }
}
