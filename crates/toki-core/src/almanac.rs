//! What a day is in the Chinese calendar: its lunar date, the solar term
//! that falls on it and its festivals. The lunar date is ICU4X's. The
//! solar terms are worked out from where the sun is, since the short
//! formula in common use is a day out in some years (it has 雨水 of 2026
//! on the 19th of February; it was the 18th).

use icu_calendar::{cal::ChineseTraditional, Date};

use crate::day::Day;

/// A day's date in the Chinese calendar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lunar {
    /// 1 to 12, the same for a leap month and the one it follows.
    pub month: u8,
    pub leap: bool,
    pub day: u8,
}

const MONTHS: [&str; 12] = ["正月", "二月", "三月", "四月", "五月", "六月", "七月", "八月", "九月", "十月", "冬月", "腊月"];
const DAYS: [&str; 30] = [
    "初一", "初二", "初三", "初四", "初五", "初六", "初七", "初八", "初九", "初十", "十一", "十二", "十三", "十四", "十五", "十六", "十七", "十八", "十九", "二十", "廿一", "廿二", "廿三", "廿四", "廿五", "廿六", "廿七", "廿八", "廿九", "三十",
];

impl Lunar {
    pub fn of(day: Day) -> Option<Self> {
        let date = Date::try_new_iso(day.year, day.month, day.day).ok()?.to_calendar(ChineseTraditional::new());
        let month = date.month().to_input();
        Some(Lunar { month: month.number(), leap: month.is_leap(), day: date.day_of_month().0 })
    }

    /// 六月, or 闰六月 for a leap month.
    pub fn month_name(self) -> String {
        let name = MONTHS[usize::from(self.month - 1) % 12];
        if self.leap { format!("闰{name}") } else { name.to_string() }
    }

    pub fn day_name(self) -> &'static str {
        DAYS[usize::from(self.day - 1) % 30]
    }

    /// The month and the day: 六月十五.
    pub fn full(self) -> String {
        format!("{}{}", self.month_name(), self.day_name())
    }

    /// What stands under a day in the month: the day, or the month's name
    /// on its first.
    pub fn short(self) -> String {
        if self.day == 1 { self.month_name() } else { self.day_name().to_string() }
    }
}

const STEMS: [&str; 10] = ["甲", "乙", "丙", "丁", "戊", "己", "庚", "辛", "壬", "癸"];
const BRANCHES: [&str; 12] = ["子", "丑", "寅", "卯", "辰", "巳", "午", "未", "申", "酉", "戌", "亥"];
const ANIMALS: [&str; 12] = ["鼠", "牛", "虎", "兔", "龙", "蛇", "马", "羊", "猴", "鸡", "狗", "猪"];

/// The lunar year whose new year falls in a year: its stem and branch and
/// its animal, 丙午马年 for 2026.
pub fn year_name(year: i32) -> String {
    let n = (year - 4).rem_euclid(60) as usize;
    format!("{}{}{}年", STEMS[n % 10], BRANCHES[n % 12], ANIMALS[n % 12])
}

/// The leap month that falls in a year, 闰六月 in 2025, if there is one.
pub fn leap_month(year: i32) -> Option<String> {
    let mut d = Day::new(year, 1, 1);
    while d.year == year {
        if let Some(l) = Lunar::of(d).filter(|l| l.leap) {
            return Some(l.month_name());
        }
        d = d.plus(1);
    }
    None
}

/// The almanac's words as they are written in Traditional Chinese. They are
/// few, so each of their characters that differs is here.
pub fn traditional(words: &str) -> String {
    const PAIRS: [(char, char); 28] = [
        ('腊', '臘'), ('闰', '閏'), ('龙', '龍'), ('马', '馬'), ('鸡', '雞'), ('猪', '豬'), ('头', '頭'), ('节', '節'), ('阳', '陽'), ('国', '國'), ('庆', '慶'), ('劳', '勞'), ('动', '動'), ('妇', '婦'),
        ('儿', '兒'), ('党', '黨'), ('军', '軍'), ('师', '師'), ('圣', '聖'), ('诞', '誕'), ('亲', '親'), ('树', '樹'), ('谷', '穀'), ('满', '滿'), ('种', '種'),
        ('处', '處'), ('惊', '驚'), ('蛰', '蟄'),
    ];
    words.chars().map(|c| PAIRS.iter().find(|(s, _)| *s == c).map_or(c, |(_, t)| *t)).collect()
}

/// The 24 solar terms, each 15 degrees of the sun's way on from the last,
/// from 0.
const TERMS: [&str; 24] = [
    "春分", "清明", "谷雨", "立夏", "小满", "芒种", "夏至", "小暑", "大暑", "立秋", "处暑", "白露", "秋分", "寒露", "霜降", "立冬", "小雪", "大雪", "冬至", "小寒", "大寒", "立春", "雨水", "惊蛰",
];

/// The solar term that falls on a day, as China counts days.
pub fn solar_term(day: Day) -> Option<&'static str> {
    let step = |d: Day| (sun(d) / 15.).floor() as usize % 24;
    let (start, end) = (step(day), step(day.plus(1)));
    (start != end).then(|| TERMS[end])
}

