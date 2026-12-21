//! The window's shared drawing: one way to draw each thing, used by every
//! view and never drawn again by hand. A button is `choice_pill`; on or
//! off is `Motion::switch`; a choice among a few is `Motion::segmented`; a
//! key is drawn on caps by `key_text`; a hover's label is `tip`; a page's
//! content comes in by `page_in`; something small that is there or is not
//! plays its change by `Motion::presence`; what is cut at a scroller's edge
//! fades by `edge_fade`.
//!
//! The timings are the studio's (the standards' `docs/design.md`,
//! Motion, Timing), and every motion eases with `ease_out_quint`.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::prelude::FluentBuilder as _;
use gpui::*;
use gpui_component::tooltip::ManagedTooltipExt as _;
use gpui_component::{h_flex, v_flex, ActiveTheme as _, Icon, Sizable as _};

/// A menu or a list coming in, and going out.
pub const MENU_IN: Duration = Duration::from_millis(140);
pub const MENU_OUT: Duration = Duration::from_millis(110);
/// A fold, a row that comes or goes, a switch, something small that is
/// there or is not.
pub const FOLD_ANIM: Duration = Duration::from_millis(200);
/// A choice's plate sliding, a sidebar, a tab.
pub const SLIDE: Duration = Duration::from_millis(220);
/// A page's content fading and rising in.
pub const PAGE_IN: Duration = Duration::from_millis(240);
/// A ground under the pointer coming and going, and what a press lights.
pub const HOVER: Duration = Duration::from_millis(180);

thread_local! {
    /// Everything that lights under the pointer, by its key: whether the
    /// pointer is on it, since when, and how lit it stood then.
    static HOVERS: RefCell<HashMap<SharedString, (bool, Instant, f32)>> = RefCell::default();
}

/// How lit something under the pointer stands, from 0 to 1, and whether it
/// is on its way. It comes and goes over `HOVER` from wherever it stood, so
/// a pointer that passes over turns back with no jump.
pub fn lit(key: &str) -> (f32, bool) {
    HOVERS.with(|h| h.borrow().get(key).map(|&(on, at, from)| fade_to(on, at, from)).unwrap_or((0., false)))
}

fn fade_to(on: bool, at: Instant, from: f32) -> (f32, bool) {
    let run = (at.elapsed().as_secs_f32() / HOVER.as_secs_f32()).min(1.);
    let to = if on { 1. } else { 0. };
    (from + (to - from) * ease_out_cubic(run), run < 1.)
}

/// gpui's `ease_out_cubic` is private to its animations; a color's fade
/// takes this, which leaves room to see it go.
pub fn ease_out_cubic(t: f32) -> f32 {
    1. - (1. - t).powi(3)
}

/// A layer under an element's own children that hears the pointer come and
/// go, for `lit`: a hover's ground fades in and out with it, where gpui's
/// `hover` style is there or not from one frame to the next. It takes no
/// press and blocks nothing, and it has an id of its own, so an element
/// with a tooltip, whose one hover listener is the tooltip's, has it too.
pub fn hover_layer(key: impl Into<SharedString>) -> AnyElement {
    let key: SharedString = key.into();
    let moving = lit(&key).1;
    div()
        .id(ElementId::Name(format!("hover-{key}").into()))
        .absolute()
        .inset_0()
        .on_hover(move |on, window, _| {
            HOVERS.with(|h| {
                let mut all = h.borrow_mut();
                let from = all.get(&key).map_or(0., |&(was, at, from)| fade_to(was, at, from).0);
                all.insert(key.clone(), (*on, Instant::now(), from));
            });
            window.refresh();
        })
        .when(moving, |d| d.child(next_frame()))
        .into_any_element()
}

thread_local! {
    /// Each thing a press turns on or off, by its key: whether it is on,
    /// since when, and how far on it stood then.
    static CHOSEN: RefCell<HashMap<SharedString, (bool, Instant, f32)>> = RefCell::default();
}

/// How far on something a press turns on or off stands, from 0 to 1, and
/// whether it is on its way: its ground and its edge go from the one to
/// the other over `HOVER`, from wherever they stood. The first sight plays
/// nothing. Asked at every draw, with `next_frame` in what it colors while
/// it moves; it needs no view, so a drawing helper with none has it.
pub fn chosen(key: &str, on: bool) -> (f32, bool) {
    CHOSEN.with(|c| {
        let mut all = c.borrow_mut();
        match all.get(key).copied() {
            None => {
                all.insert(key.to_string().into(), (on, Instant::now() - HOVER, if on { 1. } else { 0. }));
                (if on { 1. } else { 0. }, false)
            }
            Some((was, at, from)) if was != on => {
                let from = fade_to(was, at, from).0;
                all.insert(key.to_string().into(), (on, Instant::now(), from));
                (from, true)
            }
            Some((was, at, from)) => fade_to(was, at, from),
        }
    })
}

/// Nothing is under the pointer: a window has gone or come, and what lit in
/// it last time is dark.
pub fn forget_hovers(prefix: &str) {
    HOVERS.with(|h| h.borrow_mut().retain(|k, _| !k.starts_with(prefix)));
}

