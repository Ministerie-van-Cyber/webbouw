//! Paints a [`Layout`] with egui.

use egui::epaint::{CornerRadius, Mesh, RectShape, Shadow, Vertex, WHITE_UV};
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Vec2};

use crate::images::ImageCache;
use crate::layout::{BgPaint, BoxPaint, GlowPaint, Item, Layout, LayerPaint};
use webbouw_core::style::anim::{self, Keyframes};
use webbouw_core::style::Len;
use webbouw_core::style::{BackgroundSize, ListStyle};

fn corner(r: [f32; 4]) -> CornerRadius {
    let c = |v: f32| v.round().clamp(0.0, 255.0) as u8;
    CornerRadius { nw: c(r[0]), ne: c(r[1]), se: c(r[2]), sw: c(r[3]) }
}

/// Effects to paint: text glow and (animated) glitch layers, at `time` seconds.
pub struct Fx<'a> {
    pub time: f64,
    pub keyframes: &'a Keyframes,
}

pub fn paint_layout(painter: &Painter, layout: &Layout, origin: Vec2, images: &mut ImageCache, fx: Option<&Fx>) {
    let ctx = painter.ctx().clone();
    let mut stack: Vec<Painter> = vec![painter.clone()];
    for item in &layout.items {
        let p = stack.last().unwrap().clone();
        match item {
            Item::Box(b) => paint_box(&p, b, origin, images, &ctx),
            Item::Text { pos, galley, .. } => {
                p.galley(*pos + origin, galley.clone(), Color32::BLACK);
            }
            Item::Glow { pos, galley, shadows } => {
                if fx.is_some() {
                    paint_glow(&p, *pos + origin, galley, shadows, 1.0);
                }
            }
            Item::Layer(l) => {
                if let Some(fx) = fx {
                    paint_layer(&p, l, origin, fx);
                }
            }
            Item::Image { rect, src, radius, tint } => {
                let r = rect.translate(origin);
                if let Some((tex, _)) = images.texture(&ctx, src) {
                    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                    p.add(RectShape::filled(r, corner([*radius; 4]), *tint).with_texture(tex, uv));
                }
            }
            Item::Placeholder { rect, label } => {
                let r = rect.translate(origin);
                p.rect(r, 2.0, Color32::from_rgb(232, 235, 241), Stroke::new(1.0_f32, Color32::from_rgb(180, 186, 199)), StrokeKind::Inside);
                p.line_segment([r.left_top(), r.right_bottom()], Stroke::new(1.0_f32, Color32::from_rgb(210, 214, 222)));
                p.line_segment([r.right_top(), r.left_bottom()], Stroke::new(1.0_f32, Color32::from_rgb(210, 214, 222)));
                if r.width() > 30.0 && r.height() > 14.0 {
                    let clip = p.with_clip_rect(r.intersect(p.clip_rect()));
                    clip.text(r.center(), Align2::CENTER_CENTER, label, FontId::proportional(12.0), Color32::from_rgb(90, 98, 115));
                }
            }
            Item::Bullet { center, radius, kind, color } => {
                let c = *center + origin;
                match kind {
                    ListStyle::Circle => {
                        p.circle_stroke(c, *radius, Stroke::new(1.0_f32, *color));
                    }
                    ListStyle::Square => {
                        p.rect_filled(Rect::from_center_size(c, vec2(radius * 2.0, radius * 2.0)), 0.0, *color);
                    }
                    _ => {
                        p.circle_filled(c, *radius, *color);
                    }
                }
            }
            Item::Check { rect, round, checked } => {
                let r = rect.translate(origin);
                let accent = Color32::from_rgb(0, 117, 255);
                if *round {
                    p.circle(r.center(), r.width() / 2.0, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_gray(118)));
                    if *checked {
                        p.circle_filled(r.center(), r.width() / 4.0, accent);
                    }
                } else if *checked {
                    p.rect_filled(r, 2.0, accent);
                    let a = pos2(r.min.x + r.width() * 0.22, r.center().y);
                    let b = pos2(r.min.x + r.width() * 0.42, r.max.y - r.height() * 0.25);
                    let c = pos2(r.max.x - r.width() * 0.2, r.min.y + r.height() * 0.25);
                    p.line_segment([a, b], Stroke::new(1.6_f32, Color32::WHITE));
                    p.line_segment([b, c], Stroke::new(1.6_f32, Color32::WHITE));
                } else {
                    p.rect(r, 2.0, Color32::WHITE, Stroke::new(1.0_f32, Color32::from_gray(118)), StrokeKind::Inside);
                }
            }
            Item::PushClip(rect) => {
                let clip = rect.translate(origin).intersect(p.clip_rect());
                stack.push(p.with_clip_rect(clip));
            }
            Item::PopClip => {
                if stack.len() > 1 {
                    stack.pop();
                }
            }
        }
    }
}