/// The sun's apparent longitude, in degrees, as a day begins in China.
fn sun(day: Day) -> f64 {
    // Days from noon on January 1, 2000: the day's midnight, 8 hours ahead
    // of UTC, and the 69 seconds astronomers' even time is ahead of the
    // clocks now. That gap was and will be another by up to a minute or
    // two, which moves a term only when it falls that close to midnight.
    let days = f64::from(day.number() - Day::new(2000, 1, 1).number()) - 0.5 - 8. / 24. + 69. / 86400.;
    let c = days / 36525.;
    let sum: f64 = SUN.iter().map(|(x, y, z)| x * (y + z * c).to_radians().sin()).sum();
    let aberration = 0.0000974 * (177.63 + 35999.01848 * c).to_radians().cos() - 0.005575;
    let nutation = -0.004778 * (124.90 - 1934.134 * c + 0.002063 * c * c).to_radians().sin() - 0.0003667 * (201.11 + 72001.5377 * c + 0.00057 * c * c).to_radians().sin();
    (282.7771834 + 36000.76953744 * c + 0.000005729577951308232 * sum + aberration + nutation).rem_euclid(360.)
}

/// A day's festivals, the lunar ones first.
pub fn festivals(day: Day) -> Vec<&'static str> {
    let mut found = Vec::new();
    if let Some(l) = Lunar::of(day) {
        // A leap month repeats its number and none of its festivals.
        if !l.leap {
            found.extend(match (l.month, l.day) {
                (1, 1) => Some("春节"),
                (1, 15) => Some("元宵节"),
                (2, 2) => Some("龙抬头"),
                (5, 5) => Some("端午节"),
                (7, 7) => Some("七夕节"),
                (7, 15) => Some("中元节"),
                (8, 15) => Some("中秋节"),
                (9, 9) => Some("重阳节"),
                (12, 8) => Some("腊八节"),
                (12, 23) => Some("小年"),
                _ => None,
            });
        }
        // The last month has 29 days or 30: the eve is the day before the
        // new year.
        if l.day >= 29 && Lunar::of(day.plus(1)).is_some_and(|n| (n.month, n.day, n.leap) == (1, 1, false)) {
            found.push("除夕");
        }
    }
    found.extend(match (day.month, day.day) {
        (1, 1) => Some("元旦"),
        (2, 14) => Some("情人节"),
        (3, 8) => Some("妇女节"),
        (3, 12) => Some("植树节"),
        (4, 1) => Some("愚人节"),
        (5, 1) => Some("劳动节"),
        (5, 4) => Some("青年节"),
        (6, 1) => Some("儿童节"),
        (7, 1) => Some("建党节"),
        (8, 1) => Some("建军节"),
        (9, 10) => Some("教师节"),
        (10, 1) => Some("国庆节"),
        (12, 24) => Some("平安夜"),
        (12, 25) => Some("圣诞节"),
        _ => None,
    });
    // The second Sunday of May and the third of June.
    if day.weekday() == 0 {
        match (day.month, (day.day - 1) / 7 + 1) {
            (5, 2) => found.push("母亲节"),
            (6, 3) => found.push("父亲节"),
            _ => {}
        }
    }
    found
}

/// The sun's longitude as a sum of waves, each a size, a phase and a speed
/// (Bretagnon and Simon, 1986, in the form of Reingold and Dershowitz's
/// Calendrical Calculations, the values as ICU4X carries them).
const SUN: [(f64, f64, f64); 49] = [
    (403406.0, 270.54861, 0.9287892),
    (195207.0, 340.19128, 35999.1376958),
    (119433.0, 63.91854, 35999.4089666),
    (112392.0, 331.26220, 35998.7287385),
    (3891.0, 317.843, 71998.20261),
    (2819.0, 86.631, 71998.4403),
    (1721.0, 240.052, 36000.35726),
    (660.0, 310.26, 71997.4812),
    (350.0, 247.23, 32964.4678),
    (334.0, 260.87, -19.4410),
    (314.0, 297.82, 445267.1117),
    (268.0, 343.14, 45036.8840),
    (242.0, 166.79, 3.1008),
    (234.0, 81.53, 22518.4434),
    (158.0, 3.50, -19.9739),
    (132.0, 132.75, 65928.9345),
    (129.0, 182.95, 9038.0293),
    (114.0, 162.03, 3034.7684),
    (99.0, 29.8, 33718.148),
    (93.0, 266.4, 3034.448),
    (86.0, 249.2, -2280.773),
    (78.0, 157.6, 29929.992),
    (72.0, 257.8, 31556.493),
    (68.0, 185.1, 149.588),
    (64.0, 69.9, 9037.750),
    (46.0, 8.0, 107997.405),
    (38.0, 197.1, -4444.176),
    (37.0, 250.4, 151.771),
    (32.0, 65.3, 67555.316),
    (29.0, 162.7, 31556.080),
    (28.0, 341.5, -4561.540),
    (27.0, 291.6, 107996.706),
    (27.0, 98.5, 1221.655),
    (25.0, 146.7, 62894.167),
    (24.0, 110.0, 31437.369),
    (21.0, 5.2, 14578.298),
    (21.0, 342.6, -31931.757),
    (20.0, 230.9, 34777.243),
    (18.0, 256.1, 1221.999),
    (17.0, 45.3, 62894.511),
    (14.0, 242.9, -4442.039),
    (13.0, 115.2, 107997.909),
    (13.0, 151.8, 119.066),
    (13.0, 285.3, 16859.071),
    (12.0, 53.3, -4.578),
    (10.0, 126.6, 26895.292),
    (10.0, 205.7, -39.127),
    (10.0, 85.9, 12297.536),
    (10.0, 146.1, 90073.778),
];
