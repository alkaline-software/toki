//! The city the weather is for (Settings, Calendar): the time zone's until the
//! person types one. A pill drops a card with a field; what is typed is looked
//! for among the zones' own cities, which are here, and in the search of
//! places (`toki_core::cities`), and one chosen is the weather's from then on.
//! A person in Hangzhou or Seattle had Shanghai's weather or Los Angeles', with
//! nothing to change it (the owner's decision, December 29, 2026). It needs no
//! permission for the location.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use settings_panel::CONTROL_W;
use toki_core::cities;
use toki_core::config::City;

use crate::i18n::{t, tf};
use crate::menu::{float, Stand};
use crate::toki::Toki;
use crate::widgets::{hover_layer, lit, swallow_click, MENU_OUT};

/// What the pill keeps its place under.
pub(crate) const PILL: &str = "weather-city";
/// A key more and the search waits this long for the next.
const TYPED: Duration = Duration::from_millis(280);
const ROW_H: f32 = 30.;

/// The card that finds a city.
#[derive(Clone)]
struct Open {
    query: Entity<InputState>,
    stand: Stand,
    born: Rc<Cell<Option<Instant>>>,
}

#[derive(Default)]
pub(crate) struct Cities {
    open: Option<Open>,
    gone: Option<(Open, Instant)>,
    /// Which line the keys are on.
    at: usize,
    /// What the search found for the words asked last, and how it stands.
    found: Vec<City>,
    asked: u64,
    asking: bool,
    failed: bool,
    /// The zones' cities, in the language they were named in.
    zones: Option<(&'static str, Arc<Vec<(String, City)>>)>,
}

impl Cities {
    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Put away with the window or the page it stands on.
    pub fn shut(&mut self) {
        (self.open, self.gone) = (None, None);
    }
}

/// A line of the card.
#[derive(Clone, PartialEq)]
enum Line {
    /// The time zone's city.
    Zone,
    City(City),
}

impl Toki {
    /// What the pill says: the city chosen, or the zone's.
    pub(crate) fn city_words(&self) -> String {
        match &self.cfg.calendar.city {
            Some(c) => c.name.clone(),
            None => self.zone_words_for_city(),
        }
    }

    fn zone_words_for_city(&self) -> String {
        let zone = self.cfg.calendar.time_zone.clone().or_else(crate::sys::mac_zone);
        match crate::sys::zone_city(zone.as_deref()) {
            city if city.is_empty() => t("By time zone").into(),
            city => tf("By time zone ({city})", &[("city", &city)]),
        }
    }

    /// The card under the pill, or put away by a second press on it.
    pub(crate) fn toggle_cities(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.cities.is_open() {
            return self.shut_cities(window, cx);
        }
        self.menus.close(cx);
        let Some(under) = self.anchors.borrow().get(PILL).copied() else { return };
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search cities")));
        cx.subscribe_in(&query, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => this.look_for_city(cx),
            InputEvent::PressEnter { .. } => this.choose_city(None, window, cx),
            _ => {}
        })
        .detach();
        window.focus(&query.read(cx).focus_handle(cx), cx);
        let stand = Stand::by(under, under.left(), false).staying();
        let c = &mut self.cities;
        (c.at, c.asking, c.failed, c.gone) = (0, false, false, None);
        c.found.clear();
        c.open = Some(Open { query, stand, born: Rc::default() });
        self.name_zones(cx);
        cx.notify();
    }

