//! Flyout motion: easing and the animated values the painter reads. Times are milliseconds.
use std::collections::HashMap;

pub const OPEN_MS: f64 = 180.0;
pub const RING_MS: f64 = 300.0;
pub const CHEVRON_MS: f64 = 220.0;
pub const REFLOW_MS: f64 = 220.0;
pub const UPDATED_MS: f64 = 1000.0;
/// How far the flyout slides in from the taskbar side, in DIPs.
pub const SLIDE_DIP: f32 = 10.0;

pub fn ease_out_cubic(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

#[derive(Clone, Copy, Debug)]
struct Tween {
    from: f64,
    to: f64,
    start: f64,
    duration: f64,
}
impl Tween {
    fn value(&self, now: f64) -> f64 {
        if self.duration <= 0.0 {
            return self.to;
        }
        let t = ease_out_cubic((now - self.start) / self.duration);
        self.from + (self.to - self.from) * t
    }
    fn done(&self, now: f64) -> bool {
        now >= self.start + self.duration
    }
}

/// With `reduced` set (Windows "Animation effects" off) nothing animates.
#[derive(Debug, Default)]
pub struct Motion {
    reduced: bool,
    open: Option<Tween>,
    rings: HashMap<String, Tween>,
    chevrons: HashMap<String, Tween>,
    cards: HashMap<String, Tween>,
    updated: Option<Tween>,
}
impl Motion {
    pub fn new(reduced: bool) -> Self {
        Self {
            reduced,
            ..Default::default()
        }
    }
    pub fn set_reduced(&mut self, reduced: bool) {
        self.reduced = reduced;
    }
    pub fn open(&mut self, now: f64) {
        self.open = (!self.reduced).then_some(Tween {
            from: 0.0,
            to: 1.0,
            start: now,
            duration: OPEN_MS,
        });
    }
    /// 0 when the flyout starts opening, 1 when it is in place.
    pub fn open_progress(&self, now: f64) -> f64 {
        self.open.map_or(1.0, |t| t.value(now))
    }
    /// Starts a sweep for each ring whose target changed since it was last shown. A ring seen
    /// for the first time sweeps from 0; a ring that is mid-sweep continues from where it is.
    pub fn rings(&mut self, targets: &[(String, Option<f64>)], now: f64) {
        for (key, target) in targets {
            let Some(to) = *target else {
                self.rings.remove(key);
                continue;
            };
            let from = self.rings.get(key).map_or(0.0, |t| t.value(now));
            if (from - to).abs() < 0.05 && self.rings.contains_key(key) {
                continue;
            }
            let duration = if self.reduced { 0.0 } else { RING_MS };
            self.rings.insert(
                key.clone(),
                Tween {
                    from,
                    to,
                    start: now,
                    duration,
                },
            );
        }
    }
    /// The percent to draw for a ring: its sweep value, else the layout's own value.
    pub fn ring_value(&self, key: &str, now: f64, target: Option<f64>) -> Option<f64> {
        target?;
        match self.rings.get(key) {
            Some(t) if t.duration > 0.0 => Some(t.value(now)),
            _ => target,
        }
    }
    /// Counts between percentages alongside the ring sweep; non-percent strings pass through.
    pub fn percent_text(&self, key: &str, now: f64, target: &str) -> String {
        let Some(num) = target
            .strip_suffix('%')
            .filter(|s| s.bytes().all(|b| b.is_ascii_digit()))
        else {
            return target.to_string();
        };
        let Ok(to) = num.parse::<f64>() else {
            return target.to_string();
        };
        if self.reduced {
            return target.to_string();
        }
        match self.rings.get(key) {
            Some(t) if t.duration > 0.0 && !t.done(now) => {
                format!("{:.0}%", t.value(now).round())
            }
            _ => format!("{:.0}%", to.round()),
        }
    }
    fn update_map(
        map: &mut HashMap<String, Tween>,
        targets: &[(String, f64)],
        duration: f64,
        reduced: bool,
        now: f64,
    ) {
        for (key, to) in targets {
            let Some(existing) = map.get(key) else {
                map.insert(
                    key.clone(),
                    Tween {
                        from: *to,
                        to: *to,
                        start: now,
                        duration: 0.0,
                    },
                );
                continue;
            };
            let from = existing.value(now);
            if (from - *to).abs() < 0.01 && (existing.to - *to).abs() < 0.01 {
                continue;
            }
            map.insert(
                key.clone(),
                Tween {
                    from,
                    to: *to,
                    start: now,
                    duration: if reduced { 0.0 } else { duration },
                },
            );
        }
    }
    /// Tracks each card's collapse state (0 = collapsed, 1 = expanded); first sight snaps.
    pub fn chevrons(&mut self, states: &[(String, bool)], now: f64) {
        let targets: Vec<_> = states
            .iter()
            .map(|(k, collapsed)| (k.clone(), if *collapsed { 0.0 } else { 1.0 }))
            .collect();
        Self::update_map(&mut self.chevrons, &targets, CHEVRON_MS, self.reduced, now);
    }
    /// 0 when collapsed (points right), 1 when expanded (points down).
    pub fn chevron_turn(&self, key: &str, now: f64, collapsed: bool) -> f32 {
        let fallback = if collapsed { 0.0 } else { 1.0 };
        if self.reduced {
            return fallback;
        }
        self.chevrons
            .get(key)
            .filter(|t| t.duration > 0.0)
            .map_or(fallback, |t| t.value(now) as f32)
    }
    /// Tracks each card's top y position for vertical reflow; first sight snaps.
    pub fn cards(&mut self, rects: &[(String, f32)], now: f64) {
        let targets: Vec<_> = rects.iter().map(|(k, y)| (k.clone(), *y as f64)).collect();
        Self::update_map(&mut self.cards, &targets, REFLOW_MS, self.reduced, now);
    }
    /// Vertical offset in DIPs to add while a card is sliding to `target_y`.
    pub fn card_offset(&self, key: &str, now: f64, target_y: f32) -> f32 {
        if self.reduced {
            return 0.0;
        }
        self.cards
            .get(key)
            .filter(|t| t.duration > 0.0 && !t.done(now))
            .map_or(0.0, |t| t.value(now) as f32 - target_y)
    }
    pub fn flash_updated(&mut self, now: f64) {
        self.updated = (!self.reduced).then_some(Tween {
            from: 1.0,
            to: 0.0,
            start: now,
            duration: UPDATED_MS,
        });
    }
    /// 1 right after new results arrive, fading to 0.
    pub fn updated_glow(&self, now: f64) -> f64 {
        self.updated
            .filter(|t| !t.done(now))
            .map_or(0.0, |t| t.value(now))
    }
    /// True while any value is still changing, so the animation timer must keep running.
    pub fn active(&self, now: f64) -> bool {
        let any_active =
            |m: &HashMap<String, Tween>| m.values().any(|t| t.duration > 0.0 && !t.done(now));
        self.open.is_some_and(|t| !t.done(now))
            || self.updated.is_some_and(|t| !t.done(now))
            || any_active(&self.rings)
            || any_active(&self.chevrons)
            || any_active(&self.cards)
    }
}
