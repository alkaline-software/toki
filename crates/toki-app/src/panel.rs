//! The panel beside the calendar's pages (`Toki::render_panel`): its head,
//! and what the week and the year sum up: how many events and how long
//! they keep the person, a bar for each day or month, the festivals and
//! solar terms in them, and the week's reminders.

use std::collections::HashSet;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _};

use toki_core::day::Day;

use crate::fonts::words;
use crate::i18n::{t, tf};
use crate::sys::{day_text, Shape};
use crate::toki::{event_key, Toki};
use crate::views::{busy_minutes, listed, span_on, tiles, Owned};
use crate::widgets::{hover_layer, lit, mix, swallow_click, tip};

/// The most festivals and terms the year lists, from today on.
const YEAR_MARKS: usize = 12;

/// How far a line of Han, kana or Hangul at 14 points sits under the one
/// a number beside it stands on, measured.
const CJK_LIFT: f32 = 3.;

/// The panel's inside: its width less its room at each side.
pub(crate) const PANEL_IN: f32 = crate::shell::PANEL_W - 36.;

/// The panel's head: a small line, the big one with words beside it, and
/// a line under.
pub(crate) fn head(theme: &gpui_component::Theme, small: Option<String>, big: String, beside: Option<String>, accent: bool, under: Option<String>) -> AnyElement {
    v_flex()
        .px(px(18.))
        .pt(px(16.))
        .pb(px(10.))
        .gap(px(2.))
        .children(small.map(|s| div().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(s))))
        .child(h_flex().gap(px(10.)).items_baseline().child(div().text_size(px(34.)).line_height(px(40.)).font_weight(FontWeight::SEMIBOLD).text_color(if accent { theme.primary } else { theme.foreground }).child(words(big))).children(beside.map(|b| {
            // Han and kana stand on a line under the one digits and Latin
            // letters stand on: lifted by that much, their foot is the
            // number's.
            let lifted = b.chars().any(|c| ('\u{3000}'..='\u{9fff}').contains(&c) || ('\u{ac00}'..='\u{d7af}').contains(&c));
            div().text_size(px(14.)).text_color(theme.muted_foreground).when(lifted, |d| d.relative().top(px(-CJK_LIFT))).child(words(b))
        })))
        .children(under.map(|u| div().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(u))))
        .into_any_element()
}

/// A year's sums, made once a change: its events by month, and its
/// festivals and terms.
pub(crate) struct YearSums {
    year: i32,
    events: [u32; 12],
    marks: Vec<(Day, String)>,
}

/// A bar of the panel's chart.
struct Bar {
    label: String,
    value: f32,
    tip: String,
    chosen: bool,
    today: bool,
    /// The day a press goes to, and whether to the month's page.
    to: Day,
    month: bool,
}

impl Toki {
    /// The week summed: its events and how long they take, a bar for each
    /// day's hours, its festivals and terms, and its reminders.
    pub(crate) fn week_sections(&mut self, first: Day, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let days: Vec<Day> = (0..7).map(|n| first.plus(n)).collect();
        let mut seen: HashSet<String> = HashSet::new();
        let mut busy_total = 0.;
        let mut bars = Vec::new();
        let mut reminders: Vec<(Owned, Day)> = Vec::new();
        for day in &days {
            let (timed, untimed) = self.day_split(*day);
            let spans: Vec<(f32, f32)> = timed.iter().filter(|o| matches!(o, Owned::Event(_))).map(|o| span_on(o, *day)).collect();
            let busy = busy_minutes(&spans);
            busy_total += busy;
            for o in timed.into_iter().chain(untimed) {
                match &o {
                    Owned::Event(e) => {
                        seen.insert(event_key(e));
                    }
                    Owned::Reminder(_) => reminders.push((o, *day)),
                }
            }
            bars.push(Bar {
                label: day_text(Shape::WeekdayShort, *day),
                value: busy,
                tip: if busy > 0. { crate::sys::lasting_text(f64::from(busy) * 60.).unwrap_or_default() } else { "0".into() },
                chosen: *day == self.main.day,
                today: *day == self.today,
                to: *day,
                month: false,
            });
        }
        let busy_text = if busy_total > 0. { crate::sys::lasting_text(f64::from(busy_total) * 60.).unwrap_or_default() } else { "0".into() };
        let marks: Vec<(Day, String)> = days.iter().filter_map(|d| self.day_word(*d).filter(|(_, marked)| *marked).map(|(w, _)| (*d, w))).collect();
        let mark_rows = self.mark_rows(marks, cx);
        let reminder_chips: Vec<AnyElement> = reminders.into_iter().map(|(o, day)| self.render_chip(o, day, cx)).collect();
        let mut out = vec![tiles(&theme, seen.len().to_string(), busy_text), self.bars("week", bars, cx)];
        out.extend(listed(&theme, t("Festivals"), mark_rows));
        out.extend(listed(&theme, t("Reminders"), reminder_chips));
        out
    }

