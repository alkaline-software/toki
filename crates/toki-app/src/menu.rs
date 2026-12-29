//! A menu of the app's own: at a right click, or dropped down from a
//! pill. A small card at the pointer, kept inside the window, over a
//! clear sheet any click or Escape puts away. Each choice has an icon
//! before its words, choices of one kind stand together with a line
//! between the groups, and the card is as wide as its longest choice.
//!
//! It fades in over `MENU_IN` and out over `MENU_OUT`, where it stands: what was closed
//! is kept for that moment and drawn once more, taking no click. Both are
//! drawn off the menu's own clock (`Menu::born`, `Menus::gone`), on the
//! card itself, so a row keeps its id from coming to going. The
//! toolkit's own popover has no way out but at once, which is why this
//! is the app's.
//!
//! While it is open the keyboard is its own (`by_key`): the arrows, Home and
//! End go along its choices, a letter goes to the next that begins with it,
//! Return or Space takes the one lit and Escape puts it away. Nothing typed
//! reaches what is under it, and a shortcut puts it away and does what it
//! does.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use crate::widgets::{float_shadow_at, lift, swallow_click, Lights as _, MENU_IN, MENU_OUT};

/// One line of a menu.
#[derive(Clone)]
pub enum Entry {
    /// A choice: what it is answered by, its icon, its words, and whether
    /// its icon is a picture in its own colors (a flag) rather than an
    /// icon in the ink.
    Choice { id: SharedString, icon: &'static str, label: SharedString, picture: bool, chosen: bool },
    /// A choice that cannot be taken back (a delete): its icon and its
    /// words in the danger's red, as Emaki's menus have it.
    Danger { id: SharedString, icon: &'static str, label: SharedString },
    /// A choice marked by a dot in its own color (a calendar) where the
    /// others have an icon.
    Dot { id: SharedString, color: Hsla, label: SharedString, chosen: bool },
    /// A choice led by a short word in a column of its own (a zone's
    /// offset), its words, and after them a quieter note.
    Lead { id: SharedString, lead: SharedString, label: SharedString, note: SharedString, chosen: bool },
    /// A row of colors to choose from, each answered by its id, the one
    /// chosen ringed.
    Swatches { colors: Vec<(SharedString, Hsla)>, chosen: Option<usize> },
    /// The line between two groups.
    Rule,
    /// The name over a group (a calendar's account), quieter than a
    /// choice and not one.
    Head(SharedString),
}

impl Entry {
    pub fn choice(id: impl Into<SharedString>, icon: &'static str, label: impl Into<SharedString>) -> Self {
        Entry::Choice { id: id.into(), icon, label: label.into(), picture: false, chosen: false }
    }

    /// What this line can be answered by, each with its words: none for a
    /// line that is no choice, one a color for a row of them.
    fn choices(&self) -> Vec<(SharedString, SharedString)> {
        match self {
            Entry::Choice { id, label, .. } | Entry::Danger { id, label, .. } | Entry::Dot { id, label, .. } | Entry::Lead { id, label, .. } => vec![(id.clone(), label.clone())],
            Entry::Swatches { colors, .. } => colors.iter().map(|(id, _)| (id.clone(), SharedString::default())).collect(),
            Entry::Rule | Entry::Head(_) => Vec::new(),
        }
    }
}

/// What a key does in a menu.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Struck {
    /// The keys are on this choice now.
    To(usize),
    Take(usize),
    Away,
    /// Nothing, and what is under the menu does not have it either.
    None,
    /// It is a shortcut of the app's: the menu goes, and the key does what
    /// it does.
    Past,
}

/// What a key does among a menu's choices, by their words, `lit` being the
/// one the keys are on.
fn by_key(words: &[SharedString], lit: Option<usize>, key: &Keystroke) -> Struck {
    let m = &key.modifiers;
    if m.platform || m.control || m.function {
        return Struck::Past;
    }
    if key.key == "escape" {
        return Struck::Away;
    }
    let Some(last) = words.len().checked_sub(1) else { return Struck::None };
    match key.key.as_str() {
        "down" | "right" => Struck::To(lit.map_or(0, |at| if at == last { 0 } else { at + 1 })),
        "up" | "left" => Struck::To(lit.map_or(last, |at| if at == 0 { last } else { at - 1 })),
        "tab" => by_key(words, lit, &Keystroke { key: if m.shift { "up" } else { "down" }.into(), modifiers: Modifiers::default(), key_char: None }),
        "home" | "pageup" => Struck::To(0),
        "end" | "pagedown" => Struck::To(last),
        "enter" | "space" => lit.map_or(Struck::None, Struck::Take),
        _ => {
            let typed = key.key_char.as_deref().unwrap_or(&key.key).to_lowercase();
            let begins = |ix: &usize| typed.chars().count() == 1 && words[*ix].to_lowercase().starts_with(&typed);
            (0..words.len()).filter(|ix| lit.is_some_and(|at| *ix > at)).chain(0..words.len()).find(begins).map_or(Struck::None, Struck::To)
        }
    }
}

/// Where a card over the window stands: the place it opened at, whether it rises from there, and what keeps it by the control it dropped from, wherever that goes.
#[derive(Clone)]
pub struct Stand {
    pub at: Point<Pixels>,
    pub above: bool,
    /// The control, where it stood as the card opened, or none for one at the pointer.
    pub under: Option<Bounds<Pixels>>,
    /// It stays where its control is gone: it has a person's words in it.
    stays: bool,
    hung: Hung,
}

impl Stand {
    pub fn at(at: Point<Pixels>) -> Self {
        Self { at, above: false, under: None, stays: false, hung: Hung::default() }
    }

