//! The app's one `Toki`: the day and the month shown, what the system's
//! calendar holds, the settings and the updates. It outlives its two
//! windows, which draw it: the calendar under the menu bar item
//! (`card.rs`) and the settings (`settings.rs`), so a change shows in both
//! at once.
//!
//! What the system holds is read on the store's thread (`sys/store.rs`)
//! and kept here as plain values. It is read as the calendar opens, when
//! another app changes it while the calendar is open, when a month comes
//! that was not read, and after a reminder is ticked. Nothing is asked of
//! the system while a frame is drawn.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::*;
use gpui_component::Root;

use toki_core::agenda::{Access, Event, Reminder, Source};
use toki_core::by_day::{ByDay, Watched};
use toki_core::almanac::traditional;
use toki_core::config::Config;
use toki_core::day::{grid, month_from, Day};
use toki_core::update;

use crate::bubble::{Fade, Grow};
use crate::detail::Opened;
use crate::i18n::{t, tf};
use crate::menu::Menus;
use crate::scroll::Scrollers;
use settings_panel::Said;
use crate::sys::store::{access, Kind, Store};
use crate::widgets::{Motion, FOLD_ANIM};

actions!(toki, [OpenSettings, Escape]);

/// The app's `Toki`, for what reaches no view: the menu bar.
pub struct Global_(pub Entity<Toki>);

impl Global for Global_ {}

pub fn get(cx: &App) -> Entity<Toki> {
    cx.global::<Global_>().0.clone()
}

/// A tick is seen for this long before its row goes.
const TICK_SEEN: Duration = Duration::from_millis(420);
/// Another app's changes come in bursts: read once, this long after one.
const SETTLE: Duration = Duration::from_millis(450);

/// A day of the month as it is drawn.
pub(crate) struct Square {
    pub day: Day,
    /// The festival, else the solar term, else the lunar day; none with
    /// the lunar dates off.
    pub under: Option<SharedString>,
    /// A dot for each calendar and list with something on the day, three
    /// at most.
    pub dots: Vec<Hsla>,
}

/// A reminder that has left the open ones, for the moment its row goes.
pub(crate) struct Left {
    pub reminder: Reminder,
    pub ticked: bool,
    pub at: Instant,
}

pub struct Toki {
    pub(crate) cfg: Config,
    pub(crate) motion: Motion,
    pub(crate) menus: Menus,
    pub(crate) anchors: crate::widgets::Anchors,

    // -- what the system holds
    /// None in a copy that has no calendar to ask: a bare executable, or a
    /// script's with made-up days.
    pub(crate) store: Option<Store>,
    /// The calendar and the list something new goes in, as the system
    /// says.
    pub(crate) defaults: (Option<String>, Option<String>),
    pub(crate) events_access: Access,
    pub(crate) reminders_access: Access,
    pub(crate) calendars: Vec<Source>,
    pub(crate) lists: Vec<Source>,
    /// The accounts a new calendar and a new list may be made in.
    pub(crate) accounts: (Vec<(String, String)>, Vec<(String, String)>),
    pub(crate) events: Watched<Event>,
    pub(crate) reminders: Watched<Reminder>,
    /// Which of them each day has (`Toki::on`).
    by_day: RefCell<ByDay>,
    /// The days whose events are here.
    pub(crate) read: Option<(Day, Day)>,
    /// For a script: refused as a person refuses.
    denied: bool,
    /// A read is under way, and what was asked for since: the events
    /// alone, or everything.
    reading: bool,
    again: Option<bool>,
    /// A page is turned to what was written, whose own reading comes after and
    /// takes the days it is on along (`shown.rs`).
    pub(crate) reads_held: bool,

    // -- what is shown
    pub(crate) today: Day,
    /// The first of the month shown.
    pub(crate) month: Day,
    pub(crate) chosen: Day,
    pub(crate) squares: Vec<Square>,
    pub(crate) tab: &'static str,
    /// When the month last changed, and which way; when the day did, and
    /// the square it came from.
    pub(crate) month_at: Option<(Instant, f32)>,
    pub(crate) day_at: Option<Instant>,
    /// The day's list in the card, a moment behind the day chosen.
    pub(crate) list_day: crate::card::DayList,
    pub(crate) plate_from: Option<usize>,
    /// The row whose details are open in a window beside the card, where
    /// each row was last drawn, and the row whose details a press under way
    /// has just put away.
    pub(crate) detail: Option<Opened>,
    pub(crate) places: crate::widgets::Places,
    pub(crate) pressed: Option<String>,
    /// What a press ticked or unticked, until the system has it.
    pub(crate) flips: HashMap<String, bool>,
    /// The reminders the system is being told of: what a press did to them
    /// stands over a read that comes meanwhile.
    telling: Vec<String>,
    pub(crate) left: HashMap<String, Left>,
    /// Events that have left the day chosen, for the moment their rows go.
    pub(crate) left_events: HashMap<String, (Event, Instant)>,
    pub(crate) came_in: HashMap<String, Instant>,
    /// What was written to take back, the last last, and what was taken
    /// back; a write under way, and the draft of what it puts away.
    pub(crate) undo: Vec<crate::edit::Op>,
    pub(crate) redo: Vec<crate::edit::Op>,
    pub(crate) writing: bool,
    pub(crate) gone_draft: Option<crate::edit::Draft>,
    /// Made on made-up days, for their names.
    pub(crate) made: usize,
    /// What a menu of the calendar's is on.
    pub(crate) menu_on: Option<crate::edit::MenuOn>,
    /// Where a row's menu was asked, or something was let go, for a question
    /// that follows.
    pub(crate) menu_at: Point<Pixels>,
    /// The details are the editor: a press on the calendar leaves them.
    pub(crate) detail_editing: bool,
    /// The field the next editor opened from the details takes the
    /// keyboard in (`place`, `notes`), or its name.
    pub(crate) edit_focus: Option<&'static str>,
    /// The top the next editor opens with, the details' it takes the place
    /// of.
    pub(crate) edit_top: Option<f32>,
    /// What each window has begun and not saved (`begun.rs`), whether a change
    /// to it waits to be written down, and what the editor about to open comes
    /// back with.
    pub(crate) begun: crate::begun::Kept,
    pub(crate) begun_waits: Option<(Instant, Instant)>,
    pub(crate) reviving: Option<crate::begun::Begun>,
    /// The hand was last in the main window: what a key does shows there.
    pub(crate) near_main: bool,
    /// The write under way is shown once it is done, in the main window
    /// (`true`) or on the card, and what the editor held, for one that fails.
    pub(crate) show_next: Option<bool>,
    pub(crate) saving: Option<(bool, crate::begun::Begun)>,
    /// The thing just written, brought back or found, marked for a moment
    /// (`shown.rs`), and one to be shown once the system has been read.
    pub(crate) marked: Option<crate::shown::Marked>,
    pub(crate) shown_after: Option<(String, bool)>,
    pub(crate) reveal: Option<crate::shown::Reveal>,
    /// The main window (`shell.rs`).
    pub(crate) main: crate::shell::Main,
    /// The place in the main window the details or the editor about to
    /// open hang beside, where a key alone would find the card's row; and
    /// the place a menu of the main window's was opened on.
    pub(crate) main_anchor: Option<String>,
    pub(crate) menu_place: Option<String>,
    pub(crate) notice: Option<(SharedString, Cell<Said>)>,
    /// The notice says what was done, not what went wrong.
    pub(crate) notice_quiet: bool,
    /// The wheel, by which the months are turned.
    pub(crate) turns: crate::scroll::Turns,

    // -- the calendar's window
    pub(crate) window: Option<WindowHandle<Root>>,
    pub(crate) going: bool,
    pub(crate) fade: Fade,
    pub(crate) shut: Option<Instant>,
    /// The card's top left on the screens, its arrow from there, and the
    /// most it may grow to there.
    pub(crate) card_at: (f32, f32),
    pub(crate) arrow_x: f32,
    pub(crate) room: f32,
    /// How tall the card is and the month's weeks are, whether the list is
    /// longer than its room, and the height the window was last given.
    pub(crate) tall: Grow,
    pub(crate) weeks_h: Grow,
    pub(crate) over: bool,
    /// How wide the column of times is in the list drawn now.
    pub(crate) when_w: f32,
    pub(crate) window_h: Cell<f32>,
    /// What is under the card: none yet, and then what the system gave.
    pub(crate) backing: Option<Rc<Option<crate::sys::Backing>>>,
    /// Open to show a setting as it is moved (`show_look`), and since when
    /// it was last moved.
    pub(crate) looking: bool,
    pub(crate) looking_waits: bool,
    pub(crate) looked: Instant,
    /// What the calendar is set in (`fonts::card_font`).
    pub(crate) font: Font,
    pub(crate) pinned: bool,
    pub(crate) alpha_set: Cell<Option<f32>>,
    /// The system's question was asked from the calendar, which comes back
    /// once it is answered.
    pub(crate) come_back: bool,
    pub(crate) focus: FocusHandle,
    pub(crate) scrollers: Rc<Scrollers>,
    pub(crate) settings_scrollers: Rc<Scrollers>,
    pub(crate) month_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) day_scroll: ScrollHandle,
    pub(crate) list_scroll: ScrollHandle,
    /// How tall each thing that folds is, and each list, as last drawn.
    pub(crate) heights: Rc<RefCell<HashMap<String, f32>>>,

    // -- the settings' window
    pub(crate) settings: Option<AnyWindowHandle>,
    pub(crate) ground: Cell<Option<Hsla>>,
    pub(crate) settings_section: &'static str,
    pub(crate) settings_scroll: ScrollHandle,
    pub(crate) settings_focus: Option<FocusHandle>,
    pub(crate) faces: crate::faces::Faces,
    /// The weather's city, looked for in Calendar (`cities.rs`).
    pub(crate) cities: crate::cities::Cities,
    pub(crate) lang_at: Option<Instant>,
    pub(crate) at_login: bool,
    pub(crate) login_said: Option<String>,
    pub(crate) login_said_at: Cell<Said>,
    /// The name's field in General, while the settings are open.
    pub(crate) name_input: Option<Entity<gpui_component::input::InputState>>,
    /// The person, as the studio keeps them for every app (`avatar.rs`).
    pub(crate) you: toki_core::you::You,
    /// What the system handed over and is not shown yet (`arrive.rs`), what
    /// the card opening now is for, and whether one is being looked up.
    pub(crate) arrived: std::collections::VecDeque<crate::arrive::Arrived>,
    pub(crate) arriving: Option<crate::arrive::Seed>,
    pub(crate) showing_arrived: bool,
    /// Why the picture chosen could not be used, for a while.
    pub(crate) avatar_said: Option<String>,
    pub(crate) avatar_said_at: Cell<Said>,
    pub(crate) update: UpdateRow,
}

