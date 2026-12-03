use ai_usage_core::schedule::Schedule;

#[test]
fn cadence_start_time_and_crossed_reset() {
    assert_eq!(
        [10, 30, 60, 300].map(Schedule::tick_seconds),
        [10, 10, 30, 30]
    );
    let mut schedule = Schedule::default();
    schedule.set_interval(300);
    assert!(schedule.reserve("copilot", 100));
    assert_eq!(schedule.next_deadline(["copilot"]), None);
    schedule.finish("copilot", 120, 300, true);
    assert_eq!(schedule.next_deadline(["copilot"]), Some(400));
    schedule.set_interval(60);
    assert_eq!(schedule.next_deadline(["copilot"]), Some(160));
    schedule.set_resets("copilot", [90, 140, 250]);
    assert_eq!(schedule.next_deadline(["copilot"]), Some(140));
    assert!(!schedule.reserve("copilot", 138));
    assert!(schedule.reserve("copilot", 139));
    schedule.finish("copilot", 150, 300, false);
    assert_eq!(schedule.next_deadline(["copilot"]), Some(199));
    assert!(!schedule.reserve("copilot", 151));
    assert!(schedule.reserve("copilot", 199));
    schedule.finish("copilot", 201, 300, true);
    assert_eq!(schedule.next_deadline(["copilot"]), Some(250));
    assert_eq!(schedule.next_deadline(["new-provider"]), Some(i64::MIN));
    assert_eq!(schedule.next_deadline([]), None);
}

#[test]
fn successful_early_refresh_consumes_the_reset_deadline() {
    let mut schedule = Schedule::default();
    schedule.set_interval(300);
    assert!(schedule.reserve("copilot", 100));
    schedule.finish("copilot", 120, 300, true);
    schedule.set_resets("copilot", [140, 250]);
    assert!(schedule.reserve("copilot", 139));
    schedule.finish("copilot", 141, 300, true);
    assert_eq!(schedule.next_deadline(["copilot"]), Some(250));
    assert!(!schedule.reserve("copilot", 142));
}

#[test]
fn antigravity_interval_survives_global_changes() {
    let mut s = Schedule::default();
    s.set_interval(300);
    assert!(s.reserve("antigravity", 0));
    s.finish("antigravity", 1, 600, true);
    assert_eq!(s.next_deadline(["antigravity"]), Some(600));

    s.set_interval(10);
    assert_eq!(s.next_deadline(["antigravity"]), Some(600));
}

#[test]
fn custom_interval_still_follows_global_changes() {
    let mut s = Schedule::default();
    s.set_interval(300);
    assert!(s.reserve("custom", 0));
    s.finish("custom", 1, 900, true);
    assert_eq!(s.next_deadline(["custom"]), Some(300));

    s.set_interval(10);
    assert_eq!(s.next_deadline(["custom"]), Some(10));
}

#[test]
fn backoff_duplicate_suppression_and_two_worker_limit() {
    let mut s = Schedule::default();
    assert!(s.reserve("claude", 0));
    assert!(!s.reserve("claude", 0));
    assert!(s.reserve("codex", 0));
    assert!(!s.reserve("agy", 0));
    s.finish("claude", 0, 300, false);
    assert!(!s.reserve("claude", 59));
    assert!(s.reserve("claude", 60));
    s.finish("claude", 60, 300, false);
    assert!(!s.reserve("claude", 179));
    assert!(s.reserve("claude", 180));
    s.finish("claude", 180, 300, true);
    assert!(!s.reserve("claude", 479));
    assert!(s.reserve("claude", 480));
}

#[test]
fn manual_refresh_while_running_queues_one_followup() {
    let mut s = Schedule::default();
    assert!(s.reserve("claude", 0));
    s.refresh();
    s.refresh();
    s.finish("claude", 1, 300, true);
    assert!(s.reserve("claude", 1));
    assert!(!s.reserve("claude", 1));
}

#[test]
fn running_and_retry_in_follow_failures() {
    let mut s = Schedule::default();
    assert!(!s.running("claude"));
    assert!(!s.any_running());
    assert!(s.reserve("claude", 0));
    assert!(s.running("claude"));
    assert!(s.any_running());
    assert_eq!(s.retry_in("claude", 0), None);
    s.finish("claude", 10, 300, false);
    assert!(!s.running("claude"));
    assert_eq!(s.retry_in("claude", 10), Some(50));
    assert_eq!(s.retry_in("claude", 100), Some(0));
    s.retry("claude");
    assert!(s.reserve("claude", 11));
    s.finish("claude", 12, 300, true);
    assert_eq!(s.retry_in("claude", 12), None);
}

#[test]
fn retry_while_running_queues_one_followup() {
    let mut s = Schedule::default();
    assert!(s.reserve("codex", 0));
    s.retry("codex");
    s.finish("codex", 1, 300, false);
    assert!(s.reserve("codex", 1));
}
