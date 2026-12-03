use ai_usage_core::relative_time::{countdown, format_reset, parse_date, time_left, LocalDate};

#[test]
fn dates_and_compact_countdowns_handle_offsets_and_boundaries() {
    assert_eq!(parse_date("2026-11-01T00:00:00Z"), Some(1793491200));
    assert_eq!(parse_date("2026-11-01T07:00:00+07:00"), Some(1793491200));
    assert_eq!(time_left(205 * 60, 0), "in 3h 25m");
    assert_eq!(time_left(4 * 86400 + 2 * 3600 + 12 * 60, 0), "in 4d 2h 12m");
    assert_eq!(time_left(0, 0), "resetting…");
    assert_eq!(time_left(15, 0), "in 15s");
    assert_eq!(time_left(125, 0), "in 2m");
    assert_eq!(parse_date("2026-02-30T00:00:00Z"), None);
    assert_eq!(parse_date("2026-11-01T-1:00:00Z"), None);
    assert_eq!(parse_date("2026-11-01T00:00:00+-1:00"), None);
}

#[test]
fn calendar_labels_handle_today_tomorrow_midnight_and_weekday_boundaries() {
    let today = LocalDate {
        year: 2026,
        month: 10,
        day: 14,
        weekday: 3, // Wed
    };
    assert_eq!(format_reset(today, today, "3:20 PM"), "Today, 3:20 PM");
    let tomorrow = LocalDate {
        year: 2026,
        month: 10,
        day: 15,
        weekday: 4, // Thu
    };
    assert_eq!(
        format_reset(tomorrow, today, "10:31 AM"),
        "Tomorrow, 10:31 AM"
    );
    let later = LocalDate {
        year: 2026,
        month: 10,
        day: 17,
        weekday: 6, // Sat
    };
    assert_eq!(
        format_reset(later, today, "10:31 AM"),
        "(Sat) Oct 17, 10:31 AM"
    );

    // Month-end and leap-year boundaries for Tomorrow
    let feb28_leap = LocalDate {
        year: 2024,
        month: 2,
        day: 28,
        weekday: 3,
    };
    let feb29_leap = LocalDate {
        year: 2024,
        month: 2,
        day: 29,
        weekday: 4,
    };
    assert_eq!(
        format_reset(feb29_leap, feb28_leap, "12:00 AM"),
        "Tomorrow, 12:00 AM"
    );

    let dec31 = LocalDate {
        year: 2026,
        month: 12,
        day: 31,
        weekday: 4,
    };
    let jan1 = LocalDate {
        year: 2027,
        month: 1,
        day: 1,
        weekday: 5,
    };
    assert_eq!(format_reset(jan1, dec31, "12:05 AM"), "Tomorrow, 12:05 AM");
}

#[test]
fn clock_countdown_formats_minutes_and_seconds_until_deadline() {
    assert_eq!(countdown(100, 100), None);
    assert_eq!(countdown(95, 100), None);
    assert_eq!(countdown(105, 100), Some("0:05".into()));
    assert_eq!(countdown(372, 100), Some("4:32".into()));
}
