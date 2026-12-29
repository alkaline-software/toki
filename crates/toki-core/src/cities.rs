//! A city by its name, for the weather of a place the person names themselves.
//! MET Norway, whose forecast it is, has no search of places, so a name is
//! looked up in two: the cities of the system's table of zones, which are here
//! already, and Open-Meteo's search of GeoNames (free for an app with no
//! subscription and no advertising, with no key; the names are CC BY 4.0). The
//! words typed and the language they are to be answered in are all that is
//! sent.

use std::time::Duration;

use crate::config::City;

const URL: &str = "https://geocoding-api.open-meteo.com/v1/search";
/// The fewest letters the search answers to.
pub const LEAST: usize = 2;
/// How many cities a list of them has.
pub const MOST: usize = 7;

/// The cities of a name, the likeliest first, called and placed in `language`.
pub fn search(name: &str, language: &str, client: &str) -> Result<Vec<City>, String> {
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(20)).user_agent(client).build();
    let answer = agent.get(URL).query("name", name.trim()).query("language", language).query("count", "20").query("format", "json").call().map_err(|e| match e {
        ureq::Error::Status(code, _) => format!("Open-Meteo answered {code}"),
        e => e.to_string(),
    })?;
    parse(&answer.into_string().map_err(|e| e.to_string())?)
}

/// The search's answer read: the places people live in, whole ones, each told
/// from another of its name by its state and its country.
pub fn parse(json: &str) -> Result<Vec<City>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    // None of the name is an answer with no results in it.
    let Some(results) = v.get("results").and_then(|r| r.as_array()) else { return Ok(Vec::new()) };
    let mut out: Vec<City> = Vec::new();
    for r in results {
        let text = |k: &str| r.get(k).and_then(|x| x.as_str()).map(str::trim).filter(|s| !s.is_empty());
        let kind = text("feature_code").unwrap_or("PPL");
        // A quarter of a city, one abandoned and one gone are none.
        if !kind.starts_with("PPL") || matches!(kind, "PPLX" | "PPLQ" | "PPLH" | "PPLW") {
            continue;
        }
        let (Some(name), Some(lat), Some(lon)) = (text("name"), r.get("latitude").and_then(|x| x.as_f64()), r.get("longitude").and_then(|x| x.as_f64())) else { continue };
        let mut region: Vec<&str> = Vec::new();
        for part in [text("admin1"), text("country")].into_iter().flatten() {
            if part != name && !region.contains(&part) {
                region.push(part);
            }
        }
        let city = City { name: name.into(), region: region.join(" · "), lat, lon };
        if !out.iter().any(|c| c.name == city.name && c.region == city.region) {
            out.push(city);
        }
    }
    Ok(out)
}

/// Those at hand and those found, in one list, each city once, told by its
/// state where it was found. The search has the likeliest first; of two
/// letters it finds only the names that are those two, so there the ones at
/// hand come before.
pub fn together(typed: &str, at_hand: &[City], found: &[City]) -> Vec<City> {
    // Within some fifty kilometers a name is one city's.
    let same = |a: &City, b: &City| a.name.to_lowercase() == b.name.to_lowercase() && (a.lat - b.lat).abs() < 0.5 && (a.lon - b.lon).abs() < 0.5;
    let here = at_hand.iter().map(|h| found.iter().find(|f| same(h, f)).unwrap_or(h));
    let mut out: Vec<City> = if typed.trim().chars().count() <= LEAST { here.chain(found).cloned().collect() } else { found.iter().chain(here).cloned().collect() };
    let mut n = 0;
    while n < out.len() {
        let one = out[n].clone();
        let mut at = 0;
        out.retain(|c| { at += 1; at <= n + 1 || *c != one });
        n += 1;
    }
    out.truncate(MOST);
    out
}

/// The cities of the zones that begin with what is typed, by the name the
/// window has for each or by the zone's own (`Asia/Ho_Chi_Minh`).
pub fn at_hand(typed: &str, all: &[(String, City)]) -> Vec<City> {
    let typed = typed.trim().to_lowercase();
    if typed.is_empty() {
        return Vec::new();
    }
    let own = |zone: &str| zone.rsplit('/').next().unwrap_or("").replace('_', " ").to_lowercase();
    all.iter().filter(|(zone, c)| c.name.to_lowercase().starts_with(&typed) || typed.chars().count() >= LEAST && own(zone).starts_with(&typed)).map(|(_, c)| c.clone()).take(MOST).collect()
}

