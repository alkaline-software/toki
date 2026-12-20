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
use toki_core::almanac::{festivals, solar_term, traditional, Lunar};
use toki_core::config::Config;
use toki_core::day::{grid, month_from, Day};
use toki_core::update;

use crate::card::Fade;
use crate::i18n::{t, tf};
use crate::menu::Menus;
use crate::scroll::Scrollers;
use crate::settings::Said;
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
    store: Option<Store>,
    pub(crate) events_access: Access,
    pub(crate) reminders_access: Access,
    pub(crate) calendars: Vec<Source>,
    pub(crate) lists: Vec<Source>,
    pub(crate) events: Vec<Event>,
    pub(crate) reminders: Vec<Reminder>,
    /// The days whose events are here.
    read: Option<(Day, Day)>,
    /// A read is under way, and what was asked for since: the events
    /// alone, or everything.
    reading: bool,
    again: Option<bool>,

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
    pub(crate) plate_from: Option<usize>,
    /// The row whose details are open.
    pub(crate) unfolded: Option<String>,
    /// What a press ticked or unticked, until the system has it.
    pub(crate) flips: HashMap<String, bool>,
    /// The reminders the system is being told of: what a press did to them
    /// stands over a read that comes meanwhile.
    telling: Vec<String>,
    pub(crate) left: HashMap<String, Left>,
    pub(crate) came_in: HashMap<String, Instant>,
    /// The ticks to take back, the last last, and those taken back.
    undo: Vec<(String, bool)>,
    redo: Vec<(String, bool)>,
    pub(crate) notice: Option<(SharedString, Cell<Said>)>,
    /// How far the wheel has gone toward the next month.
    pub(crate) wheel: f32,
    pub(crate) wheel_at: Option<Instant>,
    pub(crate) wheel_steps: u32,

    // -- the calendar's window
    pub(crate) window: Option<WindowHandle<Root>>,
    pub(crate) going: bool,
    pub(crate) fade: Fade,
    pub(crate) shut: Option<Instant>,
    pub(crate) arrow_x: f32,
    pub(crate) card_h: f32,
    pub(crate) pinned: bool,
    pub(crate) alpha_set: Cell<Option<f32>>,
    /// The system's question was asked from the calendar, which comes back
    /// once it is answered.
    pub(crate) come_back: bool,
    pub(crate) focus: FocusHandle,
    pub(crate) scrollers: Rc<Scrollers>,
    pub(crate) month_bounds: Rc<Cell<Bounds<Pixels>>>,
    pub(crate) day_scroll: ScrollHandle,
    pub(crate) list_scroll: ScrollHandle,
    /// How tall each thing that folds is, as last drawn, and where the
    /// open row stands.
    pub(crate) heights: Rc<RefCell<HashMap<String, f32>>>,
    pub(crate) row_at: Rc<Cell<Bounds<Pixels>>>,

    // -- the settings' window
    pub(crate) settings: Option<AnyWindowHandle>,
    pub(crate) ground: Cell<Option<Hsla>>,
    pub(crate) settings_section: &'static str,
    pub(crate) settings_scroll: ScrollHandle,
    pub(crate) lang_at: Option<Instant>,
    pub(crate) at_login: bool,
    pub(crate) login_said: Option<String>,
    pub(crate) login_said_at: Cell<Said>,
    pub(crate) update: UpdateRow,
}

/// What the Updates row says: the button's words, in its fixed width, and
/// the note beside the row's name (`settings::line_noted`).
#[derive(Default)]
pub(crate) struct UpdateRow {
    pub checking: bool,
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
    /// (`settings::passing`); `New` again at each new answer.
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

impl Toki {
    /// `probe` is a copy run by a script with a home of its own.
    pub fn new(probe: bool, cx: &mut Context<Self>) -> Self {
        let ui = crate::ui_state::UiState::load();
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
                        // Shut, it is read as it opens.
                        if this.is_open() || this.settings.is_some() {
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
            events: Vec::new(),
            reminders: Vec::new(),
            read: None,
            reading: false,
            again: None,
            today,
            month: month_from(today, 0),
            chosen: today,
            squares: Vec::new(),
            tab: "calendar",
            month_at: None,
            day_at: None,
            plate_from: None,
            unfolded: None,
            flips: HashMap::new(),
            telling: Vec::new(),
            left: HashMap::new(),
            came_in: HashMap::new(),
            undo: Vec::new(),
            redo: Vec::new(),
            notice: None,
            wheel: 0.,
            wheel_at: None,
            wheel_steps: 0,
            window: None,
            going: false,
            fade: Fade::default(),
            shut: None,
            arrow_x: 0.,
            card_h: crate::card::CARD_H,
            pinned: ui.pinned,
            alpha_set: Cell::new(None),
            come_back: false,
            focus: cx.focus_handle(),
            scrollers: Rc::default(),
            month_bounds: Rc::default(),
            day_scroll: ScrollHandle::new(),
            list_scroll: ScrollHandle::new(),
            heights: Rc::default(),
            row_at: Rc::default(),
            settings: None,
            ground: Cell::new(None),
            settings_section: crate::settings::section_named(ui.settings_section.as_deref().unwrap_or("general")),
            settings_scroll: ScrollHandle::new(),
            lang_at: None,
            at_login: crate::sys::launches_at_login(),
            login_said: None,
            login_said_at: Default::default(),
            update: UpdateRow::default(),
        };
        toki.arrange();
        // Read once at launch, so the first opening has its days.
        toki.read(true, cx);
        if toki.cfg.app.check_updates && !probe {
            toki.check_updates_later(cx);
        }
        toki
    }

