//! What the system's calendar holds, as plain values: the app reads them
//! from the system (`sys/store.rs` in the app crate) and everything that
//! decides what is shown works on these, with no system asked.

use serde::{Deserialize, Serialize};

use crate::day::Day;
use crate::ics::Rule;

/// A time on a clock in the person's own time zone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Moment {
    pub day: Day,
    /// Minutes since the day began.
    pub minute: u16,
}

/// An address as the system follows it: `webcal` read as the web's.
pub fn subscription_url(url: &str) -> Option<String> {
    let url = url.trim();
    let rest = url.strip_prefix("webcals://").map(|r| format!("https://{r}")).or_else(|| url.strip_prefix("webcal://").map(|r| format!("https://{r}")));
    let url = rest.unwrap_or_else(|| if url.contains("://") { url.to_string() } else { format!("https://{url}") });
    let host = url.split("://").nth(1)?.split(['/', '?', '#']).next()?;
    (url.starts_with("http") && host.contains('.') && !host.contains(' ')).then_some(url)
}

/// A name for a calendar followed and not named: the last part of its
/// address without its ending, else its host.
pub fn name_of_url(url: &str) -> String {
    let path = url.split("://").nth(1).unwrap_or(url);
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let last = path.rsplit('/').find(|p| !p.is_empty()).unwrap_or(path);
    let last = last.strip_suffix(".ics").unwrap_or(last);
    if last.contains('.') && !path.contains('/') { last.to_string() } else { last.replace(['_', '-'], " ") }
}

/// A calendar or a list of reminders.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Source {
    pub id: String,
    pub title: String,
    /// Red, green and blue, 0 to 1.
    pub color: [f32; 3],
    /// False for one that is only followed (a holiday calendar).
    pub writable: bool,
    /// The account it is in (iCloud, Google).
    pub account: String,
    /// The account's identifier, where a new calendar is made.
    pub account_id: String,
    /// Its name, color and notes are the system's alone (the birthdays of
    /// the person's contacts): it cannot be renamed or put away.
    pub fixed: bool,
    /// What the person wrote about it.
    pub notes: Option<String>,
    /// The address a calendar that is followed is read from.
    pub url: Option<String>,
    pub subscribed: bool,
    /// Whether the account lets it be shared with people.
    pub can_share: bool,
    /// The people it is shared with, for one of the person's own.
    pub sharees: Vec<Sharee>,
    /// Who shares it with the person, for one that is theirs.
    pub owner: Option<String>,
    /// Anyone may follow it at `public_url`.
    pub public: bool,
    pub public_url: Option<String>,
    pub can_publish: bool,
}

/// Someone a calendar is shared with.
#[derive(Clone, Debug, PartialEq)]
pub struct Sharee {
    pub name: Option<String>,
    /// Their email address, or the address the account knows them by.
    pub address: String,
    /// They may change what it holds, as well as see it.
    pub edits: bool,
    pub status: Answer,
}

/// An invitation to an event, as the person stands to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Invite {
    pub reply: Reply,
    /// Who asked them, by name or address.
    pub from: Option<String>,
}

/// How the person answered an invitation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    Waiting,
    Accepted,
    Maybe,
    Declined,
}

/// Where someone stands with an invitation to a calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Waiting,
    Accepted,
    Declined,
    Unknown,
}

impl Sharee {
    /// Their name where the account has one, else their address.
    pub fn shown(&self) -> &str {
        self.name.as_deref().filter(|n| !n.trim().is_empty()).unwrap_or(&self.address)
    }
}

/// What a calendar's or a list's info changes, each part only where it
/// changed (`Source::changes`).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct SourceChange {
    pub title: Option<String>,
    pub color: Option<[f32; 3]>,
    pub notes: Option<String>,
    pub url: Option<String>,
    pub public: Option<bool>,
    /// People to share it with: their address and whether they may edit.
    pub add: Vec<(String, bool)>,
    /// People it is no longer shared with, by address.
    pub remove: Vec<String>,
    /// People whose right to edit changed.
    pub access: Vec<(String, bool)>,
}

impl SourceChange {
    pub fn is_empty(&self) -> bool {
        *self == SourceChange::default()
    }
}

