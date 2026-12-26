//! The calendar's arithmetic where a year is easiest to get wrong: at its
//! turn, on a leap day, at a month's end.

use toki_core::ics::Rule;
use toki_core::agenda::{Due, Every};
use toki_core::day::{grid, month_from, Day};

#[test]
fn every_day_from_1900_to_2100_comes_back_as_itself() {
    let (first, last) = (Day::new(1900, 1, 1).number(), Day::new(2100, 12, 31).number());
    let mut was = Day::from_number(first - 1);
    for n in first..=last {
        let d = Day::from_number(n);
        assert_eq!(d.number(), n, "{d:?}");
        // The next day of the one before: the day after the last of a
        // month is the first of the next, December's of the next year.
        let leap = |y: i32| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
        let month_len = [31, if leap(was.year) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][usize::from(was.month - 1)];
        let expect = if was.day < month_len { Day::new(was.year, was.month, was.day + 1) } else if was.month < 12 { Day::new(was.year, was.month + 1, 1) } else { Day::new(was.year + 1, 1, 1) };
        assert_eq!(d, expect);
        was = d;
    }
}

#[test]
fn weekdays_known() {
    // 0 is Sunday.
    assert_eq!(Day::new(2026, 12, 24).weekday(), 4);
    assert_eq!(Day::new(2026, 12, 22).weekday(), 2);
    assert_eq!(Day::new(2027, 1, 1).weekday(), 5);
    assert_eq!(Day::new(2000, 2, 29).weekday(), 2);
    assert_eq!(Day::new(1970, 1, 1).weekday(), 4);
    assert_eq!(Day::new(2024, 12, 31).weekday(), 2);
}

#[test]
fn months_turn_the_year() {
    assert_eq!(month_from(Day::new(2026, 12, 24), 1), Day::new(2027, 1, 1));
    assert_eq!(month_from(Day::new(2027, 1, 5), -1), Day::new(2026, 12, 1));
    assert_eq!(month_from(Day::new(2026, 12, 24), -12), Day::new(2025, 12, 1));
    assert_eq!(month_from(Day::new(2026, 12, 24), 13), Day::new(2028, 1, 1));
    assert_eq!(Day::new(2026, 1, 31).plus_months(1), Day::new(2026, 2, 28));
    assert_eq!(Day::new(2028, 1, 31).plus_months(1), Day::new(2028, 2, 29));
    assert_eq!(Day::new(2026, 12, 31).plus_months(2), Day::new(2027, 2, 28));
    assert_eq!(Day::new(2024, 2, 29).plus_months(12), Day::new(2025, 2, 28));
    assert_eq!(Day::new(2026, 12, 31).plus(1), Day::new(2027, 1, 1));
    assert_eq!(Day::new(2027, 1, 1).plus(-1), Day::new(2026, 12, 31));
}

#[test]
fn december_drawn_with_january_of_the_next_year() {
    // December 2026 from Monday: November 30 first, January 3 last.
    let g = grid(Day::new(2026, 12, 1), 1);
    assert_eq!(g.first(), Some(&Day::new(2026, 11, 30)));
    assert_eq!(g.last(), Some(&Day::new(2027, 1, 3)));
    // January 2027 from Sunday: December 27 2026 first.
    let g = grid(Day::new(2027, 1, 1), 0);
    assert_eq!(g.first(), Some(&Day::new(2026, 12, 27)));
    assert!(g.windows(2).all(|w| w[1].number() == w[0].number() + 1));
}

#[test]
fn a_repeating_reminder_next_time_keeps_its_year() {
    let due = |y, m, d| Due { year: y, month: m, day: d, time: Some((9, 0)) };
    assert_eq!(due(2026, 12, 24).next(&Rule::plain(Every::Year, 1)), Some(due(2027, 12, 24)));
    assert_eq!(due(2026, 12, 28).next(&Rule::plain(Every::Week, 1)), Some(due(2027, 1, 4)));
    assert_eq!(due(2026, 12, 31).next(&Rule::plain(Every::Month, 1)), Some(due(2027, 1, 31)));
    assert_eq!(due(2027, 1, 31).next(&Rule::plain(Every::Month, 1)), Some(due(2027, 2, 28)));
    assert_eq!(due(2028, 2, 29).next(&Rule::plain(Every::Year, 1)), Some(due(2029, 2, 28)));
    assert_eq!(due(2026, 12, 31).next(&Rule::plain(Every::Day, 1)), Some(due(2027, 1, 1)));
}
