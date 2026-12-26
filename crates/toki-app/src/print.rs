//! The main window's page on paper: the month, the week, the day, the year
//! or the reminders, laid out for the sheet and not a picture of the window.
//! It is drawn as a list of marks (`Mark`), a page at a time, which the
//! system makes a PDF of and puts through its own printing panel
//! (`sys::print`), where it may be kept as a PDF too.
//!
//! Paper is white and ink costs: a thing is its name after a bar of its
//! calendar's color on a pale ground, and nothing else is filled.

use gpui::*;

use toki_core::agenda::{groups, on_day, Event, Item, Reminder};
use toki_core::day::{grid, month_from, Day};

use crate::card::{group_name, marked_title, named};
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{event_key, Toki};
use crate::views::{span_on, Owned};

/// A color on the sheet, red, green and blue from 0 to 1.
pub type Ink = [f32; 3];

const BLACK: Ink = [0.1, 0.09, 0.08];
const GRAY: Ink = [0.45, 0.43, 0.41];
const FAINT: Ink = [0.68, 0.66, 0.64];
const LINE: Ink = [0.84, 0.83, 0.81];
/// What is written of the accent (`look.rs`).
const PINK: Ink = [0.79, 0.25, 0.4];
/// The sheet's edges.
const EDGE: f32 = 36.;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Align {
    Left,
    Middle,
    Right,
}

/// One thing drawn on a sheet, in points from its top left.
#[derive(Clone, Debug, PartialEq)]
pub enum Mark {
    /// A box, its corners round by `r`.
    Fill { x: f32, y: f32, w: f32, h: f32, r: f32, ink: Ink },
    /// A ring, `d` across.
    Ring { x: f32, y: f32, d: f32, ink: Ink },
    /// Words on one line in a room `w` wide, cut with an ellipsis.
    Words { x: f32, y: f32, w: f32, size: f32, bold: bool, ink: Ink, align: Align, struck: bool, text: String },
}

/// The sheets, each its marks, and how large they are.
pub struct Sheets {
    pub name: String,
    pub size: (f32, f32),
    pub pages: Vec<Vec<Mark>>,
}

fn words(text: impl Into<String>, (x, y): (f32, f32), w: f32, size: f32, ink: Ink) -> Mark {
    Mark::Words { x, y, w, size, bold: false, ink, align: Align::Left, struck: false, text: text.into() }
}

fn bold(mark: Mark) -> Mark {
    match mark {
        Mark::Words { x, y, w, size, ink, align, struck, text, .. } => Mark::Words { x, y, w, size, bold: true, ink, align, struck, text },
        other => other,
    }
}

fn set(mark: Mark, to: Align) -> Mark {
    match mark {
        Mark::Words { x, y, w, size, bold, ink, struck, text, .. } => Mark::Words { x, y, w, size, bold, ink, align: to, struck, text },
        other => other,
    }
}

fn struck(mark: Mark, on: bool) -> Mark {
    match mark {
        Mark::Words { x, y, w, size, bold, ink, align, text, .. } => Mark::Words { x, y, w, size, bold, ink, align, struck: on, text },
        other => other,
    }
}

fn across(x: f32, y: f32, w: f32) -> Mark {
    Mark::Fill { x, y, w, h: 0.5, r: 0., ink: LINE }
}

fn down(x: f32, y: f32, h: f32) -> Mark {
    Mark::Fill { x, y, w: 0.5, h, r: 0., ink: LINE }
}

/// A color laid thin on white.
fn pale(c: Ink) -> Ink {
    c.map(|v| 1. - (1. - v) * 0.15)
}

/// A color dark enough to be read as a mark on white.
fn dark_enough(c: Ink) -> Ink {
    let light = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    if light > 0.7 { c.map(|v| v * 0.7 / light) } else { c }
}

impl Toki {
    fn ink_of(&self, source: &str) -> Ink {
        self.source(source).map_or(GRAY, |s| dark_enough(s.color))
    }

