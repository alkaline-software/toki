//! The system's calendars and reminders, through EventKit.
//!
//! One thread owns the store and everything is asked of it there
//! (`Store::ask`): a search of events holds its thread until it is done,
//! and the window's never waits. What comes back is plain values
//! (`toki_core::agenda`); nothing of EventKit's leaves the thread.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::mpsc;
use std::time::{Duration, Instant};

use block2::RcBlock;
use futures::channel::oneshot;
use objc2::rc::{autoreleasepool, Retained};
use objc2::runtime::{AnyObject, Bool};
use objc2::{msg_send, sel, AllocAnyThread as _, Message as _};
use objc2_app_kit::{NSColor, NSColorSpace};
use objc2_event_kit::{EKAlarm, EKAuthorizationStatus, EKCalendar, EKCalendarItem, EKEntityType, EKEvent, EKEventStatus, EKParticipant, EKEventStore, EKEventStoreChangedNotification, EKRecurrenceDayOfWeek, EKRecurrenceEnd, EKRecurrenceFrequency, EKRecurrenceRule, EKReminder, EKSpan, EKWeekday};
use objc2_foundation::{NSArray, NSCalendar, NSCopying as _, NSDate, NSDateComponentUndefined, NSDateComponents, NSError, NSNotification, NSNotificationCenter, NSNumber, NSString, NSTimeZone};
use toki_core::agenda::{Access, Answer, Due, Event, Every, Invite, Moment, Person, Reminder, Reply, Sharee, Source, SourceChange};
use toki_core::day::Day;
use toki_core::edit::{Changed, EventDraft, EventZone, ReminderDraft};
use toki_core::ics::{Clock, End, Rule, When};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Events,
    Reminders,
}

impl Kind {
    fn entity(self) -> EKEntityType {
        match self {
            Kind::Events => EKEntityType::Event,
            Kind::Reminders => EKEntityType::Reminder,
        }
    }
}

type Job = Box<dyn FnOnce(&Held) + Send>;

/// The way to the thread that owns the store.
#[derive(Clone)]
pub struct Store(mpsc::Sender<Job>);

impl Store {
    /// `changed` is called, on a thread of the system's, each time another
    /// app or an account's sync changes what the store holds.
    pub fn new(changed: impl Fn() + Send + Sync + 'static) -> Self {
        let (tx, rx) = mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("calendar".into())
            .spawn(move || {
                let held = Held(unsafe { EKEventStore::init(EKEventStore::alloc()) }, RefCell::default(), RefCell::default(), RefCell::default());
                let told = RcBlock::new(move |_: NonNull<NSNotification>| changed());
                // Kept to the thread's end, which is the app's.
                let _observer = unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(EKEventStoreChangedNotification), Some(&held.0), None, &told) };
                while let Ok(job) = rx.recv() {
                    // An exception of the system's ends the job, whose asker
                    // hears nothing (`ask`), and the calendar goes on.
                    let run = std::panic::AssertUnwindSafe(|| job(&held));
                    if let Err(e) = autoreleasepool(|_| objc2::exception::catch(run)) {
                        eprintln!("toki: the calendar refused: {}", e.map_or_else(|| "an exception".into(), |e| format!("{e:?}")));
                    }
                }
            })
            .expect("a thread for the calendar");
        Store(tx)
    }

    /// Runs `f` on the store's thread. The answer is dropped when the
    /// asker has gone.
    pub fn ask<T: Send + 'static>(&self, f: impl FnOnce(&Held) -> T + Send + 'static) -> oneshot::Receiver<T> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Box::new(move |held| {
            let _ = tx.send(f(held));
        }));
        rx
    }

    /// Shows the system's question when the person has not been asked, and
    /// says what they chose. It does not hold the store's thread, which
    /// would keep the reminders waiting on an answer about the events.
    pub fn request(&self, kind: Kind) -> oneshot::Receiver<Access> {
        let (tx, rx) = oneshot::channel();
        let _ = self.0.send(Box::new(move |held| {
            let tx = std::cell::Cell::new(Some(tx));
            let done = RcBlock::new(move |_: Bool, _: *mut NSError| {
                if let Some(tx) = tx.take() {
                    let _ = tx.send(access(kind));
                }
            });
            let done = RcBlock::as_ptr(&done);
            unsafe {
                match kind {
                    Kind::Events => held.0.requestFullAccessToEventsWithCompletion(done),
                    Kind::Reminders => held.0.requestFullAccessToRemindersWithCompletion(done),
                }
            }
        }));
        rx
    }
}

/// What the system allows now, asked of it without a question shown.
pub fn access(kind: Kind) -> Access {
    match unsafe { EKEventStore::authorizationStatusForEntityType(kind.entity()) } {
        EKAuthorizationStatus::FullAccess => Access::Given,
        EKAuthorizationStatus::NotDetermined => Access::Unasked,
        _ => Access::Refused,
    }
}

/// The store, on its own thread; each repeating reminder ticked off since
/// the app began as it was, by its identifier; for a copy put away
/// (`Was`), the reminder it was of, which ⌘Z may still ask for by it; and
/// each repeating reminder whose time was skipped (`skip`), as it was.
pub struct Held(Retained<EKEventStore>, RefCell<HashMap<String, Was>>, RefCell<HashMap<String, String>>, RefCell<HashMap<String, Was>>);

/// A repeating reminder before its tick. The system answers one by moving
/// the reminder on to its next day, its alarms with it, and leaving a copy
/// ticked off on the old day, so taking the tick back is putting these back
/// and the copy away: unticking alone changes nothing.
struct Was {
    due: Option<Retained<NSDateComponents>>,
    start: Option<Retained<NSDateComponents>>,
    alarms: Option<Retained<NSArray<EKAlarm>>>,
    rules: Option<Retained<NSArray<EKRecurrenceRule>>>,
    /// Where the system moved it: elsewhere since, it is left there.
    moved: Option<Due>,
    /// What its list held, which the copy was not among.
    known: HashSet<String>,
}

impl Held {
    pub fn sources(&self, kind: Kind) -> Vec<Source> {
        unsafe { self.0.calendarsForEntityType(kind.entity()) }.iter().map(|c| source(&c, kind)).collect()
    }

    /// The sources to search: all but the hidden ones. None when every one
    /// is hidden, since the system takes an empty list for all of them.
    fn shown(&self, kind: Kind, hidden: &[String]) -> Option<Retained<NSArray<EKCalendar>>> {
        let all = unsafe { self.0.calendarsForEntityType(kind.entity()) };
        let shown: Vec<_> = all.iter().filter(|c| !hidden.contains(&unsafe { c.calendarIdentifier() }.to_string())).collect();
        (!shown.is_empty()).then(|| NSArray::from_retained_slice(&shown))
    }

    /// Each occurrence that touches the time from `start` to `end`, in
    /// seconds since 1970, the earliest first. The system answers for four
    /// years at most.
    pub fn events(&self, start: f64, end: f64, hidden: &[String]) -> Vec<Event> {
        self.events_that(start, end, hidden, |_| true)
    }

