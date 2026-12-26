//! A list of days: one month's, between the ways to the months beside it.
//! What a date in the editor drops, and what Go to Date asks with. While it
//! is open the keyboard is its own (`by_key`): the arrows go along the days
//! and the weeks, Page Up and Down the months, Return takes the day they are
//! on, and Escape puts the list away.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use toki_core::day::{grid, Day};

use crate::fonts::words;
use crate::sys::{day_text, Shape};
use crate::widgets::{hover_layer, lit, lively, swallow_click};

/// A day of the list.
pub const CELL_W: f32 = 30.;
pub const CELL_H: f32 = 28.;
/// The list, its room round the days and its edge in.
pub const DAYS_W: f32 = CELL_W * 7. + 16. + 2.;

/// What a key does in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Struck {
    /// The keys are on this day now.
    To(Day),
    Take,
    Away,
    /// Nothing, and what is under the list does not have it either.
    None,
    /// A shortcut of the app's: the list goes, and it does what it does.
    Past,
}

/// What a key does with the keys on `at`.
pub fn by_key(at: Day, key: &Keystroke) -> Struck {
    let m = &key.modifiers;
    if m.platform || m.control || m.function {
        return Struck::Past;
    }
    match key.key.as_str() {
        "left" => Struck::To(at.plus(-1)),
        "right" => Struck::To(at.plus(1)),
        "up" => Struck::To(at.plus(-7)),
        "down" => Struck::To(at.plus(7)),
        "pageup" => Struck::To(at.plus_months(-1)),
        "pagedown" => Struck::To(at.plus_months(1)),
        "enter" | "space" => Struck::Take,
        "escape" => Struck::Away,
        _ => Struck::None,
    }
}

/// How the list stands: its month, the day chosen, the one the keys are on.
pub struct Look {
    pub month: Day,
    pub chosen: Option<Day>,
    pub on: Option<Day>,
    pub today: Day,
    pub week_start: u8,
    /// It takes presses: not one going away.
    pub live: bool,
}

/// `step` goes so many months on, and `pick` takes a day.
#[allow(clippy::type_complexity)]
pub fn list<V: 'static>(name: &'static str, look: Look, step: Rc<dyn Fn(&mut V, i32, &mut Context<V>)>, pick: Rc<dyn Fn(&mut V, Day, &mut Context<V>)>, cx: &mut Context<V>) -> Div {
    let theme = cx.theme().clone();
    let Look { month, chosen, on: keyed, today, week_start, live } = look;
    let step = |icon: &'static str, by: i32, cx: &mut Context<V>| {
        let key = format!("{name}-step-{by}");
        let step = step.clone();
        div()
            .id(ElementId::Name(key.clone().into()))
            .relative()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(6.))
            .cursor_pointer()
            .bg(theme.foreground.opacity(0.07 * lit(&key)))
            .child(Icon::default().path(lively(&key, icon)).with_size(px(13.)).text_color(theme.muted_foreground))
            .child(hover_layer(key))
            .when(live, |d| {
                d.on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    step(this, by, cx);
                }))
            })
    };
    let head = h_flex().h(px(28.)).items_center().justify_between().child(step("icons/chevron-left.svg", -1, cx)).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(words(day_text(Shape::Month, month)))).child(step("icons/chevron-right.svg", 1, cx));
    let letters = crate::sys::weekday_letters();
    let week = h_flex().children((0..7).map(|n| div().w(px(CELL_W)).flex().justify_center().text_size(px(10.5)).text_color(theme.muted_foreground).child(words(letters.get((n + usize::from(week_start)) % 7).cloned().unwrap_or_default()))));
    let all = grid(month, week_start);
    let rows = all.chunks(7).map(|row| {
        h_flex().children(row.iter().map(|day| {
            let day = *day;
            let key = format!("{name}-pick-{}", day.number());
            let (on, here, inside) = (chosen == Some(day), day == today, day.month == month.month);
            let ground = if on { theme.primary } else { theme.foreground.opacity(0.07 * lit(&key)) };
            let pick = pick.clone();
            div()
                .id(ElementId::Name(key.clone().into()))
                .relative()
                .w(px(CELL_W))
                .h(px(CELL_H))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .child(hover_layer(key))
                // The one the keys are on has a ring of the accent.
                .child(div().absolute().size(px(24.)).rounded_full().bg(ground).when(keyed == Some(day), |d| d.border_2().border_color(theme.link)))
                .child(div().relative().text_size(px(12.)).text_color(if on { theme.primary_foreground } else if here { theme.link } else { theme.foreground }).when(here && !on, |d| d.font_weight(FontWeight::BOLD)).when(!inside && !on, |d| d.opacity(0.4)).child(day.day.to_string()))
                .when(live, |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        pick(this, day, cx);
                    }))
                })
        }))
    });
    v_flex().w(px(DAYS_W - 2.)).p(px(8.)).gap(px(2.)).child(head).child(week).children(rows)
}

#[cfg(test)]
mod tests {
    use super::{by_key, Day, Keystroke, Struck};

    #[test]
    fn the_keys_go_along_the_days() {
        let of = |k: &str| by_key(Day::new(2027, 1, 31), &Keystroke::parse(k).unwrap());
        assert_eq!((of("right"), of("up"), of("pagedown")), (Struck::To(Day::new(2027, 2, 1)), Struck::To(Day::new(2027, 1, 24)), Struck::To(Day::new(2027, 2, 28))));
        assert_eq!((of("enter"), of("escape"), of("a"), of("cmd-t")), (Struck::Take, Struck::Away, Struck::None, Struck::Past));
    }
}