    /// The page shown, for a sheet of `paper` (upright, in points).
    pub(crate) fn sheets(&self, paper: (f32, f32)) -> Sheets {
        let across = (paper.0.max(paper.1), paper.0.min(paper.1));
        let upright = (across.1, across.0);
        let day = self.main.day;
        match self.main.view {
            "week" => Sheets { name: day_text(Shape::Month, day), size: across, pages: vec![self.week_sheet(across)] },
            "day" => Sheets { name: day_text(Shape::Long, day), size: upright, pages: vec![self.day_sheet(upright)] },
            "year" => Sheets { name: day.year.to_string(), size: across, pages: vec![self.year_sheet(across)] },
            "reminders" => Sheets { name: crate::i18n::t("Reminders").into(), size: upright, pages: self.reminder_sheets(upright) },
            _ => Sheets { name: day_text(Shape::Month, day), size: across, pages: vec![self.month_sheet(across)] },
        }
    }

    /// A line for a thing: its calendar's bar or its ring, its name, and its
    /// time at the end where there is room.
    fn chip(&self, item: &Item, day: Day, (x, y): (f32, f32), w: f32) -> Vec<Mark> {
        const SIZE: f32 = 8.;
        let (ink, title, time, off, reminder) = match item {
            Item::Event(e) => (self.ink_of(&e.source), named(e.title.clone()), e.hours_on(day).0, e.canceled, false),
            Item::Reminder(r) => (self.ink_of(&r.source), marked_title(r), r.due.and_then(|d| d.minute()), r.done, true),
        };
        let whole = matches!(item, Item::Event(e) if e.all_day);
        let mut out = Vec::new();
        if whole {
            out.push(Mark::Fill { x, y, w, h: 11., r: 2., ink: pale(ink) });
        }
        out.push(if reminder { Mark::Ring { x: x + 1., y: y + 2.5, d: 6., ink } } else { Mark::Fill { x: x + 1.5, y: y + 1.5, w: 2., h: 8., r: 1., ink } });
        let time = time.filter(|_| !whole).map(time_text);
        // As wide as its words: 上午10:00 is wider than 10:00 AM.
        let time_w = time.as_ref().filter(|_| w > 84.).map_or(0., |t| t.chars().map(|c| if c.is_ascii() || c == '\u{202f}' { 4.2 } else { 7.2 }).sum::<f32>() + 2.);
        let lead = if reminder { 10.5 } else { 9. };
        out.push(struck(words(title, (x + lead, y + 0.5), w - lead - 1. - time_w, SIZE, if off { FAINT } else { BLACK }), off));
        if let Some(time) = time.filter(|_| time_w > 0.) {
            out.push(set(words(time, (x + w - time_w, y + 1.), time_w - 1., 7., GRAY), Align::Right));
        }
        out
    }

    fn title(&self, text: String, w: f32) -> Vec<Mark> {
        vec![bold(words(text, (EDGE, EDGE - 6.), w - 2. * EDGE, 20., BLACK))]
    }

