//! The faces the windows carry, and which face each place uses.
//!
//! The settings are in the system's face and are never set here. The
//! calendar and a row's details are set in two of the person's choice, as
//! Onyx sets a note: one for every script but Chinese, Japanese and Korean
//! (`SERIFS`, `SANS`), and one for those (`CJK`), each a font of the
//! machine's instead when the person chooses one (Custom). Both are the
//! system's until then. Digits and symbols belong to no script, and are set
//! in whichever of the two the person says. There is no face for code: a
//! calendar holds none.
//!
//! The two never share a character: a text is cut where its writing
//! changes and each stretch set in its own face (`Words`), so a Latin face
//! that holds Chinese sets none of it, nor a Chinese one a Latin word.
//!
//! None of these faces is carried. Each is fetched when its tile is
//! pressed (`toki_core::faces`) and read from its file from then on.
//!
//! The app's name (About's title card) is Optima where the system has it,
//! else Belleza, a free face with the same flared strokes, carried for
//! Windows and Linux.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use gpui::{font, px, AnyElement, App, Bounds, Element, ElementId, Font, FontFallbacks, Global, GlobalElementId, Hsla, InspectorElementId, InteractiveText, IntoElement, LayoutId, Pixels, SharedString, StyledText, TextRun, TextStyle, UnderlineStyle, Window};
use toki_core::agenda::Link;
use toki_core::config::FontConfig;

/// A face a person may choose: its key in the settings, the name drawn
/// on its tile (a proper name, the same in every language), and the
/// family name the text system knows.
pub struct Face {
    pub key: &'static str,
    pub name: &'static str,
    pub family: &'static str,
}

/// The key of the system's own face, the first in its row and a new
/// install's.
pub const SYSTEM: &str = "system";

/// The key that stands for the person's own face in each row.
pub const CUSTOM: &str = "custom";

/// The Chinese row's first choice: the system's, a serif behind a serif
/// and a sans serif behind a sans serif.
pub const AUTO: &str = "auto";

pub const SANS: &[Face] = &[
    Face { key: "source-sans", name: "Source Sans", family: "Source Sans 3" },
    Face { key: "inter", name: "Inter", family: "Inter" },
    Face { key: "plex-sans", name: "IBM Plex Sans", family: "IBM Plex Sans" },
    Face { key: "geist", name: "Geist", family: "Geist" },
];

pub const SERIFS: &[Face] = &[
    Face { key: "source-serif", name: "Source Serif", family: "Source Serif 4" },
    Face { key: "literata", name: "Literata", family: "Literata" },
    Face { key: "newsreader", name: "Newsreader", family: "Newsreader" },
    Face { key: "lora", name: "Lora", family: "Lora" },
];

/// The faces Chinese, Japanese and Korean may be set in.
pub const CJK: &[Face] = &[
    Face { key: "noto-serif-sc", name: "Noto Serif SC", family: "Noto Serif SC" },
    Face { key: "noto-sans-sc", name: "Noto Sans SC", family: "Noto Sans SC" },
    Face { key: "wenkai", name: "LXGW WenKai", family: "LXGW WenKai" },
];

/// The system's Chinese, a serif behind a serif and a sans serif behind
/// the rest.
fn system_cjk(serif: bool) -> &'static str {
    match (cfg!(target_os = "macos"), cfg!(target_os = "windows"), serif) {
        (true, _, true) => "Songti SC",
        (true, _, false) => match crate::i18n::lang() {
            "zh-Hant" => "PingFang TC",
            "ja" => "Hiragino Sans",
            "ko" => "Apple SD Gothic Neo",
            _ => "PingFang SC",
        },
        (_, true, true) => "SimSun",
        (_, true, false) => "Microsoft YaHei",
        (_, _, true) => "Noto Serif CJK SC",
        _ => "Noto Sans CJK SC",
    }
}

/// A Chinese face's name in its own writing, its tile's sample.
pub fn cjk_native(key: &str) -> Option<&'static str> {
    match key {
        "noto-serif-sc" => Some("思源宋体"),
        "noto-sans-sc" => Some("思源黑体"),
        "wenkai" => Some("霞鹜文楷"),
        _ => None,
    }
}

