//! Go to Date: a card under the main window's title, with a field a date is
//! typed in as the person writes one, and the month it is in. What is typed
//! shows in the month at once; Return, or a press on a day, goes there. The
//! arrows step the day, Escape or a second press on the title puts it away.

use std::cell::Cell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{v_flex, ActiveTheme as _};

use toki_core::day::{month_from, parse_day, Day};

use crate::days::{by_key, list, Look, Struck, DAYS_W};
use crate::i18n::t;
use crate::sys::{day_text, Shape};
use crate::toki::Toki;
use crate::widgets::MENU_OUT;

#[derive(Clone)]
pub(crate) struct GoTo {
    input: Entity<InputState>,
    /// The day it would go to, and the month shown.
    on: Day,
    month: Day,
    stand: crate::menu::Stand,
    born: Rc<Cell<Option<Instant>>>,
    _keys: Rc<Subscription>,
}

/// The months' names in the window's language and in English, for a date
/// typed with one.
fn month_names() -> Vec<Vec<String>> {
    const ENGLISH: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    (1..=12u8).map(|m| vec![day_text(Shape::MonthName, Day::new(2026, m, 1)), ENGLISH[usize::from(m) - 1].to_string()]).collect()
}

impl Toki {
    /// The card opened under the title, or put away.
    pub(crate) fn go_to_date(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.main.goto.is_some() {
            self.shut_goto(window, cx);
            return;
        }
        if !self.is_calendar() {
            self.main_mode(false, cx);
        }
        self.leave_detail(cx);
        self.menus.close(cx);
        let places = self.main.places.borrow();
        let Some(under) = ["main:title", "main:nav"].iter().find_map(|k| places.get(*k).copied()).filter(|b| b.size.width > px(0.)) else { return };
        drop(places);
        let day = self.main.day;
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(day_text(Shape::ShortYear, day)));
        cx.subscribe_in(&input, window, |this, input, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => {
                let typed = input.read(cx).value().to_string();
                let near = this.main.day;
                if let (Some(g), Some(day)) = (this.main.goto.as_mut(), parse_day(&typed, near, crate::sys::day_first(), &month_names())) {
                    (g.on, g.month) = (day, month_from(day, 0));
                }
                cx.notify();
            }
            InputEvent::PressEnter { .. } => this.goto_go(window, cx),
            _ => {}
        })
        .detach();
        // The arrows are the days'; every other key is the field's.
        let (view, home) = (cx.weak_entity(), window.window_handle());
        let keys = cx.intercept_keystrokes(move |k, window, cx| {
            if home != window.window_handle() {
                return;
            }
            let _ = view.update(cx, |this, cx| {
                let Some(on) = this.main.goto.as_ref().map(|g| g.on) else { return };
                let along = matches!(k.keystroke.key.as_str(), "up" | "down" | "pageup" | "pagedown") || matches!(k.keystroke.key.as_str(), "left" | "right") && this.main.goto.as_ref().is_some_and(|g| g.input.read(cx).value().is_empty());
                match by_key(on, &k.keystroke) {
                    Struck::To(day) if along => {
                        cx.stop_propagation();
                        if let Some(g) = this.main.goto.as_mut() {
                            (g.on, g.month) = (day, month_from(day, 0));
                        }
                        cx.notify();
                    }
                    Struck::Away => {
                        cx.stop_propagation();
                        this.shut_goto(window, cx);
                    }
                    _ => {}
                }
            });
        });
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        self.main.goto = Some(GoTo { input, on: day, month: month_from(day, 0), stand: crate::menu::Stand::by(under, under.left(), false).staying(), born: Rc::default(), _keys: Rc::new(keys) });
        cx.notify();
    }

    pub(crate) fn shut_goto(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(g) = self.main.goto.take() else { return };
        self.main.goto_gone = Some((g, Instant::now()));
        let focus = self.main.focus.clone();
        window.focus(&focus, cx);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MENU_OUT + Duration::from_millis(20)).await;
            let _ = this.update(cx, |this, cx| {
                this.main.goto_gone = None;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn goto_go(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(day) = self.main.goto.as_ref().map(|g| g.on) else { return };
        self.shut_goto(window, cx);
        if (1901..2100).contains(&day.year) {
            self.main_choose(day, cx);
        }
    }

    pub(crate) fn render_goto(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (g, going) = match (&self.main.goto, &self.main.goto_gone) {
            (Some(g), _) => (g.clone(), None),
            (None, Some((g, at))) if at.elapsed() < MENU_OUT => (g.clone(), Some(at.elapsed())),
            _ => return None,
        };
        let theme = cx.theme().clone();
        let field = div().mx(px(8.)).mt(px(8.)).h(px(30.)).px(px(9.)).flex().items_center().rounded(px(8.)).bg(gpui_component::input::ground(&theme)).text_size(px(13.)).child(Input::new(&g.input).appearance(false).bordered(false).px_0());
        let look = Look { month: g.month, chosen: Some(g.on), on: None, today: self.today, week_start: self.week_start(), live: going.is_none() };
        let days = list(
            "main-goto",
            look,
            Rc::new(|this: &mut Self, by, cx: &mut Context<Self>| {
                if let Some(g) = this.main.goto.as_mut() {
                    g.month = month_from(g.month, by);
                }
                cx.notify();
            }),
            Rc::new(|this: &mut Self, day, cx: &mut Context<Self>| {
                if let Some(g) = this.main.goto.as_mut() {
                    g.on = day;
                }
                // Its window is the one this is drawn in.
                if let Some(h) = this.main.window {
                    let me = cx.weak_entity();
                    cx.defer(move |cx| {
                        let _ = h.update(cx, |_, window, cx| {
                            let _ = me.update(cx, |this, cx| this.goto_go(window, cx));
                        });
                    });
                }
            }),
            cx,
        );
        let body = v_flex().w(px(DAYS_W)).child(field).child(days);
        let close = Rc::new(|this: &mut Self, cx: &mut Context<Self>| {
            if let Some(h) = this.main.window {
                let me = cx.weak_entity();
                cx.defer(move |cx| {
                    let _ = h.update(cx, |_, window, cx| {
                        let _ = me.update(cx, |this, cx| this.shut_goto(window, cx));
                    });
                });
            }
        });
        Some(crate::menu::float(body, &g.stand, &g.born, going, close, cx))
    }

    /// For a script: a date typed in the card.
    pub(crate) fn probe_goto(&mut self, typed: &str, window: &mut Window, cx: &mut Context<Self>) {
        if self.main.goto.is_none() {
            self.go_to_date(window, cx);
        }
        let Some(input) = self.main.goto.as_ref().map(|g| g.input.clone()) else { return };
        let typed = typed.replace('+', " ");
        input.update(cx, |s, cx| s.set_value(typed.clone(), window, cx));
        if let (Some(g), Some(day)) = (self.main.goto.as_mut(), parse_day(&typed, self.main.day, crate::sys::day_first(), &month_names())) {
            (g.on, g.month) = (day, month_from(day, 0));
        }
        cx.notify();
    }
}

/// The words of the title's tooltip.
pub(crate) fn tip_words() -> &'static str {
    t("Go to Date (⌘⇧T)")
}
