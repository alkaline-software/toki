//! Made-up days for a script's picture (`TOKI_GO=sample`): nothing in
//! them is the person's, and the system's calendar is not asked. `hard` adds
//! what is hardest to draw: names with no end and none, other writings,
//! notes of every shape, days with no room.

use toki_core::agenda::{Access, Due, Event, Every, Moment, Reminder, Source};
use toki_core::day::Day;
use toki_core::ics::Rule;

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
    toki.put_in_order();
    (toki.events_access, toki.reminders_access) = (Access::Given, Access::Given);
    let today = toki.today;
    let event = |source: &str, title: &str, from: (i32, u16), to: (i32, u16), all_day: bool| {
        let at = |(days, minute): (i32, u16)| Moment { day: today.plus(days), minute };
        let seconds = |from: (i32, u16)| crate::sys::at(at(from));
        Event { id: title.into(), source: source.into(), title: title.into(), location: None, notes: None, url: None, all_day, start: seconds(from), end: seconds(to), from: at(from), to: at(to), rule: None, instead_of: None, canceled: false, on_map: false, alerts: Vec::new(), fixed: source == "holidays", zone: Some(crate::sys::shown_zone()), invite: None, people: Vec::new(), meeting: None }
    };
    let mut plan = event("work", "Planning the spring release with the whole team", (0, 600), (0, 690), false);
    plan.location = Some("Room 4, or https://meet.example.com/abc-defg".into());
    plan.notes = Some("What is in, what waits, and who looks after which part.\n\nThe list so far: https://example.com/spring\nBring the numbers from November, the open questions about the Windows build, and a date everyone can keep.".into());
    let mut lunch = event("home", "Lunch with Ana", (0, 750), (0, 810), false);
    lunch.location = Some("12 Orchard Street".into());
    lunch.url = Some("example.com/menu".into());
    // A meeting the person was asked to, held on Teams, with its people.
    let mut review = event("work", "Review", (0, 900), (0, 930), false);
    review.location = Some("Microsoft Teams Meeting".into());
    review.notes = Some("Agenda\n- Intros\n- What shipped\n- Next steps\n\nMicrosoft Teams meeting\nJoin: https://teams.microsoft.com/meet/2419280979574?p=rA22Wd8s\nMeeting ID: 241 928 097 957 4\nPasscode: gP6sk2DW\nNeed help?<https://aka.ms/JoinTeamsMeeting?omkt=en-US>".into());
    review.alerts = vec![15];
    review.fixed = true;
    review.invite = Some(toki_core::agenda::Invite { reply: toki_core::agenda::Reply::Waiting, from: Some("Sadie Bender".into()) });
    let person = |name: &str, reply: toki_core::agenda::Reply, organizer: bool, me: bool| toki_core::agenda::Person { name: name.into(), address: None, reply, organizer, me };
    {
        use toki_core::agenda::Reply::*;
        review.people = vec![person("Sadie Bender", Accepted, true, false), person("Kyle Wilson", Accepted, false, false), person("Jun Park", Maybe, false, false), person("You", Waiting, false, true), person("Mia Chen", Declined, false, false)];
    }
    *toki.events = vec![
        event("holidays", "Winter begins", (0, 0), (0, 1439), true),
        plan,
        lunch,
        review,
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
        Reminder { id: title.into(), source: list.into(), title: title.into(), notes: None, url: None, priority: 0, due, rule: repeats.map(|(e, n)| Rule::plain(e, n)), alert: None, done: false, done_at: None }
    };
    let mut call = reminder("errands", "Call the library", Some((0, Some((17, 0)))), None);
    call.priority = 1;
    call.notes = Some("The book on tides is overdue by a week.".into());
    let mut stamps = reminder("errands", "Buy stamps", Some((0, None)), None);
    stamps.done = true;
    *toki.reminders = vec![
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
    for e in toki.events.iter_mut() {
        e.meeting = e.find_meeting();
    }
    weather(toki);
}