    /// Under the control at `under`, or over it, its left at `left`.
    pub fn by(under: Bounds<Pixels>, left: Pixels, above: bool) -> Self {
        let y = if above { under.top() - px(4.) } else { under.bottom() + px(4.) };
        Self { above, under: Some(under), ..Self::at(point(left, y)) }
    }

    pub fn staying(self) -> Self {
        Self { stays: true, ..self }
    }
}

#[derive(Clone)]
pub struct Menu {
    /// Which menu it is, for the view that answers its choices.
    pub what: &'static str,
    pub stand: Stand,
    /// Its least width, where it drops from a control: as wide as the
    /// control, or its rows' where they are wider.
    pub least: Option<Pixels>,
    pub entries: Vec<Entry>,
    /// When it was first drawn: its coming is drawn off this, from the
    /// frame it first shows, as an animation's would be.
    pub born: std::cell::Cell<Option<Instant>>,
    /// How tall it may stand, a long list scrolling in it then (the time
    /// zones); its scroller is named to the window's wheel router.
    pub most: Option<Pixels>,
    /// With `most`, what stands before the first rule stays at the top
    /// and the rest scrolls under it (the zone in use over the zones).
    pub pinned: bool,
    pub scroll: ScrollHandle,
    /// The choice the keys are on, by what it is answered by.
    lit: Rc<RefCell<Option<SharedString>>>,
    /// What takes the keys, from its first draw until it is put away.
    keys: Rc<RefCell<Option<Subscription>>>,
}

impl Menu {
    /// How many lines stand at the top while the rest scrolls.
    fn head(&self) -> usize {
        if self.pinned { self.entries.iter().position(|e| matches!(e, Entry::Rule)).map_or(0, |r| r + 1) } else { 0 }
    }
}

/// How tall a menu of these lines stands, its room round them included.
pub fn height_of(entries: &[Entry]) -> f32 {
    10. + entries.iter().map(line_tall).sum::<f32>()
}

fn line_tall(e: &Entry) -> f32 {
    match e {
        Entry::Rule => 9.,
        Entry::Head(_) => 24.,
        Entry::Lead { .. } => 32.,
        Entry::Swatches { .. } => 30.,
        _ => 28.,
    }
}

/// How much of a menu's lines shows at once: all of them, or as many as are
/// whole in `most`, since a line cut in two at the foot reads as a fault.
fn whole_lines(entries: &[Entry], most: f32) -> f32 {
    let mut down = 0.;
    for e in entries {
        if down + line_tall(e) > most {
            return down;
        }
        down += line_tall(e);
    }
    down
}

/// A view's menu: the one open, and the one going out.
#[derive(Default)]
pub struct Menus {
    pub open: Option<Menu>,
    pub gone: Option<(Menu, Instant)>,
}

impl Menus {
    pub fn show(&mut self, what: &'static str, at: Point<Pixels>, entries: Vec<Entry>) {
        self.open = Some(Menu { what, stand: Stand::at(at), least: None, entries, born: Default::default(), most: None, pinned: false, scroll: ScrollHandle::new(), lit: Default::default(), keys: Default::default() });
    }

