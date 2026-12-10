//! Full-screen overlay layers ("CRT effect") that a page draws with fixed `body::before` /
//! `body::after` pseudo-elements: horizontal scanlines from a `repeating-linear-gradient` and
//! a vignette from a `radial-gradient`. The canvas has no pseudo-elements, so it reads these
//! layers here and paints them over the page.

use std::collections::HashMap;

use crate::css::{self, Stylesheet};
use crate::style::{parse_color, substitute_vars, Color};

/// Lines across the screen: `line` px of `color` every `period` px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scanlines {
    pub color: Color,
    pub line: f32,
    pub period: f32,
}

/// Dark edges: transparent up to `inner`, then `color` at `outer` (fractions of the distance
/// from the centre to a corner).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vignette {
    pub color: Color,
    pub inner: f32,
    pub outer: f32,
    /// A circle; otherwise an ellipse with the screen's proportions.
    pub circle: bool,
}

/// The overlay layers of a page, in paint order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenOverlay {
    pub scanlines: Vec<Scanlines>,
    pub vignettes: Vec<Vignette>,
}

impl ScreenOverlay {
    pub fn is_empty(&self) -> bool {
        self.scanlines.is_empty() && self.vignettes.is_empty()
    }
}

const PSEUDOS: [&str; 4] = ["body:before", "body:after", "html:before", "html:after"];

