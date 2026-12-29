//! The weather at a place: MET Norway's forecast (api.met.no, Locationforecast
//! 2.0), free for any use under CC BY 4.0, with no key. Its terms ask that a
//! client name itself in its User-Agent, keep what it was given until the
//! answer's Expires, ask again with If-Modified-Since, and send no more than
//! four decimals of a place (two are sent: about a kilometer).
//!
//! The place is the city the person chose (`cities.rs`), else that of the time
//! zone the calendar is shown in, from the system's own table of zones
//! (`zone.tab`): no permission is asked for and nothing finer than a city
//! leaves the Mac. Sunrise and sunset are reckoned
//! here, with nothing asked of the network.
//!
//! What is kept: each step of the forecast (an hour for the first two or three
//! days, six hours after, about nine days in all), in `cache/weather.json`.

use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::day::Day;
use crate::paths;

const URL: &str = "https://api.met.no/weatherapi/locationforecast/2.0/complete";

/// One step of the forecast: what it is at its start, and over the hour or
/// the six hours after.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// Its start, in seconds from 1970 (UTC).
    pub at: i64,
    /// How many hours it speaks for: 1, or 6 further on.
    pub hours: u8,
    /// °C at its start.
    pub temp: f32,
    /// °C as it feels at its start, where given.
    pub feels: Option<f32>,
    /// MET Norway's symbol for the hours after: `partlycloudy_day`, `rain`.
    pub symbol: Option<String>,
    /// Rain, snow or sleet over its hours, in mm.
    pub rain: f32,
    /// The chance of any, in %, where the model gives one (near Norway).
    pub chance: Option<f32>,
    /// m/s at its start.
    pub wind: f32,
    pub humidity: Option<f32>,
    /// The UV index under a clear sky at its start.
    pub uv: Option<f32>,
    /// °C, the warmest and coldest over the six hours after, where given.
    pub high: Option<f32>,
    pub low: Option<f32>,
}

/// A forecast fetched, and what its answer said of keeping it.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Forecast {
    /// The place it is for, as asked: two decimals.
    pub lat: f64,
    pub lon: f64,
    /// When it was fetched, and until when it may be kept, in seconds.
    pub fetched: i64,
    pub expires: i64,
    /// The answer's Last-Modified, sent back as If-Modified-Since.
    pub modified: Option<String>,
    pub steps: Vec<Step>,
}

impl Forecast {
    fn path() -> std::path::PathBuf {
        paths::cache_dir().join("weather.json")
    }

    /// The one kept, if any.
    pub fn load() -> Option<Self> {
        paths::read_json(&Self::path()).and_then(|v| serde_json::from_value(v).ok())
    }

    pub fn save(&self) -> std::io::Result<()> {
        paths::ensure_dirs()?;
        paths::write_json(&Self::path(), &serde_json::to_value(self)?)
    }

    /// Whether it is for this place.
    pub fn is_for(&self, (lat, lon): (f64, f64)) -> bool {
        (self.lat - round2(lat)).abs() < 1e-6 && (self.lon - round2(lon)).abs() < 1e-6
    }

    /// The step that speaks for this moment: the last to start at or before
    /// it, within its hours.
    pub fn at(&self, now: i64) -> Option<&Step> {
        self.steps.iter().rev().find(|s| s.at <= now && now < s.at + i64::from(s.hours) * 3600)
    }
}

fn round2(x: f64) -> f64 {
    (x * 100.).round() / 100.
}

/// The forecast for a place fetched; when the one kept (its Last-Modified
/// sent) is still the latest, that one, kept until the new Expires.
pub fn fetch(place: (f64, f64), kept: Option<&Forecast>, client: &str) -> Result<Option<Forecast>, String> {
    let (lat, lon) = (round2(place.0), round2(place.1));
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(30)).user_agent(client).build();
    let mut ask = agent.get(URL).query("lat", &format!("{lat:.2}")).query("lon", &format!("{lon:.2}"));
    if let Some(m) = kept.filter(|k| k.is_for(place)).and_then(|k| k.modified.as_deref()) {
        ask = ask.set("If-Modified-Since", m);
    }
    let now = now();
    let response = match ask.call() {
        Ok(r) => r,
        Err(ureq::Error::Status(code, _)) => return Err(format!("MET Norway answered {code}")),
        Err(e) => return Err(e.to_string()),
    };
    // Kept for as long as the answer says, and never asked again sooner
    // than ten minutes, whatever it says.
    let expires = response.header("Expires").and_then(http_date).unwrap_or(now + 1800).max(now + 600);
    // The one kept is the latest: kept again until the new Expires.
    if response.status() == 304 {
        return Ok(kept.map(|k| Forecast { expires, ..k.clone() }));
    }
    let modified = response.header("Last-Modified").map(String::from);
    let text = response.into_string().map_err(|e| e.to_string())?;
    let steps = parse(&text)?;
    Ok(Some(Forecast { lat, lon, fetched: now, expires, modified, steps }))
}

fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// MET Norway's answer read: each step of its timeseries.
pub fn parse(json: &str) -> Result<Vec<Step>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let series = v.pointer("/properties/timeseries").and_then(|s| s.as_array()).ok_or("no timeseries in the answer")?;
    let f = |v: &serde_json::Value, p: &str| v.pointer(p).and_then(|x| x.as_f64()).map(|x| x as f32);
    let mut steps = Vec::new();
    for (i, s) in series.iter().enumerate() {
        let Some(at) = s.get("time").and_then(|t| t.as_str()).and_then(iso_time) else { continue };
        let d = &s["data"];
        let Some(temp) = f(d, "/instant/details/air_temperature") else { continue };
        // It speaks until the next step: an hour where the model has hours,
        // six after. Its hour's numbers where the next is an hour on, or
        // where it has no six; else its six's.
        let next = series.get(i + 1).and_then(|n| n.get("time")).and_then(|t| t.as_str()).and_then(iso_time);
        let has = |k: &str| d.get(k).is_some();
        let gap = next.map_or(if has("next_1_hours") { 1 } else { 6 }, |n| ((n - at) / 3600).clamp(1, 6)) as u8;
        let span = if has("next_1_hours") && (gap == 1 || !has("next_6_hours")) { "next_1_hours" } else { "next_6_hours" };
        let hours = gap;
        let symbol = d.pointer(&format!("/{span}/summary/symbol_code")).or_else(|| d.pointer("/next_1_hours/summary/symbol_code")).or_else(|| d.pointer("/next_6_hours/summary/symbol_code")).and_then(|x| x.as_str()).map(String::from);
        steps.push(Step {
            at,
            hours,
            temp,
            feels: f(d, "/instant/details/apparent_air_temperature"),
            symbol,
            rain: f(d, &format!("/{span}/details/precipitation_amount")).unwrap_or(0.),
            chance: f(d, &format!("/{span}/details/probability_of_precipitation")),
            wind: f(d, "/instant/details/wind_speed").unwrap_or(0.),
            humidity: f(d, "/instant/details/relative_humidity"),
            uv: f(d, "/instant/details/ultraviolet_index_clear_sky"),
            high: f(d, "/next_6_hours/details/air_temperature_max"),
            low: f(d, "/next_6_hours/details/air_temperature_min"),
        });
    }
    if steps.is_empty() {
        return Err("an empty forecast".into());
    }
    Ok(steps)
}

/// `2026-12-22T04:00:00Z` in seconds from 1970.
fn iso_time(s: &str) -> Option<i64> {
    let (date, time) = s.trim_end_matches('Z').split_once('T')?;
    let mut d = date.split('-').map(|p| p.parse::<i32>().ok());
    let day = Day::new(d.next()??, d.next()?? as u8, d.next()?? as u8);
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    Some(i64::from(day.number()) * 86400 + t.next()?? * 3600 + t.next()?? * 60 + t.next().flatten().unwrap_or(0))
}

/// An HTTP date (`Tue, 22 Dec 2026 05:08:27 GMT`) in seconds from 1970.
fn http_date(s: &str) -> Option<i64> {
    let parts: Vec<&str> = s.split_whitespace().collect();
    let [_, day, month, year, time, ..] = parts[..] else { return None };
    let month = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"].iter().position(|m| *m == month)? as u8 + 1;
    let day = Day::new(year.parse().ok()?, month, day.parse().ok()?);
    let mut t = time.split(':').map(|p| p.parse::<i64>().ok());
    Some(i64::from(day.number()) * 86400 + t.next()?? * 3600 + t.next()?? * 60 + t.next()??)
}

/// The place of a time zone: its city's latitude and longitude, from the
/// system's table of zones.
pub fn place_of(zone: &str) -> Option<(f64, f64)> {
    // Asked several times a frame, and gone through once a zone.
    static PLACES: std::sync::Mutex<Vec<(String, Option<(f64, f64)>)>> = std::sync::Mutex::new(Vec::new());
    let mut places = PLACES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, at)) = places.iter().find(|(z, _)| z == zone) {
        return *at;
    }
    let at = place_in(zone_table(), zone);
    places.push((zone.to_string(), at));
    at
}

/// The system's table of zones. It comes with the system and does not change
/// while the app runs: read once.
pub fn zone_table() -> &'static str {
    static TABLE: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    TABLE.get_or_init(|| std::fs::read_to_string("/usr/share/zoneinfo/zone.tab").unwrap_or_default())
}

/// The same, from the table's words.
pub fn place_in(table: &str, zone: &str) -> Option<(f64, f64)> {
    table.lines().filter(|l| !l.starts_with('#')).find_map(|l| {
        let mut cols = l.split('\t');
        let (_, at, name) = (cols.next()?, cols.next()?, cols.next()?);
        (name == zone).then(|| iso6709(at)).flatten()
    })
}

