//! Text effects: classes such as neon glow, glitch or highlighter that can be put on a whole
//! text element or on a selected part of its text (wrapped in a `<span>`).

use crate::html::escape_attr;

pub struct TextEffect {
    pub name: &'static str,
    /// "Cyberpunk" or "Retro"; matches the style preset groups.
    pub group: &'static str,
    pub class: &'static str,
    pub description: &'static str,
    /// The CSS the effect needs (added to the page on first use).
    pub css: &'static str,
    /// The effect reads the text from a `data-text` attribute (glitch layers).
    pub needs_data_text: bool,
}

pub const GROUPS: &[&str] = &["Cyberpunk", "Retro"];

pub const EFFECTS: &[TextEffect] = &[
    TextEffect {
        name: "Neon glow",
        group: "Cyberpunk",
        class: "cy-fx-glow",
        description: "Glowing text in the accent colour",
        css: ".cy-fx-glow {\n  color: var(--wc-accent, #00f0ff);\n  text-shadow: 0 0 4px var(--wc-accent, #00f0ff), 0 0 12px var(--wc-accent, #00f0ff), 0 0 24px var(--wc-accent, #00f0ff);\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Pink glow",
        group: "Cyberpunk",
        class: "cy-fx-glow2",
        description: "Glowing text in the second accent colour",
        css: ".cy-fx-glow2 {\n  color: var(--wc-accent2, #ff2bd6);\n  text-shadow: 0 0 4px var(--wc-accent2, #ff2bd6), 0 0 12px var(--wc-accent2, #ff2bd6), 0 0 24px var(--wc-accent2, #ff2bd6);\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Flicker",
        group: "Cyberpunk",
        class: "cy-fx-flicker",
        description: "A broken neon sign that flickers now and then",
        css: ".cy-fx-flicker {\n  animation: cy-fx-flicker 4s linear infinite;\n}\n@keyframes cy-fx-flicker {\n  0%, 18%, 22%, 25%, 53%, 57%, 100% { opacity: 1; }\n  20%, 24%, 55% { opacity: 0.25; }\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Glitch",
        group: "Cyberpunk",
        class: "cy-fx-glitch",
        description: "Sliced, shifting colour layers",
        css: ".cy-fx-glitch {\n  position: relative;\n  display: inline-block;\n  text-shadow: 1px 0 var(--wc-accent2, #ff2bd6), -1px 0 var(--wc-accent, #00f0ff);\n}\n.cy-fx-glitch::before, .cy-fx-glitch::after {\n  content: attr(data-text);\n  position: absolute;\n  top: 0;\n  left: 0;\n  width: 100%;\n  overflow: hidden;\n  background-color: var(--wc-bg, #07070d);\n}\n.cy-fx-glitch::before {\n  left: 2px;\n  text-shadow: -2px 0 var(--wc-accent2, #ff2bd6);\n  animation: cy-fx-glitch 2.2s infinite linear alternate-reverse;\n}\n.cy-fx-glitch::after {\n  left: -2px;\n  text-shadow: 2px 0 var(--wc-accent, #00f0ff);\n  animation: cy-fx-glitch 2.9s infinite linear alternate-reverse;\n}\n@keyframes cy-fx-glitch {\n  0% { clip-path: inset(10% 0 80% 0); }\n  25% { clip-path: inset(60% 0 20% 0); }\n  50% { clip-path: inset(35% 0 45% 0); }\n  75% { clip-path: inset(85% 0 5% 0); }\n  100% { clip-path: inset(5% 0 85% 0); }\n}",
        needs_data_text: true,
    },
    TextEffect {
        name: "Highlight",
        group: "Cyberpunk",
        class: "cy-fx-mark",
        description: "Dark text on a neon bar, like a highlighter",
        css: ".cy-fx-mark {\n  padding: 0 0.25em;\n  background-color: var(--wc-accent, #00f0ff);\n  color: var(--wc-bg, #07070d);\n  text-shadow: none;\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Pink highlight",
        group: "Cyberpunk",
        class: "cy-fx-mark2",
        description: "Dark text on a bar in the second accent colour",
        css: ".cy-fx-mark2 {\n  padding: 0 0.25em;\n  background-color: var(--wc-accent2, #ff2bd6);\n  color: var(--wc-bg, #07070d);\n  text-shadow: none;\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "RGB split",
        group: "Cyberpunk",
        class: "cy-fx-rgb",
        description: "Colour channels slightly out of line",
        css: ".cy-fx-rgb {\n  text-shadow: -2px 0 var(--wc-accent2, #ff2bd6), 2px 0 var(--wc-accent, #00f0ff);\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Redacted",
        group: "Cyberpunk",
        class: "cy-fx-redact",
        description: "Blacked out; shows the text on hover",
        css: ".cy-fx-redact {\n  padding: 0 0.15em;\n  background-color: var(--wc-fg, #d7e3ff);\n  color: transparent;\n  text-shadow: none;\n  transition: color 0.2s;\n}\n.cy-fx-redact:hover {\n  color: var(--wc-bg, #07070d);\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Outline",
        group: "Cyberpunk",
        class: "cy-fx-outline",
        description: "Hollow letters with a neon edge",
        css: ".cy-fx-outline {\n  color: transparent;\n  -webkit-text-stroke: 1px var(--wc-accent, #00f0ff);\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Terminal caret",
        group: "Cyberpunk",
        class: "cy-fx-caret",
        description: "A blinking block cursor after the text",
        css: ".cy-fx-caret::after {\n  content: \"\\2588\";\n  margin-left: 0.1em;\n  color: var(--wc-accent, #00f0ff);\n  animation: cy-fx-blink 1s steps(1) infinite;\n}\n@keyframes cy-fx-blink {\n  50% { opacity: 0; }\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Scan line",
        group: "Cyberpunk",
        class: "cy-fx-scan",
        description: "A light streak that runs under the text",
        css: ".cy-fx-scan {\n  background-image: linear-gradient(90deg, transparent, var(--wc-accent, #00f0ff), transparent);\n  background-repeat: no-repeat;\n  background-size: 40% 2px;\n  background-position: -40% 100%;\n  animation: cy-fx-scan 2.4s linear infinite;\n}\n@keyframes cy-fx-scan {\n  to { background-position: 140% 100%; }\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Pulse",
        group: "Cyberpunk",
        class: "cy-fx-pulse",
        description: "Glow that slowly breathes in and out",
        css: ".cy-fx-pulse {\n  color: var(--wc-accent, #00f0ff);\n  animation: cy-fx-pulse 2s ease-in-out infinite;\n}\n@keyframes cy-fx-pulse {\n  0%, 100% { text-shadow: 0 0 2px var(--wc-accent, #00f0ff); }\n  50% { text-shadow: 0 0 10px var(--wc-accent, #00f0ff), 0 0 28px var(--wc-accent, #00f0ff); }\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Rainbow",
        group: "Retro",
        class: "rt-fx-rainbow",
        description: "Animated rainbow letters",
        css: ".rt-fx-rainbow {\n  color: #ff00ff;\n  background-image: linear-gradient(90deg, #ff0000, #ff9900, #ffff00, #00ff00, #00ffff, #0066ff, #ff00ff, #ff0000);\n  background-size: 200% 100%;\n  -webkit-background-clip: text;\n  background-clip: text;\n  -webkit-text-fill-color: transparent;\n  animation: rt-fx-rainbow 3s linear infinite;\n}\n@keyframes rt-fx-rainbow {\n  to { background-position: 200% 0; }\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Blink",
        group: "Retro",
        class: "rt-fx-blink",
        description: "The classic blinking text",
        css: ".rt-fx-blink {\n  animation: rt-fx-blink 1s steps(1) infinite;\n}\n@keyframes rt-fx-blink {\n  50% { visibility: hidden; }\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Marker",
        group: "Retro",
        class: "rt-fx-marker",
        description: "Yellow highlighter",
        css: ".rt-fx-marker {\n  padding: 0 0.15em;\n  background-color: #ffff00;\n  color: #000000;\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Drop shadow",
        group: "Retro",
        class: "rt-fx-shadow",
        description: "A hard 3D drop shadow",
        css: ".rt-fx-shadow {\n  text-shadow: 2px 2px 0 #000000, 3px 3px 0 var(--wc-accent2, #ff00ff);\n}",
        needs_data_text: false,
    },
    TextEffect {
        name: "Wavy underline",
        group: "Retro",
        class: "rt-fx-wavy",
        description: "A wavy coloured underline",
        css: ".rt-fx-wavy {\n  text-decoration: underline wavy var(--wc-accent2, #ff00ff);\n  text-underline-offset: 3px;\n}",
        needs_data_text: false,
    },
];

