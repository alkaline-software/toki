//! A thing's own words written over where its details have them: its name,
//! its place and its notes. A press on one puts the caret in the words
//! themselves; they stay on their pixels, and so does all round them. Return
//! keeps what was written (in the notes ⌘Return, since Return is a line of
//! theirs), and so does leaving it for something else; Escape has it as it
//! was. A repeating event asks, once written, which of its times it is for.

use gpui::*;
use gpui_component::input::{InputEvent, Textarea, TextareaState};
use gpui_component::{v_flex, ActiveTheme as _, Theme};

use toki_core::agenda::notes;

use crate::card::{line, named};
use crate::detail::{Asking, Detail, Thing, Written};
use crate::edit::Draft;
use crate::fonts::words;
use crate::i18n::t;
use crate::widgets::{choice_pill, swallow_click, Press};

/// The room a field of several lines keeps free at their ends, given back to
/// it past the words' own, so they break where they did.
pub(crate) const LINE_END: f32 = 10.;

/// What of a thing is written over where it stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Part {
    Title,
    Place,
    Notes,
}

impl Part {
    /// As the editor names its field.
    pub(crate) fn field(self) -> &'static str {
        match self {
            Part::Title => "title",
            Part::Place => "place",
            Part::Notes => "notes",
        }
    }

    /// The size and the line its words are set in.
    pub(crate) fn set(self) -> (f32, f32) {
        match self {
            Part::Title => (17., 22.),
            Part::Place => (12.5, 18.),
            Part::Notes => (13., 19.),
        }
    }
}

/// A part being written over.
pub(crate) struct Over {
    part: Part,
    was: String,
    field: Entity<TextareaState>,
    _sub: Subscription,
}

/// A repeating event's part written, which of its times it is for not said
/// yet.
pub(crate) struct Kept {
    part: Part,
    was: String,
    now: String,
}

/// A name and a place are one line, whatever was pasted in them.
fn on_one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Notes the details show as they are written: nothing of a page's source or
/// of an invitation's marks left out, which a field would not have.
fn as_written(raw: &str) -> Option<String> {
    let lines = raw.replace("\r\n", "\n").trim().lines().map(str::trim_end).collect::<Vec<_>>().join("\n");
    (notes(raw).0 == lines).then_some(lines)
}

impl Detail {
    /// What a part says, to be written over; none for notes the details show
    /// another way than they are, which the editor has whole.
    fn part_text(&self, part: Part) -> Option<String> {
        let thing = self.thing.as_ref()?;
        match (part, thing) {
            (Part::Title, Thing::Event(e)) => Some(on_one_line(&e.title)),
            (Part::Title, Thing::Reminder(r)) => Some(on_one_line(&r.title)),
            (Part::Place, _) => self.said.place.as_ref().map(|p| p.text.clone()),
            (Part::Notes, Thing::Event(e)) => as_written(e.notes.as_deref()?),
            (Part::Notes, Thing::Reminder(r)) => as_written(r.notes.as_deref()?),
        }
    }

