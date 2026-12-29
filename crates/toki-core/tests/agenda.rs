//! What stands on a day and in the list of reminders, on made-up ones.

use toki_core::ics::Rule;
use toki_core::agenda::{call_link, completed, groups, home_for, in_order, links, map_link, matches, not_a_phone, notes, on_day, place_links, with_links, web_link, Due, Event, Every, Group, Item, Link, Moment, Reminder, Source};
use toki_core::almanac::{festivals, solar_term, traditional, Lunar};
use toki_core::day::Day;

const TODAY: Day = Day::new(2026, 12, 20);

fn event(id: &str, from: (Day, u16), to: (Day, u16), all_day: bool) -> Event {
    let at = |(day, minute)| Moment { day, minute };
    Event { id: id.into(), source: "a".into(), title: id.into(), location: None, notes: None, url: None, all_day, start: 0., end: 0., from: at(from), to: at(to), rule: None, instead_of: None, canceled: false, on_map: false, alerts: Vec::new(), fixed: false, zone: None, invite: None, people: Vec::new(), meeting: None }
}

fn reminder(id: &str, due: Option<(Day, Option<(u8, u8)>)>, repeats: Option<(Every, u32)>) -> Reminder {
    let due = due.map(|(d, time)| Due { year: d.year, month: d.month, day: d.day, time });
    Reminder { id: id.into(), source: "b".into(), title: id.into(), notes: None, url: None, priority: 0, due, rule: repeats.map(|(e, n)| Rule::plain(e, n)), alert: None, done: false, done_at: None }
}

fn names(items: &[Item]) -> Vec<String> {
    items.iter().map(|i| match i { Item::Event(e) => e.id.clone(), Item::Reminder(r) => r.id.clone() }).collect()
}

#[test]
fn an_event_is_on_every_day_it_touches() {
    let trip = event("trip", (TODAY, 600), (TODAY.plus(2), 720), false);
    assert_eq!((0..5).map(|n| trip.is_on(TODAY.plus(n - 1))).collect::<Vec<_>>(), [false, true, true, true, false]);
    assert_eq!(trip.hours_on(TODAY), (Some(600), None));
    assert_eq!(trip.hours_on(TODAY.plus(1)), (None, None));
    assert_eq!(trip.hours_on(TODAY.plus(2)), (None, Some(720)));
    // Over at midnight: not on the day that begins then.
    let late = event("late", (TODAY, 1320), (TODAY.plus(1), 0), false);
    assert!(late.is_on(TODAY) && !late.is_on(TODAY.plus(1)));
    assert_eq!(late.hours_on(TODAY), (Some(1320), Some(0)));
    // An all-day event ends a second before midnight, or at it.
    assert_eq!(event("day", (TODAY, 0), (TODAY, 1439), true).last_day(), TODAY);
    assert_eq!(event("day", (TODAY, 0), (TODAY.plus(1), 0), true).last_day(), TODAY);
    // One with no length at midnight is on its day.
    assert!(event("now", (TODAY, 0), (TODAY, 0), false).is_on(TODAY));
}

#[test]
fn a_day_has_what_has_no_time_first_and_then_goes_by_the_clock() {
    let events = [event("noon", (TODAY, 720), (TODAY, 780), false), event("holiday", (TODAY, 0), (TODAY, 1439), true), event("other", (TODAY.plus(1), 0), (TODAY.plus(1), 1439), true)];
    let reminders = [reminder("nine", Some((TODAY, Some((9, 0)))), None), reminder("some time", Some((TODAY, None)), None), reminder("never", None, None)];
    assert_eq!(names(&on_day(&events, &reminders, TODAY)), ["holiday", "some time", "nine", "noon"]);
}

