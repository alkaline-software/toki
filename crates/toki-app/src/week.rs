//! The week: its seven days across, under each its date, then a row for
//! what lasts all day, then the hours down the page, fitted to it as the
//! day's are, each event where its time is.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, v_flex, ActiveTheme as _};

use toki_core::day::Day;

use crate::card::line;
use crate::fonts::words;
use crate::i18n::{t, tf};
use crate::sys::{day_text, Shape};
use crate::toki::{event_key, Toki};
use crate::views::{span_on, weekend, Owned, CHIP_H, GUTTER};
use crate::widgets::{hover_layer, lit, next_frame, swallow_click};

/// The most things a day shows in the row for what lasts all day.
const ALL_DAY_ROWS: usize = 3;

impl Toki {
    /// The week's first day, where the person's week starts.
    pub(crate) fn week_of(&self, day: Day) -> Day {
        day.plus(-i32::from((day.weekday() + 7 - self.week_start()) % 7))
    }

    pub(crate) fn render_week_page(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let first = self.week_of(self.main.day);
        let days: Vec<Day> = (0..7).map(|n| first.plus(n)).collect();
        let split: Vec<(Vec<Owned>, Vec<Owned>)> = days.iter().map(|d| self.day_split(*d)).collect();
        let spans: Vec<Vec<(f32, f32)>> = split.iter().zip(&days).map(|((timed, _), day)| timed.iter().map(|o| span_on(o, *day)).collect()).collect();
        let now = crate::sys::moment(crate::sys::now());
        let all: Vec<(f32, f32)> = spans.iter().flatten().copied().collect();
        let hours = self.fitted_hours(&all, &days, now);
        let head = self.week_head(&days, cx);
        // What lasts all day, and the reminders with no time. What does so
        // on more than one day is one bar across them, as the month draws
        // it, in a lane of its own over the days' other things.
        let mut long: Vec<(toki_core::agenda::Event, usize, usize)> = Vec::new();
        for (c, (_, untimed)) in split.iter().enumerate() {
            for o in untimed {
                if let Owned::Event(e) = o {
                    let key = event_key(e);
                    match long.iter().position(|(l, _, _)| event_key(l) == key) {
                        Some(at) if long[at].2 + 1 == c => long[at].2 = c,
                        Some(_) => {}
                        None => long.push((e.clone(), c, c)),
                    }
                }
            }
        }
        long.retain(|(_, a, b)| b > a);
        long.sort_by_key(|(e, a, b)| (*a, std::cmp::Reverse(*b), e.start as i64));
        let spans_long: Vec<(usize, usize)> = long.iter().map(|(_, a, b)| (*a, *b)).collect();
        let lanes = toki_core::day::lanes(&spans_long);
        let used = lanes.iter().map(|l| l + 1).max().unwrap_or(0).min(ALL_DAY_ROWS);
        let skip: std::collections::HashSet<String> = long.iter().map(|(e, _, _)| event_key(e)).collect();
        let rest: Vec<Vec<Owned>> = split.iter().map(|(_, untimed)| untimed.iter().filter(|o| !matches!(o, Owned::Event(e) if skip.contains(&event_key(e)))).cloned().collect()).collect();
        let rows = (used + rest.iter().map(Vec::len).max().unwrap_or(0)).min(ALL_DAY_ROWS);
        let bars: Vec<AnyElement> = long.into_iter().zip(lanes.iter()).filter(|(_, l)| **l < used).map(|((e, a, b), l)| self.render_bar(e, first, a, b, 3. + CHIP_H * *l as f32, cx)).collect();
        let all_day = (rows > 0).then(|| {
            let room = ALL_DAY_ROWS - used;
            let cells: Vec<AnyElement> = rest
                .iter()
                .zip(&days)
                .enumerate()
                .map(|(c, (untimed, day))| {
                    let hidden = spans_long.iter().zip(&lanes).filter(|((a, b), l)| *a <= c && c <= *b && **l >= used).count();
                    let n = untimed.len() + hidden;
                    let (shown, more) = if n > room { (room.saturating_sub(1).min(untimed.len()), n - room.saturating_sub(1).min(untimed.len())) } else { (untimed.len(), 0) };
                    let chips: Vec<AnyElement> = untimed.iter().take(shown).cloned().map(|o| self.render_chip(o, *day, true, cx)).collect();
                    v_flex()
                        .flex_1()
                        .min_w_0()
                        .p(px(3.))
                        .gap(px(1.))
                        .border_l_1()
                        .border_color(line(&theme))
                        .when_some(weekend(*day, &theme), |d, w| d.bg(w))
                        .child(div().h(px(CHIP_H * used as f32)).flex_shrink_0())
                        .children(chips)
                        .when(more > 0, |d| d.child(div().px(px(5.)).h(px(CHIP_H)).flex().items_center().text_size(px(12.)).text_color(theme.muted_foreground).child(tf("{n} more", &[("n", &more)]))))
                        .into_any_element()
                })
                .collect();
            h_flex()
                .flex_shrink_0()
                .items_stretch()
                .min_h(px(rows as f32 * (CHIP_H + 1.) + 6.))
                .border_b_1()
                .border_color(line(&theme))
                .child(div().w(px(GUTTER)).flex_shrink_0().pr(px(10.)).pt(px(6.)).flex().justify_end().text_size(px(11.5)).text_color(theme.muted_foreground).child(words(t("All day"))))
                .child(h_flex().relative().flex_1().min_w_0().items_stretch().children(cells).children(bars))
        });
        let columns: Vec<AnyElement> = split
            .into_iter()
            .zip(spans)
            .zip(&days)
            .map(|(((timed, _), spans), day)| {
                let column = self.render_hours_column(*day, timed, &spans, (hours.0, hours.2), now, true, cx);
                h_flex().flex_1().min_w_0().h_full().border_l_1().border_color(line(&theme)).when_some(weekend(*day, &theme), |d, w| d.bg(w)).child(column).into_any_element()
            })
            .collect();
        let frame = self.hours_frame(hours, 0., columns, &theme, cx);
        let (t_page, way, moving) = self.turning();
        v_flex()
            .size_full()
            .relative()
            .left(px(way * 14. * (1. - t_page)))
            .opacity(t_page)
            .when(moving, |d| d.child(next_frame()))
            .child(head)
            .children(all_day)
            .child(div().flex_1().min_h_0().child(frame))
            .into_any_element()
    }