/// `-3749+14458` or `+353916+1394441`: degrees, minutes and maybe seconds.
fn iso6709(s: &str) -> Option<(f64, f64)> {
    let split = s[1..].find(['+', '-'])? + 1;
    let part = |p: &str, deg: usize| -> Option<f64> {
        let sign = if p.starts_with('-') { -1. } else { 1. };
        let digits = &p[1..];
        let d: f64 = digits.get(..deg)?.parse().ok()?;
        let m: f64 = digits.get(deg..deg + 2)?.parse().ok()?;
        let sec: f64 = digits.get(deg + 2..deg + 4).and_then(|x| x.parse().ok()).unwrap_or(0.);
        Some(sign * (d + m / 60. + sec / 3600.))
    };
    Some((part(&s[..split], 2)?, part(&s[split..], 3)?))
}

/// When the sun rises and sets on a day at a place, in seconds from 1970;
/// `None` on a day it stays up or down (the sunrise equation, to within a
/// minute or two).
pub fn sun(day: Day, (lat, lon): (f64, f64)) -> Option<(i64, i64)> {
    let rad = |d: f64| d.to_radians();
    let n = f64::from(day.number()) + 2440588. - 2451545. + 0.0008;
    let j = n - lon / 360.;
    let m = (357.5291 + 0.98560028 * j).rem_euclid(360.);
    let c = 1.9148 * rad(m).sin() + 0.02 * rad(2. * m).sin() + 0.0003 * rad(3. * m).sin();
    let l = (m + c + 180. + 102.9372).rem_euclid(360.);
    let transit = 2451545. + j + 0.0053 * rad(m).sin() - 0.0069 * rad(2. * l).sin();
    let dec = (rad(l).sin() * rad(23.4397).sin()).asin();
    let cos_w = (rad(-0.833).sin() - rad(lat).sin() * dec.sin()) / (rad(lat).cos() * dec.cos());
    if !(-1. ..=1.).contains(&cos_w) {
        return None;
    }
    let w = cos_w.acos().to_degrees() / 360.;
    let unix = |jd: f64| ((jd - 2440587.5) * 86400.).round() as i64;
    Some((unix(transit - w), unix(transit + w)))
}

/// A year's temperatures by month at a place, from NASA POWER (free for
/// any use, no key): the daily highs and lows from the start of ten years
/// back to now, each month's averaged, this year's and the ten before's.
/// NASA's days come a few days late; the month under way is what it has.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Climate {
    pub lat: f64,
    pub lon: f64,
    pub year: i32,
    /// The day it was fetched, as `Day::number`: asked again on another.
    pub fetched: i32,
    /// Each month's average high and low this year, where it has days.
    pub this: Vec<Option<(f32, f32)>>,
    /// The same over the ten years before.
    pub usual: Vec<Option<(f32, f32)>>,
    /// The day those ten years were fetched: they are done and stay as they
    /// are, so they are asked for again once a month (`usual_holds`).
    #[serde(default)]
    pub usual_at: i32,
    /// The days of the year back as measured, kept with the months so a
    /// fetch's are there for the record however often it is read again.
    #[serde(default)]
    pub days: Vec<Kept>,
}

const POWER: &str = "https://power.larc.nasa.gov/api/temporal/daily/point";
pub const YEARS_BACK: i32 = 10;

impl Climate {
    fn path() -> std::path::PathBuf {
        paths::cache_dir().join("climate.json")
    }

    pub fn load() -> Option<Self> {
        paths::read_json(&Self::path()).and_then(|v| serde_json::from_value(v).ok())
    }

    pub fn save(&self) -> std::io::Result<()> {
        paths::ensure_dirs()?;
        paths::write_json(&Self::path(), &serde_json::to_value(self)?)
    }

    /// Whether it is for this place.
    pub fn is_for(&self, (lat, lon): (f64, f64)) -> bool {
        (self.lat - round2(lat)).abs() < 1e-6 && (self.lon - round2(lon)).abs() < 1e-6
    }

    /// Whether it is for this place and year, fetched today, with its days
    /// (one kept before it held them is fetched again).
    pub fn fresh(&self, place: (f64, f64), today: Day) -> bool {
        self.is_for(place) && self.year == today.year && self.fetched == today.number() && !self.days.is_empty()
    }
}

/// How long the ten years before are kept, in days.
const USUAL_KEPT: i32 = 30;
/// NASA's days are all in by this day of January, and no year before it is
/// whole until then.
const LATE_DAYS: u8 = 15;

impl Climate {
    /// Whether the ten years before may stand as they are kept: for this
    /// place and year, fetched within the month, and since the last year was
    /// whole.
    fn usual_holds(&self, lat: f64, lon: f64, today: Day) -> bool {
        let whole = Day::new(today.year, 1, LATE_DAYS).number();
        self.lat == lat && self.lon == lon && self.year == today.year && self.usual_at >= whole && (0..USUAL_KEPT).contains(&(today.number() - self.usual_at)) && self.usual.iter().any(Option::is_some)
    }
}

