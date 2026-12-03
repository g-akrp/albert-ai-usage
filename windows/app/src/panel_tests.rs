use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static POSITIONS: AtomicUsize = AtomicUsize::new(0);

unsafe extern "system" fn test_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_WINDOWPOSCHANGING {
        POSITIONS.fetch_add(1, Ordering::Relaxed);
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

#[test]
fn synthetic_native_panel_idle_resize_hit_clip_and_timer_smoke() {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
        let folder =
            std::env::temp_dir().join(format!("ai-usage-panel-test-{}", std::process::id()));
        assert!(!folder.exists());
        let mut app = App::new(true, folder.clone()).unwrap();
        // No provider execution, tray registration, live settings, or visible window.
        app.runs.clear();
        app.motion = Motion::new(true);
        let class = w!("AIUsagePanelResizeTest");
        let module = GetModuleHandleW(None).unwrap();
        assert_ne!(
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(test_proc),
                hInstance: module.into(),
                lpszClassName: class,
                ..Default::default()
            }),
            0
        );
        app.hwnd = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            class,
            w!("Synthetic panel"),
            WS_POPUP,
            0,
            0,
            300,
            200,
            None,
            None,
            Some(module.into()),
            None,
        )
        .unwrap();
        app.rebuild(800.0);
        let work = Rect {
            x: 0.0,
            y: 0.0,
            w: 1200.0,
            h: 900.0,
        };
        let small = Rect {
            x: 600.0,
            y: 600.0,
            w: 300.0,
            h: 200.0,
        };
        app.geometry = Some((Rect::default(), work, 1.0));
        app.resize.retarget(small, 0.0, true);
        app.visible = true;
        app.animate();
        app.layout.texts[0].text = "idle sentinel".into();
        let positions = POSITIONS.load(Ordering::Relaxed);
        for _ in 0..3 {
            app.animate();
            app.refresh_countdown();
        }
        assert_eq!(POSITIONS.load(Ordering::Relaxed), positions);
        assert_eq!(app.layout.texts[0].text, "idle sentinel");
        assert!(!app.animating);

        let large = Rect {
            x: 400.0,
            y: 200.0,
            w: 500.0,
            h: 600.0,
        };
        app.resize.retarget(large, app.now_ms() + 1000.0, false);
        app.animate();
        assert!(app.animating);
        assert_eq!(app.client_size(), (300, 200));
        let frame = draw::Frame {
            opacity: 1.0,
            glow: 0.0,
            spin: None,
            ring: &|r| r.percent,
            chevron: &|c| if c.collapsed { 0.0 } else { 1.0 },
            percent: &|_, text| text.into(),
            card_offset: &|_| 0.0,
        };
        app.painter
            .paint(
                app.hwnd,
                app.client_size(),
                1.0,
                &app.layout,
                0.0,
                None,
                None,
                None,
                false,
                &frame,
            )
            .unwrap();
        app.resize.retarget(large, app.now_ms(), true);
        app.animate();
        assert_eq!(app.client_size(), (500, 600));
        let pixels = app.painter.target.as_ref().unwrap().GetPixelSize();
        assert_eq!((pixels.width, pixels.height), (500, 600));
        assert!(!app.animating);
        let positions = POSITIONS.load(Ordering::Relaxed);
        app.resize.retarget(large, app.now_ms(), false);
        app.animate();
        assert_eq!(POSITIONS.load(Ordering::Relaxed), positions);

        app.layout.cards = vec![(
            "test".into(),
            Rect {
                x: 0.0,
                y: 100.0,
                w: 500.0,
                h: 100.0,
            },
        )];
        app.layout.hits = vec![panel_layout::Hit {
            rect: Rect {
                x: 10.0,
                y: 110.0,
                w: 80.0,
                h: 20.0,
            },
            action: Action::Refresh,
            visibility: panel_layout::Visibility::Always,
            group: Some("test".into()),
        }];
        app.motion = Motion::new(false);
        app.motion.cards(&[("test".into(), 0.0)], 0.0);
        app.motion.cards(&[("test".into(), 100.0)], 100.0);
        assert_eq!(app.hit_at(20.0, 15.0, None, 100.0), Some(0));
        assert_eq!(app.hit_at(20.0, 115.0, None, 100.0), None);
        assert_eq!(app.hit_at(510.0, 15.0, None, 100.0), None);
        assert_eq!(app.hit_at(20.0, 610.0, None, 100.0), None);

        app.motion = Motion::new(true);
        // Focus must remain inside each shrinking viewport, including card reflow offsets.
        app.layout.height = 700.0;
        app.layout.hits[0].rect.y = 650.0;
        app.layout.hits[0].group = None;
        app.focus = Some(0);
        for height in [550.0, 400.0, 200.0] {
            app.resize
                .retarget(Rect { h: height, ..large }, app.now_ms(), true);
            app.animate();
            let hit = &app.layout.hits[0];
            assert!(hit.rect.y >= app.scroll);
            assert!(hit.rect.y + hit.rect.h <= app.scroll + height);
        }
        app.layout.hits[0].group = Some("test".into());
        app.motion = Motion::new(false);
        let now = app.now_ms();
        app.motion.cards(&[("test".into(), 200.0)], now);
        app.motion.cards(&[("test".into(), 100.0)], now + 1000.0);
        app.animate();
        let bottom = app.layout.hits[0].rect.y + 20.0 + app.card_offset("test", app.now_ms());
        assert!(bottom <= app.scroll + app.client_size().1 as f32);
        app.motion.set_reduced(true);
        app.animate();
        assert!(app.layout.hits[0].rect.y >= app.scroll);

        app.motion = Motion::new(true);
        assert!(app.schedule.reserve("synthetic", relative_time::now()));
        app.animate();
        assert_eq!(app.animating, !platform::reduced_motion());
        app.hide();
        assert!(!app.animating);
        assert!(!app.countdown);
        DestroyWindow(app.hwnd).unwrap();
        drop(app);
        std::fs::remove_dir_all(folder).unwrap();
        UnregisterClassW(class, Some(module.into())).unwrap();
        CoUninitialize();
    }
}
