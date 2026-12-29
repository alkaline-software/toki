//! An event or a reminder half written, kept when its window goes: the card
//! put away because another app was pressed, the main window closed, Toki quit.
//! It is there in its editor when that window opens again, marked Draft, and
//! only Save, Cancel and Escape end it (the owner's decision, December 29,
//! 2026: a person goes to another app to copy an address, and everything
//! typed was gone when they came back).
//!
//! The card and the main window keep one each. It is written down with what the
//! windows remember (`ui_state.rs`) a moment after it is changed, and as Toki
//! quits.

use std::time::{Duration, Instant};

use gpui::*;
use serde::{Deserialize, Serialize};

use toki_core::day::Day;

use crate::detail::Beside;
use crate::edit::{Draft, Target};
use crate::toki::Toki;
use crate::ui_state::UiState;

/// How long it is still before it is written down, and how long someone who
/// goes on typing is waited for: a write waits for the disk, and two a second
/// were made for as long as they typed.
const SETTLE: Duration = Duration::from_millis(500);
const MOST: Duration = Duration::from_secs(4);

/// How much longer a change waits to be written down, so long after the first
/// of them and after the last.
fn still_waits(first: Duration, last: Duration) -> Option<Duration> {
    let more = SETTLE.saturating_sub(last).min(MOST.saturating_sub(first));
    (!more.is_zero()).then_some(more)
}

/// What the editor held, and where it stood.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Begun {
    /// The place it hung beside, by its name in its window: a row, a day.
    pub place: String,
    pub target: Target,
    pub was: Option<Draft>,
    /// The draft as the editor opened with it, before anything was written.
    pub first: Draft,
    pub draft: Draft,
    /// As the other kind, before the last switch from it.
    pub other: Option<Draft>,
    /// For every time after this one too.
    pub future: bool,
}

/// What each window has begun: the card, and the main window.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Kept {
    pub card: Option<Begun>,
    pub main: Option<Begun>,
}

impl Kept {
    pub fn of(&mut self, main: bool) -> &mut Option<Begun> {
        if main { &mut self.main } else { &mut self.card }
    }

    /// Those of the last launch. With the item out of the menu bar no card
    /// opens, and what was begun on it is the main window's.
    pub fn load(ui: &UiState, card_opens: bool) -> Self {
        let (mut card, mut main) = (ui.begun_card.clone(), ui.begun_main.clone());
        if !card_opens && main.is_none() {
            main = card.take();
        }
        Self { card, main }
    }
}

impl Draft {
    /// The day it is on, for a place to stand by.
    pub(crate) fn day(&self) -> Option<Day> {
        match self {
            Draft::Event(d) => Some(d.from.day),
            Draft::Reminder(d) => d.due.map(|d| d.on()),
        }
    }

    /// The calendar or the list it goes in.
    pub(crate) fn source(&self) -> &str {
        match self {
            Draft::Event(d) => &d.calendar,
            Draft::Reminder(d) => &d.list,
        }
    }

    pub(crate) fn set_source(&mut self, id: String) {
        match self {
            Draft::Event(d) => d.calendar = id,
            Draft::Reminder(d) => d.list = id,
        }
    }
}

impl Toki {
    /// What the open editor holds that is not saved.
    fn begun_now(&self, cx: &App) -> Option<(bool, Begun)> {
        let d = self.detail.as_ref().filter(|_| self.detail_editing)?;
        d.begun(cx).map(|b| (d.in_main(), b))
    }

    /// A window going, the card or the main one: the details open beside it go
    /// along, and what was begun in them is kept for when it opens again.
    pub(crate) fn put_by(&mut self, main: bool, cx: &mut Context<Self>) {
        if self.detail.as_ref().is_none_or(|d| d.in_main() != main) {
            return;
        }
        if let Some((main, begun)) = self.begun_now(cx) {
            *self.begun.of(main) = Some(begun);
        }
        self.end_detail(cx);
    }

    /// What is begun written down as it is now, the open editor's first.
    pub(crate) fn write_begun(&mut self, cx: &mut Context<Self>) {
        let mut kept = self.begun.clone();
        if let Some((main, begun)) = self.begun_now(cx) {
            *kept.of(main) = Some(begun);
        }
        let mut ui = UiState::load();
        (ui.begun_card, ui.begun_main) = (kept.card, kept.main);
        ui.save();
    }

    /// The editor changed: written down once it has been still a moment.
    pub(crate) fn begun_changed(&mut self, cx: &mut Context<Self>) {
        if !self.detail_editing {
            return;
        }
        let now = Instant::now();
        if let Some((_, last)) = self.begun_waits.as_mut() {
            *last = now;
            return;
        }
        self.begun_waits = Some((now, now));
        cx.spawn(async move |this, cx| {
            let mut wait = SETTLE;
            loop {
                cx.background_executor().timer(wait).await;
                let more = this.update(cx, |this, cx| {
                    let more = this.begun_waits.and_then(|(first, last)| still_waits(first.elapsed(), last.elapsed()));
                    if more.is_none() {
                        this.begun_waits = None;
                        this.write_begun(cx);
                    }
                    more
                });
                match more {
                    Ok(Some(more)) => wait = more,
                    _ => break,
                }
            }
        })
        .detach();
    }

