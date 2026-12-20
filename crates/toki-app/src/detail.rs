//! A row's details: a small window beside the calendar, its arrow at the
//! row, with what the event or the reminder is, when, where, and its notes
//! whole, every link in them one that opens.
//!
//! It comes without the keyboard, which stays with the calendar, and takes
//! it only when pressed. It goes at the next press on the calendar, when
//! the list under it moves, and with the calendar. It is as tall as what it
//! holds: opened unseen at the most it may be, measured as it is first
//! drawn, put in its place at that height, and only then faded in.

use std::cell::Cell;
use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Root, Sizable as _, Theme};

use toki_core::agenda::{notes, place_links, with_links, web_link, Event, Group, Link, Reminder};

use crate::bubble::{Bubble, Fade, Side, ARROW_H, ARROW_W, GO, RADIUS, SHADE};
use crate::card::{cut_edges, group_name, lay, line, marked_title, named, seen, CARD_W, SIDE};
use crate::fonts::words;
use crate::i18n::t;
use crate::sys::{day_text, links_in, time_text, Backing, Shape};
use crate::toki::{color, event_key, row_key, Escape, Toki};

/// The details' own keys, bound only while their window has the keyboard.
pub const CONTEXT: &str = "Detail";

const WIDE: f32 = 330.;
const MOST_H: f32 = 520.;
const PAD: f32 = 16.;
/// How far past the calendar's edge the arrow's tip reaches: to the rows.
const REACH: f32 = 6.;
/// The window past the arrow's tip, for its shadow: no more than the
/// calendar's own margin, whose days it would stand over.
const PAST: f32 = 6.;

/// The details that are open: their row, their view, and the window once
/// it is there.
pub struct Opened {
    pub key: String,
    view: Entity<Detail>,
    pub window: Option<WindowHandle<Root>>,
}

impl Opened {
    /// For a script: the links in them and what each opens.
    pub fn say_links(&self, cx: &App) {
        let said = &self.view.read(cx).said;
        for w in [Some(&said.title), said.place.as_ref(), said.notes.as_ref(), said.url.as_ref()].into_iter().flatten() {
            for l in w.links.iter().take(12) {
                eprintln!("toki: link [{}] {}", &w.text[l.at.clone()], l.url);
            }
        }
    }
}

/// What the details are of, kept as it was should it go meanwhile.
#[derive(Clone)]
enum Thing {
    Event(Box<Event>),
    Reminder(Box<Reminder>),
}

/// What a person wrote, with the links found in it. Found once, before the
/// details open and away from the window's thread: the system is asked, 20 ms
/// for the longest notes, and a frame asks nothing.
#[derive(Default)]
struct Written {
    text: String,
    links: Vec<Link>,
}

impl Written {
    fn of(text: String) -> Self {
        Self { links: links_in(&text), text }
    }

    fn draw(&self, id: &'static str, theme: &Theme) -> AnyElement {
        words(self.text.clone()).links(id, self.links.clone(), theme.link).into_any_element()
    }
}

/// The parts of it a person wrote.
#[derive(Default)]
struct Said {
    title: Written,
    place: Option<Written>,
    notes: Option<Written>,
    url: Option<Written>,
}

impl Said {
    fn of(thing: &Thing) -> Self {
        let (title, place, said, url) = match thing {
            Thing::Event(e) => (named(e.title.clone()), e.location.as_deref().map(|l| (l, e.on_map)), &e.notes, &e.url),
            Thing::Reminder(r) => (marked_title(r), None, &r.notes, &r.url),
        };
        let place = place.map(|(l, on_map)| {
            // A place from a map has its name and its address on two lines.
            let text = notes(l).0.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(", ");
            Written { links: place_links(&text, links_in(&text), on_map), text }
        });
        let said = said.as_deref().map(notes).filter(|(n, _)| !n.is_empty());
        // Many programs write the same link in the notes and as the link.
        let url = url.as_deref().map(web_link).filter(|u| !said.as_ref().is_some_and(|(n, l)| n.contains(u.as_str()) || l.iter().any(|l| l.url == *u)));
        Self {
            title: Written::of(title),
            place: place.filter(|p| !p.text.is_empty()),
            notes: said.map(|(text, links)| Written { links: with_links(links, links_in(&text)), text }),
            url: url.map(|u| Written { links: vec![Link { at: 0..u.len(), url: u.clone() }], text: u }),
        }
    }
}