pub fn find(class: &str) -> Option<&'static TextEffect> {
    EFFECTS.iter().find(|e| e.class == class)
}

/// The effects present in a class attribute.
pub fn effects_in(classes: &str) -> Vec<&'static TextEffect> {
    classes.split_whitespace().filter_map(find).collect()
}

/// Whether a class attribute holds nothing but effect classes.
pub fn only_effects(classes: &str) -> bool {
    classes.split_whitespace().all(|c| find(c).is_some())
}

/// Visible text of an HTML fragment (tags removed, common entities decoded).
pub fn plain_text(html: &str) -> String {
    let mut out = String::new();
    let mut in_tag = false;
    for c in html.chars() {
        match c {
            '<' => in_tag = true,
            '>' if in_tag => in_tag = false,
            _ if !in_tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&nbsp;", " ").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&#39;", "'").replace("&amp;", "&")
}

/// Moves `pos` out of a tag or entity it falls inside: to its start (`back`) or past its end.
fn snap(html: &str, pos: usize, back: bool) -> usize {
    let before = &html[..pos];
    let lt = before.rfind('<');
    let gt = before.rfind('>');
    if let Some(l) = lt {
        if gt.is_none_or(|g| g < l) {
            return if back { l } else { html[pos..].find('>').map(|i| pos + i + 1).unwrap_or(html.len()) };
        }
    }
    if let Some(a) = before.rfind('&') {
        let tail = &before[a..];
        if !tail.contains(';') && !tail.contains(char::is_whitespace) && tail.len() < 10 {
            if let Some(i) = html[pos..].find(';').filter(|i| *i < 10) {
                return if back { a } else { pos + i + 1 };
            }
        }
    }
    pos
}

struct Tag {
    start: usize,
    end: usize,
    name: String,
    close: bool,
}

fn tags(html: &str) -> Vec<Tag> {
    let mut out = Vec::new();
    let mut i = 0;
    while let Some(off) = html[i..].find('<') {
        let start = i + off;
        let Some(len) = html[start..].find('>') else { break };
        let end = start + len + 1;
        let body = &html[start + 1..end - 1];
        let close = body.starts_with('/');
        let name: String = body.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect::<String>().to_ascii_lowercase();
        if !name.is_empty() && !body.ends_with('/') && !crate::dom::is_void(&name) {
            out.push(Tag { start, end, name, close });
        }
        i = end;
    }
    out
}

/// Widens `s..e` until every tag opened inside is closed inside and vice versa.
fn balance(html: &str, mut s: usize, mut e: usize) -> (usize, usize) {
    let all = tags(html);
    for _ in 0..16 {
        let mut stack: Vec<&Tag> = Vec::new();
        let mut unmatched_close: Option<&Tag> = None;
        for t in all.iter().filter(|t| t.start >= s && t.end <= e) {
            if t.close {
                match stack.iter().rposition(|o| o.name == t.name) {
                    Some(p) => stack.truncate(p),
                    None => {
                        unmatched_close = unmatched_close.or(Some(t));
                    }
                }
            } else {
                stack.push(t);
            }
        }
        if let Some(c) = unmatched_close {
            // Find its opening tag before `s`.
            let mut depth = 0;
            let open = all.iter().rev().filter(|t| t.end <= s).find(|t| {
                if t.name != c.name {
                    return false;
                }
                if t.close {
                    depth += 1;
                    false
                } else if depth > 0 {
                    depth -= 1;
                    false
                } else {
                    true
                }
            });
            match open {
                Some(o) => s = o.start,
                None => break,
            }
            continue;
        }
        if let Some(o) = stack.first() {
            let mut depth = 0;
            let close = all.iter().filter(|t| t.start >= e).find(|t| {
                if t.name != o.name {
                    return false;
                }
                if !t.close {
                    depth += 1;
                    false
                } else if depth > 0 {
                    depth -= 1;
                    false
                } else {
                    true
                }
            });
            match close {
                Some(c) => e = c.end,
                None => break,
            }
            continue;
        }
        break;
    }
    (s, e)
}

/// Wraps the bytes `start..end` of an HTML fragment in `<span class="…">`. The range is widened
/// so it never cuts a tag or entity in half. Returns the new HTML and the range of the wrapped
/// text (inside the span), or `None` for an empty selection.
pub fn wrap_range(html: &str, start: usize, end: usize, fx: &TextEffect) -> Option<(String, std::ops::Range<usize>)> {
    let (mut s, mut e) = (start.min(end).min(html.len()), end.max(start).min(html.len()));
    while !html.is_char_boundary(s) {
        s -= 1;
    }
    while !html.is_char_boundary(e) {
        e += 1;
    }
    s = snap(html, s, true);
    e = snap(html, e, false);
    if s >= e {
        return None;
    }
    (s, e) = balance(html, s, e);
    let inner = &html[s..e];
    // Keep surrounding spaces outside the span.
    let lead = inner.len() - inner.trim_start().len();
    let trail = inner.len() - inner.trim_end().len();
    let (s, e) = (s + lead, e - trail);
    if s >= e {
        return None;
    }
    let inner = &html[s..e];
    let data = if fx.needs_data_text { format!(" data-text=\"{}\"", escape_attr(&plain_text(inner))) } else { String::new() };
    let open = format!("<span class=\"{}\"{data}>", fx.class);
    let out = format!("{}{open}{inner}</span>{}", &html[..s], &html[e..]);
    Some((out, s + open.len()..s + open.len() + inner.len()))
}

/// Converts a char index (as egui reports it) to a byte offset.
pub fn char_to_byte(s: &str, ci: usize) -> usize {
    s.char_indices().nth(ci).map(|(b, _)| b).unwrap_or(s.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wraps_selection_without_breaking_tags() {
        let glow = find("cy-fx-glow").unwrap();
        let html = "Hello <a href=\"x\">big</a> world";
        // "lo <a hr" — ends inside the tag: widened to the whole link.
        let (out, r) = wrap_range(html, 3, 14, glow).unwrap();
        assert_eq!(out, "Hel<span class=\"cy-fx-glow\">lo <a href=\"x\">big</a></span> world");
        assert_eq!(&out[r], "lo <a href=\"x\">big</a>");
        // "big</a> wo" — starts inside the link, ends outside: the link is included.
        let (out, _) = wrap_range(html, 18, 28, glow).unwrap();
        assert_eq!(out, "Hello <span class=\"cy-fx-glow\"><a href=\"x\">big</a> wo</span>rld");
        // Inside the link only: no widening.
        let (out, _) = wrap_range(html, 18, 21, glow).unwrap();
        assert_eq!(out, "Hello <a href=\"x\"><span class=\"cy-fx-glow\">big</span></a> world");
        // A plain word.
        let (out, _) = wrap_range("Hello world", 6, 11, glow).unwrap();
        assert_eq!(out, "Hello <span class=\"cy-fx-glow\">world</span>");
        // Spaces stay outside, entities are not cut.
        let (out, _) = wrap_range("a &amp; b", 1, 4, glow).unwrap();
        assert_eq!(out, "a <span class=\"cy-fx-glow\">&amp;</span> b");
        assert!(wrap_range("abc", 2, 2, glow).is_none());
        // Glitch copies the text into data-text.
        let glitch = find("cy-fx-glitch").unwrap();
        let (out, _) = wrap_range("say <b>\"hi\"</b>", 4, 15, glitch).unwrap();
        assert!(out.contains("data-text=\"&quot;hi&quot;\""), "{out}");
        assert_eq!(char_to_byte("héllo", 2), 3);
    }

    #[test]
    fn effect_css_parses() {
        for e in EFFECTS {
            let sheet = crate::css::parse_stylesheet(e.css);
            assert!(sheet.rules().iter().any(|(_, _, r)| r.selector.contains(e.class)), "{}", e.name);
            assert!(GROUPS.contains(&e.group));
        }
        assert!(only_effects("cy-fx-glow cy-fx-flicker"));
        assert!(!only_effects("cy-fx-glow title"));
    }
}
