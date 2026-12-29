//! The weather beside the calendar: the day's at the head of its panel, the
//! week's as a column of days. The forecast is MET Norway's
//! (`toki_core::weather`), for the city the person chose (`cities.rs`), else
//! that of the zone the calendar is shown in.
//!
//! It is fetched as it is drawn and found missing or past its Expires: in
//! the background, once at a time, and after a failure not again for five
//! minutes. Nothing asks on a clock: a window left alone keeps what it shows
//! until it is drawn again.
//!
//! A symbol is drawn in layers, each in its own color (a sun before a cloud,
//! rain under one), from `icons/weather/`.

use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};
use toki_core::day::Day;
use toki_core::weather::{self, Climate, Daily, Forecast, Kept, Kind, Record, Step, KEEP_DAYS};

use crate::i18n::{t, tf};
use crate::sys::{day_text, Shape};
use crate::toki::Toki;
use crate::fonts::words;
use crate::widgets::{Lights as _, swallow_click};

/// What the app holds of the weather.
#[derive(Default)]
pub(crate) struct Weather {
    pub forecast: Option<Arc<Forecast>>,
    /// The forecast by day, worked out once for the zone shown.
    daily: Option<(Arc<Forecast>, String, Arc<Vec<Daily>>)>,
    /// A fetch under way.
    pub asking: bool,
    /// When the last fetch failed.
    pub failed: Option<Instant>,
    /// The cache on disk read already.
    pub loaded: bool,
    /// Made up for a picture: never fetched.
    pub sample: bool,
    /// When it was first there to draw, for its coming.
    pub came: Option<Instant>,
    /// The year by month (NASA POWER), asked as the year is shown.
    pub climate: Option<Climate>,
    pub climate_asking: bool,
    pub climate_failed: Option<Instant>,
    pub climate_came: Option<Instant>,
    /// The weather of the days gone, a year back (`Record`), and whether
    /// it has been read from disk.
    pub record: Option<Record>,
    pub record_read: bool,
}

/// The room of a sky's name on the card's line.
const NAME_W: f32 = 124.;
const RETRY: Duration = Duration::from_secs(300);
/// How far ahead a day can have weather: the forecast's ten days, today's
/// included.
const FORECAST_DAYS: i32 = 9;
/// How many days behind NASA POWER's measures run, at most: a day gone this
/// recent without weather is waiting for them.
const MEASURE_LAG: i32 = 5;

/// The year's chart: its height, its room above and under the lines, and
/// its column of temperatures at the left.
const CHART_H: f32 = 120.;
const CHART_PAD: f32 = 8.;
const AXIS_W: f32 = 30.;

/// The card's inside in the panel, its facts two to a line, and its hours
/// five to its width, more by scrolling.
const CARD_IN: f32 = crate::panel::PANEL_IN - 24.;
const FACT_W: f32 = (CARD_IN - 12.) / 2.;
const HOURS_PAD: f32 = 4.;
const HOUR_W: f32 = (CARD_IN + 24. - 2. * HOURS_PAD) / 5.;

impl Toki {
    pub(crate) fn weather_on(&self) -> bool {
        self.cfg.calendar.weather.unwrap_or(true)
    }

    /// The city the weather is for and its place: the one the person chose,
    /// else that of the zone the calendar is shown in.
    pub(crate) fn weather_place(&self) -> Option<(String, (f64, f64))> {
        if let Some(c) = &self.cfg.calendar.city {
            return Some((c.name.clone(), (c.lat, c.lon)));
        }
        // Made-up weather is a made-up person's, wherever the Mac is.
        let zone = if self.main.weather.sample { Some("Australia/Melbourne".into()) } else { self.cfg.calendar.time_zone.clone().or_else(crate::sys::mac_zone) }?;
        weather::place_of(&zone).map(|p| (crate::sys::zone_city(Some(&zone)), p))
    }

    /// The weather is another place's from here on, by a city chosen or another
    /// zone: what was held of the one before is not drawn, and the new one's is
    /// asked for at once, whatever the last asking came to.
    pub(crate) fn weather_moved(&mut self) {
        let Some((_, place)) = self.weather_place() else { return };
        let w = &mut self.main.weather;
        (w.failed, w.climate_failed) = (None, None);
        if w.sample || w.forecast.as_ref().is_some_and(|f| f.is_for(place)) {
            return;
        }
        (w.came, w.climate_came) = (None, None);
        w.forecast = None;
        w.climate = w.climate.take().filter(|c| c.is_for(place));
        w.record = w.record.take().map(|r| r.for_place(place));
    }

    /// The forecast to draw, fetched first where it is missing, for another
    /// place, or past its Expires.
    pub(crate) fn forecast(&mut self, cx: &mut Context<Self>) -> Option<Arc<Forecast>> {
        if !self.weather_on() {
            return None;
        }
        self.take_units();
        // A probe's copy draws made-up weather and asks the network nothing.
        if !self.main.weather.sample && std::env::var_os("TOKI_GO").is_none() {
            self.ask_weather(cx);
        }
        let place = self.weather_place().map(|(_, p)| p);
        self.main.weather.forecast.clone().filter(|f| self.main.weather.sample || place.is_some_and(|p| f.is_for(p)))
    }

    /// Its days, on the clocks of the zone shown: a frame asks for them, and
    /// they change with the forecast and the zone alone.
    fn by_day(&mut self, forecast: &Arc<Forecast>) -> Arc<Vec<Daily>> {
        let zone = crate::sys::shown_zone();
        if let Some((_, _, days)) = self.main.weather.daily.as_ref().filter(|(f, z, _)| Arc::ptr_eq(f, forecast) && *z == zone) {
            return days.clone();
        }
        let days = Arc::new(weather::days(&forecast.steps, |at| {
            let m = crate::sys::moment(at as f64);
            (m.day, m.minute)
        }));
        self.main.weather.daily = Some((forecast.clone(), zone, days.clone()));
        days
    }