const FACES: &[&[u8]] = &[include_bytes!("../assets/fonts/Belleza-Regular.ttf")];

/// The fetched faces read in, by key.
static FETCHED: std::sync::RwLock<Vec<&'static str>> = std::sync::RwLock::new(Vec::new());

fn fetched(key: &str) -> bool {
    FETCHED.read().unwrap_or_else(|e| e.into_inner()).contains(&key)
}

/// Whether a face can be set: one carried or the system's, or a fetched
/// one whose files are read in.
pub fn ready(key: &str) -> bool {
    toki_core::faces::pack(key).is_none_or(|p| fetched(p.key))
}

/// A fetched face's files read in: each mapped for as long as the app
/// runs, as the carried ones are in the binary, and handed to the text
/// system. Does nothing for a face already read in.
pub fn add_fetched(key: &str, cx: &mut App) {
    let Some(pack) = toki_core::faces::pack(key) else { return };
    if fetched(pack.key) {
        return;
    }
    let faces: Vec<Cow<'static, [u8]>> = toki_core::faces::files(pack.key).iter().filter_map(|path| map(path)).map(Cow::Borrowed).collect();
    if faces.is_empty() {
        return;
    }
    if let Err(e) = cx.text_system().add_fonts(faces) {
        eprintln!("toki: {key} did not load: {e}");
        return;
    }
    FETCHED.write().unwrap_or_else(|e| e.into_inner()).push(pack.key);
}

/// A face's file mapped and never let go: the text system reads it in
/// place, as it reads a carried face, and the system pages in what is
/// drawn. Nothing writes over a fetched face's file (`faces::fetch`).
fn map(path: &std::path::Path) -> Option<&'static [u8]> {
    let file = std::fs::File::open(path).ok()?;
    // SAFETY: the file is Toki's own and is never written or truncated
    // once it is in its folder; a pack fetched again is a new folder.
    let mapped = unsafe { memmap2::Mmap::map(&file) }.ok()?;
    Some(&Box::leak(Box::new(mapped))[..])
}

/// The family of a Latin face by its key; none for the system's own, for
/// one not fetched yet, and for Custom with no face.
fn latin_family(c: &FontConfig) -> Option<SharedString> {
    let custom = c.latin_custom.trim();
    if c.latin == CUSTOM {
        return (!custom.is_empty()).then(|| custom.to_string().into());
    }
    SERIFS.iter().chain(SANS).find(|f| f.key == c.latin && ready(f.key)).map(|f| f.family.into())
}

/// The family a Chinese face is drawn by; none where it is left to the
/// system behind the system's own face, and for one not fetched yet.
fn cjk_family(c: &FontConfig) -> Option<SharedString> {
    let custom = c.cjk_custom.trim();
    if c.cjk == CUSTOM {
        return (!custom.is_empty()).then(|| custom.to_string().into());
    }
    if let Some(f) = CJK.iter().find(|f| f.key == c.cjk && ready(f.key)) {
        return Some(f.family.into());
    }
    latin_family(c).is_some_and(|f| is_serif(&f)).then(|| system_cjk(true).into())
}

/// Whether a family is a serif, one of the tiles' or the person's own by
/// its name.
fn is_serif(family: &str) -> bool {
    let low = family.to_ascii_lowercase();
    SERIFS.iter().any(|f| f.family == family) || low.contains("serif") && !low.contains("sans")
}

/// What the calendar is set in.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Faces {
    /// The face of the rest, and what each of its stretches is cut from.
    latin: SharedString,
    /// The Chinese face, none where the system finds one.
    cjk: Option<SharedString>,
    /// The face of digits and symbols when it is not the Latin one.
    marks: Option<SharedString>,
}

thread_local! {
    /// The calendar's faces, for every text of it as it is drawn (`Words`).
    static FACES_NOW: std::cell::RefCell<Faces> = std::cell::RefCell::default();
}

/// An address short enough for a hover's label.
fn short(url: &str) -> String {
    if url.chars().count() > 64 { format!("{}…", url.chars().take(64).collect::<String>()) } else { url.to_string() }
}

