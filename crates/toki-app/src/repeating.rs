//! How an event or a reminder repeats, said in words and asked for: the card
//! that Custom… opens at the foot of the editor's repeats. Every so many
//! days, weeks, months or years; for weeks, which days; for months, by the
//! date or by its weekday's place; and where it ends.
//!
//! The card is one height whatever is chosen in it: where a unit asks
//! nothing more, that line says what has been chosen.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use toki_core::agenda::{Every, Group, Moment};
use toki_core::day::Day;
use toki_core::ics::{Clock, End, Rule, When};

use crate::card::group_name;
use crate::detail::Detail;
use crate::edit::{Draft, Field};
use crate::fonts::words;
use crate::i18n::{t, tf};
use crate::sys::{day_text, Shape};
use crate::widgets::{anchor, choice_pill, hover_layer, lit, mix, swallow_click, tip, Press};

/// The card, as wide as what the editor holds.
const CARD_W: f32 = 312.;
pub(crate) const CARD_H: f32 = 190.;
const ROW_H: f32 = 30.;
/// How many times it goes on for until another number is typed.
const TIMES: u32 = 10;

/// Where it ends, as the card asks.
#[derive(Clone, Copy, PartialEq)]
enum Ends {
    Never,
    On,
    After,
}

#[derive(Clone)]
pub(crate) struct Repeating {
    every: Every,
    amount: Entity<InputState>,
    /// The weekdays of a week, Sunday 0.
    days: Vec<u8>,
    /// By its weekday's place in the month, and not by the date.
    by_place: bool,
    ends: Ends,
    pub(crate) until: Day,
    times: Entity<InputState>,
    /// The day it begins on.
    start: Day,
    pub(crate) stand: crate::menu::Stand,
    pub(crate) born: Rc<Cell<Option<Instant>>>,
}

/// A repeat in words, whole: how often, on which days, and to when.
pub(crate) fn rule_name(rule: Option<&Rule>) -> String {
    let Some(r) = rule else { return t("Never").into() };
    let (every, n) = r.often();
    let mut parts = vec![group_name(Group::Each(every, n))];
    match (r.every, &r.days[..]) {
        (_, []) => {}
        (Every::Month, [(nth, day)]) if *nth != 0 => parts.push(place_name(*nth, *day)),
        _ => {
            let days: Vec<u8> = r.days.iter().map(|d| d.1).collect();
            parts.push(days_name(&days));
        }
    }
    if let (Every::Month, false) = (r.every, r.month_days.is_empty()) {
        parts.extend(r.month_days.iter().filter(|d| **d > 0).map(|d| tf("Day {n}", &[("n", d)])));
    }
    parts.extend(end_name(r));
    parts.join(" · ")
}

/// Where a repeat ends, in words.
pub(crate) fn end_name(r: &Rule) -> Option<String> {
    Some(match r.end.as_ref()? {
        End::After(n) => tf("{n} times", &[("n", n)]),
        End::Until(w) => tf("until {day}", &[("day", &day_text(Shape::ShortYear, w.at.day))]),
    })
}

/// Weekdays by their short names, from the week's first; the five that are
/// worked by one name.
fn days_name(days: &[u8]) -> String {
    let mut days: Vec<u8> = days.to_vec();
    days.sort_by_key(|d| (d + 6) % 7);
    days.dedup();
    if days == [1, 2, 3, 4, 5] {
        return t("Weekdays").into();
    }
    days.into_iter().map(|d| day_text(Shape::WeekdayShort, a_day_of(d))).collect::<Vec<_>>().join(", ")
}

/// A day that is that weekday: January 4, 1970 was a Sunday.
fn a_day_of(weekday: u8) -> Day {
    Day::from_number(3 + i32::from(weekday))
}

/// "Second Tuesday", "Last Friday".
fn place_name(nth: i8, weekday: u8) -> String {
    let day = day_text(Shape::Weekday, a_day_of(weekday));
    match nth {
        1 => tf("First {day}", &[("day", &day)]),
        2 => tf("Second {day}", &[("day", &day)]),
        3 => tf("Third {day}", &[("day", &day)]),
        4 => tf("Fourth {day}", &[("day", &day)]),
        _ => tf("Last {day}", &[("day", &day)]),
    }
}

impl Repeating {
    /// The rule asked for.
    fn rule(&self, cx: &App) -> Rule {
        let n = |i: &Entity<InputState>, or: u32| i.read(cx).value().parse::<u32>().ok().filter(|n| *n > 0).unwrap_or(or);
        let mut r = Rule::plain(self.every, n(&self.amount, 1));
        match self.every {
            // Its own weekday alone goes without saying.
            Every::Week if self.days != [self.start.weekday()] => {
                let mut days = self.days.clone();
                days.sort_by_key(|d| (d + 6) % 7);
                r.days = days.into_iter().map(|d| (0, d)).collect();
            }
            Every::Month if self.by_place => r.days = vec![Rule::place_in_month(self.start)],
            _ => {}
        }
        r.end = match self.ends {
            Ends::Never => None,
            Ends::On => Some(End::Until(When { at: Moment { day: self.until, minute: 0 }, clock: Clock::Floating, whole_day: true })),
            Ends::After => Some(End::After(n(&self.times, TIMES))),
        };
        r
    }

