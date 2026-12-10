//! CSS stylesheet model: parsing, serialization, selector matching and media queries.

use crate::dom::{Document, NodeId};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Declaration {
    pub property: String,
    pub value: String,
    pub important: bool,
}

impl Declaration {
    pub fn new(property: &str, value: &str) -> Self {
        Self { property: property.trim().to_ascii_lowercase(), value: value.trim().to_string(), important: false }
    }
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Rule {
    pub selector: String,
    pub declarations: Vec<Declaration>,
}

impl Rule {
    pub fn new(selector: &str) -> Self {
        Self { selector: selector.trim().to_string(), declarations: Vec::new() }
    }

    pub fn get(&self, prop: &str) -> Option<&str> {
        self.declarations.iter().rev().find(|d| d.property == prop).map(|d| d.value.as_str())
    }

    pub fn set(&mut self, prop: &str, value: &str) {
        set_declaration(&mut self.declarations, prop, value);
    }
}

/// Sets, replaces or (with an empty value) removes a declaration.
pub fn set_declaration(decls: &mut Vec<Declaration>, prop: &str, value: &str) {
    let prop = prop.trim().to_ascii_lowercase();
    let value = value.trim();
    if value.is_empty() {
        decls.retain(|d| d.property != prop);
        return;
    }
    let (value, important) = match value.strip_suffix("!important") {
        Some(v) => (v.trim(), true),
        None => (value, false),
    };
    if let Some(d) = decls.iter_mut().rev().find(|d| d.property == prop) {
        d.value = value.to_string();
        d.important = important;
    } else {
        decls.push(Declaration { property: prop, value: value.to_string(), important });
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Rule(Rule),
    /// `@media <query> { rules }`
    Media { query: String, rules: Vec<Rule> },
    /// Any other at-rule or comment, kept verbatim.
    Raw(String),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Stylesheet {
    pub items: Vec<Item>,
}

/// Address of a rule inside a stylesheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct RuleRef {
    pub item: usize,
    /// Index inside a media block, if any.
    pub sub: Option<usize>,
}

impl Stylesheet {
    pub fn parse(src: &str) -> Self {
        parse_stylesheet(src)
    }

    pub fn rule(&self, r: RuleRef) -> Option<&Rule> {
        match (self.items.get(r.item)?, r.sub) {
            (Item::Rule(rule), None) => Some(rule),
            (Item::Media { rules, .. }, Some(i)) => rules.get(i),
            _ => None,
        }
    }

    pub fn rule_mut(&mut self, r: RuleRef) -> Option<&mut Rule> {
        match (self.items.get_mut(r.item)?, r.sub) {
            (Item::Rule(rule), None) => Some(rule),
            (Item::Media { rules, .. }, Some(i)) => rules.get_mut(i),
            _ => None,
        }
    }

    pub fn media_of(&self, r: RuleRef) -> Option<&str> {
        match self.items.get(r.item)? {
            Item::Media { query, .. } => Some(query),
            _ => None,
        }
    }

    pub fn remove_rule(&mut self, r: RuleRef) {
        match r.sub {
            None => {
                if r.item < self.items.len() {
                    self.items.remove(r.item);
                }
            }
            Some(i) => {
                let mut empty = false;
                if let Some(Item::Media { rules, .. }) = self.items.get_mut(r.item) {
                    if i < rules.len() {
                        rules.remove(i);
                    }
                    empty = rules.is_empty();
                }
                if empty {
                    self.items.remove(r.item);
                }
            }
        }
    }

    /// All rules in source order with their media query (if any).
    pub fn rules(&self) -> Vec<(RuleRef, Option<&str>, &Rule)> {
        let mut out = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            match item {
                Item::Rule(r) => out.push((RuleRef { item: i, sub: None }, None, r)),
                Item::Media { query, rules } => {
                    for (j, r) in rules.iter().enumerate() {
                        out.push((RuleRef { item: i, sub: Some(j) }, Some(query.as_str()), r));
                    }
                }
                Item::Raw(_) => {}
            }
        }
        out
    }

    /// Adds a rule, optionally inside a media query (reusing an existing identical block).
    pub fn add_rule(&mut self, rule: Rule, media: Option<&str>) -> RuleRef {
        match media.map(str::trim).filter(|m| !m.is_empty()) {
            None => {
                // Insert before the first media block so media overrides keep working.
                let pos = self.items.iter().position(|i| matches!(i, Item::Media { .. })).unwrap_or(self.items.len());
                self.items.insert(pos, Item::Rule(rule));
                RuleRef { item: pos, sub: None }
            }
            Some(q) => {
                for (i, item) in self.items.iter_mut().enumerate() {
                    if let Item::Media { query, rules } = item {
                        if normalize_ws(query) == normalize_ws(q) {
                            rules.push(rule);
                            return RuleRef { item: i, sub: Some(rules.len() - 1) };
                        }
                    }
                }
                self.items.push(Item::Media { query: q.to_string(), rules: vec![rule] });
                RuleRef { item: self.items.len() - 1, sub: Some(0) }
            }
        }
    }

    pub fn to_css(&self) -> String {
        let mut out = String::new();
        for (i, item) in self.items.iter().enumerate() {
            if i > 0 {
                out.push('\n');
            }
            match item {
                Item::Rule(r) => write_rule(&mut out, r, ""),
                Item::Media { query, rules } => {
                    out.push_str(&format!("@media {} {{\n", query.trim()));
                    for (j, r) in rules.iter().enumerate() {
                        if j > 0 {
                            out.push('\n');
                        }
                        write_rule(&mut out, r, "  ");
                    }
                    out.push_str("}\n");
                }
                Item::Raw(s) => {
                    out.push_str(s.trim());
                    out.push('\n');
                }
            }
        }
        out
    }
}

fn write_rule(out: &mut String, r: &Rule, indent: &str) {
    out.push_str(indent);
    out.push_str(&r.selector);
    out.push_str(" {\n");
    for d in &r.declarations {
        out.push_str(indent);
        out.push_str("  ");
        out.push_str(&d.property);
        out.push_str(": ");
        out.push_str(&d.value);
        if d.important {
            out.push_str(" !important");
        }
        out.push_str(";\n");
    }
    out.push_str(indent);
    out.push_str("}\n");
}

fn normalize_ws(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Finds the index of the matching close brace for the block opening at `open` (which must be `{`).
fn block_end(s: &str, open: usize) -> usize {
    let bytes = s.as_bytes();
    let mut depth = 0i32;
    let mut i = open;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' {
                i += 1;
            } else if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'/' && bytes.get(i + 1) == Some(&b'*') {
            i = s[i + 2..].find("*/").map_or(bytes.len(), |e| i + 2 + e + 1);
        } else if b == b'{' {
            depth += 1;
        } else if b == b'}' {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
        i += 1;
    }
    bytes.len()
}

fn strip_comments(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find("/*") {
        out.push_str(&rest[..i]);
        rest = match rest[i + 2..].find("*/") {
            Some(e) => &rest[i + 2 + e + 2..],
            None => "",
        };
    }
    out.push_str(rest);
    out
}

pub fn parse_declarations(src: &str) -> Vec<Declaration> {
    let src = strip_comments(src);
    let mut out = Vec::new();
    // Split on ';' outside of parentheses/quotes.
    let mut depth = 0;
    let mut quote: Option<char> = None;
    let mut start = 0;
    let mut parts = Vec::new();
    for (i, c) in src.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None => match c {
                '"' | '\'' => quote = Some(c),
                '(' => depth += 1,
                ')' => depth -= 1,
                ';' if depth == 0 => {
                    parts.push(&src[start..i]);
                    start = i + 1;
                }
                _ => {}
            },
        }
    }
    parts.push(&src[start..]);
    for p in parts {
        let Some(colon) = p.find(':') else { continue };
        let prop = p[..colon].trim();
        let mut value = p[colon + 1..].trim().to_string();
        if prop.is_empty() || value.is_empty() {
            continue;
        }
        let mut important = false;
        if let Some(i) = value.to_ascii_lowercase().rfind("!important") {
            important = true;
            value = value[..i].trim().to_string();
        }
        out.push(Declaration { property: prop.to_ascii_lowercase(), value, important });
    }
    out
}