/// The calendar's faces from the settings, from now on: the font its
/// windows are in, which `Words` cuts each text's from.
pub fn set_card(c: &FontConfig, system: &SharedString) -> Font {
    let cjk = cjk_family(c);
    let faces = Faces { latin: latin_family(c).unwrap_or_else(|| system.clone()), marks: (c.marks == "cjk").then(|| cjk.clone().unwrap_or_else(|| system_cjk(false).into())), cjk };
    let mut f = font(faces.latin.clone());
    f.fallbacks = faces.cjk.as_ref().map(|f| FontFallbacks::from_fonts(vec![f.to_string()]));
    FACES_NOW.with(|now| *now.borrow_mut() = faces);
    f
}

/// The system's own face, with nothing of the calendar's behind it: its
/// Chinese face is the system's too.
pub fn system_font(cx: &App) -> Font {
    let mut f = font(gpui_component::Theme::global(cx).font_family.clone());
    f.fallbacks = Some(FontFallbacks::from_fonts(Vec::new()));
    f
}

/// What a character is, for the face it is set in. Room between two
/// stretches goes with the one before it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Writing {
    Latin,
    Cjk,
    Mark,
    Room,
}

fn writing(c: char, next: Option<char>) -> Writing {
    match c {
        // A digit or a sign under a keycap is an emoji, and its pieces are
        // one character.
        _ if matches!(next, Some('\u{FE0F}' | '\u{20E3}')) => Writing::Latin,
        ' ' | '\u{A0}' | '\n' | '\t' | '\u{200D}' | '\u{FE0F}' | '\u{20E3}' => Writing::Room,
        _ if is_cjk(c) => Writing::Cjk,
        _ if c.is_ascii() && !c.is_ascii_alphabetic() => Writing::Mark,
        '\u{A1}'..='\u{BF}' | '×' | '÷' | '\u{2010}'..='\u{2027}' | '\u{2030}'..='\u{205E}' | '\u{20A0}'..='\u{20CF}' | '\u{2116}' | '\u{2190}'..='\u{2193}' | '\u{2200}'..='\u{22FF}' => Writing::Mark,
        _ => Writing::Latin,
    }
}

/// A text cut into stretches of one face: how long each is, and the
/// family it is set in, none for the window's own. What is in `whole` (a
/// link) is one stretch in the window's own.
fn stretches(text: &str, whole: &[Range<usize>], faces: &Faces) -> Vec<(usize, Option<SharedString>)> {
    let mut out: Vec<(usize, Option<SharedString>)> = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        let kind = if whole.iter().any(|r| r.contains(&at)) && !is_cjk(c) { Writing::Latin } else { writing(c, chars.peek().map(|(_, n)| *n)) };
        let family = match kind {
            Writing::Latin => None,
            Writing::Cjk => faces.cjk.clone(),
            Writing::Mark => faces.marks.clone(),
            Writing::Room => out.last().and_then(|(_, f)| f.clone()),
        };
        match out.last_mut() {
            Some((len, f)) if *f == family => *len += c.len_utf8(),
            _ => out.push((c.len_utf8(), family)),
        }
    }
    out
}

/// How a field cuts its runs before they are shaped.
type Split = Rc<dyn Fn(&str, Vec<TextRun>) -> Vec<TextRun>>;

/// A field's runs cut as `Words` cuts a text's, for `set_split_runs`: words
/// set by the one and written over in the other stay as they are. Each of
/// `links` still there in what is typed is in the link's ink.
pub fn split_with_links(links: Vec<String>, ink: Hsla) -> Split {
    // Where they stand in a row is asked for each row at every frame, and with
    // hundreds of links in a note that is most of one: kept by the row's words.
    let found: std::cell::RefCell<HashMap<String, Rc<Vec<Range<usize>>>>> = Default::default();
    Rc::new(move |text, runs| {
        let known = found.borrow().get(text).cloned();
        let places = known.unwrap_or_else(|| {
            let places = Rc::new(if links.is_empty() { Vec::new() } else { link_places(text, &links) });
            let mut found = found.borrow_mut();
            // Rows typed through and gone are let go of with the rest.
            if found.len() > 4000 {
                found.clear();
            }
            found.insert(text.to_string(), places.clone());
            places
        });
        let cut = FACES_NOW.with(|f| stretches(text, &places, &f.borrow()));
        cut_runs(cut, &places, ink, runs)
    })
}

