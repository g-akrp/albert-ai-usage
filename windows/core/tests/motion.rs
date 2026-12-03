use ai_usage_core::motion::{ease_out_cubic, Motion, OPEN_MS, RING_MS, UPDATED_MS};

#[test]
fn easing_starts_at_zero_ends_at_one_and_decelerates() {
    assert_eq!(ease_out_cubic(0.0), 0.0);
    assert_eq!(ease_out_cubic(1.0), 1.0);
    assert_eq!(ease_out_cubic(-1.0), 0.0);
    assert_eq!(ease_out_cubic(2.0), 1.0);
    assert!(ease_out_cubic(0.5) > 0.5);
}

#[test]
fn open_progress_runs_for_open_duration() {
    let mut m = Motion::new(false);
    assert_eq!(m.open_progress(0.0), 1.0);
    m.open(1000.0);
    assert_eq!(m.open_progress(1000.0), 0.0);
    assert!(m.open_progress(1000.0 + OPEN_MS / 2.0) > 0.5);
    assert_eq!(m.open_progress(1000.0 + OPEN_MS), 1.0);
    assert!(m.active(1000.0 + OPEN_MS / 2.0));
    assert!(!m.active(1000.0 + OPEN_MS));
}

#[test]
fn first_ring_sweeps_from_zero_and_unchanged_ring_does_not_move() {
    let mut m = Motion::new(false);
    m.rings(&[("claude#0#0".into(), Some(40.0))], 0.0);
    assert_eq!(m.ring_value("claude#0#0", 0.0, Some(40.0)), Some(0.0));
    let mid = m
        .ring_value("claude#0#0", RING_MS / 2.0, Some(40.0))
        .unwrap();
    assert!(mid > 20.0 && mid < 40.0);
    assert_eq!(m.ring_value("claude#0#0", RING_MS, Some(40.0)), Some(40.0));
    m.rings(&[("claude#0#0".into(), Some(40.0))], 5000.0);
    assert_eq!(m.ring_value("claude#0#0", 5000.0, Some(40.0)), Some(40.0));
    assert!(!m.active(5000.0));
}

#[test]
fn changed_ring_sweeps_from_last_shown_value() {
    let mut m = Motion::new(false);
    m.rings(&[("codex#0#0".into(), Some(40.0))], 0.0);
    m.rings(&[("codex#0#0".into(), Some(70.0))], 10_000.0);
    assert_eq!(m.ring_value("codex#0#0", 10_000.0, Some(70.0)), Some(40.0));
    assert_eq!(
        m.ring_value("codex#0#0", 10_000.0 + RING_MS, Some(70.0)),
        Some(70.0)
    );
}

#[test]
fn ring_change_mid_sweep_continues_from_current_value() {
    let mut m = Motion::new(false);
    m.rings(&[("a".into(), Some(100.0))], 0.0);
    let now = RING_MS / 2.0;
    let current = m.ring_value("a", now, Some(100.0)).unwrap();
    m.rings(&[("a".into(), Some(10.0))], now);
    assert_eq!(m.ring_value("a", now, Some(10.0)), Some(current));
}

#[test]
fn ring_without_percent_is_not_animated() {
    let mut m = Motion::new(false);
    m.rings(&[("a".into(), None)], 0.0);
    assert_eq!(m.ring_value("a", 0.0, None), None);
    assert!(!m.active(0.0));
}

#[test]
fn updated_glow_fades_from_one_to_zero() {
    let mut m = Motion::new(false);
    assert_eq!(m.updated_glow(0.0), 0.0);
    m.flash_updated(0.0);
    assert_eq!(m.updated_glow(0.0), 1.0);
    assert!(m.updated_glow(UPDATED_MS / 2.0) > 0.0);
    assert_eq!(m.updated_glow(UPDATED_MS), 0.0);
}