    /// The person goes on from the card to the main window: what they had begun
    /// comes along.
    pub(crate) fn take_begun_along(&mut self) {
        if self.begun.main.is_none() {
            self.begun.main = self.begun.card.take();
        }
    }

    /// Whether a window has something begun that is not on the screen yet.
    pub(crate) fn begun_waiting(&self, main: bool) -> bool {
        (if main { &self.begun.main } else { &self.begun.card }).is_some() && self.detail.is_none()
    }

    /// What a window has begun back in its editor: beside the row or the day it
    /// was by where that is drawn, else by its own day, else by the day shown.
    /// Asked as the window draws, until there is something to stand by and the
    /// calendars are read.
    pub(crate) fn show_begun(&mut self, main: bool, cx: &mut Context<Self>) {
        if !self.begun_waiting(main) || self.calendars.is_empty() && self.lists.is_empty() {
            return;
        }
        let Some(begun) = self.begun.of(main).clone() else { return };
        let Some(beside) = self.beside_begun(main, &begun, cx) else { return };
        *self.begun.of(main) = None;
        let mut draft = begun.draft.clone();
        // Its calendar gone meanwhile, it goes where something new does.
        let reminder = matches!(draft, Draft::Reminder(_));
        if !(if reminder { &self.lists } else { &self.calendars }).iter().any(|s| s.id == draft.source() && s.writable) {
            draft.set_source(self.home_for_new(reminder, None, main));
        }
        let (place, target, was) = (begun.place.clone(), begun.target.clone(), begun.was.clone());
        self.reviving = Some(Begun { draft: draft.clone(), ..begun });
        self.open_beside(place, beside, Some((target, was, draft)), None, cx);
        // Not opened after all, it waits on.
        if let Some(begun) = self.reviving.take() {
            *self.begun.of(main) = Some(begun);
        }
    }

    /// Where it stands: only what its window drew last is a place there.
    fn beside_begun(&self, main: bool, begun: &Begun, cx: &App) -> Option<Beside> {
        let day = begun.draft.day().map(|d| d.number());
        let own = begun.place.clone();
        if main {
            let days = day.into_iter().chain([self.main.day.number()]).flat_map(|n| [format!("main:day-{n}"), format!("main:col-{n}")]);
            return std::iter::once(own).chain(days).chain(["main:task-new".into(), "main:new".into()]).find_map(|p| self.main_beside(&p, cx));
        }
        let days = day.into_iter().chain([self.chosen.number()]).map(|n| format!("day-{n}"));
        std::iter::once(own).chain(days).chain(["list-top".into()]).find_map(|p| self.card_beside(&p))
    }
}

#[cfg(test)]
mod tests {
    use super::{still_waits, Begun, Kept, MOST, SETTLE};
    use crate::edit::{Draft, Target};
    use crate::ui_state::UiState;
    use toki_core::day::Day;
    use toki_core::edit::{EventDraft, FirstAlerts, ReminderDraft};

    fn begun(title: &str) -> Begun {
        let first = EventDraft::new_at(toki_core::agenda::Moment { day: Day::new(2026, 12, 29), minute: 600 }, "home".into(), FirstAlerts::default());
        let draft = EventDraft { title: title.into(), ..first.clone() };
        Begun { place: "day-20816".into(), target: Target::Event { id: "a".into(), start: 1_798_500_600., repeats: true }, was: Some(Draft::Event(first.clone())), first: Draft::Event(first), draft: Draft::Event(draft), other: Some(Draft::Reminder(ReminderDraft::new_on(None, "errands".into()))), future: true }
    }

    #[test]
    fn what_is_begun_is_there_after_a_quit() {
        let ui = UiState { begun_card: Some(begun("Dinner with Ana, 12 Orchard St")), ..Default::default() };
        let text = serde_json::to_string(&ui).unwrap();
        let read: UiState = serde_json::from_str(&text).unwrap();
        assert_eq!(read, ui);
        assert_eq!(Kept::load(&read, true), Kept { card: ui.begun_card, main: None });
        // From before anything was kept.
        assert_eq!(Kept::load(&serde_json::from_str(r#"{"pinned":true}"#).unwrap(), true), Kept::default());
    }

    #[test]
    fn it_is_written_once_it_is_still_and_in_time_for_one_who_types_on() {
        use std::time::Duration;
        let ms = Duration::from_millis;
        assert_eq!(still_waits(ms(500), ms(500)), None);
        assert_eq!(still_waits(ms(500), ms(100)), Some(SETTLE - ms(100)));
        // Never still: at the most, all the same.
        assert_eq!(still_waits(MOST - ms(50), ms(0)), Some(ms(50)));
        assert_eq!(still_waits(MOST, ms(0)), None);
    }

    #[test]
    fn with_no_card_to_open_it_is_the_main_windows() {
        let ui = UiState { begun_card: Some(begun("a")), ..Default::default() };
        assert_eq!(Kept::load(&ui, false), Kept { card: None, main: Some(begun("a")) });
        // One of the main window's own stands, and neither is lost.
        let both = UiState { begun_main: Some(begun("b")), ..ui };
        assert_eq!(Kept::load(&both, false), Kept { card: Some(begun("a")), main: Some(begun("b")) });
    }
}