    // -- reading the system's calendar ---------------------------------------------------

    /// The events round the month shown read again, and with `all` the
    /// calendars, the lists and the reminders too. One read at a time: what
    /// is asked for during one is read after it.
    pub(crate) fn read(&mut self, all: bool, cx: &mut Context<Self>) {
        let Some(store) = self.store.clone() else { return };
        if self.reading {
            self.again = Some(all || self.again == Some(true));
            return;
        }
        self.reading = true;
        // The months beside it too, so one step has its days at once.
        let (from, to) = (month_from(self.month, -1).plus(-7), month_from(self.month, 2).plus(14));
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
                (calendars, lists, if reminders { s.reminders(&no_lists) } else { Vec::new() })
            });
            (happens, rest)
        });
        cx.spawn(async move |this, cx| {
            let found = found.await;
            let _ = this.update(cx, |this, cx| {
                this.reading = false;
                if let Ok((events, rest)) = found {
                    this.events = events;
                    this.read = Some((from, to));
                    if let Some((calendars, lists, reminders)) = rest {
                        (this.calendars, this.lists) = (calendars, lists);
                        this.take_reminders(reminders, cx);
                    }
                    this.arrange();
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
        self.reminders = now;
        self.flips.retain(|id, _| self.telling.contains(id));
    }

    /// The month's squares made again, from the days and what they hold.
    /// Where the sun is on each day is worked out here, once a change, and
    /// never as a frame is drawn.
    pub(crate) fn arrange(&mut self) {
        let lunar = self.lunar();
        let colors: HashMap<&str, Hsla> = self.calendars.iter().chain(&self.lists).map(|s| (s.id.as_str(), color(s))).collect();
        self.squares = grid(self.month, self.week_start())
            .into_iter()
            .map(|day| {
                let mut from: Vec<&str> = Vec::new();
                for item in toki_core::agenda::on_day(&self.events, &self.reminders, day) {
                    if !from.contains(&item.source()) && from.len() < 3 {
                        from.push(item.source());
                    }
                }
                let under = lunar.then(|| festivals(day).first().map(|f| f.to_string()).or_else(|| solar_term(day).map(String::from)).or_else(|| Lunar::of(day).map(|l| l.short()))).flatten();
                Square { day, under: under.map(|u| almanac_text(&u).into()), dots: from.into_iter().map(|id| colors.get(id).copied().unwrap_or(gpui::hsla(0., 0., 0.5, 1.))).collect() }
            })
            .collect();
    }

    /// Whether there is a calendar of the system's to ask.
    pub(crate) fn has_store(&self) -> bool {
        self.store.is_some()
    }

    pub(crate) fn source(&self, id: &str) -> Option<&Source> {
        self.calendars.iter().chain(&self.lists).find(|s| s.id == id)
    }

    /// Whether the lunar dates are shown: as the person said, else for one
    /// whose system has Chinese among its languages.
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

    /// Today as the clock has it. A chosen today goes along to the new day.
    pub(crate) fn mind_the_day(&mut self, cx: &mut Context<Self>) {
        let today = crate::sys::moment(crate::sys::now()).day;
        if std::env::var_os("TOKI_GO").is_none() && today != self.today {
            let along = self.chosen == self.today;
            self.today = today;
            if along {
                self.go_today(cx);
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
        let days = (self.squares[0].day, self.squares[41].day);
        if self.read.is_none_or(|(from, to)| days.0 < from || days.1 >= to) {
            self.read(false, cx);
        }
        cx.notify();
    }

    /// A day chosen, its month left as it is.
    pub(crate) fn choose(&mut self, day: Day, cx: &mut Context<Self>) {
        if day != self.chosen {
            self.plate_from = self.squares.iter().position(|s| s.day == self.chosen);
            self.chosen = day;
            self.day_at = Some(Instant::now());
            self.unfolded = None;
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

    pub(crate) fn go_today(&mut self, cx: &mut Context<Self>) {
        self.choose(self.today, cx);
        self.show_month(month_from(self.today, 0), cx);
    }

    // -- ticking --------------------------------------------------------------------------

    /// A reminder ticked off, or its tick taken back.
    pub(crate) fn tick(&mut self, id: String, done: bool, cx: &mut Context<Self>) {
        self.redo.clear();
        self.undo.push((id.clone(), done));
        self.complete(id, done, cx);
    }

    pub(crate) fn undo_tick(&mut self, cx: &mut Context<Self>) {
        if let Some((id, done)) = self.undo.pop() {
            self.redo.push((id.clone(), done));
            self.complete(id, !done, cx);
        }
    }

    pub(crate) fn redo_tick(&mut self, cx: &mut Context<Self>) {
        if let Some((id, done)) = self.redo.pop() {
            self.undo.push((id.clone(), done));
            self.complete(id, done, cx);
        }
    }

    fn complete(&mut self, id: String, done: bool, cx: &mut Context<Self>) {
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
                    now.iter_mut().filter(|r| r.id == id).for_each(|r| r.done = done);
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
                    this.undo.retain(|(i, _)| *i != id);
                    this.redo.retain(|(i, _)| *i != id);
                    this.notice = Some((tf("The reminder could not be changed: {why}", &[("why", &why)]).into(), Cell::default()));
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
    pub(crate) fn edit(&mut self, change: impl Fn(&mut Config), read: bool, cx: &mut Context<Self>) {
        change(&mut self.cfg);
        let _ = Config::edit(|c| change(c));
        self.arrange();
        if read {
            self.read(true, cx);
        }
        cx.notify();
    }

    pub(crate) fn set_launch_at_login(&mut self, on: bool, cx: &mut Context<Self>) {
        self.login_said = crate::sys::set_launch_at_login(on).err();
        self.login_said_at.set(Said::New);
        self.at_login = crate::sys::launches_at_login();
        cx.notify();
    }

    /// The menu bar item's menu, in the language in use.
    pub(crate) fn name_menu(&self) {
        use crate::sys::ItemLine;
        const COMMAND: u64 = 1 << 20;
        let item = |key: &str, title: &str, icon: &str, char: &str| ItemLine::Item { key: key.into(), title: t(title).into(), icon: crate::assets::bytes(icon), keys: (char.into(), if char.is_empty() { 0 } else { COMMAND }) };
        crate::sys::set_menu_bar_lines(vec![
            item("settings", crate::i18n::phrase("Settings…"), "icons/settings.svg", ","),
            ItemLine::Gap,
            item("update", crate::i18n::phrase("Check for Updates…"), "icons/refresh.svg", ""),
            item("about", crate::i18n::phrase("About Toki"), "icons/info.svg", ""),
            ItemLine::Gap,
            item("quit", crate::i18n::phrase("Quit Toki"), "icons/logout.svg", "q"),
        ]);
    }

    /// A line chosen from the menu bar item's menu.
    pub(crate) fn menu_pick(&mut self, key: &str, cx: &mut Context<Self>) {
        match key {
            "quit" => cx.quit(),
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

    /// The settings shown, on `section` or where they were left.
    pub fn open_settings(&mut self, section: Option<&'static str>, cx: &mut Context<Self>) {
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
        self.ground.set(None);
        self.menus.close(cx);
        crate::sys::in_dock(false);
    }

    fn check_updates_later(&self, cx: &mut Context<Self>) {
        if update::from_store() {
            return;
        }
        let state = update::UpdateState::load();
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.);
        if now - state.last_check < 86_400. {
            if update::is_newer(&state.latest, update::current_version()) {
                let latest = state.latest.clone();
                cx.spawn(async move |this, cx| {
                    let _ = this.update(cx, |this, cx| {
                        this.update.found = Some(latest);
                        this.update.said.set(Said::New);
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

    /// For a script: states drawn without the person's hands, by name
    /// (`docs/probing.md`).
    pub fn go(&mut self, steps: &str, cx: &mut Context<Self>) {
        for step in steps.split(';') {
            let (name, value) = step.split_once('=').unwrap_or((step, ""));
            match name {
                "sample" => {
                    crate::sample::fill(self);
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
                // The details of the row at this place, from 0.
                "unfold" => self.unfolded = self.nth_row(value.parse().unwrap_or(0)),
                // The reminder of this name ticked, by the press's own way.
                "tick" => {
                    if let Some((id, done)) = self.reminders.iter().find(|r| r.title.contains(value)).map(|r| (r.id.clone(), r.done)) {
                        self.tick(id, !done, cx);
                    }
                }
                "undo" => self.undo_tick(cx),
                "refused" => self.notice = Some((tf("The reminder could not be changed: {why}", &[("why", &"the list is read only")]).into(), Cell::default())),
                "unasked" => (self.events_access, self.reminders_access) = (Access::Unasked, Access::Unasked),
                "nothing" => {
                    (self.events, self.reminders) = Default::default();
                    self.arrange();
                }
                "pin" => self.pinned = true,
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
