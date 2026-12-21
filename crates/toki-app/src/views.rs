//! The main window's pages of days (`shell.rs`): the month, each day a
//! square with what is on it, and the week and the day, the hours down the
//! page and each event where its time is.
//!
//! A press on a thing opens its details beside it, two open its editor, and
//! a right click its menu, as on the menu bar's card. A press on a day
//! chooses it; two make an event on it, at the hour pressed in the hours.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use toki_core::agenda::{on_day, Event, Item};
use toki_core::almanac::{festivals, solar_term, Lunar};
use toki_core::day::{grid, month_from, Day};

use crate::card::{line, marked_title, named, seen};
use crate::fonts::words;
use crate::i18n::{t, tf};
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{almanac_text, color, event_key, row_key, Toki};
use crate::widgets::{hover_layer, lit, next_frame, swallow_click, PAGE_IN};

/// A thing in a month's square.
const CHIP_H: f32 = 19.;
/// A day's head in a month's square.
const SQUARE_HEAD: f32 = 26.;
/// An hour of the week and the day.
pub(crate) const HOUR_H: f32 = 48.;
/// The column the hours are named in.
const GUTTER: f32 = 58.;
/// The least an event stands tall in the hours, in minutes.
const LEAST_MIN: f32 = 22.;

impl Toki {
    /// The word under a day: its festival, else its solar term, else its
    /// lunar day; none with the lunar dates off.
    pub(crate) fn day_word(&self, day: Day) -> Option<(String, bool)> {
        if !self.lunar() {
            return None;
        }
        if let Some(f) = festivals(day).first() {
            return Some((almanac_text(f), true));
        }
        if let Some(s) = solar_term(day) {
            return Some((almanac_text(s), true));
        }
        Lunar::of(day).map(|l| (almanac_text(&l.short()), false))
    }

    /// How far the page has slid in since it turned, and which way.
    fn turning(&self) -> (f32, f32, bool) {
        match self.main.turned {
            Some((at, way)) => {
                let run = (at.elapsed().as_secs_f32() / PAGE_IN.as_secs_f32()).min(1.);
                (ease_out_quint()(run), way, run < 1.)
            }
            None => (1., 0., false),
        }
    }

    /// The events read again where a day is past what was read.
    pub(crate) fn read_around(&mut self, day: Day, cx: &mut Context<Self>) {
        let (first, last) = (month_from(day, 0).plus(-7), month_from(day, 1).plus(7));
        if self.read.is_none_or(|(from, to)| first < from || last >= to) {
            self.read(false, cx);
        }
    }

    // -- the month -----------------------------------------------------------------------

    pub(crate) fn render_month_page(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let month = month_from(self.main.day, 0);
        let week_start = self.week_start();
        let days = grid(month, week_start);
        let weeks = days.len() / 7;
        // How many things a square has room for, from how tall the grid was.
        let grid_h = f32::from(self.main.grid.get().size.height);
        let square_h = if grid_h > 0. { grid_h / weeks as f32 } else { 110. };
        let room = (((square_h - SQUARE_HEAD - 4.) / CHIP_H).floor() as usize).max(1);
        let names = h_flex().h(px(30.)).flex_shrink_0().border_b_1().border_color(line(&theme)).children(days.iter().take(7).map(|d| div().flex_1().px(px(10.)).flex().items_center().text_size(px(12.)).text_color(theme.muted_foreground).child(words(day_text(Shape::WeekdayShort, *d)))));
        let (t_page, way, moving) = self.turning();
        let rows: Vec<AnyElement> = days
            .chunks(7)
            .map(|row| {
                let squares: Vec<AnyElement> = row.iter().enumerate().map(|(c, day)| self.render_square(*day, month, room, c > 0, cx)).collect();
                h_flex().flex_1().min_h_0().border_b_1().border_color(line(&theme)).children(squares).into_any_element()
            })
            .collect();
        let measured = self.main.grid.clone();
        let entity = cx.entity().downgrade();
        let grid = v_flex()
            .flex_1()
            .min_h_0()
            .relative()
            .child(
                canvas(
                    move |b, _, cx| {
                        if measured.replace(b).size != b.size {
                            let _ = entity.update(cx, |_, cx| cx.notify());
                        }
                    },
                    |_, _, _, _| (),
                )
                .absolute()
                .inset_0(),
            )
            .child(v_flex().size_full().relative().top(px(way * 14. * (1. - t_page))).opacity(t_page).children(rows).when(moving, |d| d.child(next_frame())));
        v_flex().size_full().child(names).child(grid).into_any_element()
    }

