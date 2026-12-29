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
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Root, Sizable as _, Theme};

use toki_core::agenda::{notes, place_links, with_links, web_link, Event, Link, Reminder, Reply};

use crate::begun::Begun;
use crate::bubble::{Bubble, Fade, Side, ARROW_H, ARROW_W, GO, RADIUS, SHADE};
use crate::card::{cut_edges, lay, line, named, seen, CARD_W, SIDE};
use crate::edit::{alert_name, due_alert_name, Draft, Editor, Sources, Target};
use crate::fonts::words;
use crate::over::Part;
use crate::i18n::t;
use crate::sys::{day_text, links_in, time_text, Backing, Shape};
use crate::toki::{color, event_key, row_key, Escape, Toki};
use crate::widgets::{Lights as _, choice_pill, hover_layer, lit, small_pill, swallow_click, Motion, Press};

actions!(toki_detail, [SaveEdit, EditThing, DeleteThing, NextField, PrevField]);

/// The details' own keys, bound only while their window has the keyboard.
pub const CONTEXT: &str = "Detail";

const WIDE: f32 = 344.;
const MOST_H: f32 = 660.;
pub(crate) const PAD: f32 = 16.;
/// The room round the calendar's list in its window, for its shadow.
const MENU_PAD: f32 = 16.;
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
    /// Where they stand, for the editor to open in their place.
    beside: Beside,
    /// What keeps them by it in the main window, that window's size at its
    /// last draw, and when that last changed.
    hung: Hung,
    seen: Option<Size<Pixels>>,
    resized: Option<Instant>,
    /// How many draws that change is still owed.
    owed: u8,
    /// Hears the editor change, to write down what is begun in it.
    _changes: Option<Subscription>,
}

impl Opened {
    /// The window of the list its calendar drops, while it is open.
    pub fn sources_window(&self, cx: &App) -> Option<AnyWindowHandle> {
        self.view.read(cx).sources_window.map(Into::into)
    }

    /// Whether they stand beside a place in the main window, or by the card.
    pub(crate) fn in_main(&self) -> bool {
        self.beside.main.is_some()
    }

    /// What was begun in their editor and is not saved (`begun.rs`).
    pub(crate) fn begun(&self, cx: &App) -> Option<Begun> {
        let d = self.view.read(cx);
        // Its window not there yet, what it is to come back with.
        if d.editor.is_none() {
            return d.reviving.clone();
        }
        d.editor.as_ref().filter(|e| e.written(cx)).map(|e| e.begun(self.key.clone(), cx))
    }

    /// The editor's times written again: the clock they are on is another.
    pub(crate) fn show_times(&self, cx: &mut App) {
        let (Some(window), view) = (self.window, self.view.clone()) else { return };
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| view.update(cx, |d, cx| d.show_times(window, cx)));
        });
    }

    /// For a script: scrolled that far down.
    pub fn scroll_to(&self, y: f32, cx: &mut App) {
        self.view.update(cx, |d, cx| {
            d.scroll.set_offset(point(px(0.), px(-y)));
            cx.notify();
        });
    }

    /// For a script: the editor's fields filled and its buttons pressed as
    /// a person does (`docs/probing.md`).
    pub fn probe(&self, name: &str, value: &str, cx: &mut App) {
        let (Some(window), view) = (self.window, self.view.clone()) else { return };
        let (name, value) = (name.to_string(), value.to_string());
        cx.defer(move |cx| {
            let _ = window.update(cx, |_, window, cx| view.update(cx, |d, cx| if d.arrival.is_some() { d.arrival_end(name == "save", cx) } else if d.info.is_some() { d.info_probe(&name, &value, window, cx) } else if d.over.is_some() || name == "over" { d.probe_over(&name, &value, window, cx) } else { d.probe(&name, &value, window, cx) }));
        });
    }

    /// A color the system's panel chose, for the calendar's info open.
    pub(crate) fn set_info_color(&self, color: [f32; 3], cx: &mut App) {
        self.view.update(cx, |d, cx| d.info_color(color, cx));
    }

    /// For a script: where their top stands on the screens.
    pub fn top(&self, cx: &App) -> Option<f32> {
        self.view.read(cx).placed.map(|(_, top)| top)
    }

    /// For a script: what of the main window they stand beside, and their
    /// card, on the screens.
    pub fn say_beside(&self, cx: &mut App) {
        let (Some(h), Beside { left, right, row, .. }, view) = (self.window, self.beside, self.view.clone()) else { return };
        cx.defer(move |cx| {
            let frame = h.update(cx, |_, window, _| window.bounds()).ok();
            let d = view.read(cx);
            let arrow = if d.side == Side::Left { "left" } else { "right" };
            eprintln!("toki: beside {left}..{right} at {row}, the card's arrow at its {arrow}, top {:?}, its window {frame:?}", d.placed.map(|(_, top)| top));
        });
    }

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

/// What the details hang beside, on the screens: its left and right edges,
/// the height their arrow points at, a point on its display, and whether
/// they would rather open at its left.
#[derive(Clone, Copy)]
pub(crate) struct Beside {
    pub left: f32,
    pub right: f32,
    pub row: f32,
    pub middle: Point<Pixels>,
    pub leftward: bool,
    /// Beside a place in the main window, there in it: the details are a part of it.
    pub main: Option<Bounds<Pixels>>,
}

impl Beside {
    /// A place in the main window, whose top left is at `origin` on the screens.
    pub(crate) fn main(origin: Point<Pixels>, at: Bounds<Pixels>, leftward: bool) -> Self {
        let middle = origin + at.center();
        Self { left: f32::from(origin.x + at.left()), right: f32::from(origin.x + at.right()), row: f32::from(middle.y), middle, leftward, main: Some(at) }
    }

    /// The display they are on, the first y and the last a card may take
    /// there, and the side of the card its arrow is on: the card on the side
    /// it would rather, where the screen has the room.
    fn room(&self, cx: &App) -> Option<(Rc<dyn PlatformDisplay>, (f32, f32), Side)> {
        let displays = cx.displays();
        let display = displays.iter().find(|d| d.bounds().contains(&self.middle)).or(displays.first()).cloned()?;
        let (b, seen) = (display.bounds(), display.visible_bounds());
        let left = self.left - ARROW_H - WIDE - SIDE >= f32::from(b.left());
        let right = self.right + ARROW_H + WIDE + SIDE <= f32::from(b.right());
        let side = if left && (self.leftward || !right) { Side::Right } else { Side::Left };
        Some((display, (f32::from(seen.top()) + SIDE, f32::from(seen.bottom()) - SIDE), side))
    }
}

/// What the details ask of a repeating event.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Asking {
    /// Which of its times to put away.
    Delete,
    /// Which what was written over (`over.rs`) is for.
    Words,
    /// Which go where one of them was carried (`carry.rs`).
    Carry,
}

/// What the details are of, kept as it was should it go meanwhile.
#[derive(Clone)]
pub(crate) enum Thing {
    Event(Box<Event>),
    Reminder(Box<Reminder>),
}

/// What a person wrote, with the links found in it. Found once, before the
/// details open and away from the window's thread: the system is asked, 20 ms
/// for the longest notes, and a frame asks nothing.
#[derive(Default)]
pub(crate) struct Written {
    pub(crate) text: String,
    links: Vec<Link>,
}

impl Written {
    fn of(text: String) -> Self {
        Self { links: links_in(&text), text }
    }

    /// Words just written over, the links that were in them known by their
    /// own: what is new in them is found meanwhile.
    pub(crate) fn again(text: &str, links: &[String]) -> Self {
        let links = links.iter().filter(|l| l.contains("://")).filter_map(|l| text.find(l.as_str()).map(|at| Link { at: at..at + l.len(), url: l.clone() })).collect();
        Self { text: text.to_string(), links }
    }

    /// The words of each link in it.
    pub(crate) fn link_words(&self) -> Vec<String> {
        self.links.iter().map(|l| self.text[l.at.clone()].to_string()).collect()
    }

    pub(crate) fn draw(&self, id: &'static str, theme: &Theme) -> AnyElement {
        words(self.text.clone()).links(id, self.links.clone(), theme.link).into_any_element()
    }
}

/// The parts of it a person wrote.
#[derive(Default)]
pub(crate) struct Said {
    pub title: Written,
    pub place: Option<Written>,
    pub notes: Option<Written>,
    url: Option<Written>,
}

