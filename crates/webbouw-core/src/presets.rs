//! Style presets (whole-site looks such as cyberpunk or retro web) and the 88×31 button wall.
//!
//! Every preset writes the same set of CSS custom properties (`--wc-bg`, `--wc-fg`,
//! `--wc-accent`, …) plus base element styles. The Cyberpunk and Retro library blocks read
//! those variables, so switching presets restyles them too.

use std::collections::HashSet;

use crate::css::{self, Item, Rule, Stylesheet};
use crate::dom::{Document, NodeId};

pub struct Preset {
    pub name: &'static str,
    pub group: &'static str,
    pub description: &'static str,
    /// The `:root { --wc-… }` variables.
    pub vars: &'static str,
    /// Base element styles shared by the group.
    pub base: &'static str,
    /// Extra rules for this preset only.
    pub extra: &'static str,
    /// Web fonts (Google Fonts `family=` values); the page falls back to local fonts offline.
    pub fonts: &'static [&'static str],
}

pub const GROUPS: &[&str] = &["Cyberpunk", "Retro"];

/// Id of the `<link>` that loads a preset's web fonts.
pub const FONTS_LINK_ID: &str = "wc-preset-fonts";

const CYBER_BASE: &str = wc_cyber_base!();

const RETRO_BASE: &str = wc_retro_base!();

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "Neon Night",
        group: "Cyberpunk",
        description: "Near-black with cyan and magenta neon, scanlines and a grid",
        vars: wc_neon_night_vars!(),
        base: CYBER_BASE,
        extra: "",
        fonts: &["Orbitron:wght@500;800", "Share+Tech+Mono"],
    },
    Preset {
        name: "Toxic Terminal",
        group: "Cyberpunk",
        description: "Green phosphor terminal with a warning-yellow accent",
        vars: r#":root {
  --wc-bg: #050a05;
  --wc-fg: #b6ffb6;
  --wc-muted: #5f8f5f;
  --wc-panel: #0a140a;
  --wc-line: rgba(57, 255, 20, 0.06);
  --wc-accent: #39ff14;
  --wc-accent2: #ffe600;
  --wc-font: "VT323", "Courier New", monospace;
  --wc-display: "VT323", "Courier New", monospace;
  --wc-scanlines: 0.18;
  --wc-vignette: 0.65;
}"#,
        base: CYBER_BASE,
        extra: "body {\n  font-size: 20px;\n}",
        fonts: &["VT323"],
    },
    Preset {
        name: "Blade Amber",
        group: "Cyberpunk",
        description: "Smoky dark brown with amber and red signage glow",
        vars: r#":root {
  --wc-bg: #0d0806;
  --wc-fg: #ffd9b3;
  --wc-muted: #a07a5a;
  --wc-panel: #1a0f0a;
  --wc-line: rgba(255, 138, 0, 0.06);
  --wc-accent: #ff8a00;
  --wc-accent2: #ff2a4f;
  --wc-font: "Share Tech Mono", "Courier New", monospace;
  --wc-display: "Orbitron", "Share Tech Mono", monospace;
  --wc-scanlines: 0.18;
  --wc-vignette: 0.65;
}"#,
        base: CYBER_BASE,
        extra: "",
        fonts: &["Orbitron:wght@500;800", "Share+Tech+Mono"],
    },
    Preset {
        name: "Homestead '98",
        group: "Retro",
        description: "Late-90s home page: dark blue, lime links, magenta headings",
        vars: wc_homestead_vars!(),
        base: RETRO_BASE,
        extra: "",
        fonts: &["Comic+Neue:wght@700"],
    },
    Preset {
        name: "Desktop 95",
        group: "Retro",
        description: "Teal desktop with grey bevelled panels",
        vars: r#":root {
  --wc-bg: #008080;
  --wc-fg: #000000;
  --wc-muted: #404040;
  --wc-panel: #c0c0c0;
  --wc-line: #808080;
  --wc-accent: #000080;
  --wc-accent2: #800080;
  --wc-link: #0000ee;
  --wc-visited: #551a8b;
  --wc-hi: #ffffff;
  --wc-lo: #808080;
  --wc-font: Tahoma, "MS Sans Serif", Arial, sans-serif;
  --wc-display: Tahoma, "MS Sans Serif", Arial, sans-serif;
}"#,
        base: RETRO_BASE,
        extra: "body {\n  font-size: 13px;\n}\nh1 {\n  color: #ffffff;\n}",
        fonts: &[],
    },
    Preset {
        name: "Plain Paper '96",
        group: "Retro",
        description: "Default-browser grey, blue and purple links, Times",
        vars: r#":root {
  --wc-bg: #c0c0c0;
  --wc-fg: #000000;
  --wc-muted: #404040;
  --wc-panel: #d4d0c8;
  --wc-line: #808080;
  --wc-accent: #000000;
  --wc-accent2: #800000;
  --wc-link: #0000ee;
  --wc-visited: #551a8b;
  --wc-hi: #ffffff;
  --wc-lo: #808080;
  --wc-font: "Times New Roman", Times, serif;
  --wc-display: "Times New Roman", Times, serif;
}"#,
        base: RETRO_BASE,
        extra: "",
        fonts: &[],
    },
    Preset {
        name: "Arcade Pixel",
        group: "Retro",
        description: "Black screen, pixel font, bright arcade colours",
        vars: r#":root {
  --wc-bg: #000000;
  --wc-fg: #f0f0f0;
  --wc-muted: #8888aa;
  --wc-panel: #1a1a2e;
  --wc-line: #333355;
  --wc-accent: #ffcc00;
  --wc-accent2: #ff3366;
  --wc-link: #33ccff;
  --wc-visited: #cc66ff;
  --wc-hi: #5555aa;
  --wc-lo: #000000;
  --wc-font: "VT323", "Courier New", monospace;
  --wc-display: "Press Start 2P", "Courier New", monospace;
}"#,
        base: RETRO_BASE,
        extra: "body {\n  font-size: 20px;\n}\nh1, h2, h3 {\n  line-height: 1.5;\n}",
        fonts: &["Press+Start+2P", "VT323"],
    },
];