/// The least of a link that is known for one at a row's start or end, where
/// the field broke it.
const LINK_LEAST: usize = 4;

/// Where `links` stand in a field's row, whole or, broken by the row's end,
/// in part.
fn link_places(row: &str, links: &[String]) -> Vec<Range<usize>> {
    let mut places: Vec<Range<usize>> = Vec::new();
    for link in links.iter().filter(|l| !l.is_empty()) {
        let whole = row.match_indices(link.as_str()).map(|(at, _)| at..at + link.len());
        let cuts: Vec<usize> = link.char_indices().map(|(at, _)| at).skip(1).collect();
        let begun = cuts.iter().rev().find(|at| **at >= LINK_LEAST && row.ends_with(&link[..**at])).map(|at| row.len() - at..row.len());
        let ended = cuts.iter().find(|at| row == &link[**at..] || link.len() - **at >= LINK_LEAST && row.starts_with(&link[**at..])).map(|at| 0..link.len() - at);
        let within = (row.len() >= LINK_LEAST && link.contains(row)).then_some(0..row.len());
        for p in whole.chain(within).chain(begun).chain(ended) {
            if !places.iter().any(|q| q.start < p.end && p.start < q.end) {
                places.push(p);
            }
        }
    }
    places
}

/// A field's runs cut so, with no links in it.
pub fn split_for_fields() -> Split {
    split_with_links(Vec::new(), Hsla::default())
}

/// `runs` cut where a face, a link or a run itself ends, each piece in its
/// face, and a link's in its ink, underlined.
fn cut_runs(faces: Vec<(usize, Option<SharedString>)>, links: &[Range<usize>], ink: Hsla, runs: Vec<TextRun>) -> Vec<TextRun> {
    let mut out = Vec::with_capacity(faces.len().max(runs.len()));
    let mut runs = runs.into_iter();
    let (mut at, mut run) = (0, runs.next());
    for (len, family) in faces {
        let end = at + len;
        while at < end {
            let Some(from) = run.as_mut() else { return out };
            let link = links.iter().find(|r| r.contains(&at));
            let to = link.map_or_else(|| links.iter().map(|r| r.start).filter(|s| *s > at).min().unwrap_or(end), |r| r.end).min(end).min(at + from.len);
            let mut piece = from.clone();
            piece.len = to - at;
            if let Some(family) = &family {
                piece.font.family = family.clone();
                piece.font.fallbacks = None;
            }
            if link.is_some() {
                piece.color = ink;
                piece.underline = Some(UnderlineStyle { thickness: px(1.), color: Some(ink.opacity(0.4)), wavy: false });
            }
            out.push(piece);
            from.len -= to - at;
            if from.len == 0 {
                run = runs.next();
            }
            at = to;
        }
    }
    out.extend(run.filter(|r| r.len > 0));
    out.extend(runs);
    out
}

/// A text in the calendar's faces, at the size, the weight and the color
/// of what it is drawn in, with each link in it one that opens. Every word
/// the calendar and the details show is one of these.
pub struct Words {
    text: SharedString,
    links: Option<(&'static str, Vec<Link>, Hsla)>,
}

pub fn words(text: impl Into<SharedString>) -> Words {
    Words { text: text.into(), links: None }
}

impl Words {
    pub fn links(mut self, id: &'static str, links: Vec<Link>, ink: Hsla) -> Self {
        self.links = (!links.is_empty()).then_some((id, links, ink));
        self
    }

    fn runs(&self, style: &TextStyle) -> Vec<TextRun> {
        let places: Vec<Range<usize>> = self.links.iter().flat_map(|(_, l, _)| l.iter().map(|l| l.at.clone())).collect();
        let cut = FACES_NOW.with(|f| stretches(&self.text, &places, &f.borrow()));
        let ink = self.links.as_ref().map(|(_, _, ink)| *ink).unwrap_or_default();
        cut_runs(cut, &places, ink, vec![style.to_run(self.text.len())])
    }

