//! A calendar file (`.ics`, RFC 5545) read: the events in it, as plain
//! values, for the app to show and to write where the person says. Times are
//! kept with the clock they are told by, since only the system knows the
//! zones (`Clock`); a zone Outlook names its own way is given the name
//! everyone else has for it.

use serde::{Deserialize, Serialize};

use crate::agenda::{Every, Moment};
use crate::day::Day;

/// The clock a time in a file is told by.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Clock {
    Utc,
    /// A zone by its name (`Australia/Melbourne`).
    Zone(String),
    /// None said: the same hour wherever it is read.
    Floating,
}

/// A time as the file has it; a day alone has no clock, and its minute is 0.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct When {
    pub at: Moment,
    pub clock: Clock,
    pub whole_day: bool,
}

/// How a repeating event goes on, with what `Every` alone does not say.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    pub every: Every,
    pub interval: u32,
    /// Its weekdays, Sunday 0, each with which of the month or year it is
    /// (2 the second, -1 the last, 0 every one).
    pub days: Vec<(i8, u8)>,
    pub month_days: Vec<i8>,
    pub months: Vec<u8>,
    /// Which of those it takes (the last weekday of a month is -1 of five).
    pub picks: Vec<i32>,
    pub end: Option<End>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum End {
    After(u32),
    Until(When),
}

/// An event of a file.
#[derive(Clone, Debug, PartialEq)]
pub struct Incoming {
    pub uid: String,
    pub title: String,
    pub from: When,
    /// Its end; for one that lasts all day, its last day.
    pub to: When,
    pub location: String,
    pub notes: String,
    pub url: String,
    pub rule: Option<Rule>,
    /// The times a repeating event does not happen at.
    pub skips: Vec<When>,
    /// Minutes before it starts that it is told of.
    pub alerts: Vec<i32>,
    /// Which time of the repeating event of the same `uid` this stands for.
    pub instead_of: Option<When>,
    pub cancelled: bool,
}

/// A line of the file, whole: its name, its parameters and its value.
struct Line<'a> {
    name: String,
    params: Vec<(String, String)>,
    value: &'a str,
}

impl Line<'_> {
    fn param(&self, name: &str) -> Option<&str> {
        self.params.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }
}

/// `NAME;PARAM=a;OTHER="b:c":value`, a quoted parameter's colons its own.
fn line(text: &str) -> Option<Line<'_>> {
    let mut quoted = false;
    let colon = text.char_indices().find(|(_, c)| { quoted ^= *c == '"'; *c == ':' && !quoted })?.0;
    let (head, value) = (&text[..colon], &text[colon + 1..]);
    let mut parts = Vec::new();
    let (mut from, mut quoted) = (0, false);
    for (ix, c) in head.char_indices() {
        quoted ^= c == '"';
        if c == ';' && !quoted {
            parts.push(&head[from..ix]);
            from = ix + 1;
        }
    }
    parts.push(&head[from..]);
    let name = parts[0].trim().to_ascii_uppercase();
    let params = parts[1..].iter().filter_map(|p| p.split_once('=')).map(|(n, v)| (n.trim().to_ascii_uppercase(), v.trim_matches('"').to_string())).collect();
    Some(Line { name, params, value })
}

/// A text value with its escapes undone.
fn said(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, true) => match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            },
            (c, _) => out.push(c),
        }
    }
    out.trim().to_string()
}

fn day(s: &str) -> Option<Day> {
    let n = |from: usize, to: usize| s.get(from..to)?.parse::<u32>().ok();
    let (y, m, d) = (n(0, 4)?, n(4, 6)?, n(6, 8)?);
    let day = ((1..=12).contains(&m) && (1..=31).contains(&d)).then(|| Day::new(y as i32, m as u8, d as u8))?;
    // The thirtieth of February is no day.
    (Day::from_number(day.number()) == day).then_some(day)
}