#[test]
fn reduced_motion_has_no_animation() {
    let mut m = Motion::new(true);
    m.open(0.0);
    m.rings(&[("a".into(), Some(55.0))], 0.0);
    m.flash_updated(0.0);
    assert_eq!(m.open_progress(0.0), 1.0);
    assert_eq!(m.ring_value("a", 0.0, Some(55.0)), Some(55.0));
    assert_eq!(m.updated_glow(0.0), 0.0);
    assert_eq!(m.chevron_turn("claude", 0.0, true), 0.0);
    assert_eq!(m.card_offset("claude", 0.0, 100.0), 0.0);
    assert_eq!(m.percent_text("claude#0#0", 0.0, "55%"), "55%");
    assert!(!m.active(0.0));
}

#[test]
fn chevron_turn_animates_only_when_collapsed_state_changes() {
    let mut m = Motion::new(false);
    m.chevrons(&[("claude".into(), false)], 0.0);
    assert_eq!(m.chevron_turn("claude", 0.0, false), 1.0);
    assert!(!m.active(0.0));

    m.chevrons(&[("claude".into(), true)], 1000.0);
    assert_eq!(m.chevron_turn("claude", 1000.0, true), 1.0);
    let mid = m.chevron_turn("claude", 1110.0, true);
    assert!(mid > 0.0 && mid < 1.0);
    assert!(m.active(1110.0));
    assert_eq!(m.chevron_turn("claude", 1220.0, true), 0.0);
    assert!(!m.active(1220.0));
}

#[test]
fn card_reflow_animates_vertical_position_changes() {
    let mut m = Motion::new(false);
    m.cards(&[("claude".into(), 12.0)], 0.0);
    assert_eq!(m.card_offset("claude", 0.0, 12.0), 0.0);
    assert!(!m.active(0.0));

    m.cards(&[("claude".into(), 112.0)], 1000.0);
    assert!((m.card_offset("claude", 1000.0, 112.0) - (-100.0)).abs() < 0.01);
    let mid = m.card_offset("claude", 1110.0, 112.0);
    assert!(mid < 0.0 && mid > -50.0);
    assert!(m.active(1110.0));
    assert_eq!(m.card_offset("claude", 1220.0, 112.0), 0.0);
    assert!(!m.active(1220.0));
}

#[test]
fn percent_text_counts_between_percentages_and_passes_non_percent_through() {
    let mut m = Motion::new(false);
    m.rings(&[("claude#0#0".into(), Some(40.0))], 0.0);
    assert_eq!(m.percent_text("claude#0#0", 0.0, "40%"), "0%");
    let mid = m.percent_text("claude#0#0", RING_MS / 2.0, "40%");
    assert_ne!(mid, "0%");
    assert_ne!(mid, "40%");
    assert!(mid.ends_with('%'));
    assert_eq!(m.percent_text("claude#0#0", RING_MS, "40%"), "40%");
    assert_eq!(m.percent_text("claude#0#0", 0.0, "--"), "--");
}

#[test]
fn repeated_targets_do_not_extend_other_motion_during_resize() {
    let mut m = Motion::new(false);
    m.cards(&[("a".into(), 0.0)], 0.0);
    m.chevrons(&[("a".into(), false)], 0.0);
    m.cards(&[("a".into(), 100.0)], 10.0);
    m.chevrons(&[("a".into(), true)], 10.0);
    m.rings(&[("a".into(), Some(50.0))], 10.0);
    m.cards(&[("a".into(), 100.0)], 100.0);
    m.chevrons(&[("a".into(), true)], 100.0);
    m.rings(&[("a".into(), Some(50.0))], 100.0);
    assert_eq!(m.card_offset("a", 230.0, 100.0), 0.0);
    assert_eq!(m.chevron_turn("a", 230.0, true), 0.0);
    assert!(!m.active(10.0 + RING_MS));
}

#[test]
fn disabling_animation_mid_flight_snaps_and_stops_other_motion() {
    let mut m = Motion::new(false);
    m.open(0.0);
    m.rings(&[("a".into(), Some(50.0))], 0.0);
    m.flash_updated(0.0);
    m.set_reduced(true);
    assert_eq!(m.open_progress(50.0), 1.0);
    assert_eq!(m.ring_value("a", 50.0, Some(50.0)), Some(50.0));
    assert_eq!(m.updated_glow(50.0), 0.0);
    assert!(!m.active(50.0));
}
