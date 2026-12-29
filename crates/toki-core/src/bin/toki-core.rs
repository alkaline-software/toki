//! The core from a terminal: each part run without the window, by a
//! person or an agent. A product adds a subcommand for each part it has.

use toki_core::{almanac, cities, config::Config, day::Day, paths, update, weather};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match args.first().map(String::as_str) {
        Some("paths") => {
            println!("home    {}", paths::root().display());
            println!("config  {}", paths::config_file().display());
            println!("state   {}", paths::state_dir().display());
            println!("cache   {}", paths::cache_dir().display());
            0
        }
        Some("config") => {
            println!("{}", serde_json::to_string_pretty(&Config::load()).unwrap_or_default());
            0
        }
        Some("almanac") => {
            // A line a day, for a check against another calendar.
            let year = |n: usize| args.get(n).and_then(|y| y.parse::<i32>().ok());
            let from = year(1).unwrap_or(2026);
            let (mut day, end) = (Day::new(from, 1, 1), Day::new(year(2).unwrap_or(from) + 1, 1, 1));
            let mut out = String::new();
            while day < end {
                let l = almanac::Lunar::of(day).map_or(String::from("-"), |l| format!("{}{}-{}", if l.leap { "L" } else { "" }, l.month, l.day));
                out += &format!("{:04}-{:02}-{:02} {l} {} {}\n", day.year, day.month, day.day, almanac::solar_term(day).unwrap_or("-"), almanac::festivals(day).join(","));
                day = day.plus(1);
            }
            print!("{out}");
            0
        }
        Some("weather") => {
            // A zone's forecast fetched and summed by day, in UTC: a check
            // that the answer is read, nothing kept.
            let zone = args.get(1).map_or("Australia/Melbourne", String::as_str);
            let Some(place) = weather::place_of(zone) else {
                eprintln!("toki-core: no place for {zone}");
                std::process::exit(2);
            };
            match weather::fetch(place, None, &format!("Toki/{} github.com/{}", update::current_version(), update::REPO)) {
                Ok(Some(f)) => {
                    println!("{zone} at {:.2},{:.2}: {} steps, kept {} s", f.lat, f.lon, f.steps.len(), f.expires - f.fetched);
                    for d in weather::days(&f.steps, |at| (Day::from_number(at.div_euclid(86400) as i32), (at.rem_euclid(86400) / 60) as u16)) {
                        println!("{:04}-{:02}-{:02} {:>5.1} {:>5.1} {:>5.1} mm {:<14} {:?}", d.day.year, d.day.month, d.day.day, d.low, d.high, d.rain, d.symbol.unwrap_or_default(), weather::sun(d.day, place).map(|(a, b)| (a, b)));
                    }
                    0
                }
                Ok(None) => 0,
                Err(e) => {
                    eprintln!("toki-core: {e}");
                    1
                }
            }
        }
        Some("cities") => {
            // The search of cities asked for a name, in a language.
            let name = args.get(1).map_or("Melbourne", String::as_str);
            match cities::search(name, args.get(2).map_or("en", String::as_str), &format!("Toki/{} github.com/{}", update::current_version(), update::REPO)) {
                Ok(found) => {
                    for c in found {
                        println!("{:>7.2} {:>7.2}  {}  {}", c.lat, c.lon, c.name, c.region);
                    }
                    0
                }
                Err(e) => {
                    eprintln!("toki-core: {e}");
                    1
                }
            }
        }
        Some("climate") => {
            // A zone's year by month, this year's and the ten before's.
            let zone = args.get(1).map_or("Australia/Melbourne", String::as_str);
            let Some(place) = weather::place_of(zone) else {
                eprintln!("toki-core: no place for {zone}");
                std::process::exit(2);
            };
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let today = Day::from_number((now / 86400) as i32);
            match weather::fetch_climate(place, today, None, &format!("Toki/{} github.com/{}", update::current_version(), update::REPO)) {
                Ok(c) => {
                    println!("{} days measured, {} with cloud, the last {:?}", c.days.len(), c.days.iter().filter(|k| k.cloud.is_some()).count(), c.days.last().map(|k| (Day::from_number(k.day), k.high, k.low, k.rain, k.wind, k.humidity, k.sky())));
                    for m in 0..12 {
                        let f = |x: Option<(f32, f32)>| x.map_or("    -      -".into(), |(h, l)| format!("{h:>5.1} {l:>5.1}"));
                        println!("{:>2}  this {}  usual {}", m + 1, f(c.this[m]), f(c.usual[m]));
                    }
                    0
                }
                Err(e) => {
                    eprintln!("toki-core: {e}");
                    1
                }
            }
        }
        Some("update") => match update::latest() {
            Ok(latest) => {
                let now = update::current_version();
                println!("this {now}, newest {latest}{}", if update::is_newer(&latest, now) { ", newer" } else { "" });
                0
            }
            Err(e) => {
                eprintln!("toki-core: {e}");
                1
            }
        },
        Some("--try-update") => {
            // The download and the swap on a throwaway copy of the bundle,
            // so the steps can be checked without replacing the installed app.
            let (Some(version), Some(bundle)) = (args.get(1), args.get(2)) else {
                eprintln!("usage: toki-core --try-update <version> <copy of Toki.app>");
                std::process::exit(2);
            };
            match update::download(version, &|done, total| eprint!("\r{done} of {}", total.map_or("?".into(), |t| t.to_string()))).and_then(|f| update::install_into(&f, Some(std::path::Path::new(bundle)))) {
                Ok(()) => 0,
                Err(e) => {
                    eprintln!("\ntoki-core: {e}");
                    1
                }
            }
        }
        _ => {
            eprintln!("usage: toki-core paths | config | almanac [from year] [to year] | weather [zone] | climate [zone] | cities <name> [language] | update | --try-update <version> <bundle>");
            2
        }
    };
    std::process::exit(code);
}