    /// The caret in a part's own words: a name all chosen, to be typed over;
    /// in the others it is where they were pressed, `at`, or at their end.
    pub(crate) fn write_over(&mut self, part: Part, at: Option<Point<Pixels>>, window: &mut Window, cx: &mut Context<Self>) {
        if self.over.as_ref().is_some_and(|o| o.part == part) {
            return;
        }
        self.end_over(true, cx);
        let Some(was) = self.part_text(part) else {
            self.edit_at(Some(part.field()), cx);
            return;
        };
        let (links, ink) = (self.said_of(part).map(Written::link_words).unwrap_or_default(), cx.theme().link);
        let field = cx.new(|cx| {
            // As tall as its words, however many: the details scroll.
            let mut s = TextareaState::new(window, cx).auto_grow(1, 10_000).submit_on_enter(part != Part::Notes);
            if part == Part::Title {
                s = s.placeholder(named(String::new()));
            }
            s.set_split_runs(Some(crate::fonts::split_with_links(links, ink)));
            s
        });
        field.update(cx, |s, cx| {
            s.set_value(was.clone(), window, cx);
            s.focus(window, cx);
            if part == Part::Title { s.select_all(window, cx) } else { s.set_selected_range(was.len()..was.len(), cx) }
        });
        let sub = cx.subscribe_in(&field, window, |this: &mut Self, field, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { secondary, .. } if *secondary || this.over.as_ref().is_some_and(|o| o.part != Part::Notes) => this.done_over(true, window, cx),
            // Left for another window, the field no longer has the keyboard
            // here; for something of the details, that has it.
            InputEvent::Blur if field.read(cx).focus_handle(cx).is_focused(window) => this.done_over(true, window, cx),
            InputEvent::Blur => this.end_over(true, cx),
            _ => cx.notify(),
        });
        if let Some(at) = at.filter(|_| part != Part::Title) {
            // Which letter was pressed is known once the field has drawn.
            let field = field.downgrade();
            window.on_next_frame(move |window, _| {
                window.on_next_frame(move |_, cx| {
                    let _ = field.update(cx, |s, cx| {
                        let on = s.offset_at(at);
                        s.set_selected_range(on..on, cx);
                    });
                });
            });
        }
        self.over = Some(Over { part, was, field, _sub: sub });
        // The details come without the keyboard.
        window.activate_window();
        cx.notify();
    }

    /// Return and Escape: the keyboard is the details' again.
    pub(crate) fn done_over(&mut self, keep: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.end_over(keep, cx);
        let focus = self.focus.clone();
        window.focus(&focus, cx);
    }

    /// Tab: on to the next part there is, or with ⇧ the one before, round and
    /// round; what was written is kept.
    pub(crate) fn step_over(&mut self, by: i32, window: &mut Window, cx: &mut Context<Self>) {
        let parts: Vec<Part> = [Part::Title, Part::Place, Part::Notes].into_iter().filter(|p| self.part_text(*p).is_some()).collect();
        let Some(at) = self.over_part().and_then(|o| parts.iter().position(|p| *p == o)) else { return };
        let next = parts[(at as i32 + by).rem_euclid(parts.len() as i32) as usize];
        self.end_over(true, cx);
        // A repeating event asks first.
        if self.asking.is_none() {
            self.write_over(next, None, window, cx);
        }
    }

    /// The field put away: with `keep`, what it holds is the part's.
    pub(crate) fn end_over(&mut self, keep: bool, cx: &mut Context<Self>) {
        let Some(o) = self.over.take() else { return };
        cx.notify();
        let typed = o.field.read(cx).value().to_string();
        let now = if o.part == Part::Notes { typed.trim().to_string() } else { on_one_line(&typed) };
        if !keep || now == o.was || now.is_empty() && o.part == Part::Title {
            return;
        }
        self.show_part(o.part, &now, cx);
        if matches!(&self.thing, Some(Thing::Event(e)) if e.rule.is_some()) {
            self.kept = Some(Kept { part: o.part, was: o.was, now });
            self.asking = Some(Asking::Words);
        } else {
            self.keep_part(o.part, now, false, cx);
        }
    }

    /// The details going: what is in a field is kept, and what a repeating
    /// event was not yet asked of is that one time's.
    pub(crate) fn leave_over(&mut self, cx: &mut Context<Self>) {
        self.end_over(true, cx);
        self.answer_over(Some(false), cx);
    }

    /// Which times what was written is for: this one, or with `true` every
    /// one from it on; none, the words as they were.
    pub(crate) fn answer_over(&mut self, future: Option<bool>, cx: &mut Context<Self>) {
        let Some(k) = self.kept.take() else { return };
        self.asking = None;
        cx.notify();
        match future {
            Some(future) => self.keep_part(k.part, k.now, future, cx),
            None => self.show_part(k.part, &k.was, cx),
        }
    }

    /// The part being written over.
    pub(crate) fn over_part(&self) -> Option<Part> {
        self.over.as_ref().map(|o| o.part)
    }

    fn said_of(&self, part: Part) -> Option<&Written> {
        match part {
            Part::Title => Some(&self.said.title),
            Part::Place => self.said.place.as_ref(),
            Part::Notes => self.said.notes.as_ref(),
        }
    }

    /// What was written, said by the details at once; the links in it are
    /// found away from the window's thread.
    fn show_part(&mut self, part: Part, now: &str, cx: &mut Context<Self>) {
        let Some(thing) = self.thing.as_mut() else { return };
        let some = Some(now.to_string()).filter(|n| !n.is_empty());
        match (part, thing) {
            (Part::Title, Thing::Event(e)) => e.title = now.into(),
            (Part::Title, Thing::Reminder(r)) => r.title = now.into(),
            (Part::Place, Thing::Event(e)) => (e.location, e.on_map) = (some, false),
            (Part::Notes, Thing::Event(e)) => e.notes = some,
            (Part::Notes, Thing::Reminder(r)) => r.notes = some,
            (Part::Place, Thing::Reminder(_)) => {}
        }
        let links = self.said_of(part).map(Written::link_words).unwrap_or_default();
        let shown = Some(Written::again(now, &links)).filter(|_| !now.is_empty());
        match part {
            Part::Title => self.said.title = shown.unwrap_or_default(),
            Part::Place => self.said.place = shown,
            Part::Notes => self.said.notes = shown,
        }
        let thing = self.thing.clone();
        let said = cx.background_spawn(async move { thing.as_ref().map(crate::detail::Said::of) });
        cx.spawn(async move |this, cx| {
            let Some(said) = said.await else { return };
            let _ = this.update(cx, |this, cx| {
                this.said = said;
                cx.notify();
            });
        })
        .detach();
    }

    /// What was written into the calendar, as a change the editor would make:
    /// ⌘Z takes it back.
    fn keep_part(&mut self, part: Part, now: String, future: bool, cx: &mut Context<Self>) {
        let (Some(key), toki) = (self.key(), self.toki.clone()) else { return };
        cx.defer(move |cx| {
            let _ = toki.update(cx, |m, cx| {
                let Some((target, was, mut draft)) = m.edit_of(&key) else { return };
                match (&mut draft, part) {
                    (Draft::Event(d), Part::Title) => d.title = now,
                    (Draft::Event(d), Part::Place) => d.location = now,
                    (Draft::Event(d), Part::Notes) => d.notes = now,
                    (Draft::Reminder(d), Part::Title) => d.title = now,
                    (Draft::Reminder(d), _) => d.notes = now,
                }
                // One time changed alone is another event, whose row the
                // details are no longer of.
                let parts = target.repeats();
                m.write(target, was, draft, future, cx);
                if parts {
                    m.end_detail(cx);
                }
            });
        });
    }

    /// A part's field in the place of its words.
    pub(crate) fn over_field(&self, part: Part, theme: &Theme) -> Option<AnyElement> {
        let o = self.over.as_ref().filter(|o| o.part == part)?;
        let (size, tall) = part.set();
        Some(over_area(&o.field, size, tall, theme).into_any_element())
    }

    /// Which of a repeating event's times what was written is for.
    pub(crate) fn over_foot(&self, theme: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let button = |id: &'static str, icon: &'static str, label: &'static str, kind: Press, future: Option<bool>, cx: &mut Context<Self>| {
            choice_pill(id, icon, label, kind, false, theme).w_full().h(px(30.)).justify_center().on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                this.answer_over(future, cx);
            }))
        };
        v_flex()
            .mt(px(12.))
            .gap(px(8.))
            .child(div().h(px(1.)).bg(line(theme)))
            .child(div().pt(px(2.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(words(t("This is a repeating event."))))
            .child(button("over-one", "icons/calendar.svg", t("This Event"), Press::Primary, Some(false), cx))
            .child(button("over-future", "icons/repeat.svg", t("All Future Events"), Press::Quiet, Some(true), cx))
            .child(button("over-cancel", "icons/close.svg", t("Cancel"), Press::Quiet, None, cx))
            .into_any_element()
    }

    /// For a script: `type=<words>`, `save` and `cancel` while a part is
    /// written over, and `over=<title|place|notes>` to begin.
    pub(crate) fn probe_over(&mut self, name: &str, value: &str, window: &mut Window, cx: &mut Context<Self>) {
        match name {
            "over" => self.write_over(match value { "place" => Part::Place, "notes" => Part::Notes, _ => Part::Title }, None, window, cx),
            "type" => {
                if let Some(o) = &self.over {
                    let value = value.to_string();
                    o.field.update(cx, |s, cx| s.set_value(value, window, cx));
                }
            }
            "save" => self.done_over(true, window, cx),
            "cancel" => self.done_over(false, window, cx),
            _ => {}
        }
        cx.notify();
    }
}

/// Words of one or several lines, written over where they stand: set as they
/// are, breaking where they break, the box as tall as they are.
pub(crate) fn over_area(field: &Entity<TextareaState>, size: f32, tall: f32, theme: &Theme) -> Div {
    div().flex_1().min_w_0().mr(px(-LINE_END)).cursor_text().child(Textarea::new(field).appearance(false).bordered(false).flush(true).text_size(px(size)).line_height(px(tall)).text_color(theme.foreground))
}

#[cfg(test)]
mod tests {
    use super::{as_written, on_one_line};

    #[test]
    fn notes_are_written_over_only_as_they_are_shown() {
        assert_eq!(as_written("The book on tides.\r\nBring it. \n"), Some("The book on tides.\nBring it.".into()));
        // An invitation's marks and a page's source are not all shown.
        assert_eq!(as_written("Join\n________________\nhere"), None);
        assert_eq!(as_written("<p>Join <a href=\"https://example.com\">here</a></p>"), None);
        assert_eq!(on_one_line("Lunch\nwith  Ana "), "Lunch with Ana");
    }
}