    /// The same, of those that `keep` says, asked before an event is read
    /// whole.
    fn events_that(&self, start: f64, end: f64, hidden: &[String], keep: impl Fn(&EKEvent) -> bool) -> Vec<Event> {
        let Some(shown) = self.shown(Kind::Events, hidden) else { return Vec::new() };
        let (from, to) = (NSDate::dateWithTimeIntervalSince1970(start), NSDate::dateWithTimeIntervalSince1970(end));
        let found = unsafe { self.0.eventsMatchingPredicate(&self.0.predicateForEventsWithStartDate_endDate_calendars(&from, &to, Some(&shown))) };
        let mut events: Vec<Event> = found
            .iter()
            .filter(|e| keep(e))
            .map(|e| event(&e))
            .collect();
        // Its meeting found here, on the store's thread, once.
        for e in &mut events {
            e.meeting = e.find_meeting();
        }
        events.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.total_cmp(&b.start)));
        events
    }

    /// Everything in a calendar between two days, for a file of it: the
    /// system answers for four years at most, so it is asked a few at a time.
    pub fn events_of(&self, id: &str, from: Day, to: Day) -> Vec<Event> {
        let Ok(calendar) = self.any_calendar(id) else { return Vec::new() };
        let only = NSArray::from_retained_slice(&[calendar]);
        let mut out: Vec<Event> = Vec::new();
        let mut seen: HashSet<(String, i64)> = HashSet::new();
        let mut year = from.year;
        while year <= to.year {
            let (a, b) = (super::begins(Day::new(year, 1, 1).max(from)), super::begins(Day::new(year + 3, 1, 1).min(to.plus(1))));
            let found = unsafe { self.0.eventsMatchingPredicate(&self.0.predicateForEventsWithStartDate_endDate_calendars(&NSDate::dateWithTimeIntervalSince1970(a), &NSDate::dateWithTimeIntervalSince1970(b), Some(&only))) };
            out.extend(found.iter().map(|e| event(&e)).filter(|e| seen.insert((e.id.clone(), e.start as i64))));
            year += 3;
        }
        out
    }

    /// The events between two times, in every calendar shown, whose name,
    /// place or notes hold every one of `words`, case aside.
    pub fn search(&self, words: &[String], start: f64, end: f64, hidden: &[String]) -> Vec<Event> {
        // Its words alone are read of an event that has none of them.
        self.events_that(start, end, hidden, |e| {
            // SAFETY: what the system says of its own event, read.
            let (place, notes) = unsafe { (text(e.location()), text(e.notes())) };
            toki_core::agenda::matches(&[Some(title(e).as_str()), place.as_deref(), notes.as_deref()], words)
        })
    }

    /// Every reminder, and every one ticked off: its day still shows one that
    /// had a day, and its list has them all under Completed.
    pub fn reminders(&self, hidden: &[String]) -> Vec<Reminder> {
        let Some(shown) = self.shown(Kind::Reminders, hidden) else { return Vec::new() };
        let (tx, rx) = mpsc::channel();
        let found = RcBlock::new(move |list: *mut NSArray<EKReminder>| {
            let list = unsafe { list.as_ref() };
            let _ = tx.send(list.map(|l| l.iter().map(|r| reminder(&r)).collect()).unwrap_or_default());
        });
        unsafe { self.0.fetchRemindersMatchingPredicate_completion(&self.0.predicateForRemindersInCalendars(Some(&shown)), &found) };
        // The system calls back on a thread of its own. Should it never, the
        // calendar is not held for good.
        rx.recv_timeout(Duration::from_secs(20)).unwrap_or_default()
    }

    fn reminder(&self, id: &str) -> Result<Retained<EKReminder>, String> {
        let item = unsafe { self.0.calendarItemWithIdentifier(&NSString::from_str(id)) }.ok_or("the reminder is gone")?;
        item.downcast::<EKReminder>().map_err(|_| "not a reminder".into())
    }

    fn save(&self, r: &EKReminder) -> Result<(), String> {
        unsafe { self.0.saveReminder_commit_error(r, true) }.map_err(|e| e.localizedDescription().to_string())
    }

    /// The identifiers of the reminders in a reminder's list that `keep` says.
    fn beside(&self, r: &EKReminder, keep: impl Fn(&EKReminder) -> bool + 'static) -> HashSet<String> {
        let Some(list) = (unsafe { r.calendar() }) else { return HashSet::new() };
        let (tx, rx) = mpsc::channel();
        let found = RcBlock::new(move |all: *mut NSArray<EKReminder>| {
            let all = unsafe { all.as_ref() };
            let _ = tx.send(all.map(|l| l.iter().filter(|r| keep(r)).map(|r| unsafe { r.calendarItemIdentifier() }.to_string()).collect()).unwrap_or_default());
        });
        unsafe { self.0.fetchRemindersMatchingPredicate_completion(&self.0.predicateForRemindersInCalendars(Some(&NSArray::from_retained_slice(&[list]))), &found) };
        rx.recv_timeout(Duration::from_secs(20)).unwrap_or_default()
    }

    /// Ticks a reminder off, or takes the tick back.
    pub fn complete(&self, id: &str, done: bool) -> Result<(), String> {
        let of = self.2.borrow().get(id).cloned();
        let id = of.as_deref().unwrap_or(id);
        let r = self.reminder(id)?;
        if done && unsafe { r.hasRecurrenceRules() && !r.isCompleted() } {
            let was = self.tick_series(&r)?;
            self.1.borrow_mut().insert(id.into(), was);
            return Ok(());
        }
        if !done {
            // The tick may be taken back on the copy too, which is the row
            // its day shows.
            let series = if self.1.borrow().contains_key(id) { Some(id.to_string()) } else { self.1.borrow().iter().find(|(of, was)| self.reminder(of).is_ok_and(|of| was.left(&of, &r))).map(|(of, _)| of.clone()) };
            if let Some((series, was)) = series.and_then(|of| self.1.borrow_mut().remove(&of).map(|was| (of, was))) {
                let r = self.reminder(&series)?;
                if unsafe { !r.isCompleted() && r.dueDateComponents().and_then(|c| due(&c)) == was.moved } {
                    return self.put_back(&r, was);
                }
            }
        }
        unsafe { r.setCompleted(done) };
        self.save(&r)
    }

    /// A repeating reminder ticked: the system moves it on to its next time
    /// and leaves a copy ticked off on the day it was due. What it was is
    /// kept, to put it back.
    fn tick_series(&self, r: &EKReminder) -> Result<Was, String> {
        let mut was = unsafe {
            Was {
                due: r.dueDateComponents().map(|c| c.copy()),
                start: r.startDateComponents().map(|c| c.copy()),
                alarms: r.alarms().map(|all| NSArray::from_retained_slice(&all.iter().map(|a| msg_send![&a, copy]).collect::<Vec<_>>())),
                rules: r.recurrenceRules().map(|all| NSArray::from_retained_slice(&all.iter().map(|a| msg_send![&a, copy]).collect::<Vec<_>>())),
                moved: None,
                known: self.beside(r, |_| true),
            }
        };
        unsafe { r.setCompleted(true) };
        self.save(r)?;
        was.moved = unsafe { r.dueDateComponents() }.and_then(|c| due(&c));
        Ok(was)
    }

    /// This time of a repeating reminder put away, as the system's
    /// Reminders has it: the reminder moved on to its next time, the copy
    /// a tick would leave put away with it. What it was is kept for
    /// `unskip`.
    pub fn skip(&self, id: &str) -> Result<(), String> {
        let r = self.reminder(id)?;
        if unsafe { !r.hasRecurrenceRules() || r.isCompleted() } {
            return Err("the reminder does not repeat".into());
        }
        let was = self.tick_series(&r)?;
        let of = r.retain();
        let copies: Vec<String> = self.beside(&r, { let was_due = was.due.as_ref().and_then(|c| due(c)); let known = was.known.clone(); move |c| {
            let cid = unsafe { c.calendarItemIdentifier() }.to_string();
            let on = unsafe { c.dueDateComponents() }.and_then(|d| due(&d));
            (unsafe { c.isCompleted() }) && on.is_some() && on == was_due && title(&of) == title(c) && source_id(&of) == source_id(c) && cid != unsafe { of.calendarItemIdentifier() }.to_string() && !known.contains(&cid)
        } }).into_iter().collect();
        if let [copy] = &copies[..] {
            if let Ok(copy) = self.reminder(copy) {
                unsafe { self.0.removeReminder_commit_error(&copy, true) }.map_err(|e| e.localizedDescription().to_string())?;
            }
        }
        self.3.borrow_mut().insert(id.into(), was);
        Ok(())
    }

    /// A skipped time back: the reminder due again when it was.
    pub fn unskip(&self, id: &str) -> Result<(), String> {
        let was = self.3.borrow_mut().remove(id).ok_or("nothing to take back")?;
        let r = self.reminder(id)?;
        unsafe {
            r.setDueDateComponents(was.due.as_deref());
            r.setStartDateComponents(was.start.as_deref());
            r.setAlarms(was.alarms.as_deref());
            r.setRecurrenceRules(was.rules.as_deref());
        }
        self.save(&r)
    }

    /// A repeating reminder back as it was before its tick, and the copy the
    /// tick left put away: the one thing new in its list since, of its name,
    /// ticked off and due on its old day. Any doubt and it stays.
    fn put_back(&self, r: &EKReminder, was: Was) -> Result<(), String> {
        unsafe {
            r.setDueDateComponents(was.due.as_deref());
            r.setStartDateComponents(was.start.as_deref());
            r.setAlarms(was.alarms.as_deref());
            r.setRecurrenceRules(was.rules.as_deref());
        }
        self.save(r)?;
        let of = r.retain();
        let copies = self.beside(r, move |c| was.left(&of, c));
        if let [id] = &copies.into_iter().collect::<Vec<_>>()[..] {
            if let Ok(copy) = self.reminder(id) {
                if unsafe { self.0.removeReminder_commit_error(&copy, true) }.is_ok() {
                    self.2.borrow_mut().insert(id.clone(), unsafe { r.calendarItemIdentifier() }.to_string());
                }
            }
        }
        Ok(())
    }
}

/// Writing: what a person made, changed or put away in the editor. Each
/// is found by its own identifier, never by its name.
impl Held {
    /// The calendar a new event goes in and the list a new reminder does,
    /// as the system's settings say.
    pub fn defaults(&self) -> (Option<String>, Option<String>) {
        unsafe { (self.0.defaultCalendarForNewEvents().map(|c| c.calendarIdentifier().to_string()), self.0.defaultCalendarForNewReminders().map(|c| c.calendarIdentifier().to_string())) }
    }

    fn calendar(&self, id: &str) -> Result<Retained<EKCalendar>, String> {
        let c = unsafe { self.0.calendarWithIdentifier(&NSString::from_str(id)) }.ok_or("the calendar is gone")?;
        if unsafe { c.allowsContentModifications() } { Ok(c) } else { Err("the calendar is read only".into()) }
    }

    /// The occurrence of an event that starts at `start`: every occurrence
    /// of one that repeats has the event's identifier.
    fn occurrence(&self, id: &str, start: f64) -> Result<Retained<EKEvent>, String> {
        let (from, to) = (NSDate::dateWithTimeIntervalSince1970(start - 1.), NSDate::dateWithTimeIntervalSince1970(start + 1.));
        let found = unsafe { self.0.eventsMatchingPredicate(&self.0.predicateForEventsWithStartDate_endDate_calendars(&from, &to, None)) };
        let mut found = found.iter().filter(|e| unsafe { e.eventIdentifier() }.is_some_and(|i| i.to_string() == id) && (unsafe { e.startDate().timeIntervalSince1970() } - start).abs() < 1.);
        let e = found.next().or_else(|| unsafe { self.0.eventWithIdentifier(&NSString::from_str(id)) }.filter(|e| (unsafe { e.startDate().timeIntervalSince1970() } - start).abs() < 1.));
        let e = e.ok_or("the event is gone")?;
        if unsafe { e.hasAttendees() } {
            return Err("it has people invited".into());
        }
        Ok(e)
    }