/// Calendars or lists as the system's Calendar shows them: by their
/// account, iCloud's first, then the others by name, those of no account
/// last; in an account, those the person dragged in the order they left
/// them (`order`), then the rest, the one named as its account first and
/// the others by name.
pub fn in_order(sources: &mut [Source], order: &[String]) {
    let account = |s: &Source| {
        let rank = if s.account.eq_ignore_ascii_case("icloud") { 0 } else if s.account.is_empty() { 2 } else { 1 };
        (rank, s.account.to_lowercase())
    };
    let place = |s: &Source| order.iter().position(|o| *o == s.id).unwrap_or(usize::MAX);
    sources.sort_by(|a, b| {
        account(a)
            .cmp(&account(b))
            .then(place(a).cmp(&place(b)))
            .then((a.title != a.account).cmp(&(b.title != b.account)))
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
}

impl Source {
    /// What takes this calendar to `to`: the parts that differ.
    pub fn changes(&self, to: &Source) -> SourceChange {
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.002);
        let had: Vec<&str> = self.sharees.iter().map(|s| s.address.as_str()).collect();
        let has: Vec<&str> = to.sharees.iter().map(|s| s.address.as_str()).collect();
        SourceChange {
            title: (to.title != self.title).then(|| to.title.clone()),
            color: (!close(self.color, to.color)).then_some(to.color),
            notes: (to.notes.clone().unwrap_or_default() != self.notes.clone().unwrap_or_default()).then(|| to.notes.clone().unwrap_or_default()),
            url: (to.url != self.url).then(|| to.url.clone().unwrap_or_default()),
            public: (to.public != self.public).then_some(to.public),
            add: to.sharees.iter().filter(|s| !had.contains(&s.address.as_str())).map(|s| (s.address.clone(), s.edits)).collect(),
            remove: self.sharees.iter().filter(|s| !has.contains(&s.address.as_str())).map(|s| s.address.clone()).collect(),
            access: to.sharees.iter().filter(|s| self.sharees.iter().any(|w| w.address == s.address && w.edits != s.edits)).map(|s| (s.address.clone(), s.edits)).collect(),
        }
    }

    /// Whether it may be renamed, recolored and put away.
    pub fn mine(&self) -> bool {
        !self.fixed
    }
}

/// One occurrence of an event; a repeating event is one of these a time.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// The same for every occurrence of a repeating event: an occurrence
    /// is known by this and its start.
    pub id: String,
    pub source: String,
    pub title: String,
    pub location: Option<String>,
    pub notes: Option<String>,
    pub url: Option<String>,
    pub all_day: bool,
    /// Seconds since 1970.
    pub start: f64,
    pub end: f64,
    /// The same two as the person's clock has them.
    pub from: Moment,
    pub to: Moment,
    /// How it repeats.
    pub rule: Option<Rule>,
    /// Which of its times this one stood for before it was changed by
    /// itself, in seconds since 1970.
    pub instead_of: Option<f64>,
    /// Called off, and still in the calendar.
    pub canceled: bool,
    /// Its place has coordinates of its own.
    pub on_map: bool,
    /// Its alarms counted from its start, in minutes before it, at most
    /// three (`edit::EventDraft::alerts`).
    pub alerts: Vec<i32>,
    /// Not for Toki to change: its calendar is only followed, or it has
    /// people invited, whom a change would be sent to.
    pub fixed: bool,
    /// The person is invited to it: how they answered, and who asked.
    /// The time zone it is set in, as the system names it (`Asia/Tokyo`);
    /// none for one that floats, at the same hour in every zone.
    pub zone: Option<String>,
    pub invite: Option<Invite>,
    /// The people it is with, the one who asked first; none for one the
    /// person keeps alone.
    pub people: Vec<Person>,
    /// The online meeting it is held at, found once as it is read
    /// (`find_meeting`).
    pub meeting: Option<Meeting>,
}

/// Someone an event is with: by name, or by address where it has none.
#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    /// Their address, without `mailto:`.
    pub address: Option<String>,
    pub reply: Reply,
    /// The one who asked the others.
    pub organizer: bool,
    /// The person themselves.
    pub me: bool,
}

/// An online meeting an event is held at: whose it is, and the address
/// that joins it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Meeting {
    pub service: &'static str,
    pub url: String,
}

