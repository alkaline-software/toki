//! A calendar's or a list's info, in the details' window beside its row
//! in the sidebar: its name and color, its account, the address a calendar
//! followed is read from, its notes, the people it is shared with and
//! whether anyone may follow it. The same card makes a new calendar or list,
//! and follows a calendar at an address.
//!
//! Nothing is written until Done; then only what changed
//! (`Source::changes`). Putting a calendar away, following it no more and
//! sharing it no more are asked once more on the card, since none of them
//! can be taken back.

use std::rc::Rc;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState, Textarea, TextareaState};
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, Icon, Sizable as _, Size, Theme};

use toki_core::agenda::{Answer, Sharee, Source};

use crate::detail::Detail;
use crate::fonts::words;
use crate::i18n::{phrase, t, tf};
use crate::menu::{Entry, Menus};
use crate::sources::{hsla, same_color, SourceJob, SWATCHES};
use crate::widgets::{Lights as _, anchor, choice_pill, hover_layer, lit, swallow_click, Anchors, Press};

const LABEL_W: f32 = 68.;
const LINE_H: f32 = 34.;
const FIELD_H: f32 = 26.;
/// The anchors of the people's pills, by their place.
const ACCESS: [&str; 12] = ["access-0", "access-1", "access-2", "access-3", "access-4", "access-5", "access-6", "access-7", "access-8", "access-9", "access-10", "access-11"];

/// What the card is for.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum InfoKind {
    Info,
    New,
    Subscribe,
}

/// What the card asks before it is done, of what cannot be taken back.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Ask {
    Delete,
    Unsubscribe,
    StopSharing,
}

/// The field that has the keyboard as the card opens.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum InfoFocus {
    Name,
    Address,
    Person,
    Nothing,
}

/// What the card is opened with, before its window is there to type in.
pub(crate) struct InfoSeed {
    pub events: bool,
    pub kind: InfoKind,
    pub source: Source,
    pub ask: Option<Ask>,
    pub focus: InfoFocus,
    pub accounts: Vec<(String, String)>,
}

pub(crate) struct Info {
    pub events: bool,
    pub kind: InfoKind,
    was: Source,
    pub draft: Source,
    accounts: Vec<(String, String)>,
    name: Entity<InputState>,
    address: Entity<InputState>,
    notes: Entity<TextareaState>,
    person: Entity<InputState>,
    focus: InfoFocus,
    pub ask: Option<Ask>,
    pub(crate) menus: Menus,
    anchors: Anchors,
    done: bool,
}