    /// An event made, or the occurrence at `at` changed (with `future`, it
    /// and every one after it), from `draft`; with `was` only what differs
    /// from it is written. Its identifier, and when it starts now.
    pub fn save_event(&self, at: Option<(String, f64)>, was: Option<EventDraft>, draft: EventDraft, future: bool) -> Result<(String, f64), String> {
        let (e, changed) = match &at {
            Some((id, start)) => (self.occurrence(id, *start)?, was.as_ref().map_or(Changed::all(), |w| draft.changed(w))),
            None => (unsafe { EKEvent::eventWithEventStore(&self.0) }, Changed::all()),
        };
        unsafe {
            if changed.calendar {
                let c = self.calendar(&draft.calendar)?;
                e.setCalendar(Some(&c));
            }
            if changed.title {
                e.setTitle(Some(&NSString::from_str(draft.title.trim())));
            }
            if changed.when {
                e.setAllDay(draft.all_day);
                // Its zone first, then its times on that zone's clocks: one
                // floating has none, and its hours are the shown zone's.
                if !draft.all_day {
                    match &draft.zone {
                        EventZone::In(z) => e.setTimeZone(NSTimeZone::timeZoneWithName(&NSString::from_str(z)).as_deref()),
                        EventZone::Shown => e.setTimeZone(Some(&NSTimeZone::defaultTimeZone())),
                        EventZone::Floating => e.setTimeZone(None),
                    }
                }
                let (from, to) = if draft.all_day { (Moment { day: draft.from.day, minute: 0 }, Moment { day: draft.to.day, minute: 0 }) } else { (draft.from, draft.to) };
                let (from, to) = match (&draft.zone, draft.all_day) {
                    (EventZone::In(z), false) => (NSDate::dateWithTimeIntervalSince1970(super::seconds_in(from, z)), NSDate::dateWithTimeIntervalSince1970(super::seconds_in(to, z))),
                    _ => (date(from)?, date(to)?),
                };
                e.setStartDate(Some(&from));
                e.setEndDate(Some(&to));
            }
            if changed.location {
                let place = NSString::from_str(draft.location.trim());
                e.setLocation((!draft.location.trim().is_empty()).then_some(&*place));
            }
            if changed.notes {
                let notes = NSString::from_str(&draft.notes);
                e.setNotes((!draft.notes.trim().is_empty()).then_some(&*notes));
            }
            if changed.url {
                e.setURL(link(&draft.url)?.as_deref());
            }
            if changed.repeat {
                e.setRecurrenceRules(draft.repeat.as_ref().map(|r| NSArray::from_retained_slice(&[rule(r)])).as_deref());
            }
            if changed.alert {
                // The first alarms counted from the start are the ones the
                // editor shows, up to three; the rest, and those at a
                // moment, stay.
                let mut alarms: Vec<Retained<EKAlarm>> = e.alarms().map(|a| a.to_vec()).unwrap_or_default();
                let relative: Vec<usize> = alarms.iter().enumerate().filter(|(_, a)| a.absoluteDate().is_none()).map(|(i, _)| i).take(toki_core::edit::MOST_ALERTS).collect();
                let first = relative.first().copied().unwrap_or(0);
                for at in relative.into_iter().rev() {
                    alarms.remove(at);
                }
                for (n, before) in draft.alerts.iter().enumerate() {
                    alarms.insert(first + n, EKAlarm::alarmWithRelativeOffset(-60. * f64::from(*before)));
                }
                e.setAlarms(Some(&NSArray::from_retained_slice(&alarms)));
            }
            self.0.saveEvent_span_commit_error(&e, if future { EKSpan::FutureEvents } else { EKSpan::ThisEvent }, true).map_err(|e| e.localizedDescription().to_string())?;
            let (id, start) = (e.eventIdentifier().map(|i| i.to_string()).unwrap_or_else(|| e.calendarItemIdentifier().to_string()), e.startDate().timeIntervalSince1970());
            // The times a file says it does not happen at. One it has none
            // at leaves nothing to put away.
            for skip in draft.skips.iter().filter(|_| at.is_none()) {
                if let Ok(gap) = self.occurrence(&id, *skip) {
                    self.0.removeEvent_span_commit_error(&gap, EKSpan::ThisEvent, true).map_err(|e| e.localizedDescription().to_string())?;
                }
            }
            Ok((id, start))
        }
    }

    /// The occurrence at `start` put away, or with `future` it and every
    /// one after it.
    pub fn remove_event(&self, id: &str, start: f64, future: bool) -> Result<(), String> {
        let e = self.occurrence(id, start)?;
        if unsafe { e.calendar().is_none_or(|c| !c.allowsContentModifications()) } {
            return Err("the calendar is read only".into());
        }
        unsafe { self.0.removeEvent_span_commit_error(&e, if future { EKSpan::FutureEvents } else { EKSpan::ThisEvent }, true) }.map_err(|e| e.localizedDescription().to_string())
    }

    /// A reminder made, or the one of `id` changed, from `draft`; with
    /// `was` only what differs from it is written. Its identifier.
    pub fn save_reminder(&self, id: Option<String>, was: Option<ReminderDraft>, draft: ReminderDraft) -> Result<String, String> {
        let (r, changed) = match &id {
            Some(id) => (self.reminder(id)?, was.as_ref().map_or(Changed::all(), |w| draft.changed(w))),
            None => (unsafe { EKReminder::reminderWithEventStore(&self.0) }, Changed::all()),
        };
        unsafe {
            if changed.calendar {
                let c = self.calendar(&draft.list)?;
                r.setCalendar(Some(&c));
            }
            if changed.title {
                r.setTitle(Some(&NSString::from_str(draft.title.trim())));
            }
            if changed.when {
                let c = draft.due.map(components);
                r.setDueDateComponents(c.as_deref());
            }
            if changed.when || changed.alert {
                // Told at its time, or so many minutes before, as the
                // system's Reminders has it: one alarm, at a moment.
                let at = draft.due.zip(draft.alert).and_then(|(d, before)| d.minute().map(|m| toki_core::edit::earlier(Moment { day: d.on(), minute: m }, before.max(0) as u16)));
                let alarm = at.and_then(|at| date(at).ok()).map(|at| EKAlarm::alarmWithAbsoluteDate(&at));
                r.setAlarms(alarm.map(|a| NSArray::from_retained_slice(&[a])).as_deref());
            }
            if changed.notes {
                let notes = NSString::from_str(&draft.notes);
                r.setNotes((!draft.notes.trim().is_empty()).then_some(&*notes));
            }
            if changed.url {
                r.setURL(link(&draft.url)?.as_deref());
            }
            if changed.repeat {
                r.setPriority(draft.priority as usize);
                if draft.repeat != was.as_ref().and_then(|w| w.repeat.clone()).filter(|_| id.is_some()) || id.is_none() {
                    r.setRecurrenceRules(draft.repeat.as_ref().filter(|_| draft.due.is_some()).map(|r| NSArray::from_retained_slice(&[rule(r)])).as_deref());
                }
            }
            // One ticked off that was put away, brought back as it was. A tick
            // on one that repeats would move it on.
            if id.is_none() && draft.done && draft.repeat.is_none() {
                r.setCompleted(true);
            }
        }
        self.save(&r)?;
        Ok(unsafe { r.calendarItemIdentifier() }.to_string())
    }

    pub fn remove_reminder(&self, id: &str) -> Result<(), String> {
        let r = self.reminder(id)?;
        unsafe { self.0.removeReminder_commit_error(&r, true) }.map_err(|e| e.localizedDescription().to_string())
    }

    // -- calendars and lists ------------------------------------------------------------

    /// A calendar or a list of the person's, whatever it allows.
    fn any_calendar(&self, id: &str) -> Result<Retained<EKCalendar>, String> {
        unsafe { self.0.calendarWithIdentifier(&NSString::from_str(id)) }.ok_or_else(|| "the calendar is gone".into())
    }

    fn save_calendar(&self, c: &EKCalendar) -> Result<(), String> {
        unsafe { self.0.saveCalendar_commit_error(c, true) }.map_err(|e| e.localizedDescription().to_string())
    }

    /// The accounts a new calendar (or with `Kind::Reminders`, a new
    /// list) may be made in: their identifier and their name.
    pub fn accounts(&self, kind: Kind) -> Vec<(String, String)> {
        let mut out = Vec::new();
        for s in unsafe { self.0.sources() }.iter() {
            let o: &AnyObject = s.as_ref();
            let open = !answers(o, sel!(allowsCalendarAddDeleteModify)) || unsafe { msg_send![o, allowsCalendarAddDeleteModify] };
            let takes = match kind {
                Kind::Events => !answers(o, sel!(allowsEvents)) || unsafe { msg_send![o, allowsEvents] },
                Kind::Reminders => !answers(o, sel!(allowsTasks)) || unsafe { msg_send![o, allowsTasks] },
            };
            // The birthdays and the calendars followed have accounts of
            // their own, which take nothing new.
            let kind_of = unsafe { s.sourceType() };
            if open && takes && kind_of != objc2_event_kit::EKSourceType::Birthdays && kind_of != objc2_event_kit::EKSourceType::Subscribed {
                out.push(unsafe { (s.sourceIdentifier().to_string(), s.title().to_string()) });
            }
        }
        out
    }

    /// A calendar (or a list) made in the account `account`: its identifier.
    pub fn new_source(&self, kind: Kind, account: &str, title: &str, color: [f32; 3]) -> Result<String, String> {
        unsafe {
            let source = self.0.sourceWithIdentifier(&NSString::from_str(account)).ok_or("the account is gone")?;
            let c = EKCalendar::calendarForEntityType_eventStore(kind.entity(), &self.0);
            c.setSource(Some(&source));
            c.setTitle(&NSString::from_str(title.trim()));
            set_color(&c, color);
            self.save_calendar(&c)?;
            Ok(c.calendarIdentifier().to_string())
        }
    }

    /// A calendar followed at `url`, kept by the system and read again as
    /// it is changed there: its identifier.
    pub fn subscribe(&self, url: &str, title: &str, color: [f32; 3]) -> Result<String, String> {
        let address = toki_core::agenda::subscription_url(url).ok_or("that is not the address of a calendar")?;
        let store: &AnyObject = &self.0;
        if !answers(store, sel!(getSubscribedCalendarsSourceCreateIfNeededWithError:)) || !answers_class("EKCalendar", sel!(setSubcalURL:)) {
            return Err("this Mac does not let calendars be followed here".into());
        }
        unsafe {
            let mut error: *mut NSError = std::ptr::null_mut();
            let source: Option<Retained<objc2_event_kit::EKSource>> = msg_send![store, getSubscribedCalendarsSourceCreateIfNeededWithError: &mut error];
            let source = source.ok_or_else(|| error.as_ref().map_or("the calendars followed have no account".into(), |e| e.localizedDescription().to_string()))?;
            let c = EKCalendar::calendarForEntityType_eventStore(EKEntityType::Event, &self.0);
            c.setSource(Some(&source));
            let name = if title.trim().is_empty() { toki_core::agenda::name_of_url(&address) } else { title.trim().to_string() };
            c.setTitle(&NSString::from_str(&name));
            set_color(&c, color);
            let o: &AnyObject = &c;
            let link = objc2_foundation::NSURL::URLWithString(&NSString::from_str(&address)).ok_or("that is not the address of a calendar")?;
            let _: () = msg_send![o, setSubcalURL: &*link];
            self.save_calendar(&c)?;
            // Read now, rather than at the system's next round.
            if answers(o, sel!(refresh)) {
                let _: bool = msg_send![o, refresh];
            }
            Ok(c.calendarIdentifier().to_string())
        }
    }