    /// The week's head: each day's number, its weekday and its date by the
    /// moon or its festival; a press chooses the day and two open it.
    fn week_head(&mut self, days: &[Day], cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let cells: Vec<AnyElement> = days
            .iter()
            .map(|day| {
                let day = *day;
                let (today, chosen) = (day == self.today, day == self.main.day);
                let on = self.motion.amount(&format!("main-chosen-head-{}", day.number()), chosen, cx).unwrap_or(if chosen { 1. } else { 0. });
                let word = self.day_word(day);
                let key = format!("main-dayhead-{}", day.number());
                let (places, place) = (self.main.places.clone(), format!("main:day-{}", day.number()));
                v_flex()
                    .id(ElementId::Name(key.clone().into()))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .h(px(58.))
                    .px(px(6.))
                    .gap(px(3.))
                    .justify_center()
                    .items_center()
                    .overflow_hidden()
                    .cursor_pointer()
                    .border_l_1()
                    .border_color(line(&theme))
                    .child(div().absolute().inset_0().bg(theme.primary.opacity(if today { 0.08 } else { 0. } + 0.05 * on)))
                    .child(div().absolute().inset_0().bg(theme.foreground.opacity(0.03 * lit(&key))))
                    .child(hover_layer(key))
                    .child(canvas(move |b, _, _| { places.borrow_mut().insert(place, b); }, |_, _, _, _| ()).absolute().inset_0())
                    .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                        swallow_click(window, cx);
                        this.main_choose(day, cx);
                        if e.click_count() == 2 {
                            this.main_show("day", cx);
                        }
                    }))
                    .child(div().max_w_full().truncate().text_size(px(12.)).line_height(px(15.)).text_color(if today { theme.link } else { theme.muted_foreground }).child(words(day_text(Shape::WeekdayShort, day))))
                    .child(
                        h_flex()
                            .max_w_full()
                            .gap(px(5.))
                            .items_center()
                            .child(
                                div()
                                    .size(px(26.))
                                    .flex_shrink_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded_full()
                                    .text_size(px(15.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .when(today, |d| d.bg(theme.primary).text_color(theme.primary_foreground))
                                    .child(day.day.to_string()),
                            )
                            .children(word.map(|(w, marked)| div().min_w_0().truncate().text_size(px(12.)).text_color(if marked { theme.link } else { theme.muted_foreground }).child(words(w)))),
                    )
                    .into_any_element()
            })
            .collect();
        h_flex().flex_shrink_0().border_b_1().border_color(line(&theme)).child(div().w(px(GUTTER)).flex_shrink_0().pr(px(10.)).flex().items_center().justify_end().when(self.cfg.calendar.week_numbers, |d| d.child(div().text_size(px(11.5)).text_color(theme.muted_foreground).whitespace_nowrap().child(words(tf("Week {n}", &[("n", &self.week_number(days[0]))]))))))
            .children(cells).into_any_element()
    }
}