pub fn find(name: &str) -> Option<&'static Preset> {
    PRESETS.iter().find(|p| p.name.eq_ignore_ascii_case(name))
}

impl Preset {
    /// All CSS of the preset, as one stylesheet text.
    pub fn css(&self) -> String {
        format!("{}\n{}\n{}", self.vars, self.base.trim(), self.extra)
    }

    /// The Google Fonts stylesheet URL, if the preset uses web fonts.
    pub fn fonts_href(&self) -> Option<String> {
        if self.fonts.is_empty() {
            return None;
        }
        let fams: Vec<String> = self.fonts.iter().map(|f| format!("family={f}")).collect();
        Some(format!("https://fonts.googleapis.com/css2?{}&display=swap", fams.join("&")))
    }
}

fn norm(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Identity of a raw at-rule: `@keyframes name`, `@font-face`… (the text before `{`).
fn raw_key(raw: &str) -> String {
    norm(raw.split('{').next().unwrap_or(raw))
}

/// Adds the rules of `src` to `sheet`. Rules whose selector (and media query) already exist are
/// left alone unless `overwrite` is set, in which case their declarations are set.
/// At-rules such as `@keyframes` are added when one with the same name is missing.
/// Returns whether anything changed.
pub fn merge_css(sheet: &mut Stylesheet, src: &str, overwrite: bool) -> bool {
    let add = css::parse_stylesheet(src);
    let mut changed = false;
    for item in add.items {
        match item {
            Item::Raw(raw) => {
                let t = raw.trim();
                if t.starts_with("/*") || t.is_empty() {
                    continue;
                }
                let key = raw_key(t);
                let pos = sheet.items.iter().position(|i| matches!(i, Item::Raw(r) if raw_key(r) == key));
                match pos {
                    Some(p) if overwrite => {
                        if !matches!(&sheet.items[p], Item::Raw(r) if norm(r) == norm(t)) {
                            sheet.items[p] = Item::Raw(raw);
                            changed = true;
                        }
                    }
                    Some(_) => {}
                    None => {
                        // At-rules such as @import must stay first; keyframes can go anywhere.
                        if t.starts_with("@import") {
                            sheet.items.insert(0, Item::Raw(raw));
                        } else {
                            sheet.items.push(Item::Raw(raw));
                        }
                        changed = true;
                    }
                }
            }
            Item::Rule(rule) => changed |= upsert(sheet, rule, None, overwrite),
            Item::Media { query, rules } => {
                for rule in rules {
                    changed |= upsert(sheet, rule, Some(&query), overwrite);
                }
            }
        }
    }
    changed
}

fn upsert(sheet: &mut Stylesheet, rule: Rule, media: Option<&str>, overwrite: bool) -> bool {
    let sel = norm(&rule.selector);
    let media_n = media.map(norm);
    let existing = sheet.rules().into_iter().find(|(_, m, r)| norm(&r.selector) == sel && m.map(norm) == media_n).map(|(rr, _, _)| rr);
    match existing {
        Some(rr) => {
            if !overwrite {
                return false;
            }
            let Some(target) = sheet.rule_mut(rr) else { return false };
            let mut changed = false;
            for d in rule.declarations {
                if target.get(&d.property) != Some(d.value.as_str()) {
                    target.set(&d.property, &d.value);
                    changed = true;
                }
            }
            changed
        }
        None => {
            sheet.add_rule(rule, media);
            true
        }
    }
}

/// Every (selector, property) pair any preset writes; used to clear an old preset before
/// applying a new one so no stale declarations stay behind.
fn preset_properties() -> Vec<(String, HashSet<String>)> {
    let mut out: Vec<(String, HashSet<String>)> = Vec::new();
    for p in PRESETS {
        for (_, m, r) in css::parse_stylesheet(&p.css()).rules() {
            if m.is_some() {
                continue;
            }
            let sel = norm(&r.selector);
            let idx = match out.iter().position(|(s, _)| *s == sel) {
                Some(i) => i,
                None => {
                    out.push((sel, HashSet::new()));
                    out.len() - 1
                }
            };
            out[idx].1.extend(r.declarations.iter().map(|d| d.property.clone()));
        }
    }
    out
}

/// Applies a preset to a stylesheet: removes what any earlier preset wrote (other declarations
/// in those rules are kept) and writes the preset's rules.
pub fn apply_to_sheet(sheet: &mut Stylesheet, preset: &Preset) {
    let known = preset_properties();
    let mut i = 0;
    while i < sheet.items.len() {
        if let Item::Rule(r) = &mut sheet.items[i] {
            let sel = norm(&r.selector);
            if let Some((_, props)) = known.iter().find(|(s, _)| *s == sel) {
                r.declarations.retain(|d| !props.contains(&d.property));
                if r.declarations.is_empty() {
                    sheet.items.remove(i);
                    continue;
                }
            }
        }
        i += 1;
    }
    // Variables go first so every later rule can use them.
    let vars = css::parse_stylesheet(preset.vars);
    for item in vars.items.into_iter().rev() {
        if let Item::Rule(r) = item {
            match sheet.items.iter().position(|it| matches!(it, Item::Rule(x) if norm(&x.selector) == norm(&r.selector))) {
                Some(p) => {
                    if let Item::Rule(x) = &mut sheet.items[p] {
                        for d in r.declarations {
                            x.set(&d.property, &d.value);
                        }
                    }
                }
                None => {
                    let at = sheet.items.iter().position(|it| !matches!(it, Item::Raw(r) if r.trim_start().starts_with("@import") || r.trim_start().starts_with("@charset"))).unwrap_or(sheet.items.len());
                    sheet.items.insert(at, Item::Rule(r));
                }
            }
        }
    }
    merge_css(sheet, &format!("{}\n{}", preset.base, preset.extra), true);
}

/// The preset whose variables a stylesheet currently holds, if any.
pub fn detect(sheet: &Stylesheet) -> Option<&'static Preset> {
    let root = sheet.rules().into_iter().find(|(_, m, r)| m.is_none() && norm(&r.selector) == ":root").map(|(_, _, r)| r)?;
    PRESETS.iter().find(|p| {
        let vars = css::parse_stylesheet(p.vars);
        vars.rules().first().is_some_and(|(_, _, pr)| ["--wc-bg", "--wc-accent", "--wc-accent2"].iter().all(|k| pr.get(k) == root.get(k)))
    })
}