fn paint_box(p: &Painter, b: &BoxPaint, origin: Vec2, images: &mut ImageCache, ctx: &egui::Context) {
    let r = b.rect.translate(origin);
    if r.width() <= 0.0 && r.height() <= 0.0 {
        return;
    }
    let cr = corner(b.radius);
    if let Some((off, blur, spread, color)) = b.shadow {
        let sh = Shadow {
            offset: [off.x.round().clamp(-127.0, 127.0) as i8, off.y.round().clamp(-127.0, 127.0) as i8],
            blur: blur.round().clamp(0.0, 255.0) as u8,
            spread: spread.round().clamp(0.0, 255.0) as u8,
            color,
        };
        p.add(sh.as_shape(r, cr));
    }
    if b.fill.a() > 0 {
        p.rect_filled(r, cr, b.fill);
    }
    match &b.background {
        Some(BgPaint::Gradient { stops, angle_deg }) => paint_gradient(p, r, b.radius, stops, *angle_deg),
        Some(BgPaint::Image { src, size }) => {
            if let Some((tex, isz)) = images.texture(ctx, src) {
                let clip = p.with_clip_rect(r.intersect(p.clip_rect()));
                let dest = match size {
                    BackgroundSize::Cover => {
                        let s = (r.width() / isz.x).max(r.height() / isz.y);
                        Rect::from_center_size(r.center(), isz * s)
                    }
                    BackgroundSize::Contain => {
                        let s = (r.width() / isz.x).min(r.height() / isz.y);
                        Rect::from_center_size(r.center(), isz * s)
                    }
                    BackgroundSize::Auto => Rect::from_min_size(r.min, isz),
                };
                let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                clip.add(RectShape::filled(dest, cr, Color32::WHITE).with_texture(tex, uv));
            }
        }
        None => {}
    }
    let bw = b.border;
    if bw.iter().any(|w| *w > 0.0) {
        let same = bw.iter().all(|w| (*w - bw[0]).abs() < 0.01) && b.border_color.iter().all(|c| *c == b.border_color[0]);
        if same {
            p.rect_stroke(r, cr, Stroke::new(bw[0], b.border_color[0]), StrokeKind::Inside);
        } else {
            let sides = [
                Rect::from_min_max(r.min, pos2(r.max.x, r.min.y + bw[0])),
                Rect::from_min_max(pos2(r.max.x - bw[1], r.min.y), r.max),
                Rect::from_min_max(pos2(r.min.x, r.max.y - bw[2]), r.max),
                Rect::from_min_max(r.min, pos2(r.min.x + bw[3], r.max.y)),
            ];
            for (i, side) in sides.iter().enumerate() {
                if bw[i] > 0.0 && b.border_color[i].a() > 0 {
                    p.rect_filled(*side, 0.0, b.border_color[i]);
                }
            }
        }
    }
}

/// Points of a rounded rectangle outline.
fn rounded_points(r: Rect, radius: [f32; 4]) -> Vec<Pos2> {
    let max_r = r.width().min(r.height()) / 2.0;
    let rad: Vec<f32> = radius.iter().map(|v| v.min(max_r).max(0.0)).collect();
    let corners = [
        (pos2(r.min.x + rad[0], r.min.y + rad[0]), rad[0], 180.0f32),
        (pos2(r.max.x - rad[1], r.min.y + rad[1]), rad[1], 270.0),
        (pos2(r.max.x - rad[2], r.max.y - rad[2]), rad[2], 0.0),
        (pos2(r.min.x + rad[3], r.max.y - rad[3]), rad[3], 90.0),
    ];
    let mut pts = Vec::new();
    for (c, rr, start) in corners {
        if rr <= 0.0 {
            pts.push(c);
            continue;
        }
        for k in 0..=6 {
            let a = (start + 90.0 * k as f32 / 6.0).to_radians();
            pts.push(c + vec2(a.cos(), a.sin()) * rr);
        }
    }
    pts
}

