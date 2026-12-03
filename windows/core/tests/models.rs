use ai_usage_core::{
    card_model::Tone,
    card_order::{default_order, move_visible},
    settings_model::Settings,
};

#[test]
fn refresh_and_tray_settings_preserve_legacy_defaults() {
    use ai_usage_core::settings_model::TrayMode;
    let legacy = Settings::parse(br#"{"pinnedProvider":"codex","refreshSeconds":42}"#);
    assert_eq!(legacy.refresh_seconds, 300);
    assert_eq!(legacy.tray_mode, TrayMode::Pinned);
    assert_eq!(legacy.pin.as_deref(), Some("codex"));
    assert_eq!(
        Settings::parse(br#"{"cycleIcon":true}"#).tray_mode,
        TrayMode::Cycle
    );
    let urgent = Settings::parse(br#"{"trayMode":"urgent","refreshSeconds":10,"cycleIcon":true}"#);
    assert_eq!(urgent.refresh_seconds, 10);
    assert_eq!(urgent.tray_mode, TrayMode::Urgent);
    assert_eq!(Settings::parse(urgent.to_json().as_bytes()), urgent);
}

#[test]
fn stale_account_recovery_keeps_successful_siblings() {
    use ai_usage_core::{
        card_model::{Card, Run},
        report::Report,
        store,
    };
    let (configs, _) = store::load(None);
    let config = configs.iter().find(|c| c.id == "copilot").unwrap();
    let account = |id: &str, result| {
        let mut run = Run::loading(config);
        run.id = format!("copilot:{id}");
        run.result = Some(result);
        run
    };
    let good = Ok(Report {
        plan: Some("business".into()),
        available: None,
        access: None,
        meters: vec![],
    });
    let alice = account("alice", good.clone());
    let bob = account("bob", good);
    let mut list_failure = Run::loading(config);
    list_failure.result = Some(Err("list failed".into()));
    let stale = Run::merging(&[alice.clone(), bob.clone()], vec![list_failure]);
    assert_eq!(stale.len(), 2);
    assert!(stale
        .iter()
        .all(|run| run.stale_error.as_deref() == Some("list failed")));
    let recovered = Run::merging(&stale, vec![alice, account("bob", Err("timed out".into()))]);
    assert_eq!(recovered[0].stale_error, None);
    assert_eq!(recovered[1].result, bob.result);
    assert!(Card::from_run(&recovered[1])
        .notices
        .contains(&"Stale: timed out".into()));
}

#[test]
fn hidden_cards_keep_slots_when_moving_visible_neighbors() {
    let mut order = vec![
        "claude".into(),
        "codex".into(),
        "antigravity".into(),
        "copilot".into(),
    ];
    move_visible(&mut order, "claude", 1, &["codex".into()]);
    assert_eq!(order, vec!["antigravity", "codex", "claude", "copilot"]);
    assert_eq!(
        default_order(&[
            "copilot".into(),
            "codex".into(),
            "claude".into(),
            "antigravity".into()
        ]),
        vec!["claude", "codex", "antigravity", "copilot"]
    );
}

#[test]
fn settings_recover_and_round_trip_all_ui_choices() {
    assert_eq!(Settings::parse(b"{invalid").collapsed.len(), 0);
    let settings = Settings {
        pin: Some("claude".into()),
        hidden: vec!["copilot:sample".into()],
        collapsed: vec!["codex".into()],
        order: vec!["codex".into(), "claude".into()],
        ..Default::default()
    };
    assert_eq!(Settings::parse(settings.to_json().as_bytes()), settings);
}

#[test]
fn warning_boundaries_are_exact() {
    assert_eq!(Tone::of(Some(69.0)), Tone::Green);
    assert_eq!(Tone::of(Some(70.0)), Tone::Orange);
    assert_eq!(Tone::of(Some(89.0)), Tone::Orange);
    assert_eq!(Tone::of(Some(90.0)), Tone::Red);
}

#[test]
fn grouped_providers_cannot_remain_pinned_as_a_whole() {
    use ai_usage_core::{
        card_model::{ensure_pin, Run},
        report::{Meter, Report, Window},
        store,
    };
    let (configs, _) = store::load(None);
    let c = configs.iter().find(|c| c.id == "antigravity").unwrap();
    let mut run = Run::loading(c);
    let window = Window {
        id: "s".into(),
        label: Some("Session".into()),
        used: Some(10.0),
        resets_at: None,
        duration: Some(18000),
        count: None,
    };
    run.result = Some(Ok(Report {
        plan: None,
        available: None,
        access: None,
        meters: vec![
            Meter {
                id: "Gemini".into(),
                label: "Gemini".into(),
                windows: vec![window.clone()],
            },
            Meter {
                id: "Claude".into(),
                label: "Claude".into(),
                windows: vec![window],
            },
        ],
    }));
    let mut settings = Settings {
        pin: Some("antigravity".into()),
        ..Default::default()
    };
    ensure_pin(&mut settings, &[run]);
    assert_eq!(settings.pin.as_deref(), Some("antigravity|Gemini"));
}

#[test]
fn legacy_copilot_pin_migrates_to_first_account() {
    use ai_usage_core::{
        card_model::{ensure_pin, Run},
        store,
    };
    let (configs, _) = store::load(None);
    let claude = Run::loading(&configs[0]);
    let mut copilot = Run::loading(&configs[3]);
    copilot.id = "copilot:sample".into();
    copilot.account = Some("sample".into());
    let mut settings = Settings {
        pin: Some("copilot".into()),
        ..Default::default()
    };
    ensure_pin(&mut settings, &[claude, copilot]);
    assert_eq!(settings.pin.as_deref(), Some("copilot:sample"));
}