/// Strength of the CRT screen of the Cyberpunk presets (`--wc-scanlines`, `--wc-vignette`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crt {
    /// Darkness of each scanline, 0 (off) to 1.
    pub scanlines: f32,
    /// Darkness of the corners, 0 (off) to 1.
    pub vignette: f32,
}

impl Crt {
    pub const DEFAULT: Crt = Crt { scanlines: 0.18, vignette: 0.65 };
    pub const OFF: Crt = Crt { scanlines: 0.0, vignette: 0.0 };

    pub fn is_on(&self) -> bool {
        self.scanlines > 0.0 || self.vignette > 0.0
    }
}

const CRT_CSS: &str = wc_cyber_crt!();

fn fmt_amount(v: f32) -> String {
    let s = format!("{:.2}", v.clamp(0.0, 1.0));
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s.is_empty() { "0".into() } else { s.to_string() }
}

/// The CRT strength a stylesheet sets, if it holds a Cyberpunk preset. Pages made with an
/// older version that have the scanlines but not the variables report the default.
pub fn crt(sheet: &Stylesheet) -> Option<Crt> {
    if detect(sheet)?.group != "Cyberpunk" {
        return None;
    }
    let root = sheet.rules().into_iter().find(|(_, m, r)| m.is_none() && norm(&r.selector) == ":root").map(|(_, _, r)| r)?;
    let num = |k: &str, d: f32| root.get(k).and_then(|v| v.trim().parse::<f32>().ok()).unwrap_or(d);
    Some(Crt { scanlines: num("--wc-scanlines", Crt::DEFAULT.scanlines), vignette: num("--wc-vignette", Crt::DEFAULT.vignette) })
}

