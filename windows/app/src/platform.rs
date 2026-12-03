use ai_usage_core::{
    card_model::Run,
    panel_layout::Rect,
    pixel_icon::{self, IconSpec, CROSSFADE_MS, MANUAL_DIM_OPACITY},
};
use std::{ffi::c_void, path::Path, time::Instant};
use windows::{
    core::{w, PCWSTR},
    Win32::{
        Foundation::*,
        Globalization::*,
        Graphics::Gdi::*,
        System::{Registry::*, Time::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn dark() -> bool {
    dword(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
        "AppsUseLightTheme",
    ) == Some(0)
}
/// True when Windows "Animation effects" is off (Settings › Accessibility › Visual effects).
pub fn reduced_motion() -> bool {
    let mut enabled = windows::core::BOOL(1);
    unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&mut enabled as *mut windows::core::BOOL).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
            && !enabled.as_bool()
    }
}
fn dword(root: HKEY, key: &str, name: &str) -> Option<u32> {
    let k = wide(key);
    let n = wide(name);
    let mut value = 0u32;
    let mut size = 4;
    unsafe {
        if RegGetValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(n.as_ptr()),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
        .is_err()
        {
            return None;
        }
    }
    Some(value)
}
pub fn login_enabled() -> bool {
    ai_usage_core::child_env::registry_string(
        HKEY_CURRENT_USER,
        "Software\\Microsoft\\Windows\\CurrentVersion\\Run",
        "AI Usage",
    )
    .is_some()
}
pub fn set_login(enabled: bool) -> windows::core::Result<()> {
    unsafe {
        let mut key = HKEY::default();
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE,
            None,
            &mut key,
            None,
        )
        .ok()?;
        let result = if enabled {
            let path = std::env::current_exe().map_err(|_| windows::core::Error::from_thread())?;
            let value = wide(&format!("\"{}\"", path.display()));
            let bytes = std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len() * 2);
            RegSetValueExW(key, w!("AI Usage"), None, REG_SZ, Some(bytes)).ok()
        } else {
            let result = RegDeleteValueW(key, w!("AI Usage"));
            if result == ERROR_FILE_NOT_FOUND {
                Ok(())
            } else {
                result.ok()
            }
        };
        let _ = RegCloseKey(key);
        result
    }
}
pub fn open_folder(path: &Path) {
    let _ = std::fs::create_dir_all(path);
    let path = wide(&path.to_string_lossy());
    unsafe {
        let _ = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}
#[allow(dead_code)] // Wired by app/src/main.rs in task B.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LocalDate {
    pub year: u16,
    pub month: u16,
    pub day: u16,
    /// 0 = Sunday .. 6 = Saturday (`SYSTEMTIME.wDayOfWeek`).
    pub weekday: u16,
}

fn local_system_time(epoch: i64) -> Option<SYSTEMTIME> {
    unsafe {
        let ticks = epoch
            .checked_add(11644473600)?
            .checked_mul(10000000)
            .filter(|s| *s >= 0)?;
        let file = FILETIME {
            dwLowDateTime: ticks as u32,
            dwHighDateTime: (ticks as u64 >> 32) as u32,
        };
        let mut utc = SYSTEMTIME::default();
        let mut local = SYSTEMTIME::default();
        if FileTimeToSystemTime(&file, &mut utc).is_err()
            || SystemTimeToTzSpecificLocalTime(None, &utc, &mut local).is_err()
        {
            return None;
        }
        Some(local)
    }
}

#[allow(dead_code)] // Wired by app/src/main.rs in task B.
pub fn local_date(epoch: i64) -> Option<LocalDate> {
    let local = local_system_time(epoch)?;
    Some(LocalDate {
        year: local.wYear,
        month: local.wMonth,
        day: local.wDay,
        weekday: local.wDayOfWeek,
    })
}

pub fn format_date(epoch: i64) -> String {
    let Some(local) = local_system_time(epoch) else {
        return "Unknown reset".into();
    };
    unsafe {
        let mut date = [0u16; 64];
        let mut time = [0u16; 64];
        GetDateFormatEx(
            PCWSTR::null(),
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&local),
            w!("MMM d"),
            Some(&mut date),
            PCWSTR::null(),
        );
        GetTimeFormatEx(
            PCWSTR::null(),
            TIME_FORMAT_FLAGS(0),
            Some(&local),
            w!("h:mm tt"),
            Some(&mut time),
        );
        format!("{}, {}", from_buf(&date), from_buf(&time))
    }
}
pub fn format_time(epoch: i64) -> String {
    format_date(epoch)
        .split_once(", ")
        .map(|(_, s)| s.to_string())
        .unwrap_or_else(|| "--".into())
}
fn from_buf(v: &[u16]) -> String {
    String::from_utf16_lossy(&v[..v.iter().position(|c| *c == 0).unwrap_or(v.len())])
}
#[allow(dead_code)] // Wired by app/src/main.rs in task B.
struct TrayFade {
    from: Vec<u8>,
    to: Vec<u8>,
    size: usize,
    tip: String,
    start: Instant,
    duration_ms: f64,
}