    /// A day's square: its number and its word, and what is on it, as many
    /// as there is room for and how many more.
    fn render_square(&mut self, day: Day, month: Day, room: usize, after: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (today, chosen, inside) = (day == self.today, day == self.main.day, day.month == month.month);
        let items: Vec<Item> = on_day(&self.events, &self.reminders, day);
        let (shown, more) = if items.len() > room { (room.saturating_sub(1), items.len() - room.saturating_sub(1)) } else { (items.len(), 0) };
        let owned: Vec<Owned> = items.iter().take(shown).map(|i| match i {
            Item::Event(e) => Owned::Event((*e).clone()),
            Item::Reminder(r) => Owned::Reminder((*r).clone()),
        }).collect();
        let chips: Vec<AnyElement> = owned.into_iter().map(|o| self.render_chip(o, day, cx)).collect();
        let word = self.day_word(day);
        let key = format!("main-square-{}", day.number());
        let place = format!("main:day-{}", day.number());
        let places = self.main.places.clone();
        let number = div()
            .size(px(22.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(px(12.5))
            .when(today, |d| d.bg(theme.primary).text_color(theme.primary_foreground).font_weight(FontWeight::SEMIBOLD))
            .when(chosen && !today, |d| d.bg(theme.foreground.opacity(0.1)).font_weight(FontWeight::SEMIBOLD))
            .child(day.day.to_string());
        let head = h_flex()
            .h(px(SQUARE_HEAD))
            .px(px(6.))
            .gap(px(6.))
            .items_center()
            .child(number)
            .children(word.map(|(w, marked)| div().flex_1().min_w_0().truncate().text_size(px(11.)).text_color(if marked { theme.primary } else { theme.muted_foreground }).child(words(w))));
        let ground = theme.primary.opacity(if chosen { 0.06 } else { 0. }).blend(theme.foreground.opacity(0.03 * lit(&key).0));
        div()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .when(after, |d| d.border_l_1().border_color(line(&theme)))
            .bg(ground)
            .child(hover_layer(key))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(place, b); }, |_, _, _, _| ()).absolute().inset_0())
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                this.main_choose(day, cx);
                if e.click_count() == 2 && this.writable(false) {
                    this.main_new(false, Some(day), cx);
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.main_choose(day, cx);
                this.menu_place = Some(format!("main:day-{}", day.number()));
                this.day_menu(day, e.position, cx);
                if let Some(m) = this.menus.open.as_mut() {
                    m.what = "main";
                }
            }))
            .child(
                v_flex()
                    .size_full()
                    .when(!inside, |d| d.opacity(0.45))
                    .child(head)
                    .child(v_flex().px(px(4.)).gap(px(1.)).children(chips))
                    .when(more > 0, |d| {
                        d.child(
                            div()
                                .px(px(8.))
                                .text_size(px(11.))
                                .text_color(theme.muted_foreground)
                                .child(tf("{n} more", &[("n", &more)])),
                        )
                    }),
            )
            .into_any_element()
    }

    /// A thing in a month's square: an event all day on a plate of its
    /// color, one with a time after a dot, a reminder after its ring.
    fn render_chip(&mut self, thing: Owned, day: Day, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (key, source, title, time, all_day, reminder, struck) = match &thing {
            Owned::Event(e) => (event_key(e), e.source.clone(), named(e.title.clone()), e.hours_on(day).0, e.all_day || e.hours_on(day).0.is_none(), false, e.canceled),
            Owned::Reminder(r) => (row_key(r), r.source.clone(), marked_title(r), r.due.and_then(|d| d.minute()), false, true, r.done),
        };
        let ink = self.source(&source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let place = format!("main:chip-{key}-{}", day.number());
        let hover = format!("main-chip-{place}");
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let lit_by = lit(&hover).0.max(if open { 1. } else { 0. });
        let dark = theme.mode.is_dark();
        let ground = if all_day { ink.opacity(if dark { 0.24 } else { 0.16 } + 0.08 * lit_by) } else { theme.foreground.opacity(0.06 * lit_by) };
        let mark = if reminder {
            div().size(px(9.)).flex_shrink_0().rounded_full().border_1().border_color(ink).when(struck, |d| d.bg(ink)).into_any_element()
        } else if all_day {
            div().w(px(3.)).h(px(11.)).flex_shrink_0().rounded_full().bg(ink).into_any_element()
        } else {
            div().size(px(7.)).flex_shrink_0().rounded_full().bg(ink).into_any_element()
        };
        let (places, at, pressed, anchor, menu_key, menu_place) = (self.main.places.clone(), place.clone(), key.clone(), place.clone(), key.clone(), place.clone());
        h_flex()
            .id(ElementId::Name(place.clone().into()))
            .relative()
            .h(px(CHIP_H - 1.))
            .px(px(5.))
            .gap(px(5.))
            .items_center()
            .rounded(px(4.))
            .bg(ground)
            .cursor_pointer()
            .text_size(px(11.5))
            .child(hover_layer(hover))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(at, b); }, |_, _, _, _| ()).absolute().inset_0())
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
                this.menu_place = Some(menu_place.clone());
                this.row_menu(menu_key.clone(), e.position, cx);
                if let Some(m) = this.menus.open.as_mut() {
                    m.what = "main";
                }
            }))
            .child(mark)
            .children(time.filter(|_| !all_day).map(|m| div().flex_shrink_0().text_color(theme.muted_foreground).child(words(time_text(m)))))
            .child(div().flex_1().min_w_0().truncate().when(struck, |d| d.line_through().opacity(0.55)).child(words(title)))
            .into_any_element()
    }

    // -- the hours -------------------------------------------------------------------------

    /// The week (`days` 7) or the day (1): a head with each day, a band
    /// with what lasts all day, and the hours, each event where its time
    /// is and as long, the ones at the same time side by side.
    pub(crate) fn render_hours(&mut self, days: usize, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let d = self.main.day;
        let first = if days == 7 { d.plus(-i32::from((d.weekday() + 7 - self.week_start()) % 7)) } else { d };
        let shown: Vec<Day> = (0..days as i32).map(|n| first.plus(n)).collect();
        // The morning in view the first time.
        if !self.main.hours_set {
            self.main.hours_set = true;
            self.main.hours_scroll.set_offset(point(px(0.), px(-(7.5 * HOUR_H))));
        }
        let head = h_flex().flex_shrink_0().border_b_1().border_color(line(&theme)).child(div().w(px(GUTTER)).flex_shrink_0()).children(shown.iter().enumerate().map(|(n, day)| {
            let day = *day;
            let (today, chosen) = (day == self.today, day == self.main.day && days > 1);
            let word = self.day_word(day);
            let key = format!("main-dayhead-{}", day.number());
            v_flex()
                .id(ElementId::Name(key.clone().into()))
                .relative()
                .flex_1()
                .min_w_0()
                .py(px(6.))
                .items_center()
                .cursor_pointer()
                .when(n > 0, |d| d.border_l_1().border_color(line(&theme)))
                .bg(theme.foreground.opacity(0.03 * lit(&key).0))
                .child(hover_layer(key))
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    this.main_choose(day, cx);
                    if e.click_count() == 2 {
                        this.main_show("day", cx);
                    }
                }))
                .child(h_flex().gap(px(6.)).items_center().child(div().text_size(px(12.)).text_color(theme.muted_foreground).child(words(day_text(Shape::WeekdayShort, day)))).child(
                    div()
                        .size(px(26.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded_full()
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .when(today, |d| d.bg(theme.primary).text_color(theme.primary_foreground))
                        .when(chosen && !today, |d| d.bg(theme.foreground.opacity(0.1)))
                        .child(day.day.to_string()),
                ))
                .children(word.map(|(w, marked)| div().text_size(px(11.)).text_color(if marked { theme.primary } else { theme.muted_foreground }).child(words(w))))
        }));
        // What lasts all day and the reminders with no time, a band under
        // the head as tall as its fullest day.
        let band_items: Vec<Vec<Owned>> = shown.iter().map(|day| on_day(&self.events, &self.reminders, *day).into_iter().filter_map(|i| match i {
            Item::Event(e) if e.hours_on(*day).0.is_none() && (e.all_day || e.hours_on(*day).1.is_none()) => Some(Owned::Event(e.clone())),
            Item::Reminder(r) if r.due.and_then(|d| d.minute()).is_none() => Some(Owned::Reminder(r.clone())),
            _ => None,
        }).collect()).collect();
        let band = (band_items.iter().any(|b| !b.is_empty())).then(|| {
            let columns: Vec<AnyElement> = band_items.into_iter().zip(shown.iter()).enumerate().map(|(n, (items, day))| {
                let day = *day;
                let chips: Vec<AnyElement> = items.into_iter().map(|o| self.render_chip(o, day, cx)).collect();
                v_flex().flex_1().min_w_0().p(px(3.)).gap(px(1.)).when(n > 0, |d| d.border_l_1().border_color(line(&theme))).children(chips).into_any_element()
            }).collect();
            h_flex().flex_shrink_0().border_b_1().border_color(line(&theme)).child(div().w(px(GUTTER)).flex_shrink_0().pt(px(5.)).pr(px(8.)).text_right().text_size(px(11.)).text_color(theme.muted_foreground).child(words(t("All day")))).children(columns)
        });
        // The hours.
        let labels = v_flex().w(px(GUTTER)).flex_shrink_0().children((0..24).map(|h| div().h(px(HOUR_H)).pr(px(8.)).text_right().text_size(px(11.)).text_color(theme.muted_foreground).relative().child(div().absolute().right(px(8.)).top(px(-7.)).when(h > 0, |d| d.child(words(time_text(h * 60)))))));
        let now = crate::sys::moment(crate::sys::now());
        let columns: Vec<AnyElement> = shown.iter().enumerate().map(|(n, day)| self.render_hours_column(*day, n > 0, now, cx)).collect();
        let (t_page, way, moving) = self.turning();
        self.scrollers.name(&self.main.hours_scroll);
        let body = div()
            .id("main-hours")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.main.hours_scroll)
            .child(h_flex().relative().h(px(24. * HOUR_H + 12.)).pt(px(6.)).child(labels).child(h_flex().flex_1().h(px(24. * HOUR_H)).relative().children(columns)));
        v_flex()
            .size_full()
            .relative()
            .left(px(way * 14. * (1. - t_page)))
            .opacity(t_page)
            .when(moving, |d| d.child(next_frame()))
            .child(head)
            .children(band)
            .child(body)
            .into_any_element()
    }

    /// A day in the hours: a line at each hour, each event in its place,
    /// and now, where it is today.
    fn render_hours_column(&mut self, day: Day, after: bool, now: toki_core::agenda::Moment, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let timed: Vec<Owned> = on_day(&self.events, &self.reminders, day)
            .into_iter()
            .filter_map(|i| match i {
                Item::Event(e) if !e.all_day && (e.hours_on(day).0.is_some() || e.hours_on(day).1.is_some()) => Some(Owned::Event(e.clone())),
                Item::Reminder(r) if r.due.and_then(|d| d.minute()).is_some() => Some(Owned::Reminder(r.clone())),
                _ => None,
            })
            .collect();
        // Each its minutes on the day, and the lane it takes among those it
        // meets.
        let spans: Vec<(f32, f32)> = timed
            .iter()
            .map(|o| match o {
                Owned::Event(e) => {
                    let (a, b) = e.hours_on(day);
                    let from = f32::from(a.unwrap_or(0));
                    let to = f32::from(b.unwrap_or(1440)).max(from + LEAST_MIN);
                    (from, to)
                }
                Owned::Reminder(r) => {
                    let m = f32::from(r.due.and_then(|d| d.minute()).unwrap_or(0));
                    (m, m + 30.)
                }
            })
            .collect();
        let lanes = lanes(&spans);
        let lines = (1..24).map(|h| div().absolute().left_0().right_0().top(px(h as f32 * HOUR_H)).h(px(1.)).bg(line(&theme).opacity(0.6)));
        let blocks: Vec<AnyElement> = timed.into_iter().zip(spans.iter().zip(lanes.iter())).map(|(o, (span, lane))| self.render_block(o, day, *span, *lane, cx)).collect();
        let now_line = (day == now.day).then(|| {
            let y = f32::from(now.minute) / 60. * HOUR_H;
            div().absolute().left(px(-4.)).right_0().top(px(y - 4.)).h(px(8.)).flex().items_center().child(div().size(px(8.)).rounded_full().bg(theme.danger)).child(div().flex_1().h(px(1.5)).bg(theme.danger))
        });
        let place = format!("main:col-{}", day.number());
        let places = self.main.places.clone();
        let key = place.clone();
        div()
            .id(ElementId::Name(place.clone().into()))
            .flex_1()
            .min_w_0()
            .h_full()
            .relative()
            .when(after, |d| d.border_l_1().border_color(line(&theme)))
            .when(day == self.today, |d| d.bg(theme.primary.opacity(0.03)))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(key, b); }, |_, _, _, _| ()).absolute().inset_0())
            .children(lines)
            // A press on the room chooses the day; two make an event at
            // the half hour pressed.
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.main_choose(day, cx);
                if e.click_count == 2 && this.writable(false) {
                    let top = this.main.places.borrow().get(&format!("main:col-{}", day.number())).map(|b| b.top());
                    if let Some(top) = top {
                        let minute = ((f32::from(e.position.y - top) / HOUR_H * 2.).floor() * 30.).clamp(0., 23. * 60. + 30.) as u16;
                        this.main_new_at(day, minute, e.position, cx);
                    }
                }
            }))
            .on_mouse_down(MouseButton::Right, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.main_choose(day, cx);
                this.menu_place = Some(format!("main:col-{}", day.number()));
                this.day_menu(day, e.position, cx);
                if let Some(m) = this.menus.open.as_mut() {
                    m.what = "main";
                }
            }))
            .children(blocks)
            .children(now_line)
            .into_any_element()
    }

    /// An event in the hours: a plate in its calendar's color from its
    /// start to its end, in its lane.
    fn render_block(&mut self, thing: Owned, day: Day, (from, to): (f32, f32), (lane, of): (usize, usize), cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (key, source, title, sub, reminder, struck) = match &thing {
            Owned::Event(e) => {
                let (a, b) = e.hours_on(day);
                let when = match (a, b) {
                    (Some(a), Some(b)) => format!("{} – {}", time_text(a), time_text(b)),
                    (Some(a), None) => format!("{} –", time_text(a)),
                    (None, Some(b)) => format!("– {}", time_text(b)),
                    _ => String::new(),
                };
                let sub = [Some(when), e.location.clone()].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ");
                (event_key(e), e.source.clone(), named(e.title.clone()), sub, false, e.canceled)
            }
            Owned::Reminder(r) => (row_key(r), r.source.clone(), marked_title(r), r.due.and_then(|d| d.minute()).map(time_text).unwrap_or_default(), true, r.done),
        };
        let ink = self.source(&source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let place = format!("main:block-{key}-{}", day.number());
        let hover = format!("main-block-{place}");
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let dark = theme.mode.is_dark();
        let lit_by = lit(&hover).0.max(if open { 1. } else { 0. });
        let ground = ink.opacity(if dark { 0.26 } else { 0.17 } + 0.09 * lit_by);
        let (top, height) = (from / 60. * HOUR_H, ((to - from) / 60. * HOUR_H - 2.).max(16.));
        let short = height < 34.;
        let (places, at, pressed, anchor, menu_key, menu_place) = (self.main.places.clone(), place.clone(), key.clone(), place.clone(), key.clone(), place.clone());
        div()
            .id(ElementId::Name(place.clone().into()))
            .absolute()
            .top(px(top + 1.))
            .h(px(height))
            .left(relative(lane as f32 / of as f32))
            .w(relative(1. / of as f32))
            .px(px(2.))
            .child(
                h_flex()
                    .relative()
                    .size_full()
                    .rounded(px(6.))
                    .bg(theme.background)
                    .child(
                        h_flex()
                            .id(ElementId::Name(format!("{place}-plate").into()))
                            .size_full()
                            .rounded(px(6.))
                            .bg(ground)
                            .overflow_hidden()
                            .items_start()
                            .cursor_pointer()
                            .child(hover_layer(hover))
                            .child(canvas(move |b, _, _| { places.borrow_mut().insert(at, b); }, |_, _, _, _| ()).absolute().inset_0())
                            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
                                this.menu_place = Some(menu_place.clone());
                                this.row_menu(menu_key.clone(), e.position, cx);
                                if let Some(m) = this.menus.open.as_mut() {
                                    m.what = "main";
                                }
                            }))
                            .child(div().w(px(3.)).h_full().flex_shrink_0().bg(ink))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(6.))
                                    .py(px(if short { 1. } else { 4. }))
                                    .when(reminder, |d| d.child(h_flex().gap(px(4.)).items_center().child(Icon::default().path(if struck { "icons/circle-check.svg" } else { "icons/circle.svg" }).with_size(px(11.)).text_color(ink)).child(div().flex_1().min_w_0().truncate().text_size(px(12.)).font_weight(FontWeight::MEDIUM).when(struck, |d| d.line_through()).child(words(title.clone())))))
                                    .when(!reminder, |d| d.child(div().text_size(px(12.)).line_height(px(15.)).font_weight(FontWeight::MEDIUM).when(struck, |d| d.line_through().opacity(0.55)).when(short, |d| d.truncate()).when(!short, |d| d.line_clamp(2)).child(words(title.clone()))))
                                    .when(!short && !sub.is_empty(), |d| d.child(div().text_size(px(11.)).line_height(px(14.)).text_color(theme.muted_foreground).truncate().child(words(sub.clone())))),
                            ),
                    ),
            )
            .into_any_element()
    }

    /// An event made at a time of a day, beside where it was asked for.
    pub(crate) fn main_new_at(&mut self, day: Day, minute: u16, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.main.places.borrow_mut().insert("main:at".into(), Bounds::new(at - point(px(2.), px(2.)), size(px(4.), px(4.))));
        let (calendar, _) = self.defaults.clone();
        let calendar = calendar.filter(|d| self.calendars.iter().any(|s| s.id == *d && s.writable)).or_else(|| self.calendars.iter().find(|s| s.writable).map(|s| s.id.clone())).unwrap_or_default();
        let from = toki_core::agenda::Moment { day, minute };
        let draft = toki_core::edit::EventDraft { calendar, title: String::new(), all_day: false, from, to: toki_core::edit::later(from, toki_core::edit::NEW_LENGTH), location: String::new(), notes: String::new(), repeat: None, alert: None };
        self.open_editor("main:at".into(), crate::edit::Target::NewEvent, None, crate::edit::Draft::Event(draft), cx);
    }
}