/// A color part of the way to another.
pub fn mix(from: Hsla, to: Hsla, t: f32) -> Hsla {
    // Through the colors as they cover what is under them, so a half clear
    // one and a whole one meet with nothing darker between them.
    let (a, b) = (from.to_rgb(), to.to_rgb());
    let alpha = a.a + (b.a - a.a) * t;
    if alpha <= 0. {
        return transparent_black();
    }
    let along = |x: f32, y: f32| (x * a.a + (y * b.a - x * a.a) * t) / alpha;
    Rgba { r: along(a.r, b.r), g: along(a.g, b.g), b: along(a.b, b.b), a: alpha }.into()
}

/// A floating card's two parts as it comes or goes, from `t`, 0 away and 1
/// there: how solid its body stands, and how much of its shadow. gpui adds
/// up the alpha of what it lays on something half clear and the system
/// then lays the window on what is under it, so a card half there over its
/// own shadow came out darker than both the page and the card, and turned
/// light only at the end. The body is whole before the shadow comes, and
/// the shadow goes before the body.
pub fn lift(t: f32) -> (f32, f32) {
    const BODY: f32 = 0.6;
    ((t / BODY).min(1.), ((t - BODY) / (1. - BODY)).clamp(0., 1.))
}

/// How strong a strip's button stands where it has nothing to act on.
const PALE: f32 = 0.4;

/// What a button is, which is how its pill is drawn.
#[derive(Clone, Copy, PartialEq)]
pub enum Press {
    /// One of several, or the way out: an outline. The default.
    Quiet,
    /// The one thing a page waits on: filled with the accent.
    Primary,
}

/// The window's button: a pill with an icon before its word. Every
/// button is one; the toolkit's `Button` is only for a button that is an
/// icon alone. `off` is one that cannot be pressed now: paler, and the
/// caller gives it no click (`.when(!off, ..)`).
pub fn choice_pill(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, kind: Press, off: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    pill_of(id, icon, label.into().into_any_element(), kind, off, theme)
}

/// A pill whose words change with what it does, one width for every one
/// of them: each is laid in the same place, the widest taking the room,
/// and each stands at its weight, so the change fades through them where
/// they stand and moves no edge (`docs/design.md`, A press moves nothing).
pub fn steady_pill(id: impl Into<ElementId>, icon: &'static str, labels: Vec<(SharedString, f32)>, kind: Press, off: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    pill_of(id, icon, steady_words(labels, 16.).into_any_element(), kind, off, theme)
}

/// Words that stand in one place, as many as there are, the box as wide
/// as the widest and one line tall (`steady_pill`).
pub fn steady_words(labels: Vec<(SharedString, f32)>, line: f32) -> Div {
    v_flex().h(px(line)).items_center().children(labels.into_iter().map(move |(words, weight)| div().h(px(0.)).line_height(px(line)).whitespace_nowrap().opacity(weight).child(words)))
}

fn pill_of(id: impl Into<ElementId>, icon: &'static str, label: AnyElement, kind: Press, off: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    let ink = match kind {
        Press::Primary => theme.primary_foreground,
        Press::Quiet => theme.foreground,
    };
    let id: ElementId = id.into();
    let key = format!("pill-{id}");
    let lit = if off { 0. } else { lit(&key).0 };
    let (ground, edge) = match kind {
        Press::Primary => (Some(mix(theme.primary, theme.primary.opacity(0.85), lit)), theme.primary),
        // An edge of the ink, not the border's color: on a card the
        // border is the card's own shade and the pill had no outline.
        Press::Quiet => ((lit > 0.).then(|| theme.foreground.opacity(0.06 * lit)), theme.foreground.opacity(0.16)),
    };
    h_flex()
        .id(id)
        .relative()
        .h(px(28.))
        .px(px(12.))
        .gap(px(6.))
        .flex_shrink_0()
        .items_center()
        .rounded_full()
        .text_size(px(12.5))
        .text_color(ink)
        .border_1()
        .border_color(edge)
        .when_some(ground, |d, bg| d.bg(bg))
        .when(!off, |d| d.child(hover_layer(key)))
        .child(Icon::default().path(icon).with_size(px(14.)).text_color(ink))
        .child(label)
        .map(|d| if off { d.opacity(0.4) } else { d.cursor_pointer() })
}

/// `choice_pill` in the size a strip or a foot line takes.
pub fn small_pill(id: impl Into<ElementId>, icon: &'static str, label: impl Into<SharedString>, kind: Press, off: bool, theme: &gpui_component::Theme) -> Stateful<Div> {
    choice_pill(id, icon, label, kind, off, theme).h(px(24.)).px(px(10.)).gap(px(5.)).text_size(px(12.))
}

