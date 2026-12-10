//! Page checks: broken links and images, missing alt texts and labels, heading order,
//! duplicate ids and missing metadata.

use std::collections::HashMap;
use std::path::Path;

use crate::dom::{Document, NodeId, NodeKind};
use crate::page::Page;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn label(self) -> &'static str {
        match self {
            Severity::Error => "Error",
            Severity::Warning => "Warning",
            Severity::Info => "Tip",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Issue {
    pub severity: Severity,
    pub node: Option<NodeId>,
    pub message: String,
}

fn is_external(url: &str) -> bool {
    let u = url.trim().to_ascii_lowercase();
    u.is_empty()
        || u.starts_with('#')
        || u.starts_with("//")
        || u.contains("://")
        || ["mailto:", "tel:", "javascript:", "data:", "sms:"].iter().any(|p| u.starts_with(p))
}

/// Whether a local link target exists (relative to the page folder).
fn local_target_exists(base: &Path, url: &str) -> bool {
    let clean = url.split(['?', '#']).next().unwrap_or(url);
    let clean = clean.replace("%20", " ");
    let p = if let Some(abs) = clean.strip_prefix('/') { base.join(abs) } else { base.join(&clean) };
    if p.is_dir() {
        return p.join("index.html").exists() || p.join("index.htm").exists();
    }
    p.exists()
}

fn has_text(doc: &Document, id: NodeId) -> bool {
    if !doc.text_content(id).trim().is_empty() {
        return true;
    }
    // An image with alt text also names a link or button.
    doc.descendants(id).into_iter().any(|d| doc.element(d).is_some_and(|e| e.tag == "img" && e.attr("alt").is_some_and(|a| !a.trim().is_empty())))
}

fn aria_named(doc: &Document, id: NodeId) -> bool {
    doc.element(id).is_some_and(|e| ["aria-label", "aria-labelledby", "title"].iter().any(|a| e.attr(a).is_some_and(|v| !v.trim().is_empty())))
}

/// Runs all checks on a page.
pub fn check(page: &Page) -> Vec<Issue> {
    let doc = &page.doc;
    let base = page.base_dir();
    let mut out = Vec::new();
    let mut push = |severity, node: Option<NodeId>, message: String| out.push(Issue { severity, node, message });

    // Document metadata.
    if doc.title().is_none_or(|t| t.trim().is_empty()) {
        push(Severity::Warning, doc.head(), "The page has no <title>; browsers and search engines show it.".into());
    }
    if let Some(html) = doc.html_element() {
        if doc.element(html).and_then(|e| e.attr("lang")).is_none_or(|l| l.trim().is_empty()) {
            push(Severity::Warning, Some(html), "<html> has no lang attribute (screen readers need it).".into());
        }
    }
    let metas: Vec<NodeId> = doc.find_all(doc.root(), "meta");
    let meta_named = |name: &str| metas.iter().any(|m| doc.element(*m).and_then(|e| e.attr("name")).is_some_and(|n| n.eq_ignore_ascii_case(name)));
    if !meta_named("viewport") {
        push(Severity::Warning, doc.head(), "No <meta name=\"viewport\">: the page won't scale properly on phones.".into());
    }
    if !meta_named("description") {
        push(Severity::Info, doc.head(), "No <meta name=\"description\"> for search results.".into());
    }

    let mut ids: HashMap<String, Vec<NodeId>> = HashMap::new();
    let mut label_for: Vec<String> = Vec::new();
    let mut h1 = 0;
    let mut last_level = 0;
    let all: Vec<NodeId> = doc.descendants(doc.root());
    for &n in &all {
        if let Some(e) = doc.element(n) {
            if let Some(i) = e.id() {
                ids.entry(i.to_string()).or_default().push(n);
            }
            if e.tag == "label" {
                if let Some(f) = e.attr("for") {
                    label_for.push(f.to_string());
                }
            }
        }
    }
    for &n in &all {
        let Some(e) = doc.element(n) else { continue };
        if doc.ancestors(n).any(|a| doc.tag(a) == Some("head")) && e.tag != "link" {
            continue;
        }
        match e.tag.as_str() {
            "img" => {
                match e.attr("alt") {
                    None => push(Severity::Warning, Some(n), "Image without alt text (use alt=\"\" for decorative images).".into()),
                    Some(_) => {}
                }
                match e.attr("src") {
                    None | Some("") => push(Severity::Error, Some(n), "Image without src.".into()),
                    Some(src) => {
                        if let Some(b) = &base {
                            if !is_external(src) && !local_target_exists(b, src) {
                                push(Severity::Error, Some(n), format!("Image not found: {src}"));
                            }
                        }
                    }
                }
            }
            "a" => {
                let href = e.attr("href");
                match href {
                    None => {}
                    Some(h) if h.trim().is_empty() || h.trim() == "#" => {
                        push(Severity::Info, Some(n), "Placeholder link (href=\"#\"): fill in the real destination.".into())
                    }
                    Some(h) if h.starts_with('#') && h.len() > 1 => {
                        if !ids.contains_key(&h[1..]) {
                            push(Severity::Error, Some(n), format!("Link to {h}, but no element on this page has that id."));
                        }
                    }
                    Some(h) => {
                        if let Some(b) = &base {
                            if !is_external(h) && !local_target_exists(b, h) {
                                push(Severity::Error, Some(n), format!("Broken link: {h}"));
                            }
                        }
                    }
                }
                if !has_text(doc, n) && !aria_named(doc, n) {
                    push(Severity::Warning, Some(n), "Link without text: screen readers can't say where it goes.".into());
                }
            }
            "button" => {
                if !has_text(doc, n) && !aria_named(doc, n) {
                    push(Severity::Warning, Some(n), "Button without text or aria-label.".into());
                }
            }
            "link" => {
                if e.attr("rel").is_some_and(|r| r.to_ascii_lowercase().contains("stylesheet")) {
                    if let (Some(b), Some(h)) = (&base, e.attr("href")) {
                        if !is_external(h) && !local_target_exists(b, h) {
                            push(Severity::Error, Some(n), format!("Stylesheet not found: {h}"));
                        }
                    }
                }
            }
            "input" | "select" | "textarea" => {
                let kind = e.attr("type").unwrap_or("text").to_ascii_lowercase();
                if e.tag == "input" && matches!(kind.as_str(), "hidden" | "submit" | "button" | "reset" | "image") {
                    continue;
                }
                let by_for = e.id().is_some_and(|i| label_for.iter().any(|f| f == i));
                let wrapped = doc.ancestors(n).any(|a| doc.tag(a) == Some("label"));
                if !by_for && !wrapped && !aria_named(doc, n) {
                    push(Severity::Warning, Some(n), format!("<{}> without a label.", e.tag));
                }
            }
            t @ ("h1" | "h2" | "h3" | "h4" | "h5" | "h6") => {
                let level = t[1..].parse::<u32>().unwrap_or(1);
                if level == 1 {
                    h1 += 1;
                    if h1 == 2 {
                        push(Severity::Info, Some(n), "More than one <h1>; usually a page has one main heading.".into());
                    }
                }
                if last_level > 0 && level > last_level + 1 {
                    push(Severity::Warning, Some(n), format!("Heading level skipped: <h{last_level}> is followed by <{t}>."));
                }
                if doc.text_content(n).trim().is_empty() {
                    push(Severity::Warning, Some(n), format!("Empty <{t}>."));
                }
                last_level = level;
            }
            _ => {}
        }
    }
    if h1 == 0 && doc.body().is_some_and(|b| doc.children(b).iter().any(|c| doc.is_element(*c))) {
        push(Severity::Warning, doc.body(), "The page has no <h1> main heading.".into());
    }
    let mut dup: Vec<(&String, &Vec<NodeId>)> = ids.iter().filter(|(_, v)| v.len() > 1).collect();
    dup.sort_by_key(|(k, _)| k.as_str());
    for (id, nodes) in dup {
        for n in nodes.iter().skip(1) {
            push(Severity::Error, Some(*n), format!("Duplicate id \"{id}\" ({} elements use it).", nodes.len()));
        }
    }
    out.sort_by_key(|i| i.severity);
    out
}

/// Text nodes are matched by the find & replace tool; attributes optionally.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub node: NodeId,
    /// `None` for text, `Some(attribute name)` for an attribute value.
    pub attr: Option<String>,
    pub snippet: String,
}