    fn month_sheet(&self, (w, h): (f32, f32)) -> Vec<Mark> {
        let month = month_from(self.main.day, 0);
        let days = grid(month, self.week_start());
        let numbers = if self.cfg.calendar.week_numbers { 18. } else { 0. };
        let (left, top) = (EDGE + numbers, EDGE + 44.);
        let (cell_w, rows) = ((w - left - EDGE) / 7., days.len() / 7);
        let cell_h = (h - top - EDGE) / rows as f32;
        let mut out = self.title(day_text(Shape::Month, month), w);
        out.extend(days.iter().take(7).enumerate().map(|(c, d)| words(day_text(Shape::WeekdayShort, *d), (left + cell_w * c as f32 + 5., EDGE + 28.), cell_w - 6., 9., GRAY)));
        for (r, row) in days.chunks(7).enumerate() {
            let y = top + cell_h * r as f32;
            out.push(across(left, y, w - left - EDGE));
            if numbers > 0. {
                out.push(words(self.week_number(row[0]).to_string(), (EDGE, y + 4.), numbers - 2., 8., FAINT));
            }
            // What lasts more than a day is one bar across them.
            let (first, last) = (row[0], row[6]);
            let mut long: Vec<&Event> = self.events.iter().filter(|e| e.from.day != e.last_day() && e.from.day <= last && e.last_day() >= first).collect();
            let col = |d: Day| (d.number() - first.number()).clamp(0, 6) as usize;
            long.sort_by_key(|e| (col(e.from.day), std::cmp::Reverse(col(e.last_day())), e.start as i64));
            let spans: Vec<(usize, usize)> = long.iter().map(|e| (col(e.from.day), col(e.last_day()))).collect();
            let lanes = toki_core::day::lanes(&spans);
            const LINE_H: f32 = 12.;
            let room = (((cell_h - 20.) / LINE_H).floor() as usize).max(1);
            let used = lanes.iter().map(|l| l + 1).max().unwrap_or(0).min(room.saturating_sub(1).max(1));
            for ((e, (a, b)), lane) in long.iter().zip(&spans).zip(&lanes).filter(|(_, l)| **l < used) {
                let ink = self.ink_of(&e.source);
                let (x, y) = (left + cell_w * *a as f32 + 2., y + 18. + LINE_H * *lane as f32);
                let wide = cell_w * (b - a + 1) as f32 - 4.;
                out.push(Mark::Fill { x, y, w: wide, h: 11., r: 2., ink: pale(ink) });
                out.push(Mark::Fill { x: x + 1.5, y: y + 1.5, w: 2., h: 8., r: 1., ink });
                out.push(words(named(e.title.clone()), (x + 9., y + 0.5), wide - 10., 8., BLACK));
            }
            let skip: Vec<String> = long.iter().map(|e| event_key(e)).collect();
            for (c, day) in row.iter().enumerate() {
                let x = left + cell_w * c as f32;
                if c > 0 {
                    out.push(down(x, y, cell_h));
                }
                let inside = day.month == month.month;
                out.push(bold(words(day.day.to_string(), (x + 5., y + 3.), 16., 10., if inside { BLACK } else { FAINT })));
                if let Some((word, marked)) = self.day_word(*day) {
                    out.push(set(words(word, (x + 20., y + 4.5), cell_w - 25., 7.5, if !inside { FAINT } else if marked { PINK } else { GRAY }), Align::Right));
                }
                if !inside {
                    continue;
                }
                let items: Vec<Item> = on_day(&self.events, &self.reminders, *day).into_iter().filter(|i| !matches!(i, Item::Event(e) if skip.contains(&event_key(e)))).collect();
                let hidden = spans.iter().zip(&lanes).filter(|((a, b), l)| *a <= c && c <= *b && **l >= used).count();
                let free = room.saturating_sub(used);
                let shown = if items.len() + hidden > free { free.saturating_sub(1).min(items.len()) } else { items.len() };
                for (n, item) in items.iter().take(shown).enumerate() {
                    out.extend(self.chip(item, *day, (x + 2., y + 18. + LINE_H * (used + n) as f32), cell_w - 4.));
                }
                let more = items.len() + hidden - shown;
                if more > 0 {
                    out.push(words(crate::i18n::tf("{n} more", &[("n", &more)]), (x + 11., y + 18.5 + LINE_H * (used + shown) as f32), cell_w - 12., 7.5, GRAY));
                }
            }
        }
        out.push(across(left, h - EDGE, w - left - EDGE));
        out
    }