/// The services an online meeting is held on, each by what its joining
/// addresses hold, the more particular first. A page of help a meeting's
/// note also links to holds none of these.
const MEETINGS: &[(&str, &str)] = &[
    ("teams.microsoft.com/l/meetup-join", "Microsoft Teams"),
    ("teams.microsoft.com/meet/", "Microsoft Teams"),
    ("teams.live.com/meet/", "Microsoft Teams"),
    ("zoom.us/j/", "Zoom"),
    ("zoom.us/my/", "Zoom"),
    ("zoom.us/w/", "Zoom"),
    ("zoommtg://", "Zoom"),
    ("meet.google.com/", "Google Meet"),
    ("webex.com/meet", "Webex"),
    ("webex.com/join", "Webex"),
    (".webex.com/", "Webex"),
    ("facetime.apple.com/join", "FaceTime"),
    ("whereby.com/", "Whereby"),
    ("meet.jit.si/", "Jitsi Meet"),
    ("chime.aws/", "Amazon Chime"),
    ("gotomeeting.com/join", "GoTo Meeting"),
    ("meet.goto.com/", "GoTo Meeting"),
    ("bluejeans.com/", "BlueJeans"),
    ("slack.com/huddle", "Slack"),
    ("discord.gg/", "Discord"),
    ("meeting.tencent.com/", "腾讯会议"),
    ("voovmeeting.com/", "VooV Meeting"),
    ("feishu.cn/", "飞书"),
    ("larksuite.com/", "Lark"),
    ("dingtalk.com/", "钉钉"),
];

impl Event {
    /// The online meeting it is held at, from its address, its place or
    /// its notes, in that order: the first address of a meeting's service.
    /// Teams links both a meeting's page and its join; the join comes
    /// first in what Teams writes, and either opens it.
    pub fn find_meeting(&self) -> Option<Meeting> {
        let texts = [self.url.as_deref(), self.location.as_deref(), self.notes.as_deref()];
        for text in texts.into_iter().flatten() {
            let mut found: Vec<String> = links(text).into_iter().map(|l| l.url).collect();
            // A page's source keeps its addresses in its tags.
            found.extend(notes(text).1.into_iter().map(|l| l.url));
            for url in found {
                let low = url.to_ascii_lowercase();
                if let Some((_, service)) = MEETINGS.iter().find(|(mark, _)| low.contains(mark)) {
                    return Some(Meeting { service, url });
                }
            }
        }
        None
    }
}

impl Event {
    /// How often it repeats, and every how many.
    pub fn repeats(&self) -> Option<(Every, u32)> {
        self.rule.as_ref().map(Rule::often)
    }

    /// The last day it is on. One that ends as a day begins was over the
    /// day before.
    pub fn last_day(&self) -> Day {
        if self.to.minute == 0 && self.to.day > self.from.day { self.to.day.plus(-1) } else { self.to.day }
    }

    pub fn is_on(&self, day: Day) -> bool {
        self.from.day <= day && day <= self.last_day()
    }

    /// When it starts and when it ends, each only on the day it does:
    /// neither for an event that lasts all day, or on a day it only runs
    /// through.
    pub fn hours_on(&self, day: Day) -> (Option<u16>, Option<u16>) {
        if self.all_day {
            return (None, None);
        }
        ((self.from.day == day).then_some(self.from.minute), (self.last_day() == day).then_some(self.to.minute))
    }
}

/// When a reminder is due, as the person set it: a day, and a time only
/// when they gave one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Due {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub time: Option<(u8, u8)>,
}

impl Due {
    pub fn on(self) -> Day {
        Day::new(self.year, self.month, self.day)
    }

    pub fn minute(self) -> Option<u16> {
        self.time.map(|(h, m)| u16::from(h) * 60 + u16::from(m))
    }