    /// A calendar's or a list's info changed: each part that differs.
    pub fn change_source(&self, id: &str, change: SourceChange) -> Result<(), String> {
        let c = self.any_calendar(id)?;
        let o: &AnyObject = &c;
        unsafe {
            if let Some(title) = &change.title {
                c.setTitle(&NSString::from_str(title.trim()));
            }
            if let Some(color) = change.color {
                set_color(&c, color);
            }
            if let Some(notes) = &change.notes {
                if answers(o, sel!(setNotes:)) {
                    let text = NSString::from_str(notes);
                    let text: Option<&NSString> = (!notes.trim().is_empty()).then_some(&text);
                    let _: () = msg_send![o, setNotes: text];
                }
            }
            if let Some(url) = &change.url {
                let address = toki_core::agenda::subscription_url(url).ok_or("that is not the address of a calendar")?;
                let link = objc2_foundation::NSURL::URLWithString(&NSString::from_str(&address)).ok_or("that is not the address of a calendar")?;
                if !answers(o, sel!(setSubcalURL:)) {
                    return Err("this Mac does not let the address be changed here".into());
                }
                let _: () = msg_send![o, setSubcalURL: &*link];
            }
            if let Some(public) = change.public {
                if !answers(o, sel!(setIsPublished:)) {
                    return Err("this Mac does not let calendars be made public here".into());
                }
                let _: () = msg_send![o, setIsPublished: public];
            }
            if !change.add.is_empty() || !change.remove.is_empty() || !change.access.is_empty() {
                if !answers(o, sel!(addSharee:)) || !answers_class("EKSharee", sel!(shareeWithName:emailAddress:)) {
                    return Err("this Mac does not let calendars be shared here".into());
                }
                for address in &change.remove {
                    if let Some(s) = sharees(o).into_iter().find(|s| sharee_address(s).eq_ignore_ascii_case(address)) {
                        let _: () = msg_send![o, removeSharee: &*s];
                    }
                }
                for (address, edits) in &change.access {
                    if let Some(s) = sharees(o).into_iter().find(|s| sharee_address(s).eq_ignore_ascii_case(address)) {
                        let _: () = msg_send![&*s, setShareeAccessLevel: access_level(*edits)];
                    }
                }
                let class = objc2::runtime::AnyClass::get(c"EKSharee").ok_or("this Mac does not let calendars be shared here")?;
                for (address, edits) in &change.add {
                    let mail = NSString::from_str(address.trim());
                    let s: Option<Retained<AnyObject>> = msg_send![class, shareeWithName: std::ptr::null::<NSString>(), emailAddress: &*mail];
                    let s = s.ok_or("that address cannot be shared with")?;
                    let _: () = msg_send![&*s, setShareeAccessLevel: access_level(*edits)];
                    let _: () = msg_send![o, addSharee: &*s];
                }
            }
        }
        self.save_calendar(&c)
    }

    /// A calendar or a list put away, with all it holds; for one followed,
    /// no longer followed.
    pub fn remove_source(&self, id: &str) -> Result<(), String> {
        let c = self.any_calendar(id)?;
        unsafe { self.0.removeCalendar_commit_error(&c, true) }.map_err(|e| e.localizedDescription().to_string())
    }
}

/// Whether an object of the system's answers to `sel`: what is not in
/// the system's own interface may be gone from a later one, and is then
/// not offered.
fn answers(o: &AnyObject, sel: objc2::runtime::Sel) -> bool {
    unsafe { msg_send![o, respondsToSelector: sel] }
}

/// The same, for every object of the class named.
fn answers_class(class: &str, sel: objc2::runtime::Sel) -> bool {
    let Ok(name) = std::ffi::CString::new(class) else { return false };
    objc2::runtime::AnyClass::get(&name).is_some_and(|c| c.instance_method(sel).is_some())
}

fn set_color(c: &EKCalendar, [r, g, b]: [f32; 3]) {
    let color = NSColor::colorWithSRGBRed_green_blue_alpha(r.into(), g.into(), b.into(), 1.);
    unsafe {
        let _: () = msg_send![c, setColor: &*color];
    }
}

fn access_level(edits: bool) -> usize {
    if edits { 2 } else { 1 }
}

/// The people a calendar is shared with, as the system keeps them: a set
/// or a list.
fn sharees(c: &AnyObject) -> Vec<Retained<AnyObject>> {
    if !answers(c, sel!(sharees)) {
        return Vec::new();
    }
    unsafe {
        let all: Option<Retained<AnyObject>> = msg_send![c, sharees];
        let Some(all) = all else { return Vec::new() };
        let list: Retained<AnyObject> = if answers(&all, sel!(allObjects)) { msg_send![&*all, allObjects] } else { all };
        let n: usize = msg_send![&*list, count];
        (0..n).filter_map(|i| { let s: Option<Retained<AnyObject>> = msg_send![&*list, objectAtIndex: i]; s }).collect()
    }
}

/// Text or an address as the system has it, as text.
fn said(o: Option<Retained<AnyObject>>) -> Option<String> {
    let o = o?;
    unsafe {
        let text: Option<Retained<NSString>> = if answers(&o, sel!(absoluteString)) { msg_send![&*o, absoluteString] } else if answers(&o, sel!(length)) { Some(Retained::cast_unchecked(o)) } else { None };
        text.map(|t| t.to_string()).filter(|t| !t.trim().is_empty())
    }
}

/// Text the system keeps on an object, by the name of what is asked: none
/// where it has none, and none where it refuses the question with an
/// exception, as a list of reminders does for a calendar's sharing though
/// it says it answers.
fn read(o: &AnyObject, sel: objc2::runtime::Sel) -> Option<String> {
    if !answers(o, sel) {
        return None;
    }
    let asked = std::panic::AssertUnwindSafe(|| -> Option<Retained<AnyObject>> { unsafe { msg_send![o, performSelector: sel] } });
    said(objc2::exception::catch(asked).ok().flatten())
}

/// A yes or no the system answers, where it does: false where it does not.
macro_rules! flag {
    ($o:expr, $name:ident) => {
        answers($o, sel!($name)) && {
            #[allow(unused_unsafe)]
            let yes: bool = unsafe { msg_send![$o, $name] };
            yes
        }
    };
}

fn sharee_address(s: &AnyObject) -> String {
    read(s, sel!(emailAddress)).or_else(|| read(s, sel!(address)).map(|a| a.strip_prefix("mailto:").map(str::to_string).unwrap_or(a))).unwrap_or_default()
}

fn sharee(s: &AnyObject) -> Sharee {
    let (access, status): (usize, usize) = unsafe { (if answers(s, sel!(shareeAccessLevel)) { msg_send![s, shareeAccessLevel] } else { 0 }, if answers(s, sel!(shareeStatus)) { msg_send![s, shareeStatus] } else { 0 }) };
    Sharee {
        name: read(s, sel!(displayName)).or_else(|| read(s, sel!(name))),
        address: sharee_address(s),
        edits: access == 2,
        status: match status {
            1 => Answer::Waiting,
            2 => Answer::Accepted,
            3 => Answer::Declined,
            _ => Answer::Unknown,
        },
    }
}

/// A moment on the person's clock, as the system's calendar has it: a
/// day of summer time counts its own hours.
/// A link as it was typed, made an address: one with no scheme is a web
/// page's. None for no words.
fn link(typed: &str) -> Result<Option<Retained<objc2_foundation::NSURL>>, String> {
    let typed = typed.trim();
    if typed.is_empty() {
        return Ok(None);
    }
    let whole = if typed.contains(':') { typed.to_string() } else { format!("https://{typed}") };
    objc2_foundation::NSURL::URLWithString(&NSString::from_str(&whole)).map(Some).ok_or_else(|| "that is not a link".into())
}

/// The minutes before a reminder's time that its first alarm tells at:
/// one at a moment is counted back from the time, one counted from the
/// time is its own. None for a reminder with no time.
fn reminder_alert(r: &EKReminder) -> Option<i32> {
    unsafe {
        let due = r.dueDateComponents().and_then(|c| due(&c))?;
        let at = date(Moment { day: due.on(), minute: due.minute()? }).ok()?;
        let first = r.alarms()?.firstObject()?;
        Some(match first.absoluteDate() {
            Some(when) => ((at.timeIntervalSince1970() - when.timeIntervalSince1970()) / 60.).round() as i32,
            None => (-first.relativeOffset() / 60.).round() as i32,
        })
    }
}

fn date(m: Moment) -> Result<Retained<NSDate>, String> {
    let c = NSDateComponents::new();
    c.setYear(m.day.year as isize);
    c.setMonth(isize::from(m.day.month));
    c.setDay(isize::from(m.day.day));
    c.setHour((m.minute / 60) as isize);
    c.setMinute((m.minute % 60) as isize);
    gregorian().dateFromComponents(&c).ok_or_else(|| "no such time".into())
}

/// The calendar the world shares, on the clocks of the zone the calendar
/// is shown in. Never the person's own (`currentCalendar`): on a Mac set to
/// the Buddhist, Japanese or Chinese calendar, its year 2026 is another
/// year, and every date written through it lands in that one.
fn gregorian() -> Retained<NSCalendar> {
    // SAFETY: the identifier is the system's own constant.
    let cal = NSCalendar::calendarWithIdentifier(unsafe { objc2_foundation::NSCalendarIdentifierGregorian }).expect("the Gregorian calendar");
    cal.setTimeZone(&NSTimeZone::defaultTimeZone());
    cal
}

/// The day and the time a reminder is due, as the system keeps them.
fn components(d: Due) -> Retained<NSDateComponents> {
    let c = NSDateComponents::new();
    c.setCalendar(Some(&gregorian()));
    c.setYear(d.year as isize);
    c.setMonth(isize::from(d.month));
    c.setDay(isize::from(d.day));
    if let Some((h, m)) = d.time {
        c.setHour(isize::from(h));
        c.setMinute(isize::from(m));
    }
    c
}

