//! The person's calendars and lists themselves: made, renamed, colored,
//! shared, followed at an address, and put away. The main window's sidebar
//! offers each of these on a calendar's menu, as the system's Calendar does;
//! a calendar's info (`info.rs`) holds the rest.
//!
//! A write goes to the store's thread (`sys/store.rs`), and the calendars
//! are read again once the system has it. Sharing, following at an address
//! and making a calendar public are not in the system's published
//! interface: the store asks for them only where the system answers, and
//! where it does not they are not offered.


use gpui::*;
use gpui_component::input::{InputEvent, InputState};

use toki_core::agenda::{Source, SourceChange};

use crate::i18n::{t, tf};
use crate::menu::Entry;
use crate::toki::Toki;

/// The colors a calendar's menu offers, as the system's Calendar has them:
/// red, orange, yellow, green, blue, purple, brown.
pub(crate) const SWATCHES: [[f32; 3]; 7] = [[1., 0.231, 0.188], [1., 0.584, 0.], [1., 0.8, 0.], [0.204, 0.78, 0.349], [0., 0.478, 1.], [0.8, 0.341, 0.882], [0.635, 0.518, 0.369]];

/// A write to a calendar or a list itself.
#[derive(Clone, Debug)]
pub(crate) enum SourceJob {
    Change { id: String, change: SourceChange },
    Remove { id: String },
    New { events: bool, account: String, title: String, color: [f32; 3] },
    Subscribe { url: String, title: String, color: [f32; 3] },
}

/// A calendar or a list being renamed where it stands in the sidebar.
pub(crate) struct Renaming {
    pub events: bool,
    pub id: String,
    pub input: Entity<InputState>,
}

/// Whether two colors are the same to the eye.
pub(crate) fn same_color(a: [f32; 3], b: [f32; 3]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02)
}

pub(crate) fn hsla(c: [f32; 3]) -> Hsla {
    Rgba { r: c[0], g: c[1], b: c[2], a: 1. }.into()
}

impl Toki {
    pub(crate) fn source_of(&self, events: bool, id: &str) -> Option<&Source> {
        (if events { &self.calendars } else { &self.lists }).iter().find(|s| s.id == id)
    }

    /// The row of colors for a calendar's menu, its own ringed.
    pub(crate) fn swatches(&self, color: [f32; 3]) -> Entry {
        let colors = SWATCHES.iter().enumerate().map(|(n, c)| (SharedString::from(format!("color-{n}")), hsla(*c))).collect();
        Entry::Swatches { colors, chosen: SWATCHES.iter().position(|c| same_color(*c, color)) }
    }