fn when(value: &str, zone: Option<&str>) -> Option<When> {
    let value = value.trim();
    let on = day(value)?;
    let Some(time) = value.get(8..).and_then(|t| t.strip_prefix('T')) else {
        return Some(When { at: Moment { day: on, minute: 0 }, clock: Clock::Floating, whole_day: true });
    };
    let n = |from: usize, to: usize| time.get(from..to)?.parse::<u16>().ok();
    let (h, m) = (n(0, 2)?, n(2, 4)?);
    if h > 23 || m > 59 {
        return None;
    }
    let clock = if time.ends_with('Z') { Clock::Utc } else { zone.and_then(zone_name).map_or(Clock::Floating, |z| if z == "UTC" { Clock::Utc } else { Clock::Zone(z) }) };
    Some(When { at: Moment { day: on, minute: h * 60 + m }, clock, whole_day: false })
}

/// The name everyone has for a zone a file names: Windows' own names are
/// looked up, and one with a path before it (`/example.org/Europe/Paris`)
/// loses the path.
pub fn zone_name(tzid: &str) -> Option<String> {
    let tzid = tzid.trim().trim_matches('"');
    if tzid.is_empty() {
        return None;
    }
    if let Some((_, name)) = WINDOWS.iter().find(|(w, _)| w.eq_ignore_ascii_case(tzid)) {
        return Some((*name).to_string());
    }
    const AREAS: [&str; 10] = ["Africa", "America", "Antarctica", "Arctic", "Asia", "Atlantic", "Australia", "Europe", "Indian", "Pacific"];
    let parts: Vec<&str> = tzid.split('/').collect();
    if let Some(at) = parts.iter().position(|p| AREAS.contains(p)) {
        return Some(parts[at..].join("/"));
    }
    matches!(tzid, "UTC" | "GMT" | "Etc/UTC" | "Etc/GMT").then(|| "UTC".to_string())
}

/// `P1DT2H30M`, in minutes, less than none with a `-` before it.
fn length(value: &str) -> Option<i64> {
    let value = value.trim();
    let (sign, rest) = match value.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, value.strip_prefix('+').unwrap_or(value)),
    };
    let (mut all, mut number, mut any) = (0i64, String::new(), false);
    for c in rest.strip_prefix('P')?.chars() {
        match c {
            '0'..='9' => number.push(c),
            'T' => {}
            _ => {
                let n: i64 = std::mem::take(&mut number).parse().ok()?;
                let minutes = match c {
                    'W' => 7 * 1440,
                    'D' => 1440,
                    'H' => 60,
                    'M' => 1,
                    'S' => 0,
                    _ => return None,
                };
                all = all.checked_add(n.checked_mul(minutes)?)?;
                any = true;
            }
        }
    }
    any.then_some(sign * all)
}

fn after(at: Moment, minutes: i64) -> Moment {
    let all = i64::from(at.day.number()) * 1440 + i64::from(at.minute) + minutes;
    Moment { day: Day::from_number(all.div_euclid(1440) as i32), minute: all.rem_euclid(1440) as u16 }
}

fn rule(value: &str) -> Option<Rule> {
    let part = |name: &str| value.split(';').filter_map(|p| p.split_once('=')).find(|(n, _)| n.trim().eq_ignore_ascii_case(name)).map(|(_, v)| v.trim());
    let every = match part("FREQ")?.to_ascii_uppercase().as_str() {
        "DAILY" => Every::Day,
        "WEEKLY" => Every::Week,
        "MONTHLY" => Every::Month,
        "YEARLY" => Every::Year,
        _ => return None,
    };
    fn numbers<T: std::str::FromStr>(v: Option<&str>) -> Vec<T> {
        v.map(|v| v.split(',').filter_map(|n| n.trim().parse().ok()).collect()).unwrap_or_default()
    }
    let days = part("BYDAY").map(|v| v.split(',').filter_map(|d| {
        let d = d.trim();
        let cut = d.len().checked_sub(2)?;
        let weekday = ["SU", "MO", "TU", "WE", "TH", "FR", "SA"].iter().position(|w| d.get(cut..).is_some_and(|x| x.eq_ignore_ascii_case(w)))?;
        let nth = d.get(..cut)?;
        Some((if nth.is_empty() { 0 } else { nth.trim_start_matches('+').parse().ok()? }, weekday as u8))
    }).collect()).unwrap_or_default();
    let end = part("COUNT").and_then(|n| n.parse().ok()).map(End::After).or_else(|| part("UNTIL").and_then(|u| when(u, None)).map(End::Until));
    Some(Rule { every, interval: part("INTERVAL").and_then(|n| n.parse().ok()).unwrap_or(1).max(1), days, month_days: numbers(part("BYMONTHDAY")), months: numbers(part("BYMONTH")), picks: numbers(part("BYSETPOS")), end })
}

