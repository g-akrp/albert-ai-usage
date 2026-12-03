use ai_usage_core::{
    card_model::{Run, Tone},
    pixel_icon::{
        apply_opacity, blend, cycle_candidates, cycle_pin, effective_pin, icon_spec,
        most_urgent_pin, render, select_pin, IconSpec, CYCLE_SECONDS,
    },
    report::{Meter, Report, Window},
    settings_model::TrayMode,
};

fn make_run(id: &str, name: &str, label: &str, result: Option<Result<Report, String>>) -> Run {
    Run {
        id: id.into(),
        config_id: id.into(),
        name: name.into(),
        label: label.into(),
        color: [0, 130, 0],
        account: None,
        stale_error: None,
        result,
    }
}

fn ok_run(id: &str, percents: &[(&str, f64)]) -> Run {
    let meters = percents
        .iter()
        .map(|(label, pct)| Meter {
            id: (*label).into(),
            label: (*label).into(),
            windows: vec![Window {
                id: "w".into(),
                label: Some("Weekly".into()),
                used: Some(*pct),
                resets_at: None,
                duration: None,
                count: None,
            }],
        })
        .collect();
    make_run(
        id,
        id,
        &id.chars().take(3).collect::<String>().to_uppercase(),
        Some(Ok(Report {
            plan: None,
            available: None,
            access: None,
            meters,
        })),
    )
}

#[test]
fn longest_tray_value_fits_small_and_hidpi_icons() {
    for size in [16, 20, 24, 32, 48] {
        let pixels = render("CLD", "100%", [217, 119, 87], [255, 59, 48], size);
        assert_eq!(pixels.len(), size * size * 4);
        assert!(pixels.chunks(4).any(|p| p[3] > 0));
        assert!(pixels[..size * 4].chunks_exact(4).any(|p| p[3] > 0));
    }
}

#[test]
fn cycle_candidates_respect_order_and_exclude_hidden() {
    let runs = vec![
        make_run("claude", "Claude", "CLD", None),
        make_run("codex", "Codex", "CDX", None),
        make_run("copilot", "Copilot", "GHC", None),
    ];
    let order = vec!["copilot".into(), "claude".into(), "codex".into()];
    let hidden = vec!["claude".into()];
    let candidates = cycle_candidates(&runs, &order, &hidden);
    let ids: Vec<&str> = candidates.iter().map(|r| r.id.as_str()).collect();
    assert_eq!(ids, vec!["copilot", "codex"]);

    assert_eq!(cycle_pin(0, &candidates).as_deref(), Some("copilot"));
    assert_eq!(cycle_pin(1, &candidates).as_deref(), Some("codex"));
    assert_eq!(cycle_pin(2, &candidates).as_deref(), Some("copilot"));

    let all_hidden = vec!["claude".into(), "codex".into(), "copilot".into()];
    let empty = cycle_candidates(&runs, &[], &all_hidden);
    assert!(empty.is_empty());
    assert_eq!(cycle_pin(0, &empty), None);
    assert_eq!(CYCLE_SECONDS, 3);
}

#[test]
fn most_urgent_picks_highest_percent_and_worst_group_meter() {
    let runs = vec![
        ok_run("claude", &[("Plan", 40.0)]),
        ok_run("codex", &[("Plan", 85.0)]),
        ok_run("copilot", &[("Plan", 20.0)]),
    ];
    assert_eq!(most_urgent_pin(&runs, &[], &[]).as_deref(), Some("codex"));

    let grouped = vec![
        ok_run("antigravity", &[("Gemini", 10.0), ("Claude/GPT", 92.0)]),
        ok_run("claude", &[("Plan", 50.0)]),
    ];
    assert_eq!(
        most_urgent_pin(&grouped, &[], &[]).as_deref(),
        Some("antigravity|Claude/GPT")
    );

    let hidden_urgent = vec![
        ok_run("claude", &[("Plan", 40.0)]),
        ok_run("codex", &[("Plan", 95.0)]),
    ];
    assert_eq!(
        most_urgent_pin(&hidden_urgent, &[], &["codex".into()]).as_deref(),
        Some("claude")
    );
}