    /// The hours of some days side by side, each thing where its time is.
    fn hours(&self, days: &[Day], (left, top): (f32, f32), (w, h): (f32, f32), out: &mut Vec<Mark>) {
        let split: Vec<Vec<Owned>> = days.iter().map(|d| self.day_split(*d).0).collect();
        let spans: Vec<Vec<(f32, f32)>> = split.iter().zip(days).map(|(all, d)| all.iter().map(|o| span_on(o, *d)).collect()).collect();
        let first = spans.iter().flatten().map(|s| s.0).fold(f32::MAX, f32::min);
        let last = spans.iter().flatten().map(|s| s.1).fold(0., f32::max);
        let h0 = (first / 60.).floor().clamp(0., 7.);
        let h1 = (last / 60.).ceil().clamp(21., 24.);
        let hour_h = h / (h1 - h0);
        for n in 0..=(h1 - h0) as u16 {
            let y = top + hour_h * f32::from(n);
            out.push(across(left, y, w));
            out.push(set(words(crate::sys::hour_text(h0 as u16 + n), (left - 44., y - 5.), 40., 8., GRAY), Align::Right));
        }
        let col_w = w / days.len() as f32;
        for (c, ((things, spans), day)) in split.iter().zip(&spans).zip(days).enumerate() {
            let x = left + col_w * c as f32;
            out.push(down(x, top, h));
            for ((o, (a, b)), (lane, of)) in things.iter().zip(spans).zip(crate::views::lanes(spans)) {
                let (ink, title, off) = match o {
                    Owned::Event(e) => (self.ink_of(&e.source), named(e.title.clone()), e.canceled),
                    Owned::Reminder(r) => (self.ink_of(&r.source), marked_title(r), r.done),
                };
                let wide = (col_w - 3.) / of as f32;
                let (x, y) = (x + 2. + wide * lane as f32, top + (a / 60. - h0) * hour_h + 0.75);
                let tall = ((b - a) / 60. * hour_h - 1.5).max(10.);
                out.push(Mark::Fill { x, y, w: wide - 1.5, h: tall, r: 2.5, ink: pale(ink) });
                out.push(Mark::Fill { x, y, w: 2., h: tall, r: 1., ink });
                let room = wide - 10.;
                let one = days.len() == 1;
                let when = match o {
                    Owned::Event(e) => match e.hours_on(*day) {
                        (Some(a), Some(b)) if one => format!("{} – {}", time_text(a), time_text(b)),
                        (Some(a), _) => time_text(a),
                        _ => String::new(),
                    },
                    Owned::Reminder(r) => r.due.and_then(|d| d.minute()).map(time_text).unwrap_or_default(),
                };
                let size = if one { 10. } else { 8. };
                out.push(struck(bold(words(title, (x + 6., y + if tall < 14. { 0. } else { 1.5 }), room, size, if off { FAINT } else { BLACK })), off));
                let mut y = y + size + 4.;
                let mut lines: Vec<String> = Some(when).filter(|w| !w.is_empty()).into_iter().collect();
                if let Owned::Event(e) = o {
                    lines.extend(e.location.as_deref().and_then(|l| l.lines().map(str::trim).find(|l| !l.is_empty())).map(String::from));
                }
                for line in lines {
                    if y + size * 1.25 > top + (b / 60. - h0) * hour_h {
                        break;
                    }
                    out.push(words(line, (x + 6., y), room, size - 1., GRAY));
                    y += size + 2.;
                }
            }
        }
        out.push(down(left + w, top, h));
    }

    /// What of some days has no hour, a line each under the day's name; and
    /// how far down it reaches.
    fn untimed(&self, days: &[Day], left: f32, top: f32, w: f32, out: &mut Vec<Mark>) -> f32 {
        const MOST: usize = 5;
        let col_w = w / days.len() as f32;
        let mut most = 0;
        for (c, day) in days.iter().enumerate() {
            let all = self.day_split(*day).1;
            let shown = if all.len() > MOST { MOST - 1 } else { all.len() };
            for (n, o) in all.iter().take(shown).enumerate() {
                let item = match o {
                    Owned::Event(e) => Item::Event(e),
                    Owned::Reminder(r) => Item::Reminder(r),
                };
                out.extend(self.chip(&item, *day, (left + col_w * c as f32 + 2., top + 12. * n as f32), col_w - 4.));
            }
            if all.len() > shown {
                out.push(words(crate::i18n::tf("{n} more", &[("n", &(all.len() - shown))]), (left + col_w * c as f32 + 11., top + 12. * shown as f32), col_w - 12., 7.5, GRAY));
            }
            most = most.max(shown + usize::from(all.len() > shown));
        }
        top + 12. * most as f32
    }