    /// How wide the text is on one line in a window's calendar font at
    /// this size.
    pub fn width(text: &str, font: &Font, size: Pixels, window: &Window) -> Pixels {
        let style = TextStyle { font_family: font.family.clone(), font_fallbacks: font.fallbacks.clone(), font_weight: font.weight, ..Default::default() };
        let w = words(text.to_string());
        window.text_system().shape_line(w.text.clone(), size, &w.runs(&style), None).width
    }
}

impl Element for Words {
    type RequestLayoutState = AnyElement;
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, AnyElement) {
        let runs = self.runs(&window.text_style());
        let text = StyledText::new(self.text.clone()).with_runs(runs);
        let mut drawn = match &self.links {
            Some((id, links, _)) => {
                let urls: Vec<String> = links.iter().map(|l| l.url.clone()).collect();
                // Where a link's words are not its address, the address is
                // said before it is pressed.
                let hidden: Vec<(Range<usize>, String)> = links.iter().filter(|l| l.url.starts_with("http") && !l.url.contains("google.com/maps/search") && !l.url.contains(self.text[l.at.clone()].trim_start_matches("https://"))).map(|l| (l.at.clone(), l.url.clone())).collect();
                InteractiveText::new(*id, text)
                    .tooltip(move |at, window, cx| hidden.iter().find(|(r, _)| r.contains(&at)).map(|(_, url)| crate::widgets::tip(short(url), window, cx)))
                    .on_click(links.iter().map(|l| l.at.clone()).collect(), move |n, window, cx| {
                        crate::widgets::swallow_click(window, cx);
                        crate::sys::open(&urls[n]);
                    })
                    .into_any_element()
            }
            None => text.into_any_element(),
        };
        (drawn.request_layout(window, cx), drawn)
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, drawn: &mut AnyElement, window: &mut Window, cx: &mut App) {
        drawn.prepaint(window, cx);
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, drawn: &mut AnyElement, _: &mut (), window: &mut Window, cx: &mut App) {
        drawn.paint(window, cx);
    }
}

/// What the system has of the faces wanted, found once at start: asked
/// as the window draws, it held every frame.
struct Found {
    wordmark: SharedString,
    kanji: Option<SharedString>,
}

impl Global for Found {}

/// Load the carried faces and the fetched ones that are here, and find
/// the system's. Called once at start.
/// Each face wanted is asked for by its family's name
/// (`sys::has_font_family`): listing every installed family took 120 ms
/// of every launch on a Mac with about 300. Where the system cannot be
/// asked so, the families are listed.
pub fn install(cx: &mut App) {
    let faces = FACES.iter().map(|b| Cow::Borrowed(*b)).collect();
    if let Err(e) = cx.text_system().add_fonts(faces) {
        eprintln!("toki: the carried faces did not load: {e}");
    }
    for key in toki_core::faces::here() {
        add_fetched(key, cx);
    }
    let mut listed: Option<Vec<String>> = None;
    let mut has = |face: &str| crate::sys::has_font_family(face).unwrap_or_else(|| listed.get_or_insert_with(|| cx.text_system().all_font_names()).iter().any(|n| n == face));
    let wordmark = if has("Optima") { "Optima".into() } else { "Belleza".into() };
    let kanji = KANJI_FACES.iter().find(|f| has(f)).map(|f| SharedString::from(*f));
    cx.set_global(Found { wordmark, kanji });
}

/// The face a Japanese name's kanji is set in on About: a Mincho, the
/// first the system has. Each system's own and never carried: a face with
/// kanji in it is a large file for two characters.
const KANJI_FACES: &[&str] = &["Hiragino Mincho ProN", "Hiragino Mincho Pro", "Yu Mincho", "YuMincho", "Noto Serif JP", "Noto Serif CJK JP"];

pub fn kanji_family(cx: &App) -> Option<SharedString> {
    cx.global::<Found>().kanji.clone()
}

/// The app's name's face. Optima has only regular and bold, so the
/// wordmark draws its regular twice half a pixel apart for a weight
/// between (`widgets::wordmark`).
pub fn wordmark_family(cx: &App) -> SharedString {
    cx.global::<Found>().wordmark.clone()
}