/// The year's months fetched for a place, to today, with the days of the
/// year back as they were measured. The ten years before come from what was
/// `kept` where they hold.
pub fn fetch_climate(place: (f64, f64), today: Day, kept: Option<&Climate>, client: &str) -> Result<Climate, String> {
    let (lat, lon) = (round2(place.0), round2(place.1));
    let agent = ureq::AgentBuilder::new().timeout_connect(Duration::from_secs(10)).timeout_read(Duration::from_secs(60)).user_agent(client).build();
    let ymd = |d: Day| format!("{:04}{:02}{:02}", d.year, d.month, d.day);
    let ask = |parameters: &str, from: Day| -> Result<String, String> {
        agent
            .get(POWER)
            .query("parameters", parameters)
            .query("community", "AG")
            .query("latitude", &format!("{lat:.2}"))
            .query("longitude", &format!("{lon:.2}"))
            .query("start", &ymd(from))
            .query("end", &ymd(today))
            .query("format", "JSON")
            .call()
            .map_err(|e| match e {
                ureq::Error::Status(code, _) => format!("NASA POWER answered {code}"),
                e => e.to_string(),
            })?
            .into_string()
            .map_err(|e| e.to_string())
    };
    // The months from the highs and lows of the years; the days of the
    // year back with all that is shown of a day.
    let held = kept.filter(|k| k.usual_holds(lat, lon, today));
    let first = Day::new(if held.is_some() { today.year } else { today.year - YEARS_BACK }, 1, 1);
    let (this, usual) = months(&ask("T2M_MAX,T2M_MIN", first)?, today.year)?;
    let (usual, usual_at) = held.map_or((usual, today.number()), |k| (k.usual.clone(), k.usual_at));
    let from = today.plus(-KEEP_DAYS);
    let days = measured(&ask(DAY_PARAMETERS, from)?, from)?;
    Ok(Climate { lat, lon, year: today.year, fetched: today.number(), this, usual, usual_at, days })
}

/// What NASA POWER is asked of each day of the year back: its high and
/// low, its rain, its cloud (some three months behind the rest), its
/// strongest wind and its air's water.
const DAY_PARAMETERS: &str = "T2M_MAX,T2M_MIN,PRECTOTCORR,CLOUD_AMT,WS10M_MAX,RH2M";

/// NASA POWER's days from a day on, each as it was measured; a day it has
/// not yet is left out, and a number it has not yet is none.
pub fn measured(json: &str, from: Day) -> Result<Vec<Kept>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let read = |name: &str| v.pointer(&format!("/properties/parameter/{name}")).and_then(|x| x.as_object()).cloned();
    let (Some(highs), Some(lows)) = (read("T2M_MAX"), read("T2M_MIN")) else { return Err("no temperatures in the answer".into()) };
    let rains = read("PRECTOTCORR").unwrap_or_default();
    let (clouds, winds, humids) = (read("CLOUD_AMT").unwrap_or_default(), read("WS10M_MAX").unwrap_or_default(), read("RH2M").unwrap_or_default());
    let some = |of: &serde_json::Map<String, serde_json::Value>, date: &str| of.get(date).and_then(|x| x.as_f64()).filter(|x| *x > -900.).map(|x| x as f32);
    let mut out: Vec<Kept> = highs
        .iter()
        .filter_map(|(date, high)| {
            let day = Day::new(date.get(..4)?.parse().ok()?, date.get(4..6)?.parse().ok()?, date.get(6..8)?.parse().ok()?);
            let (high, low) = (high.as_f64()?, lows.get(date)?.as_f64()?);
            (day >= from && high > -900. && low > -900.).then(|| Kept {
                day: day.number(),
                high: high as f32,
                low: low as f32,
                rain: some(&rains, date).unwrap_or(0.).max(0.),
                measured: true,
                cloud: some(&clouds, date),
                wind: some(&winds, date),
                humidity: some(&humids, date),
                ..Kept::default()
            })
        })
        .collect();
    out.sort_by_key(|k| k.day);
    Ok(out)
}

/// How long the weather of a day gone is kept: a year back.
pub const KEEP_DAYS: i32 = 365;

/// A day gone, as its weather was: from the forecast on the day, then, once
/// NASA POWER has it (a few days on), its high, low and rain as measured.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    /// `Day::number`.
    pub day: i32,
    pub high: f32,
    pub low: f32,
    /// What the forecast said its waking hours were; none for a day only
    /// NASA saw.
    pub symbol: Option<String>,
    pub rain: f32,
    /// Its numbers are NASA's measures.
    pub measured: bool,
    /// How much of its sky was cloud, in percent, as NASA saw it.
    #[serde(default)]
    pub cloud: Option<f32>,
    /// Its strongest wind, in metres a second.
    #[serde(default)]
    pub wind: Option<f32>,
    /// Its air's water, in percent, the day's mean.
    #[serde(default)]
    pub humidity: Option<f32>,
    /// The sun's strength the forecast gave it.
    #[serde(default)]
    pub uv: Option<f32>,
}

