//! The shape of Toki's two windows over the desktop: a card with round
//! corners and an arrow out of one side. The calendar's points up at the
//! menu bar item, a row's details point at the row.
//!
//! The shape is one outline, made here and used for all of it: the ground
//! and its edge, the system's blur under them, and the shadow round them
//! (`sys::Backing`), so they never part. The
//! window is larger than the shape by the shadow's room.

use std::time::{Duration, Instant};

use gpui::*;

/// The card's corners.
pub const RADIUS: f32 = 18.;
/// The arrow from its tip to the card, and its width where its sides run
/// into the card's edge: a round tip and sides that bend out into it.
pub const ARROW_H: f32 = 10.;
pub const ARROW_W: f32 = 34.;
/// Room round the card for the shadow it casts.
pub const SHADE: f32 = 32.;
/// A window in and out, as a menu comes and goes.
pub const COME: Duration = Duration::from_millis(150);
pub const GO: Duration = Duration::from_millis(110);

/// The side of the card its arrow is on.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Side {
    Top,
    Left,
    Right,
}

/// The card in its window, and the arrow's middle along its side, from the
/// card's top or left.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Bubble {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub side: Side,
    pub at: f32,
}

type P = (f32, f32);

/// A piece of the outline, clockwise: where it starts, a line to a place,
/// or a curve by its two handles to a place.
#[derive(Clone, Copy, Debug)]
pub enum Piece {
    Move(P),
    Line(P),
    Curve(P, P, P),
}

impl Bubble {
    /// The same shape a little smaller all round, for an edge drawn inside.
    pub fn within(self, by: f32) -> Self {
        Self { x: self.x + by, y: self.y + by, w: self.w - 2. * by, h: self.h - 2. * by, at: self.at - by, ..self }
    }

    pub fn outline(&self) -> Vec<Piece> {
        // A quarter of a circle as a curve has its handles this far along.
        const K: f32 = 0.552_284_8;
        let r = RADIUS.min(self.w / 2.).min(self.h / 2.);
        let (l, t, rt, b) = (self.x, self.y, self.x + self.w, self.y + self.h);
        let k = r * (1. - K);
        let mut out = vec![Piece::Move((l + r, t))];
        self.arrow(Side::Top, &mut out);
        out.extend([Piece::Line((rt - r, t)), Piece::Curve((rt - k, t), (rt, t + k), (rt, t + r))]);
        self.arrow(Side::Right, &mut out);
        out.extend([Piece::Line((rt, b - r)), Piece::Curve((rt, b - k), (rt - k, b), (rt - r, b)), Piece::Line((l + r, b)), Piece::Curve((l + k, b), (l, b - k), (l, b - r))]);
        self.arrow(Side::Left, &mut out);
        out.extend([Piece::Line((l, t + r)), Piece::Curve((l, t + k), (l + k, t), (l + r, t))]);
        out
    }

    /// The arrow, where the outline goes along its side.
    fn arrow(&self, side: Side, out: &mut Vec<Piece>) {
        if side != self.side {
            return;
        }
        // Along the edge the way the outline goes, and out from it.
        let at = |u: f32, v: f32| match side {
            Side::Top => (self.x + self.at + u, self.y - v),
            Side::Right => (self.x + self.w + v, self.y + self.at + u),
            Side::Left => (self.x - v, self.y + self.at - u),
        };
        let half = ARROW_W / 2.;
        let (shoulder, tip) = (ARROW_H - 1.8, ARROW_H + 0.4);
        let near = shoulder + (tip - shoulder) * 2. / 3.;
        out.extend([
            Piece::Line(at(-half, 0.)),
            Piece::Curve(at(-half * 0.56, 0.), at(-5.2, ARROW_H - 3.6), at(-3., shoulder)),
            Piece::Curve(at(-1., near), at(1., near), at(3., shoulder)),
            Piece::Curve(at(5.2, ARROW_H - 3.6), at(half * 0.56, 0.), at(half, 0.)),
        ]);
    }

