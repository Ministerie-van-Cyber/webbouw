//! `@keyframes` animations, for the properties the canvas animates: `opacity`,
//! `clip-path: inset()` and `transform: translate()`.

use std::collections::HashMap;

use super::{parse_inset, AnimDirection, Animation, ComputedStyle, Ctx, Len};
use crate::css::{self, Item, Stylesheet};

/// One keyframe: its offsets (0–1) and declarations.
#[derive(Clone, Debug, PartialEq)]
pub struct Keyframe {
    pub offsets: Vec<f32>,
    pub decls: Vec<(String, String)>,
}

pub type Keyframes = HashMap<String, Vec<Keyframe>>;

/// All `@keyframes` of the stylesheets (a later one with the same name wins).
pub fn keyframes(sheets: &[&Stylesheet]) -> Keyframes {
    let mut out = Keyframes::new();
    for sheet in sheets {
        for item in &sheet.items {
            let Item::Raw(raw) = item else { continue };
            let t = raw.trim();
            let Some(rest) = t.strip_prefix("@keyframes").or_else(|| t.strip_prefix("@-webkit-keyframes")) else { continue };
            let Some(open) = rest.find('{') else { continue };
            let name = rest[..open].trim().trim_matches('"').to_string();
            let body = rest[open + 1..].trim_end().strip_suffix('}').unwrap_or(&rest[open + 1..]);
            let mut frames = Vec::new();
            for block in body.split('}') {
                let Some((sel, decls)) = block.split_once('{') else { continue };
                let offsets: Vec<f32> = sel
                    .split(',')
                    .filter_map(|o| match o.trim().to_ascii_lowercase().as_str() {
                        "from" => Some(0.0),
                        "to" => Some(1.0),
                        o => o.strip_suffix('%').and_then(|p| p.trim().parse::<f32>().ok()).map(|p| p / 100.0),
                    })
                    .collect();
                if offsets.is_empty() {
                    continue;
                }
                let decls = css::parse_declarations(decls).into_iter().map(|d| (d.property.to_ascii_lowercase(), d.value)).collect();
                frames.push(Keyframe { offsets, decls });
            }
            if !frames.is_empty() {
                out.insert(name, frames);
            }
        }
    }
    out
}

/// Animated values at one moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    pub opacity: f32,
    pub clip_inset: Option<[Len; 4]>,
    pub translate: [Len; 2],
}

impl Sample {
    pub fn of(s: &ComputedStyle) -> Sample {
        Sample { opacity: s.opacity, clip_inset: s.clip_inset, translate: s.translate }
    }
}

/// Progress through the keyframes (0–1) at `time` seconds, or `None` when the animation is
/// not running (before its delay or after its last iteration).
pub fn progress(a: &Animation, time: f64) -> Option<f32> {
    if a.duration <= 0.0 {
        return None;
    }
    let t = time - a.delay as f64;
    if t < 0.0 {
        return None;
    }
    let iter = (t / a.duration as f64).floor();
    if iter >= a.iterations as f64 {
        return None;
    }
    let p = ((t / a.duration as f64) - iter) as f32;
    let odd = (iter as i64) % 2 == 1;
    Some(match a.direction {
        AnimDirection::Normal => p,
        AnimDirection::Reverse => 1.0 - p,
        AnimDirection::Alternate => {
            if odd {
                1.0 - p
            } else {
                p
            }
        }
        AnimDirection::AlternateReverse => {
            if odd {
                p
            } else {
                1.0 - p
            }
        }
    })
}

fn lerp_len(a: Len, b: Len, f: f32) -> Len {
    match (a, b) {
        (Len::Lin { px: ap, pct: aq }, Len::Lin { px: bp, pct: bq }) => Len::Lin { px: ap + (bp - ap) * f, pct: aq + (bq - aq) * f },
        _ if f < 1.0 => a,
        _ => b,
    }
}

/// The value of one property at progress `p`: interpolated between the keyframes that set
/// it, with the static value standing in at 0% and 100% when those don't.
fn track<T: Copy>(frames: &[Keyframe], prop: &[&str], base: T, parse: impl Fn(&str) -> Option<T>, lerp: impl Fn(T, T, f32) -> T, p: f32, steps: Option<u32>) -> T {
    let mut pts: Vec<(f32, T)> = Vec::new();
    for f in frames {
        if let Some((_, v)) = f.decls.iter().rev().find(|(k, _)| prop.contains(&k.as_str())) {
            if let Some(v) = parse(v) {
                for o in &f.offsets {
                    pts.push((*o, v));
                }
            }
        }
    }
    if pts.is_empty() {
        return base;
    }
    pts.sort_by(|a, b| a.0.total_cmp(&b.0));
    if pts[0].0 > 0.0 {
        pts.insert(0, (0.0, base));
    }
    if pts.last().unwrap().0 < 1.0 {
        pts.push((1.0, base));
    }
    let i = pts.iter().rposition(|(o, _)| *o <= p).unwrap_or(0);
    let Some(next) = pts.get(i + 1) else { return pts[i].1 };
    let (o0, v0) = pts[i];
    let span = (next.0 - o0).max(1e-6);
    let mut f = ((p - o0) / span).clamp(0.0, 1.0);
    if let Some(n) = steps {
        f = (f * n as f32).floor() / n as f32;
    }
    lerp(v0, next.1, f)
}

