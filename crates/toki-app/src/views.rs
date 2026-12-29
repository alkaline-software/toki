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

use toki_core::agenda::{Event, Item};
use toki_core::day::{grid, month_from, Day};
use toki_core::edit::Hold;

use crate::card::{line, marked_title, named, seen};
use crate::carry::key_of;
use crate::fonts::words;
use crate::i18n::{t, tf};
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{color, event_key, row_key, Toki};
use crate::widgets::{hover_layer, lit, next_frame, swallow_click, PAGE_IN};

/// A thing in a month's square.
pub(crate) const CHIP_H: f32 = 23.;
/// How wide a month's square is before a thing's time stands after its name.
const CHIP_TIMED_W: f32 = 140.;
/// A day's head in a month's square.
const SQUARE_HEAD: f32 = 32.;
/// The column a week's number stands in, where it is shown.
const NUMBER_W: f32 = 28.;
/// An hour of the week and the day.
pub(crate) const HOUR_H: f32 = 48.;
/// The column the hours are named in.
pub(crate) const GUTTER: f32 = 74.;
/// The least an event stands tall in the hours, in minutes.
const LEAST_MIN: f32 = 22.;

impl Toki {
    /// The word under a day: its festival, else its solar term, else its
    /// lunar day; none with the lunar dates off.
    pub(crate) fn day_word(&self, day: Day) -> Option<(String, bool)> {
        day_word(self.second(), day)
    }

    /// How far the page has slid in since it turned, and which way.
    pub(crate) fn turning(&self) -> (f32, f32, bool) {
        match self.main.turned {
            Some((at, way)) => {
                let (t, moving) = crate::widgets::run(at, PAGE_IN);
                (t, way, moving)
            }
            None => (1., 0., false),
        }
    }