    /// The same, dropped from under a control that stands at `under`
    /// (`widgets::anchor`): its top left a little below the control's
    /// bottom left, as wide as the control at least. A list a control
    /// drops comes from the control, never from where the pointer pressed.
    pub fn show_under(&mut self, what: &'static str, under: Bounds<Pixels>, entries: Vec<Entry>) {
        self.show(what, point(under.origin.x, under.bottom() + px(4.)), entries);
        if let Some(m) = self.open.as_mut() {
            m.least = Some(under.size.width);
            m.stand.under = Some(under);
        }
    }

    /// The one just dropped from the control at `under`, kept between `top` and
    /// `foot` of its window: under the control where it has the room, else over
    /// it, else on the side with more, scrolling.
    pub fn fit(&mut self, under: Bounds<Pixels>, top: f32, foot: f32) {
        let Some(m) = self.open.as_mut() else { return };
        let tall = height_of(&m.entries);
        let (below, above) = (foot - f32::from(under.bottom()) - 4., f32::from(under.top()) - 4. - top);
        if tall <= below {
            return;
        }
        let up = tall <= above || above > below;
        if up {
            m.stand = Stand::by(under, under.origin.x, true);
            m.least = None;
        }
        let room = if up { above } else { below };
        if tall > room {
            m.most = Some(px(room - 10.));
        }
    }

    /// The same, rising from over a control that stands at `over`: its
    /// foot a little over the control's top, as wide as the control.
    pub fn show_over(&mut self, what: &'static str, over: Bounds<Pixels>, entries: Vec<Entry>) {
        self.show(what, point(over.origin.x, over.origin.y - px(6.)), entries);
        if let Some(m) = self.open.as_mut() {
            m.least = Some(over.size.width);
            (m.stand.under, m.stand.above) = (Some(over), true);
        }
    }

    /// Said to a window's router as it is drawn: while one of its menus
    /// (`ours`) is open nothing under it scrolls, and its choices do.
    pub fn name(&self, ours: &[&str], scrollers: &crate::scroll::Scrollers) {
        if let Some(m) = self.open.as_ref().filter(|m| ours.contains(&m.what)) {
            scrollers.name_over(&m.scroll);
        }
    }

    /// Put the open menu away, keeping it for its going.
    pub fn close<V: 'static>(&mut self, cx: &mut Context<V>) {
        if let Some(m) = self.open.take() {
            m.keys.take();
            self.gone = Some((m, Instant::now()));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(MENU_OUT + Duration::from_millis(20)).await;
                let _ = this.update(cx, |_, cx| cx.notify());
            })
            .detach();
        }
    }

    /// The one menu a window would draw: the open one, else the one still
    /// going out. A window asks this, never `open` and `gone` apart: the
    /// one gone is kept long after it went, and asked apart, a window whose
    /// menu had once closed drew every later menu, another window's too.
    pub fn drawn(&self) -> Option<&Menu> {
        self.open.as_ref().or_else(|| self.gone.as_ref().filter(|(_, at)| at.elapsed() < MENU_OUT).map(|(m, _)| m))
    }

    /// What to draw over the view: the open menu, or the one going out.
    /// `pick` answers a choice with the menu's `what` and the choice's id.
    #[allow(clippy::type_complexity)]
    pub fn render<V: 'static>(&self, pick: Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> Option<AnyElement> {
        if let Some(m) = &self.open {
            if m.keys.borrow().is_none() {
                *m.keys.borrow_mut() = Some(take_keys(m, pick.clone(), close.clone(), cx));
            }
            return Some(card(m, None, pick, close, cx));
        }
        let (m, at) = self.gone.as_ref()?;
        (at.elapsed() < MENU_OUT).then(|| card(m, Some(at.elapsed()), pick, close, cx))
    }
}