    fn week_sheet(&self, (w, h): (f32, f32)) -> Vec<Mark> {
        let first = self.week_of(self.main.day);
        let days: Vec<Day> = (0..7).map(|n| first.plus(n)).collect();
        let mut out = self.title(format!("{} – {}", day_text(Shape::Medium, days[0]), day_text(Shape::Medium, days[6])), w);
        let (left, wide) = (EDGE + 44., w - 2. * EDGE - 44.);
        for (c, day) in days.iter().enumerate() {
            let x = left + wide / 7. * c as f32;
            out.push(bold(words(format!("{} {}", day_text(Shape::WeekdayShort, *day), day.day), (x + 3., EDGE + 26.), 44., 10., BLACK)));
            if let Some((word, marked)) = self.day_word(*day) {
                out.push(words(word, (x + 48., EDGE + 28.), wide / 7. - 50., 7.5, if marked { PINK } else { GRAY }));
            }
        }
        if self.cfg.calendar.week_numbers {
            out.push(words(self.week_number(first).to_string(), (EDGE, EDGE + 27.), 30., 9., FAINT));
        }
        let foot = self.untimed(&days, left, EDGE + 42., wide, &mut out);
        self.hours(&days, (left, foot + 8.), (wide, h - foot - 8. - EDGE), &mut out);
        out
    }

    fn day_sheet(&self, (w, h): (f32, f32)) -> Vec<Mark> {
        let day = self.main.day;
        let mut out = self.title(day_text(Shape::Long, day), w);
        if let Some(other) = crate::second::full(self.second(), day) {
            out.push(words(other, (EDGE, EDGE + 20.), w - 2. * EDGE, 10., GRAY));
        }
        let left = EDGE + 44.;
        let foot = self.untimed(&[day], left, EDGE + 40., w - left - EDGE, &mut out);
        self.hours(&[day], (left, foot + 10.), (w - left - EDGE, h - foot - 10. - EDGE), &mut out);
        out
    }

    fn year_sheet(&self, (w, h): (f32, f32)) -> Vec<Mark> {
        let year = self.main.day.year;
        let mut out = self.title(year.to_string(), w);
        let (gap, top) = (22., EDGE + 30.);
        let (month_w, month_h) = ((w - 2. * EDGE - 3. * gap) / 4., (h - top - EDGE) / 3.);
        let letters = crate::sys::weekday_letters();
        for m in 1..=12u8 {
            let (c, r) = (f32::from((m - 1) % 4), f32::from((m - 1) / 4));
            let (x, y) = (EDGE + (month_w + gap) * c, top + month_h * r);
            let first = Day::new(year, m, 1);
            out.push(bold(words(day_text(Shape::MonthName, first), (x + 4., y), month_w, 11., BLACK)));
            let cell = month_w / 7.;
            for n in 0..7usize {
                let letter = letters.get((n + usize::from(self.week_start())) % 7).cloned().unwrap_or_default();
                out.push(set(words(letter, (x + cell * n as f32, y + 17.), cell, 7., FAINT), Align::Middle));
            }
            for (n, day) in grid(first, self.week_start()).into_iter().enumerate().filter(|(_, d)| d.month == m) {
                let (cx, cy) = (x + cell * (n % 7) as f32, y + 28. + 18. * (n / 7) as f32);
                out.push(set(words(day.day.to_string(), (cx, cy), cell, 9., BLACK), Align::Middle));
                let mut inks: Vec<Ink> = Vec::new();
                for item in on_day(&self.events, &self.reminders, day) {
                    let ink = self.ink_of(item.source());
                    if inks.len() < 3 && !inks.contains(&ink) {
                        inks.push(ink);
                    }
                }
                let across = inks.len() as f32 * 3.5 - 1.;
                out.extend(inks.iter().enumerate().map(|(i, ink)| Mark::Fill { x: cx + (cell - across) / 2. + 3.5 * i as f32, y: cy + 11.5, w: 2.5, h: 2.5, r: 1.25, ink: *ink }));
            }
        }
        out
    }