    /// Its next time by `rule`, at the same hour; none where it was the
    /// last. Every month from the thirty-first, it is a month's last day.
    pub fn next(self, rule: &Rule) -> Option<Due> {
        let on = self.on();
        let day = match rule.often() {
            (Every::Month, n) if rule.is_plain() => on.plus_months(n as i32),
            (Every::Year, n) if rule.is_plain() => on.plus_months(12 * n as i32),
            _ => rule.next(on)?,
        };
        Some(Due { year: day.year, month: day.month, day: day.day, time: self.time })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Every {
    Day,
    Week,
    Month,
    Year,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reminder {
    pub id: String,
    pub source: String,
    pub title: String,
    pub notes: Option<String>,
    pub url: Option<String>,
    /// 0 none, 1 high, 5 medium, 9 low, as the system has it.
    pub priority: u8,
    pub due: Option<Due>,
    /// How it repeats.
    pub rule: Option<Rule>,
    /// Minutes before the time it is due that the system tells the person.
    pub alert: Option<i32>,
    /// Ticked off, and when, in seconds since 1970.
    pub done: bool,
    pub done_at: Option<f64>,
}

impl Reminder {
    /// How often it repeats, and every how many.
    pub fn repeats(&self) -> Option<(Every, u32)> {
        self.rule.as_ref().map(Rule::often)
    }

    /// The days it is for: the day it is due, or for one that repeats, from
    /// that day to the one before it is due again.
    pub fn span(&self) -> Option<(Day, Day)> {
        let first = self.due?.on();
        let last = match &self.rule {
            Some(r) if r.is_plain() => match r.often() {
                (Every::Day, n) => first.plus(n as i32 - 1),
                (Every::Week, n) => first.plus(7 * n as i32 - 1),
                (Every::Month, n) => first.plus_months(n as i32).plus(-1),
                (Every::Year, n) => first.plus_months(12 * n as i32).plus(-1),
            },
            Some(r) => r.next(first).map_or(first, |d| d.plus(-1)),
            None => first,
        };
        Some((first, last))
    }
}

/// Something on a day.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Item<'a> {
    Event(&'a Event),
    Reminder(&'a Reminder),
}

impl<'a> Item<'a> {
    pub fn source(self) -> &'a str {
        match self {
            Item::Event(e) => &e.source,
            Item::Reminder(r) => &r.source,
        }
    }
}

/// What a day holds, in the order it is shown: what has no time first,
/// then by the time each starts.
pub fn on_day<'a>(events: &'a [Event], reminders: &'a [Reminder], day: Day) -> Vec<Item<'a>> {
    on_day_of(events.iter(), reminders.iter(), day)
}

/// The same from those that may be on it.
pub(crate) fn on_day_of<'a>(events: impl Iterator<Item = &'a Event>, reminders: impl Iterator<Item = &'a Reminder>, day: Day) -> Vec<Item<'a>> {
    let mut found: Vec<(Option<u16>, Item)> = events.filter(|e| e.is_on(day)).map(|e| (e.hours_on(day).0, Item::Event(e))).collect();
    found.extend(reminders.filter_map(|r| r.due.filter(|d| d.on() == day).map(|d| (d.minute(), Item::Reminder(r)))));
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, item)| item).collect()
}

/// A group of the list of open reminders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Those that do not repeat, with no day or one not yet past.
    Once,
    /// Those whose days are all past.
    Overdue,
    /// Those that repeat this often, in the days they are for now.
    Each(Every, u32),
    /// Those that repeat and are not due yet.
    Later,
}

/// Every open reminder in its group, the groups in the order they are
/// shown, none of them empty.
pub fn groups(reminders: &[Reminder], today: Day) -> Vec<(Group, Vec<&Reminder>)> {
    let mut found: Vec<((u8, u32, Every), Group, &Reminder)> = reminders
        .iter()
        .filter(|r| !r.done)
        .map(|r| {
            let group = match (r.span(), r.repeats()) {
                (Some((_, last)), _) if last < today => Group::Overdue,
                (Some((first, _)), Some(_)) if first > today => Group::Later,
                (Some(_), Some((every, n))) => Group::Each(every, n),
                _ => Group::Once,
            };
            let place = match group {
                Group::Once => (0, 0, Every::Day),
                Group::Overdue => (1, 0, Every::Day),
                // The oftener first. A month is told from 4 weeks by its
                // length, and a year from 12 months by its kind.
                Group::Each(every, n) => (2, n * [1, 7, 30, 365][every as usize], every),
                Group::Later => (3, 0, Every::Day),
            };
            (place, group, r)
        })
        .collect();
    // With no day first, then by the day and the time.
    found.sort_by_key(|(place, _, r)| (*place, r.due));
    let mut out: Vec<(Group, Vec<&Reminder>)> = Vec::new();
    for (_, group, r) in found {
        match out.last_mut() {
            Some((g, list)) if *g == group => list.push(r),
            _ => out.push((group, vec![r])),
        }
    }
    out
}

/// The reminders ticked off, the last one first; one whose tick has no time
/// goes by the day it was due, and with neither it is last.
pub fn completed<'a>(reminders: impl IntoIterator<Item = &'a Reminder>) -> Vec<&'a Reminder> {
    let at = |r: &Reminder| r.done_at.unwrap_or_else(|| r.due.map_or(f64::MIN, |d| f64::from(d.on().number()) * 86_400.));
    let mut found: Vec<&Reminder> = reminders.into_iter().filter(|r| r.done).collect();
    found.sort_by(|a, b| at(b).total_cmp(&at(a)));
    found
}