impl Kept {
    /// What its sky was: the forecast's where one saw the day; else worked
    /// out from what was measured, its rain first, then its cloud, then
    /// how far apart its high and low were (a clear sky lets the day warm
    /// and the night cool; cloud holds them together).
    pub fn sky(&self) -> String {
        if let Some(s) = &self.symbol {
            return s.clone();
        }
        let cold = self.high <= 1.;
        let wet = |name: &str| if cold { "snow".to_string() } else { name.to_string() };
        if self.rain >= 15. {
            return wet("heavyrain");
        }
        if self.rain >= 5. {
            return wet("rain");
        }
        if self.rain >= 1. {
            return if cold { "lightsnow".into() } else { "lightrain".into() };
        }
        let sky = match self.cloud {
            Some(c) if c < 15. => "clearsky",
            Some(c) if c < 40. => "fair",
            Some(c) if c < 75. => "partlycloudy",
            Some(_) => "cloudy",
            None => match self.high - self.low {
                r if r >= 13. => "fair",
                r if r >= 8. => "partlycloudy",
                _ => "cloudy",
            },
        };
        sky.into()
    }
}

/// The weather of the days gone at a place, a year back.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Record {
    pub lat: f64,
    pub lon: f64,
    pub days: Vec<Kept>,
}

impl Record {
    fn path() -> std::path::PathBuf {
        paths::state_dir().join("weather-record.json")
    }

    pub fn load() -> Option<Self> {
        paths::read_json(&Self::path()).and_then(|v| serde_json::from_value(v).ok())
    }

    pub fn save(&self) -> std::io::Result<()> {
        paths::ensure_dirs()?;
        paths::write_json(&Self::path(), &serde_json::to_value(self)?)
    }

    /// The one for this place: this, or a new one where it was another's.
    pub fn for_place(self, (lat, lon): (f64, f64)) -> Self {
        let (lat, lon) = (round2(lat), round2(lon));
        if (self.lat - lat).abs() < 1e-6 && (self.lon - lon).abs() < 1e-6 { self } else { Record { lat, lon, days: Vec::new() } }
    }

    pub fn get(&self, day: Day) -> Option<&Kept> {
        self.days.iter().find(|k| k.day == day.number())
    }

    /// Today as the forecast says it, kept across the day's forecasts: the
    /// day's warmest and coldest seen, the rain of the one that saw most of
    /// the day, and the waking hours' sky of the first. A day measured
    /// already is left as it is.
    pub fn note(&mut self, d: &Daily) {
        let n = d.day.number();
        match self.days.iter_mut().find(|k| k.day == n) {
            Some(k) => {
                if !k.measured {
                    k.high = k.high.max(d.high);
                    k.low = k.low.min(d.low);
                    k.rain = k.rain.max(d.rain);
                    k.wind = Some(k.wind.unwrap_or(0.).max(d.wind));
                }
                if k.symbol.is_none() {
                    k.symbol = d.symbol.clone();
                }
                if k.uv.is_none() {
                    k.uv = d.uv;
                }
            }
            None => self.days.push(Kept { day: n, high: d.high, low: d.low, symbol: d.symbol.clone(), rain: d.rain, wind: Some(d.wind), uv: d.uv, ..Kept::default() }),
        }
        self.days.sort_by_key(|k| k.day);
    }

    /// NASA's measures over the forecast's, the forecast's sky and sun's
    /// strength kept, and a number NASA has not yet kept as it was.
    pub fn measure(&mut self, days: &[Kept]) {
        for m in days {
            match self.days.iter_mut().find(|k| k.day == m.day) {
                Some(k) => {
                    (k.high, k.low, k.rain, k.measured) = (m.high, m.low, m.rain, true);
                    k.cloud = m.cloud.or(k.cloud);
                    k.wind = m.wind.or(k.wind);
                    k.humidity = m.humidity.or(k.humidity);
                }
                None => self.days.push(m.clone()),
            }
        }
        self.days.sort_by_key(|k| k.day);
    }

    /// Days more than a year back let go.
    pub fn prune(&mut self, today: Day) {
        let from = today.plus(-KEEP_DAYS).number();
        self.days.retain(|k| k.day >= from);
    }
}

/// NASA POWER's daily highs and lows read and averaged by month: the
/// year's, and the ten years before's. A day it has not yet is -999.
pub fn months(json: &str, year: i32) -> Result<(Vec<Option<(f32, f32)>>, Vec<Option<(f32, f32)>>), String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let read = |name: &str| v.pointer(&format!("/properties/parameter/{name}")).and_then(|x| x.as_object()).cloned().ok_or(format!("no {name} in the answer"));
    let (highs, lows) = (read("T2M_MAX")?, read("T2M_MIN")?);
    // Sums and counts: [this year's, the years before's] by month.
    let mut sums = [[(0f64, 0f64, 0u32); 12]; 2];
    for (date, high) in &highs {
        let (Some(high), Some(low)) = (high.as_f64(), lows.get(date).and_then(|l| l.as_f64())) else { continue };
        if high <= -900. || low <= -900. || date.len() != 8 {
            continue;
        }
        let (Ok(y), Ok(m)) = (date[..4].parse::<i32>(), date[4..6].parse::<usize>()) else { continue };
        if !(1..=12).contains(&m) || y > year || y < year - YEARS_BACK {
            continue;
        }
        let s = &mut sums[usize::from(y < year)][m - 1];
        (s.0, s.1, s.2) = (s.0 + high, s.1 + low, s.2 + 1);
    }
    let mean = |row: &[(f64, f64, u32); 12]| row.iter().map(|(h, l, n)| (*n > 0).then(|| ((h / f64::from(*n)) as f32, (l / f64::from(*n)) as f32))).collect::<Vec<_>>();
    Ok((mean(&sums[0]), mean(&sums[1])))
}

