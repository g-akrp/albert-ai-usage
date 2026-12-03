use crate::{
    card_model::{Card, Run, Tone},
    card_order,
    report::Report,
    settings_model::TrayMode,
};

pub const CYCLE_SECONDS: u64 = 3;
pub const CROSSFADE_MS: u64 = 300;
pub const MANUAL_DIM_OPACITY: f32 = 0.5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IconSpec {
    pub top: String,
    pub bottom: String,
    pub top_color: [u8; 3],
    pub bottom_color: [u8; 3],
    pub tooltip: String,
}

fn glyph(c: char) -> [u8; 5] {
    match c.to_ascii_uppercase() {
        '0' => [0b111, 0b101, 0b101, 0b101, 0b111],
        '1' => [0b010, 0b110, 0b010, 0b010, 0b111],
        '2' => [0b111, 0b001, 0b111, 0b100, 0b111],
        '3' => [0b111, 0b001, 0b111, 0b001, 0b111],
        '4' => [0b101, 0b101, 0b111, 0b001, 0b001],
        '5' => [0b111, 0b100, 0b111, 0b001, 0b111],
        '6' => [0b111, 0b100, 0b111, 0b101, 0b111],
        '7' => [0b111, 0b001, 0b001, 0b001, 0b001],
        '8' => [0b111, 0b101, 0b111, 0b101, 0b111],
        '9' => [0b111, 0b101, 0b111, 0b001, 0b111],
        '%' => [0b101, 0b001, 0b010, 0b100, 0b101],
        '-' => [0b000, 0b000, 0b111, 0b000, 0b000],
        '.' => [0b000, 0b000, 0b000, 0b000, 0b010],
        '?' => [0b111, 0b001, 0b011, 0b000, 0b010],
        'A' => [0b010, 0b101, 0b111, 0b101, 0b101],
        'B' => [0b110, 0b101, 0b110, 0b101, 0b110],
        'C' => [0b111, 0b100, 0b100, 0b100, 0b111],
        'D' => [0b110, 0b101, 0b101, 0b101, 0b110],
        'E' => [0b111, 0b100, 0b111, 0b100, 0b111],
        'F' => [0b111, 0b100, 0b110, 0b100, 0b100],
        'G' => [0b111, 0b100, 0b101, 0b101, 0b111],
        'H' => [0b101, 0b101, 0b111, 0b101, 0b101],
        'I' => [0b111, 0b010, 0b010, 0b010, 0b111],
        'J' => [0b001, 0b001, 0b001, 0b101, 0b111],
        'K' => [0b101, 0b101, 0b110, 0b101, 0b101],
        'L' => [0b100, 0b100, 0b100, 0b100, 0b111],
        'M' => [0b101, 0b111, 0b101, 0b101, 0b101],
        'N' => [0b101, 0b111, 0b111, 0b111, 0b101],
        'O' => [0b111, 0b101, 0b101, 0b101, 0b111],
        'P' => [0b110, 0b101, 0b110, 0b100, 0b100],
        'Q' => [0b111, 0b101, 0b101, 0b111, 0b001],
        'R' => [0b110, 0b101, 0b110, 0b101, 0b101],
        'S' => [0b111, 0b100, 0b111, 0b001, 0b111],
        'T' => [0b111, 0b010, 0b010, 0b010, 0b010],
        'U' => [0b101, 0b101, 0b101, 0b101, 0b111],
        'V' => [0b101, 0b101, 0b101, 0b101, 0b010],
        'W' => [0b101, 0b101, 0b101, 0b111, 0b101],
        'X' => [0b101, 0b101, 0b010, 0b101, 0b101],
        'Y' => [0b101, 0b101, 0b010, 0b010, 0b010],
        'Z' => [0b111, 0b001, 0b010, 0b100, 0b111],
        _ => [0; 5],
    }
}

/// Top-down BGRA pixels for a Windows 32-bit DIB.
pub fn render(label: &str, value: &str, brand: [u8; 3], tone: [u8; 3], size: usize) -> Vec<u8> {
    let width = label
        .chars()
        .count()
        .max(value.chars().count())
        .saturating_mul(4)
        .saturating_sub(1)
        .max(1);
    let base = width.max(11) + 2;
    let grid = render_grid(label, value, brand, tone, base);
    let mut pixels = vec![0; size * size * 4];
    let left = (base - width) / 2;
    let top = (base - 11) / 2;
    for y in 0..size {
        for x in 0..size {
            let source = ((top + y * 11 / size) * base + left + x * width / size) * 4;
            let destination = (y * size + x) * 4;
            pixels[destination..destination + 4].copy_from_slice(&grid[source..source + 4]);
        }
    }
    pixels
}