#[test]
fn most_urgent_tie_breaks_by_order_and_falls_back_when_no_percent() {
    let tied = vec![
        ok_run("claude", &[("Plan", 70.0)]),
        ok_run("codex", &[("Plan", 70.0)]),
    ];
    let order = vec!["codex".into(), "claude".into()];
    assert_eq!(
        most_urgent_pin(&tied, &order, &[]).as_deref(),
        Some("codex")
    );

    let no_pct = vec![
        make_run("claude", "Claude", "CLD", None),
        make_run("codex", "Codex", "CDX", Some(Err("timeout".into()))),
    ];
    assert_eq!(most_urgent_pin(&no_pct, &[], &[]).as_deref(), Some("codex"));

    let loading_only = vec![make_run("claude", "Claude", "CLD", None)];
    assert_eq!(
        most_urgent_pin(&loading_only, &[], &[]).as_deref(),
        Some("claude")
    );

    assert_eq!(
        most_urgent_pin(&loading_only, &[], &["claude".into()]),
        None
    );
}

#[test]
fn select_pin_handles_pinned_cycle_and_urgent_modes() {
    let runs = vec![
        ok_run("claude", &[("Plan", 40.0)]),
        ok_run("codex", &[("Plan", 85.0)]),
    ];
    assert_eq!(
        select_pin(TrayMode::Pinned, &runs, Some("claude"), &[], &[], 1).as_deref(),
        Some("claude")
    );
    assert_eq!(
        select_pin(TrayMode::Cycle, &runs, Some("claude"), &[], &[], 1).as_deref(),
        Some("codex")
    );
    assert_eq!(
        select_pin(TrayMode::Urgent, &runs, Some("claude"), &[], &[], 0).as_deref(),
        Some("codex")
    );
    assert_eq!(
        effective_pin(Some("removed"), &runs).as_deref(),
        Some("claude")
    );
}

#[test]
fn icon_spec_handles_meter_pin_error_loading_and_placeholder() {
    let agy = ok_run("antigravity", &[("Gemini", 10.0), ("Claude/GPT", 92.0)]);
    let err = make_run("codex", "Codex", "CDX", Some(Err("timed out".into())));
    let loading = make_run("claude", "Claude", "CLD", None);
    let runs = vec![agy, err, loading];

    let meter_spec = icon_spec(&runs, Some("antigravity|Claude/GPT"));
    assert_eq!(meter_spec.top, "CLA");
    assert_eq!(meter_spec.bottom, "92%");
    assert_eq!(meter_spec.bottom_color, Tone::Red.rgb());
    assert!(meter_spec.tooltip.contains("92%"));

    let err_spec = icon_spec(&runs, Some("codex"));
    assert_eq!(err_spec.top, "CDX");
    assert_eq!(err_spec.bottom, "ERR");
    assert_eq!(err_spec.bottom_color, Tone::Red.rgb());
    assert!(err_spec.tooltip.contains("timed out"));

    let load_spec = icon_spec(&runs, Some("claude"));
    assert_eq!(load_spec.top, "CLD");
    assert_eq!(load_spec.bottom, "--");
    assert_eq!(load_spec.bottom_color, Tone::Secondary.rgb());

    let placeholder = icon_spec(&[], None);
    assert_eq!(
        placeholder,
        IconSpec {
            top: "AI".into(),
            bottom: "--".into(),
            top_color: Tone::Secondary.rgb(),
            bottom_color: Tone::Secondary.rgb(),
            tooltip: "AI Usage: all providers are off".into(),
        }
    );
}

#[test]
fn blend_endpoints_and_apply_opacity() {
    let a = render("CLD", "10%", [217, 119, 87], Tone::Green.rgb(), 16);
    let b = render("CDX", "95%", [16, 163, 127], Tone::Red.rgb(), 16);

    assert_eq!(blend(&a, &b, 0.0), a);
    assert_eq!(blend(&a, &b, -0.5), a);
    assert_eq!(blend(&a, &b, 1.0), b);
    assert_eq!(blend(&a, &b, 1.5), b);

    let mid = blend(&a, &b, 0.5);
    assert_eq!(mid.len(), a.len());
    assert_ne!(mid, a);
    assert_ne!(mid, b);

    let mut dimmed = a.clone();
    apply_opacity(&mut dimmed, 0.5);
    assert_ne!(dimmed, a);
    assert!(dimmed
        .chunks_exact(4)
        .filter(|p| p[3] > 0)
        .all(|p| p[3] <= 128));
}