/// A day's weather summed from its steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Daily {
    pub day: Day,
    pub high: f32,
    pub low: f32,
    /// What the day's waking hours mostly are, without a time of day
    /// (`partlycloudy`, `rain`).
    pub symbol: Option<String>,
    pub rain: f32,
    pub chance: Option<f32>,
    pub wind: f32,
    pub uv: Option<f32>,
}

/// Each day's weather, the steps placed on days and hours by `local` (a
/// moment in seconds to its day and its minute of the day). A day the
/// forecast covers only in part is left out, but for the first.
pub fn days(steps: &[Step], local: impl Fn(i64) -> (Day, u16)) -> Vec<Daily> {
    let mut out: Vec<Daily> = Vec::new();
    let mut weights: Vec<(Day, Vec<(String, f32)>, u32)> = Vec::new();
    for s in steps {
        let (day, minute) = local(s.at);
        if out.last().is_none_or(|d| d.day != day) {
            out.push(Daily { day, high: f32::MIN, low: f32::MAX, symbol: None, rain: 0., chance: None, wind: 0., uv: None });
            weights.push((day, Vec::new(), 0));
        }
        let (d, w) = (out.last_mut().unwrap(), weights.last_mut().unwrap());
        let hi = s.high.unwrap_or(s.temp).max(s.temp);
        let lo = s.low.unwrap_or(s.temp).min(s.temp);
        d.high = d.high.max(hi);
        d.low = d.low.min(lo);
        d.rain += s.rain;
        d.chance = match (d.chance, s.chance) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        d.wind = d.wind.max(s.wind);
        d.uv = match (d.uv, s.uv) {
            (Some(a), Some(b)) => Some(a.max(b)),
            (a, b) => a.or(b),
        };
        w.2 += u32::from(s.hours);
        // Its symbol weighed by the waking hours (7 to 21) it speaks for.
        let from = u32::from(minute / 60);
        let waking = (from..from + u32::from(s.hours)).filter(|h| (7..21).contains(&(h % 24))).count() as f32;
        if let (Some(sym), true) = (&s.symbol, waking > 0.) {
            let base = base_symbol(sym);
            match w.1.iter_mut().find(|(b, _)| *b == base) {
                Some(e) => e.1 += waking,
                None => w.1.push((base, waking)),
            }
        }
    }
    for (d, (_, w, _)) in out.iter_mut().zip(&weights) {
        // The most hours; between as many, the harder weather.
        d.symbol = w.iter().max_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal).then(severity(&a.0).cmp(&severity(&b.0)))).map(|(s, _)| s.clone());
    }
    // A day seen for under a day's half, but today, says too little.
    let first = out.first().map(|d| d.day);
    out.into_iter().zip(weights).filter(|(d, (_, _, h))| Some(d.day) == first || *h >= 12).map(|(d, _)| d).collect()
}

/// A symbol without its time of day: `partlycloudy_day` is `partlycloudy`.
pub fn base_symbol(s: &str) -> String {
    s.trim_end_matches("_day").trim_end_matches("_night").trim_end_matches("_polartwilight").to_string()
}

/// What the sky is doing, in few kinds: what a symbol is drawn and named as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Clear,
    Fair,
    Partly,
    Cloudy,
    Fog,
    LightRain,
    Rain,
    HeavyRain,
    Sleet,
    Snow,
    Thunder,
}

/// The kind a symbol is.
pub fn kind(symbol: &str) -> Kind {
    let b = base_symbol(symbol);
    if b.contains("thunder") {
        Kind::Thunder
    } else if b.contains("sleet") {
        Kind::Sleet
    } else if b.contains("snow") {
        Kind::Snow
    } else if b.starts_with("heavyrain") {
        Kind::HeavyRain
    } else if b.starts_with("lightrain") {
        Kind::LightRain
    } else if b.starts_with("rain") {
        Kind::Rain
    } else {
        match b.as_str() {
            "clearsky" => Kind::Clear,
            "fair" => Kind::Fair,
            "partlycloudy" => Kind::Partly,
            "fog" => Kind::Fog,
            _ => Kind::Cloudy,
        }
    }
}