impl Info {
    pub(crate) fn new(seed: InfoSeed, window: &mut Window, cx: &mut Context<Detail>) -> Self {
        let s = &seed.source;
        let named = match (seed.kind, seed.events) {
            (InfoKind::Subscribe, _) => t("Name from the address"),
            (_, true) => t("New Calendar"),
            (_, false) => t("New List"),
        };
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(named).default_value(s.title.clone()));
        let address = cx.new(|cx| InputState::new(window, cx).placeholder("webcal://").default_value(s.url.clone().unwrap_or_default()));
        let notes = cx.new(|cx| TextareaState::new(window, cx).auto_grow(2, 5).placeholder(t("Add notes")).default_value(s.notes.clone().unwrap_or_default()));
        let person = cx.new(|cx| InputState::new(window, cx).placeholder(t("Add a person by email")));
        for input in [&name, &address] {
            cx.subscribe_in(input, window, |this: &mut Detail, _, ev: &InputEvent, window, cx| match ev {
                InputEvent::Change => this.info_words(cx),
                InputEvent::PressEnter { .. } => this.info_save(window, cx),
                _ => {}
            })
            .detach();
        }
        cx.subscribe_in(&notes, window, |this: &mut Detail, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.info_words(cx),
            InputEvent::PressEnter { secondary: true, .. } => this.info_save(window, cx),
            _ => {}
        })
        .detach();
        cx.subscribe_in(&person, window, |this: &mut Detail, _, ev: &InputEvent, window, cx| {
            if let InputEvent::PressEnter { .. } = ev {
                this.add_person(window, cx);
            }
        })
        .detach();
        Self { events: seed.events, kind: seed.kind, was: seed.source.clone(), draft: seed.source, accounts: seed.accounts, name, address, notes, person, focus: seed.focus, ask: seed.ask, menus: Menus::default(), anchors: Anchors::default(), done: false }
    }

    /// Whether anything in it was changed and is not saved.
    pub(crate) fn written(&self, cx: &App) -> bool {
        !self.done && (self.draft != self.was || !self.person.read(cx).value().trim().is_empty())
    }

    /// The keyboard to the field the card was opened for.
    pub(crate) fn take_focus(&self, window: &mut Window, cx: &mut App) {
        let input = match self.focus {
            InfoFocus::Name => &self.name,
            InfoFocus::Address => &self.address,
            InfoFocus::Person => &self.person,
            InfoFocus::Nothing => return,
        };
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        input.update(cx, |s, cx| s.select_all(window, cx));
    }

    /// Whether the name and the rest are the person's to change.
    fn mine(&self) -> bool {
        self.kind != InfoKind::Info || (self.draft.mine() && (self.draft.writable || self.draft.subscribed || self.draft.owner.is_some()))
    }

    /// Whether it may be shared, being the person's own in an account
    /// that shares.
    fn shares(&self) -> bool {
        self.events && self.kind == InfoKind::Info && self.draft.can_share && self.draft.owner.is_none()
    }
}

impl Detail {
    /// The words of the card's fields into its draft, as they are typed.
    pub(crate) fn info_words(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.info.as_mut() else { return };
        i.draft.title = i.name.read(cx).value().to_string();
        let url = i.address.read(cx).value().trim().to_string();
        i.draft.url = (!url.is_empty()).then_some(url).or_else(|| i.was.url.clone().filter(|_| i.kind == InfoKind::Info && i.was.subscribed));
        let notes = i.notes.read(cx).value().to_string();
        i.draft.notes = (!notes.trim().is_empty()).then_some(notes);
        cx.notify();
    }

    /// A person to share with, from the field under the people: an address
    /// of mail, once.
    fn add_person(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.info.as_mut() else { return };
        let typed = i.person.read(cx).value().trim().to_string();
        let mail = typed.contains('@') && typed.rsplit('@').next().is_some_and(|d| d.contains('.')) && !typed.contains(' ');
        if !mail || i.draft.sharees.iter().any(|s| s.address.eq_ignore_ascii_case(&typed)) {
            return;
        }
        i.draft.sharees.push(Sharee { name: None, address: typed, edits: true, status: Answer::Waiting });
        i.person.update(cx, |s, cx| s.set_value("", window, cx));
        cx.notify();
    }

    /// A color the system's panel chose.
    pub(crate) fn info_color(&mut self, color: [f32; 3], cx: &mut Context<Self>) {
        if let Some(i) = self.info.as_mut() {
            i.draft.color = color;
            cx.notify();
        }
    }