    /// The ground and the hairline round it as gpui draws them, where the
    /// system has nothing to lay under a window.
    pub fn draw(self, ground: Hsla, edge: Hsla) -> impl IntoElement {
        let path = |b: &Bubble, mut p: PathBuilder, from: Point<Pixels>| {
            let at = |(x, y): P| from + point(px(x), px(y));
            for piece in b.outline() {
                match piece {
                    Piece::Move(to) => p.move_to(at(to)),
                    Piece::Line(to) => p.line_to(at(to)),
                    Piece::Curve(a, b, to) => p.cubic_bezier_to(at(to), at(a), at(b)),
                }
            }
            p.close();
            p.build().ok()
        };
        canvas(
            |_, _, _| (),
            move |b, _, window, _| {
                if let Some(p) = path(&self, PathBuilder::fill(), b.origin) {
                    window.paint_path(p, ground);
                }
                if let Some(p) = path(&self.within(0.5), PathBuilder::stroke(px(1.)), b.origin) {
                    window.paint_path(p, edge);
                }
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }
}

/// A window fading in or out as a whole: from how much showed, to how
/// much will, over how long, from its first frame since the change.
#[derive(Clone, Copy, Default)]
pub struct Fade {
    from: f32,
    to: f32,
    since: Option<Instant>,
    over: Duration,
}

impl Fade {
    /// Coming in, from the frame `begin` is first called in, so none of it
    /// is spent before the window has its size.
    pub fn coming() -> Self {
        Self { from: 0., to: 1., since: None, over: COME }
    }

    /// The other way from where it is now.
    pub fn turned(&self, to: f32) -> Self {
        Self { from: self.now(), to, since: Some(Instant::now()), over: if to > 0. { COME } else { GO } }
    }

    pub fn begin(&mut self) {
        self.since.get_or_insert_with(Instant::now);
    }

    pub fn now(&self) -> f32 {
        let Some(at) = self.since else { return self.from };
        let t = (at.elapsed().as_secs_f32() / self.over.as_secs_f32().max(0.001)).min(1.);
        self.from + (self.to - self.from) * (1. - (1. - t).powi(3))
    }

    pub fn done(&self) -> bool {
        self.since.is_some_and(|at| at.elapsed() >= self.over)
    }
}

/// A length that goes to its new value over a moment.
#[derive(Clone, Copy, Default)]
pub struct Grow {
    from: f32,
    pub to: f32,
    at: Option<Instant>,
}

impl Grow {
    /// Its value from now on, gone to from where it is, or with `moving`
    /// false there at once.
    pub fn set(&mut self, to: f32, moving: bool) {
        if (to - self.to).abs() < 0.5 {
            return;
        }
        *self = if moving { Self { from: self.now(), to, at: Some(Instant::now()) } } else { Self { from: to, to, at: None } };
    }

    pub fn now(&self) -> f32 {
        let t = self.at.map_or(1., |at| (at.elapsed().as_secs_f32() / crate::widgets::SLIDE.as_secs_f32()).min(1.));
        self.from + (self.to - self.from) * ease_out_quint()(t)
    }

    pub fn moving(&self) -> bool {
        self.at.is_some_and(|at| at.elapsed() < crate::widgets::SLIDE)
    }

    /// The most it is on its way.
    pub fn most(&self) -> f32 {
        if self.moving() { self.from.max(self.to) } else { self.to }
    }
}

#[cfg(test)]
mod tests {
    use super::{Bubble, Piece, Side, ARROW_H};

    /// The arrow is on the side it says and reaches its tip there, and the
    /// rest of the outline stays on the card.
    #[test]
    fn an_arrow_is_on_its_own_side() {
        for (side, tip) in [(Side::Top, (80., 40. - ARROW_H)), (Side::Right, (230. + ARROW_H, 90.)), (Side::Left, (30. - ARROW_H, 90.))] {
            let b = Bubble { x: 30., y: 40., w: 200., h: 300., side, at: 50. };
            let ends: Vec<(f32, f32)> = b.outline().into_iter().map(|p| match p {
                Piece::Move(to) | Piece::Line(to) | Piece::Curve(_, _, to) => to,
            }).collect();
            assert!(ends.iter().any(|p| (p.0 - tip.0).abs() < 4. && (p.1 - tip.1).abs() < 4.), "{side:?}");
            let out = ends.iter().filter(|(x, y)| !(30. ..=230.).contains(x) || !(40. ..=340.).contains(y)).count();
            assert_eq!(out, 2, "{side:?}");
        }
    }
}
