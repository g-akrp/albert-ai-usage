use crate::schedule::Schedule;
use serde_json::{json, Value};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrayMode {
    #[default]
    Pinned,
    Cycle,
    Urgent,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub pin: Option<String>,
    pub hidden: Vec<String>,
    pub disabled: Vec<String>,
    pub collapsed: Vec<String>,
    pub order: Vec<String>,
    pub overflow_hint_dismissed: bool,
    pub refresh_seconds: u64,
    pub tray_mode: TrayMode,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            pin: None,
            hidden: Vec::new(),
            disabled: vec!["antigravity".into(), "copilot".into()],
            collapsed: Vec::new(),
            order: Vec::new(),
            overflow_hint_dismissed: false,
            refresh_seconds: Schedule::STANDARD_INTERVAL,
            tray_mode: TrayMode::Pinned,
        }
    }
}
fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .take(128)
                .filter_map(|v| v.as_str().filter(|s| s.len() <= 256).map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}
impl Settings {
    pub fn parse(bytes: &[u8]) -> Self {
        let v = crate::json::parse(bytes).unwrap_or(Value::Null);
        Self {
            pin: v["pinnedProvider"]
                .as_str()
                .filter(|s| s.len() <= 256)
                .map(str::to_string),
            hidden: strings(&v["hiddenCards"]),
            disabled: if v["disabledProviders"].is_array() {
                strings(&v["disabledProviders"])
            } else {
                Self::default().disabled
            },
            collapsed: strings(&v["collapsedCards"]),
            order: strings(&v["cardOrder"]),
            overflow_hint_dismissed: v["overflowHintDismissed"].as_bool().unwrap_or(false),
            refresh_seconds: v["refreshSeconds"]
                .as_u64()
                .filter(|seconds| Schedule::INTERVALS.contains(seconds))
                .unwrap_or(Schedule::STANDARD_INTERVAL),
            tray_mode: match v["trayMode"].as_str() {
                Some("pinned") => TrayMode::Pinned,
                Some("cycle") => TrayMode::Cycle,
                Some("urgent") => TrayMode::Urgent,
                _ if v["cycleIcon"].as_bool() == Some(true) => TrayMode::Cycle,
                _ => TrayMode::Pinned,
            },
        }
    }
    pub fn to_json(&self) -> String {
        let tray_mode = match self.tray_mode {
            TrayMode::Pinned => "pinned",
            TrayMode::Cycle => "cycle",
            TrayMode::Urgent => "urgent",
        };
        json!({"pinnedProvider":self.pin,"hiddenCards":self.hidden,"disabledProviders":self.disabled,"collapsedCards":self.collapsed,"cardOrder":self.order,"overflowHintDismissed":self.overflow_hint_dismissed,"refreshSeconds":self.refresh_seconds,"trayMode":tray_mode}).to_string()
    }
    pub fn toggle(list: &mut Vec<String>, id: &str) {
        if list.iter().any(|s| s == id) {
            list.retain(|s| s != id);
        } else {
            list.push(id.into());
        }
    }
}