    fn ask_weather(&mut self, cx: &mut Context<Self>) {
        let w = &self.main.weather;
        if w.asking || w.failed.is_some_and(|f| f.elapsed() < RETRY) {
            return;
        }
        let Some((_, place)) = self.weather_place() else { return };
        let now = crate::sys::now() as i64;
        let fresh = w.forecast.as_ref().is_some_and(|f| f.is_for(place) && now < f.expires);
        if fresh && w.loaded {
            return;
        }
        let (kept, loaded, read) = (w.forecast.as_deref().cloned(), w.loaded, w.record_read);
        self.main.weather.asking = true;
        let client = format!("Toki/{} github.com/{}", toki_core::update::current_version(), toki_core::update::REPO);
        let task = cx.background_executor().spawn(async move {
            let record = (!read).then(Record::load).flatten();
            // What was kept on disk first: enough, if it is for here and
            // not past its time.
            let kept = if loaded { kept } else { Forecast::load().or(kept) };
            if let Some(k) = kept.as_ref().filter(|k| k.is_for(place) && now < k.expires) {
                return (Ok(Some(k.clone())), record);
            }
            let got = weather::fetch(place, kept.as_ref(), &client);
            if let Ok(Some(f)) = &got {
                let _ = f.save();
            }
            (got.map(|g| g.or(kept)), record)
        });
        cx.spawn(async move |this, cx| {
            let (got, record) = task.await;
            let _ = this.update(cx, |m, cx| {
                m.take_record(record, place);
                let w = &mut m.main.weather;
                w.asking = false;
                w.loaded = true;
                match got {
                    Ok(f) => {
                        w.failed = None;
                        if f.is_some() && w.forecast.is_none() {
                            w.came = Some(Instant::now());
                        }
                        if f.is_some() {
                            w.forecast = f.map(Arc::new);
                        }
                        m.note_today(cx);
                    }
                    Err(e) => {
                        eprintln!("toki: weather: {e}");
                        w.failed = Some(Instant::now());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A day's weather at the head of its panel: today's as it is now and
    /// over the hours to come, another day's as it will be, a day gone's as
    /// it was. A day in reach whose weather could not be had says so on a
    /// quiet card; a day out of reach (past the forecast, or more than a
    /// year back) has none.
    pub(crate) fn weather_card(&mut self, day: Day, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.weather_on() {
            return None;
        }
        let today = self.today;
        let gone = day < today;
        if (gone && day < today.plus(-KEEP_DAYS)) || day > today.plus(FORECAST_DAYS) {
            return None;
        }
        let card = if gone {
            self.forecast(cx);
            self.record_card(day, cx)
        } else {
            self.coming_card(day, cx)
        };
        card.or_else(|| self.missing_card(day, cx))
    }

    /// Why a day in reach has no weather, on a quiet card, once the asking
    /// is over: a day gone in the last few is waiting for NASA's measures;
    /// one before, or a forecast that could not be had, could not be got.
    /// Nothing while it is still being asked, or for a day the forecast
    /// that came does not reach.
    fn missing_card(&mut self, day: Day, cx: &mut Context<Self>) -> Option<AnyElement> {
        let w = &self.main.weather;
        let why = if day < self.today {
            if w.climate_asking || (w.climate.is_none() && w.climate_failed.is_none()) {
                return None;
            }
            if self.today.number() - day.number() <= MEASURE_LAG {
                t("This day's measured weather usually comes a few days later.")
            } else {
                t("Couldn't get this day's weather.")
            }
        } else {
            // One for here that does not reach the day is no failure.
            if w.forecast.is_some() || w.failed.is_none() {
                return None;
            }
            t("Couldn't get the forecast.")
        };
        let theme = cx.theme().clone();
        Some(
            h_flex()
                .px(px(12.))
                .py(px(12.))
                .gap(px(10.))
                .items_center()
                .rounded(px(14.))
                .bg(theme.foreground.opacity(0.04))
                .child(Icon::default().path("icons/weather/cloud.svg").with_size(px(22.)).text_color(theme.muted_foreground.opacity(0.7)))
                .child(div().flex_1().min_w_0().text_size(px(12.)).line_height(px(17.)).text_color(theme.muted_foreground).child(words(why)))
                .into_any_element(),
        )
    }

    /// Today's weather as it is now and over the hours to come, another
    /// day's as it will be; nothing for a day the forecast does not reach.
    fn coming_card(&mut self, day: Day, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (city, place) = self.weather_place().unwrap_or_default();
        let sample = self.main.weather.sample;
        let came = self.main.weather.came;
        let forecast = self.forecast(cx)?;
        let theme = cx.theme().clone();
        let local = |at: i64| {
            let m = crate::sys::moment(at as f64);
            (m.day, m.minute)
        };
        let days = self.by_day(&forecast);
        let today = day == self.today;
        let d = days.iter().find(|d| d.day == day)?.clone();
        let now = crate::sys::now() as i64;
        let current = today.then(|| forecast.at(now).cloned()).flatten();
        let sun = weather::sun(day, if sample { (-37.82, 144.97) } else { place });
        let night = |at: i64| sun.is_some_and(|(rise, set)| at < rise || at >= set);
        let (kind, is_night) = match &current {
            Some(s) => (s.symbol.as_deref().map(weather::kind).unwrap_or(Kind::Cloudy), night(now)),
            None => (d.symbol.as_deref().map(weather::kind).unwrap_or(Kind::Cloudy), false),
        };
        let light = !theme.mode.is_dark();

        // The head, a line, the card's whole when it is closed: the symbol,
        // the temperature (another day's warmest and coldest), what it is,
        // today's range and the day's rain, and the chevron. A press opens
        // the card or closes it.
        let big = current.as_ref().map(|s| temp(s.temp)).unwrap_or_default();
        // The two on one line where the sky's name leaves the room, one over
        // the other where it is long.
        let range = if current.is_some() {
            let (high, whole) = (temp(d.high), tf("H {high} L {low}", &[("high", &temp(d.high)), ("low", &temp(d.low))]));
            let cut = whole.find(&high).map_or(whole.len(), |i| i + high.len());
            vec![whole[..cut].to_string(), whole[cut..].trim().to_string()]
        } else {
            Vec::new()
        };
        let mut under = Vec::new();
        if d.rain >= 0.2 {
            under.push(rain_text(d.rain));
        }
        let open = self.main.weather_open;
        let moving = self.motion.amount("weather-open", open, cx);
        let turned = moving.unwrap_or(if open { 1. } else { 0. });
        let key = "weather-head";
        // The head lights edge to edge, all the card's width, its corners
        // the card's: closed, it is the whole card.
        let head = h_flex()
            .id(key)
            .relative()
            .px(px(12.))
            .py(px(10.))
            .gap(px(10.))
            .items_center()
            .rounded_t(px(14.))
            .rounded_b(px(14. * (1. - turned)))
            .cursor_pointer()
            .lights(key, theme.foreground.opacity(0.05))
            .on_click(cx.listener(|m, _, window, cx| {
                swallow_click(window, cx);
                m.main.weather_open = !m.main.weather_open;
                m.remember_main(cx);
                cx.notify();
            }))
            // Its city over it, whole: beside the numbers a long name was cut.
            .child(v_flex().flex_1().min_w_0().gap(px(3.)).child(div().text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).child(where_line(&city))).child(h_flex().gap(px(10.)).items_center()
            .child(symbol(kind, is_night, 34., light))
            // The temperature and what it is stand on one middle line,
            // whichever is wider: a word of one sign (晴) under a number of
            // three, or a long name (Partiellement nuageux) under it.
            .child(
                v_flex()
                    .flex_shrink_0()
                    .max_w(px(NAME_W))
                    .items_center()
                    .child(match &current {
                        Some(_) => div().whitespace_nowrap().text_size(px(24.)).line_height(px(28.)).font_weight(FontWeight::SEMIBOLD).child(words(big)),
                        // Another day: its warmest, then its coldest quieter.
                        None => h_flex().whitespace_nowrap().text_size(px(20.)).line_height(px(26.)).font_weight(FontWeight::SEMIBOLD).child(words(temp(d.high))).child(span_low(temp(d.low), theme.muted_foreground)),
                    })
                    .child(div().max_w_full().text_center().text_size(px(12.)).font_weight(FontWeight::MEDIUM).child(words(kind_name(kind)))),
            )
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .items_end()
                    .gap(px(2.))
                    .text_size(px(11.5))
                    .text_color(theme.muted_foreground)
                    .when(!range.is_empty(), |v| v.child(h_flex().w_full().flex_wrap().justify_end().gap_x(px(4.)).gap_y(px(2.)).children(range.into_iter().map(|u| div().whitespace_nowrap().child(words(u))))))
                    .children(under.into_iter().map(|u: String| div().whitespace_nowrap().child(words(u)))),
            )))
            .child(Icon::default().path("icons/chevron-down.svg").with_size(px(14.)).text_color(theme.muted_foreground).rotate(radians(std::f32::consts::PI * turned)));

        // The hours: today's from now, another day's whole; each its time,
        // its symbol and its temperature, and the rain where there is some.
        // Another day's from six in the morning, where the hours are an
        // hour apart; its steps of six all.
        let hours: Vec<&Step> = forecast.steps.iter().filter(|s| local(s.at).0 == day && if today { s.at + i64::from(s.hours) * 3600 > now } else { s.hours > 1 || local(s.at).1 >= 6 * 60 }).collect();
        let wet = hours.iter().any(|s| s.rain >= 0.1);
        let strip = (hours.len() > 1).then(|| {
            let cells = hours.iter().enumerate().map(|(i, s)| {
                let k = s.symbol.as_deref().map(weather::kind).unwrap_or(Kind::Cloudy);
                let label = if today && i == 0 { t("Now").to_string() } else { crate::sys::hour_text(local(s.at).1 / 60) };
                v_flex()
                    .w(px(HOUR_W))
                    .flex_shrink_0()
                    .items_center()
                    .gap(px(4.))
                    .child(div().text_size(px(10.5)).text_color(theme.muted_foreground).whitespace_nowrap().child(words(label)))
                    .child(symbol(k, night(s.at), 20., light))
                    .child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(words(temp(s.temp))))
                    .when(wet, |c| c.child(div().h(px(13.)).text_size(px(10.)).text_color(rain_ink(light)).when(s.rain >= 0.1, |d| d.child(words(rain_amount(s.rain))))))
            });
            let scroll = self.main.weather_scroll.clone();
            // Told to the window's router: a stroke across them is theirs.
            let across = scroll.clone();
            let side = canvas(|b, window, _| window.insert_hitbox(b, HitboxBehavior::Normal), move |_, hitbox, window, cx| gpui_component::scroll::name_side_handle(&hitbox, &across, window, cx)).absolute().inset_0();
            div().relative().mx(px(-12.)).px(px(HOURS_PAD)).child(h_flex().id("weather-hours").overflow_x_scroll().scrolls_bare().track_scroll(&scroll).children(cells)).child(side)
        });

        // What else: as it feels or the rain, the wind, the air's water,
        // the sun's strength, and when it rises and sets.
        let (wind, humid, uv) = match &current {
            Some(s) => (s.wind, s.humidity, s.uv),
            None => (d.wind, None, d.uv),
        };
        let mut facts: Vec<(&'static str, &'static str, String)> = Vec::new();
        match &current {
            Some(s) => facts.push(("icons/weather/temperature.svg", t("Feels like"), temp(s.feels.unwrap_or(s.temp)))),
            None => facts.push(("icons/weather/umbrella.svg", t("Precipitation"), rain_text(d.rain))),
        }
        facts.push(("icons/weather/wind.svg", t("Wind"), wind_text(wind)));
        if let Some(h) = humid {
            facts.push(("icons/droplet.svg", t("Humidity"), format!("{h:.0}%")));
        }
        if let Some(u) = uv {
            facts.push(("icons/weather/uv-index.svg", t("UV index"), format!("{u:.0}")));
        }
        if let Some((rise, set)) = sun {
            facts.push(("icons/weather/sunrise.svg", t("Sunrise"), crate::sys::time_text(local(rise).1)));
            facts.push(("icons/weather/sunset.svg", t("Sunset"), crate::sys::time_text(local(set).1)));
        }
        let fact = |(icon, name, value): (&'static str, &'static str, String)| {
            h_flex()
                .w(px(FACT_W))
                .gap(px(8.))
                .items_center()
                .child(Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground))
                .child(v_flex().min_w_0().child(div().text_size(px(10.5)).text_color(theme.muted_foreground).child(words(name))).child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(words(value))))
        };
        let grid = h_flex().flex_wrap().gap_x(px(12.)).gap_y(px(10.)).children(facts.into_iter().map(fact));

        // Whose it is, as the data's licence asks; where is on the head.
        let source = t("MET Norway");
        let foot = div().text_size(px(10.5)).text_color(theme.muted_foreground.opacity(0.8)).child(words(source));

        // The rest unfolds under the head as the card opens, and folds
        // back up into it.
        let rule = || div().h(px(1.)).bg(theme.foreground.opacity(0.07));
        let body = (open || moving.is_some()).then(|| {
            let body = v_flex().px(px(12.)).pb(px(10.)).pt(px(2.)).gap(px(12.)).children(strip.map(|s| v_flex().gap(px(12.)).child(rule()).child(s))).child(rule()).child(grid).child(foot);
            self.folding("weather-body", moving, body, cx)
        });
        let card = v_flex().rounded(px(14.)).bg(wash(kind, is_night, light)).child(head).children(body);
        Some(coming(card, came).into_any_element())
    }

    /// The year's months fetched where they are missing, for another place,
    /// or from another day: in the background, once at a time.
    fn ask_climate(&mut self, cx: &mut Context<Self>) {
        let w = &self.main.weather;
        if w.climate_asking || w.climate_failed.is_some_and(|f| f.elapsed() < RETRY) {
            return;
        }
        let Some((_, place)) = self.weather_place() else { return };
        let today = self.today;
        if w.climate.as_ref().is_some_and(|c| c.fresh(place, today)) {
            return;
        }
        let (kept, read) = (w.climate.clone(), w.record_read);
        self.main.weather.climate_asking = true;
        let client = format!("Toki/{} github.com/{}", toki_core::update::current_version(), toki_core::update::REPO);
        let task = cx.background_executor().spawn(async move {
            let record = (!read).then(Record::load).flatten();
            let kept = kept.or_else(Climate::load);
            if let Some(k) = kept.as_ref().filter(|k| k.fresh(place, today)) {
                return (Ok(k.clone()), record);
            }
            let got = weather::fetch_climate(place, today, kept.as_ref(), &client);
            if let Ok(c) = &got {
                let _ = c.save();
            }
            (got, record)
        });
        cx.spawn(async move |this, cx| {
            let (got, record) = task.await;
            let _ = this.update(cx, |m, cx| {
                m.take_record(record, place);
                // The measured days into the record, each time the months
                // are taken: a day measured is measured the same again.
                if let Ok(c) = &got {
                    if !c.days.is_empty() {
                        if let Some(r) = m.main.weather.record.as_mut() {
                            r.measure(&c.days);
                        }
                        m.keep_record(cx);
                    }
                }
                let w = &mut m.main.weather;
                w.climate_asking = false;
                match got {
                    Ok(c) => {
                        if w.climate.is_none() {
                            w.climate_came = Some(Instant::now());
                        }
                        w.climate = Some(c);
                        w.climate_failed = None;
                    }
                    Err(e) => {
                        eprintln!("toki: climate: {e}");
                        w.climate_failed = Some(Instant::now());
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The record read from disk, once, kept for this place.
    fn take_record(&mut self, read: Option<Record>, place: (f64, f64)) {
        let w = &mut self.main.weather;
        if !w.record_read {
            w.record_read = true;
            w.record = Some(read.or(w.record.take()).unwrap_or_default().for_place(place));
        } else if let Some(r) = w.record.take() {
            w.record = Some(r.for_place(place));
        }
    }

    /// Today as the forecast says it, into the record.
    fn note_today(&mut self, cx: &mut Context<Self>) {
        let Some(f) = self.main.weather.forecast.clone() else { return };
        let today = self.today;
        let Some(d) = self.by_day(&f).iter().find(|d| d.day == today).cloned() else { return };
        if let Some(r) = self.main.weather.record.as_mut() {
            r.note(&d);
        }
        self.keep_record(cx);
    }

    /// The record pruned to its year and written, in the background.
    fn keep_record(&mut self, cx: &mut Context<Self>) {
        if self.main.weather.sample {
            return;
        }
        let today = self.today;
        let Some(r) = self.main.weather.record.as_mut() else { return };
        r.prune(today);
        let r = r.clone();
        cx.background_executor().spawn(async move { let _ = r.save(); }).detach();
    }

    /// A day gone, as its weather was, drawn as a day to come is: its
    /// warmest and coldest, its sky, its rain; opened, its rain, its wind,
    /// its air's water, the sun's strength, its sunrise and its sunset.
    fn record_card(&mut self, day: Day, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (city, place) = self.weather_place().unwrap_or_default();
        let sample = self.main.weather.sample;
        if !sample && std::env::var_os("TOKI_GO").is_none() {
            self.ask_climate(cx);
        }
        let k: Kept = self.main.weather.record.as_ref()?.get(day)?.clone();
        let theme = cx.theme().clone();
        let light = !theme.mode.is_dark();
        let kind = weather::kind(&k.sky());
        let open = self.main.weather_open;
        let moving = self.motion.amount("weather-open", open, cx);
        let turned = moving.unwrap_or(if open { 1. } else { 0. });
        let key = "weather-head";
        let head = h_flex()
            .id(key)
            .relative()
            .px(px(12.))
            .py(px(10.))
            .gap(px(10.))
            .items_center()
            .rounded_t(px(14.))
            .rounded_b(px(14. * (1. - turned)))
            .cursor_pointer()
            .lights(key, theme.foreground.opacity(0.05))
            .on_click(cx.listener(|m, _, window, cx| {
                swallow_click(window, cx);
                m.main.weather_open = !m.main.weather_open;
                m.remember_main(cx);
                cx.notify();
            }))
            // Its city over it, whole: beside the numbers a long name was cut.
            .child(v_flex().flex_1().min_w_0().gap(px(3.)).child(div().text_size(px(11.5)).line_height(px(15.)).text_color(theme.muted_foreground).child(where_line(&city))).child(h_flex().gap(px(10.)).items_center()
            .child(symbol(kind, false, 34., light))
            .child(
                v_flex()
                    .flex_shrink_0()
                    .max_w(px(NAME_W))
                    .items_center()
                    .child(h_flex().whitespace_nowrap().text_size(px(20.)).line_height(px(26.)).font_weight(FontWeight::SEMIBOLD).child(words(temp(k.high))).child(span_low(temp(k.low), theme.muted_foreground)))
                    .child(div().max_w_full().text_center().text_size(px(12.)).font_weight(FontWeight::MEDIUM).child(words(kind_name(kind)))),
            )
            .child(v_flex().flex_1().min_w_0().items_end().gap(px(2.)).text_size(px(11.5)).text_color(theme.muted_foreground).when(k.rain >= 0.2, |d| d.child(div().whitespace_nowrap().child(words(rain_text(k.rain))))))))
            .child(Icon::default().path("icons/chevron-down.svg").with_size(px(14.)).text_color(theme.muted_foreground).rotate(radians(std::f32::consts::PI * turned)));
        let body = (open || moving.is_some()).then(|| {
            let sun = weather::sun(day, if sample { (-37.82, 144.97) } else { place });
            let local = |at: i64| crate::sys::moment(at as f64).minute;
            let mut facts: Vec<(&'static str, &'static str, String)> = vec![("icons/weather/umbrella.svg", t("Precipitation"), rain_text(k.rain))];
            if let Some(w) = k.wind {
                facts.push(("icons/weather/wind.svg", t("Wind"), wind_text(w)));
            }
            if let Some(h) = k.humidity {
                facts.push(("icons/droplet.svg", t("Humidity"), format!("{h:.0}%")));
            }
            if let Some(u) = k.uv {
                facts.push(("icons/weather/uv-index.svg", t("UV index"), format!("{u:.0}")));
            }
            if let Some((rise, set)) = sun {
                facts.push(("icons/weather/sunrise.svg", t("Sunrise"), crate::sys::time_text(local(rise))));
                facts.push(("icons/weather/sunset.svg", t("Sunset"), crate::sys::time_text(local(set))));
            }
            let grid = h_flex().flex_wrap().gap_x(px(12.)).gap_y(px(10.)).children(facts.into_iter().map(|(icon, name, value)| {
                h_flex()
                    .w(px(FACT_W))
                    .gap(px(8.))
                    .items_center()
                    .child(Icon::default().path(icon).with_size(px(15.)).text_color(theme.muted_foreground))
                    .child(v_flex().min_w_0().child(div().text_size(px(10.5)).text_color(theme.muted_foreground).child(words(name))).child(div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(words(value))))
            }));
            // Whose numbers they are, as each source asks.
            let source = if k.measured { t("NASA POWER") } else { t("MET Norway") };
            let foot = div().text_size(px(10.5)).text_color(theme.muted_foreground.opacity(0.8)).child(words(source));
            let body = v_flex().px(px(12.)).pb(px(10.)).pt(px(2.)).gap(px(12.)).child(div().h(px(1.)).bg(theme.foreground.opacity(0.07))).child(grid).child(foot);
            self.folding("weather-body", moving, body, cx)
        });
        Some(v_flex().rounded(px(14.)).bg(wash(kind, false, light)).child(head).children(body).into_any_element())
    }

    /// The year's temperatures by month, this year's: each month's average
    /// high and low as two lines, the band between them washed, over the
    /// ten years before's as two dashed lines. The month under the pointer,
    /// else this one, says its numbers over the chart.
    pub(crate) fn weather_year(&mut self, year: i32, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.weather_on() || year != self.today.year {
            return None;
        }
        self.take_units();
        if !self.main.weather.sample && std::env::var_os("TOKI_GO").is_none() {
            self.ask_climate(cx);
        }
        let c = self.main.weather.climate.clone()?;
        let theme = cx.theme().clone();
        let light = !theme.mode.is_dark();
        let (warm, cool) = (warm_ink(light), rain_ink(light));
        let now_month = usize::from(self.today.month) - 1;
        let chosen = self.main.climate_month.unwrap_or(now_month);
        let lows = c.this.iter().chain(&c.usual).flatten().map(|v| v.1).fold(f32::MAX, f32::min);
        let highs = c.this.iter().chain(&c.usual).flatten().map(|v| v.0).fold(f32::MIN, f32::max);
        if lows > highs {
            return None;
        }
        let (lo, hi) = ((lows / 5.).floor() * 5., (highs / 5.).ceil() * 5.);

        // Over the chart: the month's name, this year's high and low, and
        // the ten years before's quieter.
        let month = day_text(Shape::MonthName, Day::new(year, chosen as u8 + 1, 1));
        let pair = |v: Option<(f32, f32)>| v.map(|(h, l)| tf("H {high} L {low}", &[("high", &temp(h)), ("low", &temp(l))]));
        let said = v_flex()
            .gap(px(2.))
            .child(h_flex().gap(px(8.)).items_baseline().child(div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(words(month))).children(pair(c.this[chosen]).map(|p| div().text_size(px(13.)).font_weight(FontWeight::MEDIUM).child(words(p)))))
            .children(pair(c.usual[chosen]).map(|p| div().text_size(px(11.5)).text_color(theme.muted_foreground).child(words(format!("{} · {p}", t("10-year average"))))));

        // The temperatures down its left, one at each faint line.
        let mut ticks = Vec::new();
        let mut v = lo;
        while v <= hi + 0.01 {
            ticks.push(v);
            v += 5.;
        }
        let axis = div().w(px(AXIS_W)).flex_shrink_0().h(px(CHART_H)).relative().children(ticks.into_iter().map(|v| {
            let y = CHART_PAD + (hi - v) / (hi - lo).max(1.) * (CHART_H - 2. * CHART_PAD);
            div().absolute().right(px(6.)).top(px(y - 7.)).h(px(14.)).text_size(px(10.)).line_height(px(14.)).text_color(theme.muted_foreground).child(words(temp(v)))
        }));
        // The chart, drawn on a canvas.
        let (this, usual) = (c.this.clone(), c.usual.clone());
        let grid_ink = theme.foreground.opacity(0.07);
        let ring = theme.background;
        let chart = canvas(
            |_, _, _| {},
            move |b, _, window, _| {
                let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
                let pad = CHART_PAD;
                let x = |i: usize| b.origin.x + px((i as f32 + 0.5) * w / 12.);
                let y = |v: f32| b.origin.y + px(pad + (hi - v) / (hi - lo).max(1.) * (h - 2. * pad));
                // Faint lines at every five degrees.
                let mut v = lo;
                while v <= hi + 0.01 {
                    window.paint_quad(fill(Bounds::new(point(b.origin.x, y(v)), size(b.size.width, px(1.))), grid_ink));
                    v += 5.;
                }
                // The month chosen, a faint column.
                window.paint_quad(fill(Bounds::new(point(x(chosen) - px(w / 24.), b.origin.y), size(px(w / 12.), b.size.height)), grid_ink).corner_radii(px(4.)));
                let line = |points: &[Point<Pixels>], width: f32, dashed: bool, ink: Hsla, window: &mut Window| {
                    if points.len() < 2 {
                        return;
                    }
                    let mut p = PathBuilder::stroke(px(width));
                    if dashed {
                        p = p.dash_array(&[px(3.), px(3.)]);
                    }
                    smooth(&mut p, points);
                    if let Ok(path) = p.build() {
                        window.paint_path(path, ink);
                    }
                };
                let pts = |row: &[Option<(f32, f32)>], high: bool| row.iter().enumerate().filter_map(|(i, v)| v.map(|(hv, lv)| point(x(i), y(if high { hv } else { lv })))).collect::<Vec<_>>();
                line(&pts(&usual, true), 1.25, true, warm.opacity(0.55), window);
                line(&pts(&usual, false), 1.25, true, cool.opacity(0.55), window);
                // This year's band, its highs along and its lows back.
                let (top, foot) = (pts(&this, true), pts(&this, false));
                if top.len() > 1 {
                    let mut band = PathBuilder::fill();
                    smooth(&mut band, &top);
                    let back: Vec<Point<Pixels>> = foot.iter().rev().copied().collect();
                    band.line_to(back[0]);
                    smooth_on(&mut band, &back);
                    band.close();
                    if let Ok(path) = band.build() {
                        window.paint_path(path, warm.opacity(0.1));
                    }
                }
                line(&top, 2., false, warm, window);
                line(&foot, 2., false, cool, window);
                for (i, v) in this.iter().enumerate() {
                    let Some((hv, lv)) = v else { continue };
                    let r = if i == chosen { 4. } else { 2.5 };
                    for (yv, ink) in [(*hv, warm), (*lv, cool)] {
                        let at = point(x(i) - px(r), y(yv) - px(r));
                        if i == chosen {
                            window.paint_quad(fill(Bounds::new(at - point(px(1.5), px(1.5)), size(px(2. * r + 3.), px(2. * r + 3.))), ring).corner_radii(px(r + 1.5)));
                        }
                        window.paint_quad(fill(Bounds::new(at, size(px(2. * r), px(2. * r))), ink).corner_radii(px(r)));
                    }
                }
            },
        )
        .size_full();
        // Twelve columns over it, each choosing its month under the pointer.
        let columns = h_flex().absolute().inset_0().children((0..12).map(|i| {
            div().id(("climate-month", i)).flex_1().h_full().on_hover(cx.listener(move |m, on: &bool, _, cx| {
                if *on {
                    m.main.climate_month = Some(i);
                } else if m.main.climate_month == Some(i) {
                    m.main.climate_month = None;
                }
                cx.notify();
            }))
        }));
        let months = h_flex().children((0..12).map(|i| {
            div()
                .flex_1()
                .text_align(TextAlign::Center)
                .text_size(px(10.5))
                .text_color(if i == now_month { theme.link } else if i == chosen { theme.foreground } else { theme.muted_foreground })
                .when(i == now_month, |d| d.font_weight(FontWeight::SEMIBOLD))
                .child(format!("{}", i + 1))
        }));
        // What the lines are, and whose the numbers are.
        let key = |dashed: bool, label: &'static str| {
            h_flex().gap(px(5.)).items_center().child(if dashed { h_flex().gap(px(2.)).children((0..3).map(|_| div().w(px(3.)).h(px(1.5)).bg(theme.muted_foreground))).into_any_element() } else { div().w(px(13.)).h(px(2.)).rounded_full().bg(theme.muted_foreground).into_any_element() }).child(words(label))
        };
        let foot = h_flex().flex_wrap().gap_x(px(12.)).gap_y(px(3.)).items_center().text_size(px(10.5)).text_color(theme.muted_foreground).child(key(false, t("This year"))).child(key(true, t("10-year average"))).child(div().ml_auto().child(words(self.weather_place().map(|(city, _)| city).filter(|c| !c.is_empty()).map_or(t("NASA POWER").to_string(), |city| format!("{city} · {}", t("NASA POWER"))))));
        let card = v_flex()
            .p(px(12.))
            .gap(px(10.))
            .rounded(px(14.))
            .bg(theme.foreground.opacity(0.04))
            .child(said)
            .child(v_flex().gap(px(4.)).child(h_flex().child(axis).child(div().flex_1().relative().h(px(CHART_H)).child(chart).child(columns))).child(h_flex().child(div().w(px(AXIS_W)).flex_shrink_0()).child(div().flex_1().child(months))))
            .child(foot);
        Some(coming(card, self.main.weather.climate_came).into_any_element())
    }

    /// The week's weather: a day a line, its symbol, its rain, and its
    /// range on a bar from the week's coldest to its warmest.
    pub(crate) fn weather_week(&mut self, first: Day, cx: &mut Context<Self>) -> Option<AnyElement> {
        let came = self.main.weather.came;
        let forecast = self.forecast(cx)?;
        let theme = cx.theme().clone();
        let all = self.by_day(&forecast);
        // A day gone as it was kept, a day to come as it is forecast.
        let today = self.today;
        let record = self.main.weather.record.as_ref();
        let week: Vec<Daily> = (0..7)
            .filter_map(|n| {
                let day = first.plus(n);
                if day < today {
                    let k = record?.get(day)?;
                    return Some(Daily { day, high: k.high, low: k.low, symbol: Some(k.sky()), rain: k.rain, chance: None, wind: k.wind.unwrap_or(0.), uv: k.uv });
                }
                all.iter().find(|d| d.day == day).cloned()
            })
            .collect();
        if week.is_empty() {
            return None;
        }
        let light = !theme.mode.is_dark();
        let lo = week.iter().map(|d| d.low).fold(f32::MAX, f32::min);
        let hi = week.iter().map(|d| d.high).fold(f32::MIN, f32::max);
        let span = (hi - lo).max(1.);
        let now_temp = forecast.at(crate::sys::now() as i64).map(|s| s.temp);
        let rows = week.into_iter().map(|d| {
            let key = format!("weather-day-{}", d.day.number());
            let k = d.symbol.as_deref().map(weather::kind);
            let name = if d.day == self.today { t("Today").to_string() } else { day_text(Shape::WeekdayShort, d.day) };
            let (from, to) = ((d.low - lo) / span, (d.high - lo) / span);
            let dot = (d.day == self.today).then_some(now_temp).flatten().map(|n| ((n - lo) / span).clamp(0., 1.));
            let day = d.day;
            h_flex()
                .id(SharedString::from(key.clone()))
                .relative()
                .h(px(32.))
                .px(px(6.))
                .mx(px(-6.))
                .gap(px(10.))
                .items_center()
                .rounded(px(8.))
                .cursor_pointer()
                .lights(key, theme.foreground.opacity(0.06))
                .on_click(cx.listener(move |m, _, window, cx| {
                    swallow_click(window, cx);
                    m.main_choose(day, cx);
                }))
                .child(div().w(px(38.)).flex_shrink_0().text_size(px(12.5)).font_weight(if d.day == self.today { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(words(name)))
                .child(div().w(px(22.)).flex_shrink_0().children(k.map(|k| symbol(k, false, 20., light))))
                .child(div().w(px(44.)).flex_shrink_0().whitespace_nowrap().text_size(px(10.5)).text_color(rain_ink(light)).when(d.rain >= 0.5, |e| e.child(words(rain_text(d.rain)))))
                .child(div().w(px(30.)).flex_shrink_0().text_align(TextAlign::Right).text_size(px(12.5)).text_color(theme.muted_foreground).child(words(temp(d.low))))
                .child(range_bar(from, to, dot, &theme))
                .child(div().w(px(30.)).flex_shrink_0().text_size(px(12.5)).font_weight(FontWeight::MEDIUM).child(words(temp(d.high))))
        });
        let city = self.weather_place().map(|(city, _)| city).unwrap_or_default();
        let place = div().pb(px(2.)).text_size(px(11.5)).text_color(theme.muted_foreground).child(where_line(&city));
        Some(coming(v_flex().gap(px(2.)).child(place).children(rows), came).into_any_element())
    }
}

/// The city a day's weather is of, cut where it is long.
fn where_line(city: &str) -> AnyElement {
    div().max_w_full().truncate().whitespace_nowrap().child(words(city.to_string())).into_any_element()
}

/// A day's coldest after its warmest, quieter: ` / 13°`.
fn span_low(low: String, ink: Hsla) -> impl IntoElement {
    div().text_color(ink).font_weight(FontWeight::MEDIUM).child(words(format!("\u{2009}/\u{2009}{low}")))
}

/// Drawn in, a little at a time, the first time it comes.
fn coming(el: Div, came: Option<Instant>) -> Div {
    let Some(at) = came else { return el };
    let (t, moving) = crate::widgets::run(at, Duration::from_millis(300));
    if !moving {
        return el;
    }
    el.opacity(t).child(crate::widgets::next_frame())
}

/// A day's range on the week's: a track, the range on it from cool to warm,
/// and now as a dot on today's.
fn range_bar(from: f32, to: f32, dot: Option<f32>, theme: &gpui_component::Theme) -> impl IntoElement {
    let (cool, warm) = (hsla(0.57, 0.65, 0.55, 1.), hsla(0.09, 0.85, 0.55, 1.));
    let mix = |t: f32| hsla(cool.h + (warm.h - cool.h) * t, cool.s + (warm.s - cool.s) * t, 0.55, 1.);
    div().flex_1().h(px(5.)).relative().rounded_full().bg(theme.foreground.opacity(0.08)).child(
        div()
            .absolute()
            .top_0()
            .bottom_0()
            .left(relative(from))
            .w(relative((to - from).max(0.04)))
            .rounded_full()
            .bg(linear_gradient(90., linear_color_stop(mix(from), 0.), linear_color_stop(mix(to), 1.))),
    )
    .children(dot.map(|d| div().absolute().top(px(-2.)).left(relative(d)).ml(px(-4.5)).size(px(9.)).rounded_full().border_2().border_color(theme.background).bg(theme.foreground)))
}

/// The units the weather is told in.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Units {
    /// °C, km/h, mm.
    Metric,
    /// °F, mph, inches.
    Us,
    /// °C, mph, mm: Britain's forecasts.
    Uk,
}

impl Units {
    /// As the settings say (`system`, `metric`, `us`, `uk`): the system's
    /// by its Temperature, and Britain's by its region.
    pub(crate) fn of(key: &str) -> Self {
        match key {
            "metric" => Units::Metric,
            "us" => Units::Us,
            "uk" => Units::Uk,
            _ if crate::sys::fahrenheit() => Units::Us,
            _ if crate::sys::region().as_deref() == Some("GB") => Units::Uk,
            _ => Units::Metric,
        }
    }
}

thread_local! {
    /// The units of the weather being drawn, set as it is drawn.
    static UNITS: std::cell::Cell<Units> = const { std::cell::Cell::new(Units::Metric) };
}

fn units() -> Units {
    UNITS.with(|u| u.get())
}

impl Toki {
    /// The units the settings ask for, for what is drawn next.
    fn take_units(&self) {
        let u = Units::of(self.cfg.calendar.units.as_deref().unwrap_or("system"));
        UNITS.with(|c| c.set(u));
    }
}

/// A temperature in the units chosen: 23° in Celsius, or in Fahrenheit.
pub(crate) fn temp(c: f32) -> String {
    let v = if units() == Units::Us { c * 9. / 5. + 32. } else { c };
    format!("{:.0}°", v.round() + 0.)
}

/// An amount of rain alone, its unit left to the facts under the hours.
fn rain_amount(mm: f32) -> String {
    rain_text(mm).split_whitespace().next().unwrap_or_default().to_string()
}

/// Rain or snow as water, in mm, or in inches where the Mac measures so.
fn rain_text(mm: f32) -> String {
    if units() == Units::Us {
        tf("{n} in", &[("n", &format!("{:.2}", mm / 25.4).trim_end_matches('0').trim_end_matches('.').to_string())])
    } else {
        tf("{n} mm", &[("n", &format!("{:.1}", mm).trim_end_matches(".0").to_string())])
    }
}

fn wind_text(ms: f32) -> String {
    if units() != Units::Metric {
        tf("{n} mph", &[("n", &format!("{:.0}", ms * 2.237))])
    } else {
        tf("{n} km/h", &[("n", &format!("{:.0}", ms * 3.6))])
    }
}

fn kind_name(k: Kind) -> &'static str {
    match k {
        Kind::Clear => t("Clear sky"),
        Kind::Fair => t("Mostly clear"),
        Kind::Partly => t("Partly cloudy"),
        Kind::Cloudy => t("Cloudy"),
        Kind::Fog => t("Fog"),
        Kind::LightRain => t("Light rain"),
        Kind::Rain => t("Rain"),
        Kind::HeavyRain => t("Heavy rain"),
        Kind::Sleet => t("Sleet"),
        Kind::Snow => t("Snow"),
        Kind::Thunder => t("Thunderstorms"),
    }
}

/// A path through points, smooth: each piece a cubic whose handles follow
/// the points either side (Catmull-Rom).
fn smooth(p: &mut PathBuilder, points: &[Point<Pixels>]) {
    p.move_to(points[0]);
    smooth_on(p, points);
}

/// The same, from where the path stands at the first point.
fn smooth_on(p: &mut PathBuilder, points: &[Point<Pixels>]) {
    let at = |i: isize| points[i.clamp(0, points.len() as isize - 1) as usize];
    for i in 0..points.len() as isize - 1 {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let ctrl_a = point(b.x + (c.x - a.x) / 6., b.y + (c.y - a.y) / 6.);
        let ctrl_b = point(c.x - (d.x - b.x) / 6., c.y - (d.y - b.y) / 6.);
        p.cubic_bezier_to(c, ctrl_a, ctrl_b);
    }
}

fn warm_ink(light: bool) -> Hsla {
    if light { hsla(0.04, 0.78, 0.55, 1.) } else { hsla(0.04, 0.85, 0.65, 1.) }
}

fn sun_ink(light: bool) -> Hsla {
    if light { hsla(0.11, 0.9, 0.5, 1.) } else { hsla(0.12, 0.9, 0.6, 1.) }
}

fn moon_ink(light: bool) -> Hsla {
    if light { hsla(0.64, 0.35, 0.55, 1.) } else { hsla(0.64, 0.45, 0.75, 1.) }
}

fn cloud_ink(light: bool) -> Hsla {
    if light { hsla(0.6, 0.08, 0.55, 1.) } else { hsla(0.6, 0.08, 0.72, 1.) }
}

fn rain_ink(light: bool) -> Hsla {
    if light { hsla(0.58, 0.75, 0.48, 1.) } else { hsla(0.58, 0.8, 0.65, 1.) }
}

fn snow_ink(light: bool) -> Hsla {
    if light { hsla(0.55, 0.6, 0.62, 1.) } else { hsla(0.55, 0.7, 0.8, 1.) }
}

/// The card's ground: a faint wash of the weather's own color.
fn wash(k: Kind, night: bool, light: bool) -> Hsla {
    let ink = match k {
        Kind::Clear | Kind::Fair if night => moon_ink(light),
        // The sun's yellow laid thin on a dark ground is olive: there the day's sky is.
        Kind::Clear | Kind::Fair | Kind::Partly if !light => hsla(0.57, 0.6, 0.62, 1.),
        Kind::Clear | Kind::Fair | Kind::Partly => sun_ink(light),
        Kind::LightRain | Kind::Rain | Kind::HeavyRain | Kind::Thunder | Kind::Sleet => rain_ink(light),
        Kind::Snow => snow_ink(light),
        _ => cloud_ink(light),
    };
    ink.opacity(if light { 0.08 } else { 0.1 })
}

/// A symbol drawn in its layers, each in its color.
pub(crate) fn symbol(k: Kind, night: bool, size: f32, light: bool) -> AnyElement {
    let layer = |path: &'static str, ink: Hsla| Icon::default().path(path).with_size(px(size)).text_color(ink).absolute().top_0().left_0().into_any_element();
    let star = if night { ("icons/weather/moon.svg", moon_ink(light)) } else { ("icons/weather/sun.svg", sun_ink(light)) };
    let small = if night { ("icons/weather/partly-moon.svg", moon_ink(light)) } else { ("icons/weather/partly-sun.svg", sun_ink(light)) };
    let cloud = cloud_ink(light);
    let layers: Vec<AnyElement> = match k {
        Kind::Clear => vec![layer(star.0, star.1)],
        Kind::Fair | Kind::Partly => vec![layer(small.0, small.1), layer("icons/weather/partly-cloud.svg", cloud)],
        Kind::Cloudy => vec![layer("icons/weather/cloud.svg", cloud)],
        Kind::Fog => vec![layer("icons/weather/fog.svg", cloud)],
        Kind::LightRain => vec![layer("icons/weather/cloud-top.svg", cloud), layer("icons/weather/drizzle.svg", rain_ink(light))],
        Kind::Rain => vec![layer("icons/weather/cloud-top.svg", cloud), layer("icons/weather/rain.svg", rain_ink(light))],
        Kind::HeavyRain => vec![layer("icons/weather/cloud-top.svg", cloud), layer("icons/weather/pour.svg", rain_ink(light))],
        Kind::Sleet => vec![layer("icons/weather/cloud-top.svg", cloud), layer("icons/weather/sleet.svg", snow_ink(light))],
        Kind::Snow => vec![layer("icons/weather/cloud-top.svg", cloud), layer("icons/weather/snow.svg", snow_ink(light))],
        Kind::Thunder => vec![layer("icons/weather/cloud-top.svg", cloud), layer("icons/weather/bolt.svg", sun_ink(light))],
    };
    div().size(px(size)).flex_shrink_0().relative().children(layers).into_any_element()
}
