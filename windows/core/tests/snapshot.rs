use ai_usage_core::{
    card_model::Run,
    report::{Count, Meter, Report, Window},
    snapshot::{cli_json, snapshot_path, write_snapshot, UsageSnapshot, MISSING_MESSAGE},
};
use serde_json::Value;

fn make_run(id: &str, name: &str, result: Option<Result<Report, String>>) -> Run {
    Run {
        id: id.into(),
        config_id: id.into(),
        name: name.into(),
        label: id.chars().take(3).collect::<String>().to_uppercase(),
        color: [140, 140, 140],
        account: None,
        stale_error: None,
        result,
    }
}

fn single_meter_report(windows: Vec<Window>) -> Option<Result<Report, String>> {
    Some(Ok(Report {
        plan: None,
        available: None,
        access: None,
        meters: vec![Meter {
            id: "plan".into(),
            label: "Plan".into(),
            windows,
        }],
    }))
}

fn win(id: &str, label: Option<&str>, used: Option<f64>, resets_at: Option<i64>) -> Window {
    Window {
        id: id.into(),
        label: label.map(str::to_string),
        used,
        resets_at,
        duration: None,
        count: None,
    }
}

#[test]
fn snapshot_sorts_ok_loading_error_and_tightest_window() {
    let now = 1_700_000_000;
    let r1 = 1_700_003_600;
    let r2 = 1_700_010_800;

    let tight = make_run(
        "a",
        "Alpha",
        single_meter_report(vec![
            win("session", Some("Session"), Some(30.0), Some(r1)),
            win("weekly", Some("Weekly"), Some(80.0), Some(r2)),
        ]),
    );
    let over = make_run(
        "b",
        "Beta",
        single_meter_report(vec![win("session", Some("Session"), Some(120.0), Some(r1))]),
    );
    let high = make_run(
        "c",
        "Gamma",
        single_meter_report(vec![win("session", Some("Session"), Some(30.0), Some(r1))]),
    );
    let no_pct = make_run(
        "d",
        "Delta",
        single_meter_report(vec![win("session", Some("Session"), None, Some(r1))]),
    );
    let loading = make_run("e", "Epsilon", None);
    let failed = make_run("f", "Zeta", Some(Err("not logged in".into())));

    let snap = UsageSnapshot::from_runs(&[failed, loading, no_pct, tight, over, high], now, 30);
    let ids: Vec<&str> = snap.providers.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["c", "a", "b", "d", "e", "f"]);

    let alpha = snap.providers.iter().find(|p| p.id == "a").unwrap();
    assert_eq!(alpha.status, "ok");
    assert_eq!(alpha.remaining_percent, Some(20.0));
    assert_eq!(alpha.resets_at, Some(r2));
    assert_eq!(alpha.windows.len(), 2);

    let beta = snap.providers.iter().find(|p| p.id == "b").unwrap();
    assert_eq!(beta.remaining_percent, Some(0.0));

    let delta = snap.providers.iter().find(|p| p.id == "d").unwrap();
    assert_eq!(delta.status, "ok");
    assert_eq!(delta.remaining_percent, None);

    let eps = snap.providers.iter().find(|p| p.id == "e").unwrap();
    assert_eq!(eps.status, "loading");
    assert_eq!(eps.remaining_percent, None);

    let zeta = snap.providers.iter().find(|p| p.id == "f").unwrap();
    assert_eq!(zeta.status, "error");
    assert_eq!(zeta.message.as_deref(), Some("not logged in"));
    assert_eq!(zeta.remaining_percent, None);
}

#[test]
fn snapshot_round_trips_json_and_tracks_age_and_stale() {
    let now = 1_700_000_000;
    let r1 = 1_700_003_600;
    let run = make_run(
        "c",
        "Gamma",
        single_meter_report(vec![win("session", Some("Session"), Some(30.0), Some(r1))]),
    );
    let snap = UsageSnapshot::from_runs(&[run], now, 30);
    let encoded = snap.encode();
    let decoded = UsageSnapshot::decode(&encoded).unwrap();
    assert_eq!(decoded, snap);

    let stale_view = snap.view(now + 100);
    assert_eq!(stale_view["stale"], Value::Bool(true));
    assert_eq!(stale_view["ageSeconds"], serde_json::json!(100));

    let fresh_view = snap.view(now + 60);
    assert_eq!(fresh_view["stale"], Value::Bool(false));
    assert_eq!(fresh_view["ageSeconds"], serde_json::json!(60));
}