/// The keys, while the menu is open: before anything under it has them.
#[allow(clippy::type_complexity)]
fn take_keys<V: 'static>(m: &Menu, pick: Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> Subscription {
    let choices: Vec<(usize, SharedString, SharedString)> = m.entries.iter().enumerate().flat_map(|(line, e)| e.choices().into_iter().map(move |(id, words)| (line, id, words))).collect();
    let words: Vec<SharedString> = choices.iter().map(|c| c.2.clone()).collect();
    let (what, lit, rows, head, this) = (m.what, m.lit.clone(), m.scroll.clone(), m.head(), cx.weak_entity());
    let home = cx.active_window();
    cx.intercept_keystrokes(move |e, window, cx| {
        if home.is_some_and(|home| home != window.window_handle()) {
            return;
        }
        let at = lit.borrow().as_ref().and_then(|id| choices.iter().position(|c| c.1 == *id));
        let struck = by_key(&words, at, &e.keystroke);
        if struck != Struck::Past {
            cx.stop_propagation();
        }
        let _ = this.update(cx, |this, cx| {
            match struck {
                Struck::To(ix) => {
                    let (line, id, _) = &choices[ix];
                    *lit.borrow_mut() = Some(id.clone());
                    if let Some(line) = line.checked_sub(head) {
                        rows.scroll_to_item(line);
                    }
                }
                Struck::Take(ix) => pick(this, what, choices[ix].1.clone(), window, cx),
                Struck::Away | Struck::Past => close(this, cx),
                Struck::None => {}
            }
            cx.notify();
        });
    })
}