fn severity(base: &str) -> u8 {
    match kind(base) {
        Kind::Clear => 0,
        Kind::Fair => 1,
        Kind::Partly => 2,
        Kind::Cloudy => 3,
        Kind::Fog => 4,
        Kind::LightRain => 5,
        Kind::Rain => 6,
        Kind::Sleet | Kind::Snow => 7,
        Kind::HeavyRain => 8,
        Kind::Thunder => 9,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ten years before are asked for once a month, and again for
    /// another place, another year, and until January's first days are in.
    #[test]
    fn the_years_before_are_kept_a_month() {
        let day = Day::new(2026, 6, 1);
        let kept = Climate { lat: 35.65, lon: 139.74, year: 2026, usual_at: day.number(), usual: vec![Some((20., 10.))], ..Climate::default() };
        let holds = |c: &Climate, d: Day| c.usual_holds(35.65, 139.74, d);
        assert!(holds(&kept, day) && holds(&kept, day.plus(29)));
        assert!(!holds(&kept, day.plus(30)) && !holds(&kept, day.plus(-1)) && !kept.usual_holds(1., 1., day));
        assert!(!holds(&Climate { usual_at: 0, ..kept.clone() }, day));
        let early = Climate { year: 2027, usual_at: Day::new(2027, 1, 3).number(), ..kept };
        assert!(!holds(&early, Day::new(2027, 1, 4)) && !holds(&early, Day::new(2027, 1, 20)));
    }

    #[test]
    fn a_zone_has_its_city_place() {
        let table = "# comment\nAU\t-3749+14458\tAustralia/Melbourne\tVictoria\nJP\t+353916+1394441\tAsia/Tokyo\n";
        let (lat, lon) = place_in(table, "Australia/Melbourne").unwrap();
        assert!((lat + 37.8167).abs() < 0.001 && (lon - 144.9667).abs() < 0.001);
        let (lat, lon) = place_in(table, "Asia/Tokyo").unwrap();
        assert!((lat - 35.6544).abs() < 0.001 && (lon - 139.7447).abs() < 0.001);
        assert!(place_in(table, "Europe/Paris").is_none());
    }

    #[test]
    fn the_sun_rises_and_sets_where_it_does() {
        // Melbourne, December 22, 2026: about 5:56 AM and 8:43 PM (AEDT, UTC+11).
        let (rise, set) = sun(Day::new(2026, 12, 22), (-37.8167, 144.9667)).unwrap();
        let rise_local = (rise + 11 * 3600).rem_euclid(86400) / 60;
        let set_local = (set + 11 * 3600).rem_euclid(86400) / 60;
        assert!((rise_local - (5 * 60 + 56)).abs() <= 4, "{rise_local}");
        assert!((set_local - (20 * 60 + 43)).abs() <= 4, "{set_local}");
        // Tromsø in midwinter: the sun stays down.
        assert!(sun(Day::new(2026, 12, 22), (69.65, 18.96)).is_none());
    }

    #[test]
    fn dates_are_read() {
        assert_eq!(iso_time("2026-12-22T04:00:00Z"), Some(i64::from(Day::new(2026, 12, 22).number()) * 86400 + 4 * 3600));
        assert_eq!(http_date("Tue, 22 Dec 2026 05:08:27 GMT"), Some(i64::from(Day::new(2026, 12, 22).number()) * 86400 + 5 * 3600 + 8 * 60 + 27));
    }

    #[test]
    fn an_answer_is_read_and_summed_by_day() {
        let json = r#"{"properties":{"timeseries":[
            {"time":"2026-12-22T00:00:00Z","data":{"instant":{"details":{"air_temperature":20.0,"wind_speed":3.0,"ultraviolet_index_clear_sky":8.0}},"next_1_hours":{"summary":{"symbol_code":"clearsky_day"},"details":{"precipitation_amount":0.0}},"next_6_hours":{"summary":{"symbol_code":"fair_day"},"details":{"air_temperature_max":26.0,"air_temperature_min":19.0,"precipitation_amount":0.0}}}},
            {"time":"2026-12-22T01:00:00Z","data":{"instant":{"details":{"air_temperature":22.0,"wind_speed":5.0}},"next_1_hours":{"summary":{"symbol_code":"rain"},"details":{"precipitation_amount":1.5}}}},
            {"time":"2026-12-22T06:00:00Z","data":{"instant":{"details":{"air_temperature":24.0,"wind_speed":4.0}},"next_6_hours":{"summary":{"symbol_code":"lightrain"},"details":{"air_temperature_max":25.0,"air_temperature_min":15.0,"precipitation_amount":2.0}}}}
        ]}}"#;
        let steps = parse(json).unwrap();
        assert_eq!(steps.len(), 3);
        assert_eq!((steps[0].hours, steps[1].hours, steps[2].hours), (1, 5, 6));
        assert_eq!(steps[0].symbol.as_deref(), Some("clearsky_day"));
        // The second has hours of its own, but the next is six away.
        assert_eq!(steps[1].symbol.as_deref(), Some("rain"));
        // In UTC, on one day, the hours from midnight.
        let days = days(&steps, |at| (Day::from_number((at / 86400) as i32), ((at % 86400) / 60) as u16));
        assert_eq!(days.len(), 1);
        let d = &days[0];
        assert_eq!((d.high, d.low), (26.0, 15.0));
        assert!((d.rain - 3.5).abs() < 1e-4);
        assert_eq!(d.wind, 5.0);
        assert_eq!(d.uv, Some(8.0));
        assert_eq!(kind("heavyrainshowersandthunder_night"), Kind::Thunder);
        assert_eq!(kind("lightsnow"), Kind::Snow);
        assert_eq!(kind("partlycloudy_polartwilight"), Kind::Partly);
    }

    #[test]
    fn a_years_months_are_averaged() {
        let json = r#"{"properties":{"parameter":{
            "T2M_MAX":{"20260101":30.0,"20260102":20.0,"20260201":-999.0,"20250101":24.0,"20240101":26.0,"20150101":99.0},
            "T2M_MIN":{"20260101":14.0,"20260102":12.0,"20260201":-999.0,"20250101":10.0,"20240101":12.0,"20150101":99.0}}}}"#;
        let (this, usual) = months(json, 2026).unwrap();
        assert_eq!(this[0], Some((25.0, 13.0)));
        // A day not yet in is left out, and so is a month with none.
        assert_eq!(this[1], None);
        // The ten years before, and not 2015, eleven back.
        assert_eq!(usual[0], Some((25.0, 11.0)));
    }

    #[test]
    fn a_day_gone_is_kept_and_then_measured() {
        let day = Day::new(2026, 12, 20);
        let d = |high: f32, low: f32, rain: f32, sym: &str| Daily { day, high, low, symbol: Some(sym.into()), rain, chance: None, wind: 0., uv: None };
        let mut r = Record::default();
        // The morning's forecast, then the evening's: the warmest and the
        // coldest seen, the most rain, the first sky.
        r.note(&d(30., 18., 4., "rain"));
        r.note(&d(26., 20., 1., "cloudy"));
        let k = r.get(day).unwrap();
        assert_eq!((k.high, k.low, k.rain, k.symbol.as_deref(), k.measured), (30., 18., 4., Some("rain"), false));
        // NASA's measures take its numbers, and keep its sky.
        r.measure(&[Kept { day: day.number(), high: 28.5, low: 17., rain: 6., measured: true, wind: Some(7.), humidity: Some(60.), ..Kept::default() }]);
        let k = r.get(day).unwrap();
        assert_eq!((k.high, k.low, k.rain, k.symbol.as_deref(), k.measured), (28.5, 17., 6., Some("rain"), true));
        // A forecast after leaves the measures.
        r.note(&d(40., 0., 9., "clearsky"));
        assert_eq!(r.get(day).unwrap().high, 28.5);
        // A year on, it goes.
        r.prune(day.plus(KEEP_DAYS + 1));
        assert!(r.get(day).is_none());
        let json = r#"{"properties":{"parameter":{"T2M_MAX":{"20261218":24.0,"20261219":-999.0},"T2M_MIN":{"20261218":13.0,"20261219":-999.0},"PRECTOTCORR":{"20261218":2.5,"20261219":-999.0},"CLOUD_AMT":{"20261218":-999.0},"WS10M_MAX":{"20261218":7.9},"RH2M":{"20261218":64.5}}}}"#;
        let m = measured(json, Day::new(2026, 12, 1)).unwrap();
        assert_eq!(m, vec![Kept { day: Day::new(2026, 12, 18).number(), high: 24., low: 13., rain: 2.5, measured: true, wind: Some(7.9), humidity: Some(64.5), ..Kept::default() }]);
    }

    #[test]
    fn a_day_no_forecast_saw_has_its_sky_from_its_measures() {
        let k = |high: f32, low: f32, rain: f32, cloud: Option<f32>| Kept { high, low, rain, cloud, measured: true, ..Kept::default() };
        // The forecast's, where there is one.
        assert_eq!(Kept { symbol: Some("fog".into()), rain: 20., ..Kept::default() }.sky(), "fog");
        // Rain first, by how much; snow where it was freezing.
        assert_eq!(k(20., 12., 1.5, Some(5.)).sky(), "lightrain");
        assert_eq!(k(20., 12., 8., None).sky(), "rain");
        assert_eq!(k(20., 12., 22., None).sky(), "heavyrain");
        assert_eq!(k(-2., -8., 6., None).sky(), "snow");
        // Then the cloud.
        assert_eq!(k(25., 12., 0.2, Some(10.)).sky(), "clearsky");
        assert_eq!(k(25., 12., 0., Some(55.)).sky(), "partlycloudy");
        assert_eq!(k(25., 12., 0., Some(90.)).sky(), "cloudy");
        // Without it, how far apart the high and low were.
        assert_eq!(k(30., 14., 0., None).sky(), "fair");
        assert_eq!(k(24., 14., 0., None).sky(), "partlycloudy");
        assert_eq!(k(18., 14., 0., None).sky(), "cloudy");
    }
}
