//! A Tailwind CSS utility generator, so pages that use Tailwind (through its CDN script, which
//! the design canvas can't run) still render with their utility classes.
//!
//! It covers the common utilities of Tailwind's default theme (v3 naming, also used by v4):
//! spacing, sizing, flexbox, grid, typography, colours with `/opacity`, borders, radius,
//! shadows, gradients, positioning, responsive (`sm:` … `2xl:`, `max-md:`) and state variants
//! (`hover:` etc., which never match in the static canvas), `!important`, negative values and
//! arbitrary values (`w-[220px]`, `bg-[#0f172a]`, `[aspect-ratio:4/3]`).

use std::collections::BTreeSet;

use crate::dom::Document;
use crate::tailwind_colors::PALETTE;

/// Tailwind's preflight, trimmed to what the design canvas understands.
pub const PREFLIGHT: &str = r#"
*{box-sizing:border-box;border-width:0;border-style:solid;border-color:#e5e7eb}
html{line-height:1.5;font-family:ui-sans-serif,system-ui,sans-serif;-webkit-text-size-adjust:100%;tab-size:4}
body{margin:0;line-height:inherit}
hr{height:0;color:inherit;border-top-width:1px}
h1,h2,h3,h4,h5,h6{font-size:inherit;font-weight:inherit}
a{color:inherit;text-decoration:inherit}
b,strong{font-weight:bolder}
code,kbd,samp,pre{font-family:ui-monospace,monospace;font-size:1em}
small{font-size:80%}
table{text-indent:0;border-color:inherit;border-collapse:collapse}
button,input,optgroup,select,textarea{font-family:inherit;font-size:100%;font-weight:inherit;line-height:inherit;color:inherit;margin:0;padding:0}
button,select{text-transform:none}
button{background-color:transparent;background-image:none}
blockquote,dl,dd,h1,h2,h3,h4,h5,h6,hr,figure,p,pre{margin:0}
fieldset{margin:0;padding:0}
legend{padding:0}
ol,ul,menu{list-style:none;margin:0;padding:0}
textarea{resize:vertical}
input::placeholder,textarea::placeholder{color:#9ca3af}
button,[role=button]{cursor:pointer}
img,svg,video,canvas,audio,iframe,embed,object{display:block;vertical-align:middle}
img,video{max-width:100%;height:auto}
[hidden]{display:none}
"#;

const BREAKPOINTS: &[(&str, u32)] = &[("sm", 640), ("md", 768), ("lg", 1024), ("xl", 1280), ("2xl", 1536)];

/// Does the document load Tailwind (CDN script, browser build or a linked tailwind stylesheet)?
pub fn uses_tailwind(doc: &Document) -> bool {
    let check = |tag: &str, attr: &str| {
        doc.find_all(doc.root(), tag)
            .into_iter()
            .any(|n| doc.element(n).and_then(|e| e.attr(attr)).is_some_and(|v| v.to_ascii_lowercase().contains("tailwind")))
    };
    check("script", "src") || check("link", "href")
}

/// All class names used in the document.
pub fn document_classes(doc: &Document) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for n in doc.descendants(doc.root()) {
        if let Some(el) = doc.element(n) {
            out.extend(el.classes().map(str::to_string));
        }
    }
    out
}

/// Preflight plus a rule for every class that is a known utility.
pub fn generate<'a>(classes: impl IntoIterator<Item = &'a str>) -> String {
    let mut rules: Vec<(u32, u32, String, String)> = Vec::new();
    for class in classes {
        rules.extend(rules_for(class));
    }
    rules.sort_by(|a, b| (a.0, a.1, &a.2).cmp(&(b.0, b.1, &b.2)));
    let mut css = String::from(PREFLIGHT);
    for (_, _, media, rule) in rules {
        if media.is_empty() {
            css.push_str(&rule);
        } else {
            css.push_str(&format!("@media {media}{{{rule}}}"));
        }
        css.push('\n');
    }
    css
}

/// Every generated rule for one class: (media order, utility order, media query, css rule).
fn rules_for(class: &str) -> Vec<(u32, u32, String, String)> {
    let parts = split_variants(class);
    let (variants, base) = parts.split_at(parts.len() - 1);
    let mut base = base[0].as_str();
    let important = base.starts_with('!') || base.ends_with('!');
    base = base.trim_start_matches('!').trim_end_matches('!');
    let mut media_order = 0;
    let mut media = String::new();
    let mut pseudo = String::new();
    let mut group = String::new();
    for v in variants {
        if let Some(i) = BREAKPOINTS.iter().position(|(n, _)| n == v) {
            media = format!("(min-width: {}px)", BREAKPOINTS[i].1);
            media_order = 10 + i as u32;
        } else if let Some(i) = v.strip_prefix("max-").and_then(|n| BREAKPOINTS.iter().position(|(b, _)| *b == n)) {
            media = format!("(max-width: {}px)", BREAKPOINTS[i].1 as f32 - 0.02);
            media_order = 30 - i as u32;
        } else {
            match v.as_str() {
                "hover" | "focus" | "active" | "visited" | "focus-within" | "focus-visible" | "disabled" | "checked" | "required" => {
                    pseudo.push(':');
                    pseudo.push_str(v);
                }
                "first" => pseudo.push_str(":first-child"),
                "last" => pseudo.push_str(":last-child"),
                "odd" => pseudo.push_str(":nth-child(odd)"),
                "even" => pseudo.push_str(":nth-child(even)"),
                "placeholder" => pseudo.push_str("::placeholder"),
                "group-hover" => group = ".group:hover ".into(),
                "group-focus" => group = ".group:focus ".into(),
                "dark" => {
                    media = "(prefers-color-scheme: dark)".into();
                    media_order = 40;
                }
                "print" => {
                    media = "print".into();
                    media_order = 41;
                }
                "motion-safe" | "motion-reduce" | "ltr" | "rtl" => {}
                _ => return Vec::new(),
            }
        }
    }
    let selector = format!("{group}.{}{pseudo}", escape(class));
    if base == "container" {
        let mut out = vec![(media_order, 0, media.clone(), format!("{selector}{{width:100%}}"))];
        for (i, (_, w)) in BREAKPOINTS.iter().enumerate() {
            out.push((10 + i as u32, 0, format!("(min-width: {w}px)"), format!("{selector}{{max-width:{w}px}}")));
        }
        return out;
    }
    let Some((rank, decls)) = utility(base) else { return Vec::new() };
    if decls.is_empty() {
        return Vec::new();
    }
    let body: Vec<String> = decls
        .iter()
        .map(|(p, v)| if important { format!("{p}:{v} !important") } else { format!("{p}:{v}") })
        .collect();
    let mut out = vec![(media_order, rank, media, format!("{selector}{{{}}}", body.join(";")))];
    // space-x/space-y apply to the children.
    if base.starts_with("space-") || base.starts_with("-space-") {
        let child = format!("{selector} > * + *{{{}}}", body.join(";"));
        out[0].3 = child;
    }
    out
}