/// What the Updates row says: the button's words, in its fixed width, and
/// the note beside the row's name (`settings_panel::line_noted`).
#[derive(Default)]
pub(crate) struct UpdateRow {
    pub checking: bool,
    /// When GitHub was last asked, so one out of reach is not asked again at
    /// every opening.
    pub asked: Option<Instant>,
    pub found: Option<String>,
    /// An update is being fetched and put in place, from the press to the
    /// quit.
    pub installing: bool,
    /// While the download runs: how far, from 0 to 100; none once it is
    /// being put in place.
    pub progress: Option<u32>,
    /// How the last check the person asked for, or the last install,
    /// ended, until the next.
    pub outcome: Option<Outcome>,
    /// Where the note beside "Updates" is in its time
    /// (`settings_panel::passing`); `New` again at each new answer.
    pub said: Cell<Said>,
}

/// How a check or an install ended, for the note beside the row's name;
/// a check's reason is in the note's tooltip.
#[derive(Clone)]
pub(crate) enum Outcome {
    UpToDate,
    CheckFailed(String),
    InstallFailed(String),
}

/// How many zones chosen are kept, for the short lists' two besides the
/// one in use.
const RECENT_ZONES: usize = 3;

impl Toki {
    /// `probe` is a copy run by a script with a home of its own.
    pub fn new(probe: bool, cx: &mut Context<Self>) -> Self {
        let ui = crate::ui_state::UiState::load();
        // The calendar in the time zone chosen for it, from its first read.
        crate::sys::set_time_zone(Config::load().calendar.time_zone.as_deref());
        crate::sys::set_clock(&Config::load().calendar.clock);
        // For a script, made-up days in the system's place.
        let made_up = std::env::var("TOKI_GO").is_ok_and(|g| g.split(';').any(|s| s == "sample"));
        let store = (crate::sys::bundled() && !made_up).then(|| {
            let (tx, mut rx) = futures::channel::mpsc::unbounded::<()>();
            cx.spawn(async move |this, cx| {
                use futures::StreamExt as _;
                while rx.next().await.is_some() {
                    cx.background_executor().timer(SETTLE).await;
                    while rx.try_recv().is_ok() {}
                    let gone = this.update(cx, |this: &mut Self, cx| {
                        // Read for every window that shows it; shut, it is
                        // read as it opens.
                        if this.is_open() || this.settings.is_some() || this.main.window.is_some() {
                            this.read(true, cx);
                        }
                    });
                    if gone.is_err() {
                        break;
                    }
                }
            })
            .detach();
            Store::new(move || {
                let _ = tx.unbounded_send(());
            })
        });
        // A new day, or another time zone: told by the system as it comes.
        let (day_tx, mut new_day) = futures::channel::mpsc::unbounded::<()>();
        crate::sys::on_day_changed(move || {
            let _ = day_tx.unbounded_send(());
        });
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while new_day.next().await.is_some() {
                if this.update(cx, |this: &mut Self, cx| this.day_changed(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        // A link no app takes: found away from the window's thread.
        let (unopened_tx, mut unopened) = futures::channel::mpsc::unbounded::<String>();
        crate::sys::on_unopened(move |what| {
            let _ = unopened_tx.unbounded_send(what);
        });
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(what) = unopened.next().await {
                let told = this.update(cx, |this: &mut Self, cx| {
                    this.say(tf("No app on this computer opens {what}", &[("what", &what)]));
                    cx.notify();
                });
                if told.is_err() {
                    break;
                }
            }
        })
        .detach();
        // What the windows remember, not written: said as a setting is.
        let (unkept_tx, mut unkept) = futures::channel::mpsc::unbounded::<std::io::Error>();
        crate::ui_state::on_unkept(move |why| {
            let _ = unkept_tx.unbounded_send(why);
        });
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while let Some(why) = unkept.next().await {
                let told = this.update(cx, |this: &mut Self, cx| {
                    this.kept(Err(why));
                    cx.notify();
                });
                if told.is_err() {
                    break;
                }
            }
        })
        .detach();
        // A move to another desktop, heard once it is done.
        let (moved_tx, mut moved) = futures::channel::mpsc::unbounded::<()>();
        crate::sys::on_desktop_moved(move || {
            let _ = moved_tx.unbounded_send(());
        });
        cx.spawn(async move |this, cx| {
            use futures::StreamExt as _;
            while moved.next().await.is_some() {
                if this.update(cx, |this: &mut Self, cx| this.desktop_moved(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        let allowed = |kind| if store.is_some() { access(kind) } else { Access::Refused };
        let today = crate::sys::moment(crate::sys::now()).day;
        let mut toki = Self {
            cfg: Config::load(),
            motion: Motion::default(),
            menus: Menus::default(),
            anchors: Default::default(),
            events_access: allowed(Kind::Events),
            reminders_access: allowed(Kind::Reminders),
            store,
            calendars: Vec::new(),
            lists: Vec::new(),
            accounts: Default::default(),
            events: Watched::default(),
            reminders: Watched::default(),
            by_day: RefCell::default(),
            read: None,
            denied: false,
            reading: false,
            again: None,
            reads_held: false,
            today,
            month: month_from(today, 0),
            chosen: today,
            squares: Vec::new(),
            tab: "calendar",
            month_at: None,
            day_at: None,
            list_day: crate::card::DayList::new(today),
            plate_from: None,
            detail: None,
            places: Rc::default(),
            pressed: None,
            flips: HashMap::new(),
            telling: Vec::new(),
            left: HashMap::new(),
            left_events: HashMap::new(),
            came_in: HashMap::new(),
            defaults: (None, None),
            undo: Vec::new(),
            redo: Vec::new(),
            writing: false,
            gone_draft: None,
            made: 0,
            menu_on: None,
            menu_at: Point::default(),
            detail_editing: false,
            edit_focus: None,
            edit_top: None,
            begun: crate::begun::Kept::load(&ui, Config::load().app.menu_bar),
            begun_waits: None,
            reviving: None,
            near_main: false,
            show_next: None,
            saving: None,
            marked: None,
            shown_after: None,
            reveal: None,
            main: crate::shell::Main::new(today, cx),
            main_anchor: None,
            menu_place: None,
            notice: None,
            notice_quiet: false,
            turns: Default::default(),
            window: None,
            going: false,
            fade: Fade::default(),
            shut: None,
            card_at: (0., 0.),
            arrow_x: 0.,
            room: 0.,
            tall: Grow::default(),
            weeks_h: Grow::default(),
            over: false,
            when_w: 0.,
            window_h: Cell::new(0.),
            backing: None,
            looking: false,
            looking_waits: false,
            looked: Instant::now(),
            font: font(""),
            pinned: ui.pinned,
            alpha_set: Cell::new(None),
            come_back: false,
            focus: cx.focus_handle(),
            scrollers: Rc::default(),
            settings_scrollers: Rc::default(),
            month_bounds: Rc::default(),
            day_scroll: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            heights: Rc::default(),
            settings: None,
            ground: Cell::new(None),
            settings_section: crate::settings::SECTIONS[0].0,
            settings_scroll: ScrollHandle::new(),
            settings_focus: None,
            faces: Default::default(),
            cities: Default::default(),
            lang_at: None,
            at_login: false,
            login_said: None,
            login_said_at: Default::default(),
            name_input: None,
            you: toki_core::you::read(),
            arrived: Default::default(),
            arriving: None,
            showing_arrived: false,
            avatar_said: None,
            avatar_said_at: Default::default(),
            update: UpdateRow::default(),
        };
        toki.adopt_you();
        toki.you = toki_core::you::read();
        toki.set_font(cx);
        toki.fetch_chosen(cx);
        toki.arrange();
        toki.ask_at_login(cx);
        if !probe {
            toki.check_updates_daily(cx);
        }
        toki
    }

    // -- reading the system's calendar ---------------------------------------------------

    /// The events round the month shown read again, and with `all` the
    /// calendars, the lists and the reminders too. One read at a time: what
    /// is asked for during one is read after it.
    pub(crate) fn read(&mut self, all: bool, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone().filter(|_| !self.reads_held) else { return };
        if self.reading {
            self.again = Some(all || self.again == Some(true));
            return;
        }
        self.reading = true;
        // The months beside it too, so one step has its days at once; and
        // the main window's, which goes its own way.
        let (mut low, mut high) = if self.main.window.is_some() { (self.month.min(month_from(self.main.day, 0)), self.month.max(month_from(self.main.day, 0))) } else { (self.month, self.month) };
        // The year's page shows the whole of its year.
        if self.main.window.is_some() && self.main.view == "year" {
            let y = self.main.day.year;
            (low, high) = (low.min(Day::new(y, 1, 1)), high.max(Day::new(y, 12, 1)));
        }
        let (from, to) = (month_from(low, -1).plus(-7), month_from(high, 2).plus(14));
        let (start, end) = (crate::sys::begins(from), crate::sys::begins(to));
        self.events_access = access(Kind::Events);
        self.reminders_access = access(Kind::Reminders);
        let (events, reminders) = (self.events_access == Access::Given, self.reminders_access == Access::Given);
        let (no_calendars, no_lists) = (self.cfg.calendar.hidden_calendars.clone(), self.cfg.calendar.hidden_lists.clone());
        let found = store.ask(move |s| {
            let happens = if events { s.events(start, end, &no_calendars) } else { Vec::new() };
            let rest = all.then(|| {
                let calendars = if events { s.sources(Kind::Events) } else { Vec::new() };
                let lists = if reminders { s.sources(Kind::Reminders) } else { Vec::new() };
                let accounts = (if events { s.accounts(Kind::Events) } else { Vec::new() }, if reminders { s.accounts(Kind::Reminders) } else { Vec::new() });
                (calendars, lists, if reminders { s.reminders(&no_lists) } else { Vec::new() }, s.defaults(), accounts)
            });
            (happens, rest)
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = false;
                if let Ok((events, rest)) = found {
                    let before = std::mem::replace(&mut *this.events, events);
                    this.fold_events(&before, cx);
                    this.read = Some((from, to));
                    if let Some((calendars, lists, reminders, defaults, accounts)) = rest {
                        (this.calendars, this.lists, this.defaults, this.accounts) = (calendars, lists, defaults, accounts);
                        this.put_in_order();
                        this.take_reminders(reminders, cx);
                    }
                    this.arrange();
                    this.show_arrived(cx);
                    cx.notify();
                }
                if let Some(all) = this.again.take() {
                    this.read(all, cx);
                }
            });
        })
        .detach();
    }

    /// The reminders as the system has them now. One that is no longer
    /// open goes from the list over a moment, and a new one comes.
    pub(crate) fn take_reminders(&mut self, now: Vec<Reminder>, cx: &mut Context<Self>) {
        let keys = |all: &[Reminder]| all.iter().filter(|r| !r.done).map(row_key).collect::<HashSet<_>>();
        let (were, are) = (keys(&self.reminders), keys(&now));
        if self.is_open() && !self.reminders.is_empty() {
            let at = Instant::now();
            for r in self.reminders.iter().filter(|r| !r.done && !are.contains(&row_key(r))) {
                let ticked = self.flips.get(&r.id).copied().unwrap_or(false);
                self.left.insert(row_key(r), Left { reminder: r.clone(), ticked, at });
            }
            self.came_in.extend(are.difference(&were).map(|k| (k.clone(), at)));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
                let _ = this.update(cx, |this, cx| {
                    this.left.retain(|_, l| l.at.elapsed() < FOLD_ANIM);
                    this.came_in.retain(|_, at| at.elapsed() < FOLD_ANIM);
                    cx.notify();
                });
            })
            .detach();
        }
        *self.reminders = now;
        self.flips.retain(|id, _| self.telling.contains(id));
        self.show_after(cx);
    }