/// The app's name, as a sidebar's wordmark or About's title has it: in
/// its own face, the regular drawn twice half a pixel apart for a weight
/// between regular and bold, which Optima does not have.
pub fn wordmark(name: impl Into<SharedString>, size: f32, color: Hsla, cx: &App) -> Div {
    let family = crate::fonts::wordmark_family(cx);
    let name: SharedString = name.into();
    let word = |dx: f32| div().absolute().left(px(dx)).top_0().right(px(-dx)).truncate().child(name.clone());
    div()
        .relative()
        .font_family(family)
        .text_size(px(size))
        .line_height(px(size * 1.25))
        .text_color(color)
        // The first copy takes the room; the second stands over it.
        .child(div().truncate().child(name.clone()))
        .child(word(0.5))
}

/// A Japanese name's kanji, to stand after the name set at `size` on
/// About's title: in a Mincho, at 0.78 of the name, the characters a little
/// apart and a little off it. gpui has no letter spacing, so each
/// character is drawn on its own.
pub fn kanji(word: &'static str, size: f32, color: Hsla, cx: &App) -> Div {
    let at = size * 0.78;
    let row = div().flex().flex_shrink_0().ml(px(size * 0.18)).gap(px(at * 0.06)).text_size(px(at)).text_color(color).when_some(crate::fonts::kanji_family(cx), |d, f| d.font_family(f));
    word.chars().fold(row, |d, c| d.child(c.to_string()))
}

/// Asks for the next frame while it is drawn, and takes no room: what a
/// motion drawn off our own clock puts in what it moves while it runs,
/// where `with_animation` would have asked for the frames. It has no id,
/// so whether it is there changes the id of nothing near it.
pub fn next_frame() -> AnyElement {
    canvas(|_, window, _| window.request_animation_frame(), |_, _, _, _| ()).absolute().size_0().into_any_element()
}

/// The icon a key's sign is drawn with: none for a character that is not
/// one. Off a Mac ⌘ and ⌥ are the words Ctrl and Alt on their caps.
fn key_sign(c: char) -> Option<&'static str> {
    Some(match c {
        '⌘' if cfg!(target_os = "macos") => "icons/key-command.svg",
        '⌥' if cfg!(target_os = "macos") => "icons/key-option.svg",
        '⇧' => "icons/key-shift.svg",
        '⌃' => "icons/chevron-up.svg",
        '↩' => "icons/key-return.svg",
        '⇥' => "icons/key-tab.svg",
        '↑' => "icons/arrow-up.svg",
        '↓' => "icons/arrow-down.svg",
        _ => return None,
    })
}

/// The signs a key is written with.
const KEY_SIGNS: [char; 8] = ['⌘', '⌥', '⇧', '⌃', '↩', '⇥', '↑', '↓'];

/// A word a sign can stand before as one key: "⇧Tab".
const KEY_WORDS: [&str; 5] = ["Tab", "Esc", "Enter", "Space", "Return"];

/// A piece of a line that names keys: words, or one shortcut's keys.
enum KeyPiece {
    Words(String),
    Keys(Vec<String>),
}

/// A line cut into its words and its shortcuts. A shortcut is a run of
/// signs with the one key after them (a letter, a digit, a mark, or one
/// of `KEY_WORDS`). Brackets that hold only shortcuts are dropped: the
/// caps set them apart already.
fn key_pieces(text: &str) -> Vec<KeyPiece> {
    let chars: Vec<char> = text.chars().collect();
    let mut out: Vec<KeyPiece> = Vec::new();
    let mut words = String::new();
    let mut i = 0;
    while i < chars.len() {
        if !KEY_SIGNS.contains(&chars[i]) {
            words.push(chars[i]);
            i += 1;
            continue;
        }
        let mut keys: Vec<String> = Vec::new();
        while i < chars.len() && KEY_SIGNS.contains(&chars[i]) {
            keys.push(chars[i].to_string());
            i += 1;
        }
        let rest: String = chars[i..].iter().collect();
        if let Some(w) = KEY_WORDS.iter().find(|w| rest.starts_with(**w)) {
            keys.push(w.to_string());
            i += w.chars().count();
        } else if let Some(c) = chars.get(i).filter(|c| !c.is_whitespace() && !matches!(c, ')' | '(')) {
            let alone = chars.get(i + 1).is_none_or(|n| !n.is_alphanumeric());
            if alone && (c.is_alphanumeric() || matches!(c, ',' | '.' | '/' | '[' | ']' | '-' | '=')) {
                keys.push(c.to_uppercase().to_string());
                i += 1;
            }
        }
        if !words.is_empty() {
            out.push(KeyPiece::Words(std::mem::take(&mut words)));
        }
        out.push(KeyPiece::Keys(keys));
    }
    if !words.is_empty() {
        out.push(KeyPiece::Words(words));
    }
    // "(⌘K)": the brackets go.
    let mut at = 0;
    while at + 2 < out.len() + 1 {
        let opens = matches!(&out[at], KeyPiece::Words(w) if w.ends_with('('));
        if opens && matches!(out.get(at + 1), Some(KeyPiece::Keys(_))) && matches!(out.get(at + 2), Some(KeyPiece::Words(w)) if w.starts_with(')')) {
            if let KeyPiece::Words(w) = &mut out[at] {
                w.pop();
            }
            if let KeyPiece::Words(w) = &mut out[at + 2] {
                w.remove(0);
            }
        }
        at += 1;
    }
    out.retain(|p| !matches!(p, KeyPiece::Words(w) if w.trim().is_empty() && w.is_empty()));
    out
}