/// A rule as the system has one: its days, its months and its end. It takes
/// each part with the frequencies it is for alone.
fn rule(r: &Rule) -> Retained<EKRecurrenceRule> {
    // Every day, on some weekdays, is every week on them.
    let every = if r.every == Every::Day && !r.days.is_empty() && r.interval == 1 { Every::Week } else { r.every };
    let frequency = match every {
        Every::Day => EKRecurrenceFrequency::Daily,
        Every::Week => EKRecurrenceFrequency::Weekly,
        Every::Month => EKRecurrenceFrequency::Monthly,
        Every::Year => EKRecurrenceFrequency::Yearly,
    };
    let numbers = |all: Vec<i32>| (!all.is_empty()).then(|| NSArray::from_retained_slice(&all.into_iter().map(NSNumber::new_i32).collect::<Vec<_>>()));
    // SAFETY: plain values handed to the system's own makers.
    unsafe {
        let days = (every != Every::Day && !r.days.is_empty()).then(|| {
            NSArray::from_retained_slice(&r.days.iter().map(|(nth, day)| EKRecurrenceDayOfWeek::dayOfWeek_weekNumber(EKWeekday(isize::from(*day) + 1), if every == Every::Week { 0 } else { isize::from(*nth) })).collect::<Vec<_>>())
        });
        let month_days = numbers(if every == Every::Month { r.month_days.iter().map(|d| i32::from(*d)).collect() } else { Vec::new() });
        let months = numbers(if every == Every::Year { r.months.iter().map(|m| i32::from(*m)).collect() } else { Vec::new() });
        let picks = numbers(if days.is_some() || month_days.is_some() || months.is_some() { r.picks.clone() } else { Vec::new() });
        let end = r.end.as_ref().map(|end| match end {
            End::After(n) => EKRecurrenceEnd::recurrenceEndWithOccurrenceCount(*n as usize),
            // A day's end is its last second: the whole of it counts.
            End::Until(w) => EKRecurrenceEnd::recurrenceEndWithEndDate(&NSDate::dateWithTimeIntervalSince1970(if w.whole_day { super::begins(w.at.day.plus(1)) - 1. } else { super::when_seconds(w) })),
        });
        EKRecurrenceRule::initRecurrenceWithFrequency_interval_daysOfTheWeek_daysOfTheMonth_monthsOfTheYear_weeksOfTheYear_daysOfTheYear_setPositions_end(EKRecurrenceRule::alloc(), frequency, r.interval as isize, days.as_deref(), month_days.as_deref(), months.as_deref(), None, None, picks.as_deref(), end.as_deref())
    }
}

/// An event's first alarms counted from its start, in minutes before it,
/// up to three.
fn alerts(e: &EKEvent) -> Vec<i32> {
    unsafe { e.alarms() }.map_or_else(Vec::new, |all| all.iter().filter(|a| unsafe { a.absoluteDate() }.is_none()).map(|a| (-unsafe { a.relativeOffset() } / 60.).round() as i32).take(toki_core::edit::MOST_ALERTS).collect())
}

impl Was {
    /// Whether `copy` is what ticking `of` left behind.
    fn left(&self, of: &EKReminder, copy: &EKReminder) -> bool {
        let id = unsafe { copy.calendarItemIdentifier() }.to_string();
        let day = self.due.as_ref().and_then(|c| due(c));
        let (ticked, on) = unsafe { (copy.isCompleted(), copy.dueDateComponents().and_then(|c| due(&c))) };
        ticked && on.is_some() && on == day && title(of) == title(copy) && source_id(of) == source_id(copy) && id != unsafe { of.calendarItemIdentifier() }.to_string() && !self.known.contains(&id)
    }
}

fn text(s: Option<Retained<NSString>>) -> Option<String> {
    s.map(|s| s.to_string()).filter(|s| !s.trim().is_empty())
}

/// An occurrence as a plain value, its meeting not looked for yet.
fn event(e: &EKEvent) -> Event {
    // SAFETY: what the system says of its own event, read.
    unsafe {
        let (start, end) = (e.startDate().timeIntervalSince1970(), e.endDate().timeIntervalSince1970());
        Event {
            id: e.eventIdentifier().map(|i| i.to_string()).unwrap_or_else(|| e.calendarItemIdentifier().to_string()),
            source: source_id(e),
            title: title(e),
            location: text(e.location()),
            notes: text(e.notes()),
            url: e.URL().and_then(|u| text(u.absoluteString())),
            all_day: e.isAllDay(),
            start,
            end,
            from: super::moment(start),
            to: super::moment(end),
            rule: read_rule(e),
            instead_of: e.isDetached().then(|| e.occurrenceDate()).flatten().map(|d| d.timeIntervalSince1970()),
            canceled: e.status() == EKEventStatus::Canceled,
            on_map: on_map(e),
            alerts: alerts(e),
            fixed: e.calendar().is_none_or(|c| !c.allowsContentModifications()) || e.hasAttendees(),
            zone: e.timeZone().map(|z| z.name().to_string()),
            invite: invite(e),
            people: people(e),
            meeting: None,
        }
    }
}

/// How something repeats, by the first of its rules.
fn read_rule(item: &EKCalendarItem) -> Option<Rule> {
    // SAFETY: the item's own rules, read.
    rule_of(&*unsafe { item.recurrenceRules()?.firstObject() }?)
}

/// What a rule of the system's says.
fn rule_of(rule: &EKRecurrenceRule) -> Option<Rule> {
    // SAFETY: what the system says of its own rule, read.
    unsafe {
        let every = match rule.frequency() {
            EKRecurrenceFrequency::Daily => Every::Day,
            EKRecurrenceFrequency::Weekly => Every::Week,
            EKRecurrenceFrequency::Monthly => Every::Month,
            EKRecurrenceFrequency::Yearly => Every::Year,
            _ => return None,
        };
        let numbers = |all: Option<Retained<NSArray<NSNumber>>>| all.map_or_else(Vec::new, |all| all.iter().map(|n| n.as_i32()).collect::<Vec<i32>>());
        let end = rule.recurrenceEnd().and_then(|end| match (end.occurrenceCount(), end.endDate()) {
            (0, Some(at)) => Some(End::Until(When { at: Moment { day: super::moment(at.timeIntervalSince1970()).day, minute: 0 }, clock: Clock::Floating, whole_day: true })),
            (n, _) if n > 0 => Some(End::After(n as u32)),
            _ => None,
        });
        Some(Rule {
            every,
            interval: u32::try_from(rule.interval()).unwrap_or(1).max(1),
            days: rule.daysOfTheWeek().map_or_else(Vec::new, |all| all.iter().map(|d| (i8::try_from(d.weekNumber()).unwrap_or(0), (d.dayOfTheWeek().0 - 1).rem_euclid(7) as u8)).collect()),
            month_days: numbers(rule.daysOfTheMonth()).into_iter().filter_map(|d| i8::try_from(d).ok()).collect(),
            months: numbers(rule.monthsOfTheYear()).into_iter().filter_map(|m| u8::try_from(m).ok()).collect(),
            picks: numbers(rule.setPositions()),
            end,
        })
    }
}

/// What an item is called: nothing for one the system has no name for,
/// which its own headers say cannot be and some accounts send.
fn title(item: &EKCalendarItem) -> String {
    let title: Option<Retained<NSString>> = unsafe { msg_send![item, title] };
    text(title).unwrap_or_default()
}

/// Whether an event's place is one picked on a map.
fn on_map(event: &EKEvent) -> bool {
    unsafe {
        let place: Option<Retained<AnyObject>> = msg_send![event, structuredLocation];
        place.is_some_and(|p| {
            let at: Option<Retained<AnyObject>> = msg_send![&p, geoLocation];
            at.is_some()
        })
    }
}

fn source_id(item: &EKCalendarItem) -> String {
    unsafe { item.calendar().map(|c| c.calendarIdentifier().to_string()) }.unwrap_or_default()
}

fn source(c: &EKCalendar, kind: Kind) -> Source {
    unsafe {
        let color: Option<Retained<NSColor>> = msg_send![c, color];
        let rgb = color.and_then(|c| c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()));
        let account: Option<Retained<AnyObject>> = msg_send![c, source];
        let account: Option<Retained<NSString>> = account.and_then(|a| msg_send![&a, title]);
        let o: &AnyObject = c;
        let account_id: Option<Retained<objc2_event_kit::EKSource>> = c.source();
        let account_id = account_id.map(|a| a.sourceIdentifier().to_string()).unwrap_or_default();
        // A list of reminders is shared and followed in the Reminders app's
        // own way, which the system does not tell: only its name, color and
        // notes are read.
        if kind == Kind::Reminders {
            return Source {
                id: c.calendarIdentifier().to_string(),
                title: c.title().to_string(),
                color: rgb.map_or([0.5; 3], |c| [c.redComponent() as f32, c.greenComponent() as f32, c.blueComponent() as f32]),
                writable: c.allowsContentModifications(),
                account: text(account).unwrap_or_default(),
                account_id,
                fixed: c.isImmutable(),
                ..Default::default()
            };
        }
        let sharees: Vec<Sharee> = sharees(o).iter().map(|s| sharee(s)).filter(|s| !s.address.is_empty()).collect();
        // The system's word for how it is shared: 1 by the person, 2 with
        // them; its owner is then who shares it.
        let status: usize = if answers(o, sel!(sharingStatus)) { msg_send![o, sharingStatus] } else { 0 };
        let owner = (status == 2).then(|| read(o, sel!(sharedOwnerName)).or_else(|| read(o, sel!(sharedOwnerEmail)))).flatten();
        Source {
            id: c.calendarIdentifier().to_string(),
            title: c.title().to_string(),
            color: rgb.map_or([0.5; 3], |c| [c.redComponent() as f32, c.greenComponent() as f32, c.blueComponent() as f32]),
            writable: c.allowsContentModifications(),
            account: text(account).unwrap_or_default(),
            account_id,
            fixed: c.isImmutable(),
            notes: read(o, sel!(notes)),
            url: read(o, sel!(subcalURL)),
            subscribed: c.isSubscribed() || flag!(o, isSubscribed),
            can_share: flag!(o, canBeShared),
            owner,
            sharees,
            public: flag!(o, isPublished),
            public_url: read(o, sel!(publishURLString)).or_else(|| read(o, sel!(publishURL))),
            can_publish: flag!(o, canBePublished),
        }
    }
}

/// The day a reminder is due, and the time where it has one.
fn due(c: &NSDateComponents) -> Option<Due> {
    // Kept in another calendar (one written on a Mac set to the Buddhist
    // or the Japanese), its parts are that calendar's: read in the world's.
    if let Some(cal) = c.calendar().filter(|cal| cal.calendarIdentifier().to_string() != "gregorian") {
        let at = cal.dateFromComponents(c)?;
        let timed = c.hour() != NSDateComponentUndefined;
        let g = gregorian();
        let units = objc2_foundation::NSCalendarUnit::Year | objc2_foundation::NSCalendarUnit::Month | objc2_foundation::NSCalendarUnit::Day | objc2_foundation::NSCalendarUnit::Hour | objc2_foundation::NSCalendarUnit::Minute;
        let w = g.components_fromDate(units, &at);
        return Some(Due { year: w.year() as i32, month: w.month() as u8, day: w.day() as u8, time: timed.then(|| (w.hour() as u8, w.minute() as u8)) });
    }
    let part = |n: isize| (n != NSDateComponentUndefined).then_some(n);
    Some(Due {
        year: i32::try_from(part(c.year())?).ok()?,
        month: u8::try_from(part(c.month())?).ok()?,
        day: u8::try_from(part(c.day())?).ok()?,
        time: part(c.hour()).zip(part(c.minute())).map(|(h, m)| (h as u8, m as u8)),
    })
}

