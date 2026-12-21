//! Settings, Font: what the calendar and a row's details are set in. The
//! faces for every script but Chinese, Japanese and Korean, the serifs over
//! the sans serifs, with the machine's own past a line (the system's, and
//! under it one of the person's choice); the faces for those three; and
//! which of the two sets digits and symbols. Each face is a tile drawn in
//! itself, five to a row. From Onyx's font page (`onyx/crates/onyx-app/src/settings.rs`),
//! which has a third for code.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::scroll::ScrollableElement as _;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

use toki_core::config::Config;

use crate::fonts::{cjk_native, ready, Families, Slot, AUTO, CJK, CUSTOM, SANS, SERIFS, SYSTEM};
use crate::i18n::{t, tf};
use crate::settings::{group, line};
use crate::toki::Toki;
use crate::widgets::{chosen, choice_pill, hover_layer, lit, mix, next_frame, swallow_click, tip, Press};

const TILE_H: f32 = 58.;
const TILE_GAP: f32 = 8.;
const TILE_PAD: f32 = 12.;
/// A tile's sample: two letters, or a face's name in its own writing.
const LATIN_PX: f32 = 20.;
const CJK_PX: f32 = 16.;
/// What sets the digits, its two choices wide enough in every language.
const MARKS_W: f32 = 336.;
/// A row of the list of the machine's faces.
const FONT_ROW_H: f32 = 30.;

/// What the font page keeps.
#[derive(Default)]
pub(crate) struct Faces {
    /// The list open for a row's Custom tile, and the line ↑ and ↓ are on.
    list: Option<(Slot, usize)>,
    query: Option<Entity<InputState>>,
    scroll: ScrollHandle,
    /// The machine's families, read the first time the list is opened.
    families: Option<Rc<Families>>,
    reading: bool,
    /// What the search found, kept until it or the list changes.
    #[allow(clippy::type_complexity)]
    rows: RefCell<Option<(Slot, String, usize, Rc<Vec<String>>)>>,
    /// Where each Custom tile stands, for its list.
    tiles: Rc<RefCell<HashMap<Slot, Bounds<Pixels>>>>,
    /// The faces on their way, with the bytes so far, and those that did
    /// not come.
    fetching: HashMap<&'static str, Arc<AtomicU64>>,
    failed: HashSet<&'static str>,
}

impl Faces {
    pub fn open(&self) -> bool {
        self.list.is_some()
    }

    pub fn shut(&mut self) {
        self.list = None;
    }
}

fn megabytes(bytes: u64) -> String {
    if bytes >= 1_000_000 { format!("{:.1} MB", bytes as f64 / 1e6) } else { format!("{} KB", bytes.div_ceil(1000)) }
}

