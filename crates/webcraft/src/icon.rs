//! The WebCraft app icon, drawn procedurally: a rounded square with a blue-violet gradient,
//! a white browser-window frame and a `</>` mark. Used for the window icon and written to
//! disk by `webcraft --write-icon` for the app launchers.

/// RGBA pixels of the icon at `size` × `size`.
pub fn rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let mut out = vec![0u8; (size * size * 4) as usize];
    let radius = s * 0.22;
    let aa = 1.0f32.max(s / 256.0);
    // Window frame (in units of the icon size).
    let frame = (0.17, 0.22, 0.83, 0.78);
    let bar = 0.33; // bottom of the title bar
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Background: rounded square.
            let d_bg = rounded_rect_sdf(px, py, 0.0, 0.0, s, s, radius);
            let a_bg = coverage(d_bg, aa);
            if a_bg <= 0.0 {
                continue;
            }
            let t = ((px + py) / (2.0 * s)).clamp(0.0, 1.0);
            let top = [70.0, 120.0, 255.0];
            let bottom = [140.0, 70.0, 230.0];
            let mut c = [lerp(top[0], bottom[0], t), lerp(top[1], bottom[1], t), lerp(top[2], bottom[2], t)];
            // White window.
            let (fx0, fy0, fx1, fy1) = (frame.0 * s, frame.1 * s, frame.2 * s, frame.3 * s);
            let d_win = rounded_rect_sdf(px, py, fx0, fy0, fx1, fy1, s * 0.05);
            let a_win = coverage(d_win, aa);
            let white = [255.0, 255.0, 255.0];
            let tint = [236.0, 240.0, 255.0];
            if a_win > 0.0 {
                let fill = if py < bar * s { white } else { tint };
                c = mix(c, fill, a_win);
                // Title-bar dots.
                for (i, col) in [[255.0, 95.0, 87.0], [255.0, 189.0, 46.0], [40.0, 200.0, 64.0]].iter().enumerate() {
                    let cx = fx0 + s * (0.055 + 0.055 * i as f32);
                    let cy = (fy0 + bar * s) / 2.0;
                    let d = ((px - cx).powi(2) + (py - cy).powi(2)).sqrt() - s * 0.019;
                    c = mix(c, *col, coverage(d, aa) * a_win);
                }
                // Separator under the title bar.
                let d_sep = (py - bar * s).abs() - s * 0.006;
                c = mix(c, [190.0, 200.0, 235.0], coverage(d_sep, aa) * a_win);
                // `</>` mark.
                let ink = [76.0, 90.0, 230.0];
                let w = s * 0.032;
                let cy = (bar * s + fy1) / 2.0;
                let h = s * 0.12;
                let segs = [
                    // <
                    ((0.40, cy - h), (0.30, cy)),
                    ((0.30, cy), (0.40, cy + h)),
                    // >
                    ((0.60, cy - h), (0.70, cy)),
                    ((0.70, cy), (0.60, cy + h)),
                    // /
                    ((0.54, cy - h * 1.15), (0.46, cy + h * 1.15)),
                ];
                for ((ax, ay), (bx, by)) in segs {
                    let d = segment_dist(px, py, ax * s, ay, bx * s, by) - w;
                    c = mix(c, ink, coverage(d, aa) * a_win);
                }
            }
            let i = ((y * size + x) * 4) as usize;
            out[i] = c[0].round() as u8;
            out[i + 1] = c[1].round() as u8;
            out[i + 2] = c[2].round() as u8;
            out[i + 3] = (a_bg * 255.0).round() as u8;
        }
    }
    out
}

pub fn egui_icon(size: u32) -> egui::IconData {
    egui::IconData { rgba: rgba(size), width: size, height: size }
}

/// Writes the icon to an image file; the format follows the extension (PNG, ICO).
pub fn write_png(path: &std::path::Path, size: u32) -> Result<(), String> {
    let img = image::RgbaImage::from_raw(size, size, rgba(size)).ok_or("bad icon buffer")?;
    img.save(path).map_err(|e| e.to_string())
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [lerp(a[0], b[0], t), lerp(a[1], b[1], t), lerp(a[2], b[2], t)]
}

/// 1 inside, 0 outside, smooth across the edge.
fn coverage(d: f32, aa: f32) -> f32 {
    (0.5 - d / aa).clamp(0.0, 1.0)
}

fn rounded_rect_sdf(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32, r: f32) -> f32 {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (hx, hy) = ((x1 - x0) / 2.0 - r, (y1 - y0) / 2.0 - r);
    let qx = (px - cx).abs() - hx;
    let qy = (py - cy).abs() - hy;
    let outside = (qx.max(0.0).powi(2) + qy.max(0.0).powi(2)).sqrt();
    outside + qx.max(qy).min(0.0) - r
}

fn segment_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (vx, vy) = (bx - ax, by - ay);
    let (wx, wy) = (px - ax, py - ay);
    let t = ((wx * vx + wy * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
    ((px - ax - vx * t).powi(2) + (py - ay - vy * t).powi(2)).sqrt()
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_transparent_corners_and_opaque_centre() {
        let size = 64;
        let px = super::rgba(size);
        assert_eq!(px[3], 0, "top-left corner is transparent");
        let c = ((size / 2 * size + size / 2) * 4) as usize;
        assert_eq!(px[c + 3], 255);
    }
}