/// The person's invitation to an event, where they are among its people
/// and someone else asked them.
/// The people an event is with, the one who asked first, then those who
/// said yes, maybe, nothing yet and no, each by name.
fn people(e: &EKEvent) -> Vec<Person> {
    use objc2_event_kit::EKParticipantStatus as S;
    unsafe {
        if !e.hasAttendees() {
            return Vec::new();
        }
        let one = |p: &EKParticipant, organizer: bool| {
            let address = text(p.URL().absoluteString()).map(|a| a.trim_start_matches("mailto:").to_string()).filter(|a| a.contains('@'));
            let name = text(p.name()).or_else(|| address.clone()).unwrap_or_default();
            let reply = match p.participantStatus() {
                S::Accepted => Reply::Accepted,
                S::Declined => Reply::Declined,
                S::Tentative => Reply::Maybe,
                _ => Reply::Waiting,
            };
            Person { name, address, reply: if organizer { Reply::Accepted } else { reply }, organizer, me: p.isCurrentUser() }
        };
        let mut all: Vec<Person> = Vec::new();
        if let Some(o) = e.organizer() {
            all.push(one(&o, true));
        }
        for p in e.attendees().map(|a| a.to_vec()).unwrap_or_default() {
            let person = one(&p, false);
            // The organizer is often among those asked too.
            if all.first().is_some_and(|o| o.organizer && (o.address.is_some() && o.address == person.address || o.name == person.name)) {
                continue;
            }
            all.push(person);
        }
        let rank = |p: &Person| if p.organizer { 0 } else { match p.reply { Reply::Accepted => 1, Reply::Maybe => 2, Reply::Waiting => 3, Reply::Declined => 4 } };
        all.sort_by_key(rank);
        all.retain(|p| !p.name.is_empty());
        all
    }
}

fn invite(e: &EKEvent) -> Option<Invite> {
    use objc2_event_kit::EKParticipantStatus as S;
    unsafe {
        if !e.hasAttendees() {
            return None;
        }
        let me = e.attendees()?.iter().find(|p| p.isCurrentUser())?;
        if e.organizer().is_some_and(|o| o.isCurrentUser()) {
            return None;
        }
        let reply = match me.participantStatus() {
            S::Accepted => Reply::Accepted,
            S::Declined => Reply::Declined,
            S::Tentative => Reply::Maybe,
            _ => Reply::Waiting,
        };
        let from = e.organizer().and_then(|o| text(o.name()).or_else(|| text(o.URL().absoluteString()).map(|a| a.trim_start_matches("mailto:").to_string())));
        Some(Invite { reply, from })
    }
}

fn reminder(r: &EKReminder) -> Reminder {
    unsafe {
        Reminder {
            id: r.calendarItemIdentifier().to_string(),
            source: source_id(r),
            title: title(r),
            notes: text(r.notes()),
            url: r.URL().and_then(|u| text(u.absoluteString())),
            priority: r.priority().min(9) as u8,
            due: r.dueDateComponents().and_then(|c| due(&c)),
            rule: read_rule(r),
            alert: reminder_alert(r),
            done: r.isCompleted(),
            done_at: r.completionDate().map(|d| d.timeIntervalSince1970()),
        }
    }
}

/// For a script: asks for both permissions and writes what the store
/// answers to `path`, a line a step. Counts and times alone: what the
/// person's calendar says stays in it.
pub fn probe(path: PathBuf) {
    std::thread::spawn(move || {
        let mut lines = Vec::new();
        let mut say = |line: String| {
            lines.push(line);
            let _ = std::fs::write(&path, lines.join("\n") + "\n");
        };
        let store = Store::new(|| {});
        for kind in [Kind::Events, Kind::Reminders] {
            say(format!("{kind:?} before: {:?}", access(kind)));
            let got = futures::executor::block_on(store.request(kind));
            say(format!("{kind:?} after: {got:?}"));
            if got != Ok(Access::Given) {
                continue;
            }
            let sources = futures::executor::block_on(store.ask(move |s| s.sources(kind))).unwrap_or_default();
            say(format!("{kind:?} sources: {}, writable {}", sources.len(), sources.iter().filter(|s| s.writable).count()));
            // What the system says of each, as counts: no name or address.
            say(format!("{kind:?} kinds: fixed {}, subscribed {}, with an address {}, can share {}, shared by the person {}, sharees {} (waiting {}, editing {}), shared with the person {}, public {}, with notes {}; accounts to make one in {}", sources.iter().filter(|s| s.fixed).count(), sources.iter().filter(|s| s.subscribed).count(), sources.iter().filter(|s| s.url.is_some()).count(), sources.iter().filter(|s| s.can_share).count(), sources.iter().filter(|s| !s.sharees.is_empty()).count(), sources.iter().map(|s| s.sharees.len()).sum::<usize>(), sources.iter().flat_map(|s| &s.sharees).filter(|s| s.status == Answer::Waiting).count(), sources.iter().flat_map(|s| &s.sharees).filter(|s| s.edits).count(), sources.iter().filter(|s| s.owner.is_some()).count(), sources.iter().filter(|s| s.public).count(), sources.iter().filter(|s| s.notes.is_some()).count(), futures::executor::block_on(store.ask(move |s| s.accounts(kind).len())).unwrap_or(0)));
            let t = Instant::now();
            if kind == Kind::Events {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64());
                let found = futures::executor::block_on(store.ask(move |s| s.events(now - 21. * 86400., now + 21. * 86400., &[]))).unwrap_or_default();
                say(format!("events in 42 days: {}, all day {}, in {:?}", found.len(), found.iter().filter(|e| e.all_day).count(), t.elapsed()));
            } else {
                let found = futures::executor::block_on(store.ask(|s| s.reminders(&[]))).unwrap_or_default();
                say(format!("reminders: {}, open {}, dated {}, timed {}, repeating {}, in {:?}", found.len(), found.iter().filter(|r| !r.done).count(), found.iter().filter(|r| r.due.is_some()).count(), found.iter().filter(|r| r.due.is_some_and(|d| d.time.is_some())).count(), found.iter().filter(|r| r.rule.is_some()).count(), t.elapsed()));
            }
        }
        if std::env::var("TOKI_STORE_EDIT").is_ok_and(|v| v == "count") {
            // What the tests may have left: a count, by the test's own name.
            let day = super::moment(super::now()).day;
            let (a, b) = (super::begins(day), super::begins(day.plus(70)));
            let events = futures::executor::block_on(store.ask(move |h| h.events(a, b, &[]).iter().filter(|e| e.title.starts_with("Toki test")).count())).unwrap_or(0);
            let reminders = futures::executor::block_on(store.ask(|h| h.reminders(&[]).iter().filter(|r| !r.done && r.title.starts_with("Toki test")).count())).unwrap_or(0);
            let sources = futures::executor::block_on(store.ask(|h| h.sources(Kind::Events).into_iter().chain(h.sources(Kind::Reminders)).filter(|s| s.title.starts_with("Toki test")).count())).unwrap_or(0);
            say(format!("named Toki test in the next 70 days: events {events}, open reminders {reminders}; calendars and lists {sources}"));
        } else if std::env::var("TOKI_STORE_EDIT").is_ok_and(|v| v == "sources") {
            source_writes(&store, &mut say);
        } else if std::env::var("TOKI_STORE_EDIT").is_ok_and(|v| v == "zones") {
            zone_writes(&store, &mut say);
        } else if std::env::var_os("TOKI_STORE_EDIT").is_some() {
            writes(&store, &mut say);
        }
        say("end".into());
        // A script's copy: nothing more to do.
        std::process::exit(0);
    });
}