/// The zones of the system's table, each with its country's code and its
/// place.
pub fn zones(table: &str) -> Vec<(String, String, (f64, f64))> {
    table
        .lines()
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| {
            let mut cols = l.split('\t');
            let (country, _, zone) = (cols.next()?, cols.next()?, cols.next()?);
            // Its stations are no cities.
            (country != "AQ").then(|| crate::weather::place_in(l, zone).map(|at| (zone.to_string(), country.to_string(), at))).flatten()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn city(name: &str, region: &str, lat: f64, lon: f64) -> City {
        City { name: name.into(), region: region.into(), lat, lon }
    }

    #[test]
    fn a_search_is_read_as_cities() {
        let json = r#"{"results":[
            {"name":"Paris","latitude":48.85,"longitude":2.35,"feature_code":"PPLC","country":"France","admin1":"Île-de-France"},
            {"name":"Paris 15 Vaugirard","latitude":48.84,"longitude":2.3,"feature_code":"PPLX","country":"France"},
            {"name":"Paris Orly Airport","latitude":48.7,"longitude":2.4,"feature_code":"AIRP","country":"France"},
            {"name":"Paris","latitude":33.66,"longitude":-95.55,"feature_code":"PPLA2","country":"United States","admin1":"Texas"},
            {"name":"Singapore","latitude":1.29,"longitude":103.85,"feature_code":"PPLC","country":"Singapore"}
        ],"generationtime_ms":0.5}"#;
        assert_eq!(parse(json).unwrap(), [city("Paris", "Île-de-France · France", 48.85, 2.35), city("Paris", "Texas · United States", 33.66, -95.55), city("Singapore", "", 1.29, 103.85)]);
        // None of the name, and an answer that is none.
        assert_eq!(parse(r#"{"generationtime_ms":0.4}"#).unwrap(), []);
        assert!(parse("<html>").is_err());
    }

    #[test]
    fn a_city_at_hand_and_found_is_one() {
        let here = [city("Tokyo", "Japan", 35.65, 139.74), city("Toronto", "Canada", 43.65, -79.38)];
        let found = [city("Toowoomba", "Queensland · Australia", -27.56, 151.95), city("Tokyo", "Tokyo · Japan", 35.69, 139.69)];
        let names = |c: &[City]| c.iter().map(|c| format!("{} {}", c.name, c.region)).collect::<Vec<_>>();
        assert_eq!(names(&together("to", &here, &found)), ["Tokyo Tokyo · Japan", "Toronto Canada", "Toowoomba Queensland · Australia"]);
        // More letters: the search's own order, and what it lacks after.
        assert_eq!(names(&together("too", &here, &found)), ["Toowoomba Queensland · Australia", "Tokyo Tokyo · Japan", "Toronto Canada"]);
        assert_eq!(together("tokyo", &here, &[]), here);
    }

    #[test]
    fn a_zones_city_is_found_in_the_windows_words_and_its_own() {
        let table = "# comment\nAU\t-3749+14458\tAustralia/Melbourne\tVictoria\nJP\t+353916+1394441\tAsia/Tokyo\nAQ\t-6617+11031\tAntarctica/Casey\tCasey\n";
        let all: Vec<(String, City)> = zones(table).into_iter().map(|(zone, country, (lat, lon))| { let name = if country == "JP" { "东京" } else { "墨尔本" }; (zone, city(name, "", lat, lon)) }).collect();
        assert_eq!(all.len(), 2);
        let of = |typed: &str| at_hand(typed, &all).into_iter().map(|c| c.name).collect::<Vec<_>>();
        assert_eq!((of("东"), of("tok"), of("MELB "), of("x"), of(" ")), (vec!["东京".to_string()], vec!["东京".into()], vec!["墨尔本".into()], vec![], vec![]));
    }
}