impl Toki {
    pub(crate) fn font_rows(&mut self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let f = self.cfg.font.clone();
        let window_face = theme.font_family.clone();
        let tile_ground = if theme.mode.is_dark() { theme.muted } else { theme.popover };
        // A face not fetched yet draws its sample in the window's face,
        // quiet, with a mark at its corner: the arrow to fetch it, or the
        // alert when the last try failed; while it comes, a line along the
        // tile's foot fills. A press fetches it and then chooses it.
        let tile = |key: &'static str, active: bool, family: SharedString, sample: SharedString, sample_px: f32, name: SharedString| {
            let here = ready(key);
            let failed = self.faces.failed.contains(key);
            let pack = toki_core::faces::pack(key);
            let came = self.faces.fetching.get(key).zip(pack).map(|(done, p)| (done.load(Ordering::Relaxed) as f32 / p.bytes.max(1) as f32).clamp(0., 1.));
            let quiet = theme.muted_foreground;
            // On its way, the line along its foot says how far.
            let words: Option<SharedString> = (!here && came.is_none()).then(|| match failed {
                true => t("Download failed").into(),
                false => tf("Download {size}", &[("size", &pack.map_or_else(String::new, |p| megabytes(p.bytes)))]).into(),
            });
            let mark = (!here).then(|| {
                let (icon, ink) = if failed && came.is_none() { ("icons/triangle-alert.svg", theme.danger) } else { ("icons/download.svg", quiet) };
                div().absolute().top(px(7.)).right(px(8.)).child(Icon::default().path(icon).with_size(px(12.)).text_color(ink))
            });
            let bar = came.map(|part| div().absolute().left(px(10.)).right(px(10.)).bottom(px(3.)).h(px(2.)).rounded_full().bg(theme.border).child(div().h_full().w(relative(part)).rounded_full().bg(theme.primary)));
            v_flex()
                .id(SharedString::from(format!("face-{key}")))
                .relative()
                .flex_1()
                .min_w_0()
                .h(px(TILE_H))
                .px(px(10.))
                .justify_center()
                .rounded(px(10.))
                .border_1()
                .cursor_pointer()
                .map(|d| {
                    // The chosen one's edge and wash come and go with it.
                    let (on, moving) = chosen(&format!("set-face-on-{key}"), active);
                    d.bg(mix(tile_ground, theme.primary.opacity(0.08), on))
                        .border_color(mix(mix(theme.border, theme.muted_foreground, lit(&format!("set-face-{key}")).0), theme.primary, on))
                        .child(hover_layer(format!("set-face-{key}")))
                        .when(moving, |d| d.child(next_frame()))
                })
                .child(div().whitespace_nowrap().overflow_hidden().text_size(px(sample_px)).line_height(px(28.)).font_family(if here { family } else { window_face.clone() }).when(!here, |d| d.text_color(quiet)).child(sample))
                .child(div().truncate().text_size(px(11.5)).text_color(if active { theme.foreground } else { quiet }).child(name))
                .children(mark)
                .children(bar)
                .when_some(words, |d, words| d.managed_tooltip(move |window, cx| tip(words.clone(), window, cx)))
        };
        let latin = |faces: &'static [crate::fonts::Face], cx: &mut Context<Self>| -> Vec<AnyElement> { faces.iter().map(|face| tile(face.key, f.latin == face.key, face.family.into(), "Ag".into(), LATIN_PX, face.name.into()).on_click(Self::presses(Slot::Latin, face.key, cx)).into_any_element()).collect() };
        let system = tile(SYSTEM, f.latin == SYSTEM, window_face.clone(), "Ag".into(), LATIN_PX, t("System").into()).on_click(Self::presses(Slot::Latin, SYSTEM, cx)).into_any_element();
        let (serifs, sans) = (latin(SERIFS, cx), latin(SANS, cx));
        let auto = tile(AUTO, f.cjk == AUTO, window_face.clone(), "汉字".into(), CJK_PX, t("Auto").into()).on_click(Self::presses(Slot::Cjk, AUTO, cx)).into_any_element();
        let cjk: Vec<AnyElement> = CJK
            .iter()
            .map(|face| tile(face.key, f.cjk == face.key, face.family.into(), cjk_native(face.key).unwrap_or(face.name).into(), CJK_PX, face.name.into()).on_click(Self::presses(Slot::Cjk, face.key, cx)).into_any_element())
            .collect();
        let own = self.custom_tile(Slot::Latin, f.latin == CUSTOM, cx);
        let own_cjk = self.custom_tile(Slot::Cjk, f.cjk == CUSTOM, cx);
        let row = || h_flex().gap(px(TILE_GAP));
        let kind = |name: &'static str| div().h(px(16.)).whitespace_nowrap().text_size(px(11.5)).line_height(px(16.)).text_color(theme.muted_foreground).child(name);
        // Four columns of faces, a line, and one column of the machine's
        // own, each column as wide as the next: the first side grows four
        // times the other's, from the gaps it has. The labels are one
        // height, so the rows meet. The row for Chinese, Japanese and Korean
        // leaves the line's room, so its tiles stand under these.
        let four = |mut side: Div| {
            side.style().flex_grow = Some(4.);
            side.flex_basis(px(TILE_GAP * 3.)).min_w_0()
        };
        let one = |mut side: Div| {
            side.style().flex_grow = Some(1.);
            side.flex_basis(px(0.)).min_w_0()
        };
        let faces = four(v_flex()).gap(px(TILE_GAP)).child(kind(t("Serif"))).child(row().children(serifs)).child(kind(t("Sans serif")).mt(px(2.))).child(row().children(sans));
        let machine = one(v_flex()).gap(px(TILE_GAP)).child(kind(t("On this Mac"))).child(row().child(system)).child(kind(t("Custom")).mt(px(2.))).child(row().child(own));
        let latin = row().p(px(TILE_PAD)).items_stretch().child(faces).child(div().w(px(1.)).flex_shrink_0().bg(theme.border)).child(machine).into_any_element();
        let cjk = row().p(px(TILE_PAD)).child(four(row()).child(auto).children(cjk)).child(div().w(px(1.)).flex_shrink_0()).child(one(row()).child(own_cjk)).into_any_element();
        let marks = div().w(px(MARKS_W)).child(self.motion.segmented(
            "marks",
            vec![("latin", "", t("English font").into()), ("cjk", "", t("CJK font").into())],
            if f.marks == "cjk" { "cjk" } else { "latin" },
            true,
            Rc::new(|this: &mut Self, key, _, cx| {
                this.cfg.font.marks = key.to_string();
                this.keep_faces(cx);
            }),
            cx,
        ));
        vec![
            group(Some(t("English font").into()), None, vec![latin], &theme),
            group(Some(t("CJK font").into()), None, vec![cjk], &theme),
            group(None, None, vec![line(t("Numbers and symbols").into(), None, marks.into_any_element(), &theme)], &theme),
        ]
    }

    /// Every face on the page that is not here and not on its way.
    fn faces_missing(&self) -> Vec<&'static str> {
        SERIFS.iter().chain(SANS).chain(CJK).map(|f| f.key).filter(|k| !ready(k) && !self.faces.fetching.contains_key(k)).collect()
    }

    /// Download All, at the page's title while a face is not here: a press
    /// fetches them all, each tile showing its own coming, and chooses none.
    /// Quiet while they come, and gone once all are here.
    pub(crate) fn fetch_all_pill(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        if SERIFS.iter().chain(SANS).chain(CJK).all(|f| ready(f.key)) {
            return None;
        }
        let theme = cx.theme().clone();
        let missing = self.faces_missing();
        let busy = missing.is_empty();
        let bytes: u64 = missing.iter().filter_map(|k| toki_core::faces::pack(k)).map(|p| p.bytes).sum();
        let words: SharedString = tf("Download {size}", &[("size", &megabytes(bytes))]).into();
        Some(
            choice_pill("fetch-all", "icons/download.svg", t("Download All"), Press::Quiet, busy, &theme)
                // A press on it is not a drag of the window's top.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .when(!busy, |d| {
                    d.managed_tooltip(move |window, cx| tip(words.clone(), window, cx)).on_click(cx.listener(|this, _, window, cx| {
                        swallow_click(window, cx);
                        for key in this.faces_missing() {
                            this.fetch_face(key, false, cx);
                        }
                    }))
                })
                .into_any_element(),
        )
    }

    fn presses(slot: Slot, key: &'static str, cx: &mut Context<Self>) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let toki = cx.entity().downgrade();
        move |_, window, cx| {
            swallow_click(window, cx);
            let _ = toki.update(cx, |this, cx| this.press_face(slot, key, cx));
        }
    }

    /// The face of the machine's the person chose for a row, empty while
    /// none was.
    fn custom_of(&self, slot: Slot) -> String {
        match slot {
            Slot::Latin => self.cfg.font.latin_custom.trim().to_string(),
            Slot::Cjk => self.cfg.font.cjk_custom.trim().to_string(),
        }
    }

    fn face_of(&self, slot: Slot) -> String {
        match slot {
            Slot::Latin => self.cfg.font.latin.clone(),
            Slot::Cjk => self.cfg.font.cjk.clone(),
        }
    }

    /// A row's face chosen, and the calendar set in it.
    fn set_face(&mut self, slot: Slot, key: &str, cx: &mut Context<Self>) {
        match slot {
            Slot::Latin => self.cfg.font.latin = key.to_string(),
            Slot::Cjk => self.cfg.font.cjk = key.to_string(),
        }
        self.keep_faces(cx);
    }

    fn keep_faces(&mut self, cx: &mut Context<Self>) {
        let f = self.cfg.font.clone();
        let _ = Config::edit(|c| c.font = f);
        self.set_font(cx);
        self.show_look(cx);
        cx.notify();
    }

    fn set_custom_key(&mut self, slot: Slot, cx: &mut Context<Self>) {
        self.set_face(slot, CUSTOM, cx);
    }

    /// The ×: the tile's face put away, and where it was in use, the row's
    /// first face in its place.
    fn clear_custom_font(&mut self, slot: Slot, cx: &mut Context<Self>) {
        let f = &mut self.cfg.font;
        let (key, custom, first) = match slot {
            Slot::Latin => (&mut f.latin, &mut f.latin_custom, SYSTEM),
            Slot::Cjk => (&mut f.cjk, &mut f.cjk_custom, AUTO),
        };
        custom.clear();
        if key == CUSTOM {
            *key = first.into();
        }
        self.keep_faces(cx);
    }

    fn press_face(&mut self, slot: Slot, key: &'static str, cx: &mut Context<Self>) {
        if ready(key) {
            self.set_face(slot, key, cx);
        } else {
            self.fetch_face(key, true, cx);
        }
    }

    /// The faces the settings name that are not on the disk, fetched at
    /// start: one whose files were cleared comes back without a press.
    pub(crate) fn fetch_chosen(&mut self, cx: &mut Context<Self>) {
        for key in [self.cfg.font.latin.clone(), self.cfg.font.cjk.clone()] {
            if let Some(pack) = toki_core::faces::pack(&key).filter(|p| !ready(p.key)) {
                self.fetch_face(pack.key, false, cx);
            }
        }
    }

    /// A face's pack fetched off the window's thread (`toki_core::faces`),
    /// its tile drawn again as the bytes come. Once it is here it is read
    /// in, and, when `choose`, chosen, unless another face was chosen in
    /// its row meanwhile.
    fn fetch_face(&mut self, key: &'static str, choose: bool, cx: &mut Context<Self>) {
        let Some(pack) = toki_core::faces::pack(key) else { return };
        if self.faces.fetching.contains_key(key) {
            return;
        }
        self.faces.failed.remove(key);
        let came = Arc::new(AtomicU64::new(0));
        self.faces.fetching.insert(key, came.clone());
        let slot = if CJK.iter().any(|f| f.key == key) { Slot::Cjk } else { Slot::Latin };
        let before = self.face_of(slot);
        cx.notify();
        let fetch = cx.background_spawn(async move { toki_core::faces::fetch(pack, &|n, _| came.store(n, Ordering::Relaxed)) });
        let ticking = Arc::new(AtomicBool::new(true));
        let ticks = ticking.clone();
        cx.spawn(async move |this, cx| {
            while ticks.load(Ordering::Relaxed) {
                cx.background_executor().timer(Duration::from_millis(120)).await;
                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        })
        .detach();
        cx.spawn(async move |this, cx| {
            let got = fetch.await;
            ticking.store(false, Ordering::Relaxed);
            if got.is_ok() {
                cx.update(|cx| crate::fonts::add_fetched(key, cx));
            }
            let _ = this.update(cx, |this, cx| {
                this.faces.fetching.remove(key);
                match got {
                    Ok(()) if choose && this.face_of(slot) == before => this.set_face(slot, key, cx),
                    Ok(()) => this.set_font(cx),
                    Err(e) => {
                        eprintln!("toki: {key} was not fetched: {e}");
                        this.faces.failed.insert(key);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// A Custom tile: the face chosen, drawn in it and named in its own
    /// writing and in English where it has both, else the row's sample in
    /// the window's face over "Not chosen", or "Custom" in the row that has
    /// no label to say so; a chevron says it opens a list.
    /// A press chooses its face where it has one and is not in use, else
    /// opens the list; a × at its corner, there while it has a face, puts
    /// the face away.
    fn custom_tile(&self, slot: Slot, active: bool, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let family = self.custom_of(slot);
        let none = family.is_empty();
        let native = self.faces.families.as_ref().and_then(|f| f.native.get(&family).cloned());
        let open = self.faces.list.is_some_and(|(s, _)| s == slot);
        let quiet = theme.muted_foreground;
        let (sample, sample_px): (SharedString, f32) = match slot {
            Slot::Latin => ("Ag".into(), LATIN_PX),
            Slot::Cjk => (native.clone().unwrap_or_else(|| "汉字".into()).into(), CJK_PX),
        };
        let name: SharedString = if none {
            if slot == Slot::Latin { t("Not chosen") } else { t("Custom") }.into()
        } else if slot == Slot::Cjk && native.is_some() {
            family.clone().into()
        } else {
            crate::fonts::both_names(native.as_deref(), &family).into()
        };
        let face: SharedString = if none { theme.font_family.clone() } else { family.clone().into() };
        let ground = if theme.mode.is_dark() { theme.muted } else { theme.popover };
        let lit = active || open;
        let clear_key = format!("font-clear-{slot:?}");
        let moving = self.motion.amount(&clear_key, !none, cx);
        let clear = (!none || moving.is_some()).then(|| {
            let over = if theme.mode.is_dark() { theme.foreground.opacity(0.12) } else { theme.muted };
            let x_lit = crate::widgets::lit(&format!("set-{clear_key}-x")).0;
            div()
                .id(SharedString::from(format!("{clear_key}-x")))
                .absolute()
                .top(px(3.))
                .right(px(3.))
                .size(px(16.))
                .flex()
                .items_center()
                .justify_center()
                .rounded_full()
                .cursor_pointer()
                .bg(over.opacity(over.a * x_lit))
                .text_color(mix(quiet, theme.foreground, x_lit))
                .child(hover_layer(format!("set-{clear_key}-x")))
                .managed_tooltip(|window, cx| tip(t("Clear"), window, cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    swallow_click(window, cx);
                    if !none {
                        this.clear_custom_font(slot, cx);
                    }
                }))
                .child(Icon::default().path("icons/close.svg").with_size(px(10.)))
                .when_some(moving, |d, k| d.opacity(k).child(crate::widgets::next_frame()))
        });
        let mark = Icon::default().path("icons/chevrons-up-down.svg").with_size(px(12.)).text_color(quiet);
        let tiles = self.faces.tiles.clone();
        v_flex()
            .id(SharedString::from(format!("face-custom-{slot:?}")))
            .relative()
            .flex_1()
            .h(px(TILE_H))
            .min_w_0()
            .px(px(10.))
            .justify_center()
            .rounded(px(10.))
            .border_1()
            .cursor_pointer()
            .map(|d| {
                let (on, moving) = chosen(&format!("set-face-custom-on-{slot:?}"), lit);
                d.bg(mix(ground, theme.primary.opacity(0.08), on))
                    .border_color(mix(mix(theme.border, quiet, crate::widgets::lit(&format!("set-face-custom-{slot:?}")).0), theme.primary, on))
                    .child(hover_layer(format!("set-face-custom-{slot:?}")))
                    .when(moving, |d| d.child(next_frame()))
            })
            .child(div().whitespace_nowrap().overflow_hidden().text_size(px(sample_px)).line_height(px(28.)).font_family(face).when(none, |d| d.text_color(quiet)).child(sample))
            .child(h_flex().gap(px(2.)).items_center().child(div().flex_1().min_w_0().truncate().text_size(px(11.5)).text_color(if active { theme.foreground } else { quiet }).child(name)).child(mark))
            .when(!none, |d| {
                let full: SharedString = crate::fonts::both_names(native.as_deref(), &family).into();
                d.managed_tooltip(move |window, cx| tip(full.clone(), window, cx))
            })
            .children(clear)
            .child(canvas(move |b, _, _| { tiles.borrow_mut().insert(slot, b); }, |_, _, _, _| {}).absolute().inset_0())
            .on_click(cx.listener(move |this, _, window, cx| {
                swallow_click(window, cx);
                if !none && !active {
                    this.set_custom_key(slot, cx);
                } else {
                    this.font_list_open(slot, window, cx);
                }
            }))
            .into_any_element()
    }

    /// The families the list shows for its tile: those the search's words
    /// all find, by either name.
    fn font_list_rows(&self, cx: &App) -> Rc<Vec<String>> {
        let (Some((slot, _)), Some(families)) = (self.faces.list, self.faces.families.as_ref()) else { return Rc::default() };
        let query = self.faces.query.as_ref().map(|q| q.read(cx).value().to_string()).unwrap_or_default();
        let count = families.of(slot).len();
        if let Some((s, q, n, rows)) = self.faces.rows.borrow().as_ref() {
            if *s == slot && *q == query && *n == count {
                return rows.clone();
            }
        }
        let rows = Rc::new(families.matching(slot, &query));
        *self.faces.rows.borrow_mut() = Some((slot, query, count, rows.clone()));
        rows
    }

    /// The list of the system's faces for a tile, its search empty and its
    /// keyboard there, the face chosen in view. The families are read the
    /// first time, off the main thread.
    fn font_list_open(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        self.menus.close(cx);
        self.faces.list = Some((slot, 0));
        // Made each time, its words in the language in use: a change puts
        // ↑ and ↓ at the top, ↩ chooses.
        let query = cx.new(|cx| InputState::new(window, cx).placeholder(t("Search fonts")));
        cx.subscribe_in(&query, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::Change => {
                if let Some((_, at)) = this.faces.list.as_mut() {
                    *at = 0;
                    this.faces.scroll.set_offset(point(px(0.), px(0.)));
                    cx.notify();
                }
            }
            InputEvent::PressEnter { .. } => this.font_list_choose(None, window, cx),
            _ => {}
        })
        .detach();
        window.focus(&query.read(cx).focus_handle(cx), cx);
        self.faces.query = Some(query);
        self.font_list_show_chosen(cx);
        if self.faces.families.is_none() && !self.faces.reading {
            self.faces.reading = true;
            #[cfg(target_os = "macos")]
            let read = cx.background_spawn(async move { crate::fonts::system_families() });
            #[cfg(not(target_os = "macos"))]
            let read = {
                let names = cx.text_system().all_font_names();
                cx.background_spawn(async move { crate::fonts::system_families_of(names) })
            };
            cx.spawn(async move |this, cx| {
                let families = read.await;
                let _ = this.update(cx, |this, cx| {
                    this.faces.reading = false;
                    this.faces.families = Some(Rc::new(families));
                    this.font_list_show_chosen(cx);
                    cx.notify();
                });
            })
            .detach();
        }
        cx.notify();
    }

    /// For a script: the list under the Chinese row's Custom tile.
    pub(crate) fn faces_list(&mut self, cx: &mut Context<Self>) {
        let (Some(handle), entity) = (self.settings, cx.entity()) else { return };
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| entity.update(cx, |m, cx| m.font_list_open(Slot::Cjk, window, cx)));
        });
    }

    /// ↑ and ↓ on the face chosen, a few rows down from the list's top.
    fn font_list_show_chosen(&mut self, cx: &App) {
        let Some((slot, _)) = self.faces.list else { return };
        let chosen = self.custom_of(slot);
        let rows = self.font_list_rows(cx);
        let at = rows.iter().position(|f| *f == chosen).unwrap_or(0);
        self.faces.list = Some((slot, at));
        self.faces.scroll.set_offset(point(px(0.), px(-(at.saturating_sub(3) as f32 * FONT_ROW_H))));
    }

    pub(crate) fn font_list_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.faces.list = None;
        if let Some(focus) = self.settings_focus.clone() {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    /// The row chosen, or the one ↑ and ↓ are on: the tile's face, and in use.
    fn font_list_choose(&mut self, ix: Option<usize>, window: &mut Window, cx: &mut Context<Self>) {
        let Some((slot, at)) = self.faces.list else { return };
        let rows = self.font_list_rows(cx);
        let Some(family) = rows.get(ix.unwrap_or(at)).cloned() else { return };
        self.font_list_close(window, cx);
        match slot {
            Slot::Latin => self.cfg.font.latin_custom = family,
            Slot::Cjk => self.cfg.font.cjk_custom = family,
        }
        self.set_custom_key(slot, cx);
    }

    /// ↑ and ↓ in the list's field move through what it shows, the row in view.
    fn font_list_step(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.font_list_rows(cx).len();
        let Some((_, at)) = self.faces.list.as_mut() else { return };
        if n == 0 {
            return;
        }
        *at = (*at as isize + by).clamp(0, n as isize - 1) as usize;
        let (top, view) = (-f32::from(self.faces.scroll.offset().y), f32::from(self.faces.scroll.bounds().size.height));
        let y = *at as f32 * FONT_ROW_H;
        if y < top {
            self.faces.scroll.set_offset(point(px(0.), px(-y)));
        } else if y + FONT_ROW_H > top + view && view > 0. {
            self.faces.scroll.set_offset(point(px(0.), px(-(y + FONT_ROW_H - view))));
        }
        cx.notify();
    }

    /// The list of the system's faces, hanging off its tile: a search
    /// field over the families, each named in its own writing and in
    /// English where it has both, the one chosen ticked, over a clear sheet
    /// any press puts away, as a menu's (`menu.rs`). Only the rows in
    /// view are drawn, each in the window's face: drawn in its own, every
    /// face scrolled past would be loaded and kept.
    pub(crate) fn render_font_list(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (slot, at) = self.faces.list?;
        let theme = cx.theme().clone();
        let view = window.viewport_size();
        let by = self.faces.tiles.borrow().get(&slot).copied().unwrap_or_default();
        let rows = self.font_list_rows(cx);
        let chosen = self.custom_of(slot);
        let (w, gap) = (px(320.), px(6.));
        let left = by.left().min(view.width - px(12.) - w).max(px(12.));
        let below = view.height - by.bottom() - gap - px(12.);
        let above = by.top() - gap - px(12.);
        let up = below < px(260.) && above > below;
        let most = if up { above } else { below }.min(px(380.));
        let list_h = f32::from((most - px(48.)).max(px(FONT_ROW_H * 3.)));
        let field = self.faces.query.as_ref().map(|q| {
            h_flex()
                .mx(px(8.))
                .mb(px(6.))
                .h(px(30.))
                .px(px(8.))
                .gap(px(6.))
                .items_center()
                .rounded(px(8.))
                .bg(theme.muted)
                // Taken before the field, whose own ↑ and ↓ go to its
                // start and end.
                .capture_action(cx.listener(|this, _: &gpui_component::input::MoveUp, _, cx| {
                    this.font_list_step(-1, cx);
                    cx.stop_propagation();
                }))
                .capture_action(cx.listener(|this, _: &gpui_component::input::MoveDown, _, cx| {
                    this.font_list_step(1, cx);
                    cx.stop_propagation();
                }))
                .child(Icon::default().path("icons/search.svg").with_size(px(13.)).text_color(theme.muted_foreground))
                .child(div().flex_1().min_w_0().track_focus(&q.read(cx).focus_handle(cx)).child(Input::new(q).appearance(false).bordered(false).px_0()))
        });
        let quiet = |words: &str| div().px(px(14.)).py(px(10.)).text_size(px(12.5)).text_color(theme.muted_foreground).child(words.to_string()).into_any_element();
        let body = match &self.faces.families {
            None => quiet(t("Reading fonts…")),
            Some(_) if rows.is_empty() => quiet(t("No font matches")),
            Some(families) => {
                let total = rows.len() as f32 * FONT_ROW_H;
                let height = total.min(list_h);
                let top = -f32::from(self.faces.scroll.offset().y);
                let first = (top / FONT_ROW_H).floor().max(0.) as usize;
                let last = (((top + height) / FONT_ROW_H).ceil() as usize + 1).min(rows.len());
                let dark = theme.mode.is_dark();
                let lines: Vec<AnyElement> = (first..last)
                    .map(|ix| {
                        let family = rows[ix].clone();
                        let on = family == chosen;
                        let over = if dark { theme.foreground.opacity(0.06) } else { theme.muted };
                        let hover = format!("set-font-row-{ix}");
                        h_flex()
                            .id(("font-row", ix))
                            .relative()
                            .h(px(FONT_ROW_H))
                            .flex_shrink_0()
                            .px(px(10.))
                            .gap(px(6.))
                            .items_center()
                            .rounded(px(7.))
                            .cursor_pointer()
                            .text_size(px(13.))
                            .when(ix == at, |d| d.bg(if dark { theme.foreground.opacity(0.11) } else { theme.list_hover }))
                            .when(ix != at, |d| d.bg(over.opacity(over.a * lit(&hover).0)))
                            .child(hover_layer(hover))
                            .child(div().flex_1().min_w_0().truncate().child(families.shown(&family)))
                            .when(on, |d| d.child(Icon::new(gpui_component::IconName::Check).with_size(px(12.)).text_color(theme.primary)))
                            .on_click(cx.listener(move |this, _, window, cx| {
                                swallow_click(window, cx);
                                this.font_list_choose(Some(ix), window, cx);
                            }))
                            .into_any_element()
                    })
                    .collect();
                div()
                    .relative()
                    .h(px(height))
                    .child(
                        div()
                            .id("font-list-rows")
                            .size_full()
                            .px(px(5.))
                            .overflow_y_scroll()
                            .track_scroll(&self.faces.scroll)
                            .child(v_flex().child(div().h(px(first as f32 * FONT_ROW_H)).flex_shrink_0()).children(lines).child(div().h(px((rows.len() - last) as f32 * FONT_ROW_H)).flex_shrink_0())),
                    )
                    .vertical_scrollbar(&self.faces.scroll)
                    .into_any_element()
            }
        };
        let card = v_flex()
            .id("font-list")
            .occlude()
            .absolute()
            .left(left)
            .when(up, |d| d.bottom(view.height - by.top() + gap))
            .when(!up, |d| d.top(by.bottom() + gap))
            .w(w)
            .pt(px(8.))
            .pb(px(6.))
            .rounded(px(12.))
            .bg(theme.popover)
            .border_1()
            .border_color(theme.border)
            .shadow(crate::widgets::float_shadow(&theme))
            .children(field)
            .child(body);
        let card = card.with_animation("font-list-in", Animation::new(crate::widgets::MENU_IN).with_easing(ease_out_quint()), |d, t| d.opacity(t));
        // A press off the card puts it away and goes no further, its own
        // tile's too: a second press on the tile closes the list.
        let sheet = crate::widgets::press_off(div().id("font-list-sheet").absolute().inset_0(), cx.listener(|this, _, window, cx| this.font_list_close(window, cx)));
        Some(div().absolute().inset_0().child(sheet).child(card).into_any_element())
    }
}