impl Said {
    pub(crate) fn of(thing: &Thing) -> Self {
        let (title, place, said, url) = match thing {
            Thing::Event(e) => (named(e.title.clone()), e.location.as_deref().map(|l| (l, e.on_map)), &e.notes, &e.url),
            Thing::Reminder(r) => (named(r.title.clone()), None, &r.notes, &r.url),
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
    pub(crate) toki: WeakEntity<Toki>,
    pub(crate) thing: Option<Thing>,
    /// What is made or changed here, once the window is there to type in;
    /// the editor then.
    pending: Option<(Target, Option<Draft>, Draft)>,
    /// What was begun and left, come back in this editor once its window is
    /// there; and whether the person has not been in it since it came back.
    reviving: Option<Begun>,
    untouched: bool,
    pub(crate) editor: Option<Editor>,
    /// A calendar's or a list's info, once the window is there; what it
    /// opens with before.
    pending_info: Option<crate::info::InfoSeed>,
    pub(crate) info: Option<crate::info::Info>,
    /// The card of several events a file brought.
    pub(crate) arrival: Option<crate::arrive::Arrival>,
    /// A repeating event to put away or carried elsewhere: which of its
    /// times.
    pub(crate) asking: Option<Asking>,
    /// A part of it being written over where it stands, and what one of a
    /// repeating event holds until its times are chosen (`over.rs`).
    pub(crate) over: Option<crate::over::Over>,
    pub(crate) kept: Option<crate::over::Kept>,
    pub(crate) motion: Motion,
    pub(crate) said: Said,
    /// The row's middle and the card's left, on the screens; the first y
    /// and the last the card may take there.
    row: f32,
    /// The edges of what they hang beside, on the screens: the arrow
    /// reaches to one of them.
    left: f32,
    right: f32,
    screen: (f32, f32),
    side: Side,
    /// How tall what it holds is, once drawn, and the height and the top
    /// the window was given for it.
    holds: Rc<Cell<f32>>,
    placed: Option<(f32, f32)>,
    /// What they stand beside went elsewhere since, and the window is to go too.
    went: bool,
    /// Its top on the screens once it is seen, where it stays: what it holds
    /// grows and shrinks at its foot, and the editor opens on the details'
    /// own top.
    stays: Option<f32>,
    fade: Fade,
    alpha_set: Cell<Option<f32>>,
    backing: Option<Option<Backing>>,
    pub(crate) focus: FocusHandle,
    scroll: ScrollHandle,
    scrollers: Rc<crate::scroll::Scrollers>,
    /// Where its calendar's line was drawn, and the list it drops there:
    /// a small window of its own over the details, which keep their size.
    anchors: crate::widgets::Anchors,
    sources_window: Option<WindowHandle<Root>>,
    /// A press that put that list away, which the line it fell on is not
    /// to open again.
    shut_by_press: bool,
}

impl Toki {
    /// A press anywhere in the calendar or the main window puts a thing's
    /// details away, before the click it becomes is heard. Whose they were is
    /// kept, so that click on the same thing is their closing and does not
    /// open them again.
    pub(crate) fn press_puts_away(&mut self, cx: &mut Context<Self>) {
        self.pressed = self.detail.as_ref().map(|d| d.key.clone());
        self.close_detail(cx);
    }

    /// A click on a thing: whether its details are to open. Open already, a
    /// second press has them put away (its editor too, while nothing is
    /// written in it). An editor with words in it stays, whatever is pressed,
    /// and comes forward to say so.
    pub(crate) fn opens(&mut self, key: &str, cx: &mut Context<Self>) -> bool {
        let shut = self.pressed.take().as_deref() == Some(key);
        if self.detail_holds(cx) {
            self.show_held(cx);
            return false;
        }
        let same = self.detail.as_ref().is_some_and(|d| d.key == key);
        self.end_detail(cx);
        !shut && !same
    }

    /// Whether the editor open has anything in it not saved.
    pub(crate) fn detail_holds(&self, cx: &App) -> bool {
        self.detail_editing && self.detail.as_ref().is_some_and(|d| d.view.read(cx).holds(cx))
    }

    /// Whether what is open came back with words in it from before, and the
    /// person has not been in it since.
    pub(crate) fn detail_untouched(&self, cx: &App) -> bool {
        self.detail.as_ref().is_some_and(|d| d.view.read(cx).untouched)
    }

    /// The editor with words in it in front, the keyboard in it: what was asked
    /// for has to wait for it.
    pub(crate) fn show_held(&mut self, cx: &mut Context<Self>) {
        let Some((d, window)) = self.detail.as_ref().and_then(|d| d.window.map(|w| (d, w))) else { return };
        // Beside a place in the main window, that comes forward with it.
        let (view, under) = (d.view.clone(), self.main.window.filter(|_| d.in_main()));
        cx.defer(move |cx| {
            if let Some(under) = under {
                let _ = under.update(cx, |_, window, _| window.activate_window());
            }
            let _ = window.update(cx, |_, window, cx| {
                window.activate_window();
                view.update(cx, |d, cx| {
                    if let Some(e) = d.editor.as_ref().filter(|_| window.focused(cx).is_none_or(|f| f == d.focus)) {
                        e.focus_end(window, cx);
                    }
                });
            });
        });
    }

    /// The day, the page, the search or another thing gone to: the details go,
    /// the editor too while nothing is written in it. With words in it the page
    /// moves under it, and Save, Cancel and Escape alone end it.
    pub(crate) fn leave_detail(&mut self, cx: &mut Context<Self>) {
        if !self.detail_holds(cx) {
            self.end_detail(cx);
        }
    }

    /// The details of a row, beside it: at the calendar's left, or its
    /// right where the screen has no room there.
    pub(crate) fn open_detail(&mut self, key: String, cx: &mut Context<Self>) {
        self.open_panel(key, None, None, cx);
    }

    /// The editor beside the place named `place`: a row, a day's square,
    /// or the top of the list. Asked for again by what opened it, it is put
    /// away; by another, it gives way; with words in it, it stays.
    /// What its window has begun and not shown yet is what opens.
    pub(crate) fn open_editor(&mut self, place: String, target: Target, was: Option<Draft>, draft: Draft, cx: &mut Context<Self>) {
        let main = place.starts_with("main:") || self.main_anchor.is_some();
        if self.begun_waiting(main) {
            return self.show_begun(main, cx);
        }
        if self.detail_editing {
            if self.detail_holds(cx) {
                return self.show_held(cx);
            }
            let same = self.detail.as_ref().is_some_and(|d| d.key == place && d.view.read(cx).edits_as(&target, &draft));
            self.end_detail(cx);
            if same {
                return;
            }
        }
        self.open_panel(place, Some((target, was, draft)), None, cx);
    }

    /// A calendar's or a list's info beside the place named `place` in the
    /// main window's sidebar.
    pub(crate) fn open_info_at(&mut self, place: String, seed: crate::info::InfoSeed, cx: &mut Context<Self>) {
        let key = format!("info:{}", seed.source.id);
        let Some(beside) = self.main_beside(&place, cx).or_else(|| self.main_beside("main:new", cx)) else { return };
        self.open_with(key, beside, None, Some(seed), None, cx);
    }

    /// The card of several events a file brought (`arrive.rs`), beside the
    /// main window's button for something new.
    pub(crate) fn open_arrival(&mut self, cx: &mut Context<Self>) {
        let Some(beside) = self.main_beside("main:new", cx) else { return };
        self.open_with("arrival".into(), beside, None, None, None, cx);
    }

    /// A repeating event's details, asking which of its times to put away.
    pub(crate) fn open_asking(&mut self, key: String, cx: &mut Context<Self>) {
        self.open_panel(key, None, Some(Asking::Delete), cx);
    }

    fn open_panel(&mut self, key: String, edit: Option<(Target, Option<Draft>, Draft)>, asking: Option<Asking>, cx: &mut Context<Self>) {
        // The main window's: beside its place there.
        let place = self.main_anchor.clone().unwrap_or_else(|| key.clone());
        if let Some(beside) = self.main_beside(&place, cx) {
            self.open_beside(key, beside, edit, asking, cx);
            return;
        }
        let Some(beside) = self.card_beside(&key) else { return };
        self.open_beside(key, beside, edit, asking, cx);
    }

    /// Beside a place the card drew, on the screens.
    pub(crate) fn card_beside(&self, key: &str) -> Option<Beside> {
        let at = self.places.borrow().get(key).copied()?;
        let (card_x, card_y) = self.card_at;
        // The row's middle, kept to what of it the card shows.
        let top = card_y - ARROW_H;
        let row = (top + f32::from(at.center().y)).clamp(card_y + RADIUS, card_y + (self.tall.to - RADIUS).max(RADIUS));
        Some(Beside { left: card_x + REACH, right: card_x + CARD_W - REACH, row, middle: point(px(card_x + CARD_W / 2.), px(card_y)), leftward: true, main: None })
    }

    /// The details beside a place on the screens.
    pub(crate) fn open_beside(&mut self, key: String, beside: Beside, edit: Option<(Target, Option<Draft>, Draft)>, asking: Option<Asking>, cx: &mut Context<Self>) {
        self.open_with(key, beside, edit, None, asking, cx);
    }

    fn open_with(&mut self, key: String, beside: Beside, edit: Option<(Target, Option<Draft>, Draft)>, info: Option<crate::info::InfoSeed>, asking: Option<Asking>, cx: &mut Context<Self>) {
        if self.detail_holds(cx) {
            return self.show_held(cx);
        }
        self.end_detail(cx);
        let Some((display, screen, side)) = beside.room(cx) else { return };
        let reviving = self.reviving.take();
        let thing = Thing::of(&key, &self.events, &self.reminders);
        let arrival = self.arriving.take().map(crate::arrive::Arrival::new);
        if thing.is_none() && edit.is_none() && info.is_none() && arrival.is_none() {
            return;
        }
        let returned = reviving.is_some();
        let editing = edit.is_some() || arrival.is_some() || info.as_ref().is_some_and(|i| i.focus != crate::info::InfoFocus::Nothing);
        let informing = info.is_some();
        let focus_on = self.edit_focus.take();
        let stays = self.edit_top.take();
        self.detail_editing = editing;
        let Beside { left, right, row, main, .. } = beside;
        let main_window = main.and(self.main.window);
        let b = display.bounds();
        let weak = cx.entity().downgrade();
        let wrote = thing.clone();
        let said = cx.background_spawn(async move { wrote.as_ref().map(Said::of).unwrap_or_default() });
        let view = cx.new(|cx| Detail { toki: weak.clone(), thing, pending: edit, reviving, untouched: returned, editor: None, pending_info: info, info: None, arrival, asking, over: None, kept: None, motion: Motion::default(), said: Said::default(), row, left, right, screen, side, holds: Rc::default(), placed: None, went: false, stays, fade: Fade::coming(), alpha_set: Cell::new(None), backing: None, focus: cx.focus_handle(), scroll: ScrollHandle::new(), scrollers: Rc::default(), anchors: Default::default(), sources_window: None, shut_by_press: false });
        let most = MOST_H.min(screen.1 - screen.0);
        let place = view.read(cx).frame(most, screen.0);
        let bounds = Bounds::new(place.origin - b.origin, place.size);
        // What is written in its editor is written down (`begun.rs`).
        let changes = editing.then(|| cx.observe(&view, |this: &mut Self, _, cx| this.begun_changed(cx)));
        self.detail = Some(Opened { key: key.clone(), view: view.clone(), window: None, beside, hung: Hung::default(), seen: None, resized: None, owed: 0, _changes: changes });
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
                let under = main_window.and_then(|h| h.update(cx, |_, window, _| crate::sys::native(window)).ok().flatten());
                cx.open_window_sync(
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
                        if let Some(under) = &under {
                            crate::sys::hold_over(window, under);
                        }
                        // The editor's fields belong to this window.
                        shown.update(cx, |d, cx| {
                            if let Some((target, was, draft)) = d.pending.take() {
                                let mut editor = Editor::new(target, was, draft, window, cx);
                                if let Some(begun) = d.reviving.take() {
                                    editor.revive(begun);
                                }
                                d.editor = Some(editor);
                            }
                            if let Some(seed) = d.pending_info.take() {
                                d.info = Some(crate::info::Info::new(seed, window, cx));
                            }
                        });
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
                // What was begun comes back beside its window, which keeps the
                // keyboard: a person who opened it to look at the day goes on
                // as ever, and one press goes on writing.
                if returned {
                    view.update(cx, |d, cx| if let Some(e) = &d.editor { e.focus_end(window, cx) });
                }
                // The editor takes the keyboard: something new in its name, to be typed.
                if (editing || informing) && !returned {
                    window.activate_window();
                    view.update(cx, |d, cx| {
                        if let Some(e) = &d.editor {
                            e.focus_field(focus_on, window, cx);
                        }
                        if let Some(i) = &d.info {
                            i.take_focus(window, cx);
                        }
                    });
                }
                view.update(cx, |_, cx| {
                    cx.observe_window_activation(window, move |this: &mut Detail, window, cx| {
                        if window.is_window_active() {
                            this.untouched = false;
                        } else {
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

    /// Laid last in the main window while details stand beside a place in it
    /// (an event, a row, a day): where the place goes, by the window made
    /// another size or its page laid out anew, they go.
    pub(crate) fn detail_tie(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.detail.as_ref()?;
        let at = open.beside.main?;
        let (hung, view, this) = (open.hung.clone(), open.view.clone(), cx.weak_entity());
        let follow = canvas(move |_, window, cx| drop(this.update(cx, |m, cx| m.detail_follows(&view, hung.bounds(at), window, cx))), |_, _, _, _| ()).absolute().size_0();
        Some(hanging(&open.hung, at, crate::widgets::told(cx, |this, _, cx| this.detail_loose(cx)), follow).into_any_element())
    }

    fn detail_follows(&mut self, view: &Entity<Detail>, at: Bounds<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let origin = self.main.origin.get();
        let Some(open) = self.detail.as_mut().filter(|d| d.view == *view) else { return };
        let size = window.viewport_size();
        let resized = open.seen.replace(size).is_some_and(|was| was != size);
        if resized {
            (open.resized, open.owed) = (Some(Instant::now()), 3);
        }
        // A month finds out how many things a day has room for a draw after its
        // new size, and one left out is known to be gone a draw after that.
        if open.owed > 0 {
            open.owed -= 1;
            window.on_next_frame(|window, _| window.refresh());
        }
        let was = open.beside;
        let mut now = Beside::main(origin, at, was.leftward);
        // A row scrolled out of sight is pointed at where it went.
        now.row = now.row.clamp(f32::from(origin.y), f32::from(origin.y + size.height));
        if (now.left, now.right, now.row) == (was.left, was.right, was.row) {
            return;
        }
        // The window moved as it is: the system took the details with it.
        let carried = !resized && was.main == now.main;
        open.beside = now;
        view.update(cx, |d, cx| d.goes_to(now, carried, cx));
    }

    /// What they stood beside is drawn no more. The window has no room for it
    /// at its new size (a panel it folds takes a moment to go): details go,
    /// and an editor stays. Else (another page, the thing at another time)
    /// they stay, by what is there now.
    fn detail_loose(&mut self, cx: &mut Context<Self>) {
        if self.detail.as_ref().is_some_and(|d| d.resized.is_some_and(|at| at.elapsed() < Duration::from_secs(1))) {
            self.close_detail(cx);
        }
        if let Some(open) = self.detail.as_mut() {
            open.hung = Hung::default();
            cx.notify();
        }
    }

    /// The open details, if any, fading away; the editor stays, but for
    /// its own buttons and keys (`end_detail`). The keyboard goes back to
    /// the calendar if they had it.
    pub(crate) fn close_detail(&mut self, cx: &mut Context<Self>) {
        if self.detail_editing {
            return;
        }
        self.end_detail(cx);
    }

    /// The details away, the editor too, nothing it holds written.
    /// The details' thing in the editor, where the details stood: from the
    /// main window's page as from the card's row.
    pub(crate) fn edit_in_place(&mut self, key: String, focus: Option<&'static str>, cx: &mut Context<Self>) {
        self.edit_focus = focus;
        let open = self.detail.as_ref().filter(|d| d.key == key);
        let beside = open.map(|d| d.beside);
        // The words both have stay where they are.
        self.edit_top = open.and_then(|d| d.view.read(cx).placed).map(|(_, top)| top);
        self.end_detail(cx);
        match (beside, self.edit_of(&key)) {
            (Some(beside), Some(edit)) => self.open_beside(key, beside, Some(edit), None, cx),
            _ => self.begin_edit(key, cx),
        }
    }

    /// The day chosen where the details stand: the main window's own, or the
    /// card's.
    pub(crate) fn day_beside(&self) -> toki_core::day::Day {
        if self.detail.as_ref().is_some_and(Opened::in_main) { self.main.day } else { self.chosen }
    }

    pub(crate) fn end_detail(&mut self, cx: &mut Context<Self>) {
        // What was asked of an event let go elsewhere is let be.
        self.answer_carried(None, cx);
        self.detail_editing = false;
        let Some(open) = self.detail.take() else { return };
        self.write_begun(cx);
        // What was being written over in them is kept.
        let view = open.view.clone();
        cx.defer(move |cx| view.update(cx, |d, cx| d.leave_over(cx)));
        cx.notify();
        let Some(handle) = open.window else { return };
        let card = self.window.filter(|_| self.is_open());
        cx.spawn(async move |_, cx| {
            let had = handle.update(cx, |_, window, _| window.is_window_active()).unwrap_or(false);
            if let Some(card) = card.filter(|_| had) {
                let _ = card.update(cx, |_, window, _| window.activate_window());
            }
            open.view.update(cx, |d, cx| {
                d.shut_sources(cx);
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
    /// Whether it holds anything the person wrote and has not saved.
    fn holds(&self, cx: &App) -> bool {
        self.reviving.is_some() || self.editor.as_ref().is_some_and(|e| e.written(cx)) || self.info.as_ref().is_some_and(|i| i.written(cx)) || self.arrival.is_some()
    }

    /// Whether its editor is one for such a thing: both new, or both not,
    /// and of one kind.
    fn edits_as(&self, target: &Target, draft: &Draft) -> bool {
        let (at, held) = match (&self.editor, &self.pending) {
            (Some(e), _) => (&e.target, &e.draft),
            (None, Some((at, _, held))) => (at, held),
            _ => return false,
        };
        at.is_new() == target.is_new() && std::mem::discriminant(held) == std::mem::discriminant(draft)
    }

    /// Beside where its place is now; `carried`, the system moved its window
    /// there already.
    fn goes_to(&mut self, now: Beside, carried: bool, cx: &mut Context<Self>) {
        let down = now.row - self.row;
        (self.left, self.right, self.row) = (now.left, now.right, now.row);
        self.stays = self.stays.map(|top| top + down);
        // On the side it is on, while the screen has the room there.
        if let Some((_, screen, side)) = (Beside { leftward: self.side == Side::Right, ..now }).room(cx) {
            self.went |= side != self.side;
            (self.screen, self.side) = (screen, side);
        }
        if carried {
            self.placed = self.placed.map(|(h, top)| (h, top + down));
        } else {
            self.went = true;
            self.shut_sources(cx);
        }
        cx.notify();
    }

    /// The window's place on the screens for a card this tall with its top
    /// here.
    fn frame(&self, h: f32, top: f32) -> Bounds<Pixels> {
        let (x, w) = match self.side {
            Side::Left => (self.right - PAST, PAST + ARROW_H + WIDE + SHADE),
            _ => (self.left - ARROW_H - WIDE - SHADE, SHADE + WIDE + ARROW_H + PAST),
        };
        Bounds::new(point(px(x), px(top - SHADE)), size(px(w), px(h + SHADE * 2.)))
    }

    /// What it is, when, where and the rest, in the order they are read.
    /// The details in parts, each on a plate of its own: the head, its
    /// title in its calendar's color with when it is (a press on it, where
    /// it may be changed, opens the editor); the meeting it is held at
    /// with Join; its place; the people it is with and how each answered;
    /// its calendar and link; its notes.
    fn content(&mut self, toki: &Sources, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let Some(thing) = self.thing.clone() else { return div() };
        let source = toki.source(thing.source());
        let ink = source.map(|s| seen(color(s), theme)).unwrap_or(theme.primary);
        let plate = |d: Div| d.px(px(12.)).py(px(10.)).rounded(px(10.)).bg(theme.foreground.opacity(0.045));
        let mine = self.mine(toki);
        let changes = mine && self.asking.is_none();
        let (head_facts, more) = facts(&thing, &self.said, source, theme);
        // Its name, and its calendar on a chip at the right: where it may
        // move, the chip drops the others (`drop_sources`).
        let event = matches!(thing, Thing::Event(_));
        let others = (if event { &toki.calendars } else { &toki.lists }).iter().filter(|s| s.writable).count() > 1;
        let chip = source.map(|s| {
            let key = "detail-source";
            let moves = changes && others;
            let on = if moves { lit(key).max(if self.sources_window.is_some() { 1. } else { 0. }) } else { 0. };
            h_flex()
                .id(key)
                .relative()
                .flex_shrink_0()
                .max_w(px(150.))
                .h(px(26.))
                .px(px(10.))
                .gap(px(6.))
                .items_center()
                .rounded_full()
                .bg(theme.foreground.opacity(0.07 + 0.05 * on))
                .text_size(px(12.5))
                .child(crate::widgets::anchor(&self.anchors, key))
                .child(div().size(px(8.)).flex_shrink_0().rounded_full().bg(ink))
                .child(div().min_w_0().truncate().child(words(s.title.clone())))
                // Its mark stays while something is asked: the chip narrower,
                // the name beside it broke its lines elsewhere.
                .when(mine && others, |d| d.child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(11.)).text_color(theme.muted_foreground)))
                .when(moves, |d| {
                    d.cursor_pointer().child(hover_layer(key)).on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        let Some(m) = this.toki.upgrade() else { return };
                        let m = m.read(cx);
                        let sources = Sources { calendars: m.calendars.clone(), lists: m.lists.clone(), today: m.today, zones: m.cfg.calendar.recent_zones.clone(), second: m.second() };
                        let theme = cx.theme().clone();
                        this.drop_sources(&sources, &theme, window, cx);
                    }))
                })
        });
        let title = h_flex()
            .gap(px(10.))
            .items_center()
            .child(div().w(px(4.)).h(px(26.)).flex_shrink_0().rounded_full().bg(ink))
            .child({
                // Its name pressed, where it may change: written over where
                // it stands, all of it chosen (`over.rs`).
                let (size, tall) = Part::Title.set();
                let name = h_flex().items_start().flex_1().min_w_0().relative().mx(px(-6.)).px(px(6.)).py(px(2.)).rounded(px(8.)).text_size(px(size)).line_height(px(tall)).font_weight(FontWeight::SEMIBOLD);
                // A reminder's marks stand before its name, which alone is
                // written over.
                let marks = if let Thing::Reminder(r) = &thing { crate::card::marks(r.priority) } else { "" };
                let name = name.when(!marks.is_empty(), |d| d.child(div().flex_shrink_0().child(words(format!("{marks} ")))));
                let key = "detail-title";
                if let Some(field) = self.over_field(Part::Title, theme) {
                    name.child(field).into_any_element()
                } else {
                    let name = name.child(div().flex_1().min_w_0().child(self.said.title.draw("title", theme)));
                    if changes {
                        name.id(key).cursor_pointer().lights(key, theme.foreground.opacity(0.06)).on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.write_over(Part::Title, None, window, cx);
                        })).into_any_element()
                    } else {
                        name.into_any_element()
                    }
                }
            })
            .children(chip);
        // When, on a calendar's page: its first day on the page, its hours
        // large beside it, how long and the day it ends, then its zone,
        // repeat and alerts. Pressed, the editor.
        let first = match &thing {
            Thing::Event(e) => Some(e.from.day),
            Thing::Reminder(r) => r.due.map(|d| d.on()),
        };
        let light = !theme.mode.is_dark();
        let tile: Hsla = if light { gpui::white().into() } else { theme.foreground.opacity(0.09) };
        let big = |w: String| div().text_size(px(22.)).line_height(px(28.)).font_weight(FontWeight::BOLD).child(words(w)).into_any_element();
        // A time large, its half of the day small under it where the clock
        // has halves, as the editor's tiles have it.
        let clock = |m: u16| {
            let (h, mm) = crate::edit::clock_words(Some(m));
            v_flex().items_center().child(big(format!("{h}:{mm}"))).children(crate::sys::half_text(m).map(|half| div().text_size(px(11.)).line_height(px(14.)).text_color(theme.muted_foreground).child(words(half)))).into_any_element()
        };
        let mut when: Vec<AnyElement> = Vec::new();
        match &thing {
            Thing::Event(e) if e.all_day => when.push(big(t("All day").to_string())),
            Thing::Event(e) if e.end > e.start => when.push(h_flex().gap(px(10.)).items_start().child(clock(e.from.minute)).child(div().h(px(28.)).flex().items_center().child(Icon::default().path("icons/arrow-right.svg").with_size(px(15.)).text_color(theme.link))).child(clock(e.to.minute)).into_any_element()),
            Thing::Event(e) => when.push(clock(e.from.minute)),
            Thing::Reminder(r) => {
                if let Some(m) = r.due.and_then(|d| d.minute()) {
                    when.push(clock(m));
                }
            }
        }
        if let Thing::Event(e) = &thing {
            let last = e.last_day();
            let lasting = if e.all_day { crate::sys::lasting_text(f64::from(last.number() - e.from.day.number() + 1) * 86400.) } else { crate::sys::lasting_text(e.end - e.start).filter(|_| e.end - e.start >= 60.) };
            let until = (last != e.from.day).then(|| crate::i18n::tf("until {day}", &[("day", &format!("{} {}", day_text(Shape::Short, last), day_text(Shape::WeekdayShort, last)))]));
            when.push(h_flex().gap(px(8.)).items_center().flex_wrap().text_size(px(12.5)).children(lasting.map(|l| div().font_weight(FontWeight::SEMIBOLD).text_color(theme.link).child(words(l)))).children(until.map(|u| div().text_color(theme.muted_foreground).child(words(u)))).into_any_element());
        }
        when.push(v_flex().pt(px(2.)).gap(px(3.)).text_size(px(12.5)).line_height(px(18.)).text_color(theme.foreground.opacity(0.78)).children(head_facts).into_any_element());
        let key = "detail-head";
        let lift = if changes { lit(key) } else { 0. };
        let card = h_flex()
            .id(key)
            .relative()
            .p(px(12.))
            .gap(px(14.))
            .items_start()
            .rounded(px(14.))
            .bg(theme.foreground.opacity(0.06 + 0.04 * lift))
            .when(changes, |d| {
                d.cursor_pointer().child(hover_layer(key)).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.begin_edit(cx);
                }))
            })
            .children(first.map(|day| crate::edit::leaf(day, ink, toki.second, toki.today, tile, theme)))
            .child(v_flex().flex_1().min_w_0().gap(px(6.)).pt(px(2.)).children(when));
        let mut parts: Vec<AnyElement> = vec![title.into_any_element(), card.into_any_element()];
        // The online meeting, with the press that joins it.
        if let Thing::Event(e) = &thing {
            if let Some(m) = e.meeting.clone() {
                let host = m.url.split("://").nth(1).and_then(|r| r.split('/').next()).unwrap_or("").to_string();
                let url = m.url.clone();
                parts.push(
                    plate(h_flex())
                        .gap(px(10.))
                        .items_center()
                        .child(div().size(px(28.)).flex_shrink_0().rounded(px(7.)).bg(ink.opacity(0.16)).flex().items_center().justify_center().child(Icon::default().path("icons/video.svg").with_size(px(15.)).text_color(ink)))
                        .child(v_flex().flex_1().min_w_0().child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).truncate().child(m.service)).child(div().text_size(px(11.5)).text_color(theme.muted_foreground).truncate().child(host)))
                        .child(small_pill("detail-join", "icons/video.svg", t("Join"), Press::Tinted(ink), false, theme).on_click(move |_, window, cx| {
                            swallow_click(window, cx);
                            crate::sys::open(&url);
                        }))
                        .into_any_element(),
                );
            }
        }
        let icon = |path: &'static str| Icon::default().path(path).with_size(px(13.)).text_color(theme.muted_foreground).into_any_element();
        // Its place, unless it only names the meeting (Microsoft Teams
        // Meeting, Zoom), which the meeting's plate says.
        let names_meeting = |p: &str| match &thing {
            Thing::Event(e) => e.meeting.as_ref().is_some_and(|m| {
                let p = p.to_lowercase();
                !p.contains("://") && m.service.split_whitespace().any(|w| w.len() > 3 && p.contains(&w.to_lowercase()))
            }),
            Thing::Reminder(_) => false,
        };
        // A part one may change, pressed: written over where it stands. Its
        // links still open as they are pressed.
        let writing = self.over_part();
        let pressed = |d: Div, key: &'static str, part: Part, cx: &mut Context<Self>| -> AnyElement {
            if !changes || writing == Some(part) {
                return d.into_any_element();
            }
            let lift = lit(key);
            d.id(key)
                .relative()
                .cursor_pointer()
                .bg(theme.foreground.opacity(0.045 + 0.04 * lift))
                .child(hover_layer(key))
                .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    swallow_click(window, cx);
                    this.write_over(part, Some(e.position()), window, cx);
                }))
                .into_any_element()
        };
        if let Some(place) = self.said.place.as_ref().filter(|p| !names_meeting(&p.text)) {
            let (size, tall) = Part::Place.set();
            let said = self.over_field(Part::Place, theme).unwrap_or_else(|| place.draw("where", theme));
            parts.push(pressed(plate(v_flex()).text_size(px(size)).line_height(px(tall)).child(fact(icon("icons/map-pin.svg"), said)), "detail-place", Part::Place, cx));
        }
        // The people, the one who asked first, each with how they answered.
        if let Thing::Event(e) = &thing {
            if !e.people.is_empty() {
                let mut rows: Vec<AnyElement> = vec![h_flex().gap(px(8.)).items_center().text_size(px(12.)).text_color(theme.muted_foreground).child(div().w(px(14.)).flex().justify_center().child(Icon::default().path("icons/users.svg").with_size(px(13.)).text_color(theme.muted_foreground))).child(words(crate::i18n::tf("{n} people", &[("n", &e.people.len().to_string())]))).into_any_element()];
                if let Some(invite) = &e.invite {
                    let answer = match invite.reply {
                        Reply::Waiting => t("Waiting for your answer"),
                        Reply::Accepted => t("Accepted"),
                        Reply::Maybe => t("Maybe"),
                        Reply::Declined => t("Declined"),
                    };
                    let line = invite.from.as_deref().map_or_else(|| answer.to_string(), |from| format!("{} · {answer}", crate::i18n::tf("{name} invited you", &[("name", &from)])));
                    rows.push(div().pl(px(22.)).text_size(px(12.)).text_color(if invite.reply == Reply::Waiting { theme.link } else { theme.muted_foreground }).child(words(line)).into_any_element());
                }
                for p in &e.people {
                    let (mark, tint) = match p.reply {
                        Reply::Accepted => ("icons/circle-check.svg", gpui::rgb(0x34a853).into()),
                        Reply::Declined => ("icons/circle-x.svg", gpui::rgb(0xd93025).into()),
                        Reply::Maybe => ("icons/help-circle.svg", gpui::rgb(0xe8a317).into()),
                        Reply::Waiting => ("icons/circle-dashed.svg", theme.muted_foreground),
                    };
                    let tint: Hsla = tint;
                    let tag = |w: &str| div().flex_shrink_0().px(px(5.)).rounded(px(4.)).bg(theme.foreground.opacity(0.07)).text_size(px(10.5)).text_color(theme.muted_foreground).child(words(w.to_string()));
                    rows.push(
                        h_flex()
                            .gap(px(8.))
                            .items_center()
                            .text_size(px(12.5))
                            .child(div().w(px(14.)).flex().justify_center().child(Icon::default().path(mark).with_size(px(13.)).text_color(tint)))
                            .child(div().min_w_0().truncate().text_color(theme.foreground.opacity(if p.reply == Reply::Declined { 0.5 } else { 0.85 })).when(p.reply == Reply::Declined, |d| d.line_through()).child(words(p.name.clone())))
                            .when(p.organizer, |d| d.child(tag(t("Organizer"))))
                            .when(p.me, |d| d.child(tag(t("You"))))
                            .into_any_element(),
                    );
                }
                // Only the system's Calendar may answer (`answer_in_calendar`).
                if e.invite.is_some() {
                    let asked = e.clone();
                    rows.push(
                        div()
                            .pt(px(4.))
                            .child(choice_pill("detail-answer", "icons/external-link.svg", t("Answer in Calendar"), if e.invite.as_ref().is_some_and(|i| i.reply == Reply::Waiting) { Press::Primary } else { Press::Quiet }, false, theme).w_full().justify_center().on_click(move |_, window, cx| {
                                swallow_click(window, cx);
                                Toki::answer_in_calendar(&asked);
                            }))
                            .into_any_element(),
                    );
                }
                parts.push(plate(v_flex()).gap(px(6.)).children(rows).into_any_element());
            }
        }
        // Its link, on a plate of its own: pressed, it opens.
        if !more.is_empty() {
            parts.push(plate(v_flex()).gap(px(5.)).text_size(px(12.5)).line_height(px(18.)).text_color(theme.foreground.opacity(0.78)).children(more).into_any_element());
        }
        if let Some(n) = self.said.notes.as_ref() {
            let (size, tall) = Part::Notes.set();
            let said = self.over_field(Part::Notes, theme).unwrap_or_else(|| n.draw("notes", theme));
            parts.push(pressed(plate(v_flex()).text_size(px(size)).line_height(px(tall)).child(said), "detail-notes", Part::Notes, cx));
        }
        v_flex().p(px(PAD)).gap(px(8.)).children(parts)
    }
}