/// Where something new goes: the first of those `wanted` that can be written
/// in and is shown, else the first shown of all, since one hidden would take
/// it out of sight. With every one of them hidden it is the first wanted.
pub fn home_for<'a>(sources: &'a [Source], hidden: &[String], wanted: &[Option<&str>]) -> Option<&'a Source> {
    let open: Vec<&Source> = sources.iter().filter(|s| s.writable).collect();
    let shown = |s: &&&Source| !hidden.contains(&s.id);
    let of = |id: &Option<&str>| id.and_then(|id| open.iter().find(|s| s.id == id));
    wanted.iter().filter_map(of).find(shown).or_else(|| open.iter().find(shown)).or_else(|| wanted.iter().find_map(of)).or(open.first()).copied()
}

/// A link in what a person wrote: where it is in the text, and what it
/// opens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub at: std::ops::Range<usize>,
    pub url: String,
}

/// What ends a link: room, a quote, or a mark of Chinese or Japanese.
fn ends_link(c: char) -> bool {
    c.is_whitespace() || matches!(c, '<' | '>' | '"' | '“' | '”' | '‘' | '’' | '，' | '。' | '、' | '；' | '：' | '！' | '？' | '（' | '）' | '【' | '】' | '「' | '」' | '《' | '》')
}

/// The endings a name written with no `https://` is taken for a link by.
/// Those that are also a file's (`.md`, `.py`, `.rs`, `.zip`) are left out.
const ENDINGS: &[&str] = &[
    "com", "org", "net", "edu", "gov", "int", "io", "ai", "app", "dev", "co", "me", "us", "uk", "eu", "de", "fr", "es", "it", "nl", "be", "ch", "at", "se", "no", "dk", "fi", "pt", "ie", "cn", "hk", "tw", "jp", "kr", "sg", "in", "au", "nz", "ca", "br", "mx", "ru", "link", "page", "site", "online", "live", "meet", "chat", "cloud", "info", "biz", "xyz", "tv", "fm", "gg", "ly", "gl", "im", "tech", "store", "shop", "blog", "lol",
];

/// The schemes that open something on the machine itself. What a person was
/// sent is not trusted to name those.
const NOT_OPENED: &[&str] = &["file", "javascript", "data", "applescript", "x-apple.systempreferences"];

/// Every link in a text: an address with its scheme (`https://`,
/// `zoommtg://`, `mailto:`, `tel:`), a site's name without one
/// (`www.a.org`, `meet.google.com/abc`), and an email address.
pub fn links(text: &str) -> Vec<Link> {
    let mut found = Vec::new();
    let mut from = 0;
    for word in text.split(ends_link) {
        let at = from;
        from = at + word.len() + text[at + word.len()..].chars().next().map_or(0, char::len_utf8);
        found.extend(link_in(word).map(|(r, url)| Link { at: at + r.start..at + r.end, url }));
    }
    found
}

/// The link a run of characters with no room in it holds.
fn link_in(word: &str) -> Option<(std::ops::Range<usize>, String)> {
    let is_scheme = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-');
    // With a scheme, from where the scheme's letters begin.
    let schemed = word.find("://").and_then(|i| {
        let start = word[..i].char_indices().rev().take_while(|(_, c)| is_scheme(*c)).last().map(|(n, _)| n)?;
        let known = !NOT_OPENED.contains(&word[start..i].to_ascii_lowercase().as_str());
        (known && word[start..].starts_with(|c: char| c.is_ascii_alphabetic())).then_some((start, i + 3))
    });
    let schemed = schemed.or_else(|| ["mailto:", "tel:"].iter().find_map(|s| word.find(s).map(|i| (i, i + s.len()))));
    if let Some((start, body)) = schemed {
        let end = start + trimmed(&word[start..]).len();
        return (end > body).then(|| (start..end, word[start..end].to_string()));
    }
    // Without one, past a bracket or a word of another writing before it
    // ("会议zoom.us/j/1").
    let start = word.char_indices().rev().take_while(|(_, c)| c.is_ascii() && !matches!(c, '(' | '[' | '{' | '\'')).last().map(|(n, _)| n)?;
    let part = trimmed(&word[start..]);
    let host_end = part.find(['/', '?', '#']).unwrap_or(part.len());
    let (head, rest) = part.split_at(host_end);
    let (who, host) = match head.split_once('@') {
        Some((who, host)) => (Some(who), host),
        None => (None, head),
    };
    let name = host.split_once(':').map_or(host, |(n, port)| if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) { n } else { host });
    let parts: Vec<&str> = name.split('.').collect();
    let whole = parts.len() >= 2 && parts.iter().all(|p| !p.is_empty() && !p.starts_with('-') && !p.ends_with('-') && p.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    let known = parts.last().is_some_and(|e| ENDINGS.contains(&e.to_ascii_lowercase().as_str()));
    if !whole || !known {
        return None;
    }
    let url = match who {
        Some(who) if rest.is_empty() && !who.is_empty() && who.bytes().all(|b| b.is_ascii_alphanumeric() || b"._%+-".contains(&b)) => format!("mailto:{part}"),
        Some(_) => return None,
        None => format!("https://{part}"),
    };
    Some((start..start + part.len(), url))
}