// -- the system's faces ------------------------------------------------------

/// The system's font families for the Custom tiles' list (Settings,
/// Fonts): all, and those with Chinese, Japanese or Korean, each sorted, and what a CJK family is called in its own writing.
#[derive(Default)]
pub struct Families {
    pub all: Vec<String>,
    pub cjk: Vec<String>,
    pub native: std::collections::HashMap<String, String>,
}

/// Which of the two a Custom tile chooses for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Slot {
    Latin,
    Cjk,
}

impl Families {
    pub fn of(&self, slot: Slot) -> &[String] {
        match slot {
            Slot::Latin => &self.all,
            Slot::Cjk => &self.cjk,
        }
    }

    /// A family as the list shows it: its own name and the English one
    /// where it has both, "霞鹜文楷 - LXGW WenKai".
    pub fn shown(&self, family: &str) -> String {
        both_names(self.native.get(family).map(String::as_str), family)
    }

    /// The families whose names, either of them, hold every word typed.
    pub fn matching(&self, slot: Slot, query: &str) -> Vec<String> {
        let words: Vec<String> = query.split_whitespace().map(|w| w.to_lowercase()).collect();
        self.of(slot).iter().filter(|f| {
            let names = format!("{} {}", f.to_lowercase(), self.native.get(*f).map(|n| n.to_lowercase()).unwrap_or_default());
            words.iter().all(|w| names.contains(w))
        }).cloned().collect()
    }
}

pub fn both_names(native: Option<&str>, name: &str) -> String {
    match native {
        Some(n) if n != name => format!("{n} - {name}"),
        _ => name.to_string(),
    }
}

/// Whether a family is one the tiles offer.
fn ours(family: &str) -> bool {
    SERIFS.iter().chain(SANS).chain(CJK).any(|f| f.family == family) || family == "Belleza"
}

/// The system's families, read off the main thread: each family's first
/// face asked whether it has 汉, あ or 한, and where it has, what it is called in that writing. A face that cannot be
/// read is left out, not the list.
#[cfg(target_os = "macos")]
pub fn system_families() -> Families {
    let Some(faces) = std::panic::catch_unwind(|| core_text::font_collection::create_for_all_families().get_descriptors()).ok().flatten() else { return Families::default() };
    let mut out = Families::default();
    let mut seen = std::collections::HashSet::new();
    for face in faces.iter() {
        let read = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let family = face.family_name();
            if family.starts_with('.') || ours(&family) || seen.contains(&family) {
                return None;
            }
            let font = core_text::font::new_from_descriptor(&face, 12.);
            let cjk = ['汉', 'あ', '한'].iter().any(|c| {
                let mut unit = [0u16; 2];
                let unit = c.encode_utf16(&mut unit);
                let mut glyphs = [0u16; 2];
                unsafe { font.get_glyphs_for_characters(unit.as_ptr(), glyphs.as_mut_ptr(), unit.len() as isize) }
            });
            let native = if cjk { font.get_font_table(u32::from_be_bytes(*b"name")).and_then(|d| native_of(d.bytes())) } else { None };
            Some((family, cjk, native))
        }));
        let Ok(Some((family, cjk, native))) = read else { continue };
        seen.insert(family.clone());
        if cjk {
            out.cjk.push(family.clone());
        }
        if let Some(n) = native {
            out.native.insert(family.clone(), n);
        }
        out.all.push(family);
    }
    for list in [&mut out.all, &mut out.cjk] {
        list.sort_by_cached_key(|f| f.to_lowercase());
    }
    out
}

/// Elsewhere every family the text system knows, in each list.
#[cfg(not(target_os = "macos"))]
pub fn system_families_of(names: Vec<String>) -> Families {
    let mut all: Vec<String> = names.into_iter().filter(|f| !f.starts_with('.') && !ours(f)).collect();
    all.sort_by_cached_key(|f| f.to_lowercase());
    all.dedup();
    Families { cjk: all.clone(), all, native: Default::default() }
}

#[cfg(target_os = "macos")]
fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    data.get(at..at + 2).map(|b| u16::from_be_bytes([b[0], b[1]]))
}