pub struct Tray {
    hwnd: HWND,
    icon: Option<HICON>,
    pub message: u32,
    last_spec: Option<IconSpec>,
    last_opacity: f32,
    displayed: Option<Vec<u8>>,
    fade: Option<TrayFade>,
}

fn notify_icon(message: NOTIFY_ICON_MESSAGE, data: &NOTIFYICONDATAW) -> bool {
    #[cfg(not(test))]
    unsafe {
        Shell_NotifyIconW(message, data).as_bool()
    }
    #[cfg(test)]
    {
        // Unit smoke tests exercise native HICONs without registering anything with Explorer.
        let _ = (message, data);
        true
    }
}

impl Tray {
    pub fn new(hwnd: HWND, message: u32) -> Self {
        Self {
            hwnd,
            icon: None,
            message,
            last_spec: None,
            last_opacity: 1.0,
            displayed: None,
            fade: None,
        }
    }
    #[allow(dead_code)]
    pub fn update(
        &mut self,
        runs: &[Run],
        pin: Option<&str>,
        scale: f32,
        add: bool,
    ) -> windows::core::Result<()> {
        let spec = pixel_icon::icon_spec(runs, pin);
        let _ = self.update_spec(&spec, scale, add, false, false, true)?;
        Ok(())
    }

    /// Updates the tray icon from `spec`, starting a crossfade or opacity transition when needed.
    /// Returns `true` if `tick_animation` should be driven by a timer.
    pub fn update_spec(
        &mut self,
        spec: &IconSpec,
        scale: f32,
        add: bool,
        manual_refresh: bool,
        cycled: bool,
        reduced_motion: bool,
    ) -> windows::core::Result<bool> {
        let opacity = if manual_refresh {
            MANUAL_DIM_OPACITY
        } else {
            1.0
        };
        let spec_changed = self.last_spec.as_ref() != Some(spec);
        let opacity_changed = (self.last_opacity - opacity).abs() > f32::EPSILON;
        let size = (16.0 * scale).round().clamp(16.0, 64.0) as usize;
        let size_changed = self
            .displayed
            .as_ref()
            .is_none_or(|p| p.len() != size * size * 4);
        if !add && !spec_changed && !opacity_changed && !size_changed && self.fade.is_none() {
            return Ok(false);
        }

        let mut target = pixel_icon::render(
            &spec.top,
            &spec.bottom,
            spec.top_color,
            spec.bottom_color,
            size,
        );
        pixel_icon::apply_opacity(&mut target, opacity);

        let animate_ms = if !add && !reduced_motion {
            if cycled && spec_changed {
                Some(CROSSFADE_MS as f64)
            } else if opacity_changed {
                Some(200.0)
            } else {
                None
            }
        } else {
            None
        };

        if let (Some(duration_ms), Some(prev)) = (animate_ms, self.displayed.as_ref()) {
            if prev.len() == target.len() {
                self.fade = Some(TrayFade {
                    from: prev.clone(),
                    to: target,
                    size,
                    tip: spec.tooltip.clone(),
                    start: Instant::now(),
                    duration_ms,
                });
                self.last_spec = Some(spec.clone());
                self.last_opacity = opacity;
                return Ok(true);
            }
        }

        self.fade = None;
        self.push_icon(&target, size, &spec.tooltip, add)?;
        self.last_spec = Some(spec.clone());
        self.last_opacity = opacity;
        self.displayed = Some(target);
        Ok(false)
    }