pub fn declarations_to_inline(decls: &[Declaration]) -> String {
    decls
        .iter()
        .map(|d| format!("{}: {}{}", d.property, d.value, if d.important { " !important" } else { "" }))
        .collect::<Vec<_>>()
        .join("; ")
}

fn parse_rules(src: &str) -> Vec<Item> {
    let mut items = Vec::new();
    let mut pos = 0;
    let bytes = src.as_bytes();
    while pos < src.len() {
        // Skip whitespace.
        while pos < src.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= src.len() {
            break;
        }
        let rest = &src[pos..];
        if rest.starts_with("/*") {
            let end = rest[2..].find("*/").map_or(rest.len(), |e| e + 4);
            items.push(Item::Raw(rest[..end].to_string()));
            pos += end;
            continue;
        }
        if rest.starts_with('}') {
            pos += 1;
            continue;
        }
        // Find '{' or ';' (for statement at-rules).
        let brace = rest.find('{');
        let semi = rest.find(';');
        if rest.starts_with('@') {
            if semi.is_some() && (brace.is_none() || semi < brace) {
                let end = semi.unwrap() + 1;
                items.push(Item::Raw(rest[..end].to_string()));
                pos += end;
                continue;
            }
            let Some(open) = brace else {
                items.push(Item::Raw(rest.to_string()));
                break;
            };
            let close = block_end(rest, open);
            let prelude = rest[..open].trim();
            let lower = prelude.to_ascii_lowercase();
            if let Some(q) = lower.strip_prefix("@media") {
                let query = prelude[prelude.len() - q.len()..].trim().to_string();
                let inner = &rest[open + 1..close.min(rest.len())];
                let rules = parse_rules(inner)
                    .into_iter()
                    .filter_map(|i| if let Item::Rule(r) = i { Some(r) } else { None })
                    .collect();
                items.push(Item::Media { query, rules });
            } else {
                items.push(Item::Raw(rest[..(close + 1).min(rest.len())].to_string()));
            }
            pos += (close + 1).min(rest.len());
            continue;
        }
        let Some(open) = brace else { break };
        let close = block_end(rest, open);
        let selector = normalize_ws(&strip_comments(&rest[..open]));
        let body = &rest[open + 1..close.min(rest.len())];
        items.push(Item::Rule(Rule { selector, declarations: parse_declarations(body) }));
        pos += (close + 1).min(rest.len());
    }
    items
}