const KEY_CAP: f32 = 17.;

/// One key on its cap: a small plate, every one the same height and no
/// narrower than that, the key in its middle. A sign is an icon and a
/// letter a letter, both of one size; on equal plates they read as one
/// size, which side by side on a line of words they never did.
fn key_cap(key: &str) -> Div {
    let sign = key.chars().next().filter(|_| key.chars().count() == 1).and_then(key_sign);
    let word = match key {
        "⌘" => "Ctrl",
        "⌥" => "Alt",
        other => other,
    };
    div()
        .flex_shrink_0()
        .h(px(KEY_CAP))
        .min_w(px(KEY_CAP))
        .px(px(3.5))
        .rounded(px(4.5))
        .bg(hsla(0., 0., 0.5, 0.17))
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.5))
        .line_height(px(KEY_CAP))
        .font_weight(FontWeight::MEDIUM)
        .map(|d| match sign {
            Some(path) => d.child(Icon::default().path(path).with_size(px(10.5))),
            None => d.child(word.to_string()),
        })
}

/// Words that name keys, written as the Mac has them ("Search (⌘K)"),
/// with each shortcut drawn as its keys on caps. Every place the window
/// shows a key goes through this (or `tip`); a string with
/// a sign in it is never handed to the window as it is.
pub fn key_text(text: &str) -> Div {
    let mut row = h_flex().flex_shrink_0().items_center();
    for piece in key_pieces(text) {
        row = match piece {
            KeyPiece::Words(w) => row.child(div().flex_shrink_0().child(w.replace(' ', "\u{a0}"))),
            KeyPiece::Keys(keys) => row.child(h_flex().flex_shrink_0().gap(px(2.)).mx(px(1.)).children(keys.iter().map(|k| key_cap(k)))),
        };
    }
    row
}

/// A hover's label, with the keys it names on caps: what every
/// `managed_tooltip` in the window builds. The toolkit's managed tooltip
/// comes in, and slides to the next element on a row; gpui's plain
/// `.tooltip` jumps in and out, and a row with both read as two kinds.
pub fn tip(text: impl Into<SharedString>, window: &mut Window, cx: &mut App) -> AnyView {
    let text: SharedString = text.into();
    gpui_component::tooltip::Tooltip::element(move |_, _| key_text(&text)).build(window, cx)
}

/// A page's content, fading and rising into place when it arrives,
/// keyed on the page so it plays once each time the page is shown.
pub fn page_in(id: impl Into<SharedString>, el: Div) -> AnyElement {
    el.with_animation(ElementId::Name(id.into()), Animation::new(PAGE_IN).with_easing(ease_out_quint()), |d, t| d.opacity(t).pt(px(8. * (1. - t)))).into_any_element()
}

/// The shadow under a floating card: a wide soft drop in the ink's own
/// hue and a hairline of contact, so the card lifts off the page rather
/// than sitting in a gray halo. Nothing casts a shadow at rest.
pub fn float_shadow(theme: &gpui_component::Theme) -> Vec<BoxShadow> {
    float_shadow_at(theme, 1.)
}

/// `float_shadow` at so much of its strength, for a card on its way
/// (`lift`).
pub fn float_shadow_at(theme: &gpui_component::Theme, amount: f32) -> Vec<BoxShadow> {
    let dark = theme.mode.is_dark();
    let ink = if dark { black() } else { theme.foreground };
    vec![
        BoxShadow { color: ink.opacity(if dark { 0.45 } else { 0.08 } * amount), offset: point(px(0.), px(12.)), blur_radius: px(32.), spread_radius: px(-8.), inset: false },
        BoxShadow { color: ink.opacity(if dark { 0.3 } else { 0.05 } * amount), offset: point(px(0.), px(1.)), blur_radius: px(3.), spread_radius: px(0.), inset: false },
    ]
}

/// The dot on the gear while a newer version waits, at its top right, so
/// it is seen with the settings shut: `moving` from `Motion::presence`.
pub fn waiting_dot(on: bool, moving: Option<(bool, u32)>, color: Hsla) -> Option<AnyElement> {
    (on || moving.is_some()).then(|| {
        let dot = div().absolute().top(px(3.)).right(px(3.)).size(px(7.)).rounded_full().bg(color);
        match moving {
            Some((coming, n)) => dot.with_animation(ElementId::NamedInteger("gear-dot".into(), n as u64), Animation::new(FOLD_ANIM).with_easing(ease_out_quint()), move |d, t| d.opacity(if coming { t } else { 1. - t })).into_any_element(),
            None => dot.into_any_element(),
        }
    })
}

