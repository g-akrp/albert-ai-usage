use crate::{card_model::Run, relative_time, report::Meter};
use serde_json::{json, Map, Value};
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

pub const MISSING_MESSAGE: &str = "AIUsage app is not running or has no snapshot yet";

static TEMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug, PartialEq)]
pub struct UsageCount {
    pub used: f64,
    pub limit: f64,
    pub unit: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UsageWindow {
    pub id: String,
    pub label: Option<String>,
    pub remaining_percent: Option<f64>,
    pub resets_at: Option<i64>,
    pub duration_seconds: Option<i64>,
    pub count: Option<UsageCount>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UsageProvider {
    pub id: String,
    pub name: String,
    pub status: String,
    pub message: Option<String>,
    pub remaining_percent: Option<f64>,
    pub resets_at: Option<i64>,
    pub windows: Vec<UsageWindow>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct UsageSnapshot {
    pub generated_at: i64,
    pub interval_seconds: u64,
    pub providers: Vec<UsageProvider>,
}

/// Formats UTC epoch seconds as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn format_iso8601(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let secs = epoch.rem_euclid(86_400);
    let hour = secs / 3600;
    let minute = (secs % 3600) / 60;
    let second = secs % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = y + i64::from(month <= 2);

    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

pub fn elapsed_fraction(
    resets_at: Option<i64>,
    duration_seconds: Option<i64>,
    now: i64,
) -> Option<f64> {
    let resets_at = resets_at?;
    let duration = duration_seconds.filter(|&d| d > 0)?;
    let remaining = (resets_at - now) as f64;
    Some((1.0 - remaining / duration as f64).clamp(0.0, 1.0))
}

fn is_flat(meter: &Meter) -> bool {
    meter.windows.len() == 1 && meter.windows[0].label.is_none()
}

fn status_rank(status: &str) -> u8 {
    match status {
        "ok" => 0,
        "loading" => 1,
        _ => 2,
    }
}

fn provider_from_run(run: &Run, stale_error: Option<&str>) -> UsageProvider {
    match &run.result {
        None => UsageProvider {
            id: run.id.clone(),
            name: run.name.clone(),
            status: "loading".into(),
            message: None,
            remaining_percent: None,
            resets_at: None,
            windows: Vec::new(),
        },
        Some(Err(err)) => UsageProvider {
            id: run.id.clone(),
            name: run.name.clone(),
            status: "error".into(),
            message: Some(err.clone()),
            remaining_percent: None,
            resets_at: None,
            windows: Vec::new(),
        },
        Some(Ok(report)) => {
            let multi_meter = report.meters.len() > 1;
            let mut windows = Vec::new();
            for meter in &report.meters {
                let flat = is_flat(meter);
                for w in &meter.windows {
                    windows.push(UsageWindow {
                        id: if flat && multi_meter {
                            meter.id.clone()
                        } else {
                            w.id.clone()
                        },
                        label: w
                            .label
                            .clone()
                            .or_else(|| flat.then(|| meter.label.clone())),
                        remaining_percent: w.used.map(|u| (100.0 - u).max(0.0)),
                        resets_at: w.resets_at,
                        duration_seconds: w.duration,
                        count: w.count.as_ref().map(|c| UsageCount {
                            used: c.used,
                            limit: c.limit,
                            unit: c.unit.clone(),
                        }),
                    });
                }
            }
            let tightest = windows
                .iter()
                .filter_map(|w| w.remaining_percent.map(|p| (w, p)))
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(w, _)| w);
            UsageProvider {
                id: run.id.clone(),
                name: run.name.clone(),
                status: "ok".into(),
                message: stale_error.map(|e| format!("Stale: {e}")),
                remaining_percent: tightest.and_then(|w| w.remaining_percent),
                resets_at: tightest.and_then(|w| w.resets_at),
                windows,
            }
        }
    }
}

impl UsageSnapshot {
    pub fn from_runs(runs: &[Run], now: i64, interval_seconds: u64) -> Self {
        Self::from_runs_with_stale(runs, |_| None, now, interval_seconds)
    }

    pub fn from_runs_with_stale<'a>(
        runs: &'a [Run],
        stale_error: impl Fn(&'a Run) -> Option<&'a str>,
        now: i64,
        interval_seconds: u64,
    ) -> Self {
        let mut indexed: Vec<(usize, UsageProvider)> = runs
            .iter()
            .enumerate()
            .map(|(i, run)| (i, provider_from_run(run, stale_error(run))))
            .collect();
        indexed.sort_by(|(ia, a), (ib, b)| {
            status_rank(&a.status)
                .cmp(&status_rank(&b.status))
                .then_with(|| match (a.remaining_percent, b.remaining_percent) {
                    (Some(x), Some(y)) if (x - y).abs() > f64::EPSILON => y.total_cmp(&x),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    _ => std::cmp::Ordering::Equal,
                })
                .then_with(|| ia.cmp(ib))
        });
        Self {
            generated_at: now,
            interval_seconds,
            providers: indexed.into_iter().map(|(_, p)| p).collect(),
        }
    }

    pub fn encode(&self) -> Vec<u8> {
        let providers: Vec<Value> = self.providers.iter().map(encode_provider).collect();
        json!({
            "generatedAt": format_iso8601(self.generated_at),
            "intervalSeconds": self.interval_seconds,
            "providers": providers,
        })
        .to_string()
        .into_bytes()
    }

    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        let v: Value =
            serde_json::from_slice(bytes).map_err(|e| format!("invalid usage snapshot: {e}"))?;
        let obj = v
            .as_object()
            .ok_or_else(|| "invalid usage snapshot: expected object".to_string())?;
        let generated_at = obj
            .get("generatedAt")
            .and_then(Value::as_str)
            .and_then(relative_time::parse_date)
            .ok_or_else(|| "invalid usage snapshot: missing generatedAt".to_string())?;
        let interval_seconds = obj
            .get("intervalSeconds")
            .and_then(Value::as_u64)
            .ok_or_else(|| "invalid usage snapshot: missing intervalSeconds".to_string())?;
        let arr = obj
            .get("providers")
            .and_then(Value::as_array)
            .ok_or_else(|| "invalid usage snapshot: missing providers".to_string())?;
        let mut providers = Vec::with_capacity(arr.len());
        for item in arr {
            providers.push(decode_provider(item)?);
        }
        Ok(Self {
            generated_at,
            interval_seconds,
            providers,
        })
    }

    pub fn view(&self, now: i64) -> Value {
        let age = (now - self.generated_at).max(0);
        let stale = age > 3 * (self.interval_seconds as i64);
        let providers: Vec<Value> = self
            .providers
            .iter()
            .map(|p| {
                let mut m = Map::new();
                m.insert("id".into(), Value::String(p.id.clone()));
                m.insert("name".into(), Value::String(p.name.clone()));
                m.insert("status".into(), Value::String(p.status.clone()));
                if let Some(msg) = &p.message {
                    m.insert("message".into(), Value::String(msg.clone()));
                }
                if let Some(rem) = p.remaining_percent {
                    m.insert("remainingPercent".into(), json!(rem));
                }
                if let Some(resets) = p.resets_at {
                    m.insert("resetsAt".into(), Value::String(format_iso8601(resets)));
                }
                let windows: Vec<Value> = p
                    .windows
                    .iter()
                    .map(|w| {
                        let mut wm = Map::new();
                        wm.insert("id".into(), Value::String(w.id.clone()));
                        if let Some(label) = &w.label {
                            wm.insert("label".into(), Value::String(label.clone()));
                        }
                        if let Some(rem) = w.remaining_percent {
                            wm.insert("remainingPercent".into(), json!(rem));
                        }
                        if let Some(resets) = w.resets_at {
                            wm.insert("resetsAt".into(), Value::String(format_iso8601(resets)));
                        }
                        if let Some(dur) = w.duration_seconds {
                            wm.insert("durationSeconds".into(), json!(dur));
                        }
                        if let Some(fraction) =
                            elapsed_fraction(w.resets_at, w.duration_seconds, now)
                        {
                            let pct = (fraction * 1000.0).round() / 10.0;
                            wm.insert("elapsedPercent".into(), json!(pct));
                        }
                        if let Some(count) = &w.count {
                            wm.insert("count".into(), encode_count(count));
                        }
                        Value::Object(wm)
                    })
                    .collect();
                m.insert("windows".into(), Value::Array(windows));
                Value::Object(m)
            })
            .collect();
        json!({
            "generatedAt": format_iso8601(self.generated_at),
            "ageSeconds": age,
            "stale": stale,
            "providers": providers,
        })
    }
}

fn encode_count(c: &UsageCount) -> Value {
    let mut m = Map::new();
    m.insert("used".into(), json!(c.used));
    m.insert("limit".into(), json!(c.limit));
    if let Some(unit) = &c.unit {
        m.insert("unit".into(), Value::String(unit.clone()));
    }
    Value::Object(m)
}

fn encode_window(w: &UsageWindow) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), Value::String(w.id.clone()));
    if let Some(label) = &w.label {
        m.insert("label".into(), Value::String(label.clone()));
    }
    if let Some(rem) = w.remaining_percent {
        m.insert("remainingPercent".into(), json!(rem));
    }
    if let Some(resets) = w.resets_at {
        m.insert("resetsAt".into(), Value::String(format_iso8601(resets)));
    }
    if let Some(dur) = w.duration_seconds {
        m.insert("durationSeconds".into(), json!(dur));
    }
    if let Some(count) = &w.count {
        m.insert("count".into(), encode_count(count));
    }
    Value::Object(m)
}