    /// A calendar's or a list's own write: made, changed, put away. Once
    /// the system has it the calendars are read again; a new one is chosen.
    pub(crate) fn run_source(&mut self, job: SourceJob, cx: &mut Context<Self>) {
        let made_events = match &job {
            SourceJob::New { events, .. } => Some(*events),
            SourceJob::Subscribe { .. } => Some(true),
            _ => None,
        };
        let asked: Task<Result<Option<String>, String>> = match self.store.clone() {
            Some(store) => {
                let rx = store.ask(move |held| match job {
                    SourceJob::Change { id, change } => held.change_source(&id, change).map(|_| None),
                    SourceJob::Remove { id } => held.remove_source(&id).map(|_| None),
                    SourceJob::New { events, account, title, color } => held.new_source(if events { crate::sys::store::Kind::Events } else { crate::sys::store::Kind::Reminders }, &account, &title, color).map(Some),
                    SourceJob::Subscribe { url, title, color } => held.subscribe(&url, &title, color).map(Some),
                });
                cx.background_spawn(async move { rx.await.unwrap_or_else(|_| Err("the calendar refused it".into())) })
            }
            // Made-up days: written here.
            None => Task::ready(self.source_here(job)),
        };
        cx.spawn(async move |this, cx| {
            let said = asked.await;
            let _ = this.update(cx, |this, cx| {
                match said {
                    Err(why) => {
                        this.say(tf("It could not be written: {why}", &[("why", &why)]));
                    }
                    Ok(Some(id)) => match made_events {
                        Some(true) => this.main.calendar = Some(id),
                        Some(false) => {
                            this.main.list = id;
                            this.main_mode(true, cx);
                        }
                        None => {}
                    },
                    Ok(None) => {}
                }
                if this.store.is_some() {
                    this.read(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A write to made-up calendars, which have no store: for a script.
    fn source_here(&mut self, job: SourceJob) -> Result<Option<String>, String> {
        match job {
            SourceJob::Change { id, change } => {
                let s = self.calendars.iter_mut().chain(self.lists.iter_mut()).find(|s| s.id == id).ok_or("the calendar is gone")?;
                if let Some(title) = change.title {
                    s.title = title.trim().to_string();
                }
                if let Some(color) = change.color {
                    s.color = color;
                }
                if let Some(notes) = change.notes {
                    s.notes = Some(notes).filter(|n| !n.trim().is_empty());
                }
                if let Some(url) = change.url {
                    s.url = Some(toki_core::agenda::subscription_url(&url).ok_or("that is not the address of a calendar")?);
                }
                if let Some(public) = change.public {
                    s.public = public;
                    s.public_url = public.then(|| format!("webcal://p01-caldav.example.com/published/{id}"));
                }
                s.sharees.retain(|p| !change.remove.contains(&p.address));
                for (address, edits) in change.access {
                    if let Some(p) = s.sharees.iter_mut().find(|p| p.address == address) {
                        p.edits = edits;
                    }
                }
                for (address, edits) in change.add {
                    s.sharees.push(toki_core::agenda::Sharee { name: None, address, edits, status: toki_core::agenda::Answer::Waiting });
                }
                Ok(None)
            }
            SourceJob::Remove { id } => {
                self.calendars.retain(|s| s.id != id);
                self.lists.retain(|s| s.id != id);
                self.events.retain(|e| e.source != id);
                self.reminders.retain(|r| r.source != id);
                Ok(None)
            }
            SourceJob::New { events, account, title, color } => {
                self.made += 1;
                let id = format!("made-source-{}", self.made);
                let name = self.accounts(events).into_iter().find(|(a, _)| *a == account).map(|(_, n)| n).unwrap_or_default();
                let s = Source { id: id.clone(), title: title.trim().to_string(), color, writable: true, account: name, account_id: account, can_share: events, ..Default::default() };
                if events { self.calendars.push(s) } else { self.lists.push(s) }
                Ok(Some(id))
            }
            SourceJob::Subscribe { url, title, color } => {
                let url = toki_core::agenda::subscription_url(&url).ok_or("that is not the address of a calendar")?;
                self.made += 1;
                let id = format!("made-source-{}", self.made);
                let title = if title.trim().is_empty() { toki_core::agenda::name_of_url(&url) } else { title.trim().to_string() };
                self.calendars.push(Source { id: id.clone(), title, color, account: t("Subscriptions").into(), account_id: "subscribed".into(), url: Some(url), subscribed: true, ..Default::default() });
                Ok(Some(id))
            }
        }
    }

    /// The accounts a new calendar (or list) may be made in.
    pub(crate) fn accounts(&self, events: bool) -> Vec<(String, String)> {
        if self.store.is_none() {
            // Made-up days: the accounts their calendars are in.
            let mut out: Vec<(String, String)> = Vec::new();
            for s in if events { &self.calendars } else { &self.lists } {
                if s.writable && !s.subscribed && !out.iter().any(|(a, _)| *a == s.account_id) {
                    out.push((s.account_id.clone(), s.account.clone()));
                }
            }
            return out;
        }
        if events { self.accounts.0.clone() } else { self.accounts.1.clone() }
    }

    /// A calendar's color, from its menu.
    pub(crate) fn recolor(&mut self, events: bool, id: String, color: [f32; 3], cx: &mut Context<Self>) {
        let Some(s) = self.source_of(events, &id) else { return };
        if same_color(s.color, color) {
            return;
        }
        // Seen at once; the system's answer follows.
        if let Some(s) = self.calendars.iter_mut().chain(self.lists.iter_mut()).find(|s| s.id == id) {
            s.color = color;
        }
        self.run_source(SourceJob::Change { id, change: SourceChange { color: Some(color), ..Default::default() } }, cx);
        cx.notify();
    }

    /// Whether a calendar or a list may be renamed here.
    pub(crate) fn renamable(&self, events: bool, id: &str) -> bool {
        self.source_of(events, id).is_some_and(|s| s.mine() && (s.writable || s.subscribed || s.owner.is_some()))
    }

    /// The name of a calendar or a list made a field where it stands, at
    /// the sidebar's next frame, which has the window to type in.
    pub(crate) fn begin_rename(&mut self, events: bool, id: String, cx: &mut Context<Self>) {
        if !self.renamable(events, &id) {
            return;
        }
        self.leave_detail(cx);
        self.main.rename_asked = Some((events, id));
        cx.notify();
    }

    /// The field asked for, made in the main window.
    pub(crate) fn make_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((events, id)) = self.main.rename_asked.take() else { return };
        self.end_rename(true, false, cx);
        let Some(title) = self.source_of(events, &id).map(|s| s.title.clone()) else { return };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(title));
        cx.subscribe_in(&input, window, |this: &mut Self, input, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => this.end_rename(true, true, cx),
            // What the person went to in the window keeps the keyboard; gone
            // to another window, the field no longer has it here.
            InputEvent::Blur => {
                let back = input.read(cx).focus_handle(cx).is_focused(window);
                this.end_rename(true, back, cx)
            }
            _ => {}
        })
        .detach();
        let focus = input.read(cx).focus_handle(cx);
        window.focus(&focus, cx);
        input.update(cx, |s, cx| s.select_all(window, cx));
        self.main.renaming = Some(Renaming { events, id, input });
        cx.notify();
    }

    /// The field put away: with `keep`, what it holds is the name; with
    /// `back`, the window has the keyboard again.
    pub(crate) fn end_rename(&mut self, keep: bool, back: bool, cx: &mut Context<Self>) {
        let Some(r) = self.main.renaming.take() else { return };
        let title = r.input.read(cx).value().trim().to_string();
        let was = self.source_of(r.events, &r.id).map(|s| s.title.clone());
        if keep && !title.is_empty() && was.as_deref() != Some(title.as_str()) {
            if let Some(s) = self.calendars.iter_mut().chain(self.lists.iter_mut()).find(|s| s.id == r.id) {
                s.title = title.clone();
            }
            self.run_source(SourceJob::Change { id: r.id, change: SourceChange { title: Some(title), ..Default::default() } }, cx);
        }
        let focus = self.main.focus.clone();
        if let Some(handle) = self.main.window.filter(|_| back) {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| window.focus(&focus, cx));
            });
        }
        cx.notify();
    }

    /// The system's own panel of colors, for a color of the person's own:
    /// what is chosen there goes to the info open beside the sidebar.
    pub(crate) fn pick_custom_color(&mut self, start: [f32; 3], cx: &mut Context<Self>) {
        let (tx, mut rx) = futures::channel::mpsc::unbounded::<[f32; 3]>();
        crate::sys::pick_color(start, move |c| {
            let _ = tx.unbounded_send(c);
        });
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(c) = rx.next().await {
                if this.update(cx, |this, cx| this.take_custom_color(c, cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    fn take_custom_color(&mut self, color: [f32; 3], cx: &mut Context<Self>) {
        if let Some(d) = &self.detail {
            d.set_info_color(color, cx);
        }
    }
}

impl Toki {
    /// A calendar's or a list's info beside its row, asking `ask` if any,
    /// the keyboard in `focus`.
    pub(crate) fn open_info(&mut self, events: bool, id: &str, ask: Option<crate::info::Ask>, focus: crate::info::InfoFocus, cx: &mut Context<Self>) {
        let Some(source) = self.source_of(events, id).cloned() else { return };
        self.end_rename(true, true, cx);
        let seed = crate::info::InfoSeed { events, kind: crate::info::InfoKind::Info, source, ask, focus, accounts: Vec::new() };
        self.open_info_at(format!("main:side-{id}"), seed, cx);
    }

    /// The card that makes a calendar or a list, in `account` or the one
    /// the calendar chosen is in; or with `subscribe`, that follows one.
    pub(crate) fn open_new_source(&mut self, events: bool, account: Option<String>, subscribe: bool, url: Option<String>, place: String, cx: &mut Context<Self>) {
        let accounts = self.accounts(events);
        let chosen = if events { self.main.calendar.clone() } else { Some(self.main.list.clone()) };
        let near = chosen.and_then(|id| self.source_of(events, &id).map(|s| s.account_id.clone()));
        let (account_id, account) = account.or(near).and_then(|a| accounts.iter().find(|(x, _)| *x == a).cloned()).or_else(|| accounts.first().cloned()).unwrap_or_default();
        // The first color no calendar of the account has yet.
        let taken: Vec<[f32; 3]> = (if events { &self.calendars } else { &self.lists }).iter().map(|s| s.color).collect();
        let color = SWATCHES.iter().copied().find(|c| !taken.iter().any(|t| same_color(*t, *c))).unwrap_or(SWATCHES[4]);
        let kind = if subscribe { crate::info::InfoKind::Subscribe } else { crate::info::InfoKind::New };
        let source = Source { id: String::new(), color, writable: true, account, account_id, subscribed: subscribe, can_share: false, url, ..Default::default() };
        let focus = if subscribe { crate::info::InfoFocus::Address } else { crate::info::InfoFocus::Name };
        let seed = crate::info::InfoSeed { events: events || subscribe, kind, source, ask: None, focus, accounts };
        self.open_info_at(place, seed, cx);
    }
}