/// A rounded box's corners kept round over what is drawn in it. gpui
/// clips a box's content to its rectangle and never to its rounded corners
/// (`ContentMask` is a rectangle), so whatever reaches a corner (a strip
/// along an edge, a row's ground, a fade, a line) is drawn square over the
/// curve: a sharp corner. Laid as the last child of a box with
/// `overflow_hidden`, it paints a ring in `ground`, the color around the
/// box, whose inside edge is the box's own rounded edge; clipped to the
/// box, only the four corners' outsides show. `ground` is the color as it
/// is seen there, opaque: a thinned shade paints only a tint, and what
/// reached the corner shows through. `edge` is the box's 1-point
/// border, drawn again over what reached it.
pub fn round_corners(radius: Pixels, ground: Hsla, edge: Option<Hsla>) -> AnyElement {
    let b = if edge.is_some() { px(1.) } else { px(0.) };
    let w = radius * 2.;
    let mut ring = div().absolute().top(-w).left(-w).right(-w).bottom(-w).rounded(radius + w).border_color(ground);
    let width: AbsoluteLength = w.into();
    ring.style().border_widths = EdgesRefinement { top: Some(width), right: Some(width), bottom: Some(width), left: Some(width) };
    div()
        .absolute()
        .top(-b)
        .left(-b)
        .right(-b)
        .bottom(-b)
        .child(ring)
        .children(edge.map(|c| div().absolute().inset_0().rounded(radius).border_1().border_color(c)))
        .into_any_element()
}

/// A fade at a scroller's top or foot, there while there is more that way.
/// It comes and goes with the scroll, which draws the view at each step.
/// `corner` rounds its two outer corners where they are a card's.
pub fn edge_fade(handle: &ScrollHandle, ground: Hsla, top: bool, corner: Pixels) -> Option<AnyElement> {
    let (at, most) = (-handle.offset().y, handle.max_offset().y);
    let more = if top { at > px(1.) } else { at < most - px(1.) };
    more.then(|| {
        let (from, to) = if top { (ground, ground.opacity(0.)) } else { (ground.opacity(0.), ground) };
        div()
            .absolute()
            // Inside the card's hairline, which is under it.
            .left(px(1.))
            .right(px(1.))
            .h(px(28.))
            .map(|d| if top { d.top_0().rounded_t(corner) } else { d.bottom(px(1.)).rounded_b(corner) })
            .bg(linear_gradient(180., linear_color_stop(from, 0.), linear_color_stop(to, 1.)))
            .into_any_element()
    })
}

/// A click the window takes for itself. The toolkit's text selection
/// begins a drag at every left press and ends it at the release; a
/// handler that only stops the release leaves every later move extending
/// a selection nobody is making.
pub fn swallow_click(window: &mut Window, cx: &mut App) {
    gpui_base::TextSelection::end(window, cx);
    cx.stop_propagation();
}

/// What moves in a view: the presences it has drawn and its choices'
/// plates. A view keeps one and draws its switches, choices and small
/// things through it, so a change is played once and the first sight
/// plays nothing.
#[derive(Default)]
pub struct Motion {
    /// Each thing that is there or is not: whether it is, when that
    /// changed, and how many times it has.
    presences: RefCell<HashMap<String, (bool, Instant, u32)>>,
    /// Each segmented control: the choice it came from, the one it is on,
    /// and when it changed.
    choices: RefCell<HashMap<&'static str, (&'static str, &'static str, Option<Instant>)>>,
    /// Where each segment sat at the last draw, relative to its track.
    segments: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// Where each slider was last drawn, and the one being dragged.
    tracks: Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>,
    dragged: Rc<std::cell::Cell<Option<&'static str>>>,
}