    pub(crate) fn shut_cities(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(open) = self.cities.open.take() else { return };
        self.cities.gone = Some((open, Instant::now()));
        if let Some(focus) = self.settings_focus.clone() {
            window.focus(&focus, cx);
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MENU_OUT + Duration::from_millis(20)).await;
            let _ = this.update(cx, |_, cx| cx.notify());
        })
        .detach();
        cx.notify();
    }

    /// The zones' cities named in the window's language, once, away from its
    /// thread: the system is asked for four hundred.
    fn name_zones(&mut self, cx: &mut Context<Self>) {
        let lang = crate::i18n::lang();
        if self.cities.zones.as_ref().is_some_and(|(l, _)| *l == lang) {
            return;
        }
        let named = cx.background_spawn(async move {
            let all = cities::zones(toki_core::weather::zone_table());
            all.into_iter().filter_map(|(zone, country, (lat, lon))| {
                let name = crate::sys::zone_city_in(&zone, lang);
                let region = Some(crate::sys::country_name(&country, lang)).filter(|c| *c != name).unwrap_or_default();
                (!name.is_empty()).then_some((zone, City { region, name, lat, lon }))
            }).collect::<Vec<_>>()
        });
        cx.spawn(async move |this, cx| {
            let named = named.await;
            let _ = this.update(cx, |this, cx| {
                this.cities.zones = Some((lang, Arc::new(named)));
                cx.notify();
            });
        })
        .detach();
    }

    fn typed_city(&self, cx: &App) -> String {
        self.cities.open.as_ref().or(self.cities.gone.as_ref().map(|(o, _)| o)).map(|o| o.query.read(cx).value().trim().to_string()).unwrap_or_default()
    }

    /// What is typed looked for in the search, once the typing rests. An
    /// answer to words since changed is let go.
    fn look_for_city(&mut self, cx: &mut Context<Self>) {
        let typed = self.typed_city(cx);
        let c = &mut self.cities;
        c.asked += 1;
        c.at = 0;
        let asked = c.asked;
        let ask = typed.chars().count() >= cities::LEAST;
        (c.asking, c.failed) = (ask, false);
        if !ask {
            c.found.clear();
        }
        cx.notify();
        // A script's copy asks the network nothing.
        if !ask || std::env::var_os("TOKI_GO").is_some() {
            self.cities.asking = false;
            return;
        }
        let lang = crate::i18n::lang();
        let client = format!("Toki/{} github.com/{}", toki_core::update::current_version(), toki_core::update::REPO);
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TYPED).await;
            if !this.read_with(cx, |this, _| this.cities.asked == asked).unwrap_or(false) {
                return;
            }
            let got = cx.background_spawn(async move {
                // The names are kept in the simplified writing alone.
                let traditional = lang == "zh-Hant";
                let name = if traditional { crate::sys::written_in(&typed, false) } else { typed };
                let mut found = cities::search(&name, lang.split('-').next().unwrap_or("en"), &client)?;
                if traditional {
                    for c in &mut found {
                        (c.name, c.region) = (crate::sys::written_in(&c.name, true), crate::sys::written_in(&c.region, true));
                    }
                }
                Ok::<_, String>(found)
            })
            .await;
            let _ = this.update(cx, |this, cx| {
                if this.cities.asked != asked {
                    return;
                }
                this.cities.asking = false;
                match got {
                    Ok(found) => this.cities.found = found,
                    Err(why) => {
                        eprintln!("toki: cities: {why}");
                        this.cities.found.clear();
                        this.cities.failed = true;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The card's lines: with nothing typed the zone's city and the one
    /// chosen; else the cities of that name.
    fn city_lines(&self, cx: &App) -> Vec<Line> {
        let typed = self.typed_city(cx);
        if typed.is_empty() {
            return std::iter::once(Line::Zone).chain(self.cfg.calendar.city.clone().map(Line::City)).collect();
        }
        let at_hand = self.cities.zones.as_ref().map(|(_, all)| cities::at_hand(&typed, all)).unwrap_or_default();
        cities::together(&typed, &at_hand, &self.cities.found).into_iter().map(Line::City).collect()
    }

    fn step_city(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.city_lines(cx).len() as isize;
        if n > 0 {
            self.cities.at = (self.cities.at as isize + by).rem_euclid(n) as usize;
            cx.notify();
        }
    }

    fn choose_city(&mut self, line: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(line) = self.city_lines(cx).get(line.unwrap_or(self.cities.at)).cloned() else { return };
        self.set_city(match line { Line::Zone => None, Line::City(c) => Some(c) }, cx);
        self.shut_cities(window, cx);
    }

    /// The weather is another place's: asked for at once, whatever the last
    /// asking came to.
    pub(crate) fn set_city(&mut self, city: Option<City>, cx: &mut Context<Self>) {
        self.edit(move |c| c.calendar.city = city.clone(), false, cx);
        self.weather_moved();
        cx.notify();
    }

    /// The row's control: the city, on a pill that drops the card.
    pub(crate) fn city_pill(&self, on: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let light = if self.cities.is_open() { 1. } else { lit(PILL) };
        let pill = settings_panel::pick(None, self.city_words(), if on { light } else { 0. }, &theme).id(PILL).w(CONTROL_W).child(crate::widgets::anchor(&self.anchors, PILL)).when(on, |d| {
            d.cursor_pointer().child(hover_layer(PILL)).on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation()).on_click(cx.listener(|this, _, window, cx| {
                swallow_click(window, cx);
                this.toggle_cities(window, cx);
            }))
        });
        crate::widgets::dimmed(pill, !on)
    }

    pub(crate) fn render_cities(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (open, going) = match (&self.cities.open, &self.cities.gone) {
            (Some(o), _) => (o.clone(), None),
            (None, Some((o, at))) if at.elapsed() < MENU_OUT => (o.clone(), Some(at.elapsed())),
            _ => return None,
        };
        let theme = cx.theme().clone();
        let field = h_flex()
            .mx(px(8.))
            .mt(px(8.))
            .h(px(30.))
            .px(px(9.))
            .gap(px(7.))
            .items_center()
            .rounded(px(8.))
            .bg(gpui_component::input::ground(&theme))
            .text_size(px(13.))
            // Before the field, whose own ↑ and ↓ go to its start and end.
            .capture_action(cx.listener(|this, _: &gpui_component::input::MoveUp, _, cx| {
                this.step_city(-1, cx);
                cx.stop_propagation();
            }))
            .capture_action(cx.listener(|this, _: &gpui_component::input::MoveDown, _, cx| {
                this.step_city(1, cx);
                cx.stop_propagation();
            }))
            .child(Icon::default().path("icons/search.svg").with_size(px(13.)).text_color(theme.muted_foreground))
            .child(div().flex_1().min_w_0().child(Input::new(&open.query).appearance(false).bordered(false).px_0()));
        let chosen = self.cfg.calendar.city.clone().map_or(Line::Zone, Line::City);
        let lines = self.city_lines(cx);
        let typed = !self.typed_city(cx).is_empty();
        let rows: Vec<AnyElement> = lines
            .into_iter()
            .enumerate()
            .map(|(n, line)| {
                let hover = format!("city-{n}");
                let (icon, name, region) = match &line {
                    Line::Zone => ("icons/clock.svg", self.zone_words_for_city(), String::new()),
                    Line::City(c) => ("icons/map-pin.svg", c.name.clone(), c.region.clone()),
                };
                let ticked = line == chosen;
                let on = if n == self.cities.at { 1. } else { 0.6 * lit(&hover) };
                h_flex()
                    .id(("city", n))
                    .relative()
                    .h(px(ROW_H))
                    .px(px(9.))
                    .gap(px(8.))
                    .items_center()
                    .rounded(px(7.))
                    .cursor_pointer()
                    .text_size(px(13.))
                    .bg(theme.foreground.opacity(0.08 * on))
                    .child(hover_layer(hover))
                    .child(Icon::default().path(icon).with_size(px(14.)).flex_shrink_0().text_color(theme.muted_foreground))
                    .child(div().flex_shrink_0().max_w(px(220.)).truncate().child(name))
                    .child(div().flex_1().min_w_0().truncate().text_size(px(12.)).text_color(theme.muted_foreground).child(region))
                    .when(ticked, |d| d.child(Icon::default().path("icons/check.svg").with_size(px(13.)).flex_shrink_0().text_color(theme.link)))
                    .when(going.is_none(), |d| d.on_click(cx.listener(move |this, _, window, cx| {
                        swallow_click(window, cx);
                        this.choose_city(Some(n), window, cx);
                    })))
                    .into_any_element()
            })
            .collect();
        // What there is to say where no city stands: nothing while it is asked.
        let said = (rows.is_empty() && typed && !self.cities.asking).then(|| if self.cities.failed { t("Couldn't look for cities.") } else { t("No city of that name") });
        let body = v_flex().w(CONTROL_W).child(field).child(v_flex().p(px(5.)).min_h(px(ROW_H + 10.)).children(rows).children(said.map(|w| div().h(px(ROW_H)).px(px(9.)).flex().items_center().text_size(px(12.5)).text_color(theme.muted_foreground).child(w))));
        let close = Rc::new(|this: &mut Self, cx: &mut Context<Self>| {
            let (Some(h), me) = (this.settings, cx.weak_entity()) else { return };
            cx.defer(move |cx| {
                let _ = h.update(cx, |_, window, cx| {
                    let _ = me.update(cx, |this, cx| this.shut_cities(window, cx));
                });
            });
        });
        Some(float(body, &open.stand, &open.born, going, close, cx))
    }

    /// For a script: the card opened, words typed in it, a line chosen.
    pub(crate) fn probe_cities(&mut self, typed: &str, cx: &mut Context<Self>) {
        let (Some(h), me, typed) = (self.settings, cx.weak_entity(), typed.replace('+', " ")) else { return };
        cx.defer(move |cx| {
            let _ = h.update(cx, |_, window, cx| {
                let _ = me.update(cx, |this, cx| {
                    if let Some(n) = typed.strip_prefix("line:").and_then(|n| n.parse().ok()) {
                        return this.choose_city(Some(n), window, cx);
                    }
                    if !this.cities.is_open() || typed.is_empty() {
                        this.toggle_cities(window, cx);
                    }
                    if let Some(open) = this.cities.open.clone().filter(|_| !typed.is_empty()) {
                        open.query.update(cx, |s, cx| s.set_value(typed.clone(), window, cx));
                        this.look_for_city(cx);
                    }
                });
            });
        });
    }
}
