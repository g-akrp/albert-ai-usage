use ai_usage_core::{
    card_model::Tone,
    panel_layout::{BoxKind, Chevron, IconKind, Ink, Layout, Rect, Ring},
};
use windows::{
    core::w,
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
    },
};

/// What changes from frame to frame while the flyout animates.
pub struct Frame<'a> {
    /// Content opacity while the flyout opens, 0 to 1.
    pub opacity: f32,
    /// Accent strength of the "Updated" line after new results, 0 to 1.
    pub glow: f32,
    /// Spinner arc start angle in radians; `None` draws a still dot (reduced motion).
    pub spin: Option<f32>,
    /// The percent to draw for a ring, which may be mid-sweep.
    pub ring: &'a dyn Fn(&Ring) -> Option<f64>,
    /// Chevron rotation progress: 0 = collapsed (right), 1 = expanded (down).
    pub chevron: &'a dyn Fn(&Chevron) -> f32,
    /// Percent text interpolation for a ring/pill key.
    pub percent: &'a dyn Fn(&str, &str) -> String,
    /// Vertical reflow offset in DIPs for a card id.
    pub card_offset: &'a dyn Fn(Option<&str>) -> f32,
}
fn blend(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [0, 1, 2].map(|i| (a[i] as f32 + (b[i] as f32 - a[i] as f32) * t).round() as u8)
}
fn color(rgb: [u8; 3], alpha: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: rgb[0] as f32 / 255.0,
        g: rgb[1] as f32 / 255.0,
        b: rgb[2] as f32 / 255.0,
        a: alpha,
    }
}
fn rect(r: Rect, scroll: f32) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.x,
        top: r.y - scroll,
        right: r.x + r.w,
        bottom: r.y + r.h - scroll,
    }
}
pub struct Painter {
    factory: ID2D1Factory,
    write: IDWriteFactory,
    formats: Vec<(f32, bool, IDWriteTextFormat)>,
    pub target: Option<ID2D1HwndRenderTarget>,
}
impl Painter {
    pub fn new() -> windows::core::Result<Self> {
        unsafe {
            let factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let mut formats = Vec::new();
            for (size, bold) in [
                (11.0, false),
                (12.0, false),
                (12.0, true),
                (13.0, false),
                (13.0, true),
                (16.0, false),
                (18.0, false),
            ] {
                let format = write.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    if bold {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    size,
                    w!("en-US"),
                )?;
                format.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
                formats.push((size, bold, format));
            }
            Ok(Self {
                factory,
                write,
                formats,
                target: None,
            })
        }
    }
    fn font(&self, size: f32, bold: bool) -> &IDWriteTextFormat {
        &self
            .formats
            .iter()
            .find(|f| f.0 == size && f.1 == bold)
            .unwrap_or(&self.formats[1])
            .2
    }
    pub fn measure(&self, text: &str, size: f32) -> f32 {
        unsafe {
            let text: Vec<u16> = text.encode_utf16().collect();
            let Ok(layout) =
                self.write
                    .CreateTextLayout(&text, self.font(size, false), 10000.0, 100.0)
            else {
                return text.len() as f32 * size * 0.6;
            };
            let mut metrics = DWRITE_TEXT_METRICS::default();
            if layout.GetMetrics(&mut metrics).is_err() {
                return text.len() as f32 * size * 0.6;
            }
            metrics.widthIncludingTrailingWhitespace
        }
    }
    pub fn resize(&mut self, width: u32, height: u32) {
        if let Some(target) = &self.target {
            unsafe {
                if target.Resize(&D2D_SIZE_U { width, height }).is_err() {
                    self.target = None;
                }
            }
        }
    }
    #[allow(clippy::too_many_arguments)]
    pub fn paint(
        &mut self,
        hwnd: HWND,
        pixels: (u32, u32),
        scale: f32,
        layout: &Layout,
        scroll: f32,
        hover: Option<&str>,
        focused: Option<usize>,
        hovered: Option<usize>,
        dark: bool,
        frame: &Frame,
    ) -> windows::core::Result<()> {
        unsafe {
            if self.target.is_none() {
                self.target = Some(self.factory.CreateHwndRenderTarget(
                    &D2D1_RENDER_TARGET_PROPERTIES {
                        dpiX: 96.0 * scale,
                        dpiY: 96.0 * scale,
                        ..Default::default()
                    },
                    &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                        hwnd,
                        pixelSize: D2D_SIZE_U {
                            width: pixels.0,
                            height: pixels.1,
                        },
                        presentOptions: D2D1_PRESENT_OPTIONS_NONE,
                    },
                )?);
            }
            let target = self.target.as_ref().unwrap();
            let brush = target.CreateSolidColorBrush(&color([128, 128, 128], 1.0), None)?;
            let fg = if dark { [240, 240, 240] } else { [32, 32, 32] };
            let muted = if dark {
                [180, 180, 180]
            } else {
                [103, 103, 103]
            };
            let border = if dark { [66, 66, 68] } else { [222, 222, 224] };
            let panel = if dark { [36, 36, 36] } else { [250, 250, 250] };
            let card = if dark { [42, 42, 42] } else { [255, 255, 255] };
            let accent = if dark { [117, 186, 255] } else { [0, 103, 192] };
            let pt = |x: f32, y: f32| {
                let mut p = D2D1_ELLIPSE::default().point;
                p.X = x;
                p.Y = y;
                p
            };
            let shift = |r: Rect, card_id: Option<&str>| Rect {
                y: r.y + (frame.card_offset)(card_id),
                ..r
            };
            let viewport = pixels.1 as f32 / scale;
            target.BeginDraw();
            target.Clear(Some(&color(panel, 1.0)));
            for kind in [0, 1] {
                for shape in &layout.boxes {
                    let sr = shift(shape.rect, shape.card_id.as_deref());
                    if !shape.visibility.shown(hover)
                        || sr.y + sr.h < scroll
                        || sr.y > scroll + viewport
                    {
                        continue;
                    }
                    let is_card = matches!(shape.kind, BoxKind::Card);
                    if (kind == 0) != is_card {
                        continue;
                    }
                    let rr = D2D1_ROUNDED_RECT {
                        rect: rect(sr, scroll),
                        radiusX: shape.radius,
                        radiusY: shape.radius,
                    };
                    match shape.kind {
                        BoxKind::Card => {
                            brush.SetColor(&color(card, 1.0));
                            target.FillRoundedRectangle(&rr, &brush);
                            brush.SetColor(&color(border, 1.0));
                            target.DrawRoundedRectangle(&rr, &brush, 1.0, None);
                        }
                        BoxKind::Button(selected) => {
                            brush.SetColor(&color(if selected { accent } else { border }, 1.0));
                            target.DrawRoundedRectangle(&rr, &brush, 1.0, None);
                        }
                        BoxKind::Separator => {
                            brush.SetColor(&color(border, 1.0));
                            target.FillRectangle(&rr.rect, &brush);
                        }
                    }
                }
            }
            if let Some(hit) = hovered.and_then(|i| layout.hits.get(i)) {
                if hit.visibility.shown(hover) {
                    let hr = shift(hit.rect, hit.group.as_deref());
                    brush.SetColor(&color(accent, if dark { 0.20 } else { 0.12 }));
                    target.FillRoundedRectangle(
                        &D2D1_ROUNDED_RECT {
                            rect: rect(hr, scroll),
                            radiusX: 5.0,
                            radiusY: 5.0,
                        },
                        &brush,
                    );
                }
            }
            for icon in &layout.icons {
                let ir = shift(icon.rect, icon.card_id.as_deref());
                if !icon.visibility.shown(hover) || ir.y + ir.h < scroll || ir.y > scroll + viewport
                {
                    continue;
                }
                let cx = ir.x + ir.w / 2.0;
                let cy = ir.y + ir.h / 2.0 - scroll;
                let ink = if icon.selected { accent } else { muted };
                brush.SetColor(&color(ink, 1.0));
                match icon.kind {
                    IconKind::Pin(filled) => {
                        let head = [
                            pt(cx - 3.0, cy - 4.5),
                            pt(cx + 3.0, cy - 4.5),
                            pt(cx + 2.0, cy - 1.0),
                            pt(cx + 4.0, cy + 1.0),
                            pt(cx - 4.0, cy + 1.0),
                            pt(cx - 2.0, cy - 1.0),
                        ];
                        let path = self.factory.CreatePathGeometry()?;
                        let sink = path.Open()?;
                        sink.BeginFigure(
                            head[0],
                            if filled {
                                D2D1_FIGURE_BEGIN_FILLED
                            } else {
                                D2D1_FIGURE_BEGIN_HOLLOW
                            },
                        );
                        for p in &head[1..] {
                            sink.AddLine(*p);
                        }
                        sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                        sink.Close()?;
                        if filled {
                            target.FillGeometry(&path, &brush, None);
                        } else {
                            target.DrawGeometry(&path, &brush, 1.25, None);
                        }
                        target.DrawLine(pt(cx, cy + 1.0), pt(cx, cy + 5.0), &brush, 1.25, None);
                    }
                    IconKind::Hide => {
                        let path = self.factory.CreatePathGeometry()?;
                        let sink = path.Open()?;
                        sink.BeginFigure(pt(cx - 5.5, cy), D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                            point1: pt(cx, cy - 4.5),
                            point2: pt(cx + 5.5, cy),
                        });
                        sink.AddQuadraticBezier(&D2D1_QUADRATIC_BEZIER_SEGMENT {
                            point1: pt(cx, cy + 4.5),
                            point2: pt(cx - 5.5, cy),
                        });
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        sink.Close()?;
                        target.DrawGeometry(&path, &brush, 1.25, None);
                        target.DrawEllipse(
                            &D2D1_ELLIPSE {
                                point: pt(cx, cy),
                                radiusX: 1.5,
                                radiusY: 1.5,
                            },
                            &brush,
                            1.25,
                            None,
                        );
                        target.DrawLine(
                            pt(cx - 5.0, cy + 4.5),
                            pt(cx + 5.0, cy - 4.5),
                            &brush,
                            1.35,
                            None,
                        );
                    }
                    IconKind::MoveUp => {
                        target.DrawLine(pt(cx, cy - 4.5), pt(cx, cy + 4.5), &brush, 1.35, None);
                        target.DrawLine(
                            pt(cx - 3.5, cy - 1.0),
                            pt(cx, cy - 4.5),
                            &brush,
                            1.35,
                            None,
                        );
                        target.DrawLine(
                            pt(cx + 3.5, cy - 1.0),
                            pt(cx, cy - 4.5),
                            &brush,
                            1.35,
                            None,
                        );
                    }
                    IconKind::MoveDown => {
                        target.DrawLine(pt(cx, cy - 4.5), pt(cx, cy + 4.5), &brush, 1.35, None);
                        target.DrawLine(
                            pt(cx - 3.5, cy + 1.0),
                            pt(cx, cy + 4.5),
                            &brush,
                            1.35,
                            None,
                        );
                        target.DrawLine(
                            pt(cx + 3.5, cy + 1.0),
                            pt(cx, cy + 4.5),
                            &brush,
                            1.35,
                            None,
                        );
                    }
                    IconKind::Retry => {
                        let r = 4.2;
                        let start = pt(cx + r * 0.7, cy - r * 0.7);
                        let end = pt(cx + r, cy);
                        let path = self.factory.CreatePathGeometry()?;
                        let sink = path.Open()?;
                        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: end,
                            size: D2D_SIZE_F {
                                width: r,
                                height: r,
                            },
                            rotationAngle: 0.0,
                            sweepDirection: D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE,
                            arcSize: D2D1_ARC_SIZE_LARGE,
                        });
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        sink.Close()?;
                        target.DrawGeometry(&path, &brush, 1.35, None);
                        target.DrawLine(start, pt(start.X - 3.0, start.Y), &brush, 1.35, None);
                        target.DrawLine(start, pt(start.X, start.Y + 3.0), &brush, 1.35, None);
                    }
                }
            }
            for chevron in &layout.chevrons {
                let cr = shift(chevron.rect, chevron.card_id.as_deref());
                if cr.y + cr.h < scroll || cr.y > scroll + viewport {
                    continue;
                }
                let cx = cr.x + cr.w / 2.0;
                let cy = cr.y + cr.h / 2.0 - scroll;
                let angle = (frame.chevron)(chevron) * std::f32::consts::FRAC_PI_2;
                let (sin_a, cos_a) = angle.sin_cos();
                let points = [(-2.0_f32, -4.0_f32), (2.0, 0.0), (-2.0, 4.0)]
                    .map(|(x, y)| pt(cx + x * cos_a - y * sin_a, cy + x * sin_a + y * cos_a));
                brush.SetColor(&color(muted, 1.0));
                target.DrawLine(points[0], points[1], &brush, 1.5, None);
                target.DrawLine(points[1], points[2], &brush, 1.5, None);
            }
            for ring in &layout.rings {
                let rr = shift(ring.rect, ring.card_id.as_deref());
                if rr.y + rr.h < scroll || rr.y > scroll + viewport {
                    continue;
                }
                let cx = rr.x + rr.w / 2.0;
                let cy = rr.y + rr.h / 2.0 - scroll;
                let r = (rr.w - 5.0) / 2.0;
                let ellipse = D2D1_ELLIPSE {
                    point: pt(cx, cy),
                    radiusX: r,
                    radiusY: r,
                };
                brush.SetColor(&color(fg, 0.22));
                target.DrawEllipse(&ellipse, &brush, 5.0, None);
                if let Some(p) = (frame.ring)(ring).filter(|p| *p > 0.0) {
                    let rgb = ring.color.map(|v| {
                        ((v as f32) * (1.0 - ring.shade) + 255.0 * ring.shade).min(255.0) as u8
                    });
                    brush.SetColor(&color(rgb, 1.0));
                    if p >= 100.0 {
                        target.DrawEllipse(&ellipse, &brush, 5.0, None);
                    } else {
                        let angle =
                            p as f32 / 100.0 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                        let end = pt(cx + r * angle.cos(), cy + r * angle.sin());
                        let start = pt(cx, cy - r);
                        let path = self.factory.CreatePathGeometry()?;
                        let sink = path.Open()?;
                        sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                        sink.AddArc(&D2D1_ARC_SEGMENT {
                            point: end,
                            size: D2D_SIZE_F {
                                width: r,
                                height: r,
                            },
                            rotationAngle: 0.0,
                            sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                            arcSize: if p > 50.0 {
                                D2D1_ARC_SIZE_LARGE
                            } else {
                                D2D1_ARC_SIZE_SMALL
                            },
                        });
                        sink.EndFigure(D2D1_FIGURE_END_OPEN);
                        sink.Close()?;
                        target.DrawGeometry(&path, &brush, 5.0, None);
                        for point in [start, end] {
                            target.FillEllipse(
                                &D2D1_ELLIPSE {
                                    point,
                                    radiusX: 2.5,
                                    radiusY: 2.5,
                                },
                                &brush,
                            );
                        }
                    }
                }
                if let Some(elapsed) = ring.elapsed.filter(|e| *e > 0.0 && *e < 1.0) {
                    let angle =
                        elapsed as f32 * std::f32::consts::TAU - std::f32::consts::FRAC_PI_2;
                    let (sin_a, cos_a) = angle.sin_cos();
                    let inner = r - 3.5;
                    let outer = r + 3.5;
                    brush.SetColor(&color(fg, 0.75));
                    target.DrawLine(
                        pt(cx + inner * cos_a, cy + inner * sin_a),
                        pt(cx + outer * cos_a, cy + outer * sin_a),
                        &brush,
                        1.5,
                        None,
                    );
                }
            }
            for (spinner, card_id) in &layout.spinners {
                let sr = shift(*spinner, card_id.as_deref());
                if sr.y + sr.h < scroll || sr.y > scroll + viewport {
                    continue;
                }
                let center = pt(sr.x + sr.w / 2.0, sr.y + sr.h / 2.0 - scroll);
                let r = sr.w / 2.0 - 1.5;
                let Some(angle) = frame.spin else {
                    brush.SetColor(&color(accent, 1.0));
                    target.FillEllipse(
                        &D2D1_ELLIPSE {
                            point: center,
                            radiusX: 3.0,
                            radiusY: 3.0,
                        },
                        &brush,
                    );
                    continue;
                };
                brush.SetColor(&color(muted, 0.25));
                target.DrawEllipse(
                    &D2D1_ELLIPSE {
                        point: center,
                        radiusX: r,
                        radiusY: r,
                    },
                    &brush,
                    2.0,
                    None,
                );
                let start = pt(center.X + r * angle.cos(), center.Y + r * angle.sin());
                let end_angle = angle + std::f32::consts::FRAC_PI_2;
                let end = pt(
                    center.X + r * end_angle.cos(),
                    center.Y + r * end_angle.sin(),
                );
                let path = self.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(start, D2D1_FIGURE_BEGIN_HOLLOW);
                sink.AddArc(&D2D1_ARC_SEGMENT {
                    point: end,
                    size: D2D_SIZE_F {
                        width: r,
                        height: r,
                    },
                    rotationAngle: 0.0,
                    sweepDirection: D2D1_SWEEP_DIRECTION_CLOCKWISE,
                    arcSize: D2D1_ARC_SIZE_SMALL,
                });
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                brush.SetColor(&color(accent, 1.0));
                target.DrawGeometry(&path, &brush, 2.0, None);
            }
            for pill in &layout.pills {
                let pr = shift(pill.rect, pill.card_id.as_deref());
                if !pill.visibility.shown(hover) || pr.y + pr.h < scroll || pr.y > scroll + viewport
                {
                    continue;
                }
                let rgb = match pill.tone {
                    Tone::Green => {
                        if dark {
                            [74, 222, 128]
                        } else {
                            [21, 128, 54]
                        }
                    }
                    Tone::Orange => {
                        if dark {
                            [255, 193, 102]
                        } else {
                            [176, 99, 0]
                        }
                    }
                    Tone::Red => {
                        if dark {
                            [255, 134, 144]
                        } else {
                            [203, 38, 54]
                        }
                    }
                    Tone::Secondary => muted,
                };
                brush.SetColor(&color(rgb, 0.15));
                let rr = D2D1_ROUNDED_RECT {
                    rect: rect(pr, scroll),
                    radiusX: 10.0,
                    radiusY: 10.0,
                };
                target.FillRoundedRectangle(&rr, &brush);
                brush.SetColor(&color(rgb, 1.0));
                let display = pill
                    .key
                    .as_deref()
                    .map(|k| (frame.percent)(k, &pill.text))
                    .unwrap_or_else(|| pill.text.clone());
                let text: Vec<u16> = display.encode_utf16().collect();
                target.DrawText(
                    &text,
                    self.font(12.0, true),
                    &rect(
                        Rect {
                            x: pr.x + 7.0,
                            y: pr.y + 1.0,
                            w: pr.w - 14.0,
                            h: pr.h,
                        },
                        scroll,
                    ),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            for (index, t) in layout.texts.iter().enumerate() {
                let tr = shift(t.rect, t.card_id.as_deref());
                if !t.visibility.shown(hover) || tr.y + tr.h < scroll || tr.y > scroll + viewport {
                    continue;
                }
                let glow = if layout.updated == Some(index) {
                    frame.glow
                } else {
                    0.0
                };
                brush.SetColor(&color(
                    match t.ink {
                        Ink::Normal => fg,
                        Ink::Muted if glow > 0.0 => blend(muted, accent, glow),
                        Ink::Muted => muted,
                        Ink::Accent => accent,
                        Ink::Warning => {
                            if dark {
                                [255, 193, 102]
                            } else {
                                [176, 99, 0]
                            }
                        }
                        Ink::Error => {
                            if dark {
                                [255, 134, 144]
                            } else {
                                [203, 38, 54]
                            }
                        }
                    },
                    1.0,
                ));
                let display = t
                    .percent_key
                    .as_deref()
                    .map(|k| (frame.percent)(k, &t.text))
                    .unwrap_or_else(|| t.text.clone());
                let text: Vec<u16> = display.encode_utf16().collect();
                if t.centered {
                    let centered = self.write.CreateTextLayout(
                        &text,
                        self.font(t.size, t.bold),
                        tr.w,
                        tr.h,
                    )?;
                    centered.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER)?;
                    centered.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
                    target.DrawTextLayout(
                        pt(tr.x, tr.y - scroll),
                        &centered,
                        &brush,
                        D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    );
                    continue;
                }
                target.DrawText(
                    &text,
                    self.font(t.size, t.bold),
                    &rect(tr, scroll),
                    &brush,
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                    DWRITE_MEASURING_MODE_NATURAL,
                );
            }
            if let Some(hit) = focused.and_then(|i| layout.hits.get(i)) {
                let hr = shift(hit.rect, hit.group.as_deref());
                brush.SetColor(&color(accent, 1.0));
                target.DrawRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: rect(hr, scroll),
                        radiusX: 3.0,
                        radiusY: 3.0,
                    },
                    &brush,
                    1.0,
                    None,
                );
            }
            if frame.opacity < 1.0 {
                brush.SetColor(&color(panel, 1.0 - frame.opacity.clamp(0.0, 1.0)));
                target.FillRectangle(
                    &D2D_RECT_F {
                        left: 0.0,
                        top: 0.0,
                        right: pixels.0 as f32 / scale,
                        bottom: viewport,
                    },
                    &brush,
                );
            }
            let result = target.EndDraw(None, None);
            if result.is_err() {
                self.target = None;
            }
            result
        }
    }
}