#[allow(clippy::type_complexity)]
fn card<V: 'static>(m: &Menu, going: Option<Duration>, pick: Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    let what = m.what;
    let keyed = m.lit.borrow().clone();
    let on = |id: &SharedString| keyed.as_ref() == Some(id);
    let rows = m.entries.iter().map(|e| match e.clone() {
        Entry::Rule => div().h(px(1.)).mx(px(8.)).my(px(4.)).bg(theme.border).into_any_element(),
        Entry::Head(name) => div().h(px(24.)).px(px(10.)).pt(px(5.)).text_size(px(11.5)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).truncate().child(name).into_any_element(),
        Entry::Swatches { colors, chosen } => h_flex()
            .h(px(30.))
            .px(px(10.))
            .gap(px(8.))
            .items_center()
            .children(colors.into_iter().enumerate().map(|(n, (id, color))| {
                let pick = pick.clone();
                let hover = format!("menu-{what}-{id}");
                let lit = if on(&id) { 1. } else { crate::widgets::lit(&hover) };
                div()
                    .id(ElementId::Name(hover.clone().into()))
                    .relative()
                    .size(px(20.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .cursor_pointer()
                    // A ring of the ink round the chosen one and, fainter,
                    // round the one under the pointer.
                    .border_2()
                    .border_color(theme.foreground.opacity(if chosen == Some(n) { 0.55 } else { 0.25 * lit }))
                    .when(going.is_none(), |d| d.child(crate::widgets::hover_layer(hover)))
                    .child(div().size(px(14.)).rounded_full().bg(color))
                    .when(going.is_none(), |d| {
                        d.on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            pick(this, what, id.clone(), window, cx)
                        }))
                    })
            }))
            .into_any_element(),
        Entry::Choice { .. } | Entry::Dot { .. } | Entry::Lead { .. } | Entry::Danger { .. } => {
            let mut note: Option<SharedString> = None;
            let danger = matches!(e, Entry::Danger { .. });
            // A led line (a zone) is a size larger, its lead and note too.
            let led = matches!(e, Entry::Lead { .. });
            let (id, mark, label, chosen) = match e.clone() {
                Entry::Lead { id, lead, label, note: n, chosen } => {
                    note = Some(n).filter(|n| !n.is_empty());
                    (id, div().w(px(90.)).flex_shrink_0().text_size(px(14.)).text_color(theme.muted_foreground).child(lead).into_any_element(), label, chosen)
                }
                Entry::Choice { id, icon, label, picture, chosen } => (id, if picture { img(icon).w(px(17.)).h(px(12.)).flex_shrink_0().into_any_element() } else { Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground).into_any_element() }, label, chosen),
                Entry::Dot { id, color, label, chosen } => (id, div().w(px(15.)).flex().justify_center().child(div().size(px(9.)).rounded_full().bg(color)).into_any_element(), label, chosen),
                Entry::Danger { id, icon, label } => (id, Icon::default().path(icon).with_size(px(15.)).text_color(theme.danger).into_any_element(), label, false),
                Entry::Rule | Entry::Head(_) | Entry::Swatches { .. } => unreachable!(),
            };
            let pick = pick.clone();
            let id2 = id.clone();
            let hover = format!("menu-{what}-{id}");
            let wash = if danger { theme.danger.opacity(0.1) } else { theme.foreground.opacity(0.07) };
            h_flex()
                .id(ElementId::Name(format!("menu-{what}-{id}").into()))
                .relative()
                .h(px(if led { 32. } else { 28. }))
                .px(px(10.))
                .gap(px(9.))
                .items_center()
                .rounded(px(6.))
                .text_size(px(if led { 14.5 } else { 13. }))
                .text_color(if danger { theme.danger } else { theme.popover_foreground })
                .cursor_pointer()
                // In the dark appearance the palette's hover is a shade off
                // the card and cannot be seen: a wash of the ink is, of the
                // red under a delete.
                .lights_or(hover, on(&id), wash, wash)
                .child(mark)
                .child(h_flex().flex_1().gap(px(8.)).items_baseline().whitespace_nowrap().child(label).children(note.map(|n| div().text_size(px(13.)).text_color(theme.muted_foreground).child(n))))
                .when(chosen, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(14.)).text_color(theme.link)))
                .when(going.is_none(), |d| {
                    d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        pick(this, what, id2.clone(), window, cx)
                    }))
                })
                .into_any_element()
        }
    });
    // As wide as the control it rises from, or a menu's least.
    let least = m.least.map(|w| m.stand.under.map_or(w, |under| w + m.stand.hung.bounds(under).size.width - under.size.width));
    let body = v_flex().map(|d| match (m.stand.above, least) {
        (true, Some(w)) => d.w(w),
        (_, least) => d.min_w(least.unwrap_or(px(160.)).max(px(160.))),
    });
    let body = match m.most {
        // What stands before the first rule stays at the top (the zone in
        // use), and the rest scrolls under it.
        Some(most) => {
            let mut rows: Vec<AnyElement> = rows.collect();
            let head_n = m.head();
            let most = px(whole_lines(&m.entries[head_n..], f32::from(most)) + if head_n == 0 { 5. } else { 0. });
            let rest = rows.split_off(head_n.min(rows.len()));
            body.child(v_flex().px(px(5.)).when(head_n > 0, |d| d.pt(px(5.))).children(rows)).child(div().relative().child(v_flex().id("menu-rows").max_h(most).overflow_y_scroll().track_scroll(&m.scroll).px(px(5.)).pb(px(5.)).when(head_n == 0, |d| d.pt(px(5.))).children(rest.into_iter().map(|r| div().flex_shrink_0().child(r)))).child(div().absolute().inset_0().child(gpui_component::scroll::Scrollbar::vertical(&m.scroll).mode(gpui_component::scroll::ScrollbarMode::Always))))
        }
        None => body.p(px(5.)).children(rows),
    };
    // The card under the menu bar is as tall as the day chosen has things, and
    // a right press chooses the day: its menu stays as the card grows under it.
    let stand = if what == "card" { m.stand.clone().staying() } else { m.stand.clone() };
    float(body, &stand, &m.born, going, close, cx)
}