/// A link without the marks after it, which are the sentence's, and the
/// bracket round it, unless the link opened one itself.
fn trimmed(link: &str) -> &str {
    let mut link = link;
    while let Some(c) = link.chars().next_back() {
        let closes = c == ')' && link.matches(')').count() > link.matches('(').count();
        if !(closes || matches!(c, '.' | ',' | ';' | ':' | '!' | '?' | '\'' | ']' | '}' | '*' | '|')) {
            break;
        }
        link = &link[..link.len() - c.len_utf8()];
    }
    link
}

/// The address that calls a number, as it is written: its digits, a plus,
/// and what is keyed after it is answered (an extension after a pause, a
/// meeting's number and its #). Letters are the keys they stand on.
pub fn call_link(number: &str) -> String {
    let mut out = String::from("tel:");
    for c in number.chars() {
        match c {
            '0'..='9' | '+' | '*' | ',' => out.push(c),
            '#' => out.push_str("%23"),
            ';' => out.push(','),
            'a'..='z' | 'A'..='Z' => out.push(char::from(b"22233344455566677778889999"[(c.to_ascii_lowercase() as u8 - b'a') as usize])),
            _ => {}
        }
    }
    out
}

/// Whether the words just before a run of digits say it is no phone
/// number: a meeting's, a password, an order.
pub fn not_a_phone(before: &str) -> bool {
    const SAID: &[&str] = &["id", "passcode", "password", "pin", "code", "order", "no", "number", "ref", "reference", "ticket", "invoice", "account", "会议", "會議", "会议号", "会议id", "密码", "密碼", "口令", "验证码", "驗證碼", "学号", "工号", "单号", "订单", "订单号", "编号", "编码", "账号", "卡号", "会議id", "パスコード", "비밀번호", "코드"];
    let line = before.rsplit('\n').next().unwrap_or_default().to_lowercase();
    let line = line.trim_end_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '：' | '#' | '.' | '=' | '(' | '（' | '-' | '是' | '为'));
    // "phone number", "电话号码" are a phone's all the same.
    if ["phone number", "contact number", "mobile number", "call no", "phone no", "tel no", "number to call"].iter().any(|p| line.ends_with(p)) {
        return false;
    }
    SAID.iter().any(|w| line.strip_suffix(w).is_some_and(|rest| !w.is_ascii() || !rest.ends_with(|c: char| c.is_ascii_alphanumeric())))
}

/// The address of a place on the web's map.
pub fn map_link(place: &str) -> String {
    let words = place.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut query = String::new();
    for b in words.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => query.push(char::from(b)),
            b' ' => query.push('+'),
            _ => query.push_str(&format!("%{b:02X}")),
        }
    }
    format!("https://www.google.com/maps/search/?api=1&query={query}")
}

