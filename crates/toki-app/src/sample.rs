//! Made-up days for a script's picture (`TOKI_GO=sample`): nothing in
//! them is the person's, and the system's calendar is not asked. `hard` adds
//! what is hardest to draw: names with no end and none, other writings,
//! notes of every shape, days with no room.

use toki_core::agenda::{Access, Due, Event, Every, Moment, Reminder, Source};
use toki_core::day::Day;

use crate::toki::Toki;

pub fn fill(toki: &mut Toki) {
    let source = |id: &str, title: &str, color: [f32; 3]| Source { id: id.into(), title: title.into(), color, writable: true, account: if matches!(id, "holidays" | "trips") { "Google" } else { "iCloud" }.into(), account_id: if matches!(id, "holidays" | "trips") { "google" } else { "icloud" }.into(), can_share: !matches!(id, "holidays" | "trips"), ..Default::default() };
    toki.calendars = vec![source("work", "Work", [0.16, 0.5, 0.96]), source("home", "Home", [0.2, 0.78, 0.35]), source("trips", "Trips", [0.95, 0.6, 0.07]), source("holidays", "Holidays", [0.69, 0.32, 0.87])];
    // One followed at an address, one shared by the person, one shared
    // with them.
    if let Some(h) = toki.calendars.iter_mut().find(|s| s.id == "holidays") {
        (h.subscribed, h.writable, h.url, h.account, h.account_id) = (true, false, Some("https://calendars.example.com/holidays.ics".into()), "Subscriptions".into(), "subscribed".into());
    }
    if let Some(h) = toki.calendars.iter_mut().find(|s| s.id == "home") {
        h.can_publish = true;
        h.notes = Some("The family's days.".into());
        h.sharees = vec![
            toki_core::agenda::Sharee { name: Some("Ana Ruiz".into()), address: "ana@example.com".into(), edits: true, status: toki_core::agenda::Answer::Accepted },
            toki_core::agenda::Sharee { name: None, address: "ben@example.com".into(), edits: false, status: toki_core::agenda::Answer::Waiting },
        ];
    }
    if let Some(h) = toki.calendars.iter_mut().find(|s| s.id == "trips") {
        (h.owner, h.can_share) = (Some("Sam Lee".into()), false);
    }
    toki.lists = vec![source("errands", "Errands", [1., 0.23, 0.19]), source("bills", "Bills", [0.35, 0.34, 0.84]), source("garden", "Garden", [1., 0.8, 0.])];
    (toki.events_access, toki.reminders_access) = (Access::Given, Access::Given);
    let today = toki.today;
    let event = |source: &str, title: &str, from: (i32, u16), to: (i32, u16), all_day: bool| {
        let at = |(days, minute): (i32, u16)| Moment { day: today.plus(days), minute };
        let seconds = |(days, minute): (i32, u16)| f64::from(today.plus(days).number()) * 86400. + f64::from(minute) * 60.;
        Event { id: title.into(), source: source.into(), title: title.into(), location: None, notes: None, url: None, all_day, start: seconds(from), end: seconds(to), from: at(from), to: at(to), repeats: None, canceled: false, on_map: false, alert: None, fixed: false }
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

/// What a calendar may hold and seldom does.
pub fn hard(toki: &mut Toki) {
    let today = toki.today;
    let Some(plain) = toki.events.iter().find(|e| e.title == "Review").cloned() else { return };
    let mut add = |title: &str, source: &str, from: (i32, u16), to: (i32, u16), change: &dyn Fn(&mut Event)| {
        let at = |(days, minute): (i32, u16)| Moment { day: today.plus(days), minute };
        let seconds = |(days, minute): (i32, u16)| f64::from(today.plus(days).number()) * 86400. + f64::from(minute) * 60.;
        let mut e = Event { id: format!("hard-{}", toki.events.len()), source: source.into(), title: title.into(), start: seconds(from), end: seconds(to), from: at(from), to: at(to), ..plain.clone() };
        change(&mut e);
        toki.events.push(e);
    };
    add("Donaudampfschifffahrtselektrizitätenhauptbetriebswerkbauunterbeamtengesellschaftsversammlungsprotokollführervertretung", "work", (0, 540), (0, 600), &|e| e.location = Some("https://example.com/a/very/long/path/that/never/breaks/anywhere/because/it/is/one/word/and/goes/on?and=on&and=on#end".into()));
    add("", "home", (0, 600), (0, 600), &|_| {});
    add("👩‍👩‍👧‍👦 家庭聚餐 🎂 1️⃣ 生日快乐！\n带礼物", "trips", (0, 1080), (1, 90), &|e| {
        e.location = Some("鼎泰丰\n上海市浦东新区世纪大道100号环球金融中心".into());
        e.notes = Some("订位电话：021-5047 8882，找王经理 138 0013 8000。\n会议号：868 1234 5678 密码：123456\n菜单见 www.example.cn/menu，有事写信给 wang.li@example.com".into());
    });
    add("اجتماع الفريق مع مدير المشروع", "holidays", (0, 660), (0, 720), &|_| {});
    add("Called off: the yearly review", "work", (0, 780), (0, 840), &|e| {
        e.canceled = true;
        e.repeats = Some((Every::Year, 1));
        e.location = Some("Microsoft Teams Meeting".into());
        e.notes = Some("<html><body><p>Join on your computer</p><a href=\"https://teams.microsoft.com/l/meetup-join/19%3ameeting\">Click here to join</a><br>Meeting ID: 289 441 123 45<br>Or call in (audio only)<br><a href=\"tel:+61283185999\">+61 2 8318 5999</a>,,289441#&nbsp;&nbsp;Australia, Sydney</body></html>".into());
    });
    add("Sabbatical", "trips", (-200, 0), (165, 1439), &|e| e.all_day = true);
    add("Everything that was ever said", "home", (0, 1200), (0, 1260), &|e| {
        e.location = Some("48 Pirrama Rd, Pyrmont NSW 2009, Australia".into());
        e.notes = Some((1..=120).map(|n| format!("{n}. A line of the notes, with a number to call, (212) 555-01{:02}, and a site, https://example.com/{n}.", n % 100)).collect::<Vec<_>>().join("\n"));
    });
    let Some(plain) = toki.reminders.first().cloned() else { return };
    let day = |days: i32| {
        let Day { year, month, day } = today.plus(days);
        Due { year, month, day, time: None }
    };
    let mut add = |title: &str, due: Due, repeats: Option<(Every, u32)>, notes: Option<&str>| {
        let id = format!("hard-{}", toki.reminders.len());
        toki.reminders.push(Reminder { id, title: title.into(), due: Some(due), repeats, notes: notes.map(String::from), priority: 0, ..plain.clone() });
    };
    add("🐱 狂犬疫苗", day(404), Some((Every::Year, 1)), Some("有效期1年"));
    add("🐱 猫三联疫苗", Due { time: Some((22, 30)), ..day(805) }, Some((Every::Year, 3)), Some("有效期3年"));
    add("Take the long medicine whose name nobody at the pharmacy has ever managed to say out loud twice in a row", Due { time: Some((23, 59)), ..day(0) }, Some((Every::Day, 1)), None);
    add("", day(-1), Some((Every::Day, 1)), None);
    toki.calendars.extend((0..14).map(|n| Source { id: format!("many-{n}"), title: if n == 3 { "A calendar somebody gave a whole sentence for its name".into() } else { format!("Team {n}") }, color: [n as f32 / 14., 0.5, 1. - n as f32 / 14.], writable: true, account: "Exchange – pingu@example.com".into(), account_id: "exchange".into(), ..Default::default() }));
}

/// So many of each, for a measure of a busy day.
pub fn crowd(toki: &mut Toki, n: usize) {
    let (Some(e), Some(r)) = (toki.events.get(1).cloned(), toki.reminders.first().cloned()) else { return };
    toki.events.extend((0..n).map(|i| Event { id: format!("crowd-{i}"), title: format!("Meeting {i}, 会议"), ..e.clone() }));
    toki.reminders.extend((0..n).map(|i| Reminder { id: format!("crowd-{i}"), title: format!("Errand {i}, 事项"), ..r.clone() }));
    toki.arrange();
}