    /// The year summed: its events and how long they take, a bar for each
    /// month's events, and its festivals and terms from today on.
    pub(crate) fn year_sections(&mut self, year: i32, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        if self.main.year_sums.as_ref().is_none_or(|s| s.year != year) {
            let mut events = [0u32; 12];
            for e in &self.events {
                if e.from.day.year == year {
                    events[usize::from(e.from.day.month - 1)] += 1;
                }
            }
            let mut marks = Vec::new();
            let mut d = Day::new(year, 1, 1);
            while d.year == year {
                if let Some((w, true)) = self.day_word(d) {
                    marks.push((d, w));
                }
                d = d.plus(1);
            }
            self.main.year_sums = Some(YearSums { year, events, marks });
        }
        let Some(sums) = self.main.year_sums.as_ref() else { return Vec::new() };
        let chosen = self.main.day;
        let today = self.today;
        let bars: Vec<Bar> = (0..12u8)
            .map(|m| Bar {
                label: (m + 1).to_string(),
                value: sums.events[usize::from(m)] as f32,
                tip: day_text(Shape::Month, Day::new(year, m + 1, 1)) + " · " + &tf("{n} events", &[("n", &sums.events[usize::from(m)])]),
                chosen: chosen.month == m + 1,
                today: today.year == year && today.month == m + 1,
                to: if today.year == year && today.month == m + 1 { today } else { Day::new(year, m + 1, 1) },
                month: true,
            })
            .collect();
        let from = if today.year == year { today } else { Day::new(year, 1, 1) };
        let marks: Vec<(Day, String)> = sums.marks.iter().filter(|(d, _)| *d >= from).take(YEAR_MARKS).cloned().collect();
        let mark_rows = self.mark_rows(marks, cx);
        // Named, so its numbers are read as what they are.
        let mut out = vec![v_flex().gap(px(6.)).child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(words(t("Events by month")))).child(self.bars("year", bars, cx)).into_any_element()];
        out.extend(listed(&theme, t("Festivals"), mark_rows));
        out
    }

    /// The bars: each as tall as its share of the most, its name under it;
    /// the one chosen in the accent. A press goes to its day or month.
    fn bars(&mut self, id: &'static str, bars: Vec<Bar>, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let most = bars.iter().map(|b| b.value).fold(0., f32::max);
        const TALL: f32 = 64.;
        let cols: Vec<AnyElement> = bars
            .into_iter()
            .enumerate()
            .map(|(ix, b)| {
                let key = format!("main-bar-{id}-{ix}");
                let h = if most > 0. { (b.value / most * TALL).max(3.) } else { 3. };
                let ink = if b.chosen { theme.primary } else { mix(theme.foreground.opacity(0.16), theme.foreground.opacity(0.28), lit(&key).0) };
                let (to, month, words_tip) = (b.to, b.month, b.tip.clone());
                v_flex()
                    .id(ElementId::Name(key.clone().into()))
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .gap(px(5.))
                    .items_center()
                    .cursor_pointer()
                    .child(hover_layer(key))
                    .managed_tooltip(move |window, cx| tip(words_tip.clone(), window, cx))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.main_choose(to, cx);
                        if month {
                            this.main_show("month", cx);
                        }
                    }))
                    .child(div().h(px(TALL)).w_full().flex().items_end().justify_center().child(div().w(relative(0.62)).h(px(h)).rounded(px(3.)).bg(ink)))
                    .child(div().w_full().text_center().truncate().text_size(px(11.)).text_color(if b.today { theme.primary } else { theme.muted_foreground }).when(b.today, |d| d.font_weight(FontWeight::SEMIBOLD)).child(words(b.label)))
                    .into_any_element()
            })
            .collect();
        h_flex().gap(px(2.)).items_end().children(cols).into_any_element()
    }

    /// The festivals and terms, a line each: the date, the weekday, and
    /// the day's word; a press chooses the day.
    fn mark_rows(&mut self, marks: Vec<(Day, String)>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        marks
            .into_iter()
            .map(|(day, word)| {
                let key = format!("main-mark-{}", day.number());
                h_flex()
                    .id(ElementId::Name(key.clone().into()))
                    .relative()
                    .h(px(28.))
                    .mx(px(-6.))
                    .px(px(6.))
                    .gap(px(10.))
                    .items_center()
                    .rounded(px(6.))
                    .cursor_pointer()
                    .bg(theme.foreground.opacity(0.05 * lit(&key).0))
                    .child(hover_layer(key))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.main_choose(day, cx);
                    }))
                    .child(div().w(px(64.)).flex_shrink_0().truncate().text_size(px(13.)).child(words(day_text(Shape::Short, day))))
                    .child(div().w(px(40.)).flex_shrink_0().truncate().text_size(px(12.)).text_color(theme.muted_foreground).child(words(day_text(Shape::WeekdayShort, day))))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(13.)).text_color(if day == self.today { theme.primary } else { theme.foreground }).child(words(word)))
                    .into_any_element()
            })
            .collect()
    }
}