pub struct Detail {
    toki: WeakEntity<Toki>,
    thing: Thing,
    said: Said,
    /// The row's middle and the card's left, on the screens; the first y
    /// and the last the card may take there.
    row: f32,
    card_x: f32,
    screen: (f32, f32),
    side: Side,
    /// How tall what it holds is, once drawn, and the height and the top
    /// the window was given for it.
    holds: Rc<Cell<f32>>,
    placed: Option<(f32, f32)>,
    fade: Fade,
    alpha_set: Cell<Option<f32>>,
    backing: Option<Option<Backing>>,
    focus: FocusHandle,
    scroll: ScrollHandle,
}

impl Toki {
    /// The details of a row, beside it: at the calendar's left, or its
    /// right where the screen has no room there.
    pub(crate) fn open_detail(&mut self, key: String, cx: &mut Context<Self>) {
        self.close_detail(cx);
        let thing = match (self.events.iter().find(|e| event_key(e) == key), self.reminders.iter().find(|r| row_key(r) == key)) {
            (Some(e), _) => Thing::Event(Box::new(e.clone())),
            (_, Some(r)) => Thing::Reminder(Box::new(r.clone())),
            _ => return,
        };
        let Some(at) = self.places.borrow().get(&key).copied() else { return };
        let (card_x, card_y) = self.card_at;
        let middle = point(px(card_x + CARD_W / 2.), px(card_y));
        let displays = cx.displays();
        let Some(display) = displays.iter().find(|d| d.bounds().contains(&middle)).or(displays.first()).cloned() else { return };
        let (b, seen) = (display.bounds(), display.visible_bounds());
        let screen = (f32::from(seen.top()) + SIDE, f32::from(seen.bottom()) - SIDE);
        let side = if card_x + REACH - ARROW_H - WIDE - SIDE >= f32::from(b.left()) { Side::Right } else { Side::Left };
        // The row's middle, kept to what of it the card shows.
        let top = card_y - ARROW_H;
        let row = (top + f32::from(at.center().y)).clamp(card_y + RADIUS, card_y + self.tall.to - RADIUS);
        let weak = cx.entity().downgrade();
        let wrote = thing.clone();
        let said = cx.background_spawn(async move { Said::of(&wrote) });
        let view = cx.new(|cx| Detail { toki: weak.clone(), thing, said: Said::default(), row, card_x, screen, side, holds: Rc::default(), placed: None, fade: Fade::coming(), alpha_set: Cell::new(None), backing: None, focus: cx.focus_handle(), scroll: ScrollHandle::new() });
        let most = MOST_H.min(screen.1 - screen.0);
        let place = view.read(cx).frame(most, screen.0);
        let bounds = Bounds::new(place.origin - b.origin, place.size);
        self.detail = Some(Opened { key: key.clone(), view: view.clone(), window: None });
        let display = display.id();
        // After this update: opening draws the window, which reads `Toki`.
        cx.spawn(async move |this, cx| {
            let said = said.await;
            view.update(cx, |d, _| d.said = said);
            let opened = cx.update(|cx| {
                // Put away again before it opened.
                if !this.read_with(cx, |m, _| m.detail.as_ref().is_some_and(|d| d.view == view)).unwrap_or(false) {
                    return None;
                }
                let shown = view.clone();
                cx.open_window(
                    WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(bounds)),
                        titlebar: None,
                        focus: false,
                        show: true,
                        kind: WindowKind::PopUp,
                        is_movable: false,
                        is_resizable: false,
                        is_minimizable: false,
                        display_id: Some(display),
                        window_background: WindowBackgroundAppearance::Transparent,
                        app_id: Some("Toki".into()),
                        ..Default::default()
                    },
                    move |window, cx| {
                        crate::sys::float_card_window(window);
                        cx.new(|cx| Root::new(shown, window, cx).bg(transparent_black()))
                    },
                )
                .map_err(|e| eprintln!("toki: the details could not open: {e}"))
                .ok()
            });
            let Some(handle) = opened else { return };
            let held = this.update(cx, |m, _| match &mut m.detail {
                Some(d) if d.view == view => {
                    d.window = Some(handle);
                    true
                }
                _ => false,
            });
            let _ = handle.update(cx, |_, window, cx| {
                if !held.unwrap_or(false) {
                    window.remove_window();
                    return;
                }
                let focus = view.read(cx).focus.clone();
                window.focus(&focus, cx);
                view.update(cx, |_, cx| {
                    cx.observe_window_activation(window, move |this: &mut Detail, window, cx| {
                        if !window.is_window_active() {
                            let _ = this.toki.update(cx, |m, cx| m.lost_keyboard(cx));
                        }
                    })
                    .detach();
                });
            });
        })
        .detach();
        cx.notify();
    }

    /// The open details, if any, fading away. The keyboard goes back to the
    /// calendar if they had it.
    pub(crate) fn close_detail(&mut self, cx: &mut Context<Self>) {
        let Some(open) = self.detail.take() else { return };
        cx.notify();
        let Some(handle) = open.window else { return };
        let card = self.window.filter(|_| self.is_open());
        cx.spawn(async move |_, cx| {
            let had = handle.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false);
            if let Some(card) = card.filter(|_| had) {
                let _ = card.update(cx, |_, window, _| window.activate_window());
            }
            open.view.update(cx, |d, cx| {
                d.fade = d.fade.turned(0.);
                cx.notify();
            });
            cx.background_executor().timer(GO).await;
            let _ = handle.update(cx, |_, window, _| window.remove_window());
        })
        .detach();
    }
}