    /// The events of the day chosen as they are now, against `before`: one
    /// gone shrinks away where it stood, and a new one grows in.
    pub(crate) fn fold_events(&mut self, before: &[Event], cx: &mut Context<Self>) {
        if !self.is_open() || before.is_empty() {
            return;
        }
        let day = self.chosen;
        let keys = |all: &[Event]| all.iter().filter(|e| e.is_on(day)).map(event_key).collect::<HashSet<_>>();
        let (were, are) = (keys(before), keys(&self.events));
        if were == are {
            return;
        }
        let at = Instant::now();
        for e in before.iter().filter(|e| e.is_on(day) && !are.contains(&event_key(e))) {
            self.left_events.insert(event_key(e), (e.clone(), at));
        }
        self.came_in.extend(are.difference(&were).map(|k| (k.clone(), at)));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
            let _ = this.update(cx, |this, cx| {
                this.left_events.retain(|_, (_, at)| at.elapsed() < FOLD_ANIM);
                this.came_in.retain(|_, at| at.elapsed() < FOLD_ANIM);
                cx.notify();
            });
        })
        .detach();
    }

    /// What is on a day, in the order it is shown (`agenda::on_day`).
    pub(crate) fn on(&self, day: Day) -> Vec<toki_core::agenda::Item<'_>> {
        self.by_day.borrow_mut().on(&self.events, &self.reminders, day)
    }

    /// The events of more than a day that touch the days from one to
    /// another.
    pub(crate) fn several(&self, first: Day, last: Day) -> Vec<&Event> {
        self.by_day.borrow_mut().several(&self.events, &self.reminders, first, last)
    }

    /// The month's squares made again, from the days and what they hold.
    /// Where the sun is on each day is worked out here, once a change, and
    /// never as a frame is drawn.
    pub(crate) fn arrange(&mut self) {
        self.main.mini_dots = None;
        self.main.year_dots = None;
        self.main.year_sums = None;
        let second = self.second();
        let colors: HashMap<&str, Hsla> = self.calendars.iter().chain(&self.lists).map(|s| (s.id.as_str(), color(s))).collect();
        self.squares = grid(self.month, self.week_start())
            .into_iter()
            .map(|day| {
                let mut from: Vec<&str> = Vec::new();
                for item in self.on(day) {
                    if !from.contains(&item.source()) && from.len() < 3 {
                        from.push(item.source());
                    }
                }
                let under = crate::second::short(second, day).map(|(w, _)| w);
                Square { day, under: under.map(Into::into), dots: from.into_iter().map(|id| colors.get(id).copied().unwrap_or(gpui::hsla(0., 0., 0.5, 1.))).collect() }
            })
            .collect();
    }

    /// How much shows through the calendar, from 0 to 1.
    pub(crate) fn glass(&self) -> f32 {
        f32::from(self.cfg.app.glass.min(100)) / 100.
    }

    /// The calendar's font from the settings.
    pub(crate) fn set_font(&mut self, cx: &App) {
        self.forget_rows();
        self.font = crate::fonts::set_card(&self.cfg.font, &gpui_component::Theme::global(cx).font_family);
    }

    /// Whether there is a calendar of the system's to ask: not in a bare
    /// executable, whose refusal is no person's.
    pub(crate) fn asks(&self) -> bool {
        self.store.is_some() || self.denied
    }

    pub(crate) fn source(&self, id: &str) -> Option<&Source> {
        self.calendars.iter().chain(&self.lists).find(|s| s.id == id)
    }

    /// Whether the lunar dates are shown: as the person said, else for one
    /// whose system has Chinese among its languages.
    /// The second calendar, where it is shown.
    pub(crate) fn second(&self) -> Option<crate::second::Second> {
        self.lunar().then(|| crate::second::Second::of(self.cfg.calendar.second.as_deref().unwrap_or("chinese")))
    }

    /// Whether a second calendar is shown: until the person says, for one
    /// who reads Chinese.
    pub(crate) fn lunar(&self) -> bool {
        self.cfg.calendar.lunar.unwrap_or_else(|| crate::i18n::lang().starts_with("zh") || crate::sys::system_languages().iter().any(|l| l.starts_with("zh")))
    }

    /// The day a week starts on, 0 for Sunday.
    pub(crate) fn week_start(&self) -> u8 {
        match self.cfg.calendar.week_start.as_str() {
            "sunday" => 0,
            "monday" => 1,
            _ => crate::sys::first_weekday(),
        }
    }

    /// The system's question for a kind of thing, or where it was already
    /// answered with a no, System Settings, where it is changed.
    pub(crate) fn allow(&mut self, kind: Kind, from_card: bool, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else { return };
        if access(kind) == Access::Refused {
            crate::sys::open(match kind {
                Kind::Events => "x-apple.systempreferences:com.apple.preference.security?Privacy_Calendars",
                Kind::Reminders => "x-apple.systempreferences:com.apple.preference.security?Privacy_Reminders",
            });
            return;
        }
        self.come_back = from_card;
        let asked = store.request(kind);
        cx.spawn(async move |this, cx| {
            let _ = asked.await;
            let _ = this.update(cx, |this, cx| {
                this.read(true, cx);
                if std::mem::take(&mut this.come_back) {
                    this.open(cx);
                } else if this.settings.is_some() {
                    this.open_settings(None, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    // -- the day and the month ------------------------------------------------------------

    /// The alert a new event begins with, however it is made.
    pub(crate) fn first_alerts(&self) -> toki_core::edit::FirstAlerts {
        toki_core::edit::FirstAlerts { timed: self.cfg.calendar.alert, all_day: self.cfg.calendar.all_day_alert }
    }

    /// The clock times are on, chosen in the settings.
    pub(crate) fn choose_clock(&mut self, clock: &str, cx: &mut Context<Self>) {
        crate::sys::set_clock(clock);
        self.edit(|c| c.calendar.clock = clock.to_string(), false, cx);
        self.clock_changed(cx);
    }

    /// Times are on another clock from here on: every window draws them
    /// again, and an editor's fields are written again on it.
    fn clock_changed(&mut self, cx: &mut Context<Self>) {
        if let Some(d) = &self.detail {
            d.show_times(cx);
        }
        cx.refresh_windows();
    }

    /// The system said the day, the time zone or its settings changed: today
    /// moves on, what the windows open show is read again in the new hours, and
    /// the times go by the clock the Mac has now.
    pub(crate) fn day_changed(&mut self, cx: &mut Context<Self>) {
        if std::env::var_os("TOKI_GO").is_some() {
            eprintln!("toki: told the day changed");
        }
        crate::sys::read_time_zone();
        let on_24 = crate::sys::on_24();
        crate::sys::forget_dates();
        if on_24 != crate::sys::on_24() {
            self.clock_changed(cx);
        }
        self.mind_the_day(cx);
        if self.is_open() || self.main.window.is_some() {
            self.read(true, cx);
        }
        cx.notify();
    }

    /// The calendar shown and written in another time zone, or the Mac's own.
    pub(crate) fn set_zone(&mut self, name: Option<String>, cx: &mut Context<Self>) {
        crate::sys::set_time_zone(name.as_deref());
        if let Some(z) = name.clone() {
            self.remember_zone(z, cx);
        }
        self.edit(move |c| c.calendar.time_zone = name.clone(), false, cx);
        self.weather_moved();
        // Which reads the calendar again, in the new zone's days.
        self.day_changed(cx);
    }

    /// A zone chosen, first among those the short lists offer.
    pub(crate) fn remember_zone(&mut self, zone: String, cx: &mut Context<Self>) {
        let mut recent = self.cfg.calendar.recent_zones.clone();
        recent.retain(|z| *z != zone);
        recent.insert(0, zone);
        recent.truncate(RECENT_ZONES);
        self.edit(move |c| c.calendar.recent_zones = recent.clone(), false, cx);
    }

    /// Today as the clock has it. A chosen today goes along to the new day.
    pub(crate) fn mind_the_day(&mut self, cx: &mut Context<Self>) {
        let today = crate::sys::moment(crate::sys::now()).day;
        if std::env::var_os("TOKI_GO").is_none() && today != self.today {
            let (along, main_along) = (self.chosen == self.today, self.main.day == self.today);
            self.today = today;
            if along {
                self.go_today(cx);
            }
            if main_along {
                self.main.day = today;
            }
            cx.notify();
        }
    }

    /// The month so many on from the one shown.
    pub(crate) fn step_month(&mut self, months: i32, cx: &mut Context<Self>) {
        self.show_month(month_from(self.month, months), cx);
    }

    fn show_month(&mut self, month: Day, cx: &mut Context<Self>) {
        // The lunar calendar's tables and the system's clock both hold here.
        if month == self.month || !(1901..2100).contains(&month.year) {
            return;
        }
        self.month_at = Some((Instant::now(), if month > self.month { 1. } else { -1. }));
        self.month = month;
        self.plate_from = None;
        self.arrange();
        self.close_detail(cx);
        if let [first, .., last] = &self.squares[..] {
            if self.read.is_none_or(|(from, to)| first.day < from || last.day >= to) {
                self.read(false, cx);
            }
        }
        cx.notify();
    }

    /// A day chosen, its month left as it is.
    pub(crate) fn choose(&mut self, day: Day, cx: &mut Context<Self>) {
        if day != self.chosen {
            self.plate_from = self.squares.iter().position(|s| s.day == self.chosen);
            self.chosen = day;
            self.day_at = Some(Instant::now());
            self.close_detail(cx);
            self.day_scroll.set_offset(point(px(0.), px(0.)));
        }
        cx.notify();
    }

    /// The day so many on from the one chosen, its month shown when it is
    /// another.
    pub(crate) fn step_day(&mut self, days: i32, cx: &mut Context<Self>) {
        let day = self.chosen.plus(days);
        self.choose(day, cx);
        self.show_month(month_from(day, 0), cx);
    }

    pub(crate) fn is_reading(&self) -> bool {
        self.reading
    }

    pub(crate) fn go_today(&mut self, cx: &mut Context<Self>) {
        self.choose(self.today, cx);
        self.show_month(month_from(self.today, 0), cx);
    }

    // -- ticking --------------------------------------------------------------------------

    /// A reminder ticked off, or its tick taken back.
    pub(crate) fn tick(&mut self, id: String, done: bool, cx: &mut Context<Self>) {
        self.redo.clear();
        self.undo.push(crate::edit::Op::Tick(id.clone(), done));
        self.complete(id, done, cx);
    }

    pub(crate) fn complete(&mut self, id: String, done: bool, cx: &mut Context<Self>) {
        self.flips.insert(id.clone(), done);
        self.telling.push(id.clone());
        cx.notify();
        let asked = self.store.clone().map(|s| {
            let id = id.clone();
            s.ask(move |held| held.complete(&id, done))
        });
        cx.spawn(async move |this, cx| {
            let seen = cx.background_executor().timer(TICK_SEEN);
            let Some(asked) = asked else {
                // Made-up days: the reminder here is the only one.
                seen.await;
                let _ = this.update(cx, |this, cx| {
                    this.told(&id);
                    let mut now = this.reminders.clone();
                    now.iter_mut().filter(|r| r.id == id).for_each(|r| (r.done, r.done_at) = (done, done.then(crate::sys::now)));
                    this.take_reminders(now, cx);
                    cx.notify();
                });
                return;
            };
            let said = asked.await;
            seen.await;
            let _ = this.update(cx, |this, cx| {
                this.told(&id);
                if let Ok(Err(why)) = said {
                    this.flips.remove(&id);
                    this.undo.retain(|op| !matches!(op, crate::edit::Op::Tick(i, _) if *i == id));
                    this.redo.retain(|op| !matches!(op, crate::edit::Op::Tick(i, _) if *i == id));
                    this.say(tf("The reminder could not be changed: {why}", &[("why", &why)]));
                    cx.notify();
                }
                this.read(true, cx);
            });
        })
        .detach();
    }

    fn told(&mut self, id: &str) {
        if let Some(at) = self.telling.iter().position(|t| t == id) {
            self.telling.remove(at);
        }
    }

    // -- the settings ------------------------------------------------------------------------

    /// A change to what the calendar shows, written to the config.
    /// The calendars and lists in the person's order, as the system's
    /// Calendar groups them (`toki_core::agenda::in_order`).
    pub(crate) fn put_in_order(&mut self) {
        toki_core::agenda::in_order(&mut self.calendars, &self.cfg.calendar.order);
        toki_core::agenda::in_order(&mut self.lists, &self.cfg.calendar.order);
    }

    /// A calendar or a list dropped above or under another of its
    /// account: it goes there, and the order is kept.
    pub(crate) fn move_source(&mut self, events: bool, id: &str, onto: &str, before: bool, cx: &mut Context<Self>) {
        let all = if events { &mut self.calendars } else { &mut self.lists };
        let (Some(from), Some(to)) = (all.iter().position(|s| s.id == id), all.iter().position(|s| s.id == onto)) else { return };
        if from == to || all[from].account != all[to].account {
            return;
        }
        let moved = all.remove(from);
        let Some(to) = all.iter().position(|s| s.id == onto) else { return };
        all.insert(if before { to } else { to + 1 }, moved);
        let order: Vec<String> = self.calendars.iter().chain(self.lists.iter()).map(|s| s.id.clone()).collect();
        self.edit(move |c| c.calendar.order = order.clone(), false, cx);
    }

    pub(crate) fn edit(&mut self, change: impl Fn(&mut Config), read: bool, cx: &mut Context<Self>) {
        change(&mut self.cfg);
        let done = Config::edit(|c| change(c));
        self.kept(done);
        self.arrange();
        if read {
            self.read(true, cx);
        }
        cx.notify();
    }

    /// Whether something the person chose was written down: what was not is
    /// said, since it holds only until Toki quits.
    pub(crate) fn kept(&mut self, done: std::io::Result<()>) {
        if let Err(why) = done {
            self.say(tf("The setting could not be saved: {why}", &[("why", &why)]));
        }
    }

    /// What went wrong, over the foot of the window in front for a while.
    pub(crate) fn say(&mut self, words: impl Into<SharedString>) {
        self.notice_quiet = false;
        self.notice = Some((words.into(), Cell::default()));
    }

    /// What was done, said the same way in the quiet ink.
    pub(crate) fn say_quietly(&mut self, words: impl Into<SharedString>) {
        self.notice_quiet = true;
        self.notice = Some((words.into(), Cell::default()));
    }

    /// What was said as done has been taken back: it goes as it would have.
    pub(crate) fn unsay(&mut self) {
        if let Some((_, said)) = self.notice.as_ref().filter(|_| self.notice_quiet) {
            said.set(Said::Since(Instant::now() - settings_panel::NOTE_FOR));
        }
    }

    /// The number of the week that begins on a day, as the system's calendar
    /// counts them.
    pub(crate) fn week_number(&self, first: Day) -> u8 {
        first.week(self.week_start(), crate::sys::least_days())
    }

    pub(crate) fn set_launch_at_login(&mut self, on: bool, cx: &mut Context<Self>) {
        // The switch goes at once, and back where the system refuses.
        self.at_login = on;
        cx.notify();
        let done = cx.background_spawn(async move { (crate::sys::set_launch_at_login(on).err(), crate::sys::launches_at_login()) });
        cx.spawn(async move |this, cx| {
            let (refused, at_login) = done.await;
            let _ = this.update(cx, |this, cx| {
                (this.login_said, this.at_login) = (refused, at_login);
                this.login_said_at.set(Said::New);
                cx.notify();
            });
        })
        .detach();
    }

    /// Whether Toki opens at login, asked away from the window's thread: the
    /// system takes 20 ms to say.
    pub(crate) fn ask_at_login(&self, cx: &mut Context<Self>) {
        let said = cx.background_spawn(async { crate::sys::launches_at_login() });
        cx.spawn(async move |this, cx| {
            let on = said.await;
            let _ = this.update(cx, |this, cx| {
                if std::mem::replace(&mut this.at_login, on) != on {
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The menu bar item's menu, in the language in use.
    pub(crate) fn name_menu(&self) {
        use crate::sys::ItemLine;
        // A newer version that waits is said here: the calendar has no
        // button of its own for the settings.
        let update = match &self.update.found {
            Some(v) => tf("Update to {version}", &[("version", v)]),
            None => t("Check for Updates…").to_string(),
        };
        const COMMAND: u64 = 1 << 20;
        let item = |key: &str, title: &str, icon: &str, char: &str| ItemLine::Item { key: key.into(), title: t(title).into(), icon: crate::assets::bytes(icon), keys: (char.into(), if char.is_empty() { 0 } else { COMMAND }) };
        crate::sys::set_menu_bar_lines(vec![
            item("open", crate::i18n::phrase("Open Toki"), "icons/app-window.svg", ""),
            ItemLine::Gap,
            item("new-event", crate::i18n::phrase("New Event"), "icons/calendar-plus.svg", ""),
            item("new-reminder", crate::i18n::phrase("New Reminder"), "icons/circle-plus.svg", ""),
            ItemLine::Gap,
            item("settings", crate::i18n::phrase("Settings…"), "icons/settings.svg", ","),
            ItemLine::Gap,
            ItemLine::Item { key: "update".into(), title: update, icon: crate::assets::bytes(if self.update.found.is_some() { "icons/download.svg" } else { "icons/refresh.svg" }), keys: (String::new(), 0) },
            item("about", crate::i18n::phrase("About Toki"), "icons/info.svg", ""),
            ItemLine::Gap,
            item("quit", crate::i18n::phrase("Quit Toki"), "icons/logout.svg", "q"),
        ]);
    }

    /// A line chosen from the menu bar item's menu.
    pub(crate) fn menu_pick(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "quit" => cx.quit(),
            "open" => self.go_to_main(cx),
            // The calendar, and once it is drawn, the editor beside today.
            "new-event" | "new-reminder" => {
                let reminder = key == "new-reminder";
                if !self.is_open() {
                    self.open(cx);
                }
                self.tab = if reminder { "reminders" } else { "calendar" };
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(Duration::from_millis(350)).await;
                    let _ = this.update(cx, |this, cx| {
                        let day = this.chosen;
                        this.begin_new(reminder, day, cx);
                    });
                })
                .detach();
            }
            "settings" => self.open_settings(None, cx),
            "about" => self.open_settings(Some("about"), cx),
            "update" => {
                self.open_settings(Some("about"), cx);
                if self.update.found.is_none() && !self.update.checking && !update::from_store() {
                    self.check_updates(true, cx);
                }
            }
            _ => {}
        }
    }

    /// The settings shown, on `section`, else on the first of them; open
    /// already, where they are.
    pub fn open_settings(&mut self, section: Option<&'static str>, cx: &mut Context<Self>) {
        self.read_you(cx);
        let section = section.or(self.settings.is_none().then_some(crate::settings::SECTIONS[0].0));
        if let Some(s) = section.filter(|s| *s != self.settings_section) {
            self.settings_section = s;
            self.settings_scroll.set_offset(point(px(0.), px(0.)));
        }
        // After this update: opening reads the model this call is inside.
        let weak = cx.entity().downgrade();
        cx.defer(move |cx| crate::settings::open(weak, cx));
        cx.notify();
    }

    /// The settings' window has closed: out of the Dock.
    pub fn settings_closed(&mut self, cx: &mut Context<Self>) {
        self.settings = None;
        self.settings_focus = None;
        self.name_input = None;
        self.settings_scroll.set_offset(point(px(0.), px(0.)));
        self.faces.shut();
        self.cities.shut();
        self.ground.set(None);
        if std::mem::take(&mut self.looking) {
            self.close(cx);
        }
        self.menus.close(cx);
    }

    /// The day's check for a newer version, at launch and each time the
    /// calendar opens: the app runs for weeks, and needs no clock for it.
    pub(crate) fn check_updates_daily(&self, cx: &mut Context<Self>) {
        if !self.cfg.app.check_updates || self.update.checking || self.update.installing || self.update.asked.is_some_and(|at| at.elapsed() < Duration::from_secs(3600)) || update::from_store() {
            return;
        }
        let state = update::UpdateState::load();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.);
        if now - state.last_check < 86_400. {
            if update::is_newer(&state.latest, update::current_version()) && self.update.found.as_ref() != Some(&state.latest) {
                let latest = state.latest.clone();
                cx.spawn(async move |this, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.update.found = Some(latest);
                        this.update.said.set(Said::New);
                        this.name_menu();
                        cx.notify();
                    });
                })
                .detach();
            }
            return;
        }
        cx.spawn(async move |this, cx| {
            let _ = this.update(cx, |this, cx| this.check_updates(false, cx));
        })
        .detach();
    }

    /// Ask for the newest version, off the main thread. What a check the
    /// person `asked` for found is said beside the row's name; the daily
    /// one says only that a version waits, or that GitHub could not be
    /// reached.
    pub(crate) fn check_updates(&mut self, asked: bool, cx: &mut Context<Self>) {
        self.update.checking = true;
        self.update.asked = Some(Instant::now());
        self.update.outcome = None;
        self.update.said.set(Said::New);
        cx.notify();
        let task = cx.background_executor().spawn(async { update::latest() });
        cx.spawn(async move |this, cx| {
            let found = task.await;
            let _ = this.update(cx, |this, cx| {
                this.update.checking = false;
                match found {
                    Ok(latest) => {
                        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.);
                        let _ = update::UpdateState { last_check: now, latest: latest.clone() }.save();
                        if update::is_newer(&latest, update::current_version()) {
                            this.update.found = Some(latest);
                        } else {
                            this.update.found = None;
                            this.update.outcome = asked.then_some(Outcome::UpToDate);
                        }
                    }
                    Err(e) => this.update.outcome = Some(Outcome::CheckFailed(tf("The check did not go through: {why}", &[("why", &e)]))),
                }
                this.update.said.set(Said::New);
                this.name_menu();
                cx.notify();
            });
        })
        .detach();
    }

    /// Fetch the newest version and put it in place, then quit: the new
    /// app opens once this one has gone.
    pub(crate) fn install_update(&mut self, cx: &mut Context<Self>) {
        let Some(version) = self.update.found.clone() else { return };
        self.update.installing = true;
        self.update.progress = Some(0);
        self.update.outcome = None;
        self.update.said.set(Said::New);
        cx.notify();
        // How far the download is, and none once it is being put in place.
        let (tx, rx) = std::sync::mpsc::channel::<Option<u32>>();
        let task = cx.background_executor().spawn(async move {
            let file = update::download(&version, &|done, total| {
                if let Some(total) = total.filter(|t| *t > 0) {
                    let _ = tx.send(Some((done * 100 / total) as u32));
                }
            })?;
            let _ = tx.send(None);
            update::install(&file)
        });
        cx.spawn(async move |this, cx| {
            let ticker = async {
                loop {
                    cx.background_executor().timer(Duration::from_millis(200)).await;
                    let p = rx.try_iter().last();
                    if this
                        .update(cx, |this, cx| {
                            if let Some(p) = p.filter(|p| *p != this.update.progress) {
                                this.update.progress = p;
                                cx.notify();
                            }
                        })
                        .is_err()
                    {
                        break;
                    }
                }
            };
            let done = first_of(task, ticker).await;
            let _ = this.update(cx, |this, cx| {
                this.update.installing = false;
                this.update.progress = None;
                match done {
                    Ok(()) => cx.quit(),
                    Err(e) => this.update.outcome = Some(Outcome::InstallFailed(tf("The update did not go through: {e}", &[("e", &e)]))),
                }
                this.update.said.set(Said::New);
                cx.notify();
            });
        })
        .detach();
    }

    // -- probes ------------------------------------------------------------------

    fn press(&mut self, at: &str, detail: bool, cx: &mut Context<Self>) {
        self.press_with(at, detail, MouseButton::Left, 1, cx);
    }

    /// The pointer brought to a place in the calendar and left there, in
    /// points from the card's top left: `hover=346,28`.
    /// The main window, when it is what a probe looks at (`TOKI_MAIN`): a
    /// press or the pointer goes to it, in points from its top left.
    fn probed_main(&self) -> Option<AnyWindowHandle> {
        self.main.window.filter(|_| std::env::var_os("TOKI_MAIN").is_some()).map(Into::into)
    }

    fn hover(&mut self, at: &str, cx: &mut Context<Self>) {
        use crate::bubble::{ARROW_H, SHADE};
        let n: Vec<f32> = at.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        let main = self.probed_main();
        let (Some(handle), [x, y]) = (self.settings.or(main).or(self.window.map(Into::into)), &n[..]) else { return };
        let (dx, dy) = if self.settings.is_some() || main.is_some() { (0., 0.) } else { (SHADE, ARROW_H) };
        let position = point(px(x + dx), px(y + dy));
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::default() }), cx));
        });
    }

    fn press_held(&mut self, at: &str, cx: &mut Context<Self>) {
        let n: Vec<f32> = at.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        let (Some(handle), [x, y, x2, y2]) = (self.probed_main().or(self.window.map(Into::into)), &n[..]) else { return };
        let (from, to) = (point(px(*x), px(*y)), point(px(*x2), px(*y2)));
        cx.spawn(async move |_, cx| {
            let modifiers = Modifiers::default();
            let button = MouseButton::Left;
            let mut events = vec![PlatformInput::MouseMove(MouseMoveEvent { position: from, pressed_button: None, modifiers }), PlatformInput::MouseDown(MouseDownEvent { button, position: from, modifiers, click_count: 1, first_mouse: false })];
            for k in 1..=6 {
                let t = k as f32 / 6.;
                events.push(PlatformInput::MouseMove(MouseMoveEvent { position: point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t), pressed_button: Some(button), modifiers }));
            }
            for e in events {
                let _ = handle.update(cx, |_, window, cx| window.dispatch_event(e, cx));
                cx.background_executor().timer(Duration::from_millis(40)).await;
            }
        })
        .detach();
    }

    fn press_with(&mut self, at: &str, detail: bool, button: MouseButton, click_count: usize, cx: &mut Context<Self>) {
        use crate::bubble::{ARROW_H, SHADE};
        let n: Vec<f32> = at.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        let beside = self.detail.as_ref().and_then(|d| d.window).filter(|_| detail).map(Into::into);
        let main = self.probed_main().filter(|_| !detail);
        let (Some(handle), [x, y, rest @ ..]) = (beside.or(self.settings).or(main).or(self.window.map(Into::into)), &n[..]) else { return };
        let (dx, dy) = if detail { (SHADE, SHADE) } else if self.settings.is_some() || main.is_some() { (0., 0.) } else { (SHADE, ARROW_H) };
        let place = |x: f32, y: f32| point(px(x + dx), px(y + dy));
        let (from, to) = (place(*x, *y), if let [x, y] = rest { place(*x, *y) } else { place(*x, *y) });
        let modifiers = Modifiers::default();
        cx.spawn(async move |_, cx| {
            let events = [
                PlatformInput::MouseMove(MouseMoveEvent { position: from, pressed_button: None, modifiers }),
                PlatformInput::MouseDown(MouseDownEvent { button, position: from, modifiers, click_count, first_mouse: false }),
                PlatformInput::MouseMove(MouseMoveEvent { position: to, pressed_button: Some(button), modifiers }),
                PlatformInput::MouseUp(MouseUpEvent { button, position: to, modifiers, click_count }),
            ];
            // A frame between each, as a hand leaves.
            for e in events {
                let _ = handle.update(cx, |_, window, cx| window.dispatch_event(e, cx));
                cx.background_executor().timer(Duration::from_millis(50)).await;
            }
        })
        .detach();
    }

    fn wheel_over(&mut self, at: &str, cx: &mut Context<Self>) {
        use crate::bubble::{ARROW_H, SHADE};
        let n: Vec<f32> = at.split(',').filter_map(|p| p.trim().parse().ok()).collect();
        let main = self.probed_main();
        let (Some(w), &[x, y, by]) = (main.or(self.window.map(AnyWindowHandle::from)), &n[..]) else { return };
        let position = if main.is_some() { point(px(x), px(y)) } else { point(px(x + SHADE), px(y + ARROW_H)) };
        cx.spawn(async move |_, cx| {
            for (n, touch_phase) in [(0., TouchPhase::Started), (0.5, TouchPhase::Moved), (0.5, TouchPhase::Moved), (0., TouchPhase::Ended)] {
                let delta = ScrollDelta::Pixels(point(px(0.), px(by * n)));
                let _ = w.update(cx, |_, window, cx| window.dispatch_event(PlatformInput::Scroll(ScrollEvent { position, delta, modifiers: Modifiers::default(), touch_phase, ..Default::default() }), cx));
                cx.background_executor().timer(Duration::from_millis(16)).await;
            }
        })
        .detach();
    }

    fn sweep(&mut self, moves: usize, beside: bool, cx: &mut Context<Self>) {
        // With `TOKI_MAIN` the pointer crosses the main window's calendar,
        // its sidebar and its panel; else it goes down the card's list; in
        // the details or the editor (`sweepdetail`), down them.
        let detail = self.detail.as_ref().and_then(|d| d.window).filter(|_| beside).map(AnyWindowHandle::from);
        let main = self.probed_main().filter(|_| detail.is_none());
        let Some(w) = detail.or(main).or(self.window.map(AnyWindowHandle::from)) else { return };
        cx.spawn(async move |_, cx| {
            let mut each = Vec::with_capacity(moves);
            for n in 0..moves {
                let position = if detail.is_some() { point(px(40. + ((n * 37) % 260) as f32), px(30. + ((n * 53) % 420) as f32)) } else if main.is_some() { point(px(40. + ((n * 37) % 1100) as f32), px(90. + ((n * 53) % 640) as f32)) } else { point(px(260.), px(420. + ((n * 7) % 240) as f32)) };
                let at = Instant::now();
                let _ = w.update(cx, |_, window, cx| {
                    window.dispatch_event(PlatformInput::MouseMove(MouseMoveEvent { position, pressed_button: None, modifiers: Modifiers::default() }), cx);
                    window.refresh();
                    window.draw(cx).clear(cx);
                });
                each.push(at.elapsed());
                cx.background_executor().timer(Duration::from_millis(8)).await;
            }
            each.sort();
            let ms = |d: Duration| d.as_secs_f32() * 1000.;
            let mean = each.iter().sum::<Duration>() / moves.max(1) as u32;
            eprintln!("toki: a frame {:.1} ms, the median {:.1}, the longest {:.1}", ms(mean), ms(each[each.len() / 2]), ms(each[each.len() - 1]));
        })
        .detach();
    }

    fn sweep_key(&mut self, keys: &str, times: usize, cx: &mut Context<Self>) {
        let Some(w) = self.probed_main().or(self.window.map(AnyWindowHandle::from)) else { return };
        let keys: Vec<Keystroke> = keys.split('+').filter_map(|k| Keystroke::parse(k).ok()).collect();
        cx.spawn(async move |_, cx| {
            let mut each = Vec::with_capacity(times);
            for n in 0..times {
                let Some(key) = keys.get(n % keys.len().max(1)).cloned() else { return };
                let at = Instant::now();
                let _ = w.update(cx, |_, window, cx| { window.dispatch_keystroke(key, cx); });
                let _ = w.update(cx, |_, window, cx| {
                    window.refresh();
                    window.draw(cx).clear(cx);
                });
                each.push(at.elapsed());
                cx.background_executor().timer(Duration::from_millis(8)).await;
            }
            each.sort();
            let ms = |d: Duration| d.as_secs_f32() * 1000.;
            eprintln!("toki: a key {:.2} ms, the median {:.2}, the longest {:.2}", ms(each.iter().sum::<Duration>() / times.max(1) as u32), ms(each[each.len() / 2]), ms(each[each.len() - 1]));
        })
        .detach();
    }

    fn stress(&mut self, times: usize, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            let steps = ["detail=0", "detail=1", "press=240,480", "month=1", "month=-1", "tab=reminders", "detail=2", "shutdetail", "tab=calendar", "day=1", "day=-1", "press=72,253", "glass=20", "wheel=180,200,-60", "glass=50", "tick=Call", "undo", "detail=3", "key=cmd-t", "key=escape", "reopen"];
            let mut n = 7usize;
            for _ in 0..times {
                // A walk through the steps that is the same every time.
                n = (n * 31 + 17) % 10_007;
                let _ = this.update(cx, |m, cx| m.go(steps[n % steps.len()], cx));
                cx.background_executor().timer(Duration::from_millis(12 + (n % 5) as u64 * 9)).await;
            }
            let _ = this.update(cx, |m, cx| m.go("shutdetail", cx));
            cx.background_executor().timer(Duration::from_millis(800)).await;
            cx.update(|cx| eprintln!("toki: {times} steps, {} windows open", cx.windows().len()));
        })
        .detach();
    }

    /// For a script: states drawn without the person's hands, by name
    /// (`docs/probing.md`).
    pub fn go(&mut self, steps: &str, cx: &mut Context<Self>) {
        for step in steps.split(';') {
            let (name, value) = step.split_once('=').unwrap_or((step, ""));
            match name {
                // `arrive=<path or address>`: as the system hands one over.
                "arrive" => self.arrive(vec![value.to_string()], cx),
                "sample" => {
                    crate::sample::fill(self);
                    self.arrange();
                }
                // What is hardest to draw, after `sample`.
                "hard" => {
                    crate::sample::hard(self);
                    self.arrange();
                }
                // Another day for today: `today=2026-02-17`.
                "today" => {
                    let parts: Vec<i32> = value.split('-').filter_map(|p| p.parse().ok()).collect();
                    if let [y, m, d] = parts[..] {
                        self.today = Day::new(y, m as u8, d as u8);
                        (self.chosen, self.month) = (self.today, month_from(self.today, 0));
                        self.arrange();
                    }
                }
                "month" => self.step_month(value.parse().unwrap_or(1), cx),
                "day" => self.step_day(value.parse().unwrap_or(1), cx),
                "reminders" => self.tab = "reminders",
                // The details of the row at this place, from 0; after `later`,
                // once the row has been drawn.
                "detail" => {
                    if let Some(key) = self.nth_row(value.parse().unwrap_or(0)) {
                        self.open_detail(key, cx);
                    }
                }
                // A press and its release in the calendar at this place, in
                // points from the card's top left, through the window's own
                // events: `press=300,470`. With a third and a fourth number
                // it is dragged there first.
                "press" => self.press(value, false, cx),
                "press2" => self.press_with(value, false, MouseButton::Left, 2, cx),
                // The same in a row's details, from that card's top left.
                "pressdetail" => self.press(value, true, cx),
                // The open details scrolled that far down.
                "scrolldetail" => {
                    if let Some(d) = &self.detail {
                        d.scroll_to(value.parse().unwrap_or(0.), cx);
                    }
                }
                // The same in the list a details' calendar drops, from that
                // list's top left.
                "presssources" => {
                    let n: Vec<f32> = value.split(',').filter_map(|p| p.trim().parse().ok()).collect();
                    if let (Some(handle), [x, y]) = (self.detail.as_ref().and_then(|d| d.sources_window(cx)), &n[..]) {
                        let at = point(px(x + 16.), px(y + 16.));
                        cx.spawn(async move |_, cx| {
                            let (modifiers, button) = (Modifiers::default(), MouseButton::Left);
                            for e in [
                                PlatformInput::MouseMove(MouseMoveEvent { position: at, pressed_button: None, modifiers }),
                                PlatformInput::MouseDown(MouseDownEvent { button, position: at, modifiers, click_count: 1, first_mouse: false }),
                                PlatformInput::MouseUp(MouseUpEvent { button, position: at, modifiers, click_count: 1 }),
                            ] {
                                let _ = handle.update(cx, |_, window, cx| window.dispatch_event(e, cx));
                                cx.background_executor().timer(Duration::from_millis(50)).await;
                            }
                        })
                        .detach();
                    }
                }
                // A press dragged there and held, for a picture of the drag.
                "hold" => self.press_held(value, cx),
                // The same with the right button: `rightpress=300,470`.
                "rightpress" => self.press_with(value, false, MouseButton::Right, 1, cx),
                "rightpressdetail" => self.press_with(value, true, MouseButton::Right, 1, cx),
                // The pointer brought there and left: `hover=346,28`.
                "hover" => self.hover(value, cx),
                // The details take the keyboard, as a press in them does.
                "keydetail" => {
                    if let Some(w) = self.detail.as_ref().and_then(|d| d.window) {
                        cx.defer(move |cx| { let _ = w.update(cx, |_, window, _| window.activate_window()); });
                    }
                }
                // What each link in the open details opens, a line a link.
                "links" => {
                    if let Some(d) = &self.detail {
                        d.say_links(cx);
                    }
                }
                // A key pressed in the calendar: `key=cmd-t`.
                "key" => {
                    // With `TOKI_MAIN`, to the main window.
                    let to = if std::env::var_os("TOKI_MAIN").is_some() { self.main.window.map(AnyWindowHandle::from) } else { self.window.map(AnyWindowHandle::from) };
                    if let (Some(w), Ok(key)) = (to, Keystroke::parse(value)) {
                        cx.defer(move |cx| {
                            let _ = w.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
                        });
                    }
                }
                // A key pressed in the details, the editor: `keyeditor=escape`.
                "keyeditor" => {
                    if let (Some(w), Ok(key)) = (self.detail.as_ref().and_then(|d| d.window).map(AnyWindowHandle::from), Keystroke::parse(value)) {
                        cx.defer(move |cx| {
                            let _ = w.update(cx, |_, window, cx| window.dispatch_keystroke(key, cx));
                        });
                    }
                }
                // The wheel over the calendar at a place, by so much, as a
                // finger's gesture: `wheel=180,200,-60`.
                "wheel" => self.wheel_over(value, cx),
                // So many made-up events today and reminders.
                "crowd" => crate::sample::crowd(self, value.parse().unwrap_or(500)),
                // So many made-up reminders ticked off, one in two with a day.
                "ticked" => crate::sample::ticked(self, value.parse().unwrap_or(500)),
                // How many frames every window has drawn since this was last
                // asked: none, at rest.
                "frames" => eprintln!("toki: {} frames drawn", crate::widgets::frames_drawn()),
                // A key struck so many times in the main window, and what each
                // cost with the frame it draws: `sweepkey=down,60`.
                "sweepkey" => {
                    let (key, n) = value.split_once(',').unwrap_or((value, "60"));
                    self.sweep_key(key, n.parse().unwrap_or(60), cx);
                }
                // So many things done one on the other, faster than a hand
                // does, then what is left open said.
                "stress" => self.stress(value.parse().unwrap_or(200), cx),
                // The pointer down the list and up, so many moves, and what
                // each cost the processor.
                "sweep" => self.sweep(value.parse().unwrap_or(120), false, cx),
                "sweepdetail" => self.sweep(value.parse().unwrap_or(120), true, cx),
                // Where things stand, a line of it.
                "say" => eprintln!("toki: tab {} month {:?} day {:?} detail {} at {:?} pinned {} open {} weeks {} menu {} list {} latin {}", self.tab, self.month, self.chosen, self.detail.is_some(), self.detail.as_ref().and_then(|d| d.top(cx)), self.pinned, self.is_open(), self.squares.len() / 7, self.menus.open.is_some(), self.faces.open(), self.cfg.font.latin),
                // Where the open details are on the screens, and what of the main window they stand beside.
                "beside" => {
                    if let Some(d) = &self.detail {
                        d.say_beside(cx);
                    }
                }
                "reopen" => self.open(cx),
                "shutdetail" => self.close_detail(cx),
                "tab" => self.show_tab(if value == "reminders" { "reminders" } else { "calendar" }, cx),
                // How much shows through, as the slider sets it.
                "glass" => {
                    self.cfg.app.glass = value.parse().unwrap_or(toki_core::config::GLASS);
                    self.show_look(cx);
                }
                // The reminder of this name ticked, by the press's own way.
                "tick" => {
                    if let Some((id, done)) = self.reminders.iter().find(|r| r.title.contains(value)).map(|r| (r.id.clone(), r.done)) {
                        self.tick(id, !done, cx);
                    }
                }
                "undo" => self.undo(cx),
                "redo" => self.redo(cx),
                // Something new on the day chosen, in the editor:
                // `new=event`, `new=reminder`.
                "new" => self.begin_new(value == "reminder", self.chosen, cx),
                // The editor on the row at this place, from 0.
                "edit" => {
                    if let Some(key) = self.nth_row(value.parse().unwrap_or(0)) {
                        self.begin_edit(key, cx);
                    }
                }
                // The row at this place put away, as its menu does.
                "delete" => {
                    if let Some(key) = self.nth_row(value.parse().unwrap_or(0)) {
                        self.ask_delete(key, cx);
                    }
                }
                // The menu of the row at this place, and a line of it chosen:
                // `rowmenu=0`, `pick=copy`.
                "rowmenu" => {
                    if let Some(key) = self.nth_row(value.parse().unwrap_or(0)) {
                        self.row_menu(key, point(px(200.), px(300.)), cx);
                    }
                }
                "daymenu" => self.day_menu(self.chosen, point(px(120.), px(200.)), cx),
                "pick" => self.card_pick(value, cx),
                // The main window: `view=week`, `goto=2026-12-24`, `mainstep=1`,
                // `panel`, `sidebar`, `list=today`, `thing=<n>` (the details of
                // the nth thing of the day chosen, beside its place).
                // The main window this wide, in points: `width=900`.
                "width" => {
                    // `width=<w>` or `width=<w>,<h>`: the window that size, the
                    // settings' where they are open; two more numbers put its top
                    // left there on the screens, as its left edge or its top pulled.
                    let mut n = value.split(',').filter_map(|v| v.trim().parse::<f32>().ok());
                    if let (Some(h), Some(w)) = (self.settings.or(self.main.window.map(Into::into)), n.next()) {
                        let (tall, at) = (n.next(), n.next().zip(n.next()));
                        let _ = h.update(cx, |_, window, cx| {
                            let now = window.bounds().size;
                            let to = size(px(w), tall.map_or(now.height, px));
                            match at {
                                Some((x, y)) => crate::sys::set_window_frame(window, Bounds::new(point(px(x), px(y)), to), cx),
                                None => window.resize(to),
                            }
                        });
                    }
                }
                "view" => self.main_show(match value { "week" => "week", "day" => "day", "reminders" => "reminders", "year" => "year", _ => "month" }, cx),
                // The search open over the page, with these words typed.
                "search" => {
                    let words = value.replace('+', " ");
                    if let Some(h) = self.main.window {
                        cx.spawn(async move |this, cx| {
                            let _ = h.update(cx, |_, window, cx| {
                                let _ = this.update(cx, |m, cx| {
                                    m.open_search(window, cx);
                                    if let Some(input) = m.main.search_input.clone() {
                                        input.update(cx, |s, cx| s.set_value(words.clone(), window, cx));
                                    }
                                    m.run_search(cx);
                                });
                            });
                        })
                        .detach();
                    }
                }
                // The time zones' list, and one chosen: `zone=Asia/Tokyo`.
                "zones" => self.show_zones(cx),
                "zone" => self.set_zone((value != "system").then(|| value.to_string()), cx),
                // A section's card flown out beside the folded sidebar.
                "railfly" => {
                    self.go_section(value, cx);
                    self.main.rail_fly = true;
                }
                "goto" => {
                    let parts: Vec<i32> = value.split('-').filter_map(|p| p.parse().ok()).collect();
                    if let [y, m, d] = parts[..] {
                        self.main_choose(Day::new(y, m as u8, d as u8), cx);
                    }
                }
                "carry" => self.probe_carry(value, cx),
                // What is asked of a repeating event let go: `future`, `this`.
                "carried" => {
                    self.answer_carried(Some(value == "future"), cx);
                    self.end_detail(cx);
                }
                // Go to Date's card, with these words typed: `date=3/14/2027`.
                "date" => {
                    if let Some(h) = self.main.window {
                        let (me, typed) = (cx.weak_entity(), value.to_string());
                        cx.defer(move |cx| {
                            let _ = h.update(cx, |_, window, cx| me.update(cx, |m, cx| if typed.is_empty() { m.go_to_date(window, cx) } else { m.probe_goto(&typed, window, cx) }));
                        });
                    }
                }
                // The page printed to the file `TOKI_PRINT` names.
                "print" => {
                    if let Some(h) = self.main.window {
                        let me = cx.weak_entity();
                        cx.defer(move |cx| {
                            let _ = h.update(cx, |_, window, cx| me.update(cx, |m, cx| m.print_page(window, cx)));
                        });
                    }
                }
                "copy" => {
                    self.copy_thing(None, cx);
                }
                "paste" => {
                    let day = self.main.day;
                    self.paste_on(day, cx);
                }
                "duplicate" => self.duplicate(None, cx),
                "weeks" => self.edit(|c| c.calendar.week_numbers = true, false, cx),
                // The file browser: `import`, `export` (the thing open, else a
                // calendar), `picture`.
                "import" => self.import(cx),
                // The browser's own steps: `browser=panelgo:<folder>`.
                "browser" => {
                    if let Some(b) = file_browser::browser(cx) {
                        b.update(cx, |b, cx| b.probe(value, cx));
                    }
                }
                "export" => self.export_open(cx),
                "picture" => self.pick_avatar(cx),
                "mainstep" => self.main_step(value.parse().unwrap_or(1), cx),
                // The weather card at the panel's head opened.
                "weatheropen" => {
                    self.main.weather_open = true;
                    cx.notify();
                }
                // Something new from the main window, as its button makes it.
                "mainnew" => self.main_new(value == "reminder", None, cx),
                // An event made at an hour of the day chosen, as two presses do.
                "newat" => self.main_new_at(self.main.day, value.parse().unwrap_or(540), point(px(500.), px(400.)), cx),
                // The clock times are on, as the settings' row sets it.
                // The settings' card that finds the weather's city: `city` opens
                // it or puts it away, `city=mel` types in it, `city=line:1`
                // chooses a line.
                "city" => self.probe_cities(value, cx),
                // Which calendars are shown, and by what set before.
                "shown" => eprintln!("toki: hidden {:?} before {:?} lists {:?} chosen {:?} city {:?}", self.cfg.calendar.hidden_calendars, self.cfg.calendar.hidden_before, self.cfg.calendar.hidden_lists, self.main.calendar, self.cfg.calendar.city),
                // A calendar turned by its tick (`turn=<id>`), or shown alone.
                "turn" => {
                    let on = self.cfg.calendar.hidden_calendars.iter().any(|h| h == value);
                    self.turn_source(true, value, on, cx);
                }
                "only" => self.show_only(value, cx),
                // What each window has begun, and what is open.
                "begun" => {
                    self.write_begun(cx);
                    let ui = crate::ui_state::UiState::load();
                    let said = |b: &Option<crate::begun::Begun>| b.as_ref().map(|b| (b.target.clone(), b.draft.clone()));
                    eprintln!("toki: begun card {:?} main {:?} open {} holds {} in main {}", said(&ui.begun_card), said(&ui.begun_main), self.detail.is_some(), self.detail_holds(cx), self.detail.as_ref().is_some_and(|d| d.in_main()));
                }
                // Where the main window stands: its page, its day, its search.
                "main" => eprintln!("toki: main {} day {:?} list {} search {} at {} completed {} open {}", self.main.view, self.main.day, self.main.list, self.main.search_open, self.main.search_at, self.main.completed, self.main.window.is_some()),
                // The main window closed as its button closes it, and opened
                // again; the card put away.
                "shutmain" => {
                    if let Some(h) = self.main.window {
                        cx.defer(move |cx| { let _ = h.update(cx, |_, window, _| window.remove_window()); });
                    }
                }
                "openmain" => self.open_main(cx),
                // The settings opened as ⌘, opens them, or on a section by its
                // key; put away; and the section they are on.
                "settings" => self.open_settings((!value.is_empty()).then(|| crate::settings::section_named(value)), cx),
                "shutsettings" => {
                    if let Some(h) = self.settings {
                        cx.defer(move |cx| { let _ = h.update(cx, |_, window, _| window.remove_window()); });
                    }
                }
                "section" => eprintln!("toki: settings open {} on {}", self.settings.is_some(), self.settings_section),
                "shutcard" => {
                    // After the keys struck before it.
                    let me = cx.weak_entity();
                    cx.defer(move |cx| { let _ = me.update(cx, |this, cx| this.close(cx)); });
                }
                "clock" => self.choose_clock(if value.is_empty() { "system" } else { value }, cx),
                "sidebar" => self.toggle_sidebar(cx),
                // The strip's Calendar or Reminders, as a press chooses it.
                "mode" => self.main_mode(value == "reminders", cx),
                // An account's group in the sidebar folded or opened
                // (`cal:<account>`, `list:<account>`).
                "fold" => self.toggle_fold(value, cx),
                // A right click's menu on a sidebar's card, or on a
                // calendar's row (`cal=<n>`) or a list's (`list=<key>`).
                "cardmenu" => self.card_menu(if value == "lists" { "lists" } else { "calendars" }, point(px(120.), px(560.)), cx),
                "sidemenu" => {
                    let at = point(px(120.), px(560.));
                    if let Some(n) = value.strip_prefix("cal=").and_then(|n| n.parse::<usize>().ok()) {
                        if let Some(id) = self.calendars.get(n).map(|s| s.id.clone()) {
                            self.source_menu(true, id, at, cx);
                        }
                    } else if let Some(key) = value.strip_prefix("list=") {
                        self.source_menu(false, key.to_string(), at, cx);
                    }
                }
                // A calendar's (`cal=<n>`) or a list's (`list=<key>`) own:
                // `info=` its info beside it, `choose=` it chosen as a press
                // does, `rename=` its name made a field, `renameto=<name>`
                // that field written and left. `newsource=calendar`, `list`
                // or `subscribe` opens the card that makes one.
                "info" | "choose" | "rename" => {
                    let found = if let Some(n) = value.strip_prefix("cal=").and_then(|n| n.parse::<usize>().ok()) { self.calendars.get(n).map(|s| (true, s.id.clone())) } else { value.strip_prefix("list=").map(|k| (false, k.to_string())) };
                    if let Some((events, id)) = found {
                        match name {
                            "info" => self.open_info(events, &id, None, crate::info::InfoFocus::Name, cx),
                            "choose" if events => self.main.calendar = Some(id),
                            "choose" => self.main.list = id,
                            _ => self.begin_rename(events, id, cx),
                        }
                    }
                }
                "renameto" => {
                    if let (Some(r), Some(w)) = (self.main.renaming.as_ref(), self.main.window) {
                        let (input, text) = (r.input.clone(), value.to_string());
                        let me = cx.entity().downgrade();
                        cx.defer(move |cx| {
                            let _ = w.update(cx, |_, window, cx| input.update(cx, |s, cx| s.set_value(text, window, cx)));
                            let _ = me.update(cx, |m, cx| m.end_rename(true, true, cx));
                        });
                    }
                }
                "newsource" => match value {
                    "list" => self.open_new_source(false, None, false, None, "main:head-lists".into(), cx),
                    "subscribe" => self.open_new_source(true, None, true, None, "main:head-calendars".into(), cx),
                    _ => self.open_new_source(true, None, false, None, "main:head-calendars".into(), cx),
                },
                "groupmenu" => self.group_menu(value.starts_with("cal"), value.split_once(':').map_or(String::new(), |(_, a)| a.to_string()), format!("main:group-{value}"), point(px(120.), px(560.)), cx),
                // The calendars and the lists as they are now, a line each.
                "sources" => {
                    for s in self.calendars.iter().chain(&self.lists) {
                        eprintln!("toki: source {:?} in {:?} color {:?} subscribed {} url {:?} sharees {:?} public {} owner {:?} chosen {}", s.title, s.account, s.color.map(|c| (c * 100.).round() / 100.), s.subscribed, s.url, s.sharees.iter().map(|p| (p.address.as_str(), p.edits)).collect::<Vec<_>>(), s.public, s.owner, self.main.calendar.as_deref() == Some(s.id.as_str()) || self.main.list == s.id);
                    }
                }
                "list" => {
                    self.main.list = value.to_string();
                    self.main_show("reminders", cx);
                }
                "thing" => {
                    let day = self.main.day;
                    if let Some(key) = self.on(day).get(value.parse().unwrap_or(0)).map(|i| match i {
                        toki_core::agenda::Item::Event(e) => event_key(e),
                        toki_core::agenda::Item::Reminder(r) => row_key(r),
                    }) {
                        let place = format!("main:panel-{key}");
                        self.main_open(key, place, cx);
                    }
                }
                // The editor's fields as a person fills them: `type=Lunch`
                // names it, `save` writes it.
                "type" | "save" | "cancel" | "kind" | "draft" | "allday" | "place" | "link" | "starts" | "ends" | "repeat" | "custom" | "alert" | "alertmore" | "hour" | "minute" | "alert1" | "alert2" | "evzone" | "zonelist" | "floating" | "days" | "focus" | "address" | "person" | "color" | "view-only" | "public" | "away" | "over" => {
                    if let Some(d) = &self.detail {
                        d.probe(name, value, cx);
                    }
                }
                // What is written now, a line of it.
                "rows" => {
                    for e in self.on(self.chosen) {
                        match e {
                            toki_core::agenda::Item::Event(e) => eprintln!("toki: event {:?} {}–{} all day {} at {:?} repeats {:?} alerts {:?}", e.title, crate::sys::time_text(e.from.minute), crate::sys::time_text(e.to.minute), e.all_day, e.location, e.rule.as_ref().map(|r| r.text()), e.alerts),
                            toki_core::agenda::Item::Reminder(r) => eprintln!("toki: reminder {:?} due {:?} done {} priority {}", r.title, r.due, r.done, r.priority),
                        }
                    }
                    for r in self.reminders.iter().filter(|r| r.due.is_none()) {
                        eprintln!("toki: reminder {:?} with no day, done {} list {}", r.title, r.done, r.source);
                    }
                    eprintln!("toki: undo {} redo {}", self.undo.len(), self.redo.len());
                }
                // A setting that could not be written, and a link no app takes.
                "unkept" => self.kept(Err(std::io::Error::from(std::io::ErrorKind::PermissionDenied))),
                // A made-up address: a real one would start the app that takes it.
                "unopened" => crate::sys::try_open("toki-nothing-takes-this://here".into()),
                "refused" => self.say(tf("The reminder could not be changed: {why}", &[("why", &"the list is read only")])),
                "unasked" => (self.events_access, self.reminders_access) = (Access::Unasked, Access::Unasked),
                // More on the day than the card may be tall.
                "many" => {
                    for n in 0..9 {
                        let mut e = self.events[3].clone();
                        e.id = format!("more-{n}");
                        (e.from.minute, e.to.minute) = (960 + n * 30, 975 + n * 30);
                        self.events.push(e);
                    }
                    self.arrange();
                }
                "scroll" => self.day_scroll.set_offset(point(px(0.), px(-value.parse().unwrap_or(0.)))),
                // The list of the machine's fonts under its tile.
                "fontlist" => self.faces_list(cx),
                "denied" => {
                    self.denied = true;
                    (self.events_access, self.reminders_access) = (Access::Refused, Access::Refused);
                }
                "nothing" => {
                    (self.events, self.reminders) = Default::default();
                    self.arrange();
                }
                // So many events on the day and so many reminders, no more.
                "few" => {
                    let n: usize = value.parse().unwrap_or(2);
                    let day = self.chosen;
                    *self.events = toki_core::agenda::on_day(&self.events, &[], day).into_iter().filter_map(|i| if let toki_core::agenda::Item::Event(e) = i { Some(e.clone()) } else { None }).take(n).collect();
                    self.reminders.retain(|r| !r.done);
                    self.reminders.truncate(n);
                    self.arrange();
                }
                // A picture kept as the person's, as one chosen in General
                // is; `avatar=` alone takes it away.
                "avatar" if value.is_empty() => self.use_avatar(None, cx),
                "avatar" => self.use_avatar(Some(std::path::PathBuf::from(value)), cx),
                "pin" => self.pinned = true,
                // A move to another desktop, as the system tells it.
                "moved" => self.desktop_moved(cx),
                // The system's notice of a new day, posted here as it posts it.
                "newday" => crate::sys::tell_day_changed(),
                // A newer version waits: the gear's and About's dots, its
                // button and the link to its notes.
                "updatefound" => self.update.found = Some("9.9.9".into()),
                // The Updates button's own press: a real check, fetched.
                "check" => self.check_updates(true, cx),
                // Each state the Updates row comes to after a press;
                // nothing is fetched.
                "checking" => self.update.checking = true,
                "uptodate" => self.update.outcome = Some(Outcome::UpToDate),
                "checkfailed" => self.update.outcome = Some(Outcome::CheckFailed(tf("The check did not go through: {why}", &[("why", &"GitHub answered 404")]))),
                "downloading" | "installing" => {
                    self.update.found = Some("9.9.9".into());
                    self.update.installing = true;
                    self.update.progress = (name == "downloading").then_some(100);
                }
                "installfailed" => {
                    self.update.found = Some("9.9.9".into());
                    self.update.outcome = Some(Outcome::InstallFailed(tf("The update did not go through: {e}", &[("e", &"the disk image could not be opened")])));
                }
                // Open at login refused by the system.
                "loginrefused" => self.login_said = Some("Operation not permitted".into()),
                _ => {}
            }
        }
        cx.notify();
    }
}

