//! The main window's reminders (`shell.rs`): the list chosen in the sidebar
//! (all of them, today's, those with a day, or one list), in the groups the
//! card has them in, each with its tick, its day and its list, and at the
//! foot a line to write a new one on.

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use toki_core::agenda::{groups, Group, Reminder};

use crate::card::{group_name, line, marked_title, on_color, seen};
use crate::fonts::words;
use crate::i18n::t;
use crate::sys::{day_text, time_text, Shape};
use crate::toki::{color, row_key, Toki};
use crate::widgets::{Lights as _, hover_layer, lit, mix, next_frame, swallow_click};

/// Everything readable stands in one column this wide, in the middle.
const READ_W: f32 = 720.;

/// How far down the page its reminders begin, how tall a group's name is, and
/// about how tall a reminder before it is drawn.
const HEAD_H: f32 = 76.;
const GROUP_H: f32 = 41.;
const TASK_GUESS: f32 = 62.;

impl Toki {
    /// The reminders of the list shown, open ones and those leaving.
    fn shown_reminders(&self) -> Vec<Reminder> {
        let today = self.today;
        let keep = |r: &Reminder| match self.main.list.as_str() {
            "all" => true,
            "today" => r.due.is_some_and(|d| d.on() <= today),
            "scheduled" => r.due.is_some(),
            id => r.source == id,
        };
        let mut all: Vec<Reminder> = self.reminders.iter().filter(|r| !r.done && keep(r)).cloned().collect();
        all.extend(self.left.values().map(|l| l.reminder.clone()).filter(|r| keep(r)));
        all
    }