/// Splits at commas (or whitespace with `ws`) that are not inside parentheses.
fn split_top(s: &str, ws: bool) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    let mut cur = String::new();
    for c in s.chars() {
        match c {
            '(' => {
                depth += 1;
                cur.push(c);
            }
            ')' => {
                depth -= 1;
                cur.push(c);
            }
            c if depth == 0 && ((!ws && c == ',') || (ws && c.is_whitespace())) => {
                if !cur.trim().is_empty() {
                    out.push(cur.trim().to_string());
                }
                cur.clear();
            }
            _ => cur.push(c),
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// `name(args)` → the arguments, split at top-level commas.
fn func_args(layer: &str, name: &str) -> Option<Vec<String>> {
    let inner = layer.trim().strip_prefix(name)?.trim_start().strip_prefix('(')?.strip_suffix(')')?;
    Some(split_top(inner, false))
}

/// A colour stop: the colour and its positions (none, one or two).
fn stop(arg: &str) -> Option<(Color, Vec<String>)> {
    let parts = split_top(arg, true);
    let color = parse_color(parts.first()?)?;
    Some((color, parts[1..].to_vec()))
}

fn px(v: &str) -> Option<f32> {
    let v = v.trim();
    if v == "0" {
        return Some(0.0);
    }
    v.strip_suffix("px")?.trim().parse().ok()
}

fn pct(v: &str) -> Option<f32> {
    let v = v.trim();
    if v == "0" {
        return Some(0.0);
    }
    v.strip_suffix('%')?.trim().parse::<f32>().ok().map(|x| x / 100.0)
}

fn with_opacity(c: Color, opacity: f32) -> Color {
    let [r, g, b, a] = c.0;
    Color([r, g, b, (a as f32 * opacity.clamp(0.0, 1.0)).round() as u8])
}

fn scanlines(layer: &str, opacity: f32) -> Option<Scanlines> {
    let mut args = func_args(layer, "repeating-linear-gradient")?;
    // Only horizontal lines: the gradient runs up or down.
    let first = args.first()?.to_ascii_lowercase();
    if parse_color(split_top(&first, true).first()?).is_none() {
        let dir = first.replace(' ', "");
        if !matches!(dir.as_str(), "0deg" | "180deg" | "360deg" | "-180deg" | "totop" | "tobottom" | "0turn" | "0.5turn") {
            return None;
        }
        args.remove(0);
    }
    // Flatten to (colour, position) points; a stop without a position follows the previous one.
    let mut pts: Vec<(Color, f32)> = Vec::new();
    for a in &args {
        let (c, pos) = stop(a)?;
        if pos.is_empty() {
            let p = pts.last().map_or(0.0, |l| l.1);
            pts.push((c, p));
        }
        for p in pos {
            pts.push((c, px(&p)?));
        }
    }
    let period = pts.iter().map(|p| p.1).fold(0.0, f32::max);
    let mut line = 0.0;
    let mut color = None;
    for w in pts.windows(2) {
        if w[0].0 .0[3] > 0 && w[1].0 .0[3] > 0 {
            line += (w[1].1 - w[0].1).max(0.0);
            color.get_or_insert(w[0].0);
        }
    }
    let color = with_opacity(color?, opacity);
    (period > 0.0 && line > 0.0 && line < period && color.0[3] > 0).then_some(Scanlines { color, line, period })
}

fn vignette(layer: &str, opacity: f32) -> Option<Vignette> {
    let mut args = func_args(layer, "radial-gradient")?;
    let first = args.first()?.to_ascii_lowercase();
    let mut circle = false;
    if parse_color(split_top(&first, true).first()?).is_none() {
        // Shape and position: only centred, sized to the farthest corner.
        if let Some(at) = first.split(" at ").nth(1) {
            if !matches!(at.trim(), "center" | "center center" | "50% 50%" | "50%") {
                return None;
            }
        }
        let shape = first.split(" at ").next().unwrap_or("");
        if shape.split_whitespace().any(|w| !matches!(w, "ellipse" | "circle" | "farthest-corner" | "at")) && !shape.trim().is_empty() && !first.starts_with("at ") {
            return None;
        }
        circle = shape.contains("circle");
        args.remove(0);
    }
    let stops: Vec<(Color, Vec<String>)> = args.iter().map(|a| stop(a)).collect::<Option<_>>()?;
    let (last_c, last_p) = stops.last()?;
    if last_c.0[3] == 0 {
        return None;
    }
    let outer = last_p.last().and_then(|p| pct(p)).unwrap_or(1.0);
    // The clear centre runs to the last transparent stop.
    let inner = stops.iter().rev().find(|(c, _)| c.0[3] == 0).map(|(_, p)| p.last().and_then(|p| pct(p)).unwrap_or(0.0)).unwrap_or(0.0);
    let color = with_opacity(*last_c, opacity);
    (outer > inner && color.0[3] > 0).then_some(Vignette { color, inner, outer, circle })
}

/// Reads the overlay layers from the page's stylesheets. `vars` are the custom properties as
/// `body` sees them (they include the ones set on `:root`).
pub fn screen_overlay(sheets: &[&Stylesheet], vars: &HashMap<String, String>, viewport: (f32, f32)) -> ScreenOverlay {
    // The cascade per pseudo-element, in source order (later declarations win).
    let mut decls: Vec<(usize, HashMap<String, String>)> = Vec::new();
    for sheet in sheets {
        for (_, media, rule) in sheet.rules() {
            if media.is_some_and(|q| !css::media_matches(q, viewport.0, viewport.1)) {
                continue;
            }
            for sel in rule.selector.split(',') {
                let s = sel.trim().to_ascii_lowercase().replace("::", ":").replace(":root:", "html:");
                let Some(i) = PSEUDOS.iter().position(|p| *p == s) else { continue };
                let idx = match decls.iter().position(|(k, _)| *k == i) {
                    Some(x) => x,
                    None => {
                        decls.push((i, HashMap::new()));
                        decls.len() - 1
                    }
                };
                for d in &rule.declarations {
                    let p = d.property.to_ascii_lowercase();
                    // `background` resets the image, `background-image` only sets it.
                    let key = if p == "background" { "background-image".to_string() } else { p };
                    decls[idx].1.insert(key, substitute_vars(&d.value, vars, 0));
                }
            }
        }
    }
    let mut out = ScreenOverlay::default();
    decls.sort_by_key(|(i, _)| *i);
    for (_, d) in decls {
        let get = |k: &str| d.get(k).map(|v| v.trim().to_ascii_lowercase());
        if get("position").as_deref() != Some("fixed") || get("display").as_deref() == Some("none") {
            continue;
        }
        if get("content").is_none_or(|c| c == "none" || c == "normal") {
            continue;
        }
        // Layers behind the page content are backgrounds, not an overlay.
        if get("z-index").and_then(|z| z.parse::<i32>().ok()).is_some_and(|z| z < 0) {
            continue;
        }
        let opacity = get("opacity").and_then(|o| o.parse::<f32>().ok()).unwrap_or(1.0);
        let Some(bg) = get("background-image") else { continue };
        // CSS paints the first layer on top; collect them bottom-up.
        for layer in split_top(&bg, false).iter().rev() {
            if let Some(s) = scanlines(layer, opacity) {
                out.scanlines.push(s);
            } else if let Some(v) = vignette(layer, opacity) {
                out.vignettes.push(v);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::presets;

    fn overlay(src: &str) -> ScreenOverlay {
        let sheet = css::parse_stylesheet(src);
        let vars: HashMap<String, String> = sheet
            .rules()
            .into_iter()
            .filter(|(_, m, r)| m.is_none() && r.selector.trim() == ":root")
            .flat_map(|(_, _, r)| r.declarations.iter().filter(|d| d.property.starts_with("--")).map(|d| (d.property.clone(), d.value.clone())).collect::<Vec<_>>())
            .collect();
        screen_overlay(&[&sheet], &vars, (1200.0, 800.0))
    }

    #[test]
    fn reads_the_preset_crt_layers() {
        let mut sheet = css::parse_stylesheet("");
        presets::apply_to_sheet(&mut sheet, presets::find("Neon Night").unwrap());
        let o = overlay(&sheet.to_css());
        assert_eq!(o.scanlines, vec![Scanlines { color: Color([0, 0, 0, 46]), line: 1.0, period: 3.0 }]);
        assert_eq!(o.vignettes, vec![Vignette { color: Color([0, 0, 0, 166]), inner: 0.55, outer: 1.0, circle: false }]);
        // The grid on body::after sits behind the content and is not an overlay.
        presets::set_crt(&mut sheet, presets::Crt { scanlines: 0.3, vignette: 0.0 });
        let o = overlay(&sheet.to_css());
        assert_eq!(o.scanlines[0].color, Color([0, 0, 0, 77]));
        assert!(o.vignettes.is_empty());
        presets::set_crt(&mut sheet, presets::Crt::OFF);
        assert!(overlay(&sheet.to_css()).is_empty());
    }

    #[test]
    fn reads_hand_written_layers() {
        let o = overlay(
            "body::before{content:\"\";position:fixed;inset:0;pointer-events:none;z-index:100;\
             background:repeating-linear-gradient(0deg,rgba(0,0,0,.18) 0 1px,transparent 1px 3px);mix-blend-mode:multiply}\
             body::after{content:\"\";position:fixed;inset:0;pointer-events:none;z-index:99;\
             background:radial-gradient(ellipse at center,transparent 55%,rgba(0,0,0,.65))}",
        );
        assert_eq!(o.scanlines, vec![Scanlines { color: Color([0, 0, 0, 46]), line: 1.0, period: 3.0 }]);
        assert_eq!(o.vignettes, vec![Vignette { color: Color([0, 0, 0, 166]), inner: 0.55, outer: 1.0, circle: false }]);
    }

    #[test]
    fn ignores_what_is_not_an_overlay() {
        // Not fixed, vertical stripes, off-centre, hidden.
        assert!(overlay("body::before{content:'';position:absolute;background:repeating-linear-gradient(0deg,#000 0 1px,transparent 1px 3px)}").is_empty());
        assert!(overlay("body::before{content:'';position:fixed;background:repeating-linear-gradient(90deg,#000 0 1px,transparent 1px 3px)}").is_empty());
        assert!(overlay("body::after{content:'';position:fixed;background:radial-gradient(circle at top left,transparent 50%,#000)}").is_empty());
        assert!(overlay("body::after{content:'';position:fixed;display:none;background:radial-gradient(transparent 50%,#000)}").is_empty());
        // Media queries count, opacity scales.
        let o = overlay("@media (max-width: 600px) { body::before{content:'';position:fixed;background:repeating-linear-gradient(0deg,#000 0 1px,transparent 1px 3px)} }\
                         html::after{content:'';position:fixed;opacity:.5;background:radial-gradient(circle,transparent 40%,rgba(0,0,0,0.8) 90%)}");
        assert!(o.scanlines.is_empty());
        assert_eq!(o.vignettes, vec![Vignette { color: Color([0, 0, 0, 102]), inner: 0.4, outer: 0.9, circle: true }]);
    }
}