/// Sets the CRT strength (`Crt::OFF` turns it off) and brings the CRT layer up to date.
/// Only does something on a sheet that holds a Cyberpunk preset; returns whether it did.
pub fn set_crt(sheet: &mut Stylesheet, value: Crt) -> bool {
    if crt(sheet).is_none() {
        return false;
    }
    merge_css(sheet, CRT_CSS, true);
    let root = sheet.rules().into_iter().find(|(_, m, r)| m.is_none() && norm(&r.selector) == ":root").map(|(rr, _, _)| rr);
    let Some(target) = root.and_then(|rr| sheet.rule_mut(rr)) else { return false };
    target.set("--wc-scanlines", &fmt_amount(value.scanlines));
    target.set("--wc-vignette", &fmt_amount(value.vignette));
    true
}

/// Points the page's preset font `<link>` at the preset's web fonts (or removes it).
/// The caller checkpoints first. Returns whether the document changed.
pub fn set_fonts_link(page: &mut crate::page::Page, preset: &Preset) -> bool {
    let doc = &page.doc;
    let existing = doc.find_all(doc.root(), "link").into_iter().find(|n| doc.element(*n).and_then(|e| e.attr("id")) == Some(FONTS_LINK_ID));
    let href = preset.fonts_href();
    let changed = match (existing, href) {
        (Some(n), Some(h)) => {
            if page.doc.element(n).and_then(|e| e.attr("href")) == Some(h.as_str()) {
                false
            } else {
                if let Some(e) = page.doc.element_mut(n) {
                    e.set_attr("href", &h);
                }
                true
            }
        }
        (Some(n), None) => {
            page.doc.remove(n);
            true
        }
        (None, Some(h)) => {
            let Some(head) = page.doc.head() else { return false };
            let link = format!("<link rel=\"stylesheet\" id=\"{FONTS_LINK_ID}\" href=\"{}\">", crate::html::escape_attr(&h));
            let first_css = page.doc.element_children(head).find(|n| {
                matches!(page.doc.tag(*n), Some("style")) || page.doc.element(*n).is_some_and(|e| e.tag == "link" && e.attr("rel").is_some_and(|r| r.contains("stylesheet")))
            });
            match first_css {
                Some(n) => page.insert_html(&link, n, crate::page::InsertPosition::Before),
                None => page.insert_html(&link, head, crate::page::InsertPosition::Inside),
            };
            true
        }
        (None, None) => false,
    };
    if changed {
        page.load_externals();
    }
    changed
}