#[test]
fn reminders_stand_in_their_groups() {
    let due = |n: i32| Some((TODAY.plus(n), None));
    let mut done = reminder("done", due(0), None);
    done.done = true;
    let list = [
        reminder("yearly", due(-30), Some((Every::Year, 1))),
        reminder("tomorrow", due(1), None),
        reminder("no day", None, None),
        reminder("yesterday", due(-1), None),
        // Due three days ago and again in four: still this week's.
        reminder("this week's", due(-3), Some((Every::Week, 1))),
        reminder("last week's", due(-7), Some((Every::Week, 1))),
        reminder("next week's", due(3), Some((Every::Week, 1))),
        // Groups MiniCalendar had no place for, and left out.
        reminder("daily", due(0), Some((Every::Day, 1))),
        reminder("three weeks", due(0), Some((Every::Week, 3))),
        done,
    ];
    let found: Vec<(Group, Vec<String>)> = groups(&list, TODAY).into_iter().map(|(g, l)| (g, l.into_iter().map(|r| r.id.clone()).collect())).collect();
    let want: Vec<(Group, Vec<&str>)> = vec![
        (Group::Once, vec!["no day", "tomorrow"]),
        (Group::Overdue, vec!["last week's", "yesterday"]),
        (Group::Each(Every::Day, 1), vec!["daily"]),
        (Group::Each(Every::Week, 1), vec!["this week's"]),
        (Group::Each(Every::Week, 3), vec!["three weeks"]),
        (Group::Each(Every::Year, 1), vec!["yearly"]),
        (Group::Later, vec!["next week's"]),
    ];
    assert_eq!(found, want.into_iter().map(|(g, l)| (g, l.into_iter().map(String::from).collect())).collect::<Vec<_>>());
}

#[test]
fn a_month_on_from_the_31st_is_a_months_last() {
    assert_eq!(Day::new(2027, 1, 31).plus_months(1), Day::new(2027, 2, 28));
    assert_eq!(Day::new(2028, 2, 29).plus_months(12), Day::new(2029, 2, 28));
    assert_eq!(Day::new(2026, 12, 20).plus_months(1), Day::new(2027, 1, 20));
    let monthly = reminder("rent", Some((Day::new(2027, 1, 31), None)), Some((Every::Month, 1)));
    assert_eq!(monthly.span(), Some((Day::new(2027, 1, 31), Day::new(2027, 2, 27))));
}

#[test]
fn links_are_found_in_what_a_person_wrote() {
    let found = |s: &str| links(s).into_iter().map(|l| s[l.at].to_string()).collect::<Vec<_>>();
    let opens = |s: &str| links(s).into_iter().map(|l| l.url).collect::<Vec<_>>();
    assert_eq!(found("Join https://zoom.us/j/1?pwd=a.b, or call."), ["https://zoom.us/j/1?pwd=a.b"]);
    assert_eq!(found("(see http://a.org/x_(y)) and https://b.org."), ["http://a.org/x_(y)", "https://b.org"]);
    assert_eq!(found("会议：https://meet.example.com/abc。谢谢"), ["https://meet.example.com/abc"]);
    assert_eq!(found("会议https://meet.example.com/abc"), ["https://meet.example.com/abc"]);
    assert_eq!(found("<https://c.org/?q=1>"), ["https://c.org/?q=1"]);
    // A site's name alone, an email, another app's link.
    assert_eq!(opens("Meet at meet.google.com/abc-defg-hij, or www.example.com."), ["https://meet.google.com/abc-defg-hij", "https://www.example.com"]);
    assert_eq!(opens("会议zoom.us/j/1（密码 22）"), ["https://zoom.us/j/1"]);
    assert_eq!(opens("Write to ana.b@example.co.uk or tel:+61-2-5550"), ["mailto:ana.b@example.co.uk", "tel:+61-2-5550"]);
    assert_eq!(opens("zoommtg://zoom.us/join?confno=1"), ["zoommtg://zoom.us/join?confno=1"]);
    assert!(found("file:///Applications/X.app javascript://x").is_empty());
    assert!(found("https:// and httpd and nothing, 3.5 kg, notes.md, e.g. this, v1.7.0, a@b, 10:30").is_empty());
}

#[test]
fn a_link_with_no_scheme_is_the_webs() {
    assert_eq!(web_link("example.com/a"), "https://example.com/a");
    assert_eq!(web_link("example.com:8080/a"), "https://example.com:8080/a");
    assert_eq!(web_link("http://example.com"), "http://example.com");
    assert_eq!(web_link("tel:123"), "tel:123");
}