    /// The day it begins on once it is set: the first of the days chosen,
    /// where its own is not among them.
    fn begins(&self) -> Day {
        if self.every != Every::Week || self.days.contains(&self.start.weekday()) {
            return self.start;
        }
        (0..7).map(|n| self.start.plus(n)).find(|d| self.days.contains(&d.weekday())).unwrap_or(self.start)
    }

    /// A day it can end on: its first or one after it.
    pub(crate) fn not_before(&self, day: Day) -> Day {
        day.max(self.start)
    }

    pub(crate) fn fields(&self) -> Vec<Entity<InputState>> {
        std::iter::once(self.amount.clone()).chain((self.ends == Ends::After).then(|| self.times.clone())).collect()
    }
}

impl Detail {
    /// Custom… chosen among the repeats: the card, over the mark it sets.
    pub(crate) fn open_repeating(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let window_h = self.placed_h();
        let Some(e) = self.editor.as_ref() else { return };
        let (rule, start) = match &e.draft {
            Draft::Event(d) => (d.repeat.clone(), d.from.day),
            Draft::Reminder(d) => (d.repeat.clone(), d.due.map_or(crate::sys::moment(crate::sys::now()).day, |d| d.on())),
        };
        let Some(b) = e.anchors.borrow().get("repeat").copied() else { return };
        let rule = rule.unwrap_or_else(|| Rule::plain(Every::Week, 1));
        let number = |n: u32, window: &mut Window, cx: &mut Context<Self>| {
            let input = cx.new(|cx| InputState::new(window, cx).validate(|t, _| t.len() <= 3 && t.chars().all(|c| c.is_ascii_digit())).default_value(n.to_string()));
            cx.subscribe_in(&input, window, |this: &mut Detail, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::PressEnter { .. } => this.repeating_done(window, cx),
                InputEvent::Change => cx.notify(),
                _ => {}
            })
            .detach();
            input
        };
        let (every, n) = rule.often();
        let amount = number(n, window, cx);
        let times = number(match rule.end { Some(End::After(n)) => n, _ => TIMES }, window, cx);
        let days = rule.weekdays().filter(|d| !d.is_empty()).unwrap_or_else(|| vec![start.weekday()]);
        // Under the marks where the card has room, else over them; its edges
        // are the editor's.
        let above = CARD_H > window_h - 8. - f32::from(b.bottom()) - 4.;
        let left = px(crate::detail::PAD) + self.card_left();
        let made = Repeating {
            every,
            amount: amount.clone(),
            days,
            by_place: every == Every::Month && rule.days.iter().any(|d| d.0 != 0),
            ends: match rule.end { None => Ends::Never, Some(End::Until(_)) => Ends::On, Some(End::After(_)) => Ends::After },
            until: match &rule.end { Some(End::Until(w)) => w.at.day.max(start), _ => start.plus_months(3) },
            times,
            start,
            stand: crate::menu::Stand::by(b, left, above).staying(),
            born: Rc::default(),
        };
        let focus = amount.read(cx).focus_handle(cx);
        if let Some(e) = self.editor.as_mut() {
            e.menus.close(cx);
            e.repeating = Some(made);
        }
        window.focus(&focus, cx);
        amount.update(cx, |s, cx| s.select_all(window, cx));
        cx.notify();
    }

    pub(crate) fn shut_repeating(&mut self, cx: &mut Context<Self>) {
        self.shut_days(cx);
        let Some(e) = self.editor.as_mut() else { return };
        if let Some(r) = e.repeating.take() {
            e.repeating_gone = Some((r, Instant::now()));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(crate::widgets::MENU_OUT + Duration::from_millis(20)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
        cx.notify();
    }

    /// The card's repeat set, and what repeats begun on the first of its
    /// days.
    pub(crate) fn repeating_done(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        let Some(r) = self.editor.as_ref().and_then(|e| e.repeating.clone()) else { return };
        let (rule, first) = (r.rule(cx), r.begins());
        self.shut_repeating(cx);
        let Some(e) = self.editor.as_mut() else { return };
        match &mut e.draft {
            Draft::Event(d) => {
                if first != d.from.day {
                    d.move_start(Moment { day: first, ..d.from });
                }
                d.repeat = Some(rule);
                d.skips.clear();
            }
            Draft::Reminder(d) => {
                d.set_day(Some(first));
                d.repeat = Some(rule);
            }
        }
        // Another rule is every time's after this one.
        e.future = e.future || e.target.repeats();
        cx.notify();
    }

    fn ask_repeating(&mut self, change: impl FnOnce(&mut Repeating), cx: &mut Context<Self>) {
        if let Some(r) = self.editor.as_mut().and_then(|e| e.repeating.as_mut()) {
            change(r);
            cx.notify();
        }
    }

    pub(crate) fn repeating_card(&mut self, r: &Repeating, live: bool, week_start: u8, cx: &mut Context<Self>) -> Div {
        let theme = cx.theme().clone();
        let anchors = self.editor.as_ref().map(|e| e.anchors.clone()).unwrap_or_default();
        let quiet = |s: &str| div().flex_shrink_0().text_size(px(13.)).text_color(theme.muted_foreground).child(words(s.to_string()));
        let field = |input: &Entity<InputState>| div().w(px(42.)).h(px(28.)).flex_shrink_0().flex().items_center().justify_center().rounded(px(8.)).bg(gpui_component::input::ground(&theme)).child(Input::new(input).appearance(false).bordered(false).px_0().w(px(36.)).h(px(26.)).text_size(px(14.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).text_align(TextAlign::Center));
        let unit = match r.every { Every::Day => "days", Every::Week => "weeks", Every::Month => "months", Every::Year => "years" };
        let units = self.motion.segmented("repeat-unit", vec![("days", "", t("Days").into()), ("weeks", "", t("Weeks").into()), ("months", "", t("Months").into()), ("years", "", t("Years").into())], unit, true, Rc::new(|this: &mut Detail, key, _, cx| {
            this.ask_repeating(|r| r.every = match key { "days" => Every::Day, "months" => Every::Month, "years" => Every::Year, _ => Every::Week }, cx);
        }), cx);
        let often = h_flex().h(px(ROW_H)).gap(px(8.)).items_center().child(quiet(t("Every"))).child(field(&r.amount)).child(div().flex_1().min_w_0().child(units));
        // What the unit asks: its days for a week, which day for a month;
        // for the others, what is chosen, said.
        let on: AnyElement = match r.every {
            Every::Week => {
                let letters = crate::sys::weekday_letters();
                h_flex()
                    .h(px(ROW_H))
                    .justify_between()
                    .items_center()
                    .children((0..7u8).map(|n| {
                        let day = (n + week_start) % 7;
                        let on = r.days.contains(&day);
                        let key = format!("detail-repeat-day-{day}");
                        let there = crate::widgets::chosen(&key, on);
                        let name = day_text(Shape::Weekday, a_day_of(day));
                        div()
                            .id(("repeat-day", usize::from(day)))
                            .relative()
                            .size(px(ROW_H))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded_full()
                            .cursor_pointer()
                            .bg(mix(theme.foreground.opacity(0.06 + 0.06 * lit(&key)), theme.primary, there))
                            .text_size(px(12.5))
                            .text_color(mix(theme.foreground, theme.primary_foreground, there))
                            .child(hover_layer(key))
                            .child(words(letters.get(usize::from(day)).cloned().unwrap_or_default()))
                            .when(live, |d| {
                                d.managed_tooltip(move |window, cx| tip(name.clone(), window, cx)).on_click(cx.listener(move |this, _, window, cx| {
                                    swallow_click(window, cx);
                                    // One stays chosen: a week with none is no repeat.
                                    this.ask_repeating(|r| if !r.days.contains(&day) { r.days.push(day) } else if r.days.len() > 1 { r.days.retain(|d| *d != day) }, cx);
                                }))
                            })
                    }))
                    .into_any_element()
            }
            Every::Month => {
                let (nth, weekday) = Rule::place_in_month(r.start);
                div()
                    .h(px(ROW_H))
                    .flex()
                    .items_center()
                    .child(self.motion.segmented("repeat-month", vec![("date", "", tf("Day {n}", &[("n", &r.start.day)]).into()), ("place", "", place_name(nth, weekday).into())], if r.by_place { "place" } else { "date" }, true, Rc::new(|this: &mut Detail, key, _, cx| this.ask_repeating(|r| r.by_place = key == "place", cx)), cx))
                    .into_any_element()
            }
            every => {
                let n = r.amount.read(cx).value().parse().unwrap_or(1).max(1);
                let said = if every == Every::Year { format!("{} · {}", group_name(Group::Each(every, n)), day_text(Shape::Short, r.start)) } else { group_name(Group::Each(every, n)) };
                h_flex().h(px(ROW_H)).items_center().child(quiet(&said)).into_any_element()
            }
        };
        let ends = match r.ends { Ends::Never => "never", Ends::On => "on", Ends::After => "after" };
        let kinds = self.motion.segmented("repeat-ends", vec![("never", "", t("Never").into()), ("on", "", t("On|date").into()), ("after", "", t("After").into())], ends, true, Rc::new(|this: &mut Detail, key, window, cx| {
            this.shut_days(cx);
            this.ask_repeating(|r| r.ends = match key { "on" => Ends::On, "after" => Ends::After, _ => Ends::Never }, cx);
            if key == "after" {
                if let Some(times) = this.editor.as_ref().and_then(|e| e.repeating.as_ref()).map(|r| r.times.clone()) {
                    let focus = times.read(cx).focus_handle(cx);
                    window.focus(&focus, cx);
                    times.update(cx, |s, cx| s.select_all(window, cx));
                }
            }
        }), cx);
        // The room for a day or a number is there in every state.
        let to = div().w(px(106.)).h(px(28.)).flex_shrink_0().map(|d| match r.ends {
            Ends::Never => d,
            Ends::After => d.flex().items_center().gap(px(6.)).child(field(&r.times)).child(div().min_w_0().truncate().text_size(px(12.5)).text_color(theme.muted_foreground).child(words(t("times")))),
            Ends::On => {
                let key = "detail-until-day";
                d.child(
                    h_flex()
                        .id("until-day")
                        .relative()
                        .size_full()
                        .px(px(7.))
                        .gap(px(3.))
                        .items_center()
                        .justify_between()
                        .rounded(px(8.))
                        .cursor_pointer()
                        .bg(theme.foreground.opacity(0.07 + 0.05 * lit(key)))
                        .text_size(px(12.5))
                        .child(anchor(&anchors, "until-day"))
                        .child(hover_layer(key))
                        .child(div().min_w_0().truncate().child(words(day_text(Shape::ShortYear, r.until))))
                        .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(11.)).text_color(theme.muted_foreground))
                        .when(live, |d| d.on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.drop_days(Field::Until, cx);
                        }))),
                )
            }
        });
        let ends = h_flex().h(px(ROW_H)).gap(px(7.)).items_center().child(quiet(t("Ends"))).child(div().flex_1().min_w_0().child(kinds)).child(to);
        let foot = h_flex()
            .justify_end()
            .gap(px(8.))
            .child(choice_pill("repeat-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, &theme).when(live, |p| p.on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.shut_repeating(cx);
            }))))
            .child(choice_pill("repeat-done", "icons/check.svg", t("Done"), Press::Primary, false, &theme).when(live, |p| p.on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.repeating_done(window, cx);
            }))));
        v_flex().w(px(CARD_W)).p(px(12.)).gap(px(12.)).child(often).child(on).child(ends).child(foot)
    }

    /// For a script: the card filled as a person fills it, a part a step
    /// (`custom=every:2,unit:weeks,day:1,day:3,place,on:2027-03-01,after:6`).
    pub(crate) fn probe_repeating(&mut self, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        for part in value.split(',') {
            let (what, to) = part.split_once(':').unwrap_or((part, ""));
            let Some(r) = self.editor.as_mut().and_then(|e| e.repeating.as_mut()) else { return };
            let n: u8 = to.parse().unwrap_or(1);
            match what {
                "unit" => r.every = match to { "days" => Every::Day, "months" => Every::Month, "years" => Every::Year, _ => Every::Week },
                "day" if r.days.contains(&n) => r.days.retain(|d| *d != n),
                "day" => r.days.push(n),
                "place" => r.by_place = true,
                "on" => {
                    r.ends = Ends::On;
                    let p: Vec<i32> = to.split('-').filter_map(|p| p.parse().ok()).collect();
                    if let [y, m, d] = p[..] {
                        r.until = Day::new(y, m as u8, d as u8);
                    }
                }
                "every" | "after" => {
                    if what == "after" {
                        r.ends = Ends::After;
                    }
                    let (input, to) = (if what == "after" { r.times.clone() } else { r.amount.clone() }, to.to_string());
                    input.update(cx, |s, cx| s.set_value(to, window, cx));
                }
                "done" => return self.repeating_done(window, cx),
                _ => {}
            }
        }
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::{rule_name, Every, Rule};
    use toki_core::ics::End;

    #[test]
    fn a_repeat_is_said_whole() {
        assert_eq!(rule_name(None), "Never");
        assert_eq!(rule_name(Some(&Rule::plain(Every::Week, 1))), "Weekly");
        let r = Rule { days: (1..=5).map(|d| (0, d)).collect(), end: Some(End::After(6)), ..Rule::plain(Every::Week, 2) };
        assert_eq!(rule_name(Some(&r)), "Every 2 weeks · Weekdays · 6 times");
        // A weekday's name is the system's, which is asked on a Mac alone.
        #[cfg(target_os = "macos")]
        assert_eq!(rule_name(Some(&Rule { days: vec![(-1, 5)], ..Rule::plain(Every::Month, 1) })), "Monthly · Last Friday");
    }
}