/// Each span's lane and how many lanes its cluster has: spans that meet
/// stand side by side, each in the first lane free when it starts.
fn lanes(spans: &[(f32, f32)]) -> Vec<(usize, usize)> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    order.sort_by(|a, b| spans[*a].0.total_cmp(&spans[*b].0).then(spans[*b].1.total_cmp(&spans[*a].1)));
    let mut out = vec![(0, 1); spans.len()];
    let mut cluster: Vec<usize> = Vec::new();
    let mut ends: Vec<f32> = Vec::new();
    let mut cluster_end = f32::MIN;
    let close = |cluster: &mut Vec<usize>, ends: &mut Vec<f32>, out: &mut Vec<(usize, usize)>| {
        let n = ends.len().max(1);
        for i in cluster.drain(..) {
            out[i].1 = n;
        }
        ends.clear();
    };
    for i in order {
        let (from, to) = spans[i];
        if from >= cluster_end && !cluster.is_empty() {
            close(&mut cluster, &mut ends, &mut out);
        }
        let lane = ends.iter().position(|e| *e <= from).unwrap_or(ends.len());
        if lane == ends.len() {
            ends.push(to);
        } else {
            ends[lane] = to;
        }
        out[i].0 = lane;
        cluster.push(i);
        cluster_end = cluster_end.max(to);
        if cluster.len() == 1 {
            cluster_end = to;
        }
    }
    close(&mut cluster, &mut ends, &mut out);
    out
}

/// A thing drawn while the model is borrowed whole.
pub(crate) enum Owned {
    Event(Event),
    Reminder(toki_core::agenda::Reminder),
}

#[cfg(test)]
mod tests {
    use super::lanes;

    #[test]
    fn things_at_the_same_time_stand_side_by_side() {
        // Two that meet, a third after both, and one inside the first.
        let spans = [(540., 600.), (570., 630.), (660., 690.), (545., 560.)];
        let got = lanes(&spans);
        // The one inside the first is over before the second begins, which
        // takes its lane.
        assert_eq!(got[0], (0, 2));
        assert_eq!(got[3], (1, 2));
        assert_eq!(got[1], (1, 2));
        assert_eq!(got[2], (0, 1));
        // One ending as the next begins shares its lane.
        assert_eq!(lanes(&[(540., 600.), (600., 660.)]), vec![(0, 1), (0, 1)]);
    }
}