impl Rule {
    /// Whether it is no more than "every so often", with no end.
    pub fn is_plain(&self) -> bool {
        self.days.is_empty() && self.month_days.is_empty() && self.months.is_empty() && self.picks.is_empty() && self.end.is_none()
    }
}

/// The events of a calendar file, in its order. What has no start is left
/// out; a file that is no calendar has none.
pub fn read(text: &str) -> Vec<Incoming> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
    // A long line goes on in the next, which begins with a space or a tab.
    let whole = text.replace("\n ", "").replace("\n\t", "");
    let mut out: Vec<Incoming> = Vec::new();
    let mut cancels = false;
    // What the lines are in, the innermost last.
    let mut inside: Vec<String> = Vec::new();
    let mut event: Vec<Line<'_>> = Vec::new();
    let mut triggers: Vec<Line<'_>> = Vec::new();
    for l in whole.lines().filter_map(line) {
        match l.name.as_str() {
            "BEGIN" => {
                inside.push(l.value.trim().to_ascii_uppercase());
                if inside.last().is_some_and(|i| i == "VEVENT") {
                    event.clear();
                    triggers.clear();
                }
            }
            "END" => {
                if inside.pop().is_some_and(|i| i == "VEVENT") {
                    out.extend(incoming(&event, &triggers));
                }
            }
            "METHOD" if inside.len() == 1 => cancels = l.value.trim().eq_ignore_ascii_case("CANCEL"),
            _ => match inside.last().map(String::as_str) {
                Some("VEVENT") => event.push(l),
                Some("VALARM") if l.name == "TRIGGER" => triggers.push(l),
                _ => {}
            },
        }
    }
    out.iter_mut().for_each(|e| e.cancelled |= cancels);
    out
}

fn incoming(lines: &[Line<'_>], triggers: &[Line<'_>]) -> Option<Incoming> {
    let of = |name: &str| lines.iter().find(|l| l.name == name);
    let time = |l: &Line<'_>| when(l.value, l.param("TZID"));
    let text = |name: &str| of(name).map(|l| said(l.value)).unwrap_or_default();
    let from = time(of("DTSTART")?)?;
    let to = of("DTEND").and_then(time).filter(|t| t.whole_day == from.whole_day);
    let lasts = of("DURATION").and_then(|l| length(l.value)).filter(|n| *n > 0);
    let to = if from.whole_day {
        // The file's end is the day after the last.
        let days = match (&to, lasts) {
            (Some(t), _) => i64::from(t.at.day.number()) - i64::from(from.at.day.number()),
            (None, Some(n)) => n / 1440,
            (None, None) => 1,
        };
        When { at: Moment { day: Day::from_number(from.at.day.number() + (days.max(1) - 1) as i32), minute: 0 }, ..from.clone() }
    } else {
        to.unwrap_or_else(|| When { at: after(from.at, lasts.unwrap_or(0)), ..from.clone() })
    };
    let mut alerts: Vec<i32> = triggers.iter().filter(|l| l.param("RELATED") != Some("END") && l.param("VALUE") != Some("DATE-TIME")).filter_map(|l| length(l.value)).filter_map(|n| i32::try_from(-n).ok()).collect();
    alerts.dedup();
    let skips = lines.iter().filter(|l| l.name == "EXDATE").flat_map(|l| l.value.split(',').filter_map(|v| when(v, l.param("TZID")))).collect();
    // A link a file gives by itself, or the one its meeting is joined by.
    let url = Some(text("URL")).filter(|u| !u.is_empty()).or_else(|| ["X-GOOGLE-CONFERENCE", "X-MICROSOFT-SKYPETEAMSMEETINGURL"].iter().map(|n| text(n)).find(|u| !u.is_empty())).unwrap_or_default();
    Some(Incoming {
        uid: text("UID"),
        title: text("SUMMARY"),
        from,
        to,
        location: text("LOCATION"),
        notes: text("DESCRIPTION"),
        url,
        rule: of("RRULE").and_then(|l| rule(l.value)),
        skips,
        alerts,
        instead_of: of("RECURRENCE-ID").and_then(time),
        cancelled: of("STATUS").is_some_and(|l| l.value.trim().eq_ignore_ascii_case("CANCELLED")),
    })
}