impl Render for Detail {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::widgets::drawing(window, cx);
        self.scrollers.begin();
        self.scrollers.name(&self.scroll);
        if let Some(a) = &self.arrival {
            self.scrollers.name(&a.scroll);
            a.menus.name(&[crate::arrive::KEY], &self.scrollers);
        }
        if let Some(i) = &self.info {
            i.menus.name(&["account", "access"], &self.scrollers);
        }
        if let Some(e) = &self.editor {
            e.menus.name(&["calendar", "repeat", "alert", "alert0", "alert1", "alert2", "zone", "zone-all", "priority"], &self.scrollers);
        }
        let theme = cx.theme().clone();
        let Some(toki) = self.toki.upgrade() else { return div().into_any_element() };
        let (sources, font, glass) = {
            let m = toki.read(cx);
            (Sources { calendars: m.calendars.clone(), lists: m.lists.clone(), today: m.today, zones: m.cfg.calendar.recent_zones.clone(), second: m.second() }, m.font.clone(), m.glass())
        };
        // A list or a card open in the editor stands over what opened it:
        // that control's tooltip, coming or shown, is put away.
        if self.editor.as_ref().is_some_and(|e| e.menus.open.is_some()) || self.editor_has_days() || self.editor_has_custom() || self.editor.as_ref().is_some_and(|e| e.repeating.is_some()) {
            gpui_component::tooltip::hide_tooltips(window, cx);
        }
        let content = if self.arrival.is_some() { self.arrival_content(&sources.calendars, &theme, cx) } else if self.info.is_some() { self.info_content(&theme, cx) } else if self.editor.is_some() { self.editor_content(&sources, &theme, cx) } else { { let body = self.content(&sources, &theme, cx); body.children(self.foot(&sources, &theme, cx)) } };
        // The editor's Cancel and Save stand under what scrolls, always in
        // view.
        let foot = (self.info.is_none() && self.arrival.is_none() && self.editor.is_some()).then(|| self.editor_foot(&theme, cx));
        let foot_h = if foot.is_some() { crate::edit::EDITOR_FOOT_H } else { 0. };
        let mut overlays = self.editor_overlays(cx);
        overlays.extend(self.info_overlays(cx));
        overlays.extend(self.arrival_overlays(cx));
        let most = MOST_H.min(self.screen.1 - self.screen.0);
        let holds = self.holds.get();
        let holds = if holds > 0. { holds + foot_h } else { holds };
        let over = holds > most + 0.5;
        if holds > 0. {
            // Its middle at the row's, where the screen has the room; once
            // it is seen its top stays.
            let h = holds.ceil().min(most);
            let top = self.stays.unwrap_or(self.row - h / 2.).clamp(self.screen.0, (self.screen.1 - h).max(self.screen.0)).round();
            let went = std::mem::take(&mut self.went);
            if went || self.placed != Some((h, top)) {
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
        } else if self.stays.is_none() {
            self.stays = self.placed.map(|(_, top)| top);
        }
        let x = if self.side == Side::Left { PAST + ARROW_H } else { SHADE };
        let least = RADIUS + ARROW_W / 2.;
        let shape = Bubble { x, y: SHADE, w: WIDE, h, side: self.side, at: (self.row - top).clamp(least, (h - least).max(least)) };
        let frame = self.frame(h, top).size;
        let backing = self.backing.get_or_insert_with(|| Backing::new(window));
        let shape = lay(shape, (f32::from(frame.width), f32::from(frame.height)), glass, backing.as_ref(), &theme);
        let (holds, entity) = (self.holds.clone(), cx.entity().downgrade());
        let measured = canvas(
            move |b, window, cx| {
                let h = f32::from(b.size.height);
                if (holds.replace(h) - h).abs() > 0.5 {
                    // Told while a frame is drawn, the view is drawn again
                    // only at a next frame, which nothing else may ask for
                    // once the details have come: what they hold grown
                    // (asking which time to put away) asks for it here.
                    let _ = entity.update(cx, |_, cx| cx.notify());
                    window.request_animation_frame();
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
            .capture_any_mouse_down(cx.listener(|this, _: &MouseDownEvent, _, cx| {
                this.shut_by_press = this.sources_window.is_some();
                this.shut_sources(cx);
            }))
            .on_action(cx.listener(|this, _: &Escape, window, cx| if this.over.is_some() { this.done_over(false, window, cx) } else { this.escape(cx) }))
            .on_action(cx.listener(|this, _: &crate::CloseWindow, _, cx| this.close_under(cx)))
            .on_action(cx.listener(|this, _: &SaveEdit, window, cx| if this.info.is_some() { this.info_save(window, cx) } else if this.editor.is_some() { this.save(window, cx) } else if this.over.is_some() { this.done_over(true, window, cx) }))
            .on_action(cx.listener(|this, _: &EditThing, _, cx| this.begin_edit(cx)))
            .on_action(cx.listener(|this, _: &NextField, window, cx| if this.over.is_some() { this.step_over(1, window, cx) } else { this.step_field(1, window, cx) }))
            .on_action(cx.listener(|this, _: &PrevField, window, cx| if this.over.is_some() { this.step_over(-1, window, cx) } else { this.step_field(-1, window, cx) }))
            // ⌫, ⌦ and ⌘⌫, outside a field: never what is being written, and
            // once it has asked which times, the buttons answer.
            .on_action(cx.listener(|this, _: &DeleteThing, _, cx| {
                let shown = this.editor.is_none() && this.info.is_none() && this.arrival.is_none() && this.over.is_none();
                let mine = match &this.thing {
                    Some(Thing::Event(e)) => !e.fixed,
                    Some(Thing::Reminder(r)) => this.toki.upgrade().is_some_and(|m| m.read(cx).source(&r.source).is_none_or(|s| s.writable)),
                    None => false,
                };
                if shown && mine && this.asking.is_none() {
                    this.delete(false, cx);
                }
            }))
            // What the main window's keys do to the thing whose details are
            // open, with the keyboard here.
            .on_action(cx.listener(|this, _: &gpui_component::input::Copy, _, cx| this.for_thing(|m, key, cx| { m.copy_thing(Some(key), cx); }, cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Duplicate, _, cx| this.for_thing(|m, key, cx| m.duplicate(Some(key), cx), cx)))
            .on_action(cx.listener(|this, _: &crate::shell::Export, _, cx| this.for_thing(|m, key, cx| m.export_event(&key, cx), cx)))
            .child(shape)
            .child(crate::scroll::router(&self.scrollers, cx.entity_id()))
            .child(
                div()
                    .absolute()
                    .left(px(x))
                    .top(px(SHADE))
                    .w(px(WIDE))
                    .h(px(h))
                    // The shape under it is drawn by the system: what is in it hears of its corners here.
                    .rounded(px(RADIUS))
                    .overflow_hidden()
                    .child(
                        v_flex()
                            .size_full()
                            .child(
                                div()
                                    .relative()
                                    .flex_1()
                                    .min_h_0()
                                    .child(div().id("detail-body").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(content.relative().flex_shrink_0().child(measured.absolute().inset_0())))
                                    .when(over, |d| d.children(cut_edges(&self.scroll, glass, (px(RADIUS - 1.), px(if foot.is_some() { 0. } else { RADIUS - 1. })), &theme)).vertical_scrollbar(&self.scroll)),
                            )
                            // What scrolls goes under a hairline, as the card's list does.
                            .children(foot.map(|f| f.when(over, |f| f.border_t_1().border_color(crate::card::line(&theme))))),
                    ),
            )
            .children(overlays)
            .into_any_element()
    }
}

impl Detail {
    /// Where the card's left edge is in its window.
    pub(crate) fn card_left(&self) -> Pixels {
        px(if self.side == Side::Left { PAST + ARROW_H } else { SHADE })
    }

    /// How tall the window stands, its shade included, once placed.
    pub(crate) fn placed_h(&self) -> f32 {
        self.placed.map_or(MOST_H, |(h, _)| h) + SHADE
    }

    /// Escape: a list open in the editor goes, else the editor with
    /// nothing written, else the details.
    fn escape(&mut self, cx: &mut Context<Self>) {
        if self.sources_window.is_some() {
            self.shut_sources(cx);
            return;
        }
        if self.arrival.is_some() {
            self.arrival_end(false, cx);
            return;
        }
        if self.info.is_some() {
            self.info_escape(cx);
            return;
        }
        if self.editor_has_days() {
            self.shut_days(cx);
            cx.notify();
            return;
        }
        if self.editor_has_custom() {
            self.shut_custom(cx);
            return;
        }
        if self.editor.as_ref().is_some_and(|e| e.repeating.is_some()) {
            self.shut_repeating(cx);
            return;
        }
        if self.editor.as_ref().is_some_and(|e| e.menus.open.is_some()) || self.editor_has_days() {
            self.shut_lists(cx);
            return;
        }
        if self.editor.is_some() {
            self.cancel(cx);
        } else if self.asking == Some(Asking::Carry) {
            self.shut(cx);
        } else if self.asking == Some(Asking::Words) {
            self.answer_over(None, cx);
        } else if self.asking.is_some() {
            self.asking = None;
            cx.notify();
        } else {
            self.shut(cx);
        }
    }

    /// ⌘W: what is open goes as by Escape, but for words not saved, which only
    /// Escape, Cancel and Save end: the window they stand by is closed and
    /// keeps them.
    fn close_under(&mut self, cx: &mut Context<Self>) {
        if !self.editor.as_ref().is_some_and(|e| e.written(cx)) {
            return self.escape(cx);
        }
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| m.close_beside(cx));
        });
    }

    /// The thing's key, as its row has it.
    pub(crate) fn key(&self) -> Option<String> {
        match self.thing.as_ref()? {
            Thing::Event(e) => Some(event_key(e)),
            Thing::Reminder(r) => Some(row_key(r)),
        }
    }

    /// Whether the thing is the person's to change here.
    fn mine(&self, toki: &Sources) -> bool {
        match &self.thing {
            Some(Thing::Event(e)) => !e.fixed,
            Some(Thing::Reminder(r)) => toki.source(&r.source).is_none_or(|s| s.writable),
            None => false,
        }
    }

    /// The editor on what is shown.
    fn begin_edit(&mut self, cx: &mut Context<Self>) {
        self.edit_at(None, cx);
    }

    /// The editor on what is shown, its keyboard in the field `focus`
    /// names (`place`, `notes`), or in its name.
    pub(crate) fn edit_at(&mut self, focus: Option<&'static str>, cx: &mut Context<Self>) {
        self.end_over(true, cx);
        let (Some(key), toki) = (self.key(), self.toki.clone()) else { return };
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| m.edit_in_place(key, focus, cx));
        });
    }

    /// Its calendar's list, in a window of its own under that line (over
    /// it where the screen has no room under), as wide as the line; the
    /// details keep their size. A press on the line again, anywhere in the
    /// details, or Escape puts it away.
    fn drop_sources(&mut self, toki: &Sources, theme: &Theme, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.shut_by_press) {
            return;
        }
        let Some(thing) = &self.thing else { return };
        let (Some(b), Some((h, top))) = (self.anchors.borrow().get("detail-source").copied(), self.placed) else { return };
        let entries = crate::edit::source_entries(toki, matches!(thing, Thing::Event(_)), thing.source(), theme);
        let tall: f32 = 12. + entries.iter().map(|e| match e {
            crate::menu::Entry::Head(_) => 24.,
            crate::menu::Entry::Rule => 9.,
            _ => 28.,
        }).sum::<f32>();
        // The line on the screens, from the details' own place there.
        let frame = self.frame(h, top);
        let line = Bounds::new(frame.origin + b.origin, b.size);
        // At least as wide as a list wants, its right edge under the chip's.
        let line = Bounds::new(point(line.right() - line.size.width.max(px(220.)), line.origin.y), size(line.size.width.max(px(220.)), line.size.height));
        let displays = cx.displays();
        let Some(display) = displays.iter().find(|d| d.bounds().contains(&line.center())).or(displays.first()).cloned() else { return };
        let seen = display.visible_bounds();
        let below = f32::from(line.bottom()) + 4.;
        let top_y = if below + tall > f32::from(seen.bottom()) - 8. && f32::from(line.top()) - 4. - tall >= f32::from(seen.top()) + 8. { f32::from(line.top()) - 4. - tall } else { below };
        let most = (f32::from(seen.bottom()) - 8. - top_y).max(120.);
        let card = Bounds::new(point(line.origin.x, px(top_y)), size(line.size.width, px(tall.min(most))));
        let at = Bounds::new(card.origin - point(px(MENU_PAD), px(MENU_PAD)) - display.bounds().origin, size(card.size.width + px(MENU_PAD * 2.), card.size.height + px(MENU_PAD * 2.)));
        let under = crate::sys::native(window);
        let detail = cx.entity().downgrade();
        let width = line.size.width;
        let font = self.toki.upgrade().map(|m| m.read(cx).font.clone());
        let opened = cx.open_window_sync(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(at)),
                titlebar: None,
                focus: false,
                show: true,
                kind: WindowKind::PopUp,
                is_movable: false,
                is_resizable: false,
                is_minimizable: false,
                display_id: Some(display.id()),
                window_background: WindowBackgroundAppearance::Transparent,
                app_id: Some("Toki".into()),
                ..Default::default()
            },
            move |window, cx| {
                crate::sys::float_card_window(window);
                if let Some(under) = &under {
                    crate::sys::hold_over(window, under);
                }
                crate::sys::set_window_alpha(window, 1.);
                let view = cx.new(|_| {
                    let mut menus = crate::menu::Menus::default();
                    menus.show("source", point(px(MENU_PAD), px(MENU_PAD)), entries);
                    if let Some(m) = menus.open.as_mut() {
                        m.least = Some(width);
                        (tall > most).then(|| m.most = Some(px(most - 12.)));
                    }
                    SourceMenu { detail, menus, font }
                });
                cx.new(|cx| Root::new(view, window, cx).bg(transparent_black()))
            },
        );
        self.sources_window = opened.ok();
        cx.notify();
    }

    /// That list put away.
    pub(crate) fn shut_sources(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.sources_window.take() {
            let _ = handle.update(cx, |_, window, _| window.remove_window());
            cx.notify();
        }
    }

    /// A calendar (or a list) chosen from that list: what is shown moved
    /// there at once, as a change the editor would make, ⌘Z taking it
    /// back. A repeating event moves whole from this time on.
    fn move_to(&mut self, id: String, cx: &mut Context<Self>) {
        self.shut_sources(cx);
        let (Some(key), toki) = (self.key(), self.toki.clone()) else { return };
        let Some(thing) = self.thing.as_mut() else { return };
        if thing.source() == id {
            cx.notify();
            return;
        }
        match thing {
            Thing::Event(e) => e.source = id.clone(),
            Thing::Reminder(r) => r.source = id.clone(),
        }
        cx.notify();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                let Some((target, was, mut draft)) = m.edit_of(&key) else { return };
                match &mut draft {
                    Draft::Event(d) => d.calendar = id,
                    Draft::Reminder(d) => d.list = id,
                }
                let future = target.repeats();
                m.write(target, was, draft, future, cx);
            });
        });
    }

    /// What is shown put away; a repeating event's one time, or with
    /// `future` every one from it on, once asked which.
    fn delete(&mut self, future: bool, cx: &mut Context<Self>) {
        let (Some(key), toki) = (self.key(), self.toki.clone()) else { return };
        let repeating = match &self.thing {
            Some(Thing::Event(e)) => e.rule.is_some(),
            Some(Thing::Reminder(r)) => r.rule.is_some() && r.due.is_some() && !r.done,
            None => false,
        };
        if repeating && self.asking.is_none() {
            self.asking = Some(Asking::Delete);
            cx.notify();
            return;
        }
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                let main = m.detail.as_ref().is_some_and(Opened::in_main);
                m.end_detail(cx);
                m.near_main = main;
                if repeating { m.delete_times(&key, future, cx) } else { m.ask_delete(key, cx) }
            });
        });
    }

    /// The buttons under the details: to change it and to put it away, or
    /// for a repeating event being put away, which of its times.
    fn foot(&self, toki: &Sources, theme: &Theme, cx: &mut Context<Self>) -> Option<AnyElement> {
        // One Toki may not change (a meeting with people, whom a change
        // would be sent to, or a followed calendar's) has nothing to press, and no room is kept under it for that.
        if !self.mine(toki) {
            return None;
        }
        if self.asking == Some(Asking::Carry) {
            return Some(self.carried_foot(theme, cx));
        }
        if self.asking == Some(Asking::Words) {
            return Some(self.over_foot(theme, cx));
        }
        if self.asking.is_some() {
            let reminder = matches!(self.thing, Some(Thing::Reminder(_)));
            let (said, one, all) = if reminder { (t("This is a repeating reminder."), t("Delete This Reminder"), t("Delete All Future Reminders")) } else { (t("This is a repeating event."), t("Delete This Event"), t("Delete All Future Events")) };
            // One under another, as wide as the card, the one most asked
            // for first, as the system's Calendar and Reminders ask.
            let button = |id: &'static str, icon: &'static str, label: &'static str, kind: Press| choice_pill(id, icon, label, kind, false, theme).w_full().h(px(30.)).justify_center().text_size(px(12.5));
            // Both put something away: in red.
            let asked = v_flex()
                .mt(px(12.))
                .gap(px(8.))
                .child(div().h(px(1.)).bg(line(theme)))
                .child(div().pt(px(2.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(words(said)))
                .child(button("delete-one", "icons/trash.svg", one, Press::Danger).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.delete(false, cx);
                })))
                .child(button("delete-future", "icons/trash.svg", all, Press::Danger).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.delete(true, cx);
                })))
                .child(button("delete-cancel", "icons/close.svg", t("Cancel"), Press::Quiet).on_click(cx.listener(|this, _, window, cx| {
                    swallow_click(window, cx);
                    this.asking = None;
                    cx.notify();
                })))
                .into_any_element();
            return Some(asked);
        }
        // In the card's own room: ending where the plates over it end.
        let foot = h_flex()
            .pt(px(4.))
            .gap(px(6.))
            .justify_end()
            .child(small_pill("detail-delete", "icons/trash.svg", t("Delete"), Press::Danger, false, theme).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.delete(false, cx);
            })))
            .child(small_pill("detail-edit", "icons/pencil-simple.svg", t("Edit"), Press::Quiet, false, theme).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.begin_edit(cx);
            })))
            .into_any_element();
        Some(foot)
    }

    /// Something of the calendar's done to the thing shown, once this window
    /// is done with the key.
    fn for_thing(&mut self, what: impl FnOnce(&mut Toki, String, &mut Context<Toki>) + 'static, cx: &mut Context<Self>) {
        let (Some(key), None, toki) = (self.key(), &self.editor, self.toki.clone()) else { return };
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| what(m, key, cx));
        });
    }

    /// Which of a repeating event's times go where one was carried.
    fn carried_foot(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, icon: &'static str, label: &'static str, kind: Press, future: Option<bool>, cx: &mut Context<Self>| {
            choice_pill(id, icon, label, kind, false, theme).w_full().h(px(30.)).justify_center().on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                let toki = this.toki.clone();
                cx.defer(move |cx| {
                    let _ = toki.update(cx, |m, cx| {
                        m.answer_carried(future, cx);
                        m.end_detail(cx);
                    });
                });
            }))
        };
        v_flex()
            .mt(px(12.))
            .gap(px(8.))
            .child(div().h(px(1.)).bg(line(theme)))
            .child(div().pt(px(2.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(words(t("This is a repeating event."))))
            .child(button("carry-one", "icons/calendar.svg", t("This Event"), Press::Primary, Some(false), cx))
            .child(button("carry-future", "icons/repeat.svg", t("All Future Events"), Press::Quiet, Some(true), cx))
            .child(button("carry-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, None, cx))
            .into_any_element()
    }

    fn shut(&mut self, cx: &mut Context<Self>) {
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| m.close_detail(cx));
        });
    }
}