/// Splits `md:hover:bg-[url(a:b)]` into `["md", "hover", "bg-[url(a:b)]"]`.
fn split_variants(class: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut cur = String::new();
    for c in class.chars() {
        match c {
            '[' | '(' => depth += 1,
            ']' | ')' => depth -= 1,
            ':' if depth == 0 => {
                out.push(std::mem::take(&mut cur));
                continue;
            }
            _ => {}
        }
        cur.push(c);
    }
    out.push(cur);
    out
}

/// Escapes a class name for use in a selector.
pub fn escape(class: &str) -> String {
    let mut s = String::new();
    for c in class.chars() {
        if c.is_ascii_alphanumeric() || c == '-' || c == '_' || !c.is_ascii() {
            s.push(c);
        } else {
            s.push('\\');
            s.push(c);
        }
    }
    s
}

fn d(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(p, v)| (p.to_string(), v.to_string())).collect()
}

fn one(p: &str, v: impl Into<String>) -> Vec<(String, String)> {
    vec![(p.to_string(), v.into())]
}

/// `[..]` arbitrary value with underscores as spaces.
fn arbitrary(v: &str) -> Option<String> {
    v.strip_prefix('[').and_then(|x| x.strip_suffix(']')).map(|x| x.replace('_', " "))
}

fn num(v: &str) -> Option<f32> {
    v.parse::<f32>().ok().filter(|n| *n >= 0.0)
}