/// A zone's clocks through a year, for the files that carry them: what it is
/// ahead of UTC in minutes, and each change of its clocks that year.
#[derive(Clone, Debug, PartialEq)]
pub struct Zone {
    pub name: String,
    pub offset: i32,
    pub turns: Vec<Turn>,
}

/// One change of a zone's clocks: the hour it comes at, on the clocks before
/// it, and what they are ahead of UTC before and after.
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    pub at: Moment,
    pub before: i32,
    pub after: i32,
}

/// The events as a calendar file, `name` its calendar's where it is one's
/// whole. `stamp` is when it is written, by UTC; `zones` are those the events
/// are told by.
pub fn write(name: Option<&str>, events: &[Incoming], zones: &[Zone], stamp: Moment) -> String {
    let mut out = String::new();
    let mut put = |line: String| fold(&line, &mut out);
    put("BEGIN:VCALENDAR".into());
    put("VERSION:2.0".into());
    put("PRODID:-//Alkaline Software//Toki//EN".into());
    put("CALSCALE:GREGORIAN".into());
    if let Some(name) = name {
        put(format!("X-WR-CALNAME:{}", escaped(name)));
    }
    for z in zones {
        put("BEGIN:VTIMEZONE".into());
        put(format!("TZID:{}", z.name));
        if z.turns.is_empty() {
            put("BEGIN:STANDARD".into());
            put("DTSTART:19700101T000000".into());
            put(format!("TZOFFSETFROM:{}", offset(z.offset)));
            put(format!("TZOFFSETTO:{}", offset(z.offset)));
            put("END:STANDARD".into());
        }
        for turn in &z.turns {
            let kind = if turn.after > turn.before { "DAYLIGHT" } else { "STANDARD" };
            let (nth, weekday) = Rule::place_in_month(turn.at.day);
            let rule = Rule { months: vec![turn.at.day.month], days: vec![(nth, weekday)], ..Rule::plain(Every::Year, 1) };
            put(format!("BEGIN:{kind}"));
            put(format!("DTSTART:{}", clock_text(turn.at)));
            put(format!("RRULE:{}", rule.text()));
            put(format!("TZOFFSETFROM:{}", offset(turn.before)));
            put(format!("TZOFFSETTO:{}", offset(turn.after)));
            put(format!("END:{kind}"));
        }
        put("END:VTIMEZONE".into());
    }
    for e in events {
        put("BEGIN:VEVENT".into());
        put(format!("UID:{}", e.uid));
        put(format!("DTSTAMP:{}Z", clock_text(stamp)));
        put(format!("DTSTART{}", time_text(&e.from)));
        // The file's end is the day after the last.
        let to = if e.to.whole_day { When { at: Moment { day: e.to.at.day.plus(1), minute: 0 }, ..e.to.clone() } } else { e.to.clone() };
        put(format!("DTEND{}", time_text(&to)));
        put(format!("SUMMARY:{}", escaped(&e.title)));
        for (field, text) in [("LOCATION", &e.location), ("DESCRIPTION", &e.notes)] {
            if !text.trim().is_empty() {
                put(format!("{field}:{}", escaped(text)));
            }
        }
        if !e.url.trim().is_empty() {
            put(format!("URL:{}", e.url.trim()));
        }
        if let Some(of) = &e.instead_of {
            put(format!("RECURRENCE-ID{}", time_text(of)));
        }
        if let Some(rule) = &e.rule {
            let until = match &rule.end {
                Some(End::Until(w)) => format!(";UNTIL={}", if w.whole_day { day_text(w.at.day) } else { format!("{}{}", clock_text(w.at), if w.clock == Clock::Utc { "Z" } else { "" }) }),
                _ => String::new(),
            };
            put(format!("RRULE:{}{until}", rule.text()));
        }
        for skip in &e.skips {
            put(format!("EXDATE{}", time_text(skip)));
        }
        if e.cancelled {
            put("STATUS:CANCELLED".into());
        }
        for before in &e.alerts {
            put("BEGIN:VALARM".into());
            put("ACTION:DISPLAY".into());
            put(format!("DESCRIPTION:{}", escaped(&e.title)));
            put(format!("TRIGGER:{}PT{}M", if *before > 0 { "-" } else { "" }, before.unsigned_abs()));
            put("END:VALARM".into());
        }
        put("END:VEVENT".into());
    }
    put("END:VCALENDAR".into());
    out
}