    pub(crate) fn render_tasks(&mut self, _: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let all = self.shown_reminders();
        let found: Vec<(Group, Vec<Reminder>)> = groups(&all, self.today).into_iter().map(|(g, l)| (g, l.into_iter().cloned().collect())).collect();
        let count = all.iter().filter(|r| !self.left.contains_key(&row_key(r))).count();
        let one_list = self.lists.iter().any(|s| s.id == self.main.list);
        let ink = self.lists.iter().find(|s| s.id == self.main.list).map_or(theme.foreground, |s| seen(color(s), &theme));
        let head = h_flex()
            .pt(px(26.))
            .pb(px(8.))
            .items_baseline()
            .justify_between()
            .child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).text_color(ink).child(words(self.list_name(&self.main.list))))
            .child(div().text_size(px(26.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(count.to_string()));
        let mut rows = crate::sight::Rows::new(&self.main.page_scroll, HEAD_H, 0., TASK_GUESS);
        for (group, list) in found {
            let name = div().pt(px(16.)).pb(px(4.)).text_size(px(12.5)).font_weight(FontWeight::SEMIBOLD).text_color(if group == Group::Overdue { theme.danger } else { theme.muted_foreground }).child(words(group_name(group))).into_any_element();
            // A name is drawn wherever it is: there are few.
            rows.passes(Some(GROUP_H), true);
            rows.row(name);
            for r in list {
                let key = row_key(&r);
                let tall = self.main.places.borrow().get(&format!("main:task-{key}")).map(|b| f32::from(b.size.height));
                if !rows.passes(tall, self.left.contains_key(&key) || self.detail.as_ref().is_some_and(|d| d.key == key)) {
                    rows.row(self.render_task(&r, !one_list, cx));
                }
            }
        }
        let empty = rows.is_empty();
        let rows = rows.done();
        // A line at the foot to write a new one on.
        let key = "main-task-new".to_string();
        let places = self.main.places.clone();
        let new = h_flex()
            .id("main-task-new")
            .relative()
            .mt(px(10.))
            .h(px(36.))
            .px(px(10.))
            .gap(px(10.))
            .items_center()
            .rounded(px(8.))
            .cursor_pointer()
            .text_color(theme.muted_foreground)
            .lights(key, theme.foreground.opacity(0.05))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert("main:task-new".into(), b); }, |_, _, _, _| ()).absolute().inset_0())
            .on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.main_anchor = Some("main:task-new".into());
                this.main_new(true, None, cx);
                this.main_anchor = None;
            }))
            .child(Icon::default().path(crate::widgets::lively("main-task-new", "icons/circle-plus.svg")).with_size(px(17.)))
            .child(words(t("New Reminder")));
        self.main.scrollers.name(&self.main.page_scroll);
        let list = v_flex()
            .w_full()
            .max_w(px(READ_W))
            .px(px(28.))
            .pb(px(40.))
            .child(head)
            .child(div().h(px(1.)).bg(line(&theme)))
            .children(rows)
            .when(empty, |d| d.child(div().py(px(24.)).text_color(theme.muted_foreground).child(words(t("No reminders")))))
            .child(new);
        div()
            .relative()
            .size_full()
            .child(div().id("main-tasks").size_full().overflow_y_scroll().track_scroll(&self.main.page_scroll).child(h_flex().w_full().justify_center().child(list)))
            .children(crate::widgets::edge_fade(&self.main.page_scroll, theme.background, true, px(0.)))
            .vertical_scrollbar(&self.main.page_scroll)
            .into_any_element()
    }

    /// A reminder: its tick, its name and notes, and when it is due, with
    /// its list's dot where all lists show.
    fn render_task(&mut self, r: &Reminder, with_list: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let key = row_key(r);
        let source = self.source(&r.source).cloned();
        let ink = source.as_ref().map_or(theme.muted_foreground, |s| seen(color(s), &theme));
        let leaving = self.left.get(&key);
        let done = self.flips.get(&r.id).copied().unwrap_or(leaving.is_some_and(|l| l.ticked) || r.done);
        let filling = self.motion.amount(&format!("main-tick-{}", r.id), done, cx).unwrap_or(if done { 1. } else { 0. });
        let ring_key = format!("main-ring-{key}");
        let ring = lit(&ring_key);
        let id = r.id.clone();
        let tick = div()
            .id(ElementId::Name(format!("main-tick-{key}").into()))
            .relative()
            .mt(px(1.))
            .m(px(-4.))
            .p(px(4.))
            .flex_shrink_0()
            .cursor_pointer()
            .child(hover_layer(ring_key))
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.tick(id.clone(), !done, cx);
            }))
            .child(
                div()
                    .relative()
                    .size(px(18.))
                    .rounded_full()
                    .border_2()
                    .border_color(ink.opacity(0.75 + 0.25 * ring))
                    .bg(ink.opacity(0.2 * ring))
                    .when(filling > 0., |d| d.child(div().absolute().top(px(-2.)).left(px(-2.)).size(px(18.)).rounded_full().bg(ink).opacity(filling).flex().items_center().justify_center().child(Icon::default().path("icons/check.svg").with_size(px(12.)).text_color(on_color(ink)))))
                    .when(filling > 0. && filling < 1., |d| d.child(next_frame())),
            );
        let overdue = r.due.is_some_and(|d| d.on() < self.today);
        let this_year = self.today.year;
        let due = r.due.map(|d| {
            let day = if d.on() == self.today { t("Today").to_string() } else if d.on() == self.today.plus(1) { t("Tomorrow").to_string() } else { day_text(if d.year == this_year { Shape::Short } else { Shape::ShortYear }, d.on()) };
            match d.minute() {
                Some(m) => format!("{day} {}", time_text(m)),
                None => day,
            }
        });
        let notes = r.notes.as_deref().map(|n| toki_core::agenda::notes(n).0).map(|n| n.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|n| !n.is_empty());
        let mut facts: Vec<AnyElement> = Vec::new();
        if let Some(d) = due {
            facts.push(div().text_color(if overdue { theme.danger } else { theme.muted_foreground }).child(words(d)).into_any_element());
        }
        if let Some((every, n)) = r.repeats() {
            facts.push(h_flex().gap(px(3.)).items_center().text_color(theme.muted_foreground).child(Icon::default().path("icons/repeat.svg").with_size(px(11.))).child(words(group_name(Group::Each(every, n)))).into_any_element());
        }
        if with_list {
            if let Some(s) = &source {
                facts.push(h_flex().gap(px(5.)).items_center().text_color(theme.muted_foreground).child(div().size(px(7.)).rounded_full().bg(ink)).child(words(s.title.clone())).into_any_element());
            }
        }
        let place = format!("main:task-{key}");
        let hover = format!("main-task-{key}");
        let open = self.detail.as_ref().is_some_and(|d| d.key == key);
        let ground = theme.foreground.opacity(mix(theme.foreground.opacity(0.), theme.foreground.opacity(0.05), lit(&hover).max(if open { 1. } else { 0. })).a);
        let (places, at, pressed, anchor, menu_key, menu_place) = (self.main.places.clone(), place.clone(), key.clone(), place.clone(), key.clone(), place.clone());
        h_flex()
            .id(ElementId::Name(place.clone().into()))
            .relative()
            .items_start()
            .gap(px(12.))
            .px(px(10.))
            .py(px(9.))
            .rounded(px(8.))
            .bg(ground)
            .border_b_1()
            .border_color(line(&theme).opacity(0.5))
            .child(hover_layer(hover))
            .child(canvas(move |b, _, _| { places.borrow_mut().insert(at, b); }, |_, _, _, _| ()).absolute().inset_0())
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                swallow_click(window, cx);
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
            .child(tick)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap(px(2.))
                    .child(div().text_size(px(14.)).line_height(px(19.)).when(done, |d| d.text_color(theme.muted_foreground)).child(words(marked_title(r))))
                    .children(notes.map(|n| div().text_size(px(12.5)).line_height(px(17.)).text_color(theme.muted_foreground).line_clamp(2).text_ellipsis().child(words(n))))
                    .when(!facts.is_empty(), |d| d.child(h_flex().gap(px(12.)).text_size(px(12.)).children(facts))),
            )
            .into_any_element()
    }
}