impl Thing {
    pub(crate) fn of(key: &str, events: &[Event], reminders: &[Reminder]) -> Option<Self> {
        match (events.iter().find(|e| event_key(e) == key), reminders.iter().find(|r| row_key(r) == key)) {
            (Some(e), _) => Some(Thing::Event(Box::new(e.clone()))),
            (_, Some(r)) => Some(Thing::Reminder(Box::new(r.clone()))),
            _ => None,
        }
    }

    pub(crate) fn source(&self) -> &str {
        match self {
            Thing::Event(e) => &e.source,
            Thing::Reminder(r) => &r.source,
        }
    }
}

/// A thing's facts, a line each with its mark: its calendar, when, its
/// alert, how it repeats, where, who asked, its link.
/// What the details say of when it is, for their head (its time, its own
/// zone or floating, its repeat, its alerts, called off), and the rest
/// (its link).
pub(crate) fn facts(thing: &Thing, said: &Said, _source: Option<&toki_core::agenda::Source>, theme: &Theme) -> (Vec<Div>, Vec<Div>) {
    let mut facts: Vec<Div> = Vec::new();
    let icon = |path: &'static str| Icon::default().path(path).with_size(px(13.)).text_color(theme.muted_foreground).into_any_element();
    match thing {
        Thing::Event(e) => {
            // Its own zone, where it is not the one shown: its hours on
            // that zone's clocks (a flight's, a ticket's); or floating.
            if !e.all_day {
                match &e.zone {
                    None => facts.push(fact(icon("icons/globe.svg"), words(t("Floating")).into_any_element())),
                    Some(z) if *z != crate::sys::shown_zone() => {
                        let (a, b) = (crate::sys::moment_in(e.start, z), crate::sys::moment_in(e.end, z));
                        let day = |m: toki_core::agenda::Moment| if m.day != e.from.day { format!("{} ", day_text(Shape::Short, m.day)) } else { String::new() };
                        let hours = if e.end > e.start { format!("{}{} – {}{}", day(a), time_text(a.minute), if b.day != a.day { day(b) } else { String::new() }, time_text(b.minute)) } else { format!("{}{}", day(a), time_text(a.minute)) };
                        let city = crate::sys::zone_city(Some(z));
                        let line = if city.is_empty() { format!("{hours} · {}", crate::sys::zone_name(Some(z))) } else { format!("{city} {hours} · {}", crate::sys::zone_name(Some(z))) };
                        facts.push(fact(icon("icons/globe.svg"), words(line).into_any_element()));
                    }
                    _ => {}
                }
            }
            if let Some(rule) = &e.rule {
                facts.push(fact(icon("icons/repeat.svg"), words(crate::repeating::rule_name(Some(rule))).into_any_element()));
            }
            if !e.alerts.is_empty() {
                let said: Vec<String> = e.alerts.iter().map(|a| alert_name(Some(*a), e.all_day)).collect();
                facts.push(fact(icon("icons/bell.svg"), words(said.join(" · ")).into_any_element()));
            }
            if e.canceled {
                facts.push(fact(icon("icons/circle-x.svg"), words(t("Canceled")).into_any_element()));
            }
        }
        Thing::Reminder(r) => {
            if r.alert.is_some() && r.due.is_some_and(|d| d.time.is_some()) {
                facts.push(fact(icon("icons/bell.svg"), words(due_alert_name(r.alert)).into_any_element()));
            }
            if let Some(rule) = &r.rule {
                facts.push(fact(icon("icons/repeat.svg"), words(crate::repeating::rule_name(Some(rule))).into_any_element()));
            }
        }
    }
    let more: Vec<Div> = said.url.as_ref().map(|u| fact(icon("icons/link.svg"), u.draw("link", theme))).into_iter().collect();
    (facts, more)
}

