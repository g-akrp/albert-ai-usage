pub fn time_left(reset: i64, now: i64) -> String {
    let seconds = reset.saturating_sub(now);
    if seconds <= 0 {
        return "resetting…".into();
    }
    if seconds < 60 {
        return format!("in {seconds}s");
    }
    let minutes = seconds / 60;
    let d = minutes / 1440;
    let h = minutes % 1440 / 60;
    let m = minutes % 60;
    let mut parts = Vec::new();
    if d > 0 {
        parts.push(format!("{d}d"));
    }
    if h > 0 {
        parts.push(format!("{h}h"));
    }
    if m > 0 {
        parts.push(format!("{m}m"));
    }
    format!("in {}", parts.join(" "))
}
pub fn parse_date(s: &str) -> Option<i64> {
    if !s.is_ascii() || s.len() < 20 {
        return None;
    }
    let year: i64 = s.get(0..4)?.parse().ok()?;
    let month: i64 = s.get(5..7)?.parse().ok()?;
    let day: i64 = s.get(8..10)?.parse().ok()?;
    if s.get(4..5)? != "-"
        || s.get(7..8)? != "-"
        || !matches!(s.get(10..11)?, "T" | "t")
        || s.get(13..14)? != ":"
        || s.get(16..17)? != ":"
    {
        return None;
    }
    let hour: i64 = s[11..13].parse().ok()?;
    let min: i64 = s[14..16].parse().ok()?;
    let sec: i64 = s[17..19].parse().ok()?;
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let md = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    if !(1..=12).contains(&month)
        || day < 1
        || day > md[(month - 1) as usize]
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&min)
        || !(0..=59).contains(&sec)
    {
        return None;
    }
    let y = year - i64::from(month <= 2);
    let era = y.div_euclid(400);
    let yo = y - era * 400;
    let mp = month + if month > 2 { -3 } else { 9 };
    let days = era * 146097 + yo * 365 + yo / 4 - yo / 100 + (153 * mp + 2) / 5 + day - 1 - 719468;
    let suffix = &s[19..];
    let suffix = if suffix.starts_with('.') {
        let cut = suffix.find(['Z', 'z', '+', '-'])?;
        if cut <= 1 || !suffix[1..cut].bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        &suffix[cut..]
    } else {
        suffix
    };
    let offset = if suffix == "Z" || suffix == "z" {
        0
    } else {
        if suffix.len() != 6 || !matches!(&suffix[0..1], "+" | "-") || &suffix[3..4] != ":" {
            return None;
        }
        let h: i64 = suffix[1..3].parse().ok()?;
        let m: i64 = suffix[4..6].parse().ok()?;
        if !(0..=23).contains(&h) || !(0..=59).contains(&m) {
            return None;
        }
        (h * 3600 + m * 60) * if suffix.starts_with('-') { -1 } else { 1 }
    };
    Some(days * 86400 + hour * 3600 + min * 60 + sec - offset)
}
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}

/// Calendar date in local time; `weekday` is 0 = Sunday .. 6 = Saturday (matches `SYSTEMTIME.wDayOfWeek`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub weekday: u8,
}

fn days_in_month(year: i32, month: u8) -> u8 {
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => 30,
    }
}

fn next_day(d: LocalDate) -> LocalDate {
    if d.day < days_in_month(d.year, d.month) {
        LocalDate {
            day: d.day + 1,
            weekday: (d.weekday + 1) % 7,
            ..d
        }
    } else if d.month < 12 {
        LocalDate {
            month: d.month + 1,
            day: 1,
            weekday: (d.weekday + 1) % 7,
            ..d
        }
    } else {
        LocalDate {
            year: d.year + 1,
            month: 1,
            day: 1,
            weekday: (d.weekday + 1) % 7,
        }
    }
}

/// Formats a local reset date and time as `"Today, <time>"`, `"Tomorrow, <time>"`, or `"(EEE) MMM d, <time>"`.
pub fn format_reset(reset: LocalDate, now: LocalDate, time: &str) -> String {
    if reset.year == now.year && reset.month == now.month && reset.day == now.day {
        return format!("Today, {time}");
    }
    let tomorrow = next_day(now);
    if reset.year == tomorrow.year && reset.month == tomorrow.month && reset.day == tomorrow.day {
        return format!("Tomorrow, {time}");
    }
    const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let day = DAYS.get(reset.weekday as usize).copied().unwrap_or("Sun");
    let month = MONTHS
        .get(reset.month.saturating_sub(1) as usize)
        .copied()
        .unwrap_or("Jan");
    format!("({day}) {month} {}, {time}", reset.day)
}

/// Clock countdown `"m:ss"` until `target`; `None` when `target <= now`.
pub fn countdown(target: i64, now: i64) -> Option<String> {
    let seconds = target - now;
    if seconds <= 0 {
        return None;
    }
    Some(format!("{}:{:02}", seconds / 60, seconds % 60))
}