/// A line of at most 75 bytes, the rest of it on lines that begin with a
/// space, and no letter cut in two.
fn fold(line: &str, out: &mut String) {
    let mut room = 75;
    for c in line.chars() {
        if c.len_utf8() > room {
            out.push_str("\r\n ");
            room = 74;
        }
        out.push(c);
        room -= c.len_utf8();
    }
    out.push_str("\r\n");
}

fn escaped(text: &str) -> String {
    text.trim().replace("\r\n", "\n").replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n")
}

fn day_text(d: Day) -> String {
    format!("{:04}{:02}{:02}", d.year, d.month, d.day)
}

fn clock_text(m: Moment) -> String {
    format!("{}T{:02}{:02}00", day_text(m.day), m.minute / 60, m.minute % 60)
}

/// A time after its field's name, by the clock it is told by.
fn time_text(w: &When) -> String {
    match &w.clock {
        _ if w.whole_day => format!(";VALUE=DATE:{}", day_text(w.at.day)),
        Clock::Utc => format!(":{}Z", clock_text(w.at)),
        Clock::Zone(z) => format!(";TZID={z}:{}", clock_text(w.at)),
        Clock::Floating => format!(":{}", clock_text(w.at)),
    }
}

fn offset(minutes: i32) -> String {
    format!("{}{:02}{:02}", if minutes < 0 { '-' } else { '+' }, minutes.abs() / 60, minutes.abs() % 60)
}