    /// The events read again where a day is past what was read.
    pub(crate) fn read_around(&mut self, day: Day, cx: &mut Context<Self>) {
        let (first, last) = if self.main.view == "year" { (Day::new(day.year, 1, 1), Day::new(day.year, 12, 31)) } else { (month_from(day, 0).plus(-7), month_from(day, 1).plus(7)) };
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
        let numbers = self.cfg.calendar.week_numbers;
        let names = h_flex().h(px(34.)).flex_shrink_0().border_b_1().border_color(line(&theme)).when(numbers, |d| d.child(div().w(px(NUMBER_W)).flex_shrink_0())).children(days.iter().take(7).map(|d| div().flex_1().h_full().px(px(10.)).flex().items_center().text_size(px(13.)).text_color(theme.muted_foreground).child(words(day_text(Shape::WeekdayShort, *d)))));
        let (t_page, way, moving) = self.turning();
        let rows: Vec<AnyElement> = days
            .chunks(7)
            .enumerate()
            .map(|(n, row)| {
                // What lasts more than a day is one bar across its days in
                // the week, as the system's Calendar draws it, each in a lane
                // of its own over the squares' things; what has no lane left
                // is counted in each of its days' more.
                let (first, last) = (row[0], row[6]);
                let mut long: Vec<Event> = self.several(first, last).into_iter().cloned().collect();
                let col = |d: Day| (d.number() - first.number()).clamp(0, 6) as usize;
                long.sort_by_key(|e| (col(e.from.day), std::cmp::Reverse(col(e.last_day())), e.start as i64));
                let spans: Vec<(usize, usize)> = long.iter().map(|e| (col(e.from.day), col(e.last_day()))).collect();
                let lanes = toki_core::day::lanes(&spans);
                let used = lanes.iter().map(|l| l + 1).max().unwrap_or(0);
                // A lane is kept for the more line where the bars would take
                // every one.
                let shown_lanes = used.min(room.saturating_sub(1).max(1)).min(used);
                let skip: std::collections::HashSet<String> = long.iter().map(event_key).collect();
                // How far the pointer has come to a bar of that day's.
                let on_bar = |c: usize| long.iter().zip(spans.iter().zip(&lanes)).filter(|(_, ((a, b), l))| *a <= c && c <= *b && **l < shown_lanes).map(|(e, _)| lit(&chip_light(&event_key(e), first))).fold(0., f32::max);
                let squares: Vec<AnyElement> = row
                    .iter()
                    .enumerate()
                    .map(|(c, day)| {
                        let hidden = spans.iter().zip(&lanes).filter(|((a, b), l)| *a <= c && c <= *b && **l >= shown_lanes).count();
                        self.render_square(*day, month, room, c > 0, (&skip, shown_lanes, hidden), on_bar(c), cx)
                    })
                    .collect();
                let bars: Vec<AnyElement> = long.into_iter().zip(spans.iter().zip(&lanes)).filter(|(_, (_, l))| **l < shown_lanes).map(|(e, ((a, b), l))| self.render_bar(e, first, *a, *b, SQUARE_HEAD + CHIP_H * *l as f32, cx)).collect();
                let number = numbers.then(|| div().w(px(NUMBER_W)).h_full().flex_shrink_0().pt(px(8.)).flex().justify_center().border_r_1().border_color(line(&theme)).text_size(px(11.)).text_color(theme.muted_foreground).child(self.week_number(first).to_string()));
                let week = h_flex().relative().flex_1().min_w_0().h_full().children(squares).children(bars);
                h_flex().flex_1().min_h_0().when(n + 1 < weeks, |d| d.border_b_1().border_color(line(&theme))).children(number).child(week).into_any_element()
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
    fn render_square(&mut self, day: Day, month: Day, room: usize, after: bool, (skip, lanes, hidden): (&std::collections::HashSet<String>, usize, usize), on_bar: f32, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (today, chosen, inside) = (day == self.today, day == self.main.day, day.month == month.month);
        // The day chosen goes from one square to the next in place, one
        // plate fading as the other comes, over a moment.
        let on = self.motion.amount(&format!("main-chosen-{}", day.number()), chosen, cx).unwrap_or(if chosen { 1. } else { 0. });
        // What lasts more than a day is the week's bar, over the lanes kept
        // at the square's top.
        let items: Vec<Item> = self.on(day).into_iter().filter(|i| !matches!(i, Item::Event(e) if skip.contains(&event_key(e)))).collect();
        let room = room.saturating_sub(lanes);
        let (shown, more) = if items.len() + hidden > room { (room.saturating_sub(1).min(items.len()), items.len() + hidden - room.saturating_sub(1).min(items.len())) } else { (items.len(), 0) };
        // One just shown that the square has no room for is marked where it is
        // counted.
        let keys: Vec<String> = items.iter().skip(shown).map(|i| match i {
            Item::Event(e) => event_key(e),
            Item::Reminder(r) => row_key(r),
        }).collect();
        let counted = self.marks_any(keys.iter().map(String::as_str)).and_then(|key| self.mark(&key, theme.link, Corners::all(px(4.))));
        let owned: Vec<Owned> = items.iter().take(shown).map(|i| match i {
            Item::Event(e) => Owned::Event((*e).clone()),
            Item::Reminder(r) => Owned::Reminder((*r).clone()),
        }).collect();
        // On one of its events the pointer is on that and no more on the day,
        // whose light goes out.
        let on_event = owned.iter().map(|o| lit(&chip_light(&key_of(o), day))).fold(on_bar, f32::max);
        let chips: Vec<AnyElement> = owned.into_iter().map(|o| self.render_chip(o, day, true, cx)).collect();
        let word = self.day_word(day);
        let key = format!("main-square-{}", day.number());
        let place = format!("main:day-{}", day.number());
        let places = self.main.places.clone();
        let number = div()
            .size(px(26.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .text_size(px(14.5))
            .when(today, |d| d.bg(theme.primary).text_color(theme.primary_foreground).font_weight(FontWeight::SEMIBOLD))
            .when(!today && on > 0., |d| d.bg(theme.foreground.opacity(0.1 * on)))
            .when(chosen && !today, |d| d.font_weight(FontWeight::SEMIBOLD))
            .child(day.day.to_string());
        let head = h_flex()
            .h(px(SQUARE_HEAD))
            .px(px(6.))
            .gap(px(6.))
            .items_center()
            .child(number)
            .children(word.map(|(w, marked)| div().flex_1().min_w_0().truncate().text_size(px(12.5)).text_color(if marked { theme.link } else { theme.muted_foreground }).child(words(w))));
        let ground = theme.primary.opacity(0.06 * on).blend(theme.foreground.opacity(0.03 * lit(&key) * (1. - on_event)));
        div()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .overflow_hidden()
            .when(after, |d| d.border_l_1().border_color(line(&theme)))
            .bg(ground)
            .when_some(weekend(day, &theme), |d, w| d.child(div().absolute().inset_0().bg(w)))
            .child(hover_layer(key))
            .child(crate::widgets::placed(&places, place))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                if this.let_go() {
                    return;
                }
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
                    .child(div().h(px(CHIP_H * lanes as f32)).flex_shrink_0())
                    .child(v_flex().px(px(4.)).gap(px(1.)).children(chips))
                    .when(more > 0, |d| {
                        d.child(
                            div()
                                .relative()
                                .children(counted)
                                .mx(px(4.))
                                .px(px(4.))
                                .text_size(px(12.5))
                                .text_color(theme.muted_foreground)
                                .whitespace_nowrap()
                                .child(tf("{n} more", &[("n", &more)])),
                        )
                    }),
            )
            .into_any_element()
    }

    /// An event of more than a day across its days in a week of the month:
    /// a plate of its color from the square of its first day in the week
    /// to that of its last, in its lane; its ends round where it begins and
    /// ends, square where it goes on into the week before or after.
    pub(crate) fn render_bar(&mut self, e: Event, first: Day, from: usize, to: usize, top: f32, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = event_key(&e);
        let ink = self.source(&e.source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let place = format!("main:chip-{key}-{}", first.number());
        let hover = chip_light(&key, first);
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let lit_by = lit(&hover).max(if open { 1. } else { 0. });
        let ground = ink.opacity(if theme.mode.is_dark() { 0.24 } else { 0.16 } + 0.08 * lit_by);
        let (begins, ends) = (e.from.day >= first, e.last_day() <= first.plus(6));
        let time = (!e.all_day && begins).then(|| time_text(e.from.minute));
        let (places, at, pressed, anchor, menu_key, menu_place) = (self.main.places.clone(), place.clone(), key.clone(), place.clone(), key.clone(), place.clone());
        let thing = Owned::Event(e.clone());
        let (mine, held) = (self.carriable(&thing), self.is_carried(&key));
        div()
            .absolute()
            .top(px(top))
            .left(relative(from as f32 / 7.))
            .w(relative((to - from + 1) as f32 / 7.))
            .px(px(4.))
            .child(
                h_flex()
                    .id(ElementId::Name(place.clone().into()))
                    .relative()
                    .h(px(CHIP_H - 1.))
                    .px(px(5.))
                    .gap(px(5.))
                    .items_center()
                    .when(begins, |d| d.rounded_l(px(4.)))
                    .when(ends, |d| d.rounded_r(px(4.)))
                    .bg(ground)
                    .cursor_pointer()
                    .text_size(px(13.))
                    .when(held, |d| lifted(d, &theme))
                    .when(mine, |d| {
                        let whole = thing.clone();
                        d.on_mouse_down(MouseButton::Left, cx.listener(move |this, ev: &MouseDownEvent, _, _| this.take_hold(&whole, Hold::All, first, ev)))
                            .when(begins && e.all_day, |d| d.child(side_end(&place, &thing, Hold::Start, first, cx)))
                            .when(ends && e.all_day, |d| d.child(side_end(&place, &thing, Hold::End, first, cx)))
                    })
                    .child(hover_layer(hover))
                    .child(crate::widgets::placed(&places, at))
                    .children(self.mark(&key, ink, Corners { top_left: ends_round(begins), bottom_left: ends_round(begins), top_right: ends_round(ends), bottom_right: ends_round(ends) }))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, window, cx| {
                        swallow_click(window, cx);
                        if this.let_go() {
                            return;
                        }
                        if ev.click_count() == 2 {
                            this.main_edit(pressed.clone(), anchor.clone(), cx);
                        } else {
                            this.main_open(pressed.clone(), anchor.clone(), cx);
                        }
                    }))
                    .on_mouse_down(MouseButton::Right, cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                        swallow_click(window, cx);
                        this.menu_place = Some(menu_place.clone());
                        this.row_menu(menu_key.clone(), ev.position, cx);
                        if let Some(m) = this.menus.open.as_mut() {
                            m.what = "main";
                        }
                    }))
                    .when(begins, |d| d.child(div().w(px(3.)).h(px(13.)).flex_shrink_0().rounded_full().bg(ink)))
                    .child(div().flex_1().min_w_0().truncate().when(e.canceled, |d| d.line_through().opacity(0.55)).child(words(named(e.title.clone()))))
                    .children(time.map(|t| div().flex_shrink_0().text_size(px(12.)).text_color(theme.muted_foreground).child(words(t)))),
            )
            .into_any_element()
    }

    /// A thing in a month's square: an event all day on a plate of its
    /// color, one with a time after a dot, a reminder after its ring. On the
    /// page (`on_page`) it may be carried; in the panel beside it, not.
    pub(crate) fn render_chip(&mut self, thing: Owned, day: Day, on_page: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (key, source, title, time, all_day, reminder, struck) = match &thing {
            Owned::Event(e) => (event_key(e), e.source.clone(), named(e.title.clone()), e.hours_on(day).0, e.all_day || e.hours_on(day).0.is_none(), false, e.canceled),
            Owned::Reminder(r) => (row_key(r), r.source.clone(), marked_title(r), r.due.and_then(|d| d.minute()), false, true, r.done),
        };
        let ink = self.source(&source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let roomy = f32::from(self.main.grid.get().size.width) / 7. >= CHIP_TIMED_W;
        let place = format!("main:chip-{key}-{}", day.number());
        let hover = chip_light(&key, day);
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let lit_by = lit(&hover).max(if open { 1. } else { 0. });
        let dark = theme.mode.is_dark();
        let ground = if all_day { ink.opacity(if dark { 0.24 } else { 0.16 } + 0.08 * lit_by) } else { theme.foreground.opacity(0.06 * lit_by) };
        let mark = if reminder {
            div().size(px(9.)).flex_shrink_0().rounded_full().border_1().border_color(ink).when(struck, |d| d.bg(ink)).into_any_element()
        } else if all_day {
            div().w(px(3.)).h(px(13.)).flex_shrink_0().rounded_full().bg(ink).into_any_element()
        } else {
            div().size(px(7.)).flex_shrink_0().rounded_full().bg(ink).into_any_element()
        };
        let (places, at, pressed, anchor, menu_key, menu_place) = (self.main.places.clone(), place.clone(), key.clone(), place.clone(), key.clone(), place.clone());
        // In the panel beside the page a chip is a line to press.
        let (mine, held) = (on_page && self.carriable(&thing), self.is_carried(&key));
        let pulls = matches!(&thing, Owned::Event(e) if e.all_day);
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
            .text_size(px(13.))
            .when(held, |d| lifted(d, &theme))
            .when(mine, |d| {
                let whole = thing.clone();
                d.on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, _| this.take_hold(&whole, Hold::All, day, e)))
                    .when(pulls, |d| d.child(side_end(&place, &thing, Hold::Start, day, cx)).child(side_end(&place, &thing, Hold::End, day, cx)))
            })
            .child(hover_layer(hover))
            .child(crate::widgets::placed(&places, at))
            .children(self.mark(&key, ink, Corners::all(px(4.))))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
                if this.let_go() {
                    return;
                }
                if e.click_count() == 2 {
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
            // Its name first; its time after it, quieter, where the square
            // has room for both, or the time took what the name needed.
            .child(div().flex_1().min_w_0().truncate().when(struck, |d| d.line_through().opacity(0.55)).child(words(title)))
            .children(time.filter(|_| !all_day && roomy).map(|m| div().flex_shrink_0().text_size(px(12.)).text_color(theme.muted_foreground).child(words(time_text(m)))))
            .into_any_element()
    }

    // -- the day -------------------------------------------------------------------------

    /// The day: its hours down the page, as many as what is on it takes
    /// and the waking day, fitted to the page with nothing to scroll; each
    /// event in its place, the room between two saying how long it is free.
    pub(crate) fn render_day_page(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let day = self.main.day;
        let (timed, _) = self.day_split(day);
        let spans: Vec<(f32, f32)> = timed.iter().map(|o| span_on(o, day)).collect();
        let now = crate::sys::moment(crate::sys::now());
        let hours = self.fitted_hours(&spans, &[day], now);
        let column = self.render_hours_column(day, timed, &spans, (hours.0, hours.2), now, false, cx);
        let frame = self.hours_frame(hours, 16., vec![column], &theme, cx);
        let (t_page, way, moving) = self.turning();
        div()
            .size_full()
            .relative()
            .left(px(way * 14. * (1. - t_page)))
            .opacity(t_page)
            .when(moving, |d| d.child(next_frame()))
            .border_t_1()
            .border_color(line(&theme))
            .child(frame)
            .into_any_element()
    }

    /// What is on a day, owned.
    pub(crate) fn day_things(&self, day: Day) -> Vec<Owned> {
        self.on(day)
            .into_iter()
            .map(|i| match i {
                Item::Event(e) => Owned::Event(e.clone()),
                Item::Reminder(r) => Owned::Reminder(r.clone()),
            })
            .collect()
    }

    /// A day's things with an hour, and those without.
    pub(crate) fn day_split(&self, day: Day) -> (Vec<Owned>, Vec<Owned>) {
        self.day_things(day).into_iter().partition(|o| match o {
            Owned::Event(e) => !e.all_day && (e.hours_on(day).0.is_some() || e.hours_on(day).1.is_some()),
            Owned::Reminder(r) => r.due.and_then(|d| d.minute()).is_some(),
        })
    }

    /// The hours shown for these days: the waking day, any hour something
    /// takes, and now on today; and how tall each stands on the page.
    pub(crate) fn fitted_hours(&self, spans: &[(f32, f32)], days: &[Day], now: toki_core::agenda::Moment) -> (u16, u16, f32) {
        let first = spans.iter().map(|s| s.0).fold(f32::MAX, f32::min);
        let last = spans.iter().map(|s| s.1).fold(0., f32::max);
        let h0 = (first / 60.).floor().clamp(0., 7.) as u16;
        let last = if days.contains(&now.day) { last.max(f32::from(now.minute) + 30.) } else { last };
        let h1 = ((last / 60.).ceil().clamp(21., 24.)) as u16;
        // While something is carried the hours stand as they were, or the
        // page would run from under the hand.
        let (h0, h1) = self.main.hours_held.unwrap_or((h0, h1));
        let body_h = f32::from(self.main.grid.get().size.height);
        let hour_h = if body_h > 0. { ((body_h - 26.) / f32::from(h1 - h0)).max(18.) } else { HOUR_H };
        self.main.hours.set((h0, hour_h));
        self.main.hours_shown.set((h0, h1));
        (h0, h1, hour_h)
    }

    /// The hours' frame: their names down the left, then the columns, the
    /// room measured for the next draw.
    pub(crate) fn hours_frame(&self, (h0, h1, hour_h): (u16, u16, f32), right: f32, columns: Vec<AnyElement>, theme: &gpui_component::Theme, cx: &mut Context<Self>) -> AnyElement {
        let labels = div().w(px(GUTTER)).flex_shrink_0().h_full().relative().children((h0..=h1).map(|h| {
            div().absolute().right(px(10.)).top(px(f32::from(h - h0) * hour_h - 7.)).text_size(px(12.)).text_color(theme.muted_foreground).child(words(crate::sys::hour_text(h)))
        }));
        let measured = self.main.grid.clone();
        let entity = cx.entity().downgrade();
        div()
            .size_full()
            .relative()
            .overflow_hidden()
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
            .child(h_flex().absolute().top(px(8.)).left_0().right(px(right)).h(px(f32::from(h1 - h0) * hour_h)).items_stretch().child(labels).children(columns))
            .into_any_element()
    }

    /// The day whole, in the panel beside its hours: how many things and
    /// how long they keep the person, the ribbon of its hours, and what
    /// lasts all day and the reminders with no time.
    pub(crate) fn day_sections(&mut self, day: Day, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let (timed, untimed) = self.day_split(day);
        let now = crate::sys::moment(crate::sys::now());
        let busy = busy_minutes(&kept(&timed, day));
        let events = timed.iter().chain(&untimed).filter(|o| matches!(o, Owned::Event(_))).count();
        let busy_text = if busy > 0. { crate::sys::lasting_text(f64::from(busy) * 60.).unwrap_or_default() } else { "0".into() };
        // The ribbon: the day's hours in a bar, what takes them in its
        // calendar's color, and now on today.
        let colored: Vec<(f32, f32, Hsla)> = timed
            .iter()
            .filter_map(|o| match o {
                Owned::Event(e) => {
                    let (a, b) = span_on(o, day);
                    Some((a, b, self.source(&e.source).map_or(theme.muted_foreground, |s| seen(color(s), &theme))))
                }
                Owned::Reminder(_) => None,
            })
            .collect();
        let ribbon = v_flex()
            .gap(px(5.))
            .child(
                div()
                    .relative()
                    .h(px(10.))
                    .rounded_full()
                    .overflow_hidden()
                    .bg(theme.foreground.opacity(0.07))
                    .children(colored.into_iter().map(|(a, b, ink)| div().absolute().top_0().bottom_0().left(relative(a / 1440.)).w(relative(((b - a) / 1440.).max(0.004))).bg(ink.opacity(0.85))))
                    .when(day == now.day, |d| d.child(div().absolute().top_0().bottom_0().left(relative(f32::from(now.minute) / 1440.)).w(px(2.)).bg(theme.danger))),
            )
            .child(h_flex().justify_between().text_size(px(11.)).text_color(theme.muted_foreground).children([0u16, 6, 12, 18, 24].map(|h| div().child(crate::sys::hour_text(h)))));
        let all_day: Vec<AnyElement> = untimed.iter().filter(|o| matches!(o, Owned::Event(_))).cloned().collect::<Vec<_>>().into_iter().map(|o| self.render_chip(o, day, false, cx)).collect();
        let undated: Vec<AnyElement> = untimed.into_iter().filter(|o| matches!(o, Owned::Reminder(_))).map(|o| self.render_chip(o, day, false, cx)).collect();
        let mut out = vec![tiles(&theme, events.to_string(), busy_text), ribbon.into_any_element()];
        out.extend(listed(&theme, t("All day"), all_day));
        out.extend(listed(&theme, t("Reminders"), undated));
        out
    }

    /// The day's hours: a line at each, each event in its place, the room
    /// between two saying how long it is free, and now, where it is today.
    pub(crate) fn render_hours_column(&mut self, day: Day, timed: Vec<Owned>, spans: &[(f32, f32)], (h0, hour_h): (u16, f32), now: toki_core::agenda::Moment, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let top_of = move |minute: f32| (minute / 60. - f32::from(h0)) * hour_h;
        let lanes = lanes(spans);
        let hours = (24 - h0).min(24);
        let lines = (0..=hours).map(|h| div().absolute().left_0().right_0().top(px(f32::from(h) * hour_h)).h(px(1.)).bg(line(&theme).opacity(0.6)));
        // The room between two things, where it is long enough to say.
        let mut busy: Vec<(f32, f32)> = timed.iter().map(|o| taken(o, day)).collect();
        busy.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut merged: Vec<(f32, f32)> = Vec::new();
        for (a, b) in busy {
            match merged.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => merged.push((a, b)),
            }
        }
        let gaps: Vec<AnyElement> = merged
            .windows(2)
            .filter(|w| !narrow && w[1].0 - w[0].1 >= 45. && (w[1].0 - w[0].1) / 60. * hour_h >= 26.)
            .map(|w| {
                let (a, b) = (w[0].1, w[1].0);
                let text = tf("Free {time}", &[("time", &crate::sys::lasting_text(f64::from(b - a) * 60.).unwrap_or_default())]);
                h_flex()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(top_of(a)))
                    .h(px((b - a) / 60. * hour_h))
                    .items_center()
                    .justify_center()
                    .gap(px(8.))
                    .child(div().w(px(24.)).h(px(1.)).bg(theme.muted_foreground.opacity(0.35)))
                    .child(div().text_size(px(12.)).text_color(theme.muted_foreground).child(words(text)))
                    .child(div().w(px(24.)).h(px(1.)).bg(theme.muted_foreground.opacity(0.35)))
                    .into_any_element()
            })
            .collect();
        let blocks: Vec<AnyElement> = timed.into_iter().zip(spans.iter().zip(lanes.iter())).map(|(o, (span, lane))| self.render_block(o, day, (top_of(span.0), (span.1 - span.0) / 60. * hour_h), *lane, narrow, cx)).collect();
        let now_line = (day == now.day && now.minute >= h0 * 60).then(|| {
            let y = top_of(f32::from(now.minute));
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
            .when(day == self.today, |d| d.bg(theme.primary.opacity(0.03)))
            .child(crate::widgets::placed(&places, key))
            .children(lines)
            .children(gaps)
            // Where an event being made was asked for: its editor stands by it as the page is laid out anew.
            .children(self.main.asked_at.filter(|(d, _, _)| *d == day).map(|(_, x, hours)| div().absolute().left(relative(x)).top(px(hours * hour_h)).size(px(4.)).mt(px(-2.)).ml(px(-2.)).child(crate::widgets::placed(&self.main.places, "main:at"))))
            // A press on the room chooses the day; two make an event at
            // the half hour pressed.
            .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                swallow_click(window, cx);
                this.main_choose(day, cx);
                if e.click_count == 2 && this.writable(false) {
                    let column = this.main.places.borrow().get(&format!("main:col-{}", day.number())).copied();
                    if let Some(column) = column {
                        let top = column.top();
                        this.main.asked_at = Some((day, (e.position.x - column.left()) / column.size.width, f32::from(e.position.y - top) / hour_h));
                        let minute = (f32::from(h0) * 60. + (f32::from(e.position.y - top) / hour_h * 2.).floor() * 30.).clamp(0., 23. * 60. + 30.) as u16;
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
    /// start to its end, in its lane, its name, its hours and how long, and
    /// where, as its height has room for.
    fn render_block(&mut self, thing: Owned, day: Day, (top, tall): (f32, f32), (lane, of): (usize, usize), narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let (key, source, title, when, place_name, reminder, struck) = match &thing {
            Owned::Event(e) => {
                let (a, b) = e.hours_on(day);
                // How long, for one of a minute or more; and the other day's
                // end for one that goes past a midnight.
                let long = crate::sys::lasting_text(e.end - e.start).filter(|_| a.is_some() && b.is_some() && e.end - e.start >= 60.).map(|l| format!(" · {l}")).unwrap_or_default();
                let when = match (a, b) {
                    (Some(a), _) if narrow => time_text(a),
                    (Some(a), Some(b)) => format!("{} – {}{long}", time_text(a), time_text(b)),
                    (Some(a), None) => format!("{} – {} {}", time_text(a), day_text(Shape::Short, e.to.day), time_text(e.to.minute)),
                    (None, Some(b)) => format!("{} {} – {}", day_text(Shape::Short, e.from.day), time_text(e.from.minute), time_text(b)),
                    _ => String::new(),
                };
                let place = e.location.as_deref().and_then(|l| l.lines().map(str::trim).find(|l| !l.is_empty())).map(String::from);
                (event_key(e), e.source.clone(), named(e.title.clone()), when, place, false, e.canceled)
            }
            Owned::Reminder(r) => (row_key(r), r.source.clone(), marked_title(r), r.due.and_then(|d| d.minute()).map(time_text).unwrap_or_default(), None, true, r.done),
        };
        let online = matches!(&thing, Owned::Event(e) if e.meeting.is_some());
        let ink = self.source(&source).map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let place = format!("main:block-{key}-{}", day.number());
        let hover = format!("main-block-{place}");
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let dark = theme.mode.is_dark();
        let lit_by = lit(&hover).max(if open { 1. } else { 0. });
        let ground = ink.opacity(if dark { 0.3 } else { 0.2 } + 0.1 * lit_by);
        let height = (tall - 3.).max(16.);
        let (one_line, roomy) = (height < 38., height >= 60. && !narrow);
        // A quarter of an hour: its one line smaller, whole in what there is.
        let low = height < 21.;
        let (mine, held) = (self.carriable(&thing), self.is_carried(&key));
        // Its start and its end are pulled where they are on this day.
        let (starts, ends) = match &thing {
            Owned::Event(e) => (e.from.day == day && height >= 30., e.last_day() == day),
            Owned::Reminder(_) => (false, false),
        };
        let own = thing.clone();
        let (places, at, pressed, anchor, menu_key, menu_place) = (self.main.places.clone(), place.clone(), key.clone(), place.clone(), key.clone(), place.clone());
        div()
            .id(ElementId::Name(place.clone().into()))
            .absolute()
            .top(px(top + 1.5))
            .h(px(height))
            .left(relative(lane as f32 / of as f32))
            .w(relative(1. / of as f32))
            .px(px(2.))
            .child(
                h_flex()
                    .relative()
                    .size_full()
                    .rounded(px(7.))
                    .bg(theme.background)
                    .when(held, |d| lifted(d, &theme))
                    .child(
                        h_flex()
                            .id(ElementId::Name(format!("{place}-plate").into()))
                            .size_full()
                            .rounded(px(7.))
                            .bg(ground)
                            .overflow_hidden()
                            .items_start()
                            .cursor_pointer()
                            .child(hover_layer(hover))
                            .child(crate::widgets::placed(&places, at))
                            .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                                cx.stop_propagation();
                                this.take_hold(&own, Hold::All, day, e);
                            }))
                            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                                swallow_click(window, cx);
                                if this.let_go() {
                                    return;
                                }
                                if e.click_count() == 2 {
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
                            // As round as the block at its left: a strip this thin cannot be so by itself.
                            .child(div().w(px(4.)).h_full().flex_shrink_0().overflow_hidden().child(div().w(px(24.)).h_full().rounded_l(px(7.)).bg(ink)))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .px(px(if narrow { 6. } else { 10. }))
                                    .py(px(if low { 0. } else if one_line { 1. } else { 6. }))
                                    .when(low, |d| d.h_full().justify_center())
                                    .gap(px(1.))
                                    .child(
                                        h_flex()
                                            .gap(px(6.))
                                            .items_center()
                                            .when(reminder, |d| d.child(Icon::default().path(if struck { "icons/circle-check.svg" } else { "icons/circle.svg" }).with_size(px(if low { 11. } else { 13. })).text_color(ink)))
                                            // A meeting online, marked as one.
                                            .when(online && !narrow, |d| d.child(Icon::default().path("icons/video.svg").with_size(px(if low { 12. } else { 14. })).text_color(ink)))
                                            // Narrow, as much of its name as fits, with no ellipsis
                                            // to take the little room there is.
                                            .child(div().flex_1().min_w_0().overflow_hidden().whitespace_nowrap().when(!narrow, |d| d.text_ellipsis()).text_size(px(if low { 11.5 } else { 14. })).line_height(px(if low { 15. } else { 18. })).font_weight(FontWeight::SEMIBOLD).when(struck, |d| d.line_through().opacity(0.55)).child(words(title)))
                                            .when(one_line && !narrow && !when.is_empty(), |d| d.child(div().flex_shrink_0().text_size(px(if low { 11. } else { 12. })).line_height(px(if low { 15. } else { 18. })).text_color(theme.muted_foreground).child(words(when.clone())))),
                                    )
                                    .when(!one_line && !when.is_empty(), |d| d.child(div().text_size(px(12.5)).line_height(px(16.)).text_color(theme.foreground.opacity(0.7)).truncate().child(words(when.clone()))))
                                    .when(roomy, |d| d.children(place_name.map(|p| h_flex().gap(px(5.)).items_center().text_size(px(12.5)).text_color(theme.muted_foreground).child(Icon::default().path("icons/map-pin.svg").with_size(px(12.))).child(div().min_w_0().truncate().child(words(p)))))),
                            ),
                    )
                    .children(self.mark(&key, ink, Corners::all(px(7.))))
                    .when(mine && starts, |d| d.child(foot_end(&place, &thing, Hold::Start, day, cx)))
                    .when(mine && ends, |d| d.child(foot_end(&place, &thing, Hold::End, day, cx))),
            )
            .into_any_element()
    }

    /// An event made at a time of a day, beside where it was asked for.
    pub(crate) fn main_new_at(&mut self, day: Day, minute: u16, at: Point<Pixels>, cx: &mut Context<Self>) {
        self.main.places.borrow_mut().insert("main:at".into(), Bounds::new(at - point(px(2.), px(2.)), size(px(4.), px(4.))));
        let calendar = self.home_for_new(false, None, true);
        let draft = toki_core::edit::EventDraft::new_at(toki_core::agenda::Moment { day, minute }, calendar, self.first_alerts());
        self.open_editor("main:at".into(), crate::edit::Target::NewEvent, None, crate::edit::Draft::Event(draft), cx);
    }
}

/// A bar's end: round where the event begins or ends, square where it goes on.
fn ends_round(round: bool) -> Pixels {
    px(if round { 4. } else { 0. })
}

/// What is in the hand, off the page by its shadow.
fn lifted<E: Styled>(el: E, theme: &gpui_component::Theme) -> E {
    el.shadow(crate::widgets::float_shadow(theme))
}

/// How much of a thing's end takes hold of the end alone.
const END: f32 = 6.;

/// The light of a thing's chip on a day, or of its bar in the week of one.
fn chip_light(key: &str, day: Day) -> String {
    format!("main-chip-main:chip-{key}-{}", day.number())
}

/// The end of a thing that lasts days, pulled over the days beside it.
fn side_end(place: &str, thing: &Owned, hold: Hold, day: Day, cx: &mut Context<Toki>) -> AnyElement {
    let thing = thing.clone();
    div()
        .id(ElementId::Name(format!("{place}-{hold:?}").into()))
        .absolute()
        .top_0()
        .bottom_0()
        .w(px(END))
        .map(|d| if hold == Hold::Start { d.left_0() } else { d.right_0() })
        .cursor(CursorStyle::ResizeLeftRight)
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            this.take_hold(&thing, hold, day, e);
        }))
        .into_any_element()
}