    fn reminder_sheets(&self, (w, h): (f32, f32)) -> Vec<Vec<Mark>> {
        let list = self.main.list.clone();
        let today = self.today;
        let shown: Vec<Reminder> = self.reminders.iter().filter(|r| !r.done && match list.as_str() {
            "today" => r.due.is_some_and(|d| d.on() <= today),
            "scheduled" => r.due.is_some(),
            "all" => true,
            id => r.source == id,
        }).cloned().collect();
        let title = match list.as_str() {
            "today" => crate::i18n::t("Today").to_string(),
            "scheduled" => crate::i18n::t("Scheduled").to_string(),
            "all" => crate::i18n::t("Reminders").to_string(),
            id => self.source(id).map(|s| s.title.clone()).unwrap_or_default(),
        };
        let mut pages = vec![self.title(title, w)];
        let mut y = EDGE + 34.;
        let wide = w - 2. * EDGE;
        // A new sheet where what comes next has no room on this one.
        let room = |tall: f32, y: &mut f32, pages: &mut Vec<Vec<Mark>>| {
            if *y + tall > h - EDGE {
                pages.push(Vec::new());
                *y = EDGE;
            }
        };
        for (group, all) in groups(&shown, today) {
            room(46., &mut y, &mut pages);
            pages.last_mut().expect("a sheet").push(bold(words(group_name(group), (EDGE, y), wide, 10., GRAY)));
            y += 18.;
            for r in all {
                let notes = r.notes.as_deref().map(|n| toki_core::agenda::notes(n).0).and_then(|n| n.lines().map(str::trim).find(|l| !l.is_empty()).map(String::from));
                let tall = if notes.is_some() { 32. } else { 21. };
                room(tall, &mut y, &mut pages);
                let page = pages.last_mut().expect("a sheet");
                page.push(Mark::Ring { x: EDGE + 1., y: y + 1.5, d: 10., ink: self.ink_of(&r.source) });
                let when = r.due.map(|d| format!("{}{}", day_text(if d.year == today.year { Shape::Short } else { Shape::ShortYear }, d.on()), d.minute().map(|m| format!(" {}", time_text(m))).unwrap_or_default()));
                page.push(words(marked_title(r), (EDGE + 18., y), wide - 130., 11., BLACK));
                if let Some(when) = when {
                    page.push(set(words(when, (EDGE + wide - 110., y + 1.), 110., 9., GRAY), Align::Right));
                }
                if let Some(notes) = notes {
                    page.push(words(notes, (EDGE + 18., y + 14.), wide - 18., 9., GRAY));
                }
                y += tall - 4.;
                page.push(across(EDGE + 18., y, wide - 18.));
                y += 6.;
            }
            y += 8.;
        }
        pages
    }

    /// The page shown put through the system's printing.
    pub(crate) fn print_page(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.end_detail(cx);
        let sheets = self.sheets(crate::sys::paper());
        // Its panel runs a loop of its own, which draws this window: not
        // from inside a draw or an event of it.
        let handle = window.window_handle();
        let me = cx.weak_entity();
        cx.defer(move |cx| {
            let done = handle.update(cx, |_, window, _| crate::sys::print(window, &sheets)).unwrap_or(Ok(()));
            if let Err(why) = done {
                let _ = me.update(cx, |this, cx| {
                    this.say(crate::i18n::tf("It could not be printed: {why}", &[("why", &why)]));
                    cx.notify();
                });
            }
        });
    }
}