/// Every word the almanac can say, over the years it is kept for, has no
/// character left in it that Traditional Chinese writes another way.
#[test]
fn the_almanacs_words_have_their_traditional_characters() {
    assert_eq!(traditional("闰腊月龙抬头谷雨惊蛰"), "閏臘月龍抬頭穀雨驚蟄");
    let mut words = std::collections::BTreeSet::new();
    for n in 0..(366 * 20) {
        let d = Day::new(2020, 1, 1).plus(n);
        words.extend(festivals(d).into_iter().map(String::from));
        words.extend(solar_term(d).map(String::from));
        words.extend(Lunar::of(d).map(|l| l.full()));
    }
    let simplified = "腊闰龙头节阳国庆劳动妇儿党军师圣诞亲树谷满种处惊蛰";
    for w in words {
        assert!(!traditional(&w).chars().any(|c| simplified.contains(c)), "{w}");
    }
}

#[test]
fn notes_kept_as_a_pages_source_read_as_its_words() {
    let read = |raw: &str| {
        let (text, links) = notes(raw);
        let links: Vec<(String, String)> = links.into_iter().map(|l| (text[l.at].to_string(), l.url)).collect();
        (text, links)
    };
    let plain = |raw: &str| read(raw).0;
    assert_eq!(plain("  a < b\r\nand c > d\n\n\n\nend \n"), "a < b\nand c > d\n\nend");
    assert_eq!(plain("One<br>two &amp; three<p>four</p>"), "One\ntwo & threefour");
    assert_eq!(plain("<html><head><style>p { x }</style></head><p>Seen</p><!-- not --></html>"), "Seen");
    assert_eq!(plain("Join<br><https://zoom.us/j/1>"), "Join\nhttps://zoom.us/j/1");
    let (text, links) = read("<p> <a href=\"https://a.org/x?a=1&amp;b=2\"> the plan </a>, <a href='file:///x'>no</a><br><br><br><a href='mailto:b@c.org'>会议</a></p>");
    assert_eq!(text, "the plan, no\n\n会议");
    assert_eq!(links, [("the plan".to_string(), "https://a.org/x?a=1&b=2".to_string()), ("会议".into(), "mailto:b@c.org".into())]);
    // Nothing a person writes is taken for where a link's words are.
    assert_eq!(read("a\u{E000}b\u{E001}"), ("ab".into(), Vec::new()));
}

#[test]
fn a_number_is_called_as_it_is_written() {
    assert_eq!(call_link("+61 2 9374 4000"), "tel:+61293744000");
    assert_eq!(call_link("(212) 555-0199;23"), "tel:2125550199,23");
    assert_eq!(call_link("+16699006833,,868#,,,,*12#"), "tel:+16699006833,,868%23,,,,*12%23");
    assert_eq!(call_link("1-800-MY-APPLE"), "tel:18006927753");
    for before in ["会议号：", "Meeting ID: ", "腾讯会议 ", "密码: ", "学号 ", "Passcode: ", "Order #"] {
        assert!(not_a_phone(before), "{before}");
    }
    for before in ["", "电话：", "Call ", "Phone number: ", "Ring David ", "会议号 1\n电话 ", "电话号码：", "paid "] {
        assert!(!not_a_phone(before), "{before}");
    }
}

#[test]
fn a_place_is_on_the_map_unless_it_is_a_call_or_a_room() {
    assert_eq!(map_link("5 Rue A,\n75004 Paris"), "https://www.google.com/maps/search/?api=1&query=5+Rue+A%2C+75004+Paris");
    assert_eq!(map_link("颐和园"), "https://www.google.com/maps/search/?api=1&query=%E9%A2%90%E5%92%8C%E5%9B%AD");
    let whole = |p: &str| place_links(p, links(p), false).into_iter().map(|l| p[l.at].to_string()).collect::<Vec<_>>();
    assert_eq!(whole(" 12 Orchard Street "), ["12 Orchard Street"]);
    assert_eq!(whole("颐和园"), ["颐和园"]);
    assert_eq!(whole("Room 4, or https://a.org/x"), ["https://a.org/x"]);
    for p in ["Room 4", "Microsoft Teams Meeting", "三楼会议室", "线上", "", "404"] {
        assert!(whole(p).is_empty(), "{p}");
    }
    assert_eq!(place_links("Room 4", Vec::new(), true).len(), 1);
}