/// For a script: an event in a zone of its own and one floating, each
/// named "Toki test" a month away, read back; then the calendar shown in
/// another zone, the one in its zone keeping its moment and the floating
/// one its hour; then the zone put back and both put away by the
/// identifiers their making gave back, whatever happened.
fn zone_writes(store: &Store, say: &mut impl FnMut(String)) {
    use toki_core::edit::later;
    let ask = |f: Box<dyn FnOnce(&Held) -> Result<String, String> + Send>| futures::executor::block_on(store.ask(f)).unwrap_or_else(|_| Err("no answer".into()));
    let check = |say: &mut dyn FnMut(String), step: &str, held: Result<String, String>| say(format!("{step}: {}", match held { Ok(s) => format!("ok {s}"), Err(e) => format!("FAILED {e}") }));
    let day = super::moment(super::now()).day.plus(30);
    let (calendar, _) = futures::executor::block_on(store.ask(|h| h.defaults())).unwrap_or_default();
    let Some(calendar) = calendar else {
        say("no default calendar".into());
        return;
    };
    let shown = super::shown_zone();
    say(format!("shown zone {shown}"));
    let made = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, f64)>::new()));
    let span = (super::begins(day) - 86400., super::begins(day.plus(1)) + 86400.);
    let tokyo = Moment { day, minute: 10 * 60 };
    let nine = Moment { day, minute: 9 * 60 };
    let base = EventDraft { calendar, title: "Toki test".into(), all_day: false, from: tokyo, to: later(tokyo, 60), location: String::new(), notes: String::new(), url: String::new(), repeat: None, skips: Vec::new(), alerts: Vec::new(), alerts_given: false, zone: EventZone::In("Asia/Tokyo".into()) };
    // In Tokyo's zone, at ten there.
    let (d, m) = (base.clone(), made.clone());
    let r = ask(Box::new(move |h| {
        let (id, start) = h.save_event(None, None, d, false)?;
        m.lock().unwrap().push((id.clone(), start));
        let e = h.events(span.0, span.1, &[]).into_iter().find(|e| e.id == id).ok_or("not found after making")?;
        let want = super::seconds_in(tokyo, "Asia/Tokyo");
        (e.zone.as_deref() == Some("Asia/Tokyo") && (e.start - want).abs() < 1. && (e.end - e.start - 3600.).abs() < 1.).then(|| format!("zone Asia/Tokyo, 10:00 there, {:02}:{:02} here", e.from.minute / 60, e.from.minute % 60)).ok_or(format!("read back zone {:?}, start off by {}s", e.zone, e.start - want))
    }));
    check(say, "event in its own zone made", r);
    // Floating, at nine.
    let (mut d, m) = (base.clone(), made.clone());
    d.zone = EventZone::Floating;
    d.from = nine;
    d.to = later(nine, 60);
    let r = ask(Box::new(move |h| {
        let (id, start) = h.save_event(None, None, d, false)?;
        m.lock().unwrap().push((id.clone(), start));
        let e = h.events(span.0, span.1, &[]).into_iter().find(|e| e.id == id).ok_or("not found after making")?;
        (e.zone.is_none() && e.from == nine).then_some("no zone, 09:00".to_string()).ok_or(format!("read back zone {:?}, {:?}", e.zone, e.from.minute))
    }));
    check(say, "floating event made", r);
    // Shown in Los Angeles' zone: Tokyo's keeps its moment, the floating
    // one its hour.
    super::set_time_zone(Some("America/Los_Angeles"));
    let m = made.clone();
    let r = ask(Box::new(move |h| {
        // SAFETY: the store's own thread, between asks.
        unsafe { h.0.reset() };
        let made = m.lock().unwrap().clone();
        let found = h.events(span.0 - 86400., span.1 + 86400., &[]);
        let (Some(t), Some(f)) = (made.first().and_then(|(id, _)| found.iter().find(|e| e.id == *id)), made.get(1).and_then(|(id, _)| found.iter().find(|e| e.id == *id))) else { return Err("not found in the other zone".into()) };
        let want = super::seconds_in(tokyo, "Asia/Tokyo");
        let in_tokyo = (t.start - want).abs() < 1.;
        let floats = f.from.minute == 9 * 60;
        (in_tokyo && floats).then(|| format!("Tokyo's at {:02}:{:02} in Los Angeles, the same moment; the floating one at 09:00", t.from.minute / 60, t.from.minute % 60)).ok_or(format!("Tokyo's moment kept {in_tokyo}, floating at {:?}", f.from.minute))
    }));
    check(say, "shown in another zone", r);
    super::set_time_zone(None);
    // Put away, whatever happened, by their own identifiers.
    let m = made.clone();
    let r = ask(Box::new(move |h| {
        // SAFETY: as above.
        unsafe { h.0.reset() };
        let all = m.lock().unwrap().clone();
        let found = h.events(span.0 - 86400., span.1 + 86400., &[]);
        let mut gone = 0;
        let mut failed = Vec::new();
        for (id, _) in &all {
            if let Some(e) = found.iter().find(|e| e.id == *id) {
                match h.remove_event(id, e.start, false) {
                    Ok(()) => gone += 1,
                    Err(e) => failed.push(e),
                }
            }
        }
        if !failed.is_empty() {
            return Err(failed.join("; "));
        }
        let left = h.events(span.0 - 86400., span.1 + 86400., &[]).iter().filter(|e| all.iter().any(|(id, _)| *id == e.id)).count();
        (left == 0).then(|| format!("{gone} put away, none left")).ok_or(format!("{left} left"))
    }));
    check(say, "put away", r);
}

/// For a script: every write the editor makes, tried on things of the
/// script's own, named "Toki test" and a month away, each found by the
/// identifier its making gave back and put away at the end whatever
/// happened. A line a step, each saying whether it held; nothing of the
/// person's own is read out or written.
fn writes(store: &Store, say: &mut impl FnMut(String)) {
    use toki_core::edit::later;
    let ask = |f: Box<dyn FnOnce(&Held) -> Result<String, String> + Send>| futures::executor::block_on(store.ask(f)).unwrap_or_else(|_| Err("no answer".into()));
    let check = |say: &mut dyn FnMut(String), step: &str, held: Result<String, String>| say(format!("{step}: {}", match held { Ok(s) => format!("ok {s}"), Err(e) => format!("FAILED {e}") }));
    let day = super::moment(super::now()).day.plus(30);
    let at = Moment { day, minute: 3 * 60 };
    let (calendar, list) = futures::executor::block_on(store.ask(|h| h.defaults())).unwrap_or_default();
    say(format!("defaults: calendar {}, list {}", calendar.is_some(), list.is_some()));
    // What the test made, by its own identifiers, to put away at the end.
    let made = std::sync::Arc::new(std::sync::Mutex::new(Vec::<(String, f64)>::new()));
    let made_r = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let span = |from: Moment, days: i32| (super::begins(from.day) - 3600., super::begins(from.day.plus(days)) + 86400.);
    if let Some(calendar) = calendar {
        let draft = EventDraft { calendar, title: "Toki test".into(), all_day: false, from: at, to: later(at, 30), location: "Test place".into(), notes: String::new(), url: String::new(), repeat: None, skips: Vec::new(), alerts: Vec::new(), alerts_given: false, zone: EventZone::Shown };
        // Made.
        let (d, m) = (draft.clone(), made.clone());
        let r = ask(Box::new(move |h| {
            let (id, start) = h.save_event(None, None, d, false)?;
            m.lock().unwrap().push((id.clone(), start));
            let (a, b) = span(at, 0);
            let e = h.events(a, b, &[]).into_iter().find(|e| e.id == id).ok_or("not found after making")?;
            (e.title == "Toki test" && e.location.as_deref() == Some("Test place") && e.from == at && e.to == later(at, 30) && e.alerts.is_empty()).then_some("as written".into()).ok_or(format!("read back other: from {:?} to {:?} alerts {:?}", e.from.minute, e.to.minute, e.alerts))
        }));
        check(say, "event made", r);
        // Changed: its name, an hour on, an alert; the place kept.
        let (was, m) = (draft.clone(), made.clone());
        let r = ask(Box::new(move |h| {
            let (id, start) = m.lock().unwrap().first().cloned().ok_or("none made")?;
            let mut now = was.clone();
            now.title = "Toki test 2".into();
            now.move_start(later(at, 60));
            now.alerts = vec![15, 60];
            let (id2, start2) = h.save_event(Some((id.clone(), start)), Some(was), now, false)?;
            m.lock().unwrap()[0] = (id2.clone(), start2);
            let (a, b) = span(at, 0);
            let e = h.events(a, b, &[]).into_iter().find(|e| e.id == id2).ok_or("not found after changing")?;
            (e.title == "Toki test 2" && e.location.as_deref() == Some("Test place") && e.from.minute == 4 * 60 && e.alerts == vec![15, 60] && id2 == id).then_some("name, time and two alerts changed, place kept, same identifier".into()).ok_or(format!("read back other: {:?} {} alerts {:?} same id {}", e.title.len(), e.from.minute, e.alerts, id2 == id))
        }));
        check(say, "event changed", r);
        // Put away.
        let m = made.clone();
        let r = ask(Box::new(move |h| {
            let (id, start) = m.lock().unwrap().remove(0);
            h.remove_event(&id, start, false)?;
            let (a, b) = span(at, 0);
            (!h.events(a, b, &[]).iter().any(|e| e.id == id)).then_some("gone".into()).ok_or("still there".into())
        }));
        check(say, "event put away", r);
        // A weekly one: one time changed, the rest after its second put
        // away, then all.
        let mut weekly = draft.clone();
        weekly.repeat = Some(Rule::plain(Every::Week, 1));
        let m = made.clone();
        let r = ask(Box::new(move |h| {
            let (id, start) = h.save_event(None, None, weekly.clone(), false)?;
            m.lock().unwrap().push((id.clone(), start));
            let (a, b) = span(at, 21);
            let times: Vec<Event> = h.events(a, b, &[]).into_iter().filter(|e| e.id == id).collect();
            if times.len() != 4 || times.iter().any(|e| e.rule != Some(Rule::plain(Every::Week, 1))) {
                return Err(format!("{} times in four weeks", times.len()));
            }
            let second = times[1].clone();
            let mut one = EventDraft::of(&second);
            let was = one.clone();
            one.title = "Toki test, once".into();
            h.save_event(Some((id.clone(), second.start)), Some(was), one, false)?;
            let titles: Vec<String> = h.events(a, b, &[]).into_iter().filter(|e| e.id == id || e.title.starts_with("Toki test")).map(|e| e.title).collect();
            if titles.iter().filter(|t| *t == "Toki test, once").count() != 1 || titles.iter().filter(|t| *t == "Toki test").count() != 3 {
                return Err(format!("after one time changed: {} once, {} kept", titles.iter().filter(|t| *t == "Toki test, once").count(), titles.iter().filter(|t| *t == "Toki test").count()));
            }
            let ids: Vec<bool> = h.events(a, b, &[]).into_iter().filter(|e| e.title.starts_with("Toki test")).map(|e| e.id == id).collect();
            let third = times[2].start;
            h.remove_event(&id, third, true)?;
            let left: Vec<(String, bool)> = h.events(a, b, &[]).into_iter().filter(|e| e.id == id || e.title.starts_with("Toki test")).map(|e| (e.title, e.id == id)).collect();
            if left.len() != 2 {
                return Err(format!("{} times left after the third and on were put away: {left:?}; before, same identifier: {ids:?}", left.len()));
            }
            h.remove_event(&id, start, true)?;
            let left = h.events(a, b, &[]).into_iter().filter(|e| e.id == id).count();
            m.lock().unwrap().retain(|(i, _)| *i != id);
            (left == 0).then_some("four times, one changed alone, the third on put away, then all".into()).ok_or(format!("{left} left after all were put away"))
        }));
        check(say, "weekly event", r);
    }
    if let Some(list) = list {
        let draft = ReminderDraft { list, title: "Toki test".into(), due: Some(Due { year: day.year, month: day.month, day: day.day, time: None }), repeat: None, priority: 0, notes: String::new(), url: String::new(), alert: None, done: false };
        let m = made_r.clone();
        let d = draft.clone();
        let r = ask(Box::new(move |h| {
            let id = h.save_reminder(None, None, d)?;
            m.lock().unwrap().push(id.clone());
            let r = h.reminders(&[]).into_iter().find(|r| r.id == id).ok_or("not found after making")?;
            (r.title == "Toki test" && r.due == Some(Due { year: day.year, month: day.month, day: day.day, time: None }) && !r.done).then_some("as written".into()).ok_or("read back other".into())
        }));
        check(say, "reminder made", r);
        let m = made_r.clone();
        let r = ask(Box::new(move |h| {
            let id = m.lock().unwrap().first().cloned().ok_or("none made")?;
            let mut now = draft.clone();
            now.set_time(Some(9 * 60 + 30));
            now.priority = 1;
            now.notes = "a note".into();
            now.repeat = Some(Rule::plain(Every::Month, 1));
            let id2 = h.save_reminder(Some(id.clone()), Some(draft), now)?;
            let r = h.reminders(&[]).into_iter().find(|r| r.id == id2).ok_or("not found after changing")?;
            let alarms = h.reminder(&id2).ok().and_then(|r| unsafe { r.alarms() }).map_or(0, |a| a.count());
            (r.due.and_then(|d| d.time) == Some((9, 30)) && r.priority == 1 && r.notes.as_deref() == Some("a note") && r.rule == Some(Rule::plain(Every::Month, 1)) && alarms == 1 && id2 == id).then_some("time with one alarm, priority, note and repeat, same identifier".into()).ok_or(format!("read back other: time {:?} priority {} repeats {:?} alarms {alarms}", r.due.and_then(|d| d.time), r.priority, r.rule))
        }));
        check(say, "reminder changed", r);
        // One time of it put away, as Delete This Reminder does: on to its
        // next month, no ticked copy left; then that time back.
        let m = made_r.clone();
        let r = ask(Box::new(move |h| {
            let id = m.lock().unwrap().first().cloned().ok_or("none made")?;
            let due = |h: &Held| h.reminders(&[]).into_iter().find(|r| r.id == id).and_then(|r| r.due);
            let named = |h: &Held| h.reminders(&[]).into_iter().filter(|r| r.title == "Toki test").count();
            let was = due(h).ok_or("no day before")?;
            h.skip(&id)?;
            let (moved, after) = (due(h), named(h));
            h.unskip(&id)?;
            let back = due(h);
            let next = was.next(&Rule::plain(Every::Month, 1));
            (moved == next && after == 1 && back == Some(was)).then_some("moved on a month, no copy left, then back".into()).ok_or(format!("read back other: moved {:?} named {after} back {:?}", moved.map(|d| (d.month, d.day)), back.map(|d| (d.month, d.day))))
        }));
        check(say, "repeating reminder skipped", r);
        let m = made_r.clone();
        let r = ask(Box::new(move |h| {
            let id = m.lock().unwrap().remove(0);
            h.remove_reminder(&id)?;
            (!h.reminders(&[]).iter().any(|r| r.id == id)).then_some("gone".into()).ok_or("still there".into())
        }));
        check(say, "reminder put away", r);
    }
    // Whatever a failed step left behind, by its own identifier.
    let (events, reminders) = (std::mem::take(&mut *made.lock().unwrap()), std::mem::take(&mut *made_r.lock().unwrap()));
    let left = events.len() + reminders.len();
    let cleared = futures::executor::block_on(store.ask(move |h| events.iter().filter(|(id, start)| h.remove_event(id, *start, true).is_ok()).count() + reminders.iter().filter(|id| h.remove_reminder(id).is_ok()).count())).unwrap_or(0);
    say(format!("left behind by a failed step: {left}, put away {cleared}"));
}