#[test]
fn snapshot_preserves_stale_error_message_and_numbers() {
    let now = 1_700_000_000;
    let stale_run = make_run(
        "stale",
        "Stale",
        single_meter_report(vec![win(
            "session",
            Some("Session"),
            Some(30.0),
            Some(now + 3600),
        )]),
    );
    let snap = UsageSnapshot::from_runs_with_stale(
        &[stale_run],
        |r| (r.id == "stale").then_some("timed out"),
        now,
        30,
    );
    let p = &snap.providers[0];
    assert_eq!(p.status, "ok");
    assert_eq!(p.remaining_percent, Some(70.0));
    assert_eq!(p.message.as_deref(), Some("Stale: timed out"));
}

#[test]
fn snapshot_window_metadata_count_duration_and_elapsed_percent() {
    let now = 1_700_000_000;
    let meta_run = make_run(
        "meta",
        "Meta",
        single_meter_report(vec![Window {
            id: "session".into(),
            label: Some("Session".into()),
            used: Some(40.0),
            resets_at: Some(now + 9000),
            duration: Some(18000),
            count: Some(Count {
                used: 40.0,
                limit: 100.0,
                unit: Some("credits".into()),
            }),
        }]),
    );
    let snap = UsageSnapshot::from_runs(&[meta_run], now, 30);
    let decoded = UsageSnapshot::decode(&snap.encode()).unwrap();
    assert_eq!(decoded, snap);

    let view = snap.view(now);
    let win_val = &view["providers"][0]["windows"][0];
    assert_eq!(win_val["durationSeconds"], serde_json::json!(18000));
    assert_eq!(win_val["elapsedPercent"], serde_json::json!(50.0));
    assert_eq!(win_val["count"]["used"], serde_json::json!(40.0));
    assert_eq!(win_val["count"]["limit"], serde_json::json!(100.0));
    assert_eq!(win_val["count"]["unit"], serde_json::json!("credits"));

    let later = snap.view(now + 4500);
    assert_eq!(
        later["providers"][0]["windows"][0]["elapsedPercent"],
        serde_json::json!(75.0)
    );

    let no_dur_run = make_run(
        "nodur",
        "NoDur",
        single_meter_report(vec![win("session", Some("Session"), Some(10.0), None)]),
    );
    let no_dur_view = UsageSnapshot::from_runs(&[no_dur_run], now, 30).view(now);
    let no_dur_win = &no_dur_view["providers"][0]["windows"][0];
    assert!(no_dur_win.get("durationSeconds").is_none());
    assert!(no_dur_win.get("elapsedPercent").is_none());
}

#[test]
fn snapshot_file_atomic_write_overwrite_and_demo_isolation() {
    let dir = std::env::temp_dir().join(format!("ai-usage-snap-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let target = dir.join("nested").join("usage.json");

    let first = br#"{"v":1}"#;
    let second = br#"{"v":2,"more":true}"#;
    write_snapshot(&target, first).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), first);

    write_snapshot(&target, second).unwrap();
    assert_eq!(std::fs::read(&target).unwrap(), second);

    let _ = std::fs::remove_dir_all(&dir);

    assert_ne!(snapshot_path(false), snapshot_path(true));
    assert!(snapshot_path(false).ends_with("usage.json"));
    assert!(snapshot_path(true).ends_with("usage.json"));
}

#[test]
fn cli_json_handles_success_missing_and_corrupt_snapshot() {
    let now = 1_700_000_000;
    let run = make_run(
        "c",
        "Gamma",
        single_meter_report(vec![win("session", Some("Session"), Some(30.0), None)]),
    );
    let bytes = UsageSnapshot::from_runs(&[run], now, 30).encode();

    let (ok_out, ok_code) = cli_json(|| Ok(bytes.clone()), now);
    assert_eq!(ok_code, 0);
    let ok_val: Value = serde_json::from_str(&ok_out).unwrap();
    assert!(ok_val["providers"].is_array());

    let (miss_out, miss_code) = cli_json(
        || Err(std::io::Error::from(std::io::ErrorKind::NotFound)),
        now,
    );
    assert_eq!(miss_code, 1);
    let miss_val: Value = serde_json::from_str(&miss_out).unwrap();
    assert_eq!(miss_val["error"], Value::String(MISSING_MESSAGE.into()));

    let (bad_out, bad_code) = cli_json(|| Ok(b"{".to_vec()), now);
    assert_eq!(bad_code, 1);
    let bad_val: Value = serde_json::from_str(&bad_out).unwrap();
    assert!(bad_val["error"].is_string());
}
