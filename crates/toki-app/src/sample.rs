//! Made-up days for a script's picture (`TOKI_GO=sample`): nothing in
//! them is the person's, and the system's calendar is not asked.

use toki_core::agenda::{Access, Due, Event, Every, Moment, Reminder, Source};
use toki_core::day::Day;

use crate::toki::Toki;

pub fn fill(toki: &mut Toki) {
    let source = |id: &str, title: &str, color: [f32; 3]| Source { id: id.into(), title: title.into(), color, writable: true };
    toki.calendars = vec![source("work", "Work", [0.16, 0.5, 0.96]), source("home", "Home", [0.2, 0.78, 0.35]), source("trips", "Trips", [0.95, 0.6, 0.07]), source("holidays", "Holidays", [0.69, 0.32, 0.87])];
    toki.lists = vec![source("errands", "Errands", [1., 0.23, 0.19]), source("bills", "Bills", [0.35, 0.34, 0.84]), source("garden", "Garden", [1., 0.8, 0.])];
    (toki.events_access, toki.reminders_access) = (Access::Given, Access::Given);
    let today = toki.today;
    let event = |source: &str, title: &str, from: (i32, u16), to: (i32, u16), all_day: bool| {
        let at = |(days, minute): (i32, u16)| Moment { day: today.plus(days), minute };
        let seconds = |(days, minute): (i32, u16)| f64::from(today.plus(days).number()) * 86400. + f64::from(minute) * 60.;
        Event { id: title.into(), source: source.into(), title: title.into(), location: None, notes: None, url: None, all_day, start: seconds(from), end: seconds(to), from: at(from), to: at(to) }
    };
    let mut plan = event("work", "Planning the spring release with the whole team", (0, 600), (0, 690), false);
    plan.location = Some("Room 4, or https://meet.example.com/abc-defg".into());
    plan.notes = Some("What is in, what waits, and who looks after which part.\n\nThe list so far: https://example.com/spring\nBring the numbers from November, the open questions about the Windows build, and a date everyone can keep.".into());
    let mut lunch = event("home", "Lunch with Ana", (0, 750), (0, 810), false);
    lunch.location = Some("12 Orchard Street".into());
    lunch.url = Some("example.com/menu".into());
    toki.events = vec![
        event("holidays", "Winter begins", (0, 0), (0, 1439), true),
        plan,
        lunch,
        event("work", "Review", (0, 900), (0, 930), false),
        event("trips", "The coast", (4, 480), (7, 1200), false),
        event("work", "Standup", (1, 570), (1, 585), false),
        event("work", "Standup", (2, 570), (2, 585), false),
        event("home", "Dentist", (2, 840), (2, 900), false),
        event("home", "Dinner", (-3, 1140), (-3, 1260), false),
        event("holidays", "New Year", (12, 0), (12, 1439), true),
    ];
    let reminder = |list: &str, title: &str, due: Option<(i32, Option<(u8, u8)>)>, repeats: Option<(Every, u32)>| {
        let due = due.map(|(days, time)| {
            let Day { year, month, day } = today.plus(days);
            Due { year, month, day, time }
        });
        Reminder { id: title.into(), source: list.into(), title: title.into(), notes: None, url: None, priority: 0, due, repeats, done: false }
    };
    let mut call = reminder("errands", "Call the library", Some((0, Some((17, 0)))), None);
    call.priority = 1;
    call.notes = Some("The book on tides is overdue by a week.".into());
    let mut stamps = reminder("errands", "Buy stamps", Some((0, None)), None);
    stamps.done = true;
    toki.reminders = vec![
        call,
        stamps,
        reminder("errands", "Find a frame for the print", None, None),
        reminder("errands", "Return the drill", Some((-5, None)), None),
        reminder("garden", "Order seeds", Some((16, None)), None),
        reminder("garden", "Water the ferns", Some((-2, None)), Some((Every::Week, 1))),
        reminder("bills", "Rent", Some((-19, None)), Some((Every::Month, 1))),
        reminder("bills", "Water and gas", Some((-40, None)), Some((Every::Month, 3))),
        reminder("bills", "Renew the passport", Some((-200, None)), Some((Every::Year, 10))),
        reminder("bills", "Home insurance", Some((40, None)), Some((Every::Year, 1))),
    ];
}
