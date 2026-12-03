#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod draw;
#[cfg(test)]
mod panel_tests;
mod platform;
mod settings;

use ai_usage_core::{
    card_model::{self, Card, Run},
    card_order,
    config::ProviderConfig,
    mcp,
    motion::{Motion, PanelResize, SLIDE_DIP},
    panel_layout::{
        self, Action, Layout, Rect, Status, HIDDEN_SECTION, INTERVAL_SECTION, PROVIDERS_SECTION,
    },
    pixel_icon, relative_time,
    report::{Count, Meter, Report, Window},
    runner::{self, Cancellation},
    schedule::Schedule,
    settings_model::{Settings, TrayMode},
    snapshot, store,
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    ffi::c_void,
    path::PathBuf,
    sync::mpsc::{self, Receiver, SyncSender},
    thread::JoinHandle,
    time::Instant,
};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Graphics::{Dwm::*, Gdi::*},
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::*},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    },
};

const UPDATE: u32 = WM_APP + 1;
const TRAY: u32 = WM_APP + 2;
const SCHEDULE_TIMER: usize = 1;
/// Runs only while the flyout is open and something moves; killed as soon as nothing does.
const ANIMATION_TIMER: usize = 2;
/// Runs at 1 Hz only while the flyout is open to keep countdowns current; killed on close.
const COUNTDOWN_TIMER: usize = 3;
/// Runs at 3 s only while `TrayMode::Cycle` is active.
const TRAY_CYCLE_TIMER: usize = 4;
/// Runs at 16 ms only while a tray icon crossfade or opacity fade is active.
const TRAY_FADE_TIMER: usize = 5;
struct Completion {
    id: String,
    interval: u64,
    runs: Vec<Run>,
}
struct App {
    hwnd: HWND,
    tray: Option<platform::Tray>,
    painter: draw::Painter,
    configs: Vec<ProviderConfig>,
    runs: Vec<Run>,
    errors: Vec<String>,
    settings: Settings,
    folder: PathBuf,
    schedule: Schedule,
    tokens: HashMap<String, Cancellation>,
    workers: Vec<JoinHandle<()>>,
    tx: SyncSender<Completion>,
    rx: Receiver<Completion>,
    created: Instant,
    layout: Layout,
    layout_status: Status,
    resize: PanelResize,
    geometry: Option<(Rect, Rect, f32)>,
    native_bounds: Option<(i32, i32, i32, i32)>,
    visible: bool,
    scale: f32,
    scroll: f32,
    hover: Option<String>,
    hover_hit: Option<usize>,
    focus: Option<usize>,
    focus_pointer: Option<(i32, i32)>,
    expanded_sections: HashSet<String>,
    updated: String,
    demo: bool,
    taskbar_message: u32,
    motion: Motion,
    animating: bool,
    countdown: bool,
    tray_fading: bool,
    cycle_step: usize,
    manual_refresh: bool,
    /// Final window position while open; the open slide offsets `y` by `slide` pixels.
    place: (i32, i32),
    slide: f32,
    /// The slide offset the window currently has, in pixels.
    offset: i32,
}
impl App {
    fn new(demo: bool, folder: PathBuf) -> windows::core::Result<Self> {
        let providers_folder = folder.join("providers");
        let (configs, errors) = store::load(if demo { None } else { Some(&providers_folder) });
        let mut settings = settings::load(&folder);
        if demo && settings.collapsed.is_empty() {
            settings.collapsed.push("codex".into());
        }
        let runs = configs
            .iter()
            .map(|c| if demo { demo_run(c) } else { Run::loading(c) })
            .collect();
        let mut schedule = Schedule::default();
        schedule.set_interval(settings.refresh_seconds);
        let (tx, rx) = mpsc::sync_channel(2);
        Ok(Self {
            hwnd: HWND::default(),
            tray: None,
            painter: draw::Painter::new()?,
            configs,
            runs,
            errors,
            settings,
            folder,
            schedule,
            tokens: HashMap::new(),
            workers: Vec::new(),
            tx,
            rx,
            created: Instant::now(),
            layout: Layout::default(),
            layout_status: Status::default(),
            resize: PanelResize::default(),
            geometry: None,
            native_bounds: None,
            visible: false,
            scale: 1.0,
            scroll: 0.0,
            hover: None,
            hover_hit: None,
            focus: None,
            focus_pointer: None,
            expanded_sections: HashSet::new(),
            updated: platform::format_time(relative_time::now()),
            demo,
            taskbar_message: 0,
            motion: Motion::new(platform::reduced_motion()),
            animating: false,
            countdown: false,
            tray_fading: false,
            cycle_step: 0,
            manual_refresh: false,
            place: (0, 0),
            slide: 0.0,
            offset: 0,
        })
    }
    fn active_runs(&mut self) -> Vec<Run> {
        let available: Vec<_> = self
            .runs
            .iter()
            .filter(|r| !self.settings.disabled.contains(&r.config_id))
            .map(|r| r.id.clone())
            .collect();
        self.settings.order = card_order::reconcile(&self.settings.order, &available);
        let runs = self
            .settings
            .order
            .iter()
            .filter_map(|id| self.runs.iter().find(|r| &r.id == id))
            .cloned()
            .collect::<Vec<_>>();
        card_model::ensure_pin(&mut self.settings, &runs);
        runs
    }
    fn set_tray_fade(&mut self, needed: bool) {
        unsafe {
            if needed && !self.tray_fading {
                self.tray_fading = SetTimer(Some(self.hwnd), TRAY_FADE_TIMER, 16, None) != 0;
            } else if !needed && self.tray_fading {
                let _ = KillTimer(Some(self.hwnd), TRAY_FADE_TIMER);
                self.tray_fading = false;
            }
        }
    }
    fn sync_cycle_timer(&self) {
        unsafe {
            if self.settings.tray_mode == TrayMode::Cycle {
                let _ = SetTimer(
                    Some(self.hwnd),
                    TRAY_CYCLE_TIMER,
                    (pixel_icon::CYCLE_SECONDS * 1000) as u32,
                    None,
                );
            } else {
                let _ = KillTimer(Some(self.hwnd), TRAY_CYCLE_TIMER);
            }
        }
    }
    fn sync_schedule_timer(&self) {
        unsafe {
            let ms = (Schedule::tick_seconds(self.settings.refresh_seconds) * 1000) as u32;
            let _ = SetTimer(Some(self.hwnd), SCHEDULE_TIMER, ms, None);
        }
    }
    fn icon(&mut self, add: bool, cycled: bool) {
        let runs = self.active_runs();
        let pin = pixel_icon::select_pin(
            self.settings.tray_mode,
            &runs,
            self.settings.pin.as_deref(),
            &self.settings.order,
            &self.settings.hidden,
            self.cycle_step,
        );
        let spec = pixel_icon::icon_spec(&runs, pin.as_deref());
        let reduced = platform::reduced_motion();
        let fading = if let Some(tray) = &mut self.tray {
            tray.update_spec(&spec, self.scale, add, self.manual_refresh, cycled, reduced)
                .unwrap_or(false)
        } else {
            false
        };
        self.set_tray_fade(fading);
    }
    fn publish_snapshot(&mut self) {
        let runs = self.active_runs();
        let snap = snapshot::UsageSnapshot::from_runs_with_stale(
            &runs,
            |r| r.stale_error.as_deref(),
            relative_time::now(),
            self.settings.refresh_seconds,
        );
        let _ = snapshot::write_snapshot(&snapshot::snapshot_path(self.demo), &snap.encode());
    }
    fn save(&self) {
        let _ = settings::save(&self.folder, &self.settings);
    }
    fn rebuild(&mut self, max_width: f32) {
        self.hover_hit = None;
        let focused = self
            .focus
            .and_then(|i| self.layout.hits.get(i))
            .map(|h| h.action.clone());
        let runs = self.active_runs();
        let cards = runs
            .iter()
            .filter(|r| !self.settings.hidden.contains(&r.id))
            .map(Card::from_run)
            .collect::<Vec<_>>();
        let now_local = platform::local_date(relative_time::now());
        self.layout_status = self.status();
        self.layout = panel_layout::layout(
            &cards,
            &self.settings,
            &self.errors,
            &self.layout_status,
            &self.updated,
            env!("CARGO_PKG_VERSION"),
            !self.demo && platform::login_enabled(),
            !self.settings.overflow_hint_dismissed,
            max_width,
            |s, size| self.painter.measure(s, size),
            |epoch| {
                let (Some(reset), Some(now_d)) = (platform::local_date(epoch), now_local) else {
                    return platform::format_date(epoch);
                };
                let time = platform::format_time(epoch);
                relative_time::format_reset(
                    relative_time::LocalDate {
                        year: reset.year as i32,
                        month: reset.month as u8,
                        day: reset.day as u8,
                        weekday: reset.weekday as u8,
                    },
                    relative_time::LocalDate {
                        year: now_d.year as i32,
                        month: now_d.month as u8,
                        day: now_d.day as u8,
                        weekday: now_d.weekday as u8,
                    },
                    &time,
                )
            },
        );
        self.focus = focused.and_then(|a| self.layout.hits.iter().position(|h| h.action == a));
    }
    fn now_ms(&self) -> f64 {
        self.created.elapsed().as_secs_f64() * 1000.0
    }
    fn status(&self) -> Status {
        let now = relative_time::now();
        let enabled_ids: Vec<&str> = self
            .configs
            .iter()
            .filter(|c| !self.settings.disabled.contains(&c.id))
            .map(|c| c.id.as_str())
            .collect();
        let next_refresh_in = if self.demo {
            None
        } else {
            self.schedule
                .next_deadline(enabled_ids)
                .map(|d| (d - now).max(0))
        };
        let mut stale = HashMap::new();
        for r in &self.runs {
            if let Some(err) = &r.stale_error {
                stale.insert(r.id.clone(), err.clone());
            }
        }
        let mut status = Status {
            stale,
            next_refresh_in,
            expanded_sections: self.expanded_sections.clone(),
            providers: self
                .configs
                .iter()
                .map(|c| {
                    (
                        c.id.clone(),
                        c.name.clone(),
                        !self.settings.disabled.contains(&c.id),
                    )
                })
                .collect(),
            hidden_names: self
                .settings
                .hidden
                .iter()
                .map(|id| {
                    let name = self
                        .runs
                        .iter()
                        .find(|r| &r.id == id)
                        .map_or_else(|| id.clone(), |r| r.name.clone());
                    (id.clone(), name)
                })
                .collect(),
            ..Default::default()
        };
        for c in &self.configs {
            if self.schedule.running(&c.id) {
                status.busy.insert(c.id.clone());
            }
            if let Some(seconds) = self.schedule.retry_in(&c.id, now) {
                status.retry_in.insert(c.id.clone(), seconds);
            }
        }
        status
    }
    /// Advances the open slide and repaints; keeps the animation timer running exactly while
    /// the open flyout has something moving.
    fn animate(&mut self) {
        let now = self.now_ms();
        if self.visible {
            self.resize.frame(now);
            let bounds = self.resize.displayed().unwrap_or_default();
            self.place = (bounds.x.round() as i32, bounds.y.round() as i32);
            let (x, y) = self.place;
            let offset =
                (self.slide * (1.0 - self.motion.open_progress(now) as f32)).round() as i32;
            let work = self.geometry.map(|(_, work, _)| work).unwrap_or(bounds);
            let y = (y + offset).clamp(work.y as i32, (work.y + work.h - bounds.h).round() as i32);
            let native = (x, y, bounds.w.round() as i32, bounds.h.round() as i32);
            self.offset = offset;
            if self.native_bounds != Some(native) {
                unsafe {
                    if SetWindowPos(
                        self.hwnd,
                        None,
                        x,
                        y,
                        native.2,
                        native.3,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    )
                    .is_ok()
                    {
                        // WM_SIZE is synchronous while App is borrowed, so resize the target here.
                        if self
                            .native_bounds
                            .is_none_or(|old| (old.2, old.3) != (native.2, native.3))
                        {
                            self.painter.resize(native.2 as u32, native.3 as u32);
                        }
                        self.native_bounds = Some(native);
                    }
                }
            }
            self.ensure_focus_visible(now);
            self.repaint();
        }
        let spinning = self.schedule.any_running() && !platform::reduced_motion();
        let needed =
            self.visible && (self.resize.active(now) || self.motion.active(now) || spinning);
        unsafe {
            if needed && !self.animating {
                self.animating = SetTimer(Some(self.hwnd), ANIMATION_TIMER, 16, None) != 0;
            } else if !needed && self.animating {
                let _ = KillTimer(Some(self.hwnd), ANIMATION_TIMER);
                self.animating = false;
            }
        }
    }
    fn work_area(&self, anchor: Rect) -> RECT {
        unsafe {
            let monitor = MonitorFromPoint(
                POINT {
                    x: anchor.x as i32,
                    y: anchor.y as i32,
                },
                MONITOR_DEFAULTTONEAREST,
            );
            let mut info = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(monitor, &mut info).as_bool() {
                info.rcWork
            } else {
                RECT {
                    left: 0,
                    top: 0,
                    right: GetSystemMetrics(SM_CXSCREEN),
                    bottom: GetSystemMetrics(SM_CYSCREEN),
                }
            }
        }
    }
    fn show(&mut self) {
        let opening = !self.visible;
        let reduced = platform::reduced_motion();
        self.motion.set_reduced(reduced);
        if opening {
            self.motion.open(self.now_ms());
        }
        unsafe {
            let anchor = self
                .tray
                .as_ref()
                .map(platform::Tray::anchor)
                .unwrap_or_default();
            let area = self.work_area(anchor);
            let work = Rect {
                x: area.left as f32,
                y: area.top as f32,
                w: (area.right - area.left) as f32,
                h: (area.bottom - area.top) as f32,
            };
            for _ in 0..2 {
                self.rebuild(work.w / self.scale - 16.0);
                let pos = panel_layout::position(
                    anchor,
                    work,
                    (self.layout.width * self.scale).ceil(),
                    (self.layout.height * self.scale).ceil(),
                );
                // Slide in from the taskbar side: upward when the flyout sits above the icon.
                self.slide = SLIDE_DIP * self.scale * if pos.y < anchor.y { 1.0 } else { -1.0 };
                let environment = (anchor, work, self.scale);
                let changed = self.geometry != Some(environment);
                if changed && !opening {
                    self.slide = 0.0;
                }
                self.geometry = Some(environment);
                self.resize
                    .retarget(pos, self.now_ms(), opening || reduced || changed);
                self.scroll = self
                    .scroll
                    .min((self.layout.height - pos.h / self.scale).max(0.0));
                self.visible = true;
                self.animate();
                let scale = GetDpiForWindow(self.hwnd) as f32 / 96.0;
                if scale > 0.0 && (scale - self.scale).abs() > 0.01 {
                    self.scale = scale;
                    self.painter.target = None;
                    self.icon(false, false);
                } else {
                    break;
                }
            }
            self.visible = true;
            if opening {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                let _ = SetForegroundWindow(self.hwnd);
                let _ = SetFocus(Some(self.hwnd));
            }
        }
        let now_ms = self.now_ms();
        let targets = self
            .layout
            .rings
            .iter()
            .map(|r| (r.key.clone(), r.percent))
            .collect::<Vec<_>>();
        self.motion.rings(&targets, now_ms);
        let chevrons = self
            .layout
            .chevrons
            .iter()
            .map(|c| (c.key.clone(), c.collapsed))
            .collect::<Vec<_>>();
        self.motion.chevrons(&chevrons, now_ms);
        let cards = self
            .layout
            .cards
            .iter()
            .map(|(id, r)| (id.clone(), r.y))
            .collect::<Vec<_>>();
        self.motion.cards(&cards, now_ms);
        if !self.countdown {
            unsafe {
                self.countdown = SetTimer(Some(self.hwnd), COUNTDOWN_TIMER, 1000, None) != 0;
            }
        }
        self.repaint();
        self.animate();
    }
    fn hide(&mut self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            if self.countdown {
                let _ = KillTimer(Some(self.hwnd), COUNTDOWN_TIMER);
                self.countdown = false;
            }
        }
        self.visible = false;
        self.animate();
        self.hover = None;
        self.hover_hit = None;
        self.focus = None;
        self.expanded_sections.clear();
        self.painter.target = None;
    }
    fn repaint(&self) {
        unsafe {
            let _ = InvalidateRect(Some(self.hwnd), None, false);
        }
    }
    fn client_size(&self) -> (u32, u32) {
        let mut r = RECT::default();
        unsafe {
            let _ = GetClientRect(self.hwnd, &mut r);
        }
        (
            (r.right - r.left).max(1) as u32,
            (r.bottom - r.top).max(1) as u32,
        )
    }
    fn max_scroll(&self) -> f32 {
        (self.layout.height - self.resize.target().h / self.scale).max(0.0)
    }
    fn ensure_focus_visible(&mut self, now: f64) {
        let Some(hit) = self.focus.and_then(|i| self.layout.hits.get(i)) else {
            return;
        };
        let y = hit.rect.y
            + hit
                .group
                .as_deref()
                .map_or(0.0, |id| self.card_offset(id, now));
        let bottom = y + hit.rect.h;
        let height = (self.client_size().1 as f32).min(self.resize.target().h) / self.scale;
        // Include the moving card so the focus outline stays visible throughout shrink/reflow.
        let max_scroll = (self.layout.height.max(bottom + 8.0) - height).max(0.0);
        self.scroll = self.scroll.min(max_scroll);
        if y < self.scroll + 8.0 {
            self.scroll = (y - 8.0).max(0.0);
        }
        if bottom > self.scroll + height - 8.0 {
            self.scroll = (bottom - height + 8.0).clamp(0.0, max_scroll);
        }
    }
    fn refresh_countdown(&mut self) {
        let timed = self.runs.iter().any(|r| {
            r.result.as_ref().is_some_and(|result| {
                result.as_ref().is_ok_and(|report| {
                    report
                        .meters
                        .iter()
                        .any(|m| m.windows.iter().any(|w| w.resets_at.is_some()))
                })
            })
        });
        if self.visible && (timed || self.status() != self.layout_status) {
            self.show();
        }
    }
    fn card_offset(&self, id: &str, now: f64) -> f32 {
        self.layout
            .cards
            .iter()
            .find(|(key, _)| key == id)
            .map_or(0.0, |(_, r)| self.motion.card_offset(id, now, r.y))
    }
    fn hit_at(&self, x: f32, y: f32, hover: Option<&str>, now: f64) -> Option<usize> {
        let (w, h) = self.client_size();
        if x < 0.0
            || x >= w as f32 / self.scale
            || y < self.scroll
            || y >= self.scroll + h as f32 / self.scale
        {
            return None;
        }
        self.layout
            .hits
            .iter()
            .enumerate()
            .rev()
            .find(|(_, hit)| {
                let offset = hit
                    .group
                    .as_deref()
                    .map_or(0.0, |id| self.card_offset(id, now));
                hit.rect.contains(x, y - offset) && hit.visibility.shown(hover)
            })
            .map(|(i, _)| i)
    }
    fn current_hover(&self) -> Option<&str> {
        self.focus
            .and_then(|i| self.layout.hits.get(i))
            .and_then(|h| h.group.as_deref())
            .or(self.hover.as_deref())
    }
    fn tick(&mut self) {
        if self.demo {
            return;
        }
        let now = relative_time::now();
        let mut started = false;
        for config in &self.configs {
            if self.settings.disabled.contains(&config.id)
                || !self.schedule.reserve(&config.id, now)
            {
                continue;
            }
            started = true;
            let config = config.clone();
            let tx = self.tx.clone();
            let handle = self.hwnd.0 as usize;
            let token = Cancellation::default();
            self.tokens.insert(config.id.clone(), token.clone());
            self.workers.push(std::thread::spawn(move || {
                let runs = runner::run(&config, &token);
                let _ = tx.send(Completion {
                    id: config.id,
                    interval: config.interval,
                    runs,
                });
                unsafe {
                    let _ = PostMessageW(
                        Some(HWND(handle as *mut c_void)),
                        UPDATE,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
            }));
        }
        self.workers.retain(|w| !w.is_finished());
        if started && self.visible {
            self.show();
        }
    }
    fn complete(&mut self) {
        let now = relative_time::now();
        while let Ok(result) = self.rx.try_recv() {
            self.tokens.remove(&result.id);
            let ok = result
                .runs
                .iter()
                .all(|r| r.result.as_ref().is_some_and(Result::is_ok));
            self.schedule.finish(&result.id, now, result.interval, ok);
            let cancelled = result.runs.iter().any(|r| {
                r.result
                    .as_ref()
                    .is_some_and(|v| v.as_ref().is_err_and(|e| e.contains("cancelled")))
            });
            if !cancelled
                && self.configs.iter().any(|c| c.id == result.id)
                && !self.settings.disabled.contains(&result.id)
            {
                let prev: Vec<Run> = self
                    .runs
                    .iter()
                    .filter(|r| r.config_id == result.id)
                    .cloned()
                    .collect();
                let merged = Run::merging(&prev, result.runs);
                let resets: Vec<i64> = merged
                    .iter()
                    .filter_map(|r| r.result.as_ref()?.as_ref().ok())
                    .flat_map(|rep| rep.meters.iter())
                    .flat_map(|m| m.windows.iter())
                    .filter_map(|w| w.resets_at)
                    .collect();
                self.schedule.set_resets(&result.id, resets);
                self.runs.retain(|r| r.config_id != result.id);
                self.runs.extend(merged);
                self.updated = platform::format_time(now);
                if self.visible {
                    self.motion.flash_updated(self.now_ms());
                }
            }
        }
        self.tick();
        if self.manual_refresh && !self.schedule.any_running() {
            self.manual_refresh = false;
        }
        self.publish_snapshot();
        self.icon(false, false);
        self.save();
        if self.visible {
            self.show();
        }
    }
    fn refresh(&mut self) {
        if self.demo {
            self.runs = self.configs.iter().map(demo_run).collect();
            self.updated = platform::format_time(relative_time::now());
            self.publish_snapshot();
        } else {
            let (configs, errors) = store::load(Some(&self.folder.join("providers")));
            self.configs = configs;
            self.errors = errors;
            self.runs
                .retain(|r| self.configs.iter().any(|c| c.id == r.config_id));
            for c in &self.configs {
                if !self.runs.iter().any(|r| r.config_id == c.id) {
                    self.runs.push(Run::loading(c));
                }
            }
            self.schedule.refresh();
            self.tick();
            self.manual_refresh = self.schedule.any_running();
        }
        self.icon(false, false);
        if self.visible {
            self.show();
        }
    }
    /// Re-lays out the open flyout in place, keeping keyboard focus on the same action.
    fn update_in_place(&mut self, focused: Option<Action>) {
        if !self.visible {
            return;
        }
        self.show();
        self.focus = focused.and_then(|a| self.layout.hits.iter().position(|h| h.action == a));
        self.ensure_focus_visible(self.now_ms());
        self.repaint();
    }
    fn action(&mut self, action: Action) {
        let focused = self
            .focus
            .and_then(|i| self.layout.hits.get(i))
            .map(|h| h.action.clone());
        match action {
            Action::Pin(pin) => {
                self.settings.pin = Some(pin);
                self.settings.tray_mode = TrayMode::Pinned;
                self.sync_cycle_timer();
                self.icon(false, false);
                self.update_in_place(focused);
            }
            Action::Hide(id) => {
                Settings::toggle(&mut self.settings.hidden, &id);
                self.icon(false, false);
                self.update_in_place(focused);
            }
            Action::Collapse(id) => {
                Settings::toggle(&mut self.settings.collapsed, &id);
                self.update_in_place(focused);
            }
            Action::Move(id, step) => {
                card_order::move_visible(
                    &mut self.settings.order,
                    &id,
                    step,
                    &self.settings.hidden,
                );
                self.icon(false, false);
                self.update_in_place(focused);
            }
            Action::Retry(id) => {
                self.schedule.retry(&id);
                self.tick();
                self.update_in_place(focused);
            }
            Action::Refresh => self.refresh(),
            Action::RefreshEvery => {
                if !self.expanded_sections.remove(INTERVAL_SECTION) {
                    self.expanded_sections.insert(INTERVAL_SECTION.into());
                }
                self.update_in_place(focused);
            }
            Action::Interval(seconds) => {
                self.settings.refresh_seconds = seconds;
                self.schedule.set_interval(seconds);
                self.sync_schedule_timer();
                self.update_in_place(focused);
            }
            Action::Providers => {
                if !self.expanded_sections.remove(PROVIDERS_SECTION) {
                    self.expanded_sections.insert(PROVIDERS_SECTION.into());
                }
                self.update_in_place(focused);
            }
            Action::ToggleProvider(id) => {
                Settings::toggle(&mut self.settings.disabled, &id);
                if self.settings.disabled.iter().any(|s| s == &id) {
                    if let Some(token) = self.tokens.get(&id) {
                        token.cancel();
                    }
                } else {
                    self.schedule.refresh();
                    self.tick();
                }
                self.icon(false, false);
                self.update_in_place(focused);
            }
            Action::Hidden => {
                if !self.expanded_sections.remove(HIDDEN_SECTION) {
                    self.expanded_sections.insert(HIDDEN_SECTION.into());
                }
                self.update_in_place(focused);
            }
            Action::ShowCard(id) => {
                self.settings.hidden.retain(|s| s != &id);
                self.icon(false, false);
                self.update_in_place(focused);
            }
            Action::CycleIcon => {
                self.settings.tray_mode = if self.settings.tray_mode == TrayMode::Cycle {
                    TrayMode::Pinned
                } else {
                    TrayMode::Cycle
                };
                self.cycle_step = 0;
                self.sync_cycle_timer();
                self.icon(false, false);
                self.update_in_place(focused);
            }
            Action::MostUrgent => {
                self.settings.tray_mode = if self.settings.tray_mode == TrayMode::Urgent {
                    TrayMode::Pinned
                } else {
                    TrayMode::Urgent
                };
                self.sync_cycle_timer();
                self.icon(false, false);
                self.update_in_place(focused);
            }
            Action::Login => {
                if !self.demo && platform::set_login(!platform::login_enabled()).is_err() {
                    self.errors.push("Could not update Launch at Login".into());
                }
                self.update_in_place(focused);
            }
            Action::Folder => {
                platform::open_folder(&self.folder.join("providers"));
                self.hide();
            }
            Action::Quit => unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            },
            Action::DismissHint => {
                self.settings.overflow_hint_dismissed = true;
                self.show();
            }
        }
        self.save();
    }
    fn popup(&mut self) {
        unsafe {
            struct Menu(HMENU);
            impl Drop for Menu {
                fn drop(&mut self) {
                    unsafe {
                        let _ = DestroyMenu(self.0);
                    }
                }
            }
            let Ok(raw) = CreatePopupMenu() else {
                return;
            };
            let menu = Menu(raw);
            let mut commands = Vec::<(u32, Action)>::new();
            let add = |menu: HMENU,
                       text: &str,
                       action: Action,
                       checked: bool,
                       commands: &mut Vec<(u32, Action)>| {
                let id = 100 + commands.len() as u32;
                let text = platform::wide(&text.replace('&', "&&"));
                let _ = AppendMenuW(
                    menu,
                    MF_STRING | if checked { MF_CHECKED } else { MF_UNCHECKED },
                    id as usize,
                    PCWSTR(text.as_ptr()),
                );
                commands.push((id, action));
            };
            add(menu.0, "Refresh Now", Action::Refresh, false, &mut commands);
            if let Ok(sub) = CreatePopupMenu() {
                for c in &self.configs {
                    add(
                        sub,
                        &c.name,
                        Action::ToggleProvider(c.id.clone()),
                        !self.settings.disabled.contains(&c.id),
                        &mut commands,
                    );
                }
                let _ = AppendMenuW(menu.0, MF_POPUP, sub.0 as usize, w!("Providers"));
            }
            if !self.settings.hidden.is_empty() {
                if let Ok(sub) = CreatePopupMenu() {
                    for id in &self.settings.hidden {
                        let name = self
                            .runs
                            .iter()
                            .find(|r| &r.id == id)
                            .map(|r| r.name.as_str())
                            .unwrap_or(id);
                        add(
                            sub,
                            &format!("Show {name}"),
                            Action::ShowCard(id.clone()),
                            false,
                            &mut commands,
                        );
                    }
                    let _ = AppendMenuW(menu.0, MF_POPUP, sub.0 as usize, w!("Hidden Cards"));
                }
            }
            add(
                menu.0,
                "Launch at Login",
                Action::Login,
                !self.demo && platform::login_enabled(),
                &mut commands,
            );
            add(
                menu.0,
                "Open Providers Folder…",
                Action::Folder,
                false,
                &mut commands,
            );
            let version = platform::wide(&format!("AI Usage {}", env!("CARGO_PKG_VERSION")));
            let _ = AppendMenuW(menu.0, MF_STRING | MF_DISABLED, 0, PCWSTR(version.as_ptr()));
            add(menu.0, "Quit AI Usage", Action::Quit, false, &mut commands);
            let mut pos = POINT::default();
            let _ = GetCursorPos(&mut pos);
            let _ = SetForegroundWindow(self.hwnd);
            let selected = TrackPopupMenuEx(
                menu.0,
                (TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON).0,
                pos.x,
                pos.y,
                self.hwnd,
                None,
            )
            .0 as u32;
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            if let Some((_, action)) = commands.into_iter().find(|(id, _)| *id == selected) {
                self.action(action);
            }
        }
    }
    fn keyboard(&mut self, key: u32) {
        let mut pointer = POINT::default();
        if unsafe { GetCursorPos(&mut pointer) }.is_ok() {
            self.focus_pointer = Some((pointer.x, pointer.y));
        }
        if key == 27 {
            self.hide();
            return;
        }
        if key == 116 || (key == 0x52 && unsafe { GetKeyState(17) } < 0) {
            self.refresh();
            return;
        }
        if key == 9 && !self.layout.hits.is_empty() {
            let back = unsafe { GetKeyState(16) } < 0;
            let n = self.layout.hits.len();
            self.focus = Some(match self.focus {
                None => 0,
                Some(i) => {
                    if back {
                        (i + n - 1) % n
                    } else {
                        (i + 1) % n
                    }
                }
            });
            self.ensure_focus_visible(self.now_ms());
            self.repaint();
        }
        if key == 13 || key == 32 {
            if let Some(action) = self
                .focus
                .and_then(|i| self.layout.hits.get(i))
                .map(|h| h.action.clone())
            {
                self.action(action);
            }
        }
    }
}
impl Drop for App {
    fn drop(&mut self) {
        for token in self.tokens.values() {
            token.cancel();
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
        self.save();
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == WM_NCCREATE {
        let create = &*(lparam.0 as *const CREATESTRUCTW);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, create.lpCreateParams as isize);
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    if message == WM_CLOSE {
        let _ = DestroyWindow(hwnd);
        return LRESULT(0);
    }
    if message == WM_DESTROY {
        let _ = KillTimer(Some(hwnd), SCHEDULE_TIMER);
        let _ = KillTimer(Some(hwnd), ANIMATION_TIMER);
        let _ = KillTimer(Some(hwnd), COUNTDOWN_TIMER);
        let _ = KillTimer(Some(hwnd), TRAY_CYCLE_TIMER);
        let _ = KillTimer(Some(hwnd), TRAY_FADE_TIMER);
        PostQuitMessage(0);
        return LRESULT(0);
    }
    if message == WM_NCDESTROY {
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
        return DefWindowProcW(hwnd, message, wparam, lparam);
    }
    let pointer = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const RefCell<App>;
    let Some(cell) = pointer.as_ref() else {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    };
    let Ok(mut app) = cell.try_borrow_mut() else {
        return DefWindowProcW(hwnd, message, wparam, lparam);
    };
    if message == app.taskbar_message && message != 0 {
        app.icon(true, false);
        return LRESULT(0);
    }
    match message {
        UPDATE => {
            app.complete();
            LRESULT(0)
        }
        TRAY => {
            let code = (lparam.0 as u32) & 0xffff;
            if code == WM_CONTEXTMENU || code == WM_RBUTTONUP {
                app.popup();
            } else if ai_usage_core::tray_event::activates_panel(lparam.0) {
                if app.visible {
                    app.hide();
                } else {
                    app.show();
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == ANIMATION_TIMER {
                app.animate();
            } else if wparam.0 == COUNTDOWN_TIMER {
                app.refresh_countdown();
            } else if wparam.0 == TRAY_CYCLE_TIMER {
                app.cycle_step = app.cycle_step.wrapping_add(1);
                app.icon(false, true);
            } else if wparam.0 == TRAY_FADE_TIMER {
                let fading = app
                    .tray
                    .as_mut()
                    .and_then(|t| t.tick_animation().ok())
                    .unwrap_or(false);
                app.set_tray_fade(fading);
            } else {
                app.tick();
                app.refresh_countdown();
            }
            LRESULT(0)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            let mut paint = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut paint);
            let pixels = app.client_size();
            let hover = app.current_hover().map(str::to_string);
            let layout = app.layout.clone();
            let scale = app.scale;
            let scroll = app.scroll;
            let focus = app.focus;
            let hover_hit = app.hover_hit;
            let now = app.now_ms();
            let motion = std::mem::take(&mut app.motion);
            {
                let ring = |r: &panel_layout::Ring| motion.ring_value(&r.key, now, r.percent);
                let chevron =
                    |c: &panel_layout::Chevron| motion.chevron_turn(&c.key, now, c.collapsed);
                let percent = |key: &str, text: &str| motion.percent_text(key, now, text);
                let card_offset = |card_id: Option<&str>| {
                    let Some(id) = card_id else {
                        return 0.0;
                    };
                    let Some((_, r)) = layout.cards.iter().find(|(cid, _)| cid == id) else {
                        return 0.0;
                    };
                    motion.card_offset(id, now, r.y)
                };
                let frame = draw::Frame {
                    opacity: motion.open_progress(now) as f32,
                    glow: motion.updated_glow(now) as f32,
                    spin: (!platform::reduced_motion())
                        .then(|| ((now / 800.0) % 1.0 * std::f64::consts::TAU) as f32),
                    ring: &ring,
                    chevron: &chevron,
                    percent: &percent,
                    card_offset: &card_offset,
                };
                let _ = app.painter.paint(
                    hwnd,
                    pixels,
                    scale,
                    &layout,
                    scroll,
                    hover.as_deref(),
                    focus,
                    hover_hit,
                    platform::dark(),
                    &frame,
                );
            }
            app.motion = motion;
            let _ = EndPaint(hwnd, &paint);
            LRESULT(0)
        }
        WM_SIZE => {
            let width = (lparam.0 as u32) & 0xffff;
            let height = (lparam.0 as u32 >> 16) & 0xffff;
            if width > 0 && height > 0 {
                app.painter.resize(width, height);
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let mut pointer = POINT::default();
            // Native resizing can synthesize mouse moves under a stationary pointer.
            if app.focus.is_some()
                && GetCursorPos(&mut pointer).is_ok()
                && app.focus_pointer == Some((pointer.x, pointer.y))
            {
                return LRESULT(0);
            }
            let x = ((lparam.0 as u32 & 0xffff) as i16) as f32 / app.scale;
            let y = ((lparam.0 as u32 >> 16) as i16) as f32 / app.scale + app.scroll;
            let now = app.now_ms();
            let hover = app
                .layout
                .cards
                .iter()
                .find(|(id, r)| r.contains(x, y - app.card_offset(id, now)))
                .map(|(id, _)| id.clone());
            let hover_hit = app.hit_at(x, y, hover.as_deref(), now);
            if app.hover != hover || app.hover_hit != hover_hit || app.focus.is_some() {
                app.hover = hover;
                app.hover_hit = hover_hit;
                app.focus = None;
                app.repaint();
            }
            let mut track = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut track);
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            app.hover = None;
            app.hover_hit = None;
            app.repaint();
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let x = ((lparam.0 as u32 & 0xffff) as i16) as f32 / app.scale;
            let y = ((lparam.0 as u32 >> 16) as i16) as f32 / app.scale + app.scroll;
            let action = app
                .hit_at(x, y, app.current_hover(), app.now_ms())
                .and_then(|i| app.layout.hits.get(i))
                .map(|h| h.action.clone());
            if let Some(action) = action {
                app.action(action);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            app.hover_hit = None;
            let delta = ((wparam.0 >> 16) as u16) as i16;
            app.scroll = (app.scroll - delta as f32 / 120.0 * 70.0).clamp(0.0, app.max_scroll());
            app.repaint();
            LRESULT(0)
        }
        WM_KEYDOWN => {
            app.keyboard(wparam.0 as u32);
            LRESULT(0)
        }
        WM_ACTIVATE => {
            if wparam.0 & 0xffff == 0 && app.visible && !app.demo {
                app.hide();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            app.scale = (wparam.0 & 0xffff) as f32 / 96.0;
            app.painter.target = None;
            app.geometry = None;
            app.native_bounds = None;
            app.icon(false, false);
            if app.visible {
                app.show();
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DISPLAYCHANGE => {
            app.painter.target = None;
            app.geometry = None;
            app.icon(false, false);
            if app.visible {
                app.show();
            }
            LRESULT(0)
        }
        WM_QUERYENDSESSION => LRESULT(1),
        WM_ENDSESSION => {
            if wparam.0 != 0 {
                let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, message, wparam, lparam),
    }
}
fn demo_run(config: &ProviderConfig) -> Run {
    let now = relative_time::now();
    let window =
        |id: &str, label: Option<&str>, percent: f64, after: i64, duration: Option<i64>| Window {
            id: id.into(),
            label: label.map(str::to_string),
            used: Some(percent),
            resets_at: Some(now + after),
            duration,
            count: None,
        };
    let mut run = Run::loading(config);
    let meters = match config.id.as_str() {
        "claude" => vec![Meter {
            id: "plan".into(),
            label: "Plan".into(),
            windows: vec![
                window("five_hour", Some("Session"), 42.0, 7200, Some(18000)),
                window("seven_day", Some("Weekly"), 67.0, 4 * 86400, Some(604800)),
            ],
        }],
        "codex" => vec![Meter {
            id: "codex".into(),
            label: "Codex".into(),
            windows: vec![
                window("primary", Some("Session"), 26.0, 14400, Some(18000)),
                window("secondary", Some("Weekly"), 82.0, 2 * 86400, Some(604800)),
            ],
        }],
        "antigravity" => vec![
            Meter {
                id: "Gemini Models".into(),
                label: "Gemini Models".into(),
                windows: vec![
                    window("five_hour", Some("Five Hour"), 63.0, 10800, Some(18000)),
                    window("weekly", Some("Weekly"), 7.0, 4 * 86400, Some(604800)),
                ],
            },
            Meter {
                id: "Claude and GPT models".into(),
                label: "Claude and GPT models".into(),
                windows: vec![window(
                    "weekly",
                    Some("Weekly"),
                    92.0,
                    4 * 86400,
                    Some(604800),
                )],
            },
        ],
        _ => {
            run.id = "copilot:sample-account".into();
            run.account = Some("sample-account".into());
            let mut w = window("current", None, 18.0, 21 * 86400, None);
            w.count = Some(Count {
                used: 54.0,
                limit: 300.0,
                unit: None,
            });
            vec![Meter {
                id: "premium_interactions".into(),
                label: "Premium Interactions".into(),
                windows: vec![w],
            }]
        }
    };
    run.result = Some(Ok(Report {
        plan: match config.id.as_str() {
            "claude" => Some("max".into()),
            "codex" => Some("plus".into()),
            "copilot" => Some("pro".into()),
            _ => None,
        },
        available: None,
        access: None,
        meters,
    }));
    run
}
fn gui(demo: bool) -> windows::core::Result<()> {
    unsafe {
        let name = if demo {
            w!("Local\\g.akrp.AIUsage.Windows.Demo")
        } else {
            w!("Local\\g.akrp.AIUsage.Windows")
        };
        let mutex = ai_usage_core::process::Handle(CreateMutexW(None, false, name)?);
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        struct Com;
        impl Drop for Com {
            fn drop(&mut self) {
                unsafe {
                    CoUninitialize();
                }
            }
        }
        let _com = Com;
        let module = GetModuleHandleW(None)?;
        let class = w!("AIUsageWindowsNative");
        let wc = WNDCLASSW {
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(window_proc),
            hInstance: module.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: class,
            ..Default::default()
        };
        if RegisterClassW(&wc) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let app = Box::new(RefCell::new(App::new(demo, settings::folder(demo))?));
        let extended = if demo {
            WS_EX_APPWINDOW | WS_EX_TOPMOST
        } else {
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST
        };
        let hwnd = CreateWindowExW(
            extended,
            class,
            w!("AI Usage"),
            WS_POPUP,
            0,
            0,
            320,
            600,
            None,
            None,
            Some(module.into()),
            Some((&*app as *const RefCell<App>).cast()),
        )?;
        let preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            (&preference as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            std::mem::size_of_val(&preference) as u32,
        );
        let tick_ms = {
            let mut app = app.borrow_mut();
            app.hwnd = hwnd;
            app.scale = (GetDpiForWindow(hwnd) as f32 / 96.0).max(1.0);
            app.taskbar_message = RegisterWindowMessageW(w!("TaskbarCreated"));
            app.tray = Some(platform::Tray::new(hwnd, TRAY));
            app.icon(true, false);
            app.sync_cycle_timer();
            if demo {
                app.publish_snapshot();
                app.show();
            } else {
                app.tick();
            }
            (Schedule::tick_seconds(app.settings.refresh_seconds) * 1000) as u32
        };
        if SetTimer(Some(hwnd), SCHEDULE_TIMER, tick_ms, None) == 0 {
            let _ = DestroyWindow(hwnd);
            return Err(windows::core::Error::from_thread());
        }
        let mut message = MSG::default();
        loop {
            let result = GetMessageW(&mut message, None, 0, 0).0;
            if result <= 0 {
                break;
            }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        drop(app);
        drop(mutex);
        Ok(())
    }
}
fn main() {
    std::panic::set_hook(Box::new(|_| {
        let dir = settings::folder(false);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(
            dir.join("last-error.txt"),
            "AI Usage encountered an internal error\n",
        );
    }));
    let args = std::env::args().collect::<Vec<_>>();
    let demo = args.iter().any(|a| a == "--demo");
    if args.iter().any(|a| a == "--version") {
        println!("AI Usage {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|a| a == "--json") {
        let path = snapshot::snapshot_path(demo);
        let (out, code) = snapshot::cli_json(|| std::fs::read(&path), relative_time::now());
        println!("{out}");
        std::process::exit(code);
    }
    if args.iter().any(|a| a == "--mcp") {
        let path = snapshot::snapshot_path(demo);
        let stdin = std::io::stdin();
        let stdout = std::io::stdout();
        let _ = mcp::serve(
            stdin.lock(),
            stdout.lock(),
            env!("CARGO_PKG_VERSION"),
            || std::fs::read(&path),
            relative_time::now,
        );
        return;
    }
    if args.iter().any(|a| a == "--live") {
        let preferences = settings::load(&settings::folder(false));
        let (configs, errors) = store::load(Some(&settings::folder(false).join("providers")));
        for e in errors {
            eprintln!("Configuration: {e}");
        }
        for config in configs {
            if preferences.disabled.contains(&config.id) {
                continue;
            }
            for run in runner::run(&config, &Cancellation::default()) {
                match run.result {
                    Some(Ok(report)) => println!(
                        "{}: headline={:?}, max={:?}, meters={}, available={:?}",
                        run.name,
                        report.headline(),
                        report.max_percent(),
                        report.meters.len(),
                        report.available
                    ),
                    Some(Err(e)) => println!("{}: {e}", run.name),
                    None => {}
                }
            }
        }
        return;
    }
    if let Err(error) = gui(demo) {
        let text = platform::wide(&format!(
            "AI Usage could not start ({:08x})",
            error.code().0 as u32
        ));
        unsafe {
            MessageBoxW(
                None,
                PCWSTR(text.as_ptr()),
                w!("AI Usage"),
                MB_OK | MB_ICONERROR,
            );
        }
    }
}
