//! A menu of the app's own: at a right click, or dropped down from a
//! pill. A small card at the pointer, kept inside the window, over a
//! clear sheet any click or Escape puts away. Each choice has an icon
//! before its words, choices of one kind stand together with a line
//! between the groups, and the card is as wide as its longest choice.
//!
//! It comes in over `MENU_IN`, rising a few pixels into place as it fades
//! in, and goes out over `MENU_OUT`, fading where it was: what was closed
//! is kept for that moment and drawn once more, taking no click. Both are
//! drawn off the menu's own clock (`Menu::born`, `Menus::gone`), on the
//! card itself, so a row keeps its id from coming to going. The
//! toolkit's own popover has no way out but at once, which is why this
//! is the app's.

use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use crate::widgets::{float_shadow_at, lift, swallow_click, MENU_IN, MENU_OUT};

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

#[derive(Clone)]
pub struct Menu {
    /// Which menu it is, for the view that answers its choices.
    pub what: &'static str,
    pub at: Point<Pixels>,
    /// Its least width, where it drops from a control: as wide as the
    /// control, or its rows' where they are wider.
    pub least: Option<Pixels>,
    /// Its foot at `at`, rising from what opened it at the sidebar's foot.
    pub above: bool,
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
}

/// How tall a menu of these lines stands, its room round them included.
pub fn height_of(entries: &[Entry]) -> f32 {
    10. + entries.iter().map(|e| match e {
        Entry::Rule => 9.,
        Entry::Head(_) => 24.,
        Entry::Lead { .. } => 32.,
        _ => 28.,
    }).sum::<f32>()
}

/// A view's menu: the one open, and the one going out.
#[derive(Default)]
pub struct Menus {
    pub open: Option<Menu>,
    pub gone: Option<(Menu, Instant)>,
}

impl Menus {
    pub fn show(&mut self, what: &'static str, at: Point<Pixels>, entries: Vec<Entry>) {
        // Its rows are dark, whatever lit in the last one.
        crate::widgets::forget_hovers("menu-");
        self.open = Some(Menu { what, at, least: None, above: false, entries, born: Default::default(), most: None, pinned: false, scroll: ScrollHandle::new() });
    }

    /// The same, dropped from under a control that stands at `under`
    /// (`widgets::anchor`): its top left a little below the control's
    /// bottom left, as wide as the control at least. A list a control
    /// drops comes from the control, never from where the pointer pressed.
    pub fn show_under(&mut self, what: &'static str, under: Bounds<Pixels>, entries: Vec<Entry>) {
        self.show(what, point(under.origin.x, under.bottom() + px(4.)), entries);
        if let Some(m) = self.open.as_mut() {
            m.least = Some(under.size.width);
        }
    }

    /// The same, rising from over a control that stands at `over`: its
    /// foot a little over the control's top, as wide as the control.
    pub fn show_over(&mut self, what: &'static str, over: Bounds<Pixels>, entries: Vec<Entry>) {
        self.show(what, point(over.origin.x, over.origin.y - px(6.)), entries);
        if let Some(m) = self.open.as_mut() {
            m.least = Some(over.size.width);
            m.above = true;
        }
    }

    /// Put the open menu away, keeping it for its going.
    pub fn close<V: 'static>(&mut self, cx: &mut Context<V>) {
        if let Some(m) = self.open.take() {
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
    pub fn render<V: 'static>(&self, pick: std::rc::Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: std::rc::Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> Option<AnyElement> {
        if let Some(m) = &self.open {
            return Some(card(m, None, pick, close, cx));
        }
        let (m, at) = self.gone.as_ref()?;
        (at.elapsed() < MENU_OUT).then(|| card(m, Some(at.elapsed()), pick, close, cx))
    }
}

#[allow(clippy::type_complexity)]
fn card<V: 'static>(m: &Menu, going: Option<Duration>, pick: std::rc::Rc<dyn Fn(&mut V, &'static str, SharedString, &mut Window, &mut Context<V>)>, close: std::rc::Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    let what = m.what;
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
                let lit = crate::widgets::lit(&hover).0;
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
                .bg(if danger { theme.danger.opacity(0.1) } else { theme.foreground.opacity(0.07) }.opacity(crate::widgets::lit(&hover).0))
                .when(going.is_none(), |d| d.child(crate::widgets::hover_layer(hover)))
                .child(mark)
                .child(h_flex().flex_1().gap(px(8.)).items_baseline().whitespace_nowrap().child(label).children(note.map(|n| div().text_size(px(13.)).text_color(theme.muted_foreground).child(n))))
                .when(chosen, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(14.)).text_color(theme.primary)))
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
    let body = v_flex().map(|d| match (m.above, m.least) {
        (true, Some(w)) => d.w(w),
        (_, least) => d.min_w(least.unwrap_or(px(160.)).max(px(160.))),
    });
    let body = match m.most {
        // What stands before the first rule stays at the top (the zone in
        // use), and the rest scrolls under it.
        Some(most) => {
            let mut rows: Vec<AnyElement> = rows.collect();
            let head_n = if m.pinned { m.entries.iter().position(|e| matches!(e, Entry::Rule)).map_or(0, |r| r + 1) } else { 0 };
            let rest = rows.split_off(head_n.min(rows.len()));
            body.child(v_flex().px(px(5.)).when(head_n > 0, |d| d.pt(px(5.))).children(rows)).child(div().relative().child(v_flex().id("menu-rows").max_h(most).overflow_y_scroll().track_scroll(&m.scroll).px(px(5.)).pb(px(5.)).when(head_n == 0, |d| d.pt(px(5.))).children(rest.into_iter().map(|r| div().flex_shrink_0().child(r)))).child(div().absolute().inset_0().child(gpui_component::scroll::Scrollbar::vertical(&m.scroll).mode(gpui_component::scroll::ScrollbarMode::Always))))
        }
        None => body.p(px(5.)).children(rows),
    };
    float(body, m.at, m.above, &m.born, going, close, cx)
}

/// A small card over the window at `at`, kept inside it, on a clear sheet
/// any press off the card puts away: a menu's, or another list's (the
/// editor's days). It comes in from its first draw (`born`) and goes over
/// `going`, taking no press then.
#[allow(clippy::type_complexity)]
pub fn float<V: 'static>(body: Div, at: Point<Pixels>, above: bool, born: &std::cell::Cell<Option<Instant>>, going: Option<Duration>, close: std::rc::Rc<dyn Fn(&mut V, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
    let theme = cx.theme().clone();
    // Both ways drawn off the menu's own clock on the card, never in an
    // animation's box with an id, which would give every row a new id as
    // the menu came to rest or began to go (`docs/design.md`, A motion
    // keeps no id). The card is solid before its shadow comes, and the
    // shadow goes first (`widgets::lift`).
    let (t, rise, moving) = match going {
        None => {
            let born = born.get().unwrap_or_else(|| {
                let now = Instant::now();
                born.set(Some(now));
                now
            });
            let run = (born.elapsed().as_secs_f32() / MENU_IN.as_secs_f32()).min(1.);
            (run, if above { 4. } else { -4. } * (1. - ease_out_quint()(run)), run < 1.)
        }
        Some(gone) => {
            let left = 1. - (gone.as_secs_f32() / MENU_OUT.as_secs_f32()).min(1.);
            (left, 0., left > 0.)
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
        .mt(px(rise))
        .when(moving, |d| d.child(crate::widgets::next_frame()))
        .into_any_element();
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
        .child(anchored().position(at).when(above, |a| a.anchor(gpui::Anchor::BottomLeft)).snap_to_window_with_margin(px(8.)).child(body))
        .into_any_element()
}