/// An event's place with its links: those found in it, or the whole of it
/// on the map when there are none. `on_map` is a place the calendar itself
/// has coordinates for. A call and a room in a building are nowhere on a
/// map.
pub fn place_links(place: &str, found: Vec<Link>, on_map: bool) -> Vec<Link> {
    let mapped = found.iter().any(|l| l.url.starts_with("https://www.google.com/maps/"));
    if !found.is_empty() && !mapped {
        return found;
    }
    let low = place.trim().to_lowercase();
    let call = ["zoom", "teams", "google meet", "webex", "skype", "facetime", "online", "virtual", "remote", "telephone", "phone call", "tbd", "tba", "线上", "線上", "在线", "腾讯会议", "飞书", "钉钉", "电话", "電話", "待定", "オンライン", "온라인", "en ligne", "en línea"].iter().any(|w| low.contains(w));
    let room = ["room ", "rm ", "meeting room", "conference room", "raum ", "salle ", "sala "].iter().any(|w| low.starts_with(w)) || ["room", "会议室", "會議室", "会議室", "教室", "회의실"].iter().any(|w| low.ends_with(w));
    if low.is_empty() || !on_map && !mapped && (call || room || !low.chars().any(char::is_alphabetic)) {
        return found;
    }
    let start = place.len() - place.trim_start().len();
    let name = place.trim();
    vec![Link { at: start..start + name.len(), url: map_link(name) }]
}

/// Links of two kinds in one list, in their order; where two stand over
/// each other the first list's stays.
pub fn with_links(first: Vec<Link>, more: Vec<Link>) -> Vec<Link> {
    let mut all = first;
    for l in more {
        if !all.iter().any(|f| f.at.start < l.at.end && l.at.start < f.at.end) {
            all.push(l);
        }
    }
    all.sort_by_key(|l| l.at.start);
    all
}

/// Where the words of a link begin and end while notes are read: two
/// characters no writing uses.
const OPENS: char = '\u{E000}';
const SHUTS: char = '\u{E001}';

/// Notes as they read, with the links their words are. Some calendars keep
/// them as a page's source, and what is drawn is that page's words: a break
/// where it breaks, the marks it writes as names, and a link where its
/// words are. They have no room at their ends and one empty line at most
/// between two others.
pub fn notes(raw: &str) -> (String, Vec<Link>) {
    let raw = raw.replace("\r\n", "\n").replace([OPENS, SHUTS], "");
    let (words, urls) = page_words(&raw);
    let mut lines: Vec<&str> = Vec::new();
    for l in words.trim().lines().map(str::trim_end) {
        // A rule drawn in marks (the lines of underscores a Teams or Zoom
        // invitation writes) reads as nothing; it is an empty line.
        let l = if l.trim().chars().count() >= 8 && l.trim().chars().all(|c| matches!(c, '_' | '-' | '=' | '─' | '—' | '*')) { "" } else { l };
        if !(l.trim().is_empty() && lines.last().is_some_and(|p| p.trim().is_empty())) {
            lines.push(l);
        }
    }
    let (mut text, mut found, mut from) = (String::new(), Vec::new(), 0);
    let mut urls = urls.into_iter();
    for c in lines.join("\n").chars() {
        match c {
            OPENS => from = text.len(),
            SHUTS => found.extend(urls.next().filter(|_| text.len() > from).map(|url| Link { at: from..text.len(), url })),
            c => text.push(c),
        }
    }
    (text, found)
}