    /// Advances an active tray crossfade or opacity fade. Returns `true` while still animating.
    #[allow(dead_code)] // Wired by app/src/main.rs in task B.
    pub fn tick_animation(&mut self) -> windows::core::Result<bool> {
        let Some(fade) = self.fade.take() else {
            return Ok(false);
        };
        let elapsed_ms = fade.start.elapsed().as_secs_f64() * 1000.0;
        let t = (elapsed_ms / fade.duration_ms).clamp(0.0, 1.0) as f32;
        let pixels = pixel_icon::blend(&fade.from, &fade.to, t);
        self.push_icon(&pixels, fade.size, &fade.tip, false)?;
        self.displayed = Some(pixels);
        if t < 1.0 {
            self.fade = Some(fade);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    fn push_icon(
        &mut self,
        pixels: &[u8],
        size: usize,
        tip: &str,
        add: bool,
    ) -> windows::core::Result<()> {
        unsafe {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: size as i32,
                    biHeight: -(size as i32),
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0)?;
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast(), pixels.len());
            let mask_data = vec![0u8; size.div_ceil(32) * 4 * size];
            let mask = CreateBitmap(
                size as i32,
                size as i32,
                1,
                1,
                Some(mask_data.as_ptr().cast::<c_void>()),
            );
            if mask.is_invalid() {
                let error = windows::core::Error::from_thread();
                let _ = DeleteObject(bitmap.into());
                return Err(error);
            }
            let result = CreateIconIndirect(&ICONINFO {
                fIcon: true.into(),
                hbmMask: mask,
                hbmColor: bitmap,
                ..Default::default()
            });
            let _ = DeleteObject(bitmap.into());
            let _ = DeleteObject(mask.into());
            let icon = result?;
            let mut data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
                uCallbackMessage: self.message,
                hIcon: icon,
                ..Default::default()
            };
            let tip: Vec<u16> = tip.encode_utf16().take(127).collect();
            data.szTip[..tip.len()].copy_from_slice(&tip);
            let ok = notify_icon(if add { NIM_ADD } else { NIM_MODIFY }, &data);
            if !ok && (add || !notify_icon(NIM_ADD, &data)) {
                let error = windows::core::Error::from_thread();
                let _ = DestroyIcon(icon);
                return Err(error);
            }
            data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
            let _ = notify_icon(NIM_SETVERSION, &data);
            if let Some(old) = self.icon.replace(icon) {
                let _ = DestroyIcon(old);
            }
            Ok(())
        }
    }
    pub fn anchor(&self) -> Rect {
        unsafe {
            if let Ok(rect) = Shell_NotifyIconGetRect(&NOTIFYICONIDENTIFIER {
                cbSize: std::mem::size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            }) {
                return Rect {
                    x: rect.left as f32,
                    y: rect.top as f32,
                    w: (rect.right - rect.left) as f32,
                    h: (rect.bottom - rect.top) as f32,
                };
            }
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            Rect {
                x: p.x as f32,
                y: p.y as f32,
                w: 1.0,
                h: 1.0,
            }
        }
    }
}
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let data = NOTIFYICONDATAW {
                cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: self.hwnd,
                uID: 1,
                ..Default::default()
            };
            let _ = notify_icon(NIM_DELETE, &data);
            if let Some(icon) = self.icon.take() {
                let _ = DestroyIcon(icon);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_tray_dib_matches_raster_and_same_content_resizes() {
        let spec = IconSpec {
            top: "CDX".into(),
            bottom: "7%".into(),
            top_color: [16, 163, 127],
            bottom_color: [52, 199, 89],
            tooltip: "Synthetic usage".into(),
        };
        let mut tray = Tray::new(HWND::default(), 0);
        for size in [16, 20, 24, 28, 32, 40, 48, 64, 16] {
            assert!(!tray
                .update_spec(&spec, size as f32 / 16.0, false, false, false, true)
                .unwrap());
            let expected = pixel_icon::render(
                &spec.top,
                &spec.bottom,
                spec.top_color,
                spec.bottom_color,
                size,
            );
            assert_eq!(tray.displayed.as_deref(), Some(expected.as_slice()));
            unsafe {
                let mut icon = ICONINFO::default();
                GetIconInfo(tray.icon.unwrap(), &mut icon).unwrap();
                let mut bitmap = BITMAP::default();
                assert_ne!(
                    GetObjectW(
                        icon.hbmColor.into(),
                        std::mem::size_of::<BITMAP>() as i32,
                        Some((&mut bitmap as *mut BITMAP).cast())
                    ),
                    0
                );
                assert_eq!(
                    (bitmap.bmWidth, bitmap.bmHeight),
                    (size as i32, size as i32)
                );
                let mut info = BITMAPINFO {
                    bmiHeader: BITMAPINFOHEADER {
                        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                        biWidth: size as i32,
                        biHeight: -(size as i32),
                        biPlanes: 1,
                        biBitCount: 32,
                        biCompression: BI_RGB.0,
                        ..Default::default()
                    },
                    ..Default::default()
                };
                let dc = GetDC(None);
                let mut actual = vec![0u8; expected.len()];
                assert_eq!(
                    GetDIBits(
                        dc,
                        icon.hbmColor,
                        0,
                        size as u32,
                        Some(actual.as_mut_ptr().cast()),
                        &mut info,
                        DIB_RGB_COLORS
                    ),
                    size as i32
                );
                ReleaseDC(None, dc);
                let _ = DeleteObject(icon.hbmColor.into());
                let _ = DeleteObject(icon.hbmMask.into());
                assert_eq!(actual, expected);
            }
            let previous = tray.icon;
            assert!(!tray
                .update_spec(&spec, size as f32 / 16.0, false, false, false, true)
                .unwrap());
            assert_eq!(tray.icon, previous);
        }
        assert!(tray
            .update_spec(&spec, 1.0, false, true, false, false)
            .unwrap());
        assert!(!tray
            .update_spec(&spec, 1.0, false, true, false, true)
            .unwrap());
        assert!(tray.fade.is_none());
        let mut expected = pixel_icon::render(
            &spec.top,
            &spec.bottom,
            spec.top_color,
            spec.bottom_color,
            16,
        );
        pixel_icon::apply_opacity(&mut expected, MANUAL_DIM_OPACITY);
        assert_eq!(tray.displayed, Some(expected));
    }
}