#[test]
fn links_over_each_other_are_one() {
    let l = |at: std::ops::Range<usize>, url: &str| Link { at, url: url.into() };
    let all = with_links(vec![l(5..9, "a")], vec![l(0..4, "b"), l(8..12, "c"), l(12..14, "d")]);
    assert_eq!(all.iter().map(|l| l.url.as_str()).collect::<Vec<_>>(), ["b", "a", "d"]);
}

#[test]
fn a_repeating_due_moves_to_its_next_time() {
    let due = Due { year: 2027, month: 1, day: 31, time: Some((9, 30)) };
    assert_eq!(due.next(&Rule::plain(Every::Day, 1)), Some(Due { year: 2027, month: 2, day: 1, time: Some((9, 30)) }));
    assert_eq!(due.next(&Rule::plain(Every::Week, 2)), Some(Due { year: 2027, month: 2, day: 14, time: Some((9, 30)) }));
    assert_eq!(due.next(&Rule::plain(Every::Month, 1)), Some(Due { year: 2027, month: 2, day: 28, time: Some((9, 30)) }));
    assert_eq!(due.next(&Rule::plain(Every::Year, 3)), Some(Due { year: 2030, month: 1, day: 31, time: Some((9, 30)) }));
}

#[test]
fn calendars_stand_by_account_as_the_system_shows_them() {
    let s = |id: &str, title: &str, account: &str| Source { id: id.into(), title: title.into(), account: account.into(), ..Source::default() };
    let mut all = vec![s("f", "家庭", "iCloud"), s("w", "GWU", "GWU"), s("g", "Gmail", "Gmail"), s("fam", "Family", "Gmail"), s("i", "iCloud", "iCloud"), s("h", "Holidays", "")];
    in_order(&mut all, &[]);
    let titles: Vec<&str> = all.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["iCloud", "家庭", "Gmail", "Family", "GWU", "Holidays"]);
    // Dragged: 家庭 above iCloud, in its account alone.
    in_order(&mut all, &["f".into(), "i".into()]);
    let titles: Vec<&str> = all.iter().map(|s| s.title.as_str()).collect();
    assert_eq!(titles, ["家庭", "iCloud", "Gmail", "Family", "GWU", "Holidays"]);
}

#[test]
fn an_online_meeting_is_found_where_it_is_written() {
    let day = Day::new(2026, 12, 8);
    let mut e = event("call", (day, 480), (day, 540), false);
    assert_eq!(e.find_meeting(), None);
    e.location = Some("Microsoft Teams Meeting".into());
    e.notes = Some("Microsoft Teams meeting\nJoin: https://teams.microsoft.com/meet/2419280979574?p=rA22Wd8s\nNeed help?<https://aka.ms/JoinTeamsMeeting?omkt=en-US>".into());
    let m = e.find_meeting().unwrap();
    assert_eq!((m.service, m.url.as_str()), ("Microsoft Teams", "https://teams.microsoft.com/meet/2419280979574?p=rA22Wd8s"));
    // A page's source, its address in a tag.
    e.notes = Some("<p>Join <a href=\"https://us02web.zoom.us/j/8123456789?pwd=abc\">here</a></p>".into());
    assert_eq!(e.find_meeting().map(|m| m.service), Some("Zoom"));
    e.url = Some("https://meet.google.com/abc-defg-hij".into());
    assert_eq!(e.find_meeting().map(|m| m.url), Some("https://meet.google.com/abc-defg-hij".into()));
}