fn find_in(hay: &str, needle: &str, case: bool) -> Option<usize> {
    if case {
        hay.find(needle)
    } else {
        hay.to_lowercase().find(&needle.to_lowercase())
    }
}

fn replace_in(hay: &str, needle: &str, with: &str, case: bool) -> (String, usize) {
    if needle.is_empty() {
        return (hay.to_string(), 0);
    }
    if case {
        let n = hay.matches(needle).count();
        return (hay.replace(needle, with), n);
    }
    let lower = hay.to_lowercase();
    let nl = needle.to_lowercase();
    // Lower-casing can change byte lengths for some characters; fall back to exact matching then.
    if lower.len() != hay.len() {
        let n = hay.matches(needle).count();
        return (hay.replace(needle, with), n);
    }
    let mut out = String::new();
    let mut i = 0;
    let mut n = 0;
    while let Some(p) = lower[i..].find(&nl) {
        out.push_str(&hay[i..i + p]);
        out.push_str(with);
        i += p + nl.len();
        n += 1;
    }
    out.push_str(&hay[i..]);
    (out, n)
}

/// Element that owns a text node (for selection).
fn owner(doc: &Document, n: NodeId) -> NodeId {
    doc.parent(n).unwrap_or(n)
}

/// Finds `needle` in the body's text (and optionally attribute values).
pub fn find(doc: &Document, needle: &str, case: bool, attrs: bool) -> Vec<Match> {
    let mut out = Vec::new();
    if needle.is_empty() {
        return out;
    }
    let scope = doc.body().unwrap_or(doc.root());
    for n in doc.descendants(scope) {
        match &doc.node(n).kind {
            NodeKind::Text(t) => {
                if matches!(doc.parent(n).and_then(|p| doc.tag(p)), Some("script" | "style")) {
                    continue;
                }
                if let Some(p) = find_in(t, needle, case) {
                    out.push(Match { node: owner(doc, n), attr: None, snippet: snippet(t, p, needle.len()) });
                }
            }
            NodeKind::Element(e) if attrs => {
                for (k, v) in &e.attrs {
                    if let Some(p) = find_in(v, needle, case) {
                        out.push(Match { node: n, attr: Some(k.clone()), snippet: snippet(v, p, needle.len()) });
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn snippet(text: &str, at: usize, len: usize) -> String {
    let start = text[..at.min(text.len())].char_indices().rev().nth(30).map_or(0, |(i, _)| i);
    let end_from = (at + len).min(text.len());
    let end = text[end_from..].char_indices().nth(30).map_or(text.len(), |(i, _)| end_from + i);
    let mut s = text.get(start..end).unwrap_or(text).split_whitespace().collect::<Vec<_>>().join(" ");
    if start > 0 {
        s.insert(0, '…');
    }
    if end < text.len() {
        s.push('…');
    }
    s
}

/// Replaces every match; returns the number of replacements. Caller checkpoints first.
pub fn replace_all(doc: &mut Document, needle: &str, with: &str, case: bool, attrs: bool) -> usize {
    if needle.is_empty() {
        return 0;
    }
    let scope = doc.body().unwrap_or(doc.root());
    let mut total = 0;
    for n in doc.descendants(scope) {
        let skip = matches!(doc.parent(n).and_then(|p| doc.tag(p)), Some("script" | "style"));
        match &mut doc.node_mut(n).kind {
            NodeKind::Text(t) if !skip => {
                let (nt, c) = replace_in(t, needle, with, case);
                if c > 0 {
                    *t = nt;
                    total += c;
                }
            }
            NodeKind::Element(e) if attrs => {
                for (_, v) in e.attrs.iter_mut() {
                    let (nv, c) = replace_in(v, needle, with, case);
                    if c > 0 {
                        *v = nv;
                        total += c;
                    }
                }
            }
            _ => {}
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_common_problems() {
        let page = Page::from_html(
            r##"<!DOCTYPE html><html><head></head><body>
            <h2>Sub</h2><h4>Skip</h4>
            <img src="x.png"><a href="#">x</a><a href="#nope">y</a><a href="#top"></a>
            <input type="text"><label>Name <input></label>
            <p id="a"></p><p id="a"></p><span id="top"></span>
            </body></html>"##,
            None,
        );
        let issues = check(&page);
        let text: Vec<String> = issues.iter().map(|i| i.message.clone()).collect();
        let has = |s: &str| text.iter().any(|t| t.contains(s));
        assert!(has("no <title>"), "{text:?}");
        assert!(has("lang"));
        assert!(has("viewport"));
        assert!(has("Image without alt"));
        assert!(has("Placeholder link"));
        assert!(has("#nope"));
        assert!(!has("#top,"));
        assert!(has("Link without text"));
        assert_eq!(text.iter().filter(|t| t.contains("without a label")).count(), 1);
        assert!(has("Duplicate id \"a\""));
        assert!(has("Heading level skipped"));
        assert!(has("no <h1>"));
        assert_eq!(issues[0].severity, Severity::Error);
    }

    #[test]
    fn find_and_replace() {
        let mut page = Page::from_html("<html><body><p>Hello World</p><a title=\"hello\" href=\"#\">hello again</a><script>hello()</script></body></html>", None);
        let m = find(&page.doc, "hello", false, false);
        assert_eq!(m.len(), 2);
        assert_eq!(find(&page.doc, "hello", true, true).len(), 2); // "hello again" + title
        let n = replace_all(&mut page.doc, "hello", "Hi", false, false);
        assert_eq!(n, 2);
        let html = page.to_html();
        assert!(html.contains("Hi World") && html.contains("Hi again") && html.contains("title=\"hello\"") && html.contains("hello()"), "{html}");
    }
}