/// Windows' names for the zones, as Outlook writes them, each with the one
/// the Unicode consortium gives it for the world.
const WINDOWS: &[(&str, &str)] = &[
    ("Dateline Standard Time", "Etc/GMT+12"),
    ("Aleutian Standard Time", "America/Adak"),
    ("Hawaiian Standard Time", "Pacific/Honolulu"),
    ("Marquesas Standard Time", "Pacific/Marquesas"),
    ("Alaskan Standard Time", "America/Anchorage"),
    ("Pacific Standard Time (Mexico)", "America/Tijuana"),
    ("Pacific Standard Time", "America/Los_Angeles"),
    ("US Mountain Standard Time", "America/Phoenix"),
    ("Mountain Standard Time (Mexico)", "America/Mazatlan"),
    ("Mountain Standard Time", "America/Denver"),
    ("Yukon Standard Time", "America/Whitehorse"),
    ("Central America Standard Time", "America/Guatemala"),
    ("Central Standard Time", "America/Chicago"),
    ("Central Standard Time (Mexico)", "America/Mexico_City"),
    ("Canada Central Standard Time", "America/Regina"),
    ("SA Pacific Standard Time", "America/Bogota"),
    ("Eastern Standard Time (Mexico)", "America/Cancun"),
    ("Eastern Standard Time", "America/New_York"),
    ("US Eastern Standard Time", "America/Indiana/Indianapolis"),
    ("Venezuela Standard Time", "America/Caracas"),
    ("Atlantic Standard Time", "America/Halifax"),
    ("Central Brazilian Standard Time", "America/Cuiaba"),
    ("SA Western Standard Time", "America/La_Paz"),
    ("Pacific SA Standard Time", "America/Santiago"),
    ("Newfoundland Standard Time", "America/St_Johns"),
    ("E. South America Standard Time", "America/Sao_Paulo"),
    ("SA Eastern Standard Time", "America/Cayenne"),
    ("Argentina Standard Time", "America/Argentina/Buenos_Aires"),
    ("Greenland Standard Time", "America/Nuuk"),
    ("Montevideo Standard Time", "America/Montevideo"),
    ("Azores Standard Time", "Atlantic/Azores"),
    ("Cape Verde Standard Time", "Atlantic/Cape_Verde"),
    ("UTC", "UTC"),
    ("GMT Standard Time", "Europe/London"),
    ("Greenwich Standard Time", "Atlantic/Reykjavik"),
    ("Morocco Standard Time", "Africa/Casablanca"),
    ("W. Europe Standard Time", "Europe/Berlin"),
    ("Central Europe Standard Time", "Europe/Budapest"),
    ("Romance Standard Time", "Europe/Paris"),
    ("Central European Standard Time", "Europe/Warsaw"),
    ("W. Central Africa Standard Time", "Africa/Lagos"),
    ("Jordan Standard Time", "Asia/Amman"),
    ("GTB Standard Time", "Europe/Bucharest"),
    ("Middle East Standard Time", "Asia/Beirut"),
    ("Egypt Standard Time", "Africa/Cairo"),
    ("E. Europe Standard Time", "Europe/Chisinau"),
    ("South Africa Standard Time", "Africa/Johannesburg"),
    ("FLE Standard Time", "Europe/Kyiv"),
    ("Israel Standard Time", "Asia/Jerusalem"),
    ("Kaliningrad Standard Time", "Europe/Kaliningrad"),
    ("Turkey Standard Time", "Europe/Istanbul"),
    ("Arabic Standard Time", "Asia/Baghdad"),
    ("Arab Standard Time", "Asia/Riyadh"),
    ("Belarus Standard Time", "Europe/Minsk"),
    ("Russian Standard Time", "Europe/Moscow"),
    ("E. Africa Standard Time", "Africa/Nairobi"),
    ("Iran Standard Time", "Asia/Tehran"),
    ("Arabian Standard Time", "Asia/Dubai"),
    ("Azerbaijan Standard Time", "Asia/Baku"),
    ("Mauritius Standard Time", "Indian/Mauritius"),
    ("Georgian Standard Time", "Asia/Tbilisi"),
    ("Caucasus Standard Time", "Asia/Yerevan"),
    ("Afghanistan Standard Time", "Asia/Kabul"),
    ("West Asia Standard Time", "Asia/Tashkent"),
    ("Ekaterinburg Standard Time", "Asia/Yekaterinburg"),
    ("Pakistan Standard Time", "Asia/Karachi"),
    ("India Standard Time", "Asia/Kolkata"),
    ("Sri Lanka Standard Time", "Asia/Colombo"),
    ("Nepal Standard Time", "Asia/Kathmandu"),
    ("Central Asia Standard Time", "Asia/Almaty"),
    ("Bangladesh Standard Time", "Asia/Dhaka"),
    ("Myanmar Standard Time", "Asia/Yangon"),
    ("SE Asia Standard Time", "Asia/Bangkok"),
    ("N. Central Asia Standard Time", "Asia/Novosibirsk"),
    ("North Asia Standard Time", "Asia/Krasnoyarsk"),
    ("China Standard Time", "Asia/Shanghai"),
    ("North Asia East Standard Time", "Asia/Irkutsk"),
    ("Singapore Standard Time", "Asia/Singapore"),
    ("W. Australia Standard Time", "Australia/Perth"),
    ("Taipei Standard Time", "Asia/Taipei"),
    ("Ulaanbaatar Standard Time", "Asia/Ulaanbaatar"),
    ("Aus Central W. Standard Time", "Australia/Eucla"),
    ("Tokyo Standard Time", "Asia/Tokyo"),
    ("Korea Standard Time", "Asia/Seoul"),
    ("Yakutsk Standard Time", "Asia/Yakutsk"),
    ("Cen. Australia Standard Time", "Australia/Adelaide"),
    ("AUS Central Standard Time", "Australia/Darwin"),
    ("E. Australia Standard Time", "Australia/Brisbane"),
    ("AUS Eastern Standard Time", "Australia/Sydney"),
    ("West Pacific Standard Time", "Pacific/Port_Moresby"),
    ("Tasmania Standard Time", "Australia/Hobart"),
    ("Vladivostok Standard Time", "Asia/Vladivostok"),
    ("Lord Howe Standard Time", "Australia/Lord_Howe"),
    ("Central Pacific Standard Time", "Pacific/Guadalcanal"),
    ("New Zealand Standard Time", "Pacific/Auckland"),
    ("Fiji Standard Time", "Pacific/Fiji"),
    ("Chatham Islands Standard Time", "Pacific/Chatham"),
    ("Tonga Standard Time", "Pacific/Tongatapu"),
    ("Samoa Standard Time", "Pacific/Apia"),
    ("Line Islands Standard Time", "Pacific/Kiritimati"),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, m: u8, d: u8, minute: u16) -> Moment {
        Moment { day: Day::new(y, m, d), minute }
    }

    fn file(event: &str) -> String {
        format!("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nBEGIN:VTIMEZONE\r\nTZID:X\r\nBEGIN:STANDARD\r\nDTSTART:19700101T000000\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\n{event}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")
    }

    #[test]
    fn an_invitation_is_read() {
        let all = read(&file("UID:1@x\r\nDTSTAMP:20261225T050000Z\r\nDTSTART:20261229T230000Z\r\nDTEND:20261230T000000Z\r\nSUMMARY:Proof meeting\\, part one\r\nDESCRIPTION:First line\\nand a long\r\n  second one\r\nLOCATION:Room 4\r\nBEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT15M\r\nDESCRIPTION:not the event's\r\nEND:VALARM"));
        assert_eq!(all.len(), 1);
        let e = &all[0];
        assert_eq!((e.title.as_str(), e.location.as_str(), e.notes.as_str()), ("Proof meeting, part one", "Room 4", "First line\nand a long second one"));
        assert_eq!((e.from.at, e.from.clock.clone(), e.to.at), (at(2026, 12, 29, 23 * 60), Clock::Utc, at(2026, 12, 30, 0)));
        assert_eq!(e.alerts, [15]);
        assert!(!e.cancelled && e.rule.is_none());
    }

    #[test]
    fn days_zones_and_lengths_are_read() {
        // Three days, whose end the file has as the day after.
        let e = &read(&file("DTSTART;VALUE=DATE:20270101\r\nDTEND;VALUE=DATE:20270104\r\nSUMMARY:Away"))[0];
        assert!(e.from.whole_day);
        assert_eq!((e.from.at.day, e.to.at.day), (Day::new(2027, 1, 1), Day::new(2027, 1, 3)));
        let e = &read(&file("DTSTART;TZID=\"AUS Eastern Standard Time\":20270105T093000\r\nDURATION:PT1H30M\r\nSUMMARY:Call"))[0];
        assert_eq!((e.from.clock.clone(), e.to.at), (Clock::Zone("Australia/Sydney".into()), at(2027, 1, 5, 11 * 60)));
        assert_eq!(zone_name("/example.org/20070129_1/Europe/Paris").as_deref(), Some("Europe/Paris"));
        assert_eq!(zone_name("Customized Time Zone"), None);
        // No end is no length, and no such day is no event.
        let e = &read(&file("DTSTART:20270105T093000\r\nSUMMARY:Moment"))[0];
        assert_eq!((e.from.at, e.from.clock.clone()), (e.to.at, Clock::Floating));
        assert!(read(&file("DTSTART:20270230T093000")).is_empty());
        assert!(read("not a calendar").is_empty());
    }

    #[test]
    fn a_repeating_event_keeps_its_rule_and_its_gaps() {
        let e = &read(&file("DTSTART;TZID=Europe/Paris:20270104T100000\r\nRRULE:FREQ=MONTHLY;INTERVAL=2;BYDAY=2TU,-1FR;COUNT=10\r\nEXDATE;TZID=Europe/Paris:20270309T100000,20270511T100000"))[0];
        let r = e.rule.clone().unwrap();
        assert_eq!((r.every, r.interval, r.days.as_slice(), r.end.clone()), (Every::Month, 2, &[(2, 2), (-1, 5)][..], Some(End::After(10))));
        assert!(!r.is_plain());
        assert_eq!(e.skips.len(), 2);
        assert_eq!(e.skips[0].clock, Clock::Zone("Europe/Paris".into()));
        assert!(rule("FREQ=WEEKLY").unwrap().is_plain());
        assert_eq!(rule("FREQ=SECONDLY"), None);
    }

    /// What is written is read back as it was, line ends, long lines and
    /// signs in the words among it.
    #[test]
    fn what_is_written_is_read_back() {
        let zone = Clock::Zone("Europe/Paris".into());
        let when = |at: Moment| When { at, clock: zone.clone(), whole_day: false };
        let weekly = Incoming {
            uid: "1@toki".into(),
            title: "Réunion; part 1, 第一部分 of a name that is rather longer than one line of a file may be".into(),
            from: when(at(2027, 1, 4, 600)),
            to: when(at(2027, 1, 4, 690)),
            location: "Room 4\\b".into(),
            notes: "One\nTwo, three".into(),
            url: "https://example.org/a,b;c".into(),
            rule: rule("FREQ=WEEKLY;BYDAY=MO,WE;UNTIL=20270301"),
            skips: vec![when(at(2027, 1, 11, 600))],
            alerts: vec![15, -540],
            instead_of: None,
            cancelled: false,
        };
        let days = Incoming { uid: "2@toki".into(), title: "Away".into(), from: When { at: at(2027, 1, 1, 0), clock: Clock::Floating, whole_day: true }, to: When { at: at(2027, 1, 3, 0), clock: Clock::Floating, whole_day: true }, location: String::new(), notes: String::new(), url: String::new(), rule: None, skips: Vec::new(), alerts: Vec::new(), instead_of: None, cancelled: false };
        let moved = Incoming { from: when(at(2027, 1, 14, 600)), to: when(at(2027, 1, 14, 690)), rule: None, skips: Vec::new(), alerts: Vec::new(), instead_of: Some(when(at(2027, 1, 13, 600))), ..weekly.clone() };
        let paris = Zone { name: "Europe/Paris".into(), offset: 60, turns: vec![Turn { at: at(2027, 3, 28, 120), before: 60, after: 120 }, Turn { at: at(2027, 10, 31, 180), before: 120, after: 60 }] };
        let all = [weekly, days, moved];
        let text = write(Some("Work"), &all, &[paris], at(2026, 12, 27, 30));
        assert!(text.split("\r\n").all(|l| l.len() <= 75) && !text.replace("\r\n", "").contains('\n'));
        assert!(text.contains("BEGIN:DAYLIGHT\r\nDTSTART:20270328T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\n"));
        assert_eq!(read(&text), all);
    }

    #[test]
    fn what_is_called_off_says_so() {
        let text = file("DTSTART:20270105T093000Z\r\nSUMMARY:Off").replace("VERSION:2.0", "VERSION:2.0\r\nMETHOD:CANCEL");
        assert!(read(&text)[0].cancelled);
        assert!(read(&file("DTSTART:20270105T093000Z\r\nSTATUS:CANCELLED"))[0].cancelled);
    }
}