fn fmt(n: f32) -> String {
    let s = format!("{:.4}", n);
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

/// The spacing scale: `4` → 1rem, `px` → 1px, `1/2` → 50%, `full`, `auto`, arbitrary.
fn spacing(v: &str, neg: bool, fractions: bool) -> Option<String> {
    let sign = if neg { "-" } else { "" };
    let val = match v {
        "px" => "1px".to_string(),
        "0" => "0px".to_string(),
        "auto" if !neg => "auto".into(),
        "full" if fractions => "100%".into(),
        _ => {
            if let Some(a) = arbitrary(v) {
                a
            } else if let (true, Some((a, b))) = (fractions, v.split_once('/')) {
                let (a, b) = (num(a)?, num(b)?);
                if b == 0.0 {
                    return None;
                }
                format!("{}%", fmt(a / b * 100.0))
            } else {
                let n = num(v)?;
                if n * 4.0 != (n * 4.0).round() && n * 2.0 != (n * 2.0).round() {
                    return None;
                }
                format!("{}rem", fmt(n * 0.25))
            }
        }
    };
    Some(if neg && val != "auto" { format!("{sign}{val}") } else { val })
}

fn hex_to_rgb(h: &str) -> Option<(u8, u8, u8)> {
    let h = h.trim_start_matches('#');
    let p = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok();
    if h.len() == 6 {
        Some((p(0)?, p(2)?, p(4)?))
    } else if h.len() == 3 {
        let e = |i: usize| u8::from_str_radix(&h[i..i + 1].repeat(2), 16).ok();
        Some((e(0)?, e(1)?, e(2)?))
    } else {
        None
    }
}

/// A theme colour such as `blue-500`, `white`, `slate-900/50` or `[#123456]`.
pub fn color(v: &str) -> Option<String> {
    let (name, alpha) = match v.rsplit_once('/') {
        Some((n, a)) if !n.ends_with(']') || a.chars().all(|c| c.is_ascii_digit()) => {
            let a = if let Some(x) = arbitrary(a) { x.trim_end_matches('%').parse::<f32>().ok()? / if x.ends_with('%') { 100.0 } else { 1.0 } } else { a.parse::<f32>().ok()? / 100.0 };
            (n, Some(a))
        }
        _ => (v, None),
    };
    let hex = match name {
        "white" => "#ffffff".to_string(),
        "black" => "#000000".to_string(),
        "transparent" => return Some("transparent".into()),
        "current" => return Some("currentColor".into()),
        "inherit" => return Some("inherit".into()),
        _ => {
            if let Some(a) = arbitrary(name) {
                if alpha.is_none() {
                    return Some(a);
                }
                a
            } else {
                let (fam, shade) = name.rsplit_once('-')?;
                let (_, shades) = PALETTE.iter().find(|(f, _)| *f == fam)?;
                shades.iter().find(|(s, _)| *s == shade)?.1.to_string()
            }
        }
    };
    match alpha {
        None => Some(hex),
        Some(a) => {
            let (r, g, b) = hex_to_rgb(&hex)?;
            Some(format!("rgba({r}, {g}, {b}, {})", fmt(a.clamp(0.0, 1.0))))
        }
    }
}

fn looks_like_color(v: &str) -> bool {
    let a = arbitrary(v).unwrap_or_default();
    a.starts_with('#') || a.starts_with("rgb") || a.starts_with("hsl") || a.starts_with("color:")
}

const FONT_SIZES: &[(&str, &str, &str)] = &[
    ("xs", "0.75rem", "1rem"),
    ("sm", "0.875rem", "1.25rem"),
    ("base", "1rem", "1.5rem"),
    ("lg", "1.125rem", "1.75rem"),
    ("xl", "1.25rem", "1.75rem"),
    ("2xl", "1.5rem", "2rem"),
    ("3xl", "1.875rem", "2.25rem"),
    ("4xl", "2.25rem", "2.5rem"),
    ("5xl", "3rem", "1"),
    ("6xl", "3.75rem", "1"),
    ("7xl", "4.5rem", "1"),
    ("8xl", "6rem", "1"),
    ("9xl", "8rem", "1"),
];

const RADII: &[(&str, &str)] = &[
    ("none", "0px"),
    ("sm", "0.125rem"),
    ("", "0.25rem"),
    ("md", "0.375rem"),
    ("lg", "0.5rem"),
    ("xl", "0.75rem"),
    ("2xl", "1rem"),
    ("3xl", "1.5rem"),
    ("full", "9999px"),
];

const SHADOWS: &[(&str, &str)] = &[
    ("sm", "0 1px 2px 0 rgba(0, 0, 0, 0.05)"),
    ("", "0 1px 3px 0 rgba(0, 0, 0, 0.1), 0 1px 2px -1px rgba(0, 0, 0, 0.1)"),
    ("md", "0 4px 6px -1px rgba(0, 0, 0, 0.1), 0 2px 4px -2px rgba(0, 0, 0, 0.1)"),
    ("lg", "0 10px 15px -3px rgba(0, 0, 0, 0.1), 0 4px 6px -4px rgba(0, 0, 0, 0.1)"),
    ("xl", "0 20px 25px -5px rgba(0, 0, 0, 0.1), 0 8px 10px -6px rgba(0, 0, 0, 0.1)"),
    ("2xl", "0 25px 50px -12px rgba(0, 0, 0, 0.25)"),
    ("inner", "inset 0 2px 4px 0 rgba(0, 0, 0, 0.05)"),
    ("none", "none"),
];

const MAX_WIDTHS: &[(&str, &str)] = &[
    ("xs", "20rem"),
    ("sm", "24rem"),
    ("md", "28rem"),
    ("lg", "32rem"),
    ("xl", "36rem"),
    ("2xl", "42rem"),
    ("3xl", "48rem"),
    ("4xl", "56rem"),
    ("5xl", "64rem"),
    ("6xl", "72rem"),
    ("7xl", "80rem"),
    ("prose", "65ch"),
    ("none", "none"),
    ("screen-sm", "640px"),
    ("screen-md", "768px"),
    ("screen-lg", "1024px"),
    ("screen-xl", "1280px"),
    ("screen-2xl", "1536px"),
];

fn lookup<'a>(table: &'a [(&str, &str)], key: &str) -> Option<&'a str> {
    table.iter().find(|(k, _)| *k == key).map(|(_, v)| *v)
}

/// Box sides for padding/margin/inset-like prefixes; returns (rank, properties).
fn sides(prefix: &str, prop: &str) -> Option<(u32, Vec<String>)> {
    let p = |s: &str| format!("{prop}-{s}");
    Some(match prefix {
        "" => (0, vec![prop.to_string()]),
        "x" => (1, vec![p("left"), p("right")]),
        "y" => (1, vec![p("top"), p("bottom")]),
        "t" => (2, vec![p("top")]),
        "r" | "e" => (2, vec![p("right")]),
        "b" => (2, vec![p("bottom")]),
        "l" | "s" => (2, vec![p("left")]),
        _ => return None,
    })
}