fn paint_gradient(p: &Painter, r: Rect, radius: [f32; 4], stops: &[Color32], angle_deg: f32) {
    if stops.is_empty() {
        return;
    }
    // CSS angles: 0deg points up, 90deg right; gradient runs along this direction.
    let a = angle_deg.to_radians();
    let dir = vec2(a.sin(), -a.cos());
    let half = (r.width() * dir.x.abs() + r.height() * dir.y.abs()) / 2.0;
    let center = r.center();
    let t_of = |pt: Pos2| -> f32 {
        let d = (pt - center).dot(dir);
        if half <= 0.0 { 0.0 } else { (d / half + 1.0) / 2.0 }
    };
    let color_at = |t: f32| -> Color32 {
        let t = t.clamp(0.0, 1.0);
        if stops.len() == 1 {
            return stops[0];
        }
        let seg = t * (stops.len() - 1) as f32;
        let i = (seg.floor() as usize).min(stops.len() - 2);
        let f = seg - i as f32;
        lerp_color(stops[i], stops[i + 1], f)
    };
    let pts = rounded_points(r, radius);
    let mut mesh = Mesh::default();
    mesh.vertices.push(Vertex { pos: center, uv: WHITE_UV, color: color_at(t_of(center)) });
    for pt in &pts {
        mesh.vertices.push(Vertex { pos: *pt, uv: WHITE_UV, color: color_at(t_of(*pt)) });
    }
    let n = pts.len() as u32;
    for i in 0..n {
        mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
    }
    p.add(Shape::mesh(mesh));
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()), l(a.a(), b.a()))
}

fn to_color32(c: webbouw_core::style::Color) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Paints a page's full-screen overlay (CRT scanlines and vignette) over `rect`, the visible
/// part of the page, which stands in for the browser window: the layers stay put while the
/// page scrolls, like `position: fixed`.
pub fn paint_screen_overlay(p: &Painter, rect: Rect, overlay: &webbouw_core::screen_fx::ScreenOverlay, zoom: f32) {
    if rect.width() <= 0.0 || rect.height() <= 0.0 {
        return;
    }
    let p = p.with_clip_rect(rect.intersect(p.clip_rect()));
    let ppp = p.ctx().pixels_per_point();
    for s in &overlay.scanlines {
        let period = s.period * zoom;
        let line = s.line * zoom;
        let color = to_color32(s.color);
        if period * ppp < 2.0 {
            // Too fine to draw line by line: the average darkness.
            p.rect_filled(rect, 0.0, color.gamma_multiply(line / period));
            continue;
        }
        let mut mesh = Mesh::default();
        let mut y = rect.top();
        while y < rect.bottom() {
            let y0 = (y * ppp).round() / ppp;
            let h = (line * ppp).round().max(1.0) / ppp;
            mesh.add_colored_rect(Rect::from_x_y_ranges(rect.x_range(), y0..=(y0 + h).min(rect.bottom())), color);
            y += period;
        }
        p.add(Shape::mesh(mesh));
    }
    for v in &overlay.vignettes {
        let color = to_color32(v.color);
        let c = rect.center();
        // 100% reaches the corners (farthest-corner).
        let (rx, ry) = if v.circle {
            let r = (rect.width().powi(2) + rect.height().powi(2)).sqrt() / 2.0;
            (r, r)
        } else {
            (rect.width() / 2.0 * std::f32::consts::SQRT_2, rect.height() / 2.0 * std::f32::consts::SQRT_2)
        };
        const SEG: usize = 72;
        const RINGS: usize = 16;
        // Rings from the clear centre out to the last stop, then a solid band to past the corners.
        let mut ts: Vec<(f32, Color32)> = (0..=RINGS)
            .map(|i| {
                let f = i as f32 / RINGS as f32;
                (v.inner + (v.outer - v.inner) * f, color.gamma_multiply(f))
            })
            .collect();
        let far = (rect.width().powi(2) + rect.height().powi(2)).sqrt() / rx.min(ry) + 0.1;
        if far > v.outer {
            ts.push((far, color));
        }
        let mut mesh = Mesh::default();
        for (ri, (t, col)) in ts.iter().enumerate() {
            for si in 0..SEG {
                let a = si as f32 / SEG as f32 * std::f32::consts::TAU;
                mesh.vertices.push(Vertex { pos: pos2(c.x + a.cos() * rx * t, c.y + a.sin() * ry * t), uv: WHITE_UV, color: *col });
            }
            if ri > 0 {
                let (b0, b1) = (((ri - 1) * SEG) as u32, (ri * SEG) as u32);
                for si in 0..SEG as u32 {
                    let sn = (si + 1) % SEG as u32;
                    mesh.add_triangle(b0 + si, b0 + sn, b1 + si);
                    mesh.add_triangle(b0 + sn, b1 + sn, b1 + si);
                }
            }
        }
        p.add(Shape::mesh(mesh));
    }
}