/// A small card over the window where `stand` says, kept inside it, on a clear sheet
/// any press off the card puts away: a menu's, or another list's (the
/// editor's days). It comes in from its first draw (`born`) and goes over
/// `going`, taking no press then.
#[allow(clippy::type_complexity)]
pub fn float<V: 'static>(body: Div, stand: &Stand, born: &std::cell::Cell<Option<Instant>>, going: Option<Duration>, close: Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    // Both ways drawn off the menu's own clock on the card, never in an
    // animation's box with an id, which would give every row a new id as
    // the menu came to rest or began to go (`docs/design.md`, A motion
    // keeps no id). The card is solid before its shadow comes, and the
    // shadow goes first (`widgets::lift`).
    let (t, moving) = match going {
        None => {
            let born = born.get().unwrap_or_else(|| {
                let now = Instant::now();
                born.set(Some(now));
                now
            });
            crate::widgets::run(born, MENU_IN)
        }
        Some(gone) => {
            let left = 1. - (gone.as_secs_f32() / MENU_OUT.as_secs_f32()).min(1.);
            (left, left > 0.)
        }
    };
    let (solid, shadow) = lift(t);
    let body = body
        .rounded(px(10.))
        .border_1()
        .border_color(theme.border)
        .bg(theme.popover)
        .shadow(float_shadow_at(&theme, shadow))
        .occlude()
        .opacity(solid)
        .when(moving, |d| d.child(crate::widgets::next_frame()))
        .into_any_element();
    let loose = close.clone();
    let sheet = div().absolute().inset_0();
    let sheet = match going {
        // A press anywhere off the card puts it away; the pointer's hover
        // beside the card is not taken (`widgets::press_off`).
        None => crate::widgets::press_off(sheet.id("menu-sheet"), cx.listener({
            let close = close.clone();
            move |this, _, _, cx| close(this, cx)
        }))
        .into_any_element(),
        Some(_) => sheet.into_any_element(),
    };
    div()
        .absolute()
        .inset_0()
        .child(sheet)
        // Kept inside the window, so the room at its right is the room at its left.
        .child(anchored().position(stand.hung.moved(stand.at)).map(|a| {
            let hook = stand.under.map_or(Hook::Point(stand.at), Hook::Control);
            if stand.stays || going.is_some() { a.hangs_on(&stand.hung, hook) } else { a.hangs(&stand.hung, hook, crate::widgets::told(cx, move |this, _, cx| loose(this, cx))) }
        }).when(stand.above, |a| a.anchor(gpui::Anchor::BottomLeft)).snap_to_window_with_margin(px(8.)).child(body))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::{by_key, whole_lines, Entry, Keystroke, SharedString, Struck};

    #[test]
    fn a_long_menu_ends_at_a_whole_line() {
        let line = || Entry::choice("a", "", "A");
        assert_eq!(whole_lines(&[line(), Entry::Rule, line()], 100.), 65.);
        assert_eq!(whole_lines(&[line(), Entry::Rule, line()], 60.), 37.);
    }

    #[test]
    fn the_keys_go_along_the_choices() {
        let words: Vec<SharedString> = ["Apple", "Banana", "Avocado"].map(Into::into).to_vec();
        let key = |k: &str| Keystroke::parse(k).unwrap();
        let of = |lit, k: &str| by_key(&words, lit, &key(k));
        assert_eq!((of(None, "down"), of(Some(0), "down"), of(Some(2), "down")), (Struck::To(0), Struck::To(1), Struck::To(0)));
        assert_eq!((of(None, "up"), of(Some(1), "up"), of(Some(0), "up")), (Struck::To(2), Struck::To(0), Struck::To(2)));
        assert_eq!((of(None, "enter"), of(Some(1), "enter"), of(Some(1), "space")), (Struck::None, Struck::Take(1), Struck::Take(1)));
        assert_eq!((of(None, "a"), of(Some(0), "a"), of(Some(2), "a"), of(None, "x")), (Struck::To(0), Struck::To(2), Struck::To(0), Struck::None));
        assert_eq!((of(Some(1), "escape"), of(Some(1), "cmd-b")), (Struck::Away, Struck::Past));
        assert_eq!((by_key(&[], None, &key("enter")), by_key(&[], None, &key("escape"))), (Struck::None, Struck::Away));
    }
}