/// The words of a page's source, each link's between `OPENS` and `SHUTS`,
/// and the links' addresses in their order. Anything else comes back as it
/// is.
fn page_words(raw: &str) -> (String, Vec<String>) {
    let low = raw.to_ascii_lowercase();
    if !["<br", "<p>", "<p ", "<a ", "</", "<div"].iter().any(|t| low.contains(t)) {
        return (raw.to_string(), Vec::new());
    }
    let (mut out, mut urls) = (String::new(), Vec::new());
    // The address and where its words began, while inside a link; and what
    // is inside is never shown.
    let mut inside: Option<(String, usize)> = None;
    let mut unseen = false;
    let mut rest = raw;
    while let Some(i) = rest.find('<') {
        if !unseen {
            out.push_str(&unnamed(&rest[..i]));
        }
        let Some(end) = rest[i..].find('>').map(|e| i + e).filter(|_| rest[i + 1..].starts_with(|c: char| c.is_ascii_alphabetic() || matches!(c, '/' | '!'))) else {
            out.push('<');
            rest = &rest[i + 1..];
            continue;
        };
        let tag = &rest[i + 1..end];
        let name = tag.trim_start_matches('/').split(|c: char| c.is_whitespace() || c == '/').next().unwrap_or_default().to_ascii_lowercase();
        match (name.as_str(), tag.starts_with('/')) {
            ("style" | "script" | "head" | "title", shut) => unseen = !shut,
            ("br", _) | ("p" | "div" | "li" | "ul" | "ol" | "tr" | "h1" | "h2" | "h3" | "table", true) => out.push('\n'),
            ("td", true) => out.push(' '),
            ("li", false) => out.push_str("• "),
            ("a", false) => inside = address(tag).map(|a| (a, out.len())),
            ("a", true) => {
                if let Some((url, at)) = inside.take() {
                    let words = out[at..].trim().to_string();
                    let opens = url.split_once(':').is_some_and(|(s, _)| !NOT_OPENED.contains(&s.to_ascii_lowercase().as_str()) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.')));
                    if words.is_empty() {
                        out.push_str(&url);
                    } else if opens && !url.starts_with("tel:") && !words.contains([OPENS, SHUTS]) {
                        // A number's words are found as any number's are, with
                        // what is keyed after it.
                        let room = out.len() - out[at..].trim_start().len();
                        out.insert(room, OPENS);
                        out.truncate(out.trim_end().len());
                        out.push(SHUTS);
                        urls.push(url);
                    }
                }
            }
            // Addresses in pointed brackets, as mail writes them.
            _ if tag.contains("://") || tag.contains('@') => out.push_str(tag),
            _ => {}
        }
        rest = &rest[end + 1..];
    }
    if !unseen {
        out.push_str(&unnamed(rest));
    }
    (out, urls)
}

/// The address a link's tag names.
fn address(tag: &str) -> Option<String> {
    let at = tag.to_ascii_lowercase().find("href")? + 4;
    let value = tag[at..].trim_start().strip_prefix('=')?.trim_start();
    let found = match value.chars().next()? {
        q @ ('"' | '\'') => value[1..].split(q).next()?,
        _ => value.split_whitespace().next()?,
    };
    (!found.trim().is_empty()).then(|| unnamed(found.trim()))
}

/// The marks a page's source writes as names.
fn unnamed(words: &str) -> String {
    if !words.contains('&') {
        return words.to_string();
    }
    words.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&apos;", "'").replace("&amp;", "&")
}

/// A link as a browser opens it: one written with no scheme is the web's.
/// Another scheme (`tel:`, `zoommtg:`) is left as it is.
pub fn web_link(url: &str) -> String {
    let url = url.trim();
    let scheme = url.split_once(':').is_some_and(|(s, rest)| !s.is_empty() && !s.contains(['.', '/']) && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-')) && !rest.is_empty());
    if scheme { url.to_string() } else { format!("https://{}", url.trim_start_matches('/')) }
}

/// Whether the system lets the app read a kind of thing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Access {
    /// The person has not been asked.
    Unasked,
    /// Refused, kept from the person by a profile, or given for writing alone.
    Refused,
    Given,
}

#[cfg(test)]
mod addresses {
    use super::*;

    #[test]
    fn a_calendar_followed_is_read_from_the_web() {
        assert_eq!(subscription_url("webcal://example.com/a.ics").as_deref(), Some("https://example.com/a.ics"));
        assert_eq!(subscription_url(" example.com/holidays.ics ").as_deref(), Some("https://example.com/holidays.ics"));
        assert_eq!(subscription_url("http://calendar.example.org/x?y=1").as_deref(), Some("http://calendar.example.org/x?y=1"));
        assert_eq!(subscription_url("not an address"), None);
        assert_eq!(subscription_url("ftp://example.com/a.ics"), None);
    }

    #[test]
    fn a_calendar_followed_and_not_named_takes_its_address_for_a_name() {
        assert_eq!(name_of_url("https://example.com/cal/us_holidays.ics"), "us holidays");
        assert_eq!(name_of_url("https://calendar.example.org"), "calendar.example.org");
    }
}

/// Whether every one of `words` is in one of the texts, case aside: what a
/// search finds.
pub fn matches(texts: &[Option<&str>], words: &[String]) -> bool {
    if words.is_empty() {
        return false;
    }
    // Each text in small letters once, whatever is typed, and the notes only
    // where the ones before them do not have a word.
    let mut small: Vec<String> = Vec::with_capacity(texts.len());
    let mut left = texts.iter().flatten();
    words.iter().all(|w| {
        small.iter().any(|t| t.contains(w.as_str()))
            || left.by_ref().any(|t| {
                small.push(t.to_lowercase());
                small.last().is_some_and(|t| t.contains(w.as_str()))
            })
    })
}

/// What is typed in a search, as the words it looks for.
pub fn search_words(typed: &str) -> Vec<String> {
    typed.split_whitespace().map(str::to_lowercase).collect()
}
