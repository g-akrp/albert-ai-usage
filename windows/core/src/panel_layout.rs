use crate::{
    card_model::{Card, Tone},
    relative_time,
    settings_model::Settings,
};
use std::collections::{HashMap, HashSet};

pub const PROVIDERS_SECTION: &str = "providers";
pub const HIDDEN_SECTION: &str = "hidden";
pub const INTERVAL_SECTION: &str = "interval";

/// Live provider state the panel reflects, keyed by provider (config) id.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// Providers whose run is in progress.
    pub busy: HashSet<String>,
    /// Seconds until the next automatic try, for providers whose last run failed.
    pub retry_in: HashMap<String, i64>,
    /// Last transient error for cards showing preserved stale data, keyed by card or config id.
    pub stale: HashMap<String, String>,
    /// Seconds until the next scheduled refresh (`None` when refreshing or unknown).
    pub next_refresh_in: Option<i64>,
    /// Open inline sections (`PROVIDERS_SECTION`, `HIDDEN_SECTION`).
    pub expanded_sections: HashSet<String>,
    /// `(id, name, enabled)` for the inline Providers section.
    pub providers: Vec<(String, String, bool)>,
    /// `(id, name)` for hidden cards in the inline Hidden Cards section.
    pub hidden_names: Vec<(String, String)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Rect {
    pub fn contains(self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
}
pub fn position(anchor: Rect, work: Rect, width: f32, height: f32) -> Rect {
    let w = width.min(work.w).max(1.0);
    let h = height.min(work.h).max(1.0);
    let right = anchor.x + anchor.w / 2.0 >= work.x + work.w / 2.0;
    let bottom = anchor.y + anchor.h / 2.0 >= work.y + work.h / 2.0;
    let side = anchor.x + anchor.w <= work.x || anchor.x >= work.x + work.w;
    let x = if side {
        if right {
            anchor.x - w - 8.0
        } else {
            anchor.x + anchor.w + 8.0
        }
    } else if right {
        anchor.x + anchor.w - w
    } else {
        anchor.x
    };
    let preferred = if side {
        if bottom {
            anchor.y + anchor.h - h
        } else {
            anchor.y
        }
    } else if bottom {
        anchor.y - h - 8.0
    } else {
        anchor.y + anchor.h + 8.0
    };
    Rect {
        x: x.clamp(work.x, work.x + work.w - w),
        y: preferred.clamp(work.y, work.y + work.h - h),
        w,
        h,
    }
}
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Pin(String),
    Hide(String),
    Collapse(String),
    Move(String, isize),
    Refresh,
    /// Runs one provider (config id) now.
    Retry(String),
    RefreshEvery,
    Interval(u64),
    Providers,
    ToggleProvider(String),
    Hidden,
    ShowCard(String),
    CycleIcon,
    MostUrgent,
    Login,
    Folder,
    Quit,
    DismissHint,
}
#[derive(Clone, Debug, Default)]
pub enum Visibility {
    #[default]
    Always,
    Hover(String),
    NotHover(String),
}
impl Visibility {
    pub fn shown(&self, hover: Option<&str>) -> bool {
        match self {
            Self::Always => true,
            Self::Hover(id) => hover == Some(id),
            Self::NotHover(id) => hover != Some(id),
        }
    }
}
#[derive(Clone, Debug)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
    pub visibility: Visibility,
    pub group: Option<String>,
}
#[derive(Clone, Copy, Debug)]
pub enum Ink {
    Normal,
    Muted,
    Accent,
    Warning,
    Error,
}
#[derive(Clone, Debug)]
pub struct Text {
    pub rect: Rect,
    pub text: String,
    pub size: f32,
    pub bold: bool,
    pub ink: Ink,
    pub visibility: Visibility,
    pub centered: bool,
    pub percent_key: Option<String>,
    pub card_id: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Chevron {
    pub key: String,
    pub rect: Rect,
    pub collapsed: bool,
    pub card_id: Option<String>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IconKind {
    Pin(bool),
    Hide,
    MoveUp,
    MoveDown,
    Retry,
}
#[derive(Clone, Debug)]
pub struct Icon {
    pub rect: Rect,
    pub kind: IconKind,
    pub selected: bool,
    pub visibility: Visibility,
    pub card_id: Option<String>,
}
#[derive(Clone, Debug)]
pub struct BoxShape {
    pub rect: Rect,
    pub radius: f32,
    pub kind: BoxKind,
    pub visibility: Visibility,
    pub card_id: Option<String>,
}
#[derive(Clone, Copy, Debug)]
pub enum BoxKind {
    Card,
    Button(bool),
    Separator,
}
#[derive(Clone, Debug)]
pub struct Pill {
    pub rect: Rect,
    pub text: String,
    pub tone: Tone,
    pub visibility: Visibility,
    pub key: Option<String>,
    pub card_id: Option<String>,
}
#[derive(Clone, Debug)]
pub struct Ring {
    /// Stable per card, chart, and ring, so a ring can sweep from its last shown value.
    pub key: String,
    pub rect: Rect,
    pub percent: Option<f64>,
    pub elapsed: Option<f64>,
    pub color: [u8; 3],
    pub shade: f32,
    pub card_id: Option<String>,
}
#[derive(Default, Clone, Debug)]
pub struct Layout {
    pub width: f32,
    pub height: f32,
    pub texts: Vec<Text>,
    pub boxes: Vec<BoxShape>,
    pub pills: Vec<Pill>,
    pub rings: Vec<Ring>,
    pub chevrons: Vec<Chevron>,
    pub icons: Vec<Icon>,
    pub hits: Vec<Hit>,
    pub cards: Vec<(String, Rect)>,
    /// Activity indicators for providers that are running.
    pub spinners: Vec<(Rect, Option<String>)>,
    /// Index in `texts` of the "Updated …" line.
    pub updated: Option<usize>,
}
impl Layout {
    #[allow(clippy::too_many_arguments)]
    fn text(
        &mut self,
        rect: Rect,
        text: impl Into<String>,
        size: f32,
        bold: bool,
        ink: Ink,
        visibility: Visibility,
        card_id: Option<&str>,
    ) {
        self.texts.push(Text {
            rect,
            text: text.into(),
            size,
            bold,
            ink,
            visibility,
            centered: false,
            percent_key: None,
            card_id: card_id.map(str::to_string),
        });
    }
    fn icon_button(
        &mut self,
        rect: Rect,
        kind: IconKind,
        action: Action,
        selected: bool,
        visibility: Visibility,
        group: Option<&str>,
    ) {
        self.boxes.push(BoxShape {
            rect,
            radius: 5.0,
            kind: BoxKind::Button(selected),
            visibility: visibility.clone(),
            card_id: group.map(str::to_string),
        });
        self.icons.push(Icon {
            rect,
            kind,
            selected,
            visibility: visibility.clone(),
            card_id: group.map(str::to_string),
        });
        self.hits.push(Hit {
            rect,
            action,
            visibility,
            group: group.map(str::to_string),
        });
    }
}

fn detail_lines(
    row: &crate::report::Window,
    now: i64,
    format_reset: &impl Fn(i64) -> String,
) -> Vec<String> {
    let mut lines = Vec::new();
    if let Some(c) = &row.count {
        let mut s = format!("{:.0}/{:.0}", c.used, c.limit);
        if let Some(unit) = &c.unit {
            s.push(' ');
            s.push_str(unit);
        }
        lines.push(s);
    }
    if let Some(reset) = row.resets_at {
        if reset > now {
            lines.push(format_reset(reset));
            lines.push(relative_time::time_left(reset, now));
        } else {
            lines.push("resetting…".into());
        }
    }
    lines
}

#[allow(clippy::too_many_arguments)]
pub fn layout(
    cards: &[Card],
    settings: &Settings,
    errors: &[String],
    status: &Status,
    updated: &str,
    version: &str,
    login: bool,
    hint: bool,
    max_width: f32,
    measure: impl Fn(&str, f32) -> f32,
    format_reset: impl Fn(i64) -> String,
) -> Layout {
    let now = relative_time::now();
    let mut width = 320.0f32;
    for card in cards {
        width = width.max(measure(&card.title, 13.0) + 238.0);
        for chart in &card.charts {
            for row in &chart.windows {
                width = width.max(
                    180.0
                        + measure(row.label.as_deref().unwrap_or("Usage"), 12.0)
                        + measure(&row.percent_text(false), 12.0)
                        + if chart.row_pins.iter().any(Option::is_some) {
                            36.0
                        } else {
                            10.0
                        },
                );
                for line in detail_lines(row, now, &format_reset) {
                    width = width.max(140.0 + measure(&line, 11.0));
                }
            }
        }
    }
    width = width.min(max_width.max(300.0));
    let mut out = Layout {
        width,
        ..Default::default()
    };
    let mut y = 12.0;
    for (index, card) in cards.iter().enumerate() {
        let collapsed = settings.collapsed.contains(&card.id);
        let top = y;
        let pad = if collapsed { 10.0 } else { 16.0 };
        let mut cy = y + pad;
        let visible = Visibility::Hover(card.id.clone());
        let hidden = Visibility::NotHover(card.id.clone());
        let group = Some(card.id.as_str());
        let collapse_rect = Rect {
            x: 24.0,
            y: cy,
            w: 22.0,
            h: 24.0,
        };
        out.chevrons.push(Chevron {
            key: card.id.clone(),
            rect: collapse_rect,
            collapsed,
            card_id: Some(card.id.clone()),
        });
        out.hits.push(Hit {
            rect: collapse_rect,
            action: Action::Collapse(card.id.clone()),
            visibility: Visibility::Always,
            group: Some(card.id.clone()),
        });
        let title_rect = Rect {
            x: 48.0,
            y: cy + 3.0,
            w: (width - 228.0).max(60.0),
            h: 22.0,
        };
        let pinned = settings
            .pin
            .as_ref()
            .is_some_and(|p| p.split('|').next() == Some(card.id.as_str()));
        out.text(
            title_rect,
            &card.title,
            13.0,
            pinned,
            if card.error { Ink::Error } else { Ink::Normal },
            Visibility::Always,
            group,
        );
        let busy = status.busy.contains(&card.config_id);
        if busy {
            out.spinners.push((
                Rect {
                    x: title_rect.x + measure(&card.title, 13.0).min(title_rect.w) + 6.0,
                    y: title_rect.y + 4.0,
                    w: 14.0,
                    h: 14.0,
                },
                Some(card.id.clone()),
            ));
        }
        out.hits.push(Hit {
            rect: title_rect,
            action: Action::Pin(card.title_pin.clone()),
            visibility: Visibility::Always,
            group: Some(card.id.clone()),
        });
        let selected = settings.pin.as_deref() == Some(card.title_pin.as_str());
        let pin = Rect {
            x: width - 52.0,
            y: cy,
            w: 24.0,
            h: 24.0,
        };
        out.icon_button(
            pin,
            IconKind::Pin(selected),
            Action::Pin(card.title_pin.clone()),
            selected,
            if selected {
                Visibility::Always
            } else {
                visible.clone()
            },
            group,
        );
        out.icon_button(
            Rect {
                x: width - 80.0,
                y: cy,
                w: 24.0,
                h: 24.0,
            },
            IconKind::Hide,
            Action::Hide(card.id.clone()),
            false,
            visible.clone(),
            group,
        );
        let mut ax = width - 108.0;
        if index + 1 < cards.len() {
            out.icon_button(
                Rect {
                    x: ax,
                    y: cy,
                    w: 24.0,
                    h: 24.0,
                },
                IconKind::MoveDown,
                Action::Move(card.id.clone(), 1),
                false,
                visible.clone(),
                group,
            );
            ax -= 28.0;
        }
        if index > 0 {
            out.icon_button(
                Rect {
                    x: ax,
                    y: cy,
                    w: 24.0,
                    h: 24.0,
                },
                IconKind::MoveUp,
                Action::Move(card.id.clone(), -1),
                false,
                visible.clone(),
                group,
            );
            ax -= 28.0;
        }
        if !busy {
            out.icon_button(
                Rect {
                    x: ax,
                    y: cy,
                    w: 24.0,
                    h: 24.0,
                },
                IconKind::Retry,
                Action::Retry(card.config_id.clone()),
                false,
                visible.clone(),
                group,
            );
        }
        if collapsed {
            let mut x = if selected { width - 58.0 } else { width - 28.0 };
            let pills = card.pills();
            for (i, (text, tone)) in pills.into_iter().enumerate().rev() {
                let w = measure(&text, 12.0) + 14.0;
                x -= w;
                out.pills.push(Pill {
                    rect: Rect {
                        x,
                        y: cy + 2.0,
                        w,
                        h: 20.0,
                    },
                    text,
                    tone,
                    visibility: hidden.clone(),
                    key: (card.charts.len() == 1).then(|| format!("{}#0#{i}", card.id)),
                    card_id: Some(card.id.clone()),
                });
                x -= 6.0;
            }
        }
        cy += 26.0;
        if let Some(account) = &card.account {
            out.text(
                Rect {
                    x: 48.0,
                    y: cy,
                    w: width - 76.0,
                    h: 16.0,
                },
                account,
                11.0,
                false,
                Ink::Muted,
                Visibility::Always,
                group,
            );
            cy += 19.0;
        }
        if let Some(message) = &card.message {
            out.text(
                Rect {
                    x: 48.0,
                    y: cy + 5.0,
                    w: width - 76.0,
                    h: 32.0,
                },
                message,
                12.0,
                false,
                if card.error { Ink::Error } else { Ink::Muted },
                Visibility::Always,
                group,
            );
            cy += 37.0;
            if let Some(seconds) = status
                .retry_in
                .get(&card.config_id)
                .filter(|_| card.error && !busy)
            {
                out.text(
                    Rect {
                        x: 48.0,
                        y: cy,
                        w: width - 76.0,
                        h: 18.0,
                    },
                    if *seconds > 0 {
                        format!("Retrying {}", relative_time::time_left(*seconds, 0))
                    } else {
                        "Retrying soon".into()
                    },
                    11.0,
                    false,
                    Ink::Muted,
                    Visibility::Always,
                    group,
                );
                cy += 20.0;
            }
        }
        for notice in &card.notices {
            out.text(
                Rect {
                    x: 48.0,
                    y: cy + 4.0,
                    w: width - 76.0,
                    h: 20.0,
                },
                notice,
                11.0,
                false,
                if notice == "Usage limit reached" {
                    Ink::Error
                } else {
                    Ink::Muted
                },
                Visibility::Always,
                group,
            );
            cy += 24.0;
        }
        if let Some(err) = status
            .stale
            .get(&card.id)
            .or_else(|| status.stale.get(&card.config_id))
        {
            out.text(
                Rect {
                    x: 48.0,
                    y: cy + 4.0,
                    w: width - 76.0,
                    h: 20.0,
                },
                format!("Stale: {err}"),
                11.0,
                false,
                Ink::Warning,
                Visibility::Always,
                group,
            );
            cy += 24.0;
        }
        if !collapsed {
            for (ci, chart) in card.charts.iter().enumerate() {
                cy += 10.0;
                let row_details: Vec<Vec<String>> = chart
                    .windows
                    .iter()
                    .map(|w| detail_lines(w, now, &format_reset))
                    .collect();
                let rows_height: f32 = row_details
                    .iter()
                    .map(|lines| 22.0 + (lines.len() as f32) * 15.0)
                    .sum();
                let h = (rows_height + if chart.title.is_some() { 26.0 } else { 0.0 }).max(76.0);
                let ring_top = cy + (h - 76.0) / 2.0;
                for (i, w) in chart.windows.iter().take(4).enumerate() {
                    let inset = i as f32 * 8.0;
                    let elapsed = w.resets_at.zip(w.duration).and_then(|(reset, dur)| {
                        if dur <= 0 {
                            return None;
                        }
                        let f = 1.0 - (reset - now) as f64 / dur as f64;
                        (f > 0.0 && f < 1.0).then_some(f)
                    });
                    out.rings.push(Ring {
                        key: format!("{}#{ci}#{i}", card.id),
                        rect: Rect {
                            x: 32.0 + inset,
                            y: ring_top + inset,
                            w: 76.0 - 2.0 * inset,
                            h: 76.0 - 2.0 * inset,
                        },
                        percent: w.used,
                        elapsed,
                        color: card.color,
                        shade: i as f32 * 0.3,
                        card_id: Some(card.id.clone()),
                    });
                }
                out.text(
                    Rect {
                        x: 32.0,
                        y: ring_top,
                        w: 76.0,
                        h: 76.0,
                    },
                    chart
                        .center
                        .map(|n| format!("{n:.0}%"))
                        .unwrap_or_else(|| "--".into()),
                    12.0,
                    true,
                    Ink::Normal,
                    Visibility::Always,
                    group,
                );
                if let Some(last) = out.texts.last_mut() {
                    last.centered = true;
                    last.percent_key = Some(format!("{}#{ci}#0", card.id));
                }
                let mut ry = cy;
                if let Some(title) = &chart.title {
                    out.text(
                        Rect {
                            x: 124.0,
                            y: ry + 3.0,
                            w: width - 182.0,
                            h: 20.0,
                        },
                        title,
                        12.0,
                        true,
                        Ink::Normal,
                        Visibility::Always,
                        group,
                    );
                    if let Some(pin) = &chart.pin {
                        let selected = settings.pin.as_deref() == Some(pin.as_str());
                        out.icon_button(
                            Rect {
                                x: width - 52.0,
                                y: ry,
                                w: 24.0,
                                h: 24.0,
                            },
                            IconKind::Pin(selected),
                            Action::Pin(pin.clone()),
                            selected,
                            if selected {
                                Visibility::Always
                            } else {
                                visible.clone()
                            },
                            group,
                        );
                    }
                    ry += 26.0;
                }
                for (i, (row, lines)) in chart.windows.iter().zip(row_details.iter()).enumerate() {
                    let text = row.percent_text(false);
                    let pill_w = measure(&text, 12.0) + 14.0;
                    let pin = chart.row_pins.get(i).and_then(Option::as_ref);
                    let right = if pin.is_some() {
                        width - 58.0
                    } else {
                        width - 28.0
                    };
                    let pill = Rect {
                        x: right - pill_w,
                        y: ry,
                        w: pill_w,
                        h: 20.0,
                    };
                    out.text(
                        Rect {
                            x: 124.0,
                            y: ry + 2.0,
                            w: (pill.x - 132.0).max(30.0),
                            h: 20.0,
                        },
                        row.label.as_deref().unwrap_or("Usage"),
                        12.0,
                        false,
                        Ink::Normal,
                        Visibility::Always,
                        group,
                    );
                    out.pills.push(Pill {
                        rect: pill,
                        text,
                        tone: Tone::of(row.used),
                        visibility: Visibility::Always,
                        key: (i < 4).then(|| format!("{}#{ci}#{i}", card.id)),
                        card_id: Some(card.id.clone()),
                    });
                    if let Some(pin) = pin {
                        let selected = settings.pin.as_deref() == Some(pin.as_str());
                        out.icon_button(
                            Rect {
                                x: width - 52.0,
                                y: ry,
                                w: 24.0,
                                h: 24.0,
                            },
                            IconKind::Pin(selected),
                            Action::Pin(pin.clone()),
                            selected,
                            if selected {
                                Visibility::Always
                            } else {
                                visible.clone()
                            },
                            group,
                        );
                    }
                    for (li, line) in lines.iter().enumerate() {
                        out.text(
                            Rect {
                                x: 124.0,
                                y: ry + 21.0 + (li as f32) * 15.0,
                                w: width - 152.0,
                                h: 16.0,
                            },
                            line,
                            11.0,
                            false,
                            Ink::Muted,
                            Visibility::Always,
                            group,
                        );
                    }
                    ry += 22.0 + (lines.len() as f32) * 15.0;
                }
                cy += h;
            }
        }
        y = cy + pad;
        let rect = Rect {
            x: 12.0,
            y: top,
            w: width - 24.0,
            h: y - top,
        };
        out.boxes.push(BoxShape {
            rect,
            radius: 8.0,
            kind: BoxKind::Card,
            visibility: Visibility::Always,
            card_id: Some(card.id.clone()),
        });
        out.cards.push((card.id.clone(), rect));
        y += 8.0;
    }
    if cards.is_empty() {
        out.text(
            Rect {
                x: 24.0,
                y,
                w: width - 48.0,
                h: 26.0,
            },
            if settings.disabled.is_empty() {
                "All cards are hidden"
            } else {
                "All providers are off"
            },
            12.0,
            false,
            Ink::Muted,
            Visibility::Always,
            None,
        );
        y += 35.0;
    }
    for error in errors {
        out.text(
            Rect {
                x: 24.0,
                y,
                w: width - 48.0,
                h: 32.0,
            },
            error,
            11.0,
            false,
            Ink::Error,
            Visibility::Always,
            None,
        );
        y += 35.0;
    }
    out.boxes.push(BoxShape {
        rect: Rect {
            x: 12.0,
            y,
            w: width - 24.0,
            h: 1.0,
        },
        radius: 0.0,
        kind: BoxKind::Separator,
        visibility: Visibility::Always,
        card_id: None,
    });
    y += 8.0;
    let menu = |text: &str,
                action: Action,
                section: Option<(&str, bool)>,
                indented: bool,
                out: &mut Layout,
                y: &mut f32| {
        let r = Rect {
            x: 12.0,
            y: *y,
            w: width - 24.0,
            h: 29.0,
        };
        let x = if indented { 42.0 } else { 28.0 };
        out.text(
            Rect {
                x,
                y: *y + 5.0,
                w: width - x - 28.0,
                h: 22.0,
            },
            text,
            12.0,
            false,
            Ink::Normal,
            Visibility::Always,
            None,
        );
        if let Some((key, open)) = section {
            out.chevrons.push(Chevron {
                key: key.to_string(),
                rect: Rect {
                    x: width - 42.0,
                    y: *y + 3.0,
                    w: 22.0,
                    h: 23.0,
                },
                collapsed: !open,
                card_id: None,
            });
        }
        out.hits.push(Hit {
            rect: r,
            action,
            visibility: Visibility::Always,
            group: None,
        });
        *y += 29.0;
    };
    if status.busy.is_empty() {
        menu(
            "Refresh Now",
            Action::Refresh,
            None,
            false,
            &mut out,
            &mut y,
        );
        out.text(
            Rect {
                x: width - 77.0,
                y: y - 24.0,
                w: 52.0,
                h: 20.0,
            },
            "Ctrl+R",
            11.0,
            false,
            Ink::Muted,
            Visibility::Always,
            None,
        );
    } else {
        out.text(
            Rect {
                x: 28.0,
                y: y + 5.0,
                w: width - 56.0,
                h: 22.0,
            },
            "Refreshing…",
            12.0,
            false,
            Ink::Muted,
            Visibility::Always,
            None,
        );
        y += 29.0;
    }
    out.updated = Some(out.texts.len());
    let updated_line = if status.busy.is_empty() {
        match status
            .next_refresh_in
            .and_then(|s| relative_time::countdown(s, 0))
        {
            Some(cd) => format!("Updated {updated} · Next {cd}"),
            None => format!("Updated {updated}"),
        }
    } else {
        format!("Updated {updated}")
    };
    out.text(
        Rect {
            x: 28.0,
            y,
            w: width - 56.0,
            h: 18.0,
        },
        updated_line,
        11.0,
        false,
        Ink::Muted,
        Visibility::Always,
        None,
    );
    y += 20.0;
    let interval_label = |s: u64| {
        if s < 60 {
            format!("{s} s")
        } else {
            format!("{} min", s / 60)
        }
    };
    let interval_open = status.expanded_sections.contains(INTERVAL_SECTION);
    menu(
        &format!("Refresh Every {}", interval_label(settings.refresh_seconds)),
        Action::RefreshEvery,
        Some((INTERVAL_SECTION, interval_open)),
        false,
        &mut out,
        &mut y,
    );
    if interval_open {
        for secs in crate::schedule::Schedule::INTERVALS {
            let label = if secs == settings.refresh_seconds {
                format!("✓ {}", interval_label(secs))
            } else {
                format!("  {}", interval_label(secs))
            };
            menu(&label, Action::Interval(secs), None, true, &mut out, &mut y);
        }
    }
    let providers_open = status.expanded_sections.contains(PROVIDERS_SECTION);
    menu(
        "Providers",
        Action::Providers,
        Some((PROVIDERS_SECTION, providers_open)),
        false,
        &mut out,
        &mut y,
    );
    if providers_open {
        for (id, name, enabled) in &status.providers {
            let label = if *enabled {
                format!("✓ {name}")
            } else {
                format!("  {name}")
            };
            menu(
                &label,
                Action::ToggleProvider(id.clone()),
                None,
                true,
                &mut out,
                &mut y,
            );
        }
    }
    if !settings.hidden.is_empty() {
        let hidden_open = status.expanded_sections.contains(HIDDEN_SECTION);
        menu(
            "Hidden Cards",
            Action::Hidden,
            Some((HIDDEN_SECTION, hidden_open)),
            false,
            &mut out,
            &mut y,
        );
        if hidden_open {
            for id in &settings.hidden {
                let name = status
                    .hidden_names
                    .iter()
                    .find(|(hid, _)| hid == id)
                    .map(|(_, n)| n.as_str())
                    .unwrap_or(id.as_str());
                menu(
                    &format!("Show {name}"),
                    Action::ShowCard(id.clone()),
                    None,
                    true,
                    &mut out,
                    &mut y,
                );
            }
        }
    }
    menu(
        if settings.tray_mode == crate::settings_model::TrayMode::Cycle {
            "✓ Cycle Tray Icon"
        } else {
            "Cycle Tray Icon"
        },
        Action::CycleIcon,
        None,
        false,
        &mut out,
        &mut y,
    );
    menu(
        if settings.tray_mode == crate::settings_model::TrayMode::Urgent {
            "✓ Most Urgent"
        } else {
            "Most Urgent"
        },
        Action::MostUrgent,
        None,
        false,
        &mut out,
        &mut y,
    );
    menu(
        if login {
            "✓ Launch at Login"
        } else {
            "Launch at Login"
        },
        Action::Login,
        None,
        false,
        &mut out,
        &mut y,
    );
    menu(
        "Open Providers Folder…",
        Action::Folder,
        None,
        false,
        &mut out,
        &mut y,
    );
    for text in [
        format!("AI Usage {version}"),
        "Built with ♥ by g.akrp".into(),
    ] {
        out.text(
            Rect {
                x: 28.0,
                y,
                w: width - 56.0,
                h: 18.0,
            },
            text,
            11.0,
            false,
            Ink::Muted,
            Visibility::Always,
            None,
        );
        y += 20.0;
    }
    if hint {
        menu(
            "Keep icon visible in Taskbar settings · Dismiss",
            Action::DismissHint,
            None,
            false,
            &mut out,
            &mut y,
        );
    }
    menu("Quit AI Usage", Action::Quit, None, false, &mut out, &mut y);
    out.height = y + 8.0;
    out
}