fn encode_provider(p: &UsageProvider) -> Value {
    let mut m = Map::new();
    m.insert("id".into(), Value::String(p.id.clone()));
    m.insert("name".into(), Value::String(p.name.clone()));
    m.insert("status".into(), Value::String(p.status.clone()));
    if let Some(msg) = &p.message {
        m.insert("message".into(), Value::String(msg.clone()));
    }
    if let Some(rem) = p.remaining_percent {
        m.insert("remainingPercent".into(), json!(rem));
    }
    if let Some(resets) = p.resets_at {
        m.insert("resetsAt".into(), Value::String(format_iso8601(resets)));
    }
    m.insert(
        "windows".into(),
        Value::Array(p.windows.iter().map(encode_window).collect()),
    );
    Value::Object(m)
}

fn decode_count(v: &Value) -> Result<UsageCount, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| "invalid usage count".to_string())?;
    let used = obj
        .get("used")
        .and_then(Value::as_f64)
        .ok_or_else(|| "missing count.used".to_string())?;
    let limit = obj
        .get("limit")
        .and_then(Value::as_f64)
        .ok_or_else(|| "missing count.limit".to_string())?;
    let unit = obj.get("unit").and_then(Value::as_str).map(str::to_string);
    Ok(UsageCount { used, limit, unit })
}

