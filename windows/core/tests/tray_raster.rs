use ai_usage_core::pixel_icon::render;

type Fixture = (&'static str, &'static str, [u8; 3], [u8; 3], &'static [u8]);
const APPROVED: [Fixture; 3] = [
    (
        "CDX",
        "7%",
        [16, 163, 127],
        [52, 199, 89],
        include_bytes!("fixtures/cdx-7.bgra"),
    ),
    (
        "CDX",
        "47%",
        [16, 163, 127],
        [52, 199, 89],
        include_bytes!("fixtures/cdx-47.bgra"),
    ),
    (
        "CLD",
        "100%",
        [217, 119, 87],
        [255, 59, 48],
        include_bytes!("fixtures/cld-full.bgra"),
    ),
];

#[test]
fn approved_preview_matches_every_bgra_pixel() {
    for (label, value, brand, tone, expected) in APPROVED {
        assert_eq!(
            render(label, value, brand, tone, 16),
            expected,
            "{label}/{value}"
        );
    }
}

#[test]
fn scaled_icons_preserve_approved_pixels_without_interpolation() {
    for size in [20, 24, 28, 32, 40, 48, 64] {
        for (label, value, brand, tone, expected) in APPROVED {
            let actual = render(label, value, brand, tone, size);
            for y in 0..size {
                for x in 0..size {
                    let src = ((y * 16 / size) * 16 + x * 16 / size) * 4;
                    let dst = (y * size + x) * 4;
                    assert_eq!(
                        &actual[dst..dst + 4],
                        &expected[src..src + 4],
                        "{size}: {x},{y}"
                    );
                }
            }
        }
    }
}

#[test]
fn gutters_alignment_notched_d_straight_seven_and_full_band() {
    let seven = render("CDX", "7%", [255; 3], [255; 3], 16);
    let full = render("CLD", "FULL", [255; 3], [255; 3], 16);
    let alpha = |pixels: &[u8], x: usize, y: usize| pixels[(y * 16 + x) * 4 + 3];
    for y in 0..16 {
        assert_eq!(alpha(&seven, 5, y), 0);
        assert_eq!(alpha(&seven, 10, y), 0);
        if y >= 9 {
            for x in 0..6 {
                assert_eq!(alpha(&seven, x, y), 0);
            }
        }
    }
    for x in 0..16 {
        assert_eq!(alpha(&seven, x, 8), 0);
    }
    for y in 11..16 {
        assert_eq!(alpha(&seven, 7, y), 0);
        assert_eq!(alpha(&seven, 8, y), 255);
        assert_eq!(alpha(&seven, 9, y), 255);
    }
    for label in ["DDD", "ODO"] {
        assert_ne!(
            render(label, "--", [255; 3], [255; 3], 16),
            render("OOO", "--", [255; 3], [255; 3], 16)
        );
    }
    assert_eq!(alpha(&full, 0, 9), 255);
    assert_eq!(alpha(&full, 15, 15), 255);
    assert_eq!(
        render("CLD", "FULL", [217, 119, 87], [255, 59, 48], 16),
        APPROVED[2].4
    );
    assert!(render("CDX", "7%", [255; 3], [255; 3], 0).is_empty());
}