/// What a calendar may hold and seldom does.
pub fn hard(toki: &mut Toki) {
    let today = toki.today;
    let Some(plain) = toki.events.iter().find(|e| e.title == "Review").cloned() else { return };
    let mut add = |title: &str, source: &str, from: (i32, u16), to: (i32, u16), change: &dyn Fn(&mut Event)| {
        let at = |(days, minute): (i32, u16)| Moment { day: today.plus(days), minute };
        let seconds = |from: (i32, u16)| crate::sys::at(at(from));
        let mut e = Event { id: format!("hard-{}", toki.events.len()), source: source.into(), title: title.into(), start: seconds(from), end: seconds(to), from: at(from), to: at(to), location: None, notes: None, alerts: Vec::new(), fixed: false, invite: None, people: Vec::new(), ..plain.clone() };
        change(&mut e);
        e.meeting = e.find_meeting();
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
        e.rule = Some(Rule::plain(Every::Year, 1));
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
        toki.reminders.push(Reminder { id, title: title.into(), due: Some(due), rule: repeats.map(|(e, n)| Rule::plain(e, n)), notes: notes.map(String::from), priority: 0, ..plain.clone() });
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

/// So many reminders ticked off, the last ones first, one in two with no day.
pub fn ticked(toki: &mut Toki, n: usize) {
    let Some(r) = toki.reminders.first().cloned() else { return };
    let today = toki.today;
    let now = crate::sys::now();
    toki.reminders.extend((0..n).map(|i| {
        let day = today.plus(-(i as i32 % 1500));
        let due = (i % 2 == 0).then_some(Due { year: day.year, month: day.month, day: day.day, time: None });
        Reminder { id: format!("ticked-{i}"), title: format!("Ticked {i}, 事项"), due, done: true, done_at: Some(now - i as f64 * 3600.), rule: None, ..r.clone() }
    }));
    toki.arrange();
}

/// Made-up weather for nine days from now: an hour a step for two days
/// and a half, then six, through clear, cloud, rain and a storm.
fn weather(toki: &mut Toki) {
    use toki_core::weather::{Forecast, Step};
    let now = crate::sys::now() as i64;
    let start = now - now.rem_euclid(3600);
    let skies = ["partlycloudy", "rain", "clearsky", "lightrain", "cloudy", "heavyrainandthunder", "fair", "fog", "partlycloudy", "clearsky"];
    let mut steps = Vec::new();
    let mut at = start;
    while at < start + 9 * 86400 {
        let m = crate::sys::moment(at as f64);
        let n = (m.day.number() - toki.today.number()).clamp(0, 9) as usize;
        let hour = f32::from(m.minute) / 60.;
        // Coolest at five in the morning, warmest at three in the afternoon.
        let swing = ((hour - 15.) / 24. * std::f32::consts::TAU).cos();
        let base = [24., 18., 27., 20., 21., 19., 25., 17., 23., 29.][n];
        let sky = skies[n];
        let night = !(6. ..21.).contains(&hour);
        let symbol = if matches!(sky, "partlycloudy" | "clearsky" | "fair") { format!("{sky}_{}", if night { "night" } else { "day" }) } else { sky.to_string() };
        let hours = if at < start + 60 * 3600 { 1 } else { 6 };
        let rain = match sky { "rain" => 0.8, "lightrain" => 0.3, "heavyrainandthunder" => 3.5, _ => 0. } * f32::from(hours);
        steps.push(Step { at, hours, temp: base + 5. * swing, feels: Some(base + 5. * swing - 1.), symbol: Some(symbol), rain, chance: None, wind: 3. + (n as f32 % 3.) * 2., humidity: Some(55. + 10. * (n as f32 % 3.)), uv: Some(if night { 0. } else { 9. * swing.max(0.) }), high: None, low: None });
        at += i64::from(hours) * 3600;
    }
    let w = &mut toki.main.weather;
    (w.forecast, w.sample, w.loaded) = (Some(std::sync::Arc::new(Forecast { lat: 0., lon: 0., fetched: now, expires: now + 86400, modified: None, steps })), true, true);
    // A southern year by month: this year's to the month under way, and
    // the ten before's a little cooler in winter.
    let usual = [(26., 15.5), (25.3, 15.1), (24.2, 14.7), (20.3, 12.2), (16.6, 9.6), (13.6, 7.5), (13., 6.7), (13.9, 7.1), (16.1, 8.1), (18.7, 9.7), (20.9, 11.7), (23.6, 13.2)];
    let this = [(27., 15.1), (26.3, 14.8), (23.4, 14.6), (21.2, 12.2), (17.9, 11.1), (15.2, 9.1), (13.5, 7.4), (14.5, 8.), (17.3, 9.5), (20.3, 10.8), (20.7, 11.8), (23.8, 13.3)];
    let month = usize::from(toki.today.month);
    let today = toki.today;
    // The days gone this month: the last three as the forecast said them,
    // the ones before measured, one of them with no sky (NASA's alone).
    let skies_gone = ["clearsky", "rain", "cloudy", "partlycloudy", "lightrain", "fair"];
    w.record = Some(toki_core::weather::Record {
        lat: 0.,
        lon: 0.,
        // The day before yesterday neither saw: NASA's measures not in yet.
        days: (1..today.day as i32)
            .filter(|n| *n != today.day as i32 - 2)
            .map(|n| {
                let day = toki_core::day::Day::new(today.year, today.month, n as u8);
                let age = today.number() - day.number();
                let sky = skies_gone[n as usize % skies_gone.len()];
                toki_core::weather::Kept { day: day.number(), high: 19. + (n % 7) as f32 * 2., low: 11. + (n % 5) as f32, symbol: (n % 9 != 0).then(|| sky.to_string()), rain: if sky.contains("rain") { 2.5 + (n % 3) as f32 } else { 0. }, measured: age > 3, wind: Some(3. + (n % 4) as f32), humidity: (age > 3).then_some(55. + (n % 6) as f32 * 4.), uv: (age <= 3).then_some(7.), ..Default::default() }
            })
            .collect(),
    });
    w.record_read = true;
    w.climate = Some(toki_core::weather::Climate {
        lat: 0.,
        lon: 0.,
        year: today.year,
        fetched: today.number(),
        this: this.iter().enumerate().map(|(i, v)| (i < month).then_some(*v)).collect(),
        usual: usual.iter().map(|v| Some(*v)).collect(),
        usual_at: today.number(),
        days: Vec::new(),
    });
}