impl Detail {
    /// The window's place on the screens for a card this tall with its top
    /// here.
    fn frame(&self, h: f32, top: f32) -> Bounds<Pixels> {
        let (x, w) = match self.side {
            Side::Left => (self.card_x + CARD_W - REACH - PAST, PAST + ARROW_H + WIDE + SHADE),
            _ => (self.card_x + REACH - ARROW_H - WIDE - SHADE, SHADE + WIDE + ARROW_H + PAST),
        };
        Bounds::new(point(px(x), px(top - SHADE)), size(px(w), px(h + SHADE * 2.)))
    }

    /// What it is, when, where and the rest, in the order they are read.
    fn content(&self, toki: &Toki, theme: &Theme) -> Div {
        let source = match &self.thing {
            Thing::Event(e) => &e.source,
            Thing::Reminder(r) => &r.source,
        };
        let mut facts: Vec<Div> = Vec::new();
        if let Some(s) = toki.source(source) {
            let dot = div().size(px(8.)).rounded_full().bg(seen(color(s), theme)).into_any_element();
            facts.push(fact(dot, words(s.title.clone()).into_any_element()));
        }
        let icon = |path: &'static str| Icon::default().path(path).with_size(px(13.)).text_color(theme.muted_foreground).into_any_element();
        match &self.thing {
            Thing::Event(e) => {
                facts.push(fact(icon("icons/clock.svg"), when(e)));
                if e.canceled {
                    facts.push(fact(icon("icons/circle-x.svg"), words(t("Canceled")).into_any_element()));
                }
                if let Some((every, n)) = e.repeats {
                    facts.push(fact(icon("icons/refresh.svg"), words(group_name(Group::Each(every, n))).into_any_element()));
                }
                if let Some(place) = &self.said.place {
                    facts.push(fact(icon("icons/map-pin.svg"), place.draw("where", theme)));
                }
            }
            Thing::Reminder(r) => {
                if let Some(d) = r.due {
                    let time = d.minute().map(|m| format!(" {}", time_text(m))).unwrap_or_default();
                    facts.push(fact(icon("icons/clock.svg"), words(format!("{}{time}", day_text(Shape::Medium, d.on()))).into_any_element()));
                }
                if let Some((every, n)) = r.repeats {
                    facts.push(fact(icon("icons/refresh.svg"), words(group_name(Group::Each(every, n))).into_any_element()));
                }
            }
        }
        facts.extend(self.said.url.as_ref().map(|u| fact(icon("icons/link.svg"), u.draw("link", theme))));
        v_flex()
            .p(px(PAD))
            .child(div().text_size(px(15.)).line_height(px(20.)).font_weight(FontWeight::SEMIBOLD).child(self.said.title.draw("title", theme)))
            .child(v_flex().mt(px(8.)).gap(px(5.)).text_size(px(12.5)).line_height(px(18.)).text_color(theme.foreground.opacity(0.78)).children(facts))
            .children(self.said.notes.as_ref().map(|n| v_flex().mt(px(12.)).gap(px(12.)).text_size(px(13.)).line_height(px(19.)).child(div().h(px(1.)).bg(line(theme))).child(n.draw("notes", theme))))
    }
}