/// A name of a `name` table by its id, in the first of `langs` it has.
#[cfg(target_os = "macos")]
fn name_of(name: &[u8], id: u16, langs: &[u16]) -> Option<String> {
    let (count, strings) = (u16_at(name, 2)? as usize, u16_at(name, 4)? as usize);
    let mut found: Vec<(usize, String)> = Vec::new();
    for ix in 0..count {
        let rec = 6 + ix * 12;
        let (platform, lang, nid) = (u16_at(name, rec)?, u16_at(name, rec + 4)?, u16_at(name, rec + 6)?);
        if nid != id || platform == 1 {
            continue;
        }
        let (len, at) = (u16_at(name, rec + 8)? as usize, strings + u16_at(name, rec + 10)? as usize);
        let Some(raw) = name.get(at..at + len) else { continue };
        let text = String::from_utf16_lossy(&raw.chunks_exact(2).map(|b| u16::from_be_bytes([b[0], b[1]])).collect::<Vec<_>>());
        found.push((langs.iter().position(|l| *l == lang).unwrap_or(langs.len()), text));
    }
    found.into_iter().min_by_key(|(rank, _)| *rank).map(|(_, text)| text)
}

/// What a family is called in Chinese, Japanese or Korean where its file
/// says, the window's language first: none where that is the English.
#[cfg(target_os = "macos")]
fn native_of(name: &[u8]) -> Option<String> {
    const HANS: &[u16] = &[0x804, 0x1004];
    const HANT: &[u16] = &[0x404, 0xC04, 0x1404];
    const JA: &[u16] = &[0x411];
    const KO: &[u16] = &[0x412];
    let order: Vec<u16> = match crate::i18n::lang() {
        "zh-Hant" => [HANT, HANS, JA, KO].concat(),
        "ja" => [JA, HANS, HANT, KO].concat(),
        "ko" => [KO, HANS, HANT, JA].concat(),
        _ => [HANS, HANT, JA, KO].concat(),
    };
    let english = name_of(name, 16, &[0x409]).or_else(|| name_of(name, 1, &[0x409]))?;
    let native = name_of(name, 16, &order).filter(|n| *n != english).or_else(|| name_of(name, 1, &order))?;
    let cjk = native.chars().any(is_cjk);
    (cjk && native != english).then_some(native)
}

/// Whether a character is Chinese, Japanese or Korean writing: Han in every block, kana, Hangul, Bopomofo, and the
/// punctuation, symbols and full-width forms made for them. Quotes and
/// dashes the scripts share stay in the English face.
fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x2E80..=0x2FDF | 0x2FF0..=0x303F | 0x3040..=0x33FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF
        | 0xA960..=0xA97F | 0xAC00..=0xD7FF | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFFEF | 0x20000..=0x3FFFF)
}

#[cfg(test)]
mod tests {
    use super::{stretches, Faces};

    /// Each stretch of a text is in the face of its writing, digits and
    /// symbols in the one the person chose, and all of the text is there.
    #[test]
    fn each_writing_has_its_face() {
        let cut = |text: &str, marks: bool| {
            let faces = Faces { latin: "L".into(), cjk: Some("C".into()), marks: marks.then(|| "C".into()) };
            let mut at = 0;
            let out: Vec<String> = stretches(text, &[], &faces).into_iter().map(|(len, f)| { let s = format!("{}:{}", f.unwrap_or("L".into()), &text[at..at + len]); at += len; s }).collect();
            assert_eq!(at, text.len());
            out
        };
        assert_eq!(cut("2026年12月", false), ["L:2026", "C:年", "L:12", "C:月"]);
        assert_eq!(cut("2026年12月", true), ["C:2026年12月"]);
        assert_eq!(cut("Lunch 12:30", true), ["L:Lunch ", "C:12:30"]);
        assert_eq!(cut("会议 OK – ok", true), ["C:会议 ", "L:OK ", "C:– ", "L:ok"]);
        // An emoji made of a digit is left whole.
        assert_eq!(cut("1\u{FE0F}\u{20E3}猫", true), ["L:1\u{FE0F}\u{20E3}", "C:猫"]);
        assert!(cut("", true).is_empty());
    }
}