/// Found by its day or looked for in the whole list, a day has the same
/// things in the same order, also after either list changes.
#[test]
fn a_day_kept_is_the_day_looked_for() {
    use toki_core::by_day::{ByDay, Watched};
    let (mut events, mut reminders): (Watched<Event>, Watched<Reminder>) = Default::default();
    let mut n = 7i32;
    let mut next = |most: i32| {
        n = (n * 31 + 17) % 10_007;
        n % most
    };
    for i in 0..400 {
        let (from, long) = (TODAY.plus(next(120) - 60), [0, 0, 0, 1, 3, 9, 200][next(7) as usize]);
        events.push(event(&format!("e{i}"), (from, next(1440) as u16), (from.plus(long), next(1440) as u16), next(5) == 0));
        reminders.push(reminder(&format!("r{i}"), (next(4) > 0).then(|| (TODAY.plus(next(120) - 60), (next(2) == 0).then_some((9, 30)))), None));
    }
    let mut by = ByDay::default();
    let mut same = |events: &Watched<Event>, reminders: &Watched<Reminder>| {
        for d in (-80..220).map(|d| TODAY.plus(d)) {
            assert_eq!(names(&by.on(events, reminders, d)), names(&on_day(events, reminders, d)));
            let (a, b) = (d, d.plus(6));
            assert_eq!(by.several(events, reminders, a, b).iter().map(|e| &e.id).collect::<Vec<_>>(), events.iter().filter(|e| e.from.day != e.last_day() && e.from.day <= b && e.last_day() >= a).map(|e| &e.id).collect::<Vec<_>>());
        }
    };
    same(&events, &reminders);
    events.retain(|e| !e.id.ends_with('3'));
    same(&events, &reminders);
    reminders.iter_mut().for_each(|r| r.due = r.due.map(|d| Due { month: d.month % 12 + 1, day: 1, ..d }));
    same(&events, &reminders);
}

#[test]
fn what_is_ticked_off_is_found_the_last_first_with_a_day_or_none() {
    let ticked = |id: &str, due: Option<Day>, at: Option<f64>| Reminder { done: true, done_at: at, ..reminder(id, due.map(|d| (d, None)), None) };
    let all = [ticked("old", None, Some(10.)), reminder("open", None, None), ticked("new", None, Some(1e9)), ticked("untold", None, None), ticked("dated", Some(TODAY), None)];
    assert_eq!(completed(&all).iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["dated", "new", "old", "untold"]);
}

#[test]
fn something_new_never_goes_by_default_where_it_cannot_be_seen() {
    let of = |id: &str, writable: bool| Source { id: id.into(), writable, ..Default::default() };
    let all = [of("holidays", false), of("work", true), of("home", true), of("trips", true)];
    let hidden = |h: &[&str]| h.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    let home = |h: &[&str], wanted: &[Option<&str>]| home_for(&all, &hidden(h), wanted).map(|s| s.id.as_str());
    // The one chosen, else the system's own.
    assert_eq!(home(&[], &[Some("trips"), Some("home")]), Some("trips"));
    assert_eq!(home(&[], &[None, Some("home")]), Some("home"));
    // One hidden, read only or gone is passed over, for the next and then for any shown.
    assert_eq!(home(&["trips"], &[Some("trips"), Some("home")]), Some("home"));
    assert_eq!(home(&["home"], &[None, Some("home")]), Some("work"));
    assert_eq!(home(&[], &[Some("holidays"), Some("gone")]), Some("work"));
    // All of them hidden: still somewhere.
    assert_eq!(home(&["work", "home", "trips"], &[None, Some("home")]), Some("home"));
    assert_eq!(home_for(&all[..1], &[], &[None]), None);
}

#[test]
fn a_search_finds_every_word_in_any_of_the_texts() {
    let texts = [Some("Lunch with Ana"), None, Some("12 Orchard Street"), Some("Bring the PRINT")];
    let of = |words: &[&str]| matches(&texts, &words.iter().map(|w| w.to_string()).collect::<Vec<_>>());
    // In any order, a word in one text and the next in one before it.
    assert!(of(&["print", "ana"]) && of(&["orchard", "lunch", "print"]) && of(&["an", "ana"]));
    assert!(!of(&["ana", "tides"]) && !of(&["tides"]) && !of(&[]));
}