/// A line of the details: its mark in a column of its own, and what it
/// says.
pub(crate) fn fact(mark: AnyElement, words: AnyElement) -> Div {
    h_flex().items_start().gap(px(8.)).child(div().w(px(14.)).h(px(18.)).flex_shrink_0().flex().items_center().justify_center().child(mark)).child(div().flex_1().min_w_0().child(words))
}


/// The list a details' calendar drops, in a window of its own over them.
pub struct SourceMenu {
    detail: WeakEntity<Detail>,
    menus: crate::menu::Menus,
    font: Option<Font>,
}

impl Render for SourceMenu {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        crate::widgets::drawing(window, cx);
        let pick = Rc::new(|this: &mut SourceMenu, _: &'static str, id: SharedString, _: &mut Window, cx: &mut Context<SourceMenu>| {
            let id = id.to_string();
            let detail = this.detail.clone();
            cx.defer(move |cx| {
                let _ = detail.update(cx, |d, cx| d.move_to(id, cx));
            });
        });
        let close = Rc::new(|this: &mut SourceMenu, cx: &mut Context<SourceMenu>| {
            let detail = this.detail.clone();
            cx.defer(move |cx| {
                let _ = detail.update(cx, |d, cx| d.shut_sources(cx));
            });
        });
        div().size_full().relative().when_some(self.font.clone(), |d, f| d.font(f)).text_color(cx.theme().foreground).children(self.menus.render(pick, close, cx))
    }
}