/// Draws `text-shadow` layers behind a text. Blur is approximated with copies spread around
/// the offset, fading out.
fn paint_glow(p: &Painter, pos: Pos2, galley: &std::sync::Arc<egui::Galley>, shadows: &[GlowPaint], opacity: f32) {
    // CSS paints the first shadow on top.
    for sh in shadows.iter().rev() {
        let color = sh.color.gamma_multiply(opacity);
        if color.a() == 0 {
            continue;
        }
        let at = pos + sh.offset;
        if sh.blur < 1.0 {
            p.galley_with_override_text_color(at, galley.clone(), color);
            continue;
        }
        // Rings of copies; the total stays near the shadow's own alpha.
        let rings: &[(f32, usize)] = &[(0.0, 1), (0.2, 6), (0.4, 10), (0.6, 14), (0.8, 18), (1.0, 22)];
        let count: usize = rings.iter().map(|r| r.1).sum();
        let each = color.gamma_multiply((2.2 / count as f32).min(1.0));
        for (f, n) in rings {
            let r = sh.blur * f;
            for k in 0..*n {
                let a = k as f32 / *n as f32 * std::f32::consts::TAU + f * 1.3;
                p.galley_with_override_text_color(at + vec2(a.cos() * r, a.sin() * r), galley.clone(), each);
            }
        }
    }
}

fn len_px(l: Len, base: f32, zoom: f32) -> f32 {
    match l {
        Len::Auto => 0.0,
        Len::Lin { px, pct } => px * zoom + pct / 100.0 * base,
    }
}

/// Paints a glitch layer: the element's text again, moved, cut and coloured.
fn paint_layer(p: &Painter, l: &LayerPaint, origin: Vec2, fx: &Fx) {
    let smp = anim::sample(&l.style, fx.keyframes, fx.time);
    if smp.opacity <= 0.004 {
        return;
    }
    let base = l.rect.translate(origin);
    let shift = l.offset + vec2(len_px(smp.translate[0], base.width(), l.zoom), len_px(smp.translate[1], base.height(), l.zoom));
    let bx = base.translate(shift);
    let clip = match smp.clip_inset {
        Some([t, r, b, lft]) => Rect::from_min_max(
            pos2(bx.min.x + len_px(lft, bx.width(), l.zoom), bx.min.y + len_px(t, bx.height(), l.zoom)),
            pos2(bx.max.x - len_px(r, bx.width(), l.zoom), bx.max.y - len_px(b, bx.height(), l.zoom)),
        ),
        None => bx,
    };
    if clip.width() <= 0.0 || clip.height() <= 0.0 {
        return;
    }
    let p = p.with_clip_rect(clip.intersect(p.clip_rect()));
    if l.bg.a() > 0 {
        p.rect_filled(clip, 0.0, l.bg.gamma_multiply(smp.opacity));
    }
    let color = l.color.gamma_multiply(smp.opacity);
    for (pos, galley) in &l.texts {
        let at = *pos + origin + shift;
        if !l.glows.is_empty() {
            paint_glow(&p, at, galley, &l.glows, smp.opacity);
        }
        p.galley_with_override_text_color(at, galley.clone(), color);
    }
}