/// The declarations of a utility (without variants): (ordering rank, declarations).
fn utility(class: &str) -> Option<(u32, Vec<(String, String)>)> {
    // Arbitrary property: [prop:value]
    if let Some(inner) = class.strip_prefix('[').and_then(|c| c.strip_suffix(']')) {
        let (p, v) = inner.split_once(':')?;
        return Some((50, one(p, v.replace('_', " "))));
    }
    let neg = class.starts_with('-');
    let c = class.trim_start_matches('-');
    let static_rule = |pairs: &[(&str, &str)]| Some((20, d(pairs)));
    // Fixed utilities.
    let fixed = match c {
        "block" | "inline-block" | "inline" | "flex" | "inline-flex" | "grid" | "inline-grid" | "table" | "table-row" | "table-cell" | "contents" | "flow-root" | "list-item" => {
            Some(one("display", c))
        }
        "hidden" => Some(one("display", "none")),
        "static" | "relative" | "absolute" | "fixed" | "sticky" => Some(one("position", c)),
        "visible" => Some(one("visibility", "visible")),
        "invisible" => Some(one("visibility", "hidden")),
        "flex-row" => Some(one("flex-direction", "row")),
        "flex-row-reverse" => Some(one("flex-direction", "row-reverse")),
        "flex-col" => Some(one("flex-direction", "column")),
        "flex-col-reverse" => Some(one("flex-direction", "column-reverse")),
        "flex-wrap" => Some(one("flex-wrap", "wrap")),
        "flex-wrap-reverse" => Some(one("flex-wrap", "wrap-reverse")),
        "flex-nowrap" => Some(one("flex-wrap", "nowrap")),
        "flex-1" => Some(one("flex", "1 1 0%")),
        "flex-auto" => Some(one("flex", "1 1 auto")),
        "flex-initial" => Some(one("flex", "0 1 auto")),
        "flex-none" => Some(one("flex", "none")),
        "grow" | "flex-grow" => Some(one("flex-grow", "1")),
        "grow-0" | "flex-grow-0" => Some(one("flex-grow", "0")),
        "shrink" | "flex-shrink" => Some(one("flex-shrink", "1")),
        "shrink-0" | "flex-shrink-0" => Some(one("flex-shrink", "0")),
        "order-first" => Some(one("order", "-9999")),
        "order-last" => Some(one("order", "9999")),
        "order-none" => Some(one("order", "0")),
        "italic" => Some(one("font-style", "italic")),
        "not-italic" => Some(one("font-style", "normal")),
        "uppercase" | "lowercase" | "capitalize" => Some(one("text-transform", c)),
        "normal-case" => Some(one("text-transform", "none")),
        "underline" => Some(one("text-decoration-line", "underline")),
        "overline" => Some(one("text-decoration-line", "overline")),
        "line-through" => Some(one("text-decoration-line", "line-through")),
        "no-underline" => Some(one("text-decoration-line", "none")),
        "truncate" => Some(d(&[("overflow", "hidden"), ("text-overflow", "ellipsis"), ("white-space", "nowrap")])),
        "text-ellipsis" => Some(one("text-overflow", "ellipsis")),
        "text-clip" => Some(one("text-overflow", "clip")),
        "break-words" => Some(one("overflow-wrap", "break-word")),
        "break-all" => Some(one("word-break", "break-all")),
        "antialiased" => Some(one("-webkit-font-smoothing", "antialiased")),
        "sr-only" => Some(d(&[
            ("position", "absolute"),
            ("width", "1px"),
            ("height", "1px"),
            ("padding", "0"),
            ("margin", "-1px"),
            ("overflow", "hidden"),
            ("white-space", "nowrap"),
            ("border-width", "0"),
        ])),
        "list-none" => Some(one("list-style-type", "none")),
        "list-disc" => Some(one("list-style-type", "disc")),
        "list-decimal" => Some(one("list-style-type", "decimal")),
        "list-inside" => Some(one("list-style-position", "inside")),
        "list-outside" => Some(one("list-style-position", "outside")),
        "box-border" => Some(one("box-sizing", "border-box")),
        "box-content" => Some(one("box-sizing", "content-box")),
        "float-left" | "float-right" | "float-none" => Some(one("float", &c[6..])),
        "clear-both" | "clear-left" | "clear-right" | "clear-none" => Some(one("clear", &c[6..])),
        "object-cover" | "object-contain" | "object-fill" | "object-none" | "object-scale-down" => Some(one("object-fit", &c[7..])),
        "object-center" | "object-top" | "object-bottom" => Some(one("object-position", &c[7..])),
        "bg-cover" | "bg-contain" | "bg-auto" => Some(one("background-size", &c[3..])),
        "bg-center" | "bg-top" | "bg-bottom" | "bg-left" | "bg-right" => Some(one("background-position", &c[3..])),
        "bg-no-repeat" | "bg-repeat" | "bg-repeat-x" | "bg-repeat-y" => Some(one("background-repeat", &c[3..])),
        "bg-fixed" | "bg-local" | "bg-scroll" => Some(one("background-attachment", &c[3..])),
        "border-solid" | "border-dashed" | "border-dotted" | "border-double" | "border-none" | "border-hidden" => Some(one("border-style", &c[7..])),
        "border-collapse" | "border-separate" => Some(one("border-collapse", &c[7..])),
        "whitespace-normal" | "whitespace-nowrap" | "whitespace-pre" | "whitespace-pre-line" | "whitespace-pre-wrap" => Some(one("white-space", &c[11..])),
        "cursor-pointer" | "cursor-default" | "cursor-not-allowed" | "cursor-text" | "cursor-move" => Some(one("cursor", &c[7..])),
        "select-none" | "select-text" | "select-all" | "select-auto" => Some(one("user-select", &c[7..])),
        "pointer-events-none" | "pointer-events-auto" => Some(one("pointer-events", &c[15..])),
        "outline-none" => Some(d(&[("outline", "2px solid transparent"), ("outline-offset", "2px")])),
        "appearance-none" => Some(one("appearance", "none")),
        "resize" => Some(one("resize", "both")),
        "resize-none" | "resize-y" | "resize-x" => Some(one("resize", if c == "resize-none" { "none" } else if c == "resize-y" { "vertical" } else { "horizontal" })),
        "transition" | "transition-all" | "transition-colors" | "transition-opacity" | "transition-shadow" | "transition-transform" => {
            Some(d(&[("transition-duration", "150ms"), ("transition-timing-function", "cubic-bezier(0.4, 0, 0.2, 1)")]))
        }
        "aspect-square" => Some(one("aspect-ratio", "1 / 1")),
        "aspect-video" => Some(one("aspect-ratio", "16 / 9")),
        "aspect-auto" => Some(one("aspect-ratio", "auto")),
        "align-baseline" | "align-top" | "align-middle" | "align-bottom" | "align-text-top" | "align-text-bottom" => Some(one("vertical-align", &c[6..])),
        "isolate" => Some(one("isolation", "isolate")),
        _ => None,
    };
    if let Some(f) = fixed {
        return static_rule(&f.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect::<Vec<_>>());
    }
    // overflow
    for (pre, prop) in [("overflow-x-", "overflow-x"), ("overflow-y-", "overflow-y"), ("overflow-", "overflow")] {
        if let Some(v) = c.strip_prefix(pre) {
            if matches!(v, "auto" | "hidden" | "visible" | "scroll" | "clip") {
                return Some((if prop == "overflow" { 20 } else { 21 }, one(prop, v)));
            }
        }
    }
    // Alignment.
    let align = |v: &str| -> Option<&'static str> {
        Some(match v {
            "start" => "flex-start",
            "end" => "flex-end",
            "center" => "center",
            "between" => "space-between",
            "around" => "space-around",
            "evenly" => "space-evenly",
            "stretch" => "stretch",
            "baseline" => "baseline",
            "normal" => "normal",
            "auto" => "auto",
            _ => return None,
        })
    };
    for (pre, prop) in [
        ("justify-items-", "justify-items"),
        ("justify-self-", "justify-self"),
        ("justify-", "justify-content"),
        ("items-", "align-items"),
        ("content-", "align-content"),
        ("self-", "align-self"),
        ("place-items-", "place-items"),
        ("place-content-", "place-content"),
        ("place-self-", "place-self"),
    ] {
        if let Some(v) = c.strip_prefix(pre) {
            if let Some(a) = align(v) {
                let a = if pre.starts_with("place") || pre.starts_with("justify-items") || pre.starts_with("justify-self") { v } else { a };
                return Some((20, one(prop, if a == "start" || a == "end" { a } else { a })));
            }
        }
    }
    // Text alignment, size, colour.
    if let Some(v) = c.strip_prefix("text-") {
        if matches!(v, "left" | "center" | "right" | "justify" | "start" | "end") {
            return Some((20, one("text-align", v)));
        }
        if let Some((_, fs, lh)) = FONT_SIZES.iter().find(|(k, _, _)| *k == v) {
            return Some((22, d(&[("font-size", fs), ("line-height", lh)])));
        }
        if let Some(a) = arbitrary(v) {
            return Some(if looks_like_color(v) { (23, one("color", a)) } else { (22, one("font-size", a)) });
        }
        return color(v).map(|col| (23, one("color", col)));
    }
    if let Some(v) = c.strip_prefix("font-") {
        let w = match v {
            "thin" => "100",
            "extralight" => "200",
            "light" => "300",
            "normal" => "400",
            "medium" => "500",
            "semibold" => "600",
            "bold" => "700",
            "extrabold" => "800",
            "black" => "900",
            "sans" => return Some((20, one("font-family", "ui-sans-serif, system-ui, sans-serif"))),
            "serif" => return Some((20, one("font-family", "ui-serif, Georgia, Cambria, \"Times New Roman\", Times, serif"))),
            "mono" => return Some((20, one("font-family", "ui-monospace, SFMono-Regular, Menlo, Monaco, Consolas, monospace"))),
            _ => {
                let a = arbitrary(v)?;
                return Some((20, if a.chars().all(|ch| ch.is_ascii_digit()) { one("font-weight", a) } else { one("font-family", a) }));
            }
        };
        return Some((21, one("font-weight", w)));
    }
    if let Some(v) = c.strip_prefix("leading-") {
        let lh = match v {
            "none" => "1".to_string(),
            "tight" => "1.25".into(),
            "snug" => "1.375".into(),
            "normal" => "1.5".into(),
            "relaxed" => "1.625".into(),
            "loose" => "2".into(),
            _ => arbitrary(v).or_else(|| num(v).map(|n| format!("{}rem", fmt(n * 0.25))))?,
        };
        return Some((24, one("line-height", lh)));
    }
    if let Some(v) = c.strip_prefix("tracking-") {
        let t = match v {
            "tighter" => "-0.05em".to_string(),
            "tight" => "-0.025em".into(),
            "normal" => "0em".into(),
            "wide" => "0.025em".into(),
            "wider" => "0.05em".into(),
            "widest" => "0.1em".into(),
            _ => arbitrary(v)?,
        };
        return Some((20, one("letter-spacing", t)));
    }
    // Backgrounds and gradients.
    if let Some(dir) = c.strip_prefix("bg-gradient-to-") {
        let to = match dir {
            "t" => "to top",
            "tr" => "to top right",
            "r" => "to right",
            "br" => "to bottom right",
            "b" => "to bottom",
            "bl" => "to bottom left",
            "l" => "to left",
            "tl" => "to top left",
            _ => return None,
        };
        return Some((20, one("background-image", format!("linear-gradient({to}, var(--tw-gradient-stops))"))));
    }
    if c == "bg-none" {
        return Some((20, one("background-image", "none")));
    }
    if let Some(v) = c.strip_prefix("bg-") {
        if let Some(a) = arbitrary(v) {
            if a.starts_with("url(") || a.contains("gradient(") {
                return Some((20, one("background-image", a)));
            }
        }
        return color(v).map(|col| (21, one("background-color", col)));
    }
    if let Some(v) = c.strip_prefix("from-") {
        let col = color(v)?;
        let transparent = transparent_of(&col);
        return Some((30, d(&[("--tw-gradient-from", &col), ("--tw-gradient-to", &transparent), ("--tw-gradient-stops", "var(--tw-gradient-from), var(--tw-gradient-to)")])));
    }
    if let Some(v) = c.strip_prefix("via-") {
        let col = color(v)?;
        let transparent = transparent_of(&col);
        return Some((
            31,
            d(&[("--tw-gradient-to", &transparent), ("--tw-gradient-stops", &format!("var(--tw-gradient-from), {col}, var(--tw-gradient-to)"))]),
        ));
    }
    if let Some(v) = c.strip_prefix("to-") {
        return color(v).map(|col| (32, one("--tw-gradient-to", col)));
    }
    // Borders.
    if c == "border" {
        return Some((40, one("border-width", "1px")));
    }
    if let Some(rest) = c.strip_prefix("border-") {
        let (side, val) = match rest.split_once('-') {
            Some((s, v)) if matches!(s, "x" | "y" | "t" | "r" | "b" | "l" | "s" | "e") => (s, Some(v)),
            _ if matches!(rest, "x" | "y" | "t" | "r" | "b" | "l" | "s" | "e") => (rest, None),
            _ => ("", Some(rest)),
        };
        let (rank, props) = sides(side, "border")?;
        let width = match val {
            None => Some("1px".to_string()),
            Some(v) if v.chars().all(|ch| ch.is_ascii_digit()) => Some(format!("{v}px")),
            Some(v) if arbitrary(v).is_some() && !looks_like_color(v) => arbitrary(v),
            _ => None,
        };
        if let Some(w) = width {
            return Some((40 + rank, props.iter().map(|p| (format!("{p}-width"), w.clone())).collect()));
        }
        let col = color(val?)?;
        return Some((45 + rank, props.iter().map(|p| (format!("{p}-color"), col.clone())).collect()));
    }
    // Radius.
    if c == "rounded" || c.starts_with("rounded-") {
        let rest = c.strip_prefix("rounded").unwrap().trim_start_matches('-');
        let (corner, size) = match rest.split_once('-') {
            Some((s, v)) if matches!(s, "t" | "r" | "b" | "l" | "tl" | "tr" | "br" | "bl" | "s" | "e") => (s, v),
            _ if matches!(rest, "t" | "r" | "b" | "l" | "tl" | "tr" | "br" | "bl" | "s" | "e") => (rest, ""),
            _ => ("", rest),
        };
        let v = lookup(RADII, size).map(str::to_string).or_else(|| arbitrary(size))?;
        let corners: &[&str] = match corner {
            "" => &["border-radius"],
            "t" => &["border-top-left-radius", "border-top-right-radius"],
            "r" | "e" => &["border-top-right-radius", "border-bottom-right-radius"],
            "b" => &["border-bottom-right-radius", "border-bottom-left-radius"],
            "l" | "s" => &["border-top-left-radius", "border-bottom-left-radius"],
            "tl" => &["border-top-left-radius"],
            "tr" => &["border-top-right-radius"],
            "br" => &["border-bottom-right-radius"],
            "bl" => &["border-bottom-left-radius"],
            _ => return None,
        };
        let rank = if corner.is_empty() { 50 } else { 51 };
        return Some((rank, corners.iter().map(|p| (p.to_string(), v.clone())).collect()));
    }
    // Shadows, rings, opacity, z-index.
    if c == "shadow" || c.starts_with("shadow-") {
        let size = c.strip_prefix("shadow").unwrap().trim_start_matches('-');
        if let Some(v) = lookup(SHADOWS, size) {
            return Some((60, one("box-shadow", v)));
        }
        return arbitrary(size).map(|a| (60, one("box-shadow", a)));
    }
    if c == "ring" || c.starts_with("ring-") {
        let rest = c.strip_prefix("ring").unwrap().trim_start_matches('-');
        let width = match rest {
            "" => Some("3px".to_string()),
            v if v.chars().all(|ch| ch.is_ascii_digit()) => Some(format!("{v}px")),
            _ => None,
        };
        if let Some(w) = width {
            return Some((61, one("box-shadow", format!("0 0 0 {w} var(--tw-ring-color, rgba(59, 130, 246, 0.5))"))));
        }
        if rest == "inset" || rest.starts_with("offset") {
            return None;
        }
        return color(rest).map(|col| (62, one("--tw-ring-color", col)));
    }
    if let Some(v) = c.strip_prefix("opacity-") {
        let o = arbitrary(v).or_else(|| num(v).map(|n| fmt(n / 100.0)))?;
        return Some((60, one("opacity", o)));
    }
    if let Some(v) = c.strip_prefix("z-") {
        let z = if v == "auto" { "auto".to_string() } else { arbitrary(v).or_else(|| v.parse::<i32>().ok().map(|n| format!("{}{n}", if neg { "-" } else { "" })))? };
        return Some((20, one("z-index", z)));
    }
    if let Some(v) = c.strip_prefix("order-") {
        return v.parse::<i32>().ok().map(|n| (20, one("order", format!("{}{n}", if neg { "-" } else { "" }))));
    }
    // Grid.
    if let Some(v) = c.strip_prefix("grid-cols-") {
        let t = if v == "none" { "none".to_string() } else if let Some(a) = arbitrary(v) { a } else { format!("repeat({}, minmax(0, 1fr))", v.parse::<u32>().ok()?) };
        return Some((20, one("grid-template-columns", t)));
    }
    if let Some(v) = c.strip_prefix("grid-rows-") {
        let t = if v == "none" { "none".to_string() } else if let Some(a) = arbitrary(v) { a } else { format!("repeat({}, minmax(0, 1fr))", v.parse::<u32>().ok()?) };
        return Some((20, one("grid-template-rows", t)));
    }
    if let Some(v) = c.strip_prefix("col-span-") {
        let s = if v == "full" { "1 / -1".to_string() } else { format!("span {n} / span {n}", n = v.parse::<u32>().ok()?) };
        return Some((21, one("grid-column", s)));
    }
    if let Some(v) = c.strip_prefix("row-span-") {
        let s = if v == "full" { "1 / -1".to_string() } else { format!("span {n} / span {n}", n = v.parse::<u32>().ok()?) };
        return Some((21, one("grid-row", s)));
    }
    if let Some(v) = c.strip_prefix("basis-") {
        return spacing(v, false, true).map(|s| (20, one("flex-basis", s)));
    }
    // Gap and space-between.
    for (pre, props, rank) in [("gap-x-", &["column-gap"][..], 21), ("gap-y-", &["row-gap"][..], 21), ("gap-", &["gap"][..], 20)] {
        if let Some(v) = c.strip_prefix(pre) {
            let s = spacing(v, false, false)?;
            return Some((rank, props.iter().map(|p| (p.to_string(), s.clone())).collect()));
        }
    }
    if let Some(v) = c.strip_prefix("space-x-") {
        return spacing(v, neg, false).map(|s| (20, one("margin-left", s)));
    }
    if let Some(v) = c.strip_prefix("space-y-") {
        return spacing(v, neg, false).map(|s| (20, one("margin-top", s)));
    }
    // Padding / margin.
    for (letter, prop) in [('p', "padding"), ('m', "margin")] {
        if let Some(rest) = c.strip_prefix(letter) {
            let (side, v) = match rest.split_once('-') {
                Some((s, v)) => (s, v),
                None => continue,
            };
            if prop == "padding" && neg {
                continue;
            }
            let (rank, props) = match sides(side, prop) {
                Some(x) => x,
                None => continue,
            };
            let s = spacing(v, neg, false)?;
            return Some((100 + rank, props.into_iter().map(|p| (p, s.clone())).collect()));
        }
    }
    // Inset.
    for (pre, props, rank) in [
        ("inset-x-", &["left", "right"][..], 1),
        ("inset-y-", &["top", "bottom"][..], 1),
        ("inset-", &["top", "right", "bottom", "left"][..], 0),
        ("top-", &["top"][..], 2),
        ("right-", &["right"][..], 2),
        ("bottom-", &["bottom"][..], 2),
        ("left-", &["left"][..], 2),
        ("start-", &["left"][..], 2),
        ("end-", &["right"][..], 2),
    ] {
        if let Some(v) = c.strip_prefix(pre) {
            let s = spacing(v, neg, true)?;
            return Some((110 + rank, props.iter().map(|p| (p.to_string(), s.clone())).collect()));
        }
    }
    // Sizing.
    let size_value = |v: &str, axis_w: bool| -> Option<String> {
        Some(match v {
            "screen" => if axis_w { "100vw" } else { "100vh" }.to_string(),
            "svh" | "dvh" | "lvh" => format!("100{v}"),
            "min" => "min-content".into(),
            "max" => "max-content".into(),
            "fit" => "fit-content".into(),
            _ => spacing(v, false, true)?,
        })
    };
    if let Some(v) = c.strip_prefix("size-") {
        let s = size_value(v, true)?;
        return Some((120, d(&[("width", &s), ("height", &s)])));
    }
    if let Some(v) = c.strip_prefix("max-w-") {
        let s = lookup(MAX_WIDTHS, v).map(str::to_string).or_else(|| size_value(v, true))?;
        return Some((122, one("max-width", s)));
    }
    if let Some(v) = c.strip_prefix("min-w-") {
        return size_value(v, true).map(|s| (122, one("min-width", s)));
    }
    if let Some(v) = c.strip_prefix("max-h-") {
        return size_value(v, false).map(|s| (122, one("max-height", s)));
    }
    if let Some(v) = c.strip_prefix("min-h-") {
        return size_value(v, false).map(|s| (122, one("min-height", s)));
    }
    if let Some(v) = c.strip_prefix("w-") {
        return size_value(v, true).map(|s| (121, one("width", s)));
    }
    if let Some(v) = c.strip_prefix("h-") {
        return size_value(v, false).map(|s| (121, one("height", s)));
    }
    if let Some(v) = c.strip_prefix("columns-") {
        return v.parse::<u32>().ok().map(|n| (20, one("columns", n.to_string())));
    }
    if let Some(v) = c.strip_prefix("line-clamp-") {
        return v.parse::<u32>().ok().map(|n| (20, d(&[("overflow", "hidden"), ("-webkit-line-clamp", &n.to_string())])));
    }
    None
}