// ---------------------------------------------------------------------------------------------
// 88×31 buttons
// ---------------------------------------------------------------------------------------------

/// Look of a button without an image: text drawn in an 88×31 box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextStyle {
    #[default]
    Classic,
    Neon,
    Night,
    Candy,
}

impl TextStyle {
    pub const ALL: [TextStyle; 4] = [TextStyle::Classic, TextStyle::Neon, TextStyle::Night, TextStyle::Candy];

    pub fn label(self) -> &'static str {
        match self {
            TextStyle::Classic => "Classic grey",
            TextStyle::Neon => "Neon",
            TextStyle::Night => "Night blue",
            TextStyle::Candy => "Candy",
        }
    }

    pub fn class(self) -> &'static str {
        match self {
            TextStyle::Classic => "rt-b88-classic",
            TextStyle::Neon => "rt-b88-neon",
            TextStyle::Night => "rt-b88-night",
            TextStyle::Candy => "rt-b88-candy",
        }
    }

    fn from_class(c: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| c.split_whitespace().any(|x| x == s.class()))
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Button88 {
    /// Image path or URL; empty draws `label` as a text button.
    pub image: String,
    /// Name of the site: alt/title text and the text of a text-only button.
    pub label: String,
    pub href: String,
    /// Text shown after the button in the list layout.
    pub note: String,
    pub style: TextStyle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ButtonLayout {
    /// Buttons side by side, wrapping.
    #[default]
    Wall,
    /// One per line, with the site name and the text after it.
    List,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct ButtonSet {
    pub buttons: Vec<Button88>,
    pub layout: ButtonLayout,
    pub new_tab: bool,
}

pub const BUTTONS_CLASS: &str = "rt-buttons";

pub const BUTTONS_CSS: &str = wc_buttons_css!();

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

fn button_html(b: &Button88, new_tab: bool) -> String {
    let href = if b.href.trim().is_empty() { "#" } else { b.href.trim() };
    let target = if new_tab { " target=\"_blank\" rel=\"noopener\"" } else { "" };
    let label = b.label.trim();
    let title = if label.is_empty() { String::new() } else { format!(" title=\"{}\"", esc(label)) };
    if b.image.trim().is_empty() {
        format!(
            "<a class=\"rt-b88 {}\" href=\"{}\"{title}{target}>{}</a>",
            b.style.class(),
            esc(href),
            esc(if label.is_empty() { "MY SITE" } else { label })
        )
    } else {
        format!(
            "<a href=\"{}\"{title}{target}><img src=\"{}\" width=\"88\" height=\"31\" alt=\"{}\"></a>",
            esc(href),
            esc(b.image.trim()),
            esc(label)
        )
    }
}

/// HTML for a button set: a `div.rt-buttons` wall or a `ul.rt-buttons.rt-buttons-list`.
pub fn buttons_html(set: &ButtonSet) -> String {
    let mut out = String::new();
    match set.layout {
        ButtonLayout::Wall => {
            out.push_str("<div class=\"rt-buttons\">\n");
            for b in &set.buttons {
                out.push_str(&button_html(b, set.new_tab));
                out.push('\n');
            }
            out.push_str("</div>");
        }
        ButtonLayout::List => {
            out.push_str("<ul class=\"rt-buttons rt-buttons-list\">\n");
            let target = if set.new_tab { " target=\"_blank\" rel=\"noopener\"" } else { "" };
            for b in &set.buttons {
                out.push_str("<li>");
                out.push_str(&button_html(b, set.new_tab));
                let href = if b.href.trim().is_empty() { "#" } else { b.href.trim() };
                if !b.label.trim().is_empty() {
                    out.push_str(&format!(" <a class=\"rt-b88-name\" href=\"{}\"{target}>{}</a>", esc(href), esc(b.label.trim())));
                }
                if !b.note.trim().is_empty() {
                    out.push_str(&format!(" <span class=\"rt-b88-note\">{}</span>", esc(b.note.trim())));
                }
                out.push_str("</li>\n");
            }
            out.push_str("</ul>");
        }
    }
    out
}

fn has_class(doc: &Document, n: NodeId, class: &str) -> bool {
    doc.element(n).and_then(|e| e.attr("class")).is_some_and(|c| c.split_whitespace().any(|x| x == class))
}

/// The button container an element belongs to (itself or an ancestor).
pub fn buttons_root(doc: &Document, mut n: NodeId) -> Option<NodeId> {
    loop {
        if has_class(doc, n, BUTTONS_CLASS) {
            return Some(n);
        }
        n = doc.parent(n)?;
    }
}

fn read_button(doc: &Document, a: NodeId) -> Button88 {
    let el = doc.element(a);
    let href = el.and_then(|e| e.attr("href")).unwrap_or("").to_string();
    let img = doc.descendants(a).into_iter().find(|n| doc.tag(*n) == Some("img"));
    let mut b = Button88 { href: if href == "#" { String::new() } else { href }, ..Default::default() };
    match img {
        Some(i) => {
            let e = doc.element(i);
            b.image = e.and_then(|e| e.attr("src")).unwrap_or("").to_string();
            b.label = e.and_then(|e| e.attr("alt")).filter(|s| !s.is_empty()).or(el.and_then(|e| e.attr("title"))).unwrap_or("").to_string();
        }
        None => {
            b.label = doc.text_content(a).trim().to_string();
            b.style = el.and_then(|e| e.attr("class")).and_then(TextStyle::from_class).unwrap_or_default();
        }
    }
    b
}

/// Reads a button set back from the page so the dialog can edit it.
pub fn parse_buttons(doc: &Document, root: NodeId) -> ButtonSet {
    let mut set = ButtonSet { layout: if has_class(doc, root, "rt-buttons-list") { ButtonLayout::List } else { ButtonLayout::Wall }, ..Default::default() };
    let is_button = |a: NodeId| doc.tag(a) == Some("a") && !has_class(doc, a, "rt-b88-name");
    match set.layout {
        ButtonLayout::Wall => {
            for a in doc.element_children(root).filter(|a| is_button(*a)) {
                set.buttons.push(read_button(doc, a));
            }
        }
        ButtonLayout::List => {
            for li in doc.element_children(root).filter(|n| doc.tag(*n) == Some("li")) {
                let Some(a) = doc.element_children(li).find(|a| is_button(*a)) else { continue };
                let mut b = read_button(doc, a);
                if let Some(name) = doc.element_children(li).find(|n| has_class(doc, *n, "rt-b88-name")) {
                    let t = doc.text_content(name).trim().to_string();
                    if !t.is_empty() {
                        b.label = t;
                    }
                }
                if let Some(note) = doc.element_children(li).find(|n| has_class(doc, *n, "rt-b88-note")) {
                    b.note = doc.text_content(note).trim().to_string();
                }
                set.buttons.push(b);
            }
        }
    }
    set.new_tab = doc.descendants(root).into_iter().filter_map(|n| doc.element(n)).any(|e| e.tag == "a" && e.attr("target") == Some("_blank"));
    set
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse_document;

    #[test]
    fn crt_strength_can_be_read_set_and_turned_off() {
        let mut sheet = css::parse_stylesheet("p { color: red; }");
        assert_eq!(crt(&sheet), None);
        assert!(!set_crt(&mut sheet, Crt::OFF), "no cyberpunk preset, nothing to set");
        apply_to_sheet(&mut sheet, find("Blade Amber").unwrap());
        assert_eq!(crt(&sheet), Some(Crt::DEFAULT));
        let css = sheet.to_css();
        assert!(css.contains("var(--wc-scanlines, 0.18)") && css.contains("var(--wc-vignette, 0.65)") && css.contains("mix-blend-mode: multiply"), "{css}");
        assert!(set_crt(&mut sheet, Crt { scanlines: 0.3, vignette: 0.5 }));
        assert_eq!(crt(&sheet), Some(Crt { scanlines: 0.3, vignette: 0.5 }));
        assert!(set_crt(&mut sheet, Crt::OFF));
        assert!(!crt(&sheet).unwrap().is_on());
        assert!(sheet.to_css().contains("--wc-scanlines: 0;"));
        // Still the same preset, and switching keeps the page clean.
        assert_eq!(detect(&sheet).map(|p| p.name), Some("Blade Amber"));
        apply_to_sheet(&mut sheet, find("Desktop 95").unwrap());
        assert_eq!(crt(&sheet), None);
        assert!(!sheet.to_css().contains("--wc-scanlines"), "{}", sheet.to_css());
    }

    #[test]
    fn old_pages_get_the_new_crt_layer() {
        // What the presets wrote before the CRT strength existed.
        let old = format!("{}\nbody::before {{ content: \"\"; position: fixed; inset: 0; z-index: 1000; background: repeating-linear-gradient(0deg, rgba(0, 0, 0, 0.18) 0px, rgba(0, 0, 0, 0.18) 1px, transparent 1px, transparent 3px); }}", wc_neon_night_vars!().replace("  --wc-scanlines: 0.18;\n  --wc-vignette: 0.65;\n", ""));
        let mut sheet = css::parse_stylesheet(&old);
        assert_eq!(crt(&sheet), Some(Crt::DEFAULT));
        assert!(set_crt(&mut sheet, Crt { scanlines: 0.1, vignette: 0.8 }));
        let css = sheet.to_css();
        assert!(css.contains("radial-gradient") && css.contains("--wc-vignette: 0.8;") && css.contains("--wc-scanlines: 0.1;"), "{css}");
    }

    #[test]
    fn presets_parse_and_switch_cleanly() {
        let mut sheet = css::parse_stylesheet("body { margin: 4px; max-width: 900px; }\n.mine { color: red; }");
        apply_to_sheet(&mut sheet, &PRESETS[0]);
        assert_eq!(detect(&sheet).map(|p| p.name), Some("Neon Night"));
        let text = sheet.to_css();
        assert!(text.contains("body::before"));
        assert!(text.contains("max-width: 900px"), "user declarations survive");
        // Switching to a retro preset drops the cyberpunk-only rules and properties.
        let retro = find("Plain Paper '96").unwrap();
        apply_to_sheet(&mut sheet, retro);
        assert_eq!(detect(&sheet).map(|p| p.name), Some("Plain Paper '96"));
        let text = sheet.to_css();
        assert!(!text.contains("body::before"));
        assert!(!text.contains("text-shadow"));
        assert!(text.contains("a:visited"));
        assert!(text.contains(".mine"));
        assert!(text.contains("max-width: 900px"));
        // Applying twice is stable.
        let before = sheet.to_css();
        apply_to_sheet(&mut sheet, retro);
        assert_eq!(before, sheet.to_css());
        for p in PRESETS {
            assert!(css::parse_stylesheet(&p.css()).rules().len() > 10, "{}", p.name);
        }
    }

    #[test]
    fn merge_adds_keyframes_and_media_once() {
        let mut sheet = Stylesheet::default();
        let src = "@keyframes blink { 50% { opacity: 0; } }\n.x { color: red; }\n@media (max-width: 600px) { .x { color: blue; } }";
        assert!(merge_css(&mut sheet, src, false));
        assert!(!merge_css(&mut sheet, src, false));
        let t = sheet.to_css();
        assert_eq!(t.matches("@keyframes blink").count(), 1);
        assert!(t.contains("@media"));
    }

    #[test]
    fn buttons_roundtrip() {
        let set = ButtonSet {
            buttons: vec![
                Button88 { image: "img/buttons/friend.gif".into(), label: "Friend's site".into(), href: "https://example.org/".into(), note: "cool pixel art".into(), style: TextStyle::Classic },
                Button88 { image: String::new(), label: "MY <SITE>".into(), href: String::new(), note: String::new(), style: TextStyle::Neon },
            ],
            layout: ButtonLayout::List,
            new_tab: true,
        };
        let html = buttons_html(&set);
        assert!(html.contains("width=\"88\" height=\"31\""));
        assert!(html.contains("MY &lt;SITE&gt;"));
        let doc = parse_document(&format!("<html><body>{html}</body></html>"));
        let root = doc.descendants(doc.root()).into_iter().find(|n| has_class(&doc, *n, BUTTONS_CLASS)).unwrap();
        assert_eq!(parse_buttons(&doc, root), set);
        let wall = ButtonSet { layout: ButtonLayout::Wall, new_tab: false, buttons: set.buttons.iter().map(|b| Button88 { note: String::new(), ..b.clone() }).collect() };
        let doc = parse_document(&format!("<html><body>{}</body></html>", buttons_html(&wall)));
        let root = doc.descendants(doc.root()).into_iter().find(|n| has_class(&doc, *n, BUTTONS_CLASS)).unwrap();
        assert_eq!(parse_buttons(&doc, root), wall);
        let inner = doc.descendants(root).into_iter().find(|n| doc.tag(*n) == Some("img")).unwrap();
        assert_eq!(buttons_root(&doc, inner), Some(root));
    }

    #[test]
    fn theme_templates_carry_their_preset() {
        use crate::library::{BLOCKS, TEMPLATES};
        for (tpl, preset) in [("Cyberpunk", "Neon Night"), ("Retro homepage", "Homestead '98")] {
            let t = TEMPLATES.iter().find(|t| t.name == tpl).unwrap();
            let doc = parse_document(t.html);
            let style = doc.find_all(doc.root(), "style")[0];
            let sheet = css::parse_stylesheet(&doc.text_content(style));
            assert_eq!(detect(&sheet).map(|p| p.name), Some(preset));
            assert!(sheet.items.iter().any(|i| matches!(i, Item::Raw(r) if r.contains("@keyframes"))));
        }
        for b in BLOCKS.iter().filter(|b| b.category == "Cyberpunk" || b.category == "Retro") {
            assert!(!css::parse_stylesheet(b.css).rules().is_empty(), "{}", b.name);
            let mut sheet = Stylesheet::default();
            merge_css(&mut sheet, b.css, false);
            assert!(!merge_css(&mut sheet, b.css, false), "{} merges idempotently", b.name);
        }
    }
}
