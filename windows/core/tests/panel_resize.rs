use ai_usage_core::{
    motion::{PanelResize, RESIZE_MS},
    panel_layout::{position, Rect},
};

fn rect(w: f32, h: f32) -> Rect {
    Rect {
        x: 1000.0 - w,
        y: 800.0 - h,
        w,
        h,
    }
}

#[test]
fn initial_open_snaps_then_expands_and_shrinks_without_overshoot() {
    let mut resize = PanelResize::default();
    resize.retarget(rect(300.0, 200.0), 0.0, false);
    assert_eq!(resize.frame(0.0), Some(rect(300.0, 200.0)));
    assert!(!resize.active(0.0));
    for (start, from, to) in [
        (100.0, rect(300.0, 200.0), rect(500.0, 600.0)),
        (500.0, rect(500.0, 600.0), rect(300.0, 200.0)),
    ] {
        resize.retarget(to, start, false);
        assert_eq!(resize.frame(start), None);
        for step in 1..=4 {
            let r = resize.frame(start + RESIZE_MS * step as f64 / 4.0).unwrap();
            assert!(r.w >= from.w.min(to.w) && r.w <= from.w.max(to.w));
            assert!(r.h >= from.h.min(to.h) && r.h <= from.h.max(to.h));
            assert_eq!(r.x + r.w, 1000.0);
            assert_eq!(r.y + r.h, 800.0);
        }
        assert_eq!(resize.displayed(), Some(to));
        assert!(!resize.active(start + RESIZE_MS));
    }
}

#[test]
fn retarget_uses_last_displayed_bounds_not_future_timer_sample() {
    let mut resize = PanelResize::default();
    resize.retarget(rect(300.0, 200.0), 0.0, false);
    resize.frame(0.0);
    resize.retarget(rect(500.0, 600.0), 10.0, false);
    let shown = resize.frame(70.0).unwrap();
    resize.retarget(rect(400.0, 300.0), 90.0, false);
    assert_eq!(resize.frame(90.0), None);
    assert_eq!(resize.displayed(), Some(shown));
    assert_eq!(resize.frame(90.0 + RESIZE_MS), Some(rect(400.0, 300.0)));
}

#[test]
fn identical_target_does_not_restart_or_request_idle_window_updates() {
    let mut resize = PanelResize::default();
    resize.retarget(rect(300.0, 200.0), 0.0, false);
    resize.frame(0.0);
    resize.retarget(rect(500.0, 600.0), 10.0, false);
    resize.frame(70.0);
    resize.retarget(rect(500.0, 600.0), 90.0, false);
    assert_eq!(resize.frame(10.0 + RESIZE_MS), Some(rect(500.0, 600.0)));
    for now in [1000.0, 2000.0, 3000.0] {
        resize.retarget(rect(500.0, 600.0), now, false);
        assert_eq!(resize.frame(now), None);
        assert!(!resize.active(now));
    }
}

#[test]
fn reduced_motion_and_environment_changes_snap_even_with_identical_target() {
    let mut resize = PanelResize::default();
    resize.retarget(rect(300.0, 200.0), 0.0, false);
    resize.frame(0.0);
    resize.retarget(rect(500.0, 600.0), 10.0, false);
    resize.frame(70.0);
    resize.retarget(rect(500.0, 600.0), 90.0, true);
    assert_eq!(resize.frame(90.0), Some(rect(500.0, 600.0)));
    assert!(!resize.active(90.0));
    resize.retarget(rect(200.0, 100.0), 100.0, true);
    assert_eq!(resize.frame(100.0), Some(rect(200.0, 100.0)));
}

#[test]
fn size_only_changes_preserve_nearest_tray_corner_on_all_edges() {
    let work = Rect {
        x: -1200.0,
        y: -100.0,
        w: 1200.0,
        h: 900.0,
    };
    for anchor in [
        Rect {
            x: -100.0,
            y: 800.0,
            w: 24.0,
            h: 24.0,
        },
        Rect {
            x: -1180.0,
            y: -124.0,
            w: 24.0,
            h: 24.0,
        },
        Rect {
            x: -1224.0,
            y: 700.0,
            w: 24.0,
            h: 24.0,
        },
        Rect {
            x: 0.0,
            y: -80.0,
            w: 24.0,
            h: 24.0,
        },
    ] {
        let small = position(anchor, work, 300.0, 200.0);
        for (w, h) in [(500.0, 200.0), (300.0, 600.0), (500.0, 600.0)] {
            let large = position(anchor, work, w, h);
            if anchor.x < work.x + work.w / 2.0 {
                assert_eq!(small.x, large.x);
            } else {
                assert_eq!(small.x + small.w, large.x + large.w);
            }
            if anchor.y < work.y + work.h / 2.0 {
                assert_eq!(small.y, large.y);
            } else {
                assert_eq!(small.y + small.h, large.y + large.h);
            }
        }
        let clipped = position(anchor, work, 3000.0, 2000.0);
        assert_eq!(clipped, work);
    }
}