fn render_grid(label: &str, value: &str, brand: [u8; 3], tone: [u8; 3], size: usize) -> Vec<u8> {
    let mut pixels = vec![0; size * size * 4];
    if size < 3 {
        return pixels;
    }
    let width = label
        .chars()
        .count()
        .max(value.chars().count())
        .saturating_mul(4)
        .saturating_sub(1);
    let scale = ((size - 2) / width.max(1)).min((size - 2) / 11).max(1);
    let top = (size.saturating_sub(11 * scale)) / 2;
    for (text, y, color) in [(label, top, brand), (value, top + 6 * scale, tone)] {
        let count = text.chars().count();
        if count == 0 {
            continue;
        }
        let x = (size.saturating_sub((count * 4 - 1) * scale)) / 2;
        for (n, c) in text.chars().enumerate() {
            for (j, row) in glyph(c).iter().enumerate() {
                for k in 0..3 {
                    if row & (1 << (2 - k)) != 0 {
                        for dy in 0..scale {
                            for dx in 0..scale {
                                let xx = x + (n * 4 + k) * scale + dx;
                                let yy = y + j * scale + dy;
                                if xx < size && yy < size {
                                    let i = (yy * size + xx) * 4;
                                    pixels[i..i + 4]
                                        .copy_from_slice(&[color[2], color[1], color[0], 255]);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    pixels
}

/// Linearly blends two equal-sized premultiplied BGRA pixel buffers at `t` in `0.0..=1.0`.
pub fn blend(from: &[u8], to: &[u8], t: f32) -> Vec<u8> {
    let t = t.clamp(0.0, 1.0);
    if t <= 0.0 {
        return from.to_vec();
    }
    if t >= 1.0 || from.len() != to.len() {
        return to.to_vec();
    }
    from.iter()
        .zip(to.iter())
        .map(|(&a, &b)| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8)
        .collect()
}

/// Scales premultiplied BGRA pixels by `opacity` in `0.0..=1.0`.
pub fn apply_opacity(pixels: &mut [u8], opacity: f32) {
    let opacity = opacity.clamp(0.0, 1.0);
    if (opacity - 1.0).abs() < f32::EPSILON {
        return;
    }
    for byte in pixels.iter_mut() {
        *byte = (f32::from(*byte) * opacity).round() as u8;
    }
}

/// Visible runs in card order, excluding hidden cards.
pub fn cycle_candidates<'a>(runs: &'a [Run], order: &[String], hidden: &[String]) -> Vec<&'a Run> {
    let ids: Vec<String> = runs.iter().map(|r| r.id.clone()).collect();
    card_order::reconcile(order, &ids)
        .into_iter()
        .filter(|id| !hidden.contains(id))
        .filter_map(|id| runs.iter().find(|r| r.id == id))
        .collect()
}

/// Pin of the provider shown at `step` of a cycle through `candidates`, wrapping around.
pub fn cycle_pin(step: usize, candidates: &[&Run]) -> Option<String> {
    if candidates.is_empty() {
        None
    } else {
        Some(Card::from_run(candidates[step % candidates.len()]).title_pin)
    }
}

/// Pin of the visible provider (or grouped meter) with the highest used percent.
pub fn most_urgent_pin(runs: &[Run], order: &[String], hidden: &[String]) -> Option<String> {
    let candidates = cycle_candidates(runs, order, hidden);
    if candidates.is_empty() {
        return None;
    }
    let mut best: Option<(&Run, &Report, f64)> = None;
    for &run in &candidates {
        let Some(Ok(report)) = &run.result else {
            continue;
        };
        let Some(pct) = report.max_percent() else {
            continue;
        };
        if best.is_none_or(|(_, _, prev)| pct > prev) {
            best = Some((run, report, pct));
        }
    }
    if let Some((run, report, _)) = best {
        if report.grouped() {
            if let Some((worst_meter, _)) = report
                .meters
                .iter()
                .filter_map(|m| {
                    m.windows
                        .iter()
                        .filter_map(|w| w.used)
                        .max_by(f64::total_cmp)
                        .map(|pct| (m, pct))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
            {
                return Some(format!("{}|{}", run.id, worst_meter.id));
            }
        }
        return Some(Card::from_run(run).title_pin);
    }
    let fallback = candidates
        .iter()
        .copied()
        .find(|r| matches!(r.result, Some(Err(_))))
        .unwrap_or(candidates[0]);
    Some(Card::from_run(fallback).title_pin)
}

fn resolve_pin<'a>(pin: Option<&str>, runs: &'a [Run]) -> Option<(&'a Run, Option<String>)> {
    let pin = pin?;
    let mut parts = pin.splitn(2, '|');
    let run_id = parts.next()?;
    let meter = parts.next().map(str::to_string);
    if let Some(run) = runs.iter().find(|r| r.id == run_id) {
        return Some((run, meter));
    }
    if meter.is_none() {
        if let Some(run) = runs.iter().find(|r| r.config_id == run_id) {
            return Some((run, None));
        }
    }
    None
}

/// Resolves a valid pin for `runs`, keeping account/meter pins across loading or failure.
pub fn effective_pin(pin: Option<&str>, runs: &[Run]) -> Option<String> {
    let first = runs.first()?;
    let Some((run, meter)) = resolve_pin(pin, runs) else {
        if let Some(p) = pin {
            let keep_account = runs.iter().any(|r| {
                !matches!(r.result, Some(Ok(_)))
                    && p.starts_with(&format!("{}:", r.config_id))
                    && r.id == r.config_id
            });
            if keep_account {
                return Some(p.to_string());
            }
        }
        return Some(Card::from_run(first).title_pin);
    };
    match &run.result {
        Some(Ok(report)) => {
            if let Some(m) = meter {
                if report.meters.iter().any(|mtr| mtr.id == m) {
                    return Some(format!("{}|{m}", run.id));
                }
            }
            Some(Card::from_run(run).title_pin)
        }
        Some(Err(_)) | None => Some(
            meter
                .map(|m| format!("{}|{m}", run.id))
                .unwrap_or_else(|| run.id.clone()),
        ),
    }
}

/// Selects the pin to display in the tray for `mode`.
pub fn select_pin(
    mode: TrayMode,
    runs: &[Run],
    pinned: Option<&str>,
    order: &[String],
    hidden: &[String],
    cycle_step: usize,
) -> Option<String> {
    let effective = effective_pin(pinned, runs);
    match mode {
        TrayMode::Pinned => effective,
        TrayMode::Cycle => {
            let candidates = cycle_candidates(runs, order, hidden);
            cycle_pin(cycle_step, &candidates).or(effective)
        }
        TrayMode::Urgent => most_urgent_pin(runs, order, hidden).or(effective),
    }
}

fn meter_label(label: &str) -> String {
    let letters: String = label
        .to_ascii_uppercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .take(3)
        .collect();
    if letters.is_empty() {
        "?".into()
    } else {
        letters
    }
}

/// Builds the tray `IconSpec` (label, value, colors, and tooltip) for `pin` in `runs`.
pub fn icon_spec(runs: &[Run], pin: Option<&str>) -> IconSpec {
    let Some(effective) = effective_pin(pin, runs) else {
        return IconSpec {
            top: "AI".into(),
            bottom: "--".into(),
            top_color: Tone::Secondary.rgb(),
            bottom_color: Tone::Secondary.rgb(),
            tooltip: "AI Usage: all providers are off".into(),
        };
    };
    let Some((run, meter)) = resolve_pin(Some(&effective), runs) else {
        return IconSpec {
            top: "AI".into(),
            bottom: "--".into(),
            top_color: Tone::Secondary.rgb(),
            bottom_color: Tone::Secondary.rgb(),
            tooltip: "AI Usage: all providers are off".into(),
        };
    };
    if let (Some(meter_id), Some(Ok(report))) = (&meter, &run.result) {
        if let Some(m) = report.meters.iter().find(|m| m.id == *meter_id) {
            if let Some(pct) = m
                .windows
                .iter()
                .filter_map(|w| w.used)
                .max_by(f64::total_cmp)
            {
                let text = format!("{pct:.0}%");
                return IconSpec {
                    top: meter_label(&m.label),
                    bottom: text.clone(),
                    top_color: run.color,
                    bottom_color: Tone::of(Some(pct)).rgb(),
                    tooltip: format!("{} {} {text}", run.name, m.label),
                };
            }
        }
    }
    match &run.result {
        Some(Ok(report)) => {
            if let (Some(headline), Some(worst)) = (report.headline(), report.max_percent()) {
                let text = format!("{headline:.0}%");
                IconSpec {
                    top: run.label.clone(),
                    bottom: text.clone(),
                    top_color: run.color,
                    bottom_color: Tone::of(Some(worst)).rgb(),
                    tooltip: format!("{} {text}", run.name),
                }
            } else {
                IconSpec {
                    top: run.label.clone(),
                    bottom: "--".into(),
                    top_color: run.color,
                    bottom_color: Tone::Secondary.rgb(),
                    tooltip: format!("{} no usage data", run.name),
                }
            }
        }
        Some(Err(err)) => IconSpec {
            top: run.label.clone(),
            bottom: "ERR".into(),
            top_color: run.color,
            bottom_color: Tone::Red.rgb(),
            tooltip: format!("{} error: {err}", run.name),
        },
        None => IconSpec {
            top: run.label.clone(),
            bottom: "--".into(),
            top_color: run.color,
            bottom_color: Tone::Secondary.rgb(),
            tooltip: format!("{} loading", run.name),
        },
    }
}
