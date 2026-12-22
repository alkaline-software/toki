//! The dates Toki shows, held to days anyone can look up.

use toki_core::almanac::{festivals, leap_month, solar_term, year_name, Lunar};
use toki_core::day::{grid, month_from, Day};

#[test]
fn a_day_and_its_number_are_each_others() {
    assert_eq!(Day::new(1970, 1, 1).number(), 0);
    for n in (-60_000..60_000).step_by(7) {
        assert_eq!(Day::from_number(n).number(), n);
    }
    assert_eq!(Day::new(2024, 2, 28).plus(1), Day::new(2024, 2, 29));
    assert_eq!(Day::new(2026, 12, 20).weekday(), 0);
}

#[test]
fn a_month_is_its_own_weeks_from_the_day_weeks_start_on() {
    for first in [0, 1, 6] {
        for months in 0..48 {
            let month = month_from(Day::new(2025, 1, 31), months);
            let days = grid(month, first);
            assert_eq!(days[0].weekday(), first);
            assert!(days[..7].contains(&month));
            // Whole weeks, and none without a day of the month in it.
            assert_eq!(days.len() % 7, 0);
            assert_eq!(days[days.len() - 1].number() - days[0].number() + 1, days.len() as i32);
            let last = month_from(month, 1).plus(-1);
            assert!(days[days.len() - 7..].contains(&last));
        }
    }
    assert_eq!(month_from(Day::new(2026, 1, 15), -1), Day::new(2025, 12, 1));
}

#[test]
fn a_leap_month_says_so_and_repeats_no_festival() {
    // 2025 had a second sixth month, from July 25.
    let first = Lunar::of(Day::new(2025, 7, 25)).unwrap();
    assert_eq!((first.month, first.leap, first.day), (6, true, 1));
    assert_eq!(first.short(), "闰六月");
    // 2006 had a second seventh month: one 七夕节, not two.
    let found = (0..365).filter(|n| festivals(Day::new(2006, 1, 1).plus(*n)).contains(&"七夕节")).count();
    assert_eq!(found, 1);
}

#[test]
fn the_eve_is_the_day_before_the_new_year_in_a_short_month_and_a_long_one() {
    // The last month had 30 days before the new year of 2024 and 29 before 2025's.
    for (eve, new_year) in [(Day::new(2024, 2, 9), Day::new(2024, 2, 10)), (Day::new(2025, 1, 28), Day::new(2025, 1, 29))] {
        assert!(festivals(eve).contains(&"除夕"));
        assert!(festivals(new_year).contains(&"春节"));
        assert!(!festivals(eve.plus(-1)).contains(&"除夕"));
    }
}

#[test]
fn the_solar_terms_fall_on_their_days() {
    // Among them the years the short formula has a day out.
    for (day, term) in [
        (Day::new(2026, 2, 18), "雨水"),
        (Day::new(2021, 12, 21), "冬至"),
        (Day::new(2019, 1, 5), "小寒"),
        (Day::new(2016, 7, 7), "小暑"),
        (Day::new(2008, 5, 21), "小满"),
        (Day::new(2026, 12, 22), "冬至"),
    ] {
        assert_eq!(solar_term(day), Some(term), "{day:?}");
    }
    for year in 1901..=2100 {
        let start = Day::new(year, 1, 1);
        let days = Day::new(year + 1, 1, 1).number() - start.number();
        assert_eq!((0..days).filter(|n| solar_term(start.plus(*n)).is_some()).count(), 24, "{year}");
    }
}

#[test]
fn a_year_has_its_lunar_name_and_its_leap_month() {
    assert_eq!(year_name(2026), "丙午马年");
    assert_eq!(year_name(2025), "乙巳蛇年");
    assert_eq!(year_name(1984), "甲子鼠年");
    assert_eq!(leap_month(2025).as_deref(), Some("闰六月"));
    assert_eq!(leap_month(2026), None);
    assert_eq!(leap_month(2028).as_deref(), Some("闰五月"));
}
