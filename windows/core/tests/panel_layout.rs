use ai_usage_core::{
    card_model::{Card, Run},
    panel_layout::{layout, position, Action, Rect},
    settings_model::Settings,
    store,
};

#[test]
fn flyout_is_clamped_on_negative_coordinate_monitors() {
    let work = Rect {
        x: -1920.0,
        y: -400.0,
        w: 1920.0,
        h: 1080.0,
    };
    let p = position(
        Rect {
            x: -12.0,
            y: 660.0,
            w: 20.0,
            h: 20.0,
        },
        work,
        450.0,
        1000.0,
    );
    assert!(p.x >= work.x && p.y >= work.y);
    assert!(p.x + p.w <= work.x + work.w && p.y + p.h <= work.y + work.h);
}

#[test]
fn collapse_keeps_message_and_has_explicit_hit_target() {
    let (providers, _) = store::load(None);
    let run = Run::loading(&providers[0]);
    let card = Card::from_run(&run);
    let settings = Settings {
        collapsed: vec![run.id.clone()],
        ..Default::default()
    };
    let l = layout(
        &[card],
        &settings,
        &[],
        &Default::default(),
        "3:21 PM",
        "0.1.0",
        false,
        false,
        700.0,
        |s, size| s.len() as f32 * size * 0.55,
        |_| "reset".into(),
    );
    assert!(l
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::Collapse(_))));
    assert!(l.texts.iter().any(|t| t.text == "Loading…"));
    assert!(l.rings.is_empty());
}

fn status_layout(
    run: &Run,
    status: &ai_usage_core::panel_layout::Status,
) -> ai_usage_core::panel_layout::Layout {
    layout(
        &[Card::from_run(run)],
        &Settings::default(),
        &[],
        status,
        "3:21 PM",
        "0.1.0",
        false,
        false,
        700.0,
        |s, size| s.len() as f32 * size * 0.55,
        |_| "reset".into(),
    )
}

#[test]
fn busy_provider_shows_spinner_and_refreshing_footer_without_hit() {
    let (providers, _) = store::load(None);
    let run = Run::loading(&providers[0]);
    let mut status = ai_usage_core::panel_layout::Status::default();
    let idle = status_layout(&run, &status);
    assert!(idle.spinners.is_empty());
    assert!(idle
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::Refresh)));
    status.busy.insert(run.config_id.clone());
    let busy = status_layout(&run, &status);
    assert_eq!(busy.spinners.len(), 1);
    assert!(busy.texts.iter().any(|t| t.text == "Refreshing…"));
    assert!(!busy
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::Refresh)));
    assert!(!busy.texts.iter().any(|t| t.text == "Refresh Now"));
}

#[test]
fn retry_is_available_on_idle_cards_and_backoff_shows_only_when_failed() {
    let (providers, _) = store::load(None);
    let mut run = Run::loading(&providers[0]);
    let mut status = ai_usage_core::panel_layout::Status::default();
    status.retry_in.insert(run.config_id.clone(), 240);
    let loading = status_layout(&run, &status);
    assert!(loading
        .hits
        .iter()
        .any(|h| matches!(&h.action, Action::Retry(id) if *id == run.config_id)));
    assert!(!loading
        .texts
        .iter()
        .any(|t| t.text.starts_with("Retrying in")));

    run.result = Some(Err("claude timed out".into()));
    let failed = status_layout(&run, &status);
    assert!(failed
        .hits
        .iter()
        .any(|h| matches!(&h.action, Action::Retry(id) if *id == run.config_id)));
    assert!(failed.texts.iter().any(|t| t.text == "Retrying in 4m"));

    status.busy.insert(run.config_id.clone());
    let retrying = status_layout(&run, &status);
    assert!(!retrying
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::Retry(_))));
    assert!(!retrying
        .texts
        .iter()
        .any(|t| t.text.starts_with("Retrying in")));
}

#[test]
fn updated_text_index_points_at_updated_line_and_rings_have_keys() {
    let (providers, _) = store::load(None);
    let run = Run::loading(&providers[0]);
    let l = status_layout(&run, &Default::default());
    let i = l.updated.expect("updated index");
    assert_eq!(l.texts[i].text, "Updated 3:21 PM");
    assert!(l.rings.iter().all(|r| !r.key.is_empty()));
}

#[test]
fn due_retry_says_soon() {
    let (providers, _) = store::load(None);
    let mut run = Run::loading(&providers[0]);
    run.result = Some(Err("x".into()));
    let mut status = ai_usage_core::panel_layout::Status::default();
    status.retry_in.insert(run.config_id.clone(), 0);
    let l = status_layout(&run, &status);
    assert!(l.texts.iter().any(|t| t.text == "Retrying soon"));
}