/// A reminder's row: one that repeats is due another day once it is ticked,
/// and is another row then.
pub(crate) fn row_key(r: &Reminder) -> String {
    match r.due {
        Some(d) => format!("{}@{}", r.id, d.on().number()),
        None => r.id.clone(),
    }
}

/// Every occurrence of a repeating event has the event's identifier.
pub(crate) fn event_key(e: &Event) -> String {
    format!("{}@{}", e.id, e.start)
}

/// A calendar's color as the person has it in the system.
pub(crate) fn color(s: &Source) -> Hsla {
    let [r, g, b] = s.color;
    Rgba { r, g, b, a: 1. }.into()
}

/// The almanac's words in the Chinese the window is in.
pub(crate) fn almanac_text(words: &str) -> String {
    if crate::i18n::lang() == "zh-Hant" { traditional(words) } else { words.to_string() }
}

/// The first of a task and a loop that never ends: the task's answer.
async fn first_of<T: 'static>(task: Task<T>, ticker: impl std::future::Future<Output = ()>) -> T {
    use std::future::Future as _;
    use std::pin::pin;
    let mut task = pin!(task);
    let mut ticker = pin!(ticker);
    std::future::poll_fn(move |cx| {
        if let std::task::Poll::Ready(v) = task.as_mut().poll(cx) {
            return std::task::Poll::Ready(v);
        }
        let _ = ticker.as_mut().poll(cx);
        std::task::Poll::Pending
    })
    .await
}