/// For a script: every write the sidebar makes to a calendar and a list
/// themselves, tried on ones of the script's own named "Toki test", each
/// found by the identifier its making gave back and put away at the end
/// whatever happened. A calendar is followed at a public address of
/// holidays, and no one is shared with. A line a step; nothing of the
/// person's own is read out or written.
fn source_writes(store: &Store, say: &mut impl FnMut(String)) {
    const FOLLOWED: &str = "https://calendar.google.com/calendar/ical/en.australian%23holiday%40group.v.calendar.google.com/public/basic.ics";
    let made = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let ask = |f: Box<dyn FnOnce(&Held) -> Result<String, String> + Send>| futures::executor::block_on(store.ask(f)).unwrap_or_else(|_| Err("no answer".into()));
    let check = |say: &mut dyn FnMut(String), step: &str, held: Result<String, String>| say(format!("{step}: {}", match held { Ok(s) => format!("ok {s}"), Err(e) => format!("FAILED {e}") }));
    for kind in [Kind::Events, Kind::Reminders] {
        let m = made.clone();
        let r = ask(Box::new(move |h| {
            let (account, _) = h.accounts(kind).into_iter().next().ok_or("no account to make one in")?;
            let id = h.new_source(kind, &account, "Toki test", [1., 0.231, 0.188])?;
            m.lock().unwrap().push(id.clone());
            let s = h.sources(kind).into_iter().find(|s| s.id == id).ok_or("not found after making")?;
            (s.title == "Toki test" && s.account_id == account).then_some("as written".into()).ok_or("read back other".into())
        }));
        check(say, &format!("{kind:?}: made"), r);
        let m = made.clone();
        let r = ask(Box::new(move |h| {
            let id = m.lock().unwrap().last().cloned().ok_or("none made")?;
            let notes = (kind == Kind::Events).then(|| "a note".to_string());
            h.change_source(&id, SourceChange { title: Some("Toki test 2".into()), color: Some([0., 0.478, 1.]), notes: notes.clone(), ..Default::default() })?;
            let s = h.sources(kind).into_iter().find(|s| s.id == id).ok_or("not found after changing")?;
            let blue = (s.color[2] - 1.).abs() < 0.05 && s.color[0] < 0.1;
            (s.title == "Toki test 2" && blue && (kind == Kind::Reminders || s.notes == notes)).then_some("name, color and notes changed".into()).ok_or(format!("read back other: name kept {}, blue {blue}, notes {}", s.title == "Toki test", s.notes.is_some()))
        }));
        check(say, &format!("{kind:?}: changed"), r);
        let m = made.clone();
        let r = ask(Box::new(move |h| {
            let id = m.lock().unwrap().pop().ok_or("none made")?;
            h.remove_source(&id)?;
            (!h.sources(kind).iter().any(|s| s.id == id)).then_some("gone".into()).ok_or("still there".into())
        }));
        check(say, &format!("{kind:?}: put away"), r);
    }
    let m = made.clone();
    let r = ask(Box::new(move |h| {
        let id = h.subscribe(FOLLOWED, "Toki test", [0.8, 0.341, 0.882])?;
        m.lock().unwrap().push(id.clone());
        let s = h.sources(Kind::Events).into_iter().find(|s| s.id == id).ok_or("not found after following")?;
        (s.subscribed && s.url.as_deref() == Some(FOLLOWED) && !s.writable).then_some("followed, its address kept, read only".into()).ok_or(format!("read back other: subscribed {} address {} writable {}", s.subscribed, s.url.is_some(), s.writable))
    }));
    check(say, "followed", r);
    // The system reads it in a moment.
    std::thread::sleep(Duration::from_secs(8));
    let m = made.clone();
    let r = ask(Box::new(move |h| {
        let id = m.lock().unwrap().last().cloned().ok_or("none followed")?;
        let now = super::now();
        let n = h.events(now - 400. * 86400., now + 400. * 86400., &[]).iter().filter(|e| e.source == id).count();
        Ok(format!("{n} events read from it"))
    }));
    check(say, "followed, read", r);
    let m = made.clone();
    let r = ask(Box::new(move |h| {
        let id = m.lock().unwrap().pop().ok_or("none followed")?;
        h.remove_source(&id)?;
        (!h.sources(Kind::Events).iter().any(|s| s.id == id)).then_some("no longer followed".into()).ok_or("still there".into())
    }));
    check(say, "unsubscribed", r);
    let left = std::mem::take(&mut *made.lock().unwrap());
    let n = left.len();
    let cleared = futures::executor::block_on(store.ask(move |h| left.iter().filter(|id| h.remove_source(id).is_ok()).count())).unwrap_or(0);
    say(format!("left behind by a failed step: {n}, put away {cleared}"));
}

#[cfg(test)]
mod rules {
    use super::{rule, rule_of};
    use toki_core::agenda::{Every, Moment};
    use toki_core::day::Day;
    use toki_core::ics::{self, Clock, End, Rule, When};

    /// What the editor's Custom card can ask for is read back from the
    /// system's rule as it was asked. No calendar is needed for one.
    #[test]
    fn a_rule_comes_back_from_the_system_as_it_was_made() {
        let until = |y, m, d| Some(End::Until(When { at: Moment { day: Day::new(y, m, d), minute: 0 }, clock: Clock::Floating, whole_day: true }));
        for r in [
            Rule { end: until(2027, 3, 28), ..Rule::plain(Every::Day, 3) },
            Rule { days: vec![(0, 1), (0, 3), (0, 0)], end: Some(End::After(12)), ..Rule::plain(Every::Week, 2) },
            Rule { days: vec![(-1, 0)], end: until(2028, 2, 29), ..Rule::plain(Every::Month, 2) },
            Rule { month_days: vec![27], ..Rule::plain(Every::Month, 1) },
            Rule::plain(Every::Year, 4),
        ] {
            assert_eq!(rule_of(&rule(&r)), Some(r));
        }
    }

    /// The system's own rule made of a file's, by what it says of itself:
    /// a part it does not take with a frequency stops the app.
    #[test]
    fn a_files_rule_is_one_the_system_takes() {
        let made = |r: &str| {
            let text = format!("BEGIN:VCALENDAR\nBEGIN:VEVENT\nDTSTART:20270105T100000Z\nRRULE:{r}\nEND:VEVENT\nEND:VCALENDAR");
            rule(ics::read(&text)[0].rule.as_ref().unwrap())
        };
        // SAFETY: what each of them holds is read.
        unsafe {
            let r = made("FREQ=MONTHLY;INTERVAL=2;BYDAY=2TU,-1FR;COUNT=10");
            assert_eq!((r.interval(), r.daysOfTheWeek().map(|d| d.len()), r.recurrenceEnd().map(|e| e.occurrenceCount())), (2, Some(2), Some(10)));
            let r = made("FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;UNTIL=20271231T000000Z");
            assert_eq!(r.daysOfTheWeek().map(|d| d.len()), Some(5));
            assert!(r.recurrenceEnd().is_some_and(|e| e.endDate().is_some()));
            for rest in ["FREQ=YEARLY;BYMONTH=11;BYDAY=4TH", "FREQ=MONTHLY;BYMONTHDAY=-1", "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1", "FREQ=DAILY;INTERVAL=3;BYDAY=MO", "FREQ=WEEKLY;BYMONTHDAY=3;BYMONTH=2;BYSETPOS=1", "FREQ=WEEKLY;BYDAY=2MO"] {
                made(rest);
            }
        }
    }
}
