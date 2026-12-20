//! What stands on a day and in the list of reminders, on made-up ones.

use toki_core::agenda::{groups, links, on_day, web_link, Due, Event, Every, Group, Item, Moment, Reminder};
use toki_core::almanac::{festivals, solar_term, traditional, Lunar};
use toki_core::day::Day;

const TODAY: Day = Day::new(2026, 12, 20);

fn event(id: &str, from: (Day, u16), to: (Day, u16), all_day: bool) -> Event {
    let at = |(day, minute)| Moment { day, minute };
    Event { id: id.into(), source: "a".into(), title: id.into(), location: None, notes: None, url: None, all_day, start: 0., end: 0., from: at(from), to: at(to) }
}

fn reminder(id: &str, due: Option<(Day, Option<(u8, u8)>)>, repeats: Option<(Every, u32)>) -> Reminder {
    let due = due.map(|(d, time)| Due { year: d.year, month: d.month, day: d.day, time });
    Reminder { id: id.into(), source: "b".into(), title: id.into(), notes: None, url: None, priority: 0, due, repeats, done: false }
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
    let found = |s: &str| links(s).into_iter().map(|r| s[r].to_string()).collect::<Vec<_>>();
    assert_eq!(found("Join https://zoom.us/j/1?pwd=a.b, or call."), ["https://zoom.us/j/1?pwd=a.b"]);
    assert_eq!(found("(see http://a.org/x_(y)) and https://b.org."), ["http://a.org/x_(y)", "https://b.org"]);
    assert_eq!(found("会议：https://meet.example.com/abc。谢谢"), ["https://meet.example.com/abc"]);
    assert_eq!(found("<https://c.org/?q=1>"), ["https://c.org/?q=1"]);
    assert!(found("https:// and httpd and nothing").is_empty());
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