pub fn parse_stylesheet(src: &str) -> Stylesheet {
    Stylesheet { items: parse_rules(src) }
}

// ---------------------------------------------------------------------------------------------
// Selectors
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Compound {
    pub tag: Option<String>,
    pub id: Option<String>,
    pub classes: Vec<String>,
    pub attrs: Vec<(String, Option<String>)>,
    pub pseudo_classes: Vec<String>,
    /// Pseudo elements (`::before`) can never match an element directly.
    pub pseudo_element: bool,
    /// Which pseudo element (`before`, `after`, …), if any.
    pub pseudo_name: Option<String>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Combinator {
    Descendant,
    Child,
    Adjacent,
    Sibling,
}

/// A complex selector: compounds joined by combinators, stored right-to-left friendly.
#[derive(Clone, Debug, PartialEq)]
pub struct Selector {
    pub parts: Vec<(Compound, Option<Combinator>)>,
}

impl Selector {
    /// Specificity as (ids, classes, types).
    pub fn specificity(&self) -> (u32, u32, u32) {
        let mut s = (0, 0, 0);
        for (c, _) in &self.parts {
            if c.id.is_some() {
                s.0 += 1;
            }
            s.1 += (c.classes.len() + c.attrs.len() + c.pseudo_classes.len()) as u32;
            if c.tag.as_deref().map_or(false, |t| t != "*") {
                s.2 += 1;
            }
        }
        s
    }
}

pub fn parse_selector_list(src: &str) -> Vec<Selector> {
    split_top_level(src, ',').into_iter().filter_map(|s| parse_selector(s.trim())).collect()
}

fn split_top_level(src: &str, sep: char) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (i, c) in src.char_indices() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth -= 1,
            c if c == sep && depth == 0 => {
                out.push(&src[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    out.push(&src[start..]);
    out
}

pub fn parse_selector(src: &str) -> Option<Selector> {
    if src.is_empty() {
        return None;
    }
    let chars: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut parts: Vec<(Compound, Option<Combinator>)> = Vec::new();
    let mut cur = Compound::default();
    let mut cur_empty = true;
    let mut pending: Option<Combinator> = None;

    let ident = |chars: &[char], i: &mut usize| -> String {
        let start = *i;
        while *i < chars.len() && (chars[*i].is_alphanumeric() || chars[*i] == '-' || chars[*i] == '_' || chars[*i] == '\\') {
            if chars[*i] == '\\' {
                *i += 1;
            }
            *i += 1;
        }
        chars[start..(*i).min(chars.len())].iter().filter(|c| **c != '\\').collect()
    };

    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == '>' || c == '+' || c == '~' {
            let mut comb = Combinator::Descendant;
            while i < chars.len() && (chars[i].is_whitespace() || matches!(chars[i], '>' | '+' | '~')) {
                match chars[i] {
                    '>' => comb = Combinator::Child,
                    '+' => comb = Combinator::Adjacent,
                    '~' => comb = Combinator::Sibling,
                    _ => {}
                }
                i += 1;
            }
            if !cur_empty {
                parts.push((std::mem::take(&mut cur), pending.take()));
                cur_empty = true;
            }
            pending = Some(comb);
            continue;
        }
        cur_empty = false;
        match c {
            '*' => {
                cur.tag = Some("*".into());
                i += 1;
            }
            '#' => {
                i += 1;
                cur.id = Some(ident(&chars, &mut i));
            }
            '.' => {
                i += 1;
                cur.classes.push(ident(&chars, &mut i));
            }
            '[' => {
                let end = chars[i..].iter().position(|c| *c == ']').map_or(chars.len(), |e| i + e);
                let inner: String = chars[i + 1..end].iter().collect();
                let (name, val) = match inner.find('=') {
                    Some(eq) => {
                        let name = inner[..eq].trim_end_matches(['~', '|', '^', '$', '*']).trim().to_ascii_lowercase();
                        let v = inner[eq + 1..].trim().trim_matches(['"', '\'']).to_string();
                        // Only exact match supported; other operators are treated as presence.
                        if inner[..eq].ends_with(['~', '|', '^', '$', '*']) {
                            (name, None)
                        } else {
                            (name, Some(v))
                        }
                    }
                    None => (inner.trim().to_ascii_lowercase(), None),
                };
                cur.attrs.push((name, val));
                i = end + 1;
            }
            ':' => {
                i += 1;
                if i < chars.len() && chars[i] == ':' {
                    i += 1;
                    cur.pseudo_element = true;
                }
                let name = ident(&chars, &mut i).to_ascii_lowercase();
                let mut arg = String::new();
                if i < chars.len() && chars[i] == '(' {
                    let mut depth = 0;
                    let start = i;
                    while i < chars.len() {
                        if chars[i] == '(' {
                            depth += 1;
                        } else if chars[i] == ')' {
                            depth -= 1;
                            if depth == 0 {
                                i += 1;
                                break;
                            }
                        }
                        i += 1;
                    }
                    arg = chars[start..i].iter().collect();
                }
                if matches!(name.as_str(), "before" | "after" | "first-line" | "first-letter" | "placeholder" | "selection" | "marker") {
                    cur.pseudo_element = true;
                    cur.pseudo_name = Some(name.clone());
                } else if cur.pseudo_element {
                    // `::-webkit-…` and other vendor pseudo elements.
                    cur.pseudo_name = Some(name.clone());
                } else {
                    cur.pseudo_classes.push(format!("{name}{arg}"));
                }
            }
            c if c.is_alphanumeric() || c == '-' || c == '_' => {
                cur.tag = Some(ident(&chars, &mut i).to_ascii_lowercase());
            }
            _ => return None,
        }
    }
    if !cur_empty {
        parts.push((cur, pending.take()));
    }
    if parts.is_empty() {
        return None;
    }
    Some(Selector { parts })
}

fn matches_compound(doc: &Document, id: NodeId, c: &Compound) -> bool {
    if c.pseudo_element {
        return false;
    }
    let Some(el) = doc.element(id) else { return false };
    if let Some(t) = &c.tag {
        if t != "*" && *t != el.tag {
            return false;
        }
    }
    if let Some(want) = &c.id {
        if el.id() != Some(want.as_str()) {
            return false;
        }
    }
    if !c.classes.iter().all(|cl| el.has_class(cl)) {
        return false;
    }
    for (name, val) in &c.attrs {
        match (el.attr(name), val) {
            (None, _) => return false,
            (Some(v), Some(want)) if v != want => return false,
            _ => {}
        }
    }
    for p in &c.pseudo_classes {
        let ok = match p.as_str() {
            "first-child" => prev_element(doc, id).is_none(),
            "last-child" => next_element(doc, id).is_none(),
            "only-child" => prev_element(doc, id).is_none() && next_element(doc, id).is_none(),
            "root" => doc.tag(id) == Some("html"),
            "empty" => doc.children(id).is_empty(),
            "link" | "any-link" => el.tag == "a" && el.attr("href").is_some(),
            p if p.starts_with("nth-child(") => {
                let arg = p.trim_start_matches("nth-child(").trim_end_matches(')').trim();
                let idx = element_index(doc, id) + 1;
                nth_matches(arg, idx)
            }
            p if p.starts_with("not(") => {
                let arg = &p[4..p.len() - 1];
                !parse_selector_list(arg).iter().any(|s| matches(doc, id, s))
            }
            p if p.starts_with("is(") || p.starts_with("where(") => {
                let start = p.find('(').unwrap() + 1;
                let arg = &p[start..p.len() - 1];
                parse_selector_list(arg).iter().any(|s| matches(doc, id, s))
            }
            // Dynamic states never match in the static design view.
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

fn nth_matches(arg: &str, idx: usize) -> bool {
    let idx = idx as i64;
    match arg {
        "odd" => idx % 2 == 1,
        "even" => idx % 2 == 0,
        a => {
            let a = a.replace(' ', "");
            if let Some(npos) = a.find('n') {
                let step: i64 = match &a[..npos] {
                    "" | "+" => 1,
                    "-" => -1,
                    s => s.parse().unwrap_or(0),
                };
                let offset: i64 = a[npos + 1..].parse().unwrap_or(0);
                if step == 0 {
                    return idx == offset;
                }
                let k = (idx - offset) as f64 / step as f64;
                k >= 0.0 && k.fract() == 0.0
            } else {
                a.parse::<i64>().map_or(false, |n| n == idx)
            }
        }
    }
}

fn element_index(doc: &Document, id: NodeId) -> usize {
    let Some(p) = doc.parent(id) else { return 0 };
    doc.element_children(p).position(|c| c == id).unwrap_or(0)
}

fn prev_element(doc: &Document, id: NodeId) -> Option<NodeId> {
    let p = doc.parent(id)?;
    let mut prev = None;
    for c in doc.element_children(p) {
        if c == id {
            return prev;
        }
        prev = Some(c);
    }
    None
}

fn next_element(doc: &Document, id: NodeId) -> Option<NodeId> {
    let p = doc.parent(id)?;
    let mut it = doc.element_children(p).skip_while(|c| *c != id);
    it.next();
    it.next()
}

pub fn matches(doc: &Document, id: NodeId, sel: &Selector) -> bool {
    matches_from(doc, id, &sel.parts, sel.parts.len())
}

fn matches_from(doc: &Document, id: NodeId, parts: &[(Compound, Option<Combinator>)], n: usize) -> bool {
    let (compound, comb) = &parts[n - 1];
    if !matches_compound(doc, id, compound) {
        return false;
    }
    if n == 1 {
        return true;
    }
    match comb.unwrap_or(Combinator::Descendant) {
        Combinator::Child => doc.parent(id).map_or(false, |p| matches_from(doc, p, parts, n - 1)),
        Combinator::Descendant => doc.ancestors(id).any(|a| matches_from(doc, a, parts, n - 1)),
        Combinator::Adjacent => prev_element(doc, id).map_or(false, |p| matches_from(doc, p, parts, n - 1)),
        Combinator::Sibling => {
            let mut cur = prev_element(doc, id);
            while let Some(p) = cur {
                if matches_from(doc, p, parts, n - 1) {
                    return true;
                }
                cur = prev_element(doc, p);
            }
            false
        }
    }
}

/// Returns the highest specificity of the selectors in `list` that match, if any.
pub fn match_list(doc: &Document, id: NodeId, list: &[Selector]) -> Option<(u32, u32, u32)> {
    list.iter().filter(|s| matches(doc, id, s)).map(Selector::specificity).max()
}

// ---------------------------------------------------------------------------------------------
// Media queries
// ---------------------------------------------------------------------------------------------

/// Evaluates a media query for a viewport. Supports `screen`, `print`, `all`, `and`, `,`,
/// `not`, `min-width`, `max-width`, `min-height`, `max-height` and `orientation`.
pub fn media_matches(query: &str, width: f32, height: f32) -> bool {
    let q = query.to_ascii_lowercase();
    split_top_level(&q, ',').iter().any(|part| {
        let mut part = part.trim();
        let negate = part.starts_with("not ");
        if negate {
            part = part[4..].trim();
        }
        let part = part.strip_prefix("only ").unwrap_or(part);
        let mut ok = true;
        for cond in part.split(" and ") {
            let cond = cond.trim();
            if cond.is_empty() {
                continue;
            }
            let c = cond.trim_start_matches('(').trim_end_matches(')').trim();
            ok &= match c.split_once(':') {
                Some((feat, val)) => {
                    let feat = feat.trim();
                    let px = parse_media_length(val.trim());
                    match feat {
                        "min-width" => px.map_or(true, |v| width >= v),
                        "max-width" => px.map_or(true, |v| width <= v),
                        "min-height" => px.map_or(true, |v| height >= v),
                        "max-height" => px.map_or(true, |v| height <= v),
                        "orientation" => (val.trim() == "portrait") == (height >= width),
                        "prefers-color-scheme" => val.trim() == "light",
                        "prefers-reduced-motion" => val.trim() == "no-preference",
                        _ => true,
                    }
                }
                None => match c {
                    "screen" | "all" => true,
                    "print" | "speech" => false,
                    _ => true,
                },
            };
        }
        ok != negate
    })
}

/// A width at which media queries of a stylesheet switch.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breakpoint {
    /// The width in px where the layout changes.
    pub px: f32,
    /// `min-width` (applies from `px` up) or `max-width` (up to `px`).
    pub min: bool,
    /// How many rules depend on it.
    pub rules: usize,
}

/// Width breakpoints used by `@media` blocks of the given sheets, sorted by width.
pub fn breakpoints<'a>(sheets: impl IntoIterator<Item = &'a Stylesheet>) -> Vec<Breakpoint> {
    let mut out: Vec<Breakpoint> = Vec::new();
    for sheet in sheets {
        for item in &sheet.items {
            let Item::Media { query, rules } = item else { continue };
            let q = query.to_ascii_lowercase();
            for (feat, min) in [("min-width", true), ("max-width", false)] {
                let mut rest = q.as_str();
                while let Some(i) = rest.find(feat) {
                    rest = &rest[i + feat.len()..];
                    let val = rest.trim_start().strip_prefix(':').unwrap_or("");
                    let end = val.find(')').unwrap_or(val.len());
                    if let Some(px) = parse_media_length(&val[..end]) {
                        let px = (px * 100.0).round() / 100.0;
                        match out.iter_mut().find(|b| b.px == px && b.min == min) {
                            Some(b) => b.rules += rules.len(),
                            None => out.push(Breakpoint { px, min, rules: rules.len() }),
                        }
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.px.total_cmp(&b.px).then(a.min.cmp(&b.min)));
    out
}

fn parse_media_length(v: &str) -> Option<f32> {
    let v = v.trim();
    if let Some(n) = v.strip_suffix("px") {
        n.trim().parse().ok()
    } else if let Some(n) = v.strip_suffix("rem").or_else(|| v.strip_suffix("em")) {
        n.trim().parse::<f32>().ok().map(|x| x * 16.0)
    } else {
        v.parse().ok()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse_document;

    #[test]
    fn parse_and_write() {
        let src = "/* hi */ @import url(x.css);\nbody{margin:0;color:red !important}\n.a, .b > p { padding: 1px 2px; background: url('a;b.png') }\n@media (max-width: 600px) { .a { display:none } }\n@keyframes spin { from { opacity: 0 } to { opacity: 1 } }";
        let sheet = parse_stylesheet(src);
        assert_eq!(sheet.items.len(), 6, "{sheet:#?}");
        let rules = sheet.rules();
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0].2.get("color"), Some("red"));
        assert!(rules[0].2.declarations[1].important);
        assert_eq!(rules[1].2.get("background"), Some("url('a;b.png')"));
        assert_eq!(rules[2].1, Some("(max-width: 600px)"));
        let out = sheet.to_css();
        assert_eq!(parse_stylesheet(&out), sheet);
        assert!(out.contains("@keyframes spin"));
    }

    #[test]
    fn finds_breakpoints() {
        let s = parse_stylesheet("@media (min-width: 768px) { .a{x:1} .b{x:1} } @media screen and (max-width: 767.98px) { .c{x:1} } @media (min-width: 48em) { .d{x:1} } @media print { .e{x:1} }");
        let b = breakpoints([&s]);
        assert_eq!(b.len(), 2, "{b:?}");
        assert_eq!((b[0].px, b[0].min, b[0].rules), (767.98, false, 1));
        assert_eq!((b[1].px, b[1].min, b[1].rules), (768.0, true, 3));
    }

    #[test]
    fn selector_matching() {
        let doc = parse_document(r#"<div id="main" class="card big"><ul><li>a</li><li class="x">b</li></ul><p data-k="v">t</p></div>"#);
        let lis = doc.find_all(doc.root(), "li");
        let p = doc.find_first(doc.root(), "p").unwrap();
        let check = |sel: &str, id| match_list(&doc, id, &parse_selector_list(sel)).is_some();
        assert!(check("li", lis[0]));
        assert!(check("#main li", lis[0]));
        assert!(check("div.card > ul > li.x", lis[1]));
        assert!(!check("div > li", lis[0]));
        assert!(check("li:first-child", lis[0]));
        assert!(!check("li:first-child", lis[1]));
        assert!(check("li:nth-child(2n)", lis[1]));
        assert!(check("ul + p", p));
        assert!(check("[data-k=v]", p));
        assert!(check("p:not(.x)", p));
        assert!(!check("li::before", lis[0]));
        assert!(!check("a:hover", lis[0]));
        assert_eq!(parse_selector("#a .b c").unwrap().specificity(), (1, 1, 1));
    }

    #[test]
    fn media() {
        assert!(media_matches("(max-width: 600px)", 375.0, 800.0));
        assert!(!media_matches("screen and (max-width: 600px)", 1200.0, 800.0));
        assert!(media_matches("(min-width: 40em)", 1200.0, 800.0));
        assert!(!media_matches("print", 1200.0, 800.0));
    }

    #[test]
    fn edit_rules() {
        let mut s = parse_stylesheet(".a { color: red }");
        let r = s.add_rule(Rule::new(".b"), Some("(max-width: 600px)"));
        s.rule_mut(r).unwrap().set("color", "blue");
        let r2 = s.add_rule(Rule::new(".c"), Some("(max-width:  600px)"));
        assert_eq!(r2.item, r.item);
        s.rule_mut(RuleRef { item: 0, sub: None }).unwrap().set("color", "");
        assert!(s.rules()[0].2.declarations.is_empty());
        s.remove_rule(r);
        s.remove_rule(RuleRef { item: r.item, sub: Some(0) });
        assert_eq!(s.items.len(), 1);
    }
}