impl Render for Detail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let Some(toki) = self.toki.upgrade() else { return div().into_any_element() };
        let (content, font, glass) = {
            let m = toki.read(cx);
            (self.content(m, &theme), m.font.clone(), m.glass())
        };
        let most = MOST_H.min(self.screen.1 - self.screen.0);
        let holds = self.holds.get();
        let over = holds > most + 0.5;
        if holds > 0. {
            // Its middle at the row's, where the screen has the room.
            let h = holds.ceil().min(most);
            let top = (self.row - h / 2.).clamp(self.screen.0, (self.screen.1 - h).max(self.screen.0)).round();
            if self.placed != Some((h, top)) {
                self.placed = Some((h, top));
                crate::sys::set_window_frame(window, self.frame(h, top), cx);
            }
            // Seen from the first frame in its own place.
            if (f32::from(window.viewport_size().height) - h - SHADE * 2.).abs() < 1. {
                self.fade.begin();
            }
        }
        let (h, top) = self.placed.unwrap_or((most, self.screen.0));
        let alpha = self.fade.now();
        if self.alpha_set.replace(Some(alpha)) != Some(alpha) {
            crate::sys::set_window_alpha(window, alpha);
        }
        if !self.fade.done() {
            window.request_animation_frame();
        }
        let x = if self.side == Side::Left { PAST + ARROW_H } else { SHADE };
        let least = RADIUS + ARROW_W / 2.;
        let shape = Bubble { x, y: SHADE, w: WIDE, h, side: self.side, at: (self.row - top).clamp(least, (h - least).max(least)) };
        let frame = self.frame(h, top).size;
        let backing = self.backing.get_or_insert_with(|| Backing::new(window));
        let shape = lay(shape, (f32::from(frame.width), f32::from(frame.height)), glass, backing.as_ref(), &theme);
        let (holds, entity) = (self.holds.clone(), cx.entity().downgrade());
        let measured = canvas(
            move |b, _, cx| {
                let h = f32::from(b.size.height);
                if (holds.replace(h) - h).abs() > 0.5 {
                    let _ = entity.update(cx, |_, cx| cx.notify());
                }
            },
            |_, _, _, _| {},
        );
        div()
            .size_full()
            .relative()
            .key_context(CONTEXT)
            .track_focus(&self.focus)
            .font(font)
            .text_color(theme.foreground)
            .on_action(cx.listener(|this, _: &Escape, _, cx| this.shut(cx)))
            .on_action(cx.listener(|this, _: &crate::CloseWindow, _, cx| this.shut(cx)))
            .child(shape)
            .child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(SHADE))
                    .w(px(WIDE))
                    .h(px(h))
                    .overflow_hidden()
                    .child(div().id("detail-body").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(content.relative().flex_shrink_0().child(measured.absolute().inset_0())))
                    .when(over, |d| d.children(cut_edges(&self.scroll, glass, px(RADIUS - 1.), &theme)).vertical_scrollbar(&self.scroll)),
            )
            .into_any_element()
    }
}

impl Detail {
    fn shut(&mut self, cx: &mut Context<Self>) {
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| m.close_detail(cx));
        });
    }
}

/// A line of the details: its mark in a column of its own, and what it
/// says.
fn fact(mark: AnyElement, words: AnyElement) -> Div {
    h_flex().items_start().gap(px(8.)).child(div().w(px(14.)).h(px(18.)).flex_shrink_0().flex().items_center().justify_center().child(mark)).child(div().flex_1().min_w_0().child(words))
}

/// When an event is: the day on a line of its own and the hours under it,
/// or each end on its own.
fn when(e: &Event) -> AnyElement {
    let last = e.last_day();
    let day = |d| day_text(Shape::Medium, d);
    let (from, to) = (time_text(e.from.minute), time_text(e.to.minute));
    let long = crate::sys::lasting_text(e.end - e.start).map(|l| format!(" ({l})")).unwrap_or_default();
    let one = e.from.day == last;
    let lines = if e.all_day {
        vec![if one { day(last) } else { format!("{} – {}", day(e.from.day), day(last)) }, t("All day").to_string()]
    } else if e.end <= e.start {
        vec![day(last), from]
    } else if one {
        vec![day(last), format!("{from} – {to}{long}")]
    } else {
        vec![format!("{} {from} –", day(e.from.day)), format!("{} {to}{long}", day(e.to.day))]
    };
    v_flex().children(lines.into_iter().map(words)).into_any_element()
}