    /// What the card holds, written; or what it asked, done.
    pub(crate) fn info_save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let _ = window;
        if self.info.as_ref().is_none_or(|i| i.done) {
            return;
        }
        self.info_words(cx);
        let Some(i) = self.info.as_mut() else { return };
        let job = match (i.kind, i.ask) {
            (_, Some(Ask::Delete | Ask::Unsubscribe)) => Some(SourceJob::Remove { id: i.was.id.clone() }),
            (_, Some(Ask::StopSharing)) => {
                let mut none = i.was.clone();
                none.sharees.clear();
                none.public = false;
                Some(SourceJob::Change { id: i.was.id.clone(), change: i.was.changes(&none) })
            }
            (InfoKind::New, None) => {
                let title = if i.draft.title.trim().is_empty() { (if i.events { t("New Calendar") } else { t("New List") }).to_string() } else { i.draft.title.trim().to_string() };
                (!i.draft.account_id.is_empty()).then(|| SourceJob::New { events: i.events, account: i.draft.account_id.clone(), title, color: i.draft.color })
            }
            (InfoKind::Subscribe, None) => {
                let Some(url) = i.draft.url.clone().filter(|u| toki_core::agenda::subscription_url(u).is_some()) else { return };
                Some(SourceJob::Subscribe { url, title: i.draft.title.clone(), color: i.draft.color })
            }
            (InfoKind::Info, None) => {
                let mut to = i.draft.clone();
                if to.title.trim().is_empty() {
                    to.title = i.was.title.clone();
                }
                let change = i.was.changes(&to);
                (!change.is_empty()).then(|| SourceJob::Change { id: i.was.id.clone(), change })
            }
        };
        i.done = true;
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                m.detail_editing = false;
                if let Some(job) = job {
                    m.run_source(job, cx);
                }
                m.close_detail(cx);
            });
        });
    }

    /// A choice from one of the card's lists.
    fn info_pick(&mut self, what: &'static str, id: SharedString, cx: &mut Context<Self>) {
        let Some(i) = self.info.as_mut() else { return };
        i.menus.close(cx);
        match what {
            "account" => {
                if let Some((a, n)) = i.accounts.iter().find(|(a, _)| *a == id.as_ref()) {
                    (i.draft.account_id, i.draft.account) = (a.clone(), n.clone());
                }
            }
            "access" => {
                if let Some((edits, address)) = id.split_once('\u{1}') {
                    if let Some(s) = i.draft.sharees.iter_mut().find(|s| s.address == address) {
                        s.edits = edits == "edit";
                    }
                }
            }
            _ => {}
        }
        cx.notify();
    }

    fn info_drop(&mut self, what: &'static str, anchor_id: &'static str, entries: Vec<Entry>, cx: &mut Context<Self>) {
        let window_h = self.placed_h();
        let Some(i) = self.info.as_mut() else { return };
        if i.menus.open.as_ref().is_some_and(|m| m.what == what) {
            i.menus.close(cx);
        } else if let Some(b) = i.anchors.borrow().get(anchor_id).copied() {
            i.menus.show_under(what, b, entries);
            i.menus.fit(b, crate::bubble::SHADE + 8., window_h - 8.);
        }
        cx.notify();
    }

    /// The card: the name at its top and the colors under it, each thing
    /// it has on a line of its own under a name, the people it is shared
    /// with, and at its foot the ways out.
    pub(crate) fn info_content(&mut self, theme: &Theme, cx: &mut Context<Self>) -> Div {
        let Some(i) = self.info.as_ref() else { return div() };
        let mine = i.mine();
        let ink = theme.foreground;
        let line = |name: &'static str, control: AnyElement| h_flex().min_h(px(LINE_H)).items_center().gap(px(10.)).child(div().w(px(LABEL_W)).flex_shrink_0().text_size(px(12.5)).text_color(theme.muted_foreground).truncate().child(words(t(name)))).child(h_flex().flex_1().min_w_0().items_center().gap(px(6.)).child(control));
        let field = |input: &Entity<InputState>| -> Div {
            div().h(px(FIELD_H)).flex_1().min_w_0().px(px(8.)).flex().items_center().rounded(px(7.)).bg(gpui_component::input::ground(&theme)).text_size(px(12.5)).child(Input::new(input).appearance(false).bordered(false).px_0().with_size(Size::Small))
        };
        let quiet = |text: String| div().min_w_0().truncate().text_size(px(12.5)).text_color(ink.opacity(0.78)).child(words(text)).into_any_element();
        let anchors = i.anchors.clone();
        let pill = |id: &'static str, label: String| -> Stateful<Div> {
            let key = format!("info-{id}");
            h_flex()
                .id(id)
                .relative()
                .h(px(FIELD_H))
                .min_w_0()
                .px(px(9.))
                .gap(px(6.))
                .items_center()
                .rounded(px(7.))
                .border_1()
                .border_color(ink.opacity(0.16))
                .bg(ink.opacity(0.06 * lit(&key)))
                .text_size(px(12.5))
                .cursor_pointer()
                .child(anchor(&anchors, id))
                .child(hover_layer(key))
                .child(div().min_w_0().truncate().child(words(label)))
                .child(Icon::default().path("icons/chevrons-up-down.svg").with_size(px(12.)).text_color(theme.muted_foreground))
        };
        let small = |id: String, icon: &'static str, tip_words: &'static str| {
            let key = format!("info-{id}");
            div()
                .id(ElementId::Name(key.clone().into()))
                .relative()
                .size(px(FIELD_H))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(7.))
                .cursor_pointer()
                .lights(key, ink.opacity(0.07))
                .managed_tooltip(move |window, cx| crate::widgets::tip(tip_words, window, cx))
                .child(Icon::default().path(icon).with_size(px(14.)).text_color(theme.muted_foreground))
        };
        // The name, where it may be changed.
        let title = if mine { div().pb(px(4.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(Input::new(&i.name).appearance(false).bordered(false).px_0().with_size(Size::Large)) } else { div().pb(px(8.)).pt(px(4.)).text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(words(i.draft.title.clone())) };
        // The colors, the person's own last.
        let color = i.draft.color;
        let own = !SWATCHES.iter().any(|c| same_color(*c, color));
        let swatch = |n: usize, c: [f32; 3], cx: &mut Context<Self>| {
            let key = format!("info-color-{n}");
            div()
                .id(ElementId::Name(key.clone().into()))
                .relative()
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(ink.opacity(if same_color(c, color) { 0.55 } else { 0.25 * lit(&key) }))
                .child(hover_layer(key))
                .child(div().size(px(16.)).rounded_full().bg(hsla(c)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    this.info_color(c, cx);
                }))
        };
        let mut colors: Vec<AnyElement> = SWATCHES.iter().enumerate().map(|(n, c)| swatch(n, *c, cx).into_any_element()).collect();
        let custom_key = "info-color-own";
        colors.push(
            div()
                .id(custom_key)
                .relative()
                .size(px(22.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .border_2()
                .border_color(ink.opacity(if own { 0.55 } else { 0.25 * lit(custom_key) }))
                .child(hover_layer(custom_key))
                .managed_tooltip(|window, cx| crate::widgets::tip(t("Custom Color…"), window, cx))
                .child(div().size(px(16.)).rounded_full().flex().items_center().justify_center().when(own, |d| d.bg(hsla(color))).when(!own, |d| d.border_1().border_color(ink.opacity(0.3)).child(Icon::default().path("icons/plus.svg").with_size(px(10.)).text_color(theme.muted_foreground))))
                .on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    let toki = this.toki.clone();
                    cx.defer(move |cx| {
                        let _ = toki.update(cx, |m, cx| m.pick_custom_color(color, cx));
                    });
                }))
                .into_any_element(),
        );
        let mut lines: Vec<AnyElement> = Vec::new();
        if mine {
            lines.push(h_flex().h(px(LINE_H)).gap(px(6.)).items_center().children(colors).into_any_element());
        }
        // Where it is kept.
        match i.kind {
            InfoKind::New => {
                let entries: Vec<Entry> = i.accounts.iter().map(|(a, n)| Entry::Choice { id: a.clone().into(), icon: "icons/user.svg", label: n.clone().into(), picture: false, chosen: *a == i.draft.account_id }).collect();
                let name = i.draft.account.clone();
                lines.push(line(phrase("Account"), pill("account", name).on_click(cx.listener(move |this, _, _, cx| this.info_drop("account", "account", entries.clone(), cx))).into_any_element()).into_any_element());
            }
            InfoKind::Info if !i.draft.account.is_empty() => lines.push(line(phrase("Account"), quiet(i.draft.account.clone())).into_any_element()),
            _ => {}
        }
        if let Some(owner) = &i.draft.owner {
            lines.push(line(phrase("Shared by"), quiet(owner.clone())).into_any_element());
        }
        if i.kind == InfoKind::Subscribe || i.draft.subscribed {
            let url = i.draft.url.clone().unwrap_or_default();
            let copy = small("copy-url".into(), "icons/copy.svg", t("Copy URL to Clipboard")).on_click(cx.listener(move |_, _, window, cx| {
                swallow_click(window, cx);
                cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
            }));
            lines.push(line(phrase("Address"), h_flex().flex_1().min_w_0().gap(px(6.)).child(field(&i.address)).when(i.kind == InfoKind::Info, |d| d.child(copy)).into_any_element()).into_any_element());
        }
        if i.kind == InfoKind::Info && !i.draft.writable && !i.draft.subscribed && i.draft.owner.is_none() {
            lines.push(line(phrase("Changes"), quiet(t("Read only").into())).into_any_element());
        }
        // The people it is shared with, each with what they may do.
        let mut people: Vec<AnyElement> = Vec::new();
        if i.shares() {
            people.push(div().pt(px(10.)).pb(px(4.)).text_size(px(12.)).font_weight(FontWeight::SEMIBOLD).text_color(theme.muted_foreground).child(words(t("Shared With"))).into_any_element());
            for s in &i.draft.sharees {
                let answer = match s.status {
                    Answer::Waiting => Some(t("Invited")),
                    Answer::Declined => Some(t("Declined")),
                    _ => None,
                };
                let address = s.address.clone();
                let entries = vec![
                    Entry::Choice { id: format!("edit\u{1}{address}").into(), icon: "icons/pencil-simple.svg", label: t("View & Edit").into(), picture: false, chosen: s.edits },
                    Entry::Choice { id: format!("view\u{1}{address}").into(), icon: "icons/eye.svg", label: t("View Only").into(), picture: false, chosen: !s.edits },
                ];
                let gone = address.clone();
                // A list drops from each person's pill: the first few have one.
                let Some(anchor_id) = ACCESS.get(people.len().saturating_sub(1)).copied() else { continue };
                people.push(
                    h_flex()
                        .min_h(px(LINE_H))
                        .gap(px(8.))
                        .items_center()
                        .child(v_flex().flex_1().min_w_0().child(div().truncate().text_size(px(12.5)).child(words(s.shown().to_string()))).children(answer.map(|a| div().text_size(px(11.)).text_color(theme.muted_foreground).child(words(a)))))
                        .child(pill(anchor_id, (if s.edits { t("View & Edit") } else { t("View Only") }).into()).flex_shrink_0().on_click(cx.listener(move |this, _, _, cx| this.info_drop("access", anchor_id, entries.clone(), cx))))
                        .child(small(format!("remove-{address}"), "icons/close.svg", t("Stop Sharing with This Person")).on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            if let Some(i) = this.info.as_mut() {
                                i.draft.sharees.retain(|s| s.address != gone);
                            }
                            cx.notify();
                        })))
                        .into_any_element(),
                );
            }
            people.push(h_flex().h(px(LINE_H)).gap(px(6.)).items_center().child(field(&i.person)).child(small("add-person".into(), "icons/plus.svg", t("Share")).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.add_person(window, cx);
            }))).into_any_element());
        }
        if i.events && i.kind == InfoKind::Info && i.draft.can_publish && i.draft.owner.is_none() {
            let public = i.draft.public;
            let turn = self.motion.switch("public", public, Rc::new(|this: &mut Detail, on, _, cx| {
                if let Some(i) = this.info.as_mut() {
                    i.draft.public = on;
                }
                cx.notify();
            }), cx);
            let Some(i) = self.info.as_ref() else { return div() };
            let link = i.draft.public_url.clone().filter(|_| public && i.was.public);
            let copy = link.map(|url| small("copy-public".into(), "icons/copy.svg", t("Copy URL to Clipboard")).on_click(cx.listener(move |_, _, window, cx| {
                swallow_click(window, cx);
                cx.write_to_clipboard(ClipboardItem::new_string(url.clone()));
            })));
            people.push(line(phrase("Public"), h_flex().flex_1().gap(px(8.)).items_center().child(turn).child(div().flex_1()).children(copy).into_any_element()).into_any_element());
        }
        let Some(i) = self.info.as_ref() else { return div() };
        let notes = (i.events && mine && i.kind == InfoKind::Info).then(|| div().mt(px(6.)).px(px(8.)).py(px(5.)).rounded(px(7.)).border_1().border_color(ink.opacity(0.16)).text_size(px(12.5)).child(Textarea::new(&i.notes).appearance(false).bordered(false)));
        let foot = match i.ask {
            Some(ask) => {
                let name = i.was.title.clone();
                let (said, act) = match ask {
                    Ask::Delete if i.events => (tf("Delete “{name}”? Its events go with it, and this cannot be undone.", &[("name", &name)]), t("Delete")),
                    Ask::Delete => (tf("Delete “{name}”? Its reminders go with it, and this cannot be undone.", &[("name", &name)]), t("Delete")),
                    Ask::Unsubscribe => (tf("Stop following “{name}”?", &[("name", &name)]), t("Unsubscribe")),
                    Ask::StopSharing => (tf("Stop sharing “{name}”? Everyone it is shared with loses it.", &[("name", &name)]), t("Stop Sharing")),
                };
                v_flex()
                    .mt(px(12.))
                    .gap(px(10.))
                    .child(div().h(px(1.)).bg(crate::card::line(theme)))
                    .child(div().text_size(px(12.5)).line_height(px(18.)).child(words(said)))
                    .child(
                        h_flex()
                            .gap(px(8.))
                            .child(div().flex_1())
                            .child(choice_pill("info-ask-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, theme).on_click(cx.listener(|this, _, window, cx| {
                                swallow_click(window, cx);
                                let opened = this.info.as_ref().is_some_and(|i| i.focus == InfoFocus::Nothing);
                                if let Some(i) = this.info.as_mut() {
                                    i.ask = None;
                                }
                                // Asked from the menu: the card was only the question.
                                if opened {
                                    this.info_cancel(cx);
                                }
                                cx.notify();
                            })))
                            .child(choice_pill("info-ask-do", if ask == Ask::StopSharing { "icons/user-x.svg" } else { "icons/trash.svg" }, act, Press::Danger, false, theme).on_click(cx.listener(|this, _, window, cx| {
                                swallow_click(window, cx);
                                this.info_save(window, cx);
                            }))),
                    )
                    .into_any_element()
            }
            None => {
                let away = match i.kind {
                    InfoKind::Info if i.draft.subscribed && i.draft.mine() => Some((Ask::Unsubscribe, "icons/trash.svg", t("Unsubscribe"))),
                    InfoKind::Info if i.draft.writable && i.draft.mine() && i.draft.owner.is_none() => Some((Ask::Delete, "icons/trash.svg", t("Delete"))),
                    _ => None,
                };
                let done = match i.kind {
                    InfoKind::Info => t("Done"),
                    InfoKind::New => t("Create"),
                    InfoKind::Subscribe => t("Subscribe"),
                };
                let ready = match i.kind {
                    InfoKind::New => !i.draft.account_id.is_empty(),
                    InfoKind::Subscribe => i.draft.url.as_deref().is_some_and(|u| toki_core::agenda::subscription_url(u).is_some()),
                    InfoKind::Info => true,
                };
                h_flex()
                    .mt(px(14.))
                    .gap(px(8.))
                    .items_center()
                    .children(away.map(|(ask, icon, label)| {
                        choice_pill("info-away", icon, label, Press::Danger, false, theme).on_click(cx.listener(move |this, _, window, cx| {
                            swallow_click(window, cx);
                            if let Some(i) = this.info.as_mut() {
                                i.ask = Some(ask);
                            }
                            cx.notify();
                        }))
                    }))
                    .child(div().flex_1())
                    .child(choice_pill("info-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, false, theme).on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        this.info_cancel(cx);
                    })))
                    .child(choice_pill("info-done", "icons/check.svg", done, Press::Primary, !ready, theme).when(ready, |p| {
                        p.on_click(cx.listener(|this, _, window, cx| {
                            swallow_click(window, cx);
                            this.info_save(window, cx);
                        }))
                    }))
                    .into_any_element()
            }
        };
        v_flex().p(px(16.)).child(title).child(div().h(px(1.)).mb(px(4.)).bg(crate::card::line(theme))).children(lines).children(notes).children(people).child(foot)
    }

    /// The card put away, nothing written.
    pub(crate) fn info_cancel(&mut self, cx: &mut Context<Self>) {
        if let Some(i) = self.info.as_mut() {
            i.done = true;
        }
        let toki = self.toki.clone();
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                m.detail_editing = false;
                m.close_detail(cx);
            });
        });
    }

    /// The card's lists over its window.
    pub(crate) fn info_overlays(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let Some(i) = self.info.as_ref() else { return Vec::new() };
        let pick = Rc::new(|this: &mut Detail, what: &'static str, id: SharedString, _: &mut Window, cx: &mut Context<Detail>| this.info_pick(what, id, cx));
        let close = Rc::new(|this: &mut Detail, cx: &mut Context<Detail>| {
            if let Some(i) = this.info.as_mut() {
                i.menus.close(cx);
            }
            cx.notify();
        });
        i.menus.render(pick, close, cx).into_iter().collect()
    }

    /// Escape on the card: a list open goes, else the question, else the card.
    pub(crate) fn info_escape(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.info.as_mut() else { return };
        if i.menus.open.is_some() {
            i.menus.close(cx);
        } else if i.ask.is_some() && i.focus != InfoFocus::Nothing {
            i.ask = None;
        } else {
            self.info_cancel(cx);
        }
        cx.notify();
    }

    /// For a script: the card filled and pressed as a person does.
    pub(crate) fn info_probe(&mut self, name: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(i) = self.info.as_ref() else { return };
        let set = |input: &Entity<InputState>, value: &str, window: &mut Window, cx: &mut Context<Self>| {
            let value = value.to_string();
            input.update(cx, |s, cx| s.set_value(value, window, cx));
        };
        match name {
            "type" => {
                let input = i.name.clone();
                set(&input, value, window, cx);
                self.info_words(cx);
            }
            "address" => {
                let input = i.address.clone();
                set(&input, value, window, cx);
                self.info_words(cx);
            }
            "person" => {
                let input = i.person.clone();
                set(&input, value, window, cx);
                self.add_person(window, cx);
            }
            "color" => {
                if let Some(c) = value.parse::<usize>().ok().and_then(|n| SWATCHES.get(n)) {
                    self.info_color(*c, cx);
                }
            }
            "view-only" => {
                if let Some(i) = self.info.as_mut() {
                    if let Some(s) = i.draft.sharees.iter_mut().find(|s| s.address == value) {
                        s.edits = false;
                    }
                }
            }
            "public" => {
                if let Some(i) = self.info.as_mut() {
                    i.draft.public = value == "on";
                }
            }
            "away" => {
                if let Some(i) = self.info.as_mut() {
                    i.ask = Some(if i.draft.subscribed { Ask::Unsubscribe } else { Ask::Delete });
                }
            }
            "save" => self.info_save(window, cx),
            "cancel" => self.info_cancel(cx),
            _ => {}
        }
        cx.notify();
    }
}