/// The same colour, fully transparent (for gradient ends).
fn transparent_of(col: &str) -> String {
    if let Some((r, g, b)) = hex_to_rgb(col) {
        return format!("rgba({r}, {g}, {b}, 0)");
    }
    if let Some(inner) = col.strip_prefix("rgba(").and_then(|x| x.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 4 {
            return format!("rgba({}, {}, {}, 0)", parts[0], parts[1], parts[2]);
        }
    }
    "rgba(255, 255, 255, 0)".into()
}

/// Every utility name WebCraft knows, for autocompletion in the class editor.
pub fn suggestions(prefix: &str, limit: usize) -> Vec<String> {
    let prefix = prefix.trim();
    let (variant, base) = match prefix.rsplit_once(':') {
        Some((v, b)) => (format!("{v}:"), b),
        None => (String::new(), prefix),
    };
    let mut out = Vec::new();
    for name in catalogue() {
        if name.starts_with(base) {
            out.push(format!("{variant}{name}"));
            if out.len() >= limit {
                break;
            }
        }
    }
    out
}

fn catalogue() -> &'static [String] {
    static CAT: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    CAT.get_or_init(|| {
        let mut v: Vec<String> = [
            "container", "block", "inline-block", "inline", "flex", "inline-flex", "grid", "hidden", "relative", "absolute", "fixed", "sticky",
            "flex-row", "flex-col", "flex-wrap", "flex-1", "flex-none", "grow", "shrink-0", "items-start", "items-center", "items-end",
            "items-stretch", "justify-start", "justify-center", "justify-end", "justify-between", "justify-around", "justify-evenly",
            "self-start", "self-center", "self-end", "uppercase", "lowercase", "capitalize", "italic", "underline", "no-underline",
            "truncate", "text-left", "text-center", "text-right", "font-sans", "font-serif", "font-mono", "list-disc", "list-decimal",
            "list-none", "overflow-hidden", "overflow-auto", "border", "rounded", "shadow", "mx-auto", "w-full", "h-full", "min-h-screen",
            "w-screen", "h-screen", "bg-gradient-to-r", "bg-gradient-to-b", "bg-gradient-to-br", "object-cover", "aspect-video", "sr-only",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        for (k, _, _) in FONT_SIZES {
            v.push(format!("text-{k}"));
        }
        for w in ["thin", "light", "normal", "medium", "semibold", "bold", "extrabold", "black"] {
            v.push(format!("font-{w}"));
        }
        for (k, _) in RADII {
            if !k.is_empty() {
                v.push(format!("rounded-{k}"));
            }
        }
        for (k, _) in SHADOWS {
            if !k.is_empty() {
                v.push(format!("shadow-{k}"));
            }
        }
        for (k, _) in MAX_WIDTHS {
            v.push(format!("max-w-{k}"));
        }
        for n in ["0", "1", "2", "3", "4", "5", "6", "8", "10", "12", "16", "20", "24", "32"] {
            for p in ["p", "px", "py", "pt", "pb", "m", "mx", "my", "mt", "mb", "gap", "space-x", "space-y", "w", "h"] {
                v.push(format!("{p}-{n}"));
            }
        }
        for n in 1..=12 {
            v.push(format!("grid-cols-{n}"));
            v.push(format!("col-span-{n}"));
        }
        for (fam, shades) in PALETTE {
            for (s, _) in shades.iter() {
                for p in ["text", "bg", "border", "from", "via", "to"] {
                    v.push(format!("{p}-{fam}-{s}"));
                }
            }
        }
        for p in ["text", "bg", "border"] {
            v.push(format!("{p}-white"));
            v.push(format!("{p}-black"));
            v.push(format!("{p}-transparent"));
        }
        v.sort();
        v.dedup();
        v
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::css;

    fn decls(class: &str) -> String {
        rules_for(class).into_iter().map(|r| if r.2.is_empty() { r.3 } else { format!("@media {}{{{}}}", r.2, r.3) }).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn spacing_and_sizes() {
        assert_eq!(decls("p-4"), ".p-4{padding:1rem}");
        assert_eq!(decls("px-2.5"), ".px-2\\.5{padding-left:0.625rem;padding-right:0.625rem}");
        assert_eq!(decls("-mt-8"), ".-mt-8{margin-top:-2rem}");
        assert_eq!(decls("mx-auto"), ".mx-auto{margin-left:auto;margin-right:auto}");
        assert_eq!(decls("w-1/2"), ".w-1\\/2{width:50%}");
        assert_eq!(decls("w-[220px]"), ".w-\\[220px\\]{width:220px}");
        assert_eq!(decls("max-w-3xl"), ".max-w-3xl{max-width:48rem}");
        assert!(decls("p-weird").is_empty());
    }

    #[test]
    fn colours_and_variants() {
        assert_eq!(decls("bg-blue-500"), ".bg-blue-500{background-color:#3b82f6}");
        assert_eq!(decls("text-slate-900/50"), ".text-slate-900\\/50{color:rgba(15, 23, 42, 0.5)}");
        assert_eq!(decls("md:flex"), "@media (min-width: 768px){.md\\:flex{display:flex}}");
        assert_eq!(decls("hover:underline"), ".hover\\:underline:hover{text-decoration-line:underline}");
        assert_eq!(decls("!font-bold"), ".\\!font-bold{font-weight:700 !important}");
        assert_eq!(decls("text-2xl"), ".text-2xl{font-size:1.5rem;line-height:2rem}");
        assert_eq!(decls("border-gray-200"), ".border-gray-200{border-color:#e5e7eb}");
        assert_eq!(decls("border-b-2"), ".border-b-2{border-bottom-width:2px}");
        assert_eq!(decls("rounded-t-lg"), ".rounded-t-lg{border-top-left-radius:0.5rem;border-top-right-radius:0.5rem}");
        assert_eq!(decls("grid-cols-3"), ".grid-cols-3{grid-template-columns:repeat(3, minmax(0, 1fr))}");
        assert_eq!(decls("space-y-4"), ".space-y-4 > * + *{margin-top:1rem}");
        assert_eq!(decls("[aspect-ratio:4/3]"), ".\\[aspect-ratio\\:4\\/3\\]{aspect-ratio:4/3}");
    }

    #[test]
    fn generated_css_parses_and_selectors_match() {
        let doc = crate::html::parse_document(r#"<html><head><script src="https://cdn.tailwindcss.com"></script></head>
            <body><div class="md:flex w-1/2 p-4 bg-blue-500"><p class="text-white">x</p></div></body></html>"#);
        assert!(uses_tailwind(&doc));
        let classes = document_classes(&doc);
        let css_text = generate(classes.iter().map(String::as_str));
        let sheet = css::parse_stylesheet(&css_text);
        let div = doc.find_first(doc.root(), "div").unwrap();
        let matching: Vec<String> = sheet
            .rules()
            .into_iter()
            .filter(|(_, _, r)| css::match_list(&doc, div, &css::parse_selector_list(&r.selector)).is_some())
            .map(|(_, _, r)| r.selector.clone())
            .collect();
        for want in [".w-1\\/2", ".p-4", ".bg-blue-500", ".md\\:flex"] {
            assert!(matching.iter().any(|m| m == want), "{want} should match the div: {matching:?}");
        }
    }

    #[test]
    fn utilities_sort_after_shorthands() {
        let css = generate(["px-2", "p-4"]);
        assert!(css.find(".p-4").unwrap() < css.find(".px-2").unwrap());
    }

    #[test]
    fn suggest() {
        let s = suggestions("md:bg-blue-5", 5);
        assert!(s.contains(&"md:bg-blue-500".to_string()), "{s:?}");
    }
}