fn decode_window(v: &Value) -> Result<UsageWindow, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| "invalid usage window".to_string())?;
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing window.id".to_string())?
        .to_string();
    let label = obj.get("label").and_then(Value::as_str).map(str::to_string);
    let remaining_percent = obj.get("remainingPercent").and_then(Value::as_f64);
    let resets_at = obj
        .get("resetsAt")
        .and_then(Value::as_str)
        .and_then(relative_time::parse_date);
    let duration_seconds = obj.get("durationSeconds").and_then(Value::as_i64);
    let count = obj.get("count").map(decode_count).transpose()?;
    Ok(UsageWindow {
        id,
        label,
        remaining_percent,
        resets_at,
        duration_seconds,
        count,
    })
}

fn decode_provider(v: &Value) -> Result<UsageProvider, String> {
    let obj = v
        .as_object()
        .ok_or_else(|| "invalid usage provider".to_string())?;
    let id = obj
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing provider.id".to_string())?
        .to_string();
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing provider.name".to_string())?
        .to_string();
    let status = obj
        .get("status")
        .and_then(Value::as_str)
        .ok_or_else(|| "missing provider.status".to_string())?
        .to_string();
    let message = obj
        .get("message")
        .and_then(Value::as_str)
        .map(str::to_string);
    let remaining_percent = obj.get("remainingPercent").and_then(Value::as_f64);
    let resets_at = obj
        .get("resetsAt")
        .and_then(Value::as_str)
        .and_then(relative_time::parse_date);
    let windows = obj
        .get("windows")
        .and_then(Value::as_array)
        .ok_or_else(|| "missing provider.windows".to_string())?
        .iter()
        .map(decode_window)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(UsageProvider {
        id,
        name,
        status,
        message,
        remaining_percent,
        resets_at,
        windows,
    })
}

pub fn snapshot_path(demo: bool) -> PathBuf {
    if demo {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("ai-usage")
            .join("demo")
            .join("usage.json")
    } else {
        std::env::var_os("APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir)
            .join("ai-usage")
            .join("usage.json")
    }
}

pub fn is_not_found(err: &io::Error) -> bool {
    err.kind() == io::ErrorKind::NotFound
}

/// Atomically writes `data` to `path` via a same-directory temp file and rename.
pub fn write_snapshot(path: &Path, data: &[u8]) -> io::Result<()> {
    let dir = path.parent().ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, "snapshot path has no parent")
    })?;
    std::fs::create_dir_all(dir)?;
    let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp = dir.join(format!(".usage.{}.{seq}.tmp", std::process::id()));
    let write_res = (|| -> io::Result<()> {
        let mut file = std::fs::File::create(&temp)?;
        file.write_all(data)?;
        file.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    if let Err(e) = replace_file(&temp, path) {
        let _ = std::fs::remove_file(&temp);
        return Err(e);
    }
    Ok(())
}

fn replace_file(temp: &Path, target: &Path) -> io::Result<()> {
    use windows::{
        core::PCWSTR,
        Win32::Storage::FileSystem::{
            MoveFileExW, MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH,
        },
    };
    let src: Vec<u16> = temp
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    let dst: Vec<u16> = target
        .to_string_lossy()
        .encode_utf16()
        .chain(Some(0))
        .collect();
    unsafe {
        MoveFileExW(
            PCWSTR(src.as_ptr()),
            PCWSTR(dst.as_ptr()),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
        .map_err(|e| io::Error::from_raw_os_error(e.code().0))
    }
}

/// Reads and formats the one-shot `--json` payload without launching the tray or provider CLIs.
pub fn cli_json(load: impl FnOnce() -> io::Result<Vec<u8>>, now: i64) -> (String, i32) {
    let data = match load() {
        Ok(d) => d,
        Err(e) => {
            let msg = if is_not_found(&e) {
                MISSING_MESSAGE.to_string()
            } else {
                e.to_string()
            };
            return (json!({ "error": msg }).to_string(), 1);
        }
    };
    match UsageSnapshot::decode(&data) {
        Ok(snapshot) => (snapshot.view(now).to_string(), 0),
        Err(e) => (json!({ "error": e }).to_string(), 1),
    }
}