/// The start or the end of one in the hours, pulled up or down them.
fn foot_end(place: &str, thing: &Owned, hold: Hold, day: Day, cx: &mut Context<Toki>) -> AnyElement {
    let thing = thing.clone();
    div()
        .id(ElementId::Name(format!("{place}-{hold:?}").into()))
        .absolute()
        .left_0()
        .right_0()
        .h(px(END))
        .map(|d| if hold == Hold::Start { d.top_0() } else { d.bottom_0() })
        .cursor(CursorStyle::ResizeUpDown)
        .on_mouse_down(MouseButton::Left, cx.listener(move |this, e: &MouseDownEvent, _, cx| {
            cx.stop_propagation();
            this.take_hold(&thing, hold, day, e);
        }))
        .into_any_element()
}

/// Each span's lane and how many lanes its cluster has: spans that meet
/// stand side by side, each in the first lane free when it starts.
pub(crate) fn lanes(spans: &[(f32, f32)]) -> Vec<(usize, usize)> {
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

/// A thing's minutes on a day: an event from its start to its end there
/// (the day's either end where it goes past it), a reminder half an hour
/// from its time.
pub(crate) fn span_on(o: &Owned, day: Day) -> (f32, f32) {
    match o {
        Owned::Event(e) => {
            let (a, b) = e.hours_on(day);
            let from = f32::from(a.unwrap_or(0));
            (from, f32::from(b.unwrap_or(1440)).max(from + LEAST_MIN))
        }
        Owned::Reminder(r) => {
            let m = f32::from(r.due.and_then(|d| d.minute()).unwrap_or(0));
            (m, m + 30.)
        }
    }
}

/// The same as the clock has it: `span_on` gives one of a few minutes the
/// height it is drawn at.
fn taken(o: &Owned, day: Day) -> (f32, f32) {
    match o {
        Owned::Event(e) => {
            let (a, b) = e.hours_on(day);
            (f32::from(a.unwrap_or(0)), f32::from(b.unwrap_or(1440)))
        }
        Owned::Reminder(_) => span_on(o, day),
    }
}

/// When a day's events keep the person: a reminder keeps no one.
pub(crate) fn kept(timed: &[Owned], day: Day) -> Vec<(f32, f32)> {
    timed.iter().filter(|o| matches!(o, Owned::Event(_))).map(|o| taken(o, day)).collect()
}

/// How many minutes of a day the spans take, those that meet counted once.
pub(crate) fn busy_minutes(spans: &[(f32, f32)]) -> f32 {
    let mut s: Vec<(f32, f32)> = spans.to_vec();
    s.sort_by(|a, b| a.0.total_cmp(&b.0));
    let (mut total, mut end) = (0., f32::MIN);
    for (a, b) in s {
        let from = a.max(end);
        if b > from {
            total += b - from;
        }
        end = end.max(b);
    }
    total
}

/// The ground of a Saturday and a Sunday, as the system's Calendar has
/// them: a shade of gray on the light page, a shade deeper on the dark.
pub(crate) fn weekend(day: Day, theme: &gpui_component::Theme) -> Option<Hsla> {
    matches!(day.weekday(), 0 | 6).then(|| if theme.mode.is_dark() { gpui::black().opacity(0.16) } else { theme.foreground.opacity(0.032) })
}

/// Two tiles side by side: how many events, and how long they keep the
/// person.
pub(crate) fn tiles(theme: &gpui_component::Theme, events: String, busy: String) -> AnyElement {
    let tile = |value: String, label: &'static str, grow: f32| v_flex().flex_basis(px(0.)).min_w_0().map(|mut d| { d.style().flex_grow = Some(grow); d }).p(px(12.)).gap(px(2.)).rounded(px(10.)).bg(theme.foreground.opacity(0.045)).child(div().text_size(px(if value.chars().count() > 8 { 16. } else { 19. })).line_height(px(25.)).font_weight(FontWeight::SEMIBOLD).truncate().child(words(value))).child(div().text_size(px(12.)).text_color(theme.muted_foreground).child(words(label)));
    h_flex().gap(px(10.)).child(tile(events, t("Events"), 1.)).child(tile(busy, t("Busy"), 2.)).into_any_element()
}

/// A section of the panel under its name, when it has anything.
pub(crate) fn listed(theme: &gpui_component::Theme, name: &'static str, rows: Vec<AnyElement>) -> Option<AnyElement> {
    (!rows.is_empty()).then(|| v_flex().gap(px(4.)).child(div().text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(words(name))).child(v_flex().gap(px(1.)).children(rows)).into_any_element())
}

/// A thing drawn while the model is borrowed whole.
#[derive(Clone)]
pub(crate) enum Owned {
    Event(Event),
    Reminder(toki_core::agenda::Reminder),
}

#[cfg(test)]
mod tests {
    use super::{busy_minutes, lanes};

    #[test]
    fn time_taken_twice_counts_once() {
        assert_eq!(busy_minutes(&[(600., 690.), (750., 810.), (900., 930.)]), 180.);
        assert_eq!(busy_minutes(&[(600., 720.), (660., 780.), (700., 710.)]), 180.);
        assert_eq!(busy_minutes(&[]), 0.);
    }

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

/// A day's one word under its number (`second::short`); none where no
/// second calendar is shown.
pub(crate) fn day_word(second: Option<crate::second::Second>, day: Day) -> Option<(String, bool)> {
    crate::second::short(second, day)
}
