use std::f64::consts::PI;

const TZ_HOURS: f64 = 7.;
const LUNATION: f64 = 29.530588853;
const EPOCH: f64 = 2_415_021.;
const GREGORIAN_REFORM: i32 = 2_299_161;

fn julian(day: i32, month: i32, year: i32) -> i32 {
    let adjust = (14 - month) / 12;
    let y = year + 4800 - adjust;
    let m = month + 12 * adjust - 3;
    let common = day + (153 * m + 2) / 5 + 365 * y + y / 4;
    let gregorian = common - y / 100 + y / 400 - 32045;
    if gregorian < GREGORIAN_REFORM {
        common - 32083
    } else {
        gregorian
    }
}

fn sin(degrees: f64) -> f64 {
    degrees.to_radians().sin()
}

fn new_moon(k: i32) -> i32 {
    let k = f64::from(k);
    let t = k / 1236.85;
    let t2 = t * t;
    let t3 = t2 * t;
    let base = 2415020.75933 + 29.53058868 * k + 0.0001178 * t2 - 0.000000155 * t3
        + 0.00033 * sin(166.56 + 132.87 * t - 0.009173 * t2);
    let solar_anomaly = 359.2242 + 29.10535608 * k - 0.0000333 * t2 - 0.00000347 * t3;
    let lunar_anomaly = 306.0253 + 385.81691806 * k + 0.0107306 * t2 + 0.00001236 * t3;
    let latitude = 21.2964 + 390.67050646 * k - 0.0016528 * t2 - 0.00000239 * t3;
    let m = solar_anomaly;
    let n = lunar_anomaly;
    let f = latitude;
    let correction = (0.1734 - 0.000393 * t) * sin(m) + 0.0021 * sin(2. * m) - 0.4068 * sin(n)
        + 0.0161 * sin(2. * n)
        - 0.0004 * sin(3. * n)
        + 0.0104 * sin(2. * f)
        - 0.0051 * sin(m + n)
        - 0.0074 * sin(m - n)
        + 0.0004 * sin(2. * f + m)
        - 0.0004 * sin(2. * f - m)
        - 0.0006 * sin(2. * f + n)
        + 0.0010 * sin(2. * f - n)
        + 0.0005 * sin(2. * n + m);
    let delta_t = if t < -11. {
        0.001 + 0.000839 * t + 0.0002261 * t2 - 0.00845 * t3 - 0.000000081 * t * t3
    } else {
        -0.000278 + 0.000265 * t + 0.000262 * t2
    };
    (base + correction - delta_t + 0.5 + TZ_HOURS / 24.).floor() as i32
}

fn solar_sector(day: i32) -> i32 {
    let t = (f64::from(day) - 0.5 - TZ_HOURS / 24. - 2451545.) / 36525.;
    let m = 357.52910 + 35999.05030 * t - 0.0001559 * t * t - 0.00000048 * t * t * t;
    let longitude = 280.46645
        + 36000.76983 * t
        + 0.0003032 * t * t
        + (1.914600 - 0.004817 * t - 0.000014 * t * t) * sin(m)
        + (0.019993 - 0.000101 * t) * sin(2. * m)
        + 0.000290 * sin(3. * m);
    (longitude.to_radians().rem_euclid(2. * PI) * 6. / PI).floor() as i32
}

fn lunation(day: i32) -> i32 {
    ((f64::from(day) - EPOCH) / LUNATION).floor() as i32
}
fn month_eleven(year: i32) -> i32 {
    let k = lunation(julian(31, 12, year));
    let nm = new_moon(k);
    if solar_sector(nm) >= 9 {
        new_moon(k - 1)
    } else {
        nm
    }
}

fn leap_offset(first: i32) -> i32 {
    let k = ((f64::from(first) - EPOCH) / LUNATION + 0.5).floor() as i32;
    let mut previous = solar_sector(new_moon(k + 1));
    for index in 2..14 {
        let current = solar_sector(new_moon(k + index));
        if previous == current {
            return index - 1;
        }
        previous = current;
    }
    13
}

fn from_julian(day: i32, year: i32) -> (i32, i32, i32, bool) {
    let k = lunation(day);
    let mut start = new_moon(k + 1);
    if start > day {
        start = new_moon(k);
    }
    let anchor = month_eleven(year);
    let (first, last, mut lunar_year) = if anchor >= start {
        (month_eleven(year - 1), anchor, year)
    } else {
        (anchor, month_eleven(year + 1), year + 1)
    };
    let diff = (start - first) / 29;
    let mut month = diff + 11;
    let mut leap = false;
    if last - first > 365 {
        let offset = leap_offset(first);
        if diff >= offset {
            month -= 1;
            leap = diff == offset;
        }
    }
    if month > 12 {
        month -= 12;
    }
    if month >= 11 && diff < 4 {
        lunar_year -= 1;
    }
    (day - start + 1, month, lunar_year, leap)
}

pub(super) fn label(day: i32, month: i32, year: i32) -> String {
    let jd = julian(day, month, year);
    let (d, m, y, leap) = from_julian(jd, year);
    if d == 1 && m == 1 && !leap {
        return "Mùng 1 Tết".into();
    }
    let month_text = format!("{m}{}", if leap { " nhuận" } else { "" });
    let mut text = match d {
        1 => format!("Mùng 1/{month_text}"),
        15 => format!("Rằm tháng {month_text}"),
        _ => format!("{d}/{month_text} ÂL"),
    };
    let earliest = julian(21, 1, y + 1);
    if earliest - jd <= 60 {
        if let Some(left) = (earliest..earliest + 31)
            .find(|&j| matches!(from_julian(j, y + 1), (1, 1, _, false)))
            .map(|j| j - jd)
            .filter(|n| (1..=60).contains(n))
        {
            text.push_str(&format!(" · còn {left} ngày Tết"));
        }
    }
    text
}

#[test]
fn tet_full_moon_and_countdown() {
    assert_eq!(label(17, 2, 2026), "Mùng 1 Tết");
    assert_eq!(label(16, 2, 2026), "29/12 ÂL · còn 1 ngày Tết");
    assert_eq!(label(3, 3, 2026), "Rằm tháng 1");
    assert_eq!(label(25, 7, 2025), "Mùng 1/6 nhuận");
    assert_eq!(label(8, 12, 2026), "30/10 ÂL · còn 60 ngày Tết");
    assert_eq!(label(7, 12, 2026), "29/10 ÂL");
}