/// The animated values of a style at `time` seconds.
pub fn sample(style: &ComputedStyle, frames: &Keyframes, time: f64) -> Sample {
    let base = Sample::of(style);
    let Some(a) = &style.animation else { return base };
    let Some(frames) = frames.get(&a.name) else { return base };
    let Some(p) = progress(a, time) else { return base };
    let ctx = Ctx { font_size: style.font_size, root_font_size: 16.0, vw: 0.0, vh: 0.0 };
    let opacity = track(frames, &["opacity"], base.opacity, |v| v.trim().parse::<f32>().ok().map(|o| o.clamp(0.0, 1.0)), |a, b, f| a + (b - a) * f, p, a.steps);
    let clip = track(
        frames,
        &["clip-path"],
        base.clip_inset,
        |v| Some(parse_inset(&v.to_ascii_lowercase(), &ctx)),
        |a, b, f| match (a, b) {
            (Some(a), Some(b)) => Some([0, 1, 2, 3].map(|i| lerp_len(a[i], b[i], f))),
            _ if f < 1.0 => a,
            _ => b,
        },
        p,
        a.steps,
    );
    let translate = track(
        frames,
        &["transform", "translate"],
        base.translate,
        |v| {
            let mut s = ComputedStyle::default();
            let prop = if v.contains('(') { "transform" } else { "translate" };
            super::apply(&mut s, &ComputedStyle::default(), prop, v, &ctx);
            Some(s.translate)
        },
        |a, b, f| [lerp_len(a[0], b[0], f), lerp_len(a[1], b[1], f)],
        p,
        a.steps,
    );
    Sample { opacity, clip_inset: clip, translate }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse_document;
    use crate::style::compute_styles;

    #[test]
    fn glitch_layers_animate() {
        let css_src = format!("{}{}", wc_cy_glitch_css!(), wc_cy_glitch_flash_css!());
        let sheet = css::parse_stylesheet(&css_src);
        let kf = keyframes(&[&sheet]);
        assert_eq!(kf["cy-glitch"].len(), 6);
        let doc = parse_document("<html><body><h1 class=\"cy-glitch-flash\" data-text=\"HI\">HI</h1><h2 class=\"cy-glitch\" data-text=\"YO\">YO</h2></body></html>");
        let styles = compute_styles(&doc, &[&sheet], (800.0, 600.0));
        let h1 = doc.find_all(doc.root(), "h1")[0];
        let layers = &styles.get(h1).unwrap().pseudo;
        assert_eq!(layers.len(), 2);
        let before = &layers[0];
        assert!(!before.after && before.text == "HI");
        assert_eq!(before.style.translate, [Len::px(-3.0), Len::ZERO]);
        assert_eq!(before.style.clip_inset, Some([Len::ZERO, Len::ZERO, Len::Lin { px: 0.0, pct: 55.0 }, Len::ZERO]));
        // steps(1): hidden most of the time, shown at 90–92% and 95–97% of 4s.
        assert_eq!(sample(&before.style, &kf, 1.0).opacity, 0.0);
        assert_eq!(sample(&before.style, &kf, 3.65).opacity, 1.0);
        assert_eq!(sample(&before.style, &kf, 3.75).opacity, 0.0);
        assert_eq!(sample(&before.style, &kf, 3.85).opacity, 1.0);
        // The classic glitch slides its clip between keyframes.
        let h2 = doc.find_all(doc.root(), "h2")[0];
        let g = &styles.get(h2).unwrap().pseudo[0].style;
        assert_eq!(g.inset[3], Len::px(2.0));
        let a = sample(g, &kf, 0.0).clip_inset.unwrap();
        let b = sample(g, &kf, 0.3).clip_inset.unwrap();
        assert_ne!(a, b);
        assert_eq!(styles.get(h2).unwrap().text_shadow.len(), 2);
    }

    #[test]
    fn progress_follows_direction_and_iterations() {
        let a = Animation { name: "x".into(), duration: 2.0, delay: 1.0, iterations: 2.0, direction: AnimDirection::Alternate, steps: None };
        assert_eq!(progress(&a, 0.5), None);
        assert_eq!(progress(&a, 2.0), Some(0.5));
        assert_eq!(progress(&a, 3.5), Some(0.75));
        assert_eq!(progress(&a, 5.5), None);
    }
}