#[test]
fn separate_count_and_reset_lines_with_percent_only_pills_and_pacing_tick() {
    use ai_usage_core::{
        panel_layout::{IconKind, Ink, Status},
        relative_time,
        report::{Count, Meter, Report, Window},
    };
    let (providers, _) = store::load(None);
    let mut run = Run::loading(&providers[0]);
    let now = relative_time::now();
    run.result = Some(Ok(Report {
        plan: Some("pro".into()),
        available: None,
        access: None,
        meters: vec![Meter {
            id: "premium_interactions".into(),
            label: "Premium Interactions".into(),
            windows: vec![Window {
                id: "current".into(),
                label: Some("Session".into()),
                used: Some(63.0),
                resets_at: Some(now + 9000),
                duration: Some(18000),
                count: Some(Count {
                    used: 6280.0,
                    limit: 10000.0,
                    unit: Some("credits".into()),
                }),
            }],
        }],
    }));
    let mut status = Status::default();
    status.stale.insert(run.id.clone(), "timed out".into());
    status.next_refresh_in = Some(272);
    let l = status_layout(&run, &status);

    // Percent-only pill
    assert_eq!(l.pills.len(), 1);
    assert_eq!(l.pills[0].text, "63%");

    // Count, reset date, and time left on separate lines
    assert!(l.texts.iter().any(|t| t.text == "6280/10000 credits"));
    assert!(l.texts.iter().any(|t| t.text == "reset"));
    assert!(l.texts.iter().any(|t| t.text.starts_with("in ")));
    assert!(!l.texts.iter().any(|t| t.text.contains(" · in ")));

    // Pacing tick on ring (~0.5 elapsed)
    assert_eq!(l.rings.len(), 1);
    let elapsed = l.rings[0].elapsed.expect("ring elapsed");
    assert!(elapsed > 0.45 && elapsed < 0.55);

    // Pin/Hide/Retry icon buttons
    assert!(l.icons.iter().any(|i| matches!(i.kind, IconKind::Pin(_))));
    assert!(l.icons.iter().any(|i| matches!(i.kind, IconKind::Hide)));
    assert!(l.icons.iter().any(|i| matches!(i.kind, IconKind::Retry)));

    // Stale notice in warning ink
    assert!(l
        .texts
        .iter()
        .any(|t| t.text == "Stale: timed out" && matches!(t.ink, Ink::Warning)));

    // Open-panel refresh countdown
    let idx = l.updated.expect("updated index");
    assert_eq!(l.texts[idx].text, "Updated 3:21 PM · Next 4:32");
}

#[test]
fn inline_sections_expand_providers_and_hidden_cards_in_place() {
    use ai_usage_core::panel_layout::{Status, HIDDEN_SECTION, PROVIDERS_SECTION};
    let (providers, _) = store::load(None);
    let run = Run::loading(&providers[0]);
    let status = Status {
        providers: vec![
            ("claude".into(), "Claude".into(), true),
            ("codex".into(), "Codex".into(), false),
        ],
        hidden_names: vec![("claude".into(), "Claude".into())],
        expanded_sections: [PROVIDERS_SECTION.into(), HIDDEN_SECTION.into()]
            .into_iter()
            .collect(),
        ..Default::default()
    };

    let settings = Settings {
        hidden: vec!["claude".into()],
        ..Default::default()
    };
    let l = layout(
        &[Card::from_run(&run)],
        &settings,
        &[],
        &status,
        "3:21 PM",
        "0.1.0",
        false,
        false,
        700.0,
        |s, size| s.len() as f32 * size * 0.55,
        |_| "reset".into(),
    );
    assert!(l
        .hits
        .iter()
        .any(|h| matches!(&h.action, Action::ToggleProvider(id) if id == "claude")));
    assert!(l
        .hits
        .iter()
        .any(|h| matches!(&h.action, Action::ToggleProvider(id) if id == "codex")));
    assert!(l
        .hits
        .iter()
        .any(|h| matches!(&h.action, Action::ShowCard(id) if id == "claude")));
}

#[test]
fn inline_interval_section_and_tray_mode_rows_emit_actions() {
    use ai_usage_core::{
        panel_layout::{Status, INTERVAL_SECTION},
        settings_model::TrayMode,
    };
    let (providers, _) = store::load(None);
    let run = Run::loading(&providers[0]);
    let status = Status {
        expanded_sections: [INTERVAL_SECTION.into()].into_iter().collect(),
        ..Default::default()
    };
    let settings = Settings {
        refresh_seconds: 30,
        tray_mode: TrayMode::Cycle,
        ..Default::default()
    };
    let l = layout(
        &[Card::from_run(&run)],
        &settings,
        &[],
        &status,
        "3:21 PM",
        "0.1.0",
        false,
        false,
        700.0,
        |s, size| s.len() as f32 * size * 0.55,
        |_| "reset".into(),
    );
    assert!(l.texts.iter().any(|t| t.text == "Refresh Every 30 s"));
    assert!(l
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::Interval(10))));
    assert!(l
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::Interval(300))));
    assert!(l.hits.iter().any(|h| matches!(h.action, Action::CycleIcon)));
    assert!(l
        .hits
        .iter()
        .any(|h| matches!(h.action, Action::MostUrgent)));
    assert!(l.texts.iter().any(|t| t.text == "✓ Cycle Tray Icon"));
}
