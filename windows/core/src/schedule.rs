use std::collections::HashMap;
#[derive(Default)]
struct Entry {
    started: Option<i64>,
    interval: u64,
    fixed_interval: Option<u64>,
    resets: Vec<i64>,
    consumed_through: Option<i64>,
    running: bool,
    failures: u32,
    refresh_requested: bool,
}
impl Entry {
    fn deadline(&self, interval: Option<u64>) -> i64 {
        let Some(started) = self.started.filter(|_| !self.refresh_requested) else {
            return i64::MIN;
        };
        if self.failures > 0 {
            return started.saturating_add((60 * (1i64 << (self.failures - 1))).min(1800));
        }
        let interval = i64::try_from(self.fixed_interval.or(interval).unwrap_or(self.interval))
            .unwrap_or(i64::MAX);
        let scheduled = started.saturating_add(interval);
        let after = self.consumed_through.unwrap_or(started);
        self.resets
            .iter()
            .copied()
            .filter(|reset| *reset > after)
            .min()
            .map_or(scheduled, |reset| reset.min(scheduled))
    }
}
#[derive(Default)]
pub struct Schedule {
    entries: HashMap<String, Entry>,
    interval: Option<u64>,
}
impl Schedule {
    pub const INTERVALS: [u64; 4] = [10, 30, 60, 300];
    pub const STANDARD_INTERVAL: u64 = 300;
    const ANTIGRAVITY_ID: &str = "antigravity";
    const ANTIGRAVITY_INTERVAL: u64 = 600;

    pub fn tick_seconds(interval: u64) -> u64 {
        if interval <= 30 {
            10
        } else {
            30
        }
    }
    pub fn set_interval(&mut self, interval: u64) {
        self.interval = Some(if Self::INTERVALS.contains(&interval) {
            interval
        } else {
            Self::STANDARD_INTERVAL
        });
    }
    pub fn set_resets(&mut self, id: &str, resets: impl IntoIterator<Item = i64>) {
        self.entries.entry(id.into()).or_default().resets = resets.into_iter().collect();
    }
    /// Earliest enabled-provider deadline in Unix seconds, or `i64::MIN` for an immediately due run.
    /// Returns `None` while a provider is running or when no providers are enabled.
    pub fn next_deadline<'a>(&self, enabled: impl IntoIterator<Item = &'a str>) -> Option<i64> {
        if self.any_running() {
            return None;
        }
        enabled
            .into_iter()
            .map(|id| {
                self.entries
                    .get(id)
                    .map_or(i64::MIN, |e| e.deadline(self.interval))
            })
            .min()
    }
    pub fn reserve(&mut self, id: &str, now: i64) -> bool {
        if self.entries.values().filter(|e| e.running).count() >= 2 {
            return false;
        }
        let e = self.entries.entry(id.into()).or_default();
        // A timer can fire a second early. Preserve exact legacy deadlines for callers without the global setting.
        let due_by = now.saturating_add(i64::from(self.interval.is_some()));
        if e.running || e.deadline(self.interval) > due_by {
            return false;
        }
        e.running = true;
        e.started = Some(now);
        // A reset that triggered a run within the timer tolerance has already been handled.
        e.consumed_through = Some(due_by);
        e.refresh_requested = false;
        true
    }
    pub fn finish(&mut self, id: &str, _now: i64, interval: u64, ok: bool) {
        let e = self.entries.entry(id.into()).or_default();
        e.running = false;
        e.interval = interval;
        e.fixed_interval = (id == Self::ANTIGRAVITY_ID && interval == Self::ANTIGRAVITY_INTERVAL)
            .then_some(interval);
        if ok {
            e.failures = 0;
        } else {
            e.failures = (e.failures + 1).min(6);
        }
    }
    pub fn running(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|e| e.running)
    }
    pub fn any_running(&self) -> bool {
        self.entries.values().any(|e| e.running)
    }
    /// Seconds until the next automatic try of a provider whose last run failed.
    pub fn retry_in(&self, id: &str, now: i64) -> Option<i64> {
        self.entries
            .get(id)
            .filter(|e| e.failures > 0 && !e.running)
            .map(|e| e.deadline(self.interval).saturating_sub(now).max(0))
    }
    /// Runs one provider as soon as a worker is free.
    pub fn retry(&mut self, id: &str) {
        let e = self.entries.entry(id.into()).or_default();
        if !e.running {
            e.failures = 0;
        }
        e.refresh_requested = true;
    }
    pub fn refresh(&mut self) {
        for e in self.entries.values_mut() {
            e.refresh_requested = true;
        }
    }
}
