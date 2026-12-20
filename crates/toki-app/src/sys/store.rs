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
use objc2::{msg_send, AllocAnyThread as _, Message as _};
use objc2_app_kit::{NSColor, NSColorSpace};
use objc2_event_kit::{EKAlarm, EKAuthorizationStatus, EKCalendar, EKCalendarItem, EKEntityType, EKEvent, EKEventStatus, EKEventStore, EKEventStoreChangedNotification, EKRecurrenceFrequency, EKRecurrenceRule, EKReminder};
use objc2_foundation::{NSArray, NSCopying as _, NSDate, NSDateComponentUndefined, NSDateComponents, NSError, NSNotification, NSNotificationCenter, NSString};
use toki_core::agenda::{Access, Due, Event, Every, Reminder, Source};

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
                let held = Held(unsafe { EKEventStore::init(EKEventStore::alloc()) }, RefCell::default(), RefCell::default());
                let told = RcBlock::new(move |_: NonNull<NSNotification>| changed());
                // Kept to the thread's end, which is the app's.
                let _observer = unsafe { NSNotificationCenter::defaultCenter().addObserverForName_object_queue_usingBlock(Some(EKEventStoreChangedNotification), Some(&held.0), None, &told) };
                while let Ok(job) = rx.recv() {
                    autoreleasepool(|_| job(&held));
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
/// the app began as it was, by its identifier; and, for a copy put away
/// (`Was`), the reminder it was of, which ⌘Z may still ask for by it.
pub struct Held(Retained<EKEventStore>, RefCell<HashMap<String, Was>>, RefCell<HashMap<String, String>>);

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
        unsafe { self.0.calendarsForEntityType(kind.entity()) }.iter().map(|c| source(&c)).collect()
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
        let Some(shown) = self.shown(Kind::Events, hidden) else { return Vec::new() };
        let (from, to) = (NSDate::dateWithTimeIntervalSince1970(start), NSDate::dateWithTimeIntervalSince1970(end));
        let found = unsafe { self.0.eventsMatchingPredicate(&self.0.predicateForEventsWithStartDate_endDate_calendars(&from, &to, Some(&shown))) };
        let mut events: Vec<Event> = found
            .iter()
            .map(|e| unsafe {
                let (start, end) = (e.startDate().timeIntervalSince1970(), e.endDate().timeIntervalSince1970());
                Event {
                    id: e.eventIdentifier().map(|i| i.to_string()).unwrap_or_else(|| e.calendarItemIdentifier().to_string()),
                    source: source_id(&e),
                    title: title(&e),
                    location: text(e.location()),
                    notes: text(e.notes()),
                    url: e.URL().and_then(|u| text(u.absoluteString())),
                    all_day: e.isAllDay(),
                    start,
                    end,
                    from: super::moment(start),
                    to: super::moment(end),
                    repeats: repeats(&e),
                    canceled: e.status() == EKEventStatus::Canceled,
                    on_map: on_map(&e),
                }
            })
            .collect();
        events.sort_by(|a, b| b.all_day.cmp(&a.all_day).then(a.start.total_cmp(&b.start)));
        events
    }

    /// Every reminder not ticked off, with a day or without, and those
    /// ticked off that had a day, which their day still shows. The system
    /// has no way to ask for those by the day they were due, so all are
    /// read and the rest left.
    pub fn reminders(&self, hidden: &[String]) -> Vec<Reminder> {
        let Some(shown) = self.shown(Kind::Reminders, hidden) else { return Vec::new() };
        let (tx, rx) = mpsc::channel();
        let found = RcBlock::new(move |list: *mut NSArray<EKReminder>| {
            let list = unsafe { list.as_ref() };
            let _ = tx.send(list.map(|l| l.iter().filter(|r| unsafe { !r.isCompleted() || r.dueDateComponents().is_some() }).map(|r| reminder(&r)).collect()).unwrap_or_default());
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
            let mut was = unsafe {
                Was {
                    due: r.dueDateComponents().map(|c| c.copy()),
                    start: r.startDateComponents().map(|c| c.copy()),
                    alarms: r.alarms().map(|all| NSArray::from_retained_slice(&all.iter().map(|a| msg_send![&a, copy]).collect::<Vec<_>>())),
                    rules: r.recurrenceRules().map(|all| NSArray::from_retained_slice(&all.iter().map(|a| msg_send![&a, copy]).collect::<Vec<_>>())),
                    moved: None,
                    known: self.beside(&r, |_| true),
                }
            };
            unsafe { r.setCompleted(true) };
            self.save(&r)?;
            was.moved = unsafe { r.dueDateComponents() }.and_then(|c| due(&c));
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

/// How often something repeats, by the first of its rules.
fn repeats(item: &EKCalendarItem) -> Option<(Every, u32)> {
    unsafe {
        item.recurrenceRules().and_then(|rules| rules.firstObject()).and_then(|rule| {
            let every = match rule.frequency() {
                EKRecurrenceFrequency::Daily => Every::Day,
                EKRecurrenceFrequency::Weekly => Every::Week,
                EKRecurrenceFrequency::Monthly => Every::Month,
                EKRecurrenceFrequency::Yearly => Every::Year,
                _ => return None,
            };
            Some((every, u32::try_from(rule.interval()).unwrap_or(1).max(1)))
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

fn source(c: &EKCalendar) -> Source {
    unsafe {
        let color: Option<Retained<NSColor>> = msg_send![c, color];
        let rgb = color.and_then(|c| c.colorUsingColorSpace(&NSColorSpace::sRGBColorSpace()));
        let account: Option<Retained<AnyObject>> = msg_send![c, source];
        let account: Option<Retained<NSString>> = account.and_then(|a| msg_send![&a, title]);
        Source {
            id: c.calendarIdentifier().to_string(),
            title: c.title().to_string(),
            color: rgb.map_or([0.5; 3], |c| [c.redComponent() as f32, c.greenComponent() as f32, c.blueComponent() as f32]),
            writable: c.allowsContentModifications(),
            account: text(account).unwrap_or_default(),
        }
    }
}

/// The day a reminder is due, and the time where it has one.
fn due(c: &NSDateComponents) -> Option<Due> {
    let part = |n: isize| (n != NSDateComponentUndefined).then_some(n);
    Some(Due {
        year: i32::try_from(part(c.year())?).ok()?,
        month: u8::try_from(part(c.month())?).ok()?,
        day: u8::try_from(part(c.day())?).ok()?,
        time: part(c.hour()).zip(part(c.minute())).map(|(h, m)| (h as u8, m as u8)),
    })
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
            repeats: repeats(r),
            done: r.isCompleted(),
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
            let t = Instant::now();
            if kind == Kind::Events {
                let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0., |d| d.as_secs_f64());
                let found = futures::executor::block_on(store.ask(move |s| s.events(now - 21. * 86400., now + 21. * 86400., &[]))).unwrap_or_default();
                say(format!("events in 42 days: {}, all day {}, in {:?}", found.len(), found.iter().filter(|e| e.all_day).count(), t.elapsed()));
            } else {
                let found = futures::executor::block_on(store.ask(|s| s.reminders(&[]))).unwrap_or_default();
                say(format!("reminders: {}, open {}, dated {}, timed {}, repeating {}, in {:?}", found.len(), found.iter().filter(|r| !r.done).count(), found.iter().filter(|r| r.due.is_some()).count(), found.iter().filter(|r| r.due.is_some_and(|d| d.time.is_some())).count(), found.iter().filter(|r| r.repeats.is_some()).count(), t.elapsed()));
            }
        }
        say("end".into());
    });
}
