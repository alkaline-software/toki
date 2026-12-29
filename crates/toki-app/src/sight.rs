//! The part of a list that shows, as its rows are gone through from the top.
//! The rows near it are drawn, and those above and below stand as one empty
//! box each, so a list of thousands costs what its room holds and keeps its
//! length. The rows are as tall as their words make them: one drawn before
//! has its own height, and one never drawn counts as a guess until it is.

use gpui::{div, px, AnyElement, IntoElement as _, ScrollHandle, Styled as _};

/// How far past a list's room its rows are still drawn: a flick shows none
/// coming.
const AROUND: f32 = 400.;
/// A list's room before it was ever drawn.
const UNSEEN: f32 = 1600.;

pub struct Rows {
    at: f32,
    from: f32,
    to: f32,
    gap: f32,
    guess: f32,
    /// The room of the rows passed since the last one drawn.
    away: f32,
    rows: Vec<AnyElement>,
}

impl Rows {
    /// The rows of a list, the first this far down in it, with this much
    /// between them, one never drawn taken to be `guess` tall.
    pub fn new(list: &ScrollHandle, top: f32, gap: f32, guess: f32) -> Self {
        let room = f32::from(list.bounds().size.height);
        let from = -f32::from(list.offset().y);
        Self::over(from, if room > 0. { room } else { UNSEEN }, top, gap, guess)
    }

    fn over(from: f32, room: f32, top: f32, gap: f32, guess: f32) -> Self {
        Self { at: top, from: from - AROUND, to: from + room + AROUND, gap, guess, away: 0., rows: Vec::new() }
    }

    /// Whether the next row, this tall when it was last drawn, is out of
    /// sight: its room is kept and it is not drawn. One moving is drawn.
    pub fn passes(&mut self, tall: Option<f32>, moving: bool) -> bool {
        let tall = tall.unwrap_or(self.guess);
        let top = self.at;
        self.at += tall + self.gap;
        let away = !moving && (self.at < self.from || top > self.to);
        if away {
            self.away += tall + self.gap;
        }
        away
    }

    /// The next row, drawn.
    pub fn row(&mut self, row: AnyElement) {
        self.keep_room();
        self.rows.push(row);
    }

    fn keep_room(&mut self) {
        if self.away > 0. {
            self.rows.push(div().h(px(self.away - self.gap)).flex_shrink_0().into_any_element());
            self.away = 0.;
        }
    }

    /// How far down the list the rows gone through reach.
    pub fn down(&self) -> f32 {
        self.at
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty() && self.away == 0.
    }

    pub fn done(mut self) -> Vec<AnyElement> {
        self.keep_room();
        self.rows
    }
}

#[cfg(test)]
mod tests {
    use super::{Rows, AROUND};
    use gpui::{div, IntoElement as _};

    #[test]
    fn a_long_list_is_its_rows_in_sight_and_a_box_at_each_end() {
        let mut rows = Rows::over(10_000., 600., 0., 0., 50.);
        let mut drawn = Vec::new();
        for n in 0..5000 {
            if !rows.passes((n % 2 == 0).then_some(50.), false) {
                drawn.push(n);
                rows.row(div().into_any_element());
            }
        }
        let near = ((600. + 2. * AROUND) / 50.) as usize;
        assert!(drawn.len() >= near && drawn.len() <= near + 2, "{}", drawn.len());
        assert!(drawn[0] == ((10_000. - AROUND) / 50.) as usize || drawn[0] + 1 == ((10_000. - AROUND) / 50.) as usize);
        assert_eq!(rows.done().len(), drawn.len() + 2);
    }

    #[test]
    fn one_moving_is_drawn_wherever_it_is() {
        let mut rows = Rows::over(0., 600., 0., 4., 50.);
        assert!((0..100).filter(|n| !rows.passes(None, *n == 99)).any(|n| n == 99));
    }
}