impl Motion {
    /// How something that is there or is not stands at this draw, asked
    /// at every draw whether it is there or not, so a change is seen as
    /// one: whether it is coming, and the change's number, while it moves;
    /// nothing at rest. What was never drawn before is not played. One
    /// going is drawn until its time is up, and once more then as nothing.
    pub fn presence<V: 'static>(&self, id: &str, on: bool, cx: &mut Context<V>) -> Option<(bool, u32)> {
        let mut all = self.presences.borrow_mut();
        let now = Instant::now();
        let p = all.entry(id.to_string()).or_insert_with(|| (on, now.checked_sub(FOLD_ANIM * 2).unwrap_or(now), 0));
        if p.0 != on {
            *p = (on, now, p.2 + 1);
            if !on {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(FOLD_ANIM + Duration::from_millis(20)).await;
                    let _ = this.update(cx, |_, cx| cx.notify());
                })
                .detach();
            }
        }
        (p.2 > 0 && p.1.elapsed() < FOLD_ANIM).then_some((on, p.2))
    }

    /// How far a presence's change has run, eased as it is drawn, and 1
    /// once it is over or was never asked.
    pub fn progress(&self, id: &str) -> f32 {
        self.presences.borrow().get(id).map(|p| ease_out_quint()((p.1.elapsed().as_secs_f32() / FOLD_ANIM.as_secs_f32()).min(1.))).unwrap_or(1.)
    }

    /// How far in something that comes and goes stands while it moves,
    /// eased, from 0, away, to 1, there; nothing at rest (`presence`).
    /// Drawn on the thing itself or on a box with no id, with
    /// `next_frame` in it while it moves, never with `with_animation`
    /// around what has an id (`docs/design.md`, A motion keeps no id).
    pub fn amount<V: 'static>(&self, id: &str, on: bool, cx: &mut Context<V>) -> Option<f32> {
        let (coming, _) = self.presence(id, on, cx)?;
        let t = self.progress(id);
        Some(if coming { t } else { 1. - t })
    }

    /// A button at an end of the card's strip, which shows something and
    /// puts it away: an icon alone, gray and washed under the pointer, in
    /// the ink while it is `on`, with a short line of the accent under it
    /// that grows out from its middle and shrinks back. It is there on
    /// every page. Not `live`, it has nothing to act on in this one: pale
    /// in its place and deaf, fading between the two.
    #[allow(clippy::too_many_arguments)]
    pub fn strip_button<V: 'static>(&self, id: &'static str, icon: &'static str, words: &'static str, on: bool, live: bool, press: fn(&mut V, &mut Window, &mut Context<V>), cx: &mut Context<V>) -> AnyElement {
        const SIDE: f32 = 28.;
        const MARK: f32 = 14.;
        let theme = cx.theme().clone();
        let lit_by = if live { lit(&format!("strip-{id}")).0 } else { 0. };
        let (ink, wash) = (theme.foreground, theme.foreground.opacity(0.07 * lit_by));
        let fading = self.amount(&format!("{id}-live"), live, cx);
        let drawing = self.amount(&format!("{id}-on"), on && live, cx);
        let at = |moving: Option<f32>, there: bool| moving.unwrap_or(if there { 1. } else { 0. });
        let line = MARK * at(drawing, on && live);
        h_flex()
            .id(id)
            .relative()
            .size(px(SIDE))
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .rounded(px(7.))
            .bg(wash)
            .text_color(if on && live { ink } else { mix(theme.muted_foreground.opacity(PALE + (1. - PALE) * at(fading, live)), ink, lit_by) })
            // Pale too, a press on it is no press on the strip, which
            // moves the window.
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_move(|ev, _, cx| {
                if ev.pressed_button == Some(MouseButton::Left) {
                    cx.stop_propagation();
                }
            })
            .when(live, |d| {
                d.cursor_pointer().child(hover_layer(format!("strip-{id}"))).managed_tooltip(move |window, cx| tip(words, window, cx)).on_click(cx.listener(move |this, _, window, cx| {
                    swallow_click(window, cx);
                    press(this, window, cx);
                }))
            })
            .child(Icon::default().path(icon).with_size(px(15.)))
            .when(line > 0., |d| d.child(div().absolute().bottom(px(1.)).left(px((SIDE - line) / 2.)).w(px(line)).h(px(2.)).rounded(px(1.)).bg(theme.primary)))
            .when(fading.is_some() || drawing.is_some(), |d| d.child(next_frame()))
            .into_any_element()
    }

    /// A switch, for what is on or off: the track fills with the accent
    /// and the knob slides to its end, both over a moment. A press
    /// anywhere on it turns it.
    #[allow(clippy::type_complexity)]
    pub fn switch<V: 'static>(&self, id: &'static str, on: bool, turn: Rc<dyn Fn(&mut V, bool, &mut Window, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
        const W: f32 = 36.;
        const H: f32 = 20.;
        const KNOB: f32 = 16.;
        const INSET: f32 = 2.;
        let travel = W - KNOB - INSET * 2.;
        let theme = cx.theme().clone();
        let moving = self.presence(&format!("switch-{id}"), on, cx);
        let at = move |t: f32| px(INSET + travel * t);
        let fill = div().absolute().inset_0().rounded_full().bg(theme.primary);
        let knob = div().absolute().top(px(INSET)).size(px(KNOB)).rounded_full().bg(white()).shadow_sm();
        let (fill, knob) = match moving {
            Some((coming, n)) => (
                fill.with_animation(ElementId::Name(format!("switch-{id}-fill-{n}").into()), Animation::new(FOLD_ANIM).with_easing(ease_out_quint()), move |d, t| d.opacity(if coming { t } else { 1. - t })).into_any_element(),
                knob.with_animation(ElementId::Name(format!("switch-{id}-knob-{n}").into()), Animation::new(FOLD_ANIM).with_easing(ease_out_quint()), move |d, t| d.left(at(if coming { t } else { 1. - t }))).into_any_element(),
            ),
            None => (fill.opacity(if on { 1. } else { 0. }).into_any_element(), knob.left(at(if on { 1. } else { 0. })).into_any_element()),
        };
        div()
            .id(SharedString::from(format!("switch-{id}")))
            .relative()
            .flex_shrink_0()
            .w(px(W))
            .h(px(H))
            .rounded_full()
            .bg(theme.switch)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, window, cx| turn(this, !on, window, cx)))
            .child(fill)
            .child(knob)
            .into_any_element()
    }

    /// A slider from 0 to 1: the track fills to the knob, which goes to the
    /// pointer at a press and along with it from then on, wherever it is
    /// carried. `turn` is given each place it comes to, and at the release
    /// the last with `true`.
    #[allow(clippy::type_complexity)]
    pub fn slider<V: 'static>(&self, id: &'static str, at: f32, width: f32, turn: Rc<dyn Fn(&mut V, f32, bool, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
        const H: f32 = 20.;
        const KNOB: f32 = 16.;
        const LINE: f32 = 4.;
        let theme = cx.theme().clone();
        let x = (width - KNOB) * at.clamp(0., 1.);
        let (tracks, dragged, entity) = (self.tracks.clone(), self.dragged.clone(), cx.entity().downgrade());
        let along = move |tracks: &RefCell<HashMap<&'static str, Bounds<Pixels>>>, p: Point<Pixels>| {
            let left = tracks.borrow().get(id).map_or(0., |b| f32::from(b.left()));
            ((f32::from(p.x) - left - KNOB / 2.) / (width - KNOB)).clamp(0., 1.)
        };
        let (held, places, pressed) = (dragged.clone(), tracks.clone(), turn.clone());
        div()
            .id(SharedString::from(format!("slider-{id}")))
            .relative()
            .flex_shrink_0()
            .w(px(width))
            .h(px(H))
            .cursor_pointer()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    swallow_click(window, cx);
                    held.set(Some(id));
                    pressed(this, along(&places, e.position), false, cx);
                }),
            )
            .child(div().absolute().left_0().right_0().top(px((H - LINE) / 2.)).h(px(LINE)).rounded_full().bg(theme.switch))
            .child(div().absolute().left_0().w(px(x + KNOB / 2.)).top(px((H - LINE) / 2.)).h(px(LINE)).rounded_full().bg(theme.primary))
            .child(div().absolute().left(px(x)).top(px((H - KNOB) / 2.)).size(px(KNOB)).rounded_full().bg(white()).border_1().border_color(black().opacity(0.08)).shadow_sm())
            // The whole window hears a drag, so one carried off the track
            // goes on, and its release is heard wherever it is.
            .child(
                canvas(
                    move |b, _, _| {
                        tracks.borrow_mut().insert(id, b);
                        tracks
                    },
                    move |_, tracks, window, _| {
                        let (d, t, e, go) = (dragged.clone(), tracks.clone(), entity.clone(), turn.clone());
                        window.on_mouse_event(move |ev: &MouseMoveEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && d.get() == Some(id) {
                                let to = along(&t, ev.position);
                                let _ = e.update(cx, |this, cx| go(this, to, false, cx));
                            }
                        });
                        window.on_mouse_event(move |ev: &MouseUpEvent, phase, _, cx| {
                            if phase == DispatchPhase::Capture && dragged.get() == Some(id) {
                                dragged.set(None);
                                let to = along(&tracks, ev.position);
                                let _ = entity.update(cx, |this, cx| turn(this, to, true, cx));
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
            .into_any_element()
    }

    /// A choice among a few: a muted track, the chosen one on a raised
    /// plate. The plate is one element under the row, placed from where
    /// each segment sat at the last draw, and slides from the old choice
    /// to the new over a moment, keyed on the new choice so a click plays
    /// it once. On the first draw, before any segment is measured, the
    /// chosen one paints its own plate, so nothing flashes. `fill` shares
    /// the width it is given among the choices.
    #[allow(clippy::type_complexity)]
    pub fn segmented<V: 'static>(&self, control: &'static str, options: Vec<(&'static str, &'static str, SharedString)>, current: &'static str, fill: bool, on: Rc<dyn Fn(&mut V, &'static str, &mut Window, &mut Context<V>)>, cx: &mut Context<V>) -> AnyElement {
        let (pad, seg_h, seg_px, seg_text, round) = (px(3.), px(22.), px(11.), px(12.5), px(6.));
        let theme = cx.theme().clone();
        let dark = theme.mode.is_dark();
        let track_bg = if dark { theme.tab_bar_segmented } else { theme.muted };
        let plate_bg = if dark { theme.secondary_active } else { theme.popover };
        let (from, to) = {
            let mut st = self.choices.borrow_mut();
            let e = st.entry(control).or_insert((current, current, None));
            if e.1 != current {
                e.0 = e.1;
                e.1 = current;
                e.2 = Some(Instant::now());
            }
            // The slide belongs to the change. A control drawn anew later
            // (its window opened again) is a new element, whose animation
            // would start over and slide the plate once more from a
            // choice made long before.
            let sliding = e.2.is_some_and(|at| at.elapsed() < SLIDE + Duration::from_millis(80));
            (if sliding { e.0 } else { e.1 }, e.1)
        };
        // How far the change has run, for the words the plate leaves.
        let run = self.choices.borrow().get(control).and_then(|e| e.2).map_or(1., |at| (at.elapsed().as_secs_f32() / SLIDE.as_secs_f32()).min(1.));
        let (b_from, b_to) = {
            let b = self.segments.borrow();
            (b.get(&format!("{control}-{from}")).copied(), b.get(&format!("{control}-{to}")).copied())
        };
        let plate = match (b_from, b_to) {
            (Some(a), Some(b)) => Some(div().absolute().rounded(round).bg(plate_bg).shadow_sm().with_animation(ElementId::Name(format!("{control}-plate-{to}").into()), Animation::new(SLIDE).with_easing(ease_out_quint()), move |d, t| {
                let x = a.origin.x + (b.origin.x - a.origin.x) * t;
                let w = a.size.width + (b.size.width - a.size.width) * t;
                d.left(x).top(b.origin.y).w(w).h(b.size.height)
            })),
            _ => None,
        };
        let measured = plate.is_some();
        let ids: Vec<String> = options.iter().map(|(k, _, _)| format!("{control}-{k}")).collect();
        let segments = self.segments.clone();
        let entity = cx.entity().downgrade();
        let row = h_flex()
            .gap(px(2.))
            .when(fill, |d| d.flex_1().min_w_0())
            // Where each segment landed, relative to the track. A change
            // is noted, and the next draw places the plate from it.
            .on_children_prepainted(move |bounds, _, cx| {
                let Some(first) = bounds.first() else { return };
                let mut changed = false;
                let mut map = segments.borrow_mut();
                for (id, b) in ids.iter().zip(bounds.iter()) {
                    let rel = Bounds { origin: point(b.origin.x - first.origin.x + pad, pad), size: b.size };
                    if map.get(id) != Some(&rel) {
                        map.insert(id.clone(), rel);
                        changed = true;
                    }
                }
                drop(map);
                if changed {
                    let _ = entity.update(cx, |_, cx| cx.notify());
                }
            })
            .children(options.into_iter().map(|(key, icon, label)| {
                let active = key == current;
                let on = on.clone();
                let hover = format!("seg-{control}-{key}");
                // The words the plate is leaving go quiet as it goes.
                let left = !active && key == from && run < 1.;
                let ink = if active { theme.foreground } else { mix(theme.muted_foreground, theme.foreground, lit(&hover).0.max(if left { 1. - ease_out_cubic(run) } else { 0. })) };
                h_flex()
                    .id(SharedString::from(format!("{control}-{key}")))
                    .relative()
                    .h(seg_h)
                    .px(seg_px)
                    .gap(px(5.))
                    .items_center()
                    .rounded(round)
                    .cursor_pointer()
                    .text_size(seg_text)
                    .when(fill, |d| d.flex_1().justify_center())
                    .when(active && !measured, |d| d.bg(plate_bg).shadow_sm())
                    .text_color(ink)
                    .child(hover_layer(hover))
                    .when(left, |d| d.child(next_frame()))
                    .when(active, |d| d.font_weight(FontWeight::MEDIUM))
                    .on_click(cx.listener(move |this, _, window, cx| on(this, key, window, cx)))
                    .when(!icon.is_empty(), |d| d.child(Icon::default().path(icon).with_size(seg_text + px(1.5))))
                    .child(label)
            }));
        h_flex()
            .id(SharedString::from(format!("{control}-track")))
            .relative()
            .p(pad)
            .rounded(round + px(2.))
            .bg(track_bg)
            .map(|d| if fill { d.w_full() } else { d.flex_shrink_0() })
            .children(plate)
            .child(row)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: gpui's glob brings its own `test` attribute.
    use super::{key_pieces, KeyPiece};

    fn shown(text: &str) -> Vec<String> {
        key_pieces(text)
            .into_iter()
            .map(|p| match p {
                KeyPiece::Words(w) => w,
                KeyPiece::Keys(k) => format!("[{}]", k.join(" ")),
            })
            .collect()
    }

    #[test]
    fn a_shortcut_is_its_keys_and_its_brackets_go() {
        assert_eq!(shown("Search (⌘K)"), ["Search ", "[⌘ K]"]);
        assert_eq!(shown("⇧Tab"), ["[⇧ Tab]"]);
        assert_eq!(shown("Send ⌘↩"), ["Send ", "[⌘ ↩]"]);
        assert_eq!(shown("No keys here"), ["No keys here"]);
    }
}

/// The layer over the whole window under a sheet's, a menu's or a list's
/// card: a press anywhere off the card, either button, puts it away and
/// goes no further, so nothing under it is pressed. It takes no hover:
/// what stands beside the card answers the pointer as ever, and only the
/// card, which occludes, hides what is under it from the pointer. A layer
/// that occluded the window left everything beside a card dead to it.
pub fn press_off<E: InteractiveElement>(el: E, off: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> E {
    let off = Rc::new(off);
    let right = off.clone();
    el.on_mouse_down(MouseButton::Left, move |e, window, cx| {
        swallow_click(window, cx);
        off(e, window, cx)
    })
    .on_mouse_down(MouseButton::Right, move |e, window, cx| {
        swallow_click(window, cx);
        right(e, window, cx)
    })
}

/// Where each control that drops a menu was last drawn, by its id, so its
/// menu drops from under it (`Menus::show_under`), not from where the
/// pointer pressed.
pub type Anchors = Rc<RefCell<HashMap<&'static str, Bounds<Pixels>>>>;

/// Laid in a control, keeps its bounds in `anchors` under `id` as it is drawn.
pub fn anchor(anchors: &Anchors, id: &'static str) -> AnyElement {
    let anchors = anchors.clone();
    canvas(move |b, _, _| { anchors.borrow_mut().insert(id, b); }, |_, _, _, _| ()).absolute().top_0().left_0().size_full().into_any_element()
}
