//! A forgiving HTML parser and a pretty-printing serializer.
//!
//! The parser is not a full HTML5 tree builder, but it handles the things real world
//! hand-written pages do: void elements, raw text elements, implied end tags for `p`, `li`,
//! table parts, unquoted attributes, entities and stray end tags.

use crate::dom::{is_void, Document, Element, NodeId, NodeKind};

const RAW_TEXT: &[&str] = &["script", "style", "textarea", "title", "xmp"];

pub const INLINE_TAGS: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "br", "cite", "code", "data", "dfn", "em", "i", "kbd", "mark",
    "q", "s", "samp", "small", "span", "strong", "sub", "sup", "time", "u", "var", "wbr", "del",
    "ins", "label", "img", "button", "input", "select", "textarea", "svg", "picture", "output",
];

pub fn is_inline_tag(tag: &str) -> bool {
    INLINE_TAGS.contains(&tag)
}

/// Tags whose start implicitly closes an open `<p>`.
const CLOSES_P: &[&str] = &[
    "address", "article", "aside", "blockquote", "details", "div", "dl", "fieldset", "figcaption",
    "figure", "footer", "form", "h1", "h2", "h3", "h4", "h5", "h6", "header", "hgroup", "hr", "main",
    "menu", "nav", "ol", "p", "pre", "section", "table", "ul",
];

pub fn parse_document(src: &str) -> Document {
    let mut doc = Document::new();
    let root = doc.root();
    Parser::new(src, &mut doc).run(root);
    doc
}

/// Parses an HTML fragment; the returned nodes are children of the document root.
pub fn parse_fragment(src: &str) -> (Document, Vec<NodeId>) {
    let doc = parse_document(src);
    let kids = doc
        .children(doc.root())
        .iter()
        .copied()
        .filter(|c| !matches!(&doc.node(*c).kind, NodeKind::Text(t) if t.trim().is_empty()))
        .collect();
    (doc, kids)
}

struct Parser<'a> {
    src: &'a str,
    pos: usize,
    doc: &'a mut Document,
}

impl<'a> Parser<'a> {
    fn new(src: &'a str, doc: &'a mut Document) -> Self {
        Self { src, pos: 0, doc }
    }

    fn rest(&self) -> &'a str {
        &self.src[self.pos..]
    }

    fn run(&mut self, root: NodeId) {
        let mut stack: Vec<NodeId> = vec![root];
        while self.pos < self.src.len() {
            let rest = self.rest();
            if rest.starts_with("<!--") {
                let end = rest[4..].find("-->").map_or(rest.len(), |i| i + 4);
                let text = &rest[4..end];
                let c = self.doc.create(NodeKind::Comment(text.to_string()));
                self.doc.append(*stack.last().unwrap(), c);
                self.pos += (end + 3).min(rest.len());
            } else if rest.starts_with("<!") || rest.starts_with("<?") {
                let end = rest.find('>').unwrap_or(rest.len() - 1);
                let inner = rest[2..end].trim();
                if inner.len() >= 7 && inner[..7].eq_ignore_ascii_case("doctype") {
                    let d = self.doc.create(NodeKind::Doctype(inner[7..].trim().to_string()));
                    self.doc.append(*stack.last().unwrap(), d);
                }
                self.pos += end + 1;
            } else if rest.starts_with("</") {
                let end = rest.find('>').unwrap_or(rest.len() - 1);
                let name = rest[2..end].trim().to_ascii_lowercase();
                self.pos += end + 1;
                self.close(&mut stack, &name);
            } else if rest.starts_with('<')
                && rest[1..].chars().next().map_or(false, |c| c.is_ascii_alphabetic())
            {
                self.start_tag(&mut stack);
            } else {
                // Text up to next tag-ish '<'.
                let mut end = rest.len();
                let bytes = rest.as_bytes();
                let mut i = if rest.starts_with('<') { 1 } else { 0 };
                while i < bytes.len() {
                    if bytes[i] == b'<' {
                        let next = bytes.get(i + 1).copied().unwrap_or(b' ');
                        if next.is_ascii_alphabetic() || next == b'/' || next == b'!' || next == b'?' {
                            end = i;
                            break;
                        }
                    }
                    i += 1;
                }
                let text = decode_entities(&rest[..end]);
                self.pos += end;
                let parent = *stack.last().unwrap();
                // Merge adjacent text nodes.
                if let Some(last) = self.doc.children(parent).last().copied() {
                    if let NodeKind::Text(t) = &mut self.doc.node_mut(last).kind {
                        t.push_str(&text);
                        continue;
                    }
                }
                let t = self.doc.create(NodeKind::Text(text));
                self.doc.append(parent, t);
            }
        }
    }

    fn close(&self, stack: &mut Vec<NodeId>, name: &str) {
        if let Some(i) = stack.iter().rposition(|n| self.doc.tag(*n) == Some(name)) {
            if i > 0 {
                stack.truncate(i);
            }
        }
    }

    fn implied_close(&self, stack: &mut Vec<NodeId>, tag: &str) {
        let top_tag = |stack: &Vec<NodeId>| stack.last().and_then(|n| self.doc.tag(*n)).map(str::to_string);
        loop {
            let Some(top) = top_tag(stack) else { return };
            let close = match top.as_str() {
                "p" => CLOSES_P.contains(&tag),
                "li" => tag == "li",
                "dt" | "dd" => tag == "dt" || tag == "dd",
                "option" => tag == "option" || tag == "optgroup",
                "tr" => tag == "tr" || tag == "tbody" || tag == "thead" || tag == "tfoot",
                "td" | "th" => matches!(tag, "td" | "th" | "tr" | "tbody" | "thead" | "tfoot"),
                "thead" | "tbody" | "tfoot" => matches!(tag, "tbody" | "tfoot" | "thead"),
                "head" => !matches!(tag, "title" | "meta" | "link" | "style" | "script" | "base" | "noscript"),
                _ => false,
            };
            if close && stack.len() > 1 {
                stack.pop();
            } else {
                return;
            }
        }
    }

    fn start_tag(&mut self, stack: &mut Vec<NodeId>) {
        // Positioned at '<'.
        let bytes = self.src.as_bytes();
        let mut i = self.pos + 1;
        let name_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' && bytes[i] != b'/' {
            i += 1;
        }
        let tag = self.src[name_start..i].to_ascii_lowercase();
        let mut el = Element { tag: tag.clone(), attrs: Vec::new() };
        let mut self_closing = false;
        // Attributes.
        loop {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            match bytes[i] {
                b'>' => {
                    i += 1;
                    break;
                }
                b'/' => {
                    self_closing = true;
                    i += 1;
                    continue;
                }
                _ => {}
            }
            let an_start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'='
                && bytes[i] != b'>'
                && !(bytes[i] == b'/' && bytes.get(i + 1) == Some(&b'>'))
            {
                i += 1;
            }
            let name = self.src[an_start..i].to_ascii_lowercase();
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            let mut value = String::new();
            if i < bytes.len() && bytes[i] == b'=' {
                i += 1;
                while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                    i += 1;
                }
                if i < bytes.len() && (bytes[i] == b'"' || bytes[i] == b'\'') {
                    let q = bytes[i];
                    i += 1;
                    let vs = i;
                    while i < bytes.len() && bytes[i] != q {
                        i += 1;
                    }
                    value = decode_entities(&self.src[vs..i]);
                    i = (i + 1).min(bytes.len());
                } else {
                    let vs = i;
                    while i < bytes.len() && !bytes[i].is_ascii_whitespace() && bytes[i] != b'>' {
                        i += 1;
                    }
                    value = decode_entities(&self.src[vs..i]);
                }
            }
            if !name.is_empty() && el.attr(&name).is_none() {
                el.attrs.push((name, value));
            } else if name.is_empty() {
                i += 1;
            }
        }
        self.pos = i;
        self_closing = self_closing && !is_void(&tag);
        let _ = self_closing;

        self.implied_close(stack, &tag);
        let parent = *stack.last().unwrap();
        let id = self.doc.create(NodeKind::Element(el));
        self.doc.append(parent, id);

        if is_void(&tag) {
            return;
        }
        if self_closing_allowed(&tag) && self.src[..self.pos].ends_with("/>") {
            return;
        }
        if RAW_TEXT.contains(&tag.as_str()) {
            let rest = self.rest();
            let lower = rest.to_ascii_lowercase();
            let close = format!("</{tag}");
            let end = lower.find(&close).unwrap_or(rest.len());
            let raw = &rest[..end];
            if !raw.is_empty() {
                let text = if tag == "textarea" || tag == "title" { decode_entities(raw) } else { raw.to_string() };
                let t = self.doc.create(NodeKind::Text(text));
                self.doc.append(id, t);
            }
            self.pos += end;
            if self.pos < self.src.len() {
                let gt = self.rest().find('>').map_or(self.rest().len(), |g| g + 1);
                self.pos += gt;
            }
            return;
        }
        stack.push(id);
    }
}

/// SVG children are commonly written as self closing (`<path ... />`).
fn self_closing_allowed(tag: &str) -> bool {
    matches!(
        tag,
        "path" | "circle" | "rect" | "line" | "polyline" | "polygon" | "ellipse" | "use" | "stop"
    )
}

pub fn decode_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let end = rest[1..].find(|c: char| c == ';' || c == '&' || c.is_whitespace() || c == '<').map(|e| e + 1);
        let decoded = match end {
            Some(e) if rest.as_bytes()[e] == b';' => {
                let ent = &rest[1..e];
                let ch = if let Some(num) = ent.strip_prefix('#') {
                    let v = if let Some(hex) = num.strip_prefix('x').or_else(|| num.strip_prefix('X')) {
                        u32::from_str_radix(hex, 16).ok()
                    } else {
                        num.parse().ok()
                    };
                    v.and_then(char::from_u32).map(|c| c.to_string())
                } else {
                    named_entity(ent).map(str::to_string)
                };
                ch.map(|c| (c, e + 1))
            }
            _ => None,
        };
        match decoded {
            Some((c, len)) => {
                out.push_str(&c);
                rest = &rest[len..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn named_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "hellip" => "…",
        "mdash" => "—",
        "ndash" => "–",
        "laquo" => "«",
        "raquo" => "»",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "bull" => "•",
        "middot" => "·",
        "euro" => "€",
        "pound" => "£",
        "yen" => "¥",
        "times" => "×",
        "divide" => "÷",
        "deg" => "°",
        "larr" => "←",
        "rarr" => "→",
        "uarr" => "↑",
        "darr" => "↓",
        "hearts" => "♥",
        "star" => "☆",
        "check" => "✓",
        _ => return None,
    })
}

pub fn escape_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
    out
}

pub fn escape_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '"' => out.push_str("&quot;"),
            '\u{a0}' => out.push_str("&nbsp;"),
            c => out.push(c),
        }
    }
    out
}

#[derive(Clone, Debug)]
pub struct WriteOptions {
    pub indent: String,
    /// Adds `data-wc-id="N"` attributes so the live preview can map clicks back to nodes.
    pub annotate_ids: bool,
}

impl Default for WriteOptions {
    fn default() -> Self {
        Self { indent: "  ".into(), annotate_ids: false }
    }
}

pub fn write_document(doc: &Document, opts: &WriteOptions) -> String {
    let mut w = Writer { doc, opts, out: String::new() };
    for c in doc.children(doc.root()) {
        w.block_child(*c, 0);
    }
    let mut out = w.out.trim_start().to_string();
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Serializes a single node (outer HTML), pretty printed.
pub fn write_node(doc: &Document, id: NodeId, opts: &WriteOptions) -> String {
    let mut w = Writer { doc, opts, out: String::new() };
    if id == doc.root() {
        return write_document(doc, opts);
    }
    w.block_child(id, 0);
    w.out.trim().to_string()
}

/// Serializes the children of a node (inner HTML) without pretty printing.
pub fn write_inner(doc: &Document, id: NodeId) -> String {
    let opts = WriteOptions::default();
    let mut w = Writer { doc, opts: &opts, out: String::new() };
    for c in doc.children(id) {
        w.inline_node(*c);
    }
    w.out
}

struct Writer<'a> {
    doc: &'a Document,
    opts: &'a WriteOptions,
    out: String,
}

impl Writer<'_> {
    fn newline(&mut self, depth: usize) {
        self.out.push('\n');
        for _ in 0..depth {
            self.out.push_str(&self.opts.indent);
        }
    }

    fn open_tag(&mut self, id: NodeId, el: &Element) {
        self.out.push('<');
        self.out.push_str(&el.tag);
        for (k, v) in &el.attrs {
            self.out.push(' ');
            self.out.push_str(k);
            if !v.is_empty() || !is_boolean_attr(k) {
                self.out.push_str("=\"");
                self.out.push_str(&escape_attr(v));
                self.out.push('"');
            }
        }
        if self.opts.annotate_ids {
            self.out.push_str(&format!(" data-wc-id=\"{}\"", id.0));
        }
        self.out.push('>');
    }

    fn close_tag(&mut self, el: &Element) {
        self.out.push_str("</");
        self.out.push_str(&el.tag);
        self.out.push('>');
    }

    /// True if children should be written on one line, preserving whitespace.
    fn inline_children(&self, id: NodeId) -> bool {
        let tag = self.doc.tag(id).unwrap_or("");
        if matches!(tag, "pre" | "textarea" | "script" | "style" | "title") {
            return true;
        }
        let kids = self.doc.children(id);
        let has_text = kids.iter().any(|c| matches!(&self.doc.node(*c).kind, NodeKind::Text(t) if !t.trim().is_empty()));
        if has_text {
            return true;
        }
        let mut any_el = false;
        for c in kids {
            if let NodeKind::Element(e) = &self.doc.node(*c).kind {
                any_el = true;
                if !is_inline_tag(&e.tag) {
                    return false;
                }
            }
        }
        any_el
    }

    fn block_child(&mut self, id: NodeId, depth: usize) {
        match &self.doc.node(id).kind {
            NodeKind::Document => {}
            NodeKind::Doctype(d) => {
                self.newline(depth);
                self.out.push_str(&format!("<!DOCTYPE {}>", if d.is_empty() { "html" } else { d }));
            }
            NodeKind::Comment(c) => {
                self.newline(depth);
                self.out.push_str(&format!("<!--{c}-->"));
            }
            NodeKind::Text(t) => {
                let t = t.trim();
                if !t.is_empty() {
                    self.newline(depth);
                    self.out.push_str(&escape_text(&collapse_ws(t)));
                }
            }
            NodeKind::Element(el) => {
                self.newline(depth);
                self.open_tag(id, el);
                if is_void(&el.tag) {
                    return;
                }
                let tag = el.tag.as_str();
                if matches!(tag, "script" | "style") {
                    let raw = self.doc.text_content(id);
                    let trimmed = raw.trim_end();
                    let trimmed = match trimmed.find(|c: char| !c.is_whitespace()) {
                        Some(first) => {
                            let line_start = trimmed[..first].rfind('\n').map_or(0, |i| i + 1);
                            &trimmed[line_start..]
                        }
                        None => "",
                    };
                    if trimmed.trim().is_empty() {
                        self.close_tag(el);
                        return;
                    }
                    // Re-indent raw content block.
                    let lines: Vec<&str> = trimmed.lines().collect();
                    let min_indent = lines
                        .iter()
                        .filter(|l| !l.trim().is_empty())
                        .map(|l| l.len() - l.trim_start().len())
                        .min()
                        .unwrap_or(0);
                    for l in lines {
                        if l.trim().is_empty() {
                            self.out.push('\n');
                        } else {
                            self.newline(depth + 1);
                            self.out.push_str(&l[min_indent.min(l.len() - l.trim_start().len())..]);
                        }
                    }
                    self.newline(depth);
                    self.close_tag(el);
                    return;
                }
                if self.inline_children(id) {
                    let preserve = matches!(tag, "pre" | "textarea" | "title");
                    let kids = self.doc.children(id).to_vec();
                    let n = kids.len();
                    for (i, c) in kids.into_iter().enumerate() {
                        if preserve {
                            self.raw_node(c);
                        } else {
                            self.inline_node_trimmed(c, i == 0, i + 1 == n);
                        }
                    }
                    self.close_tag(el);
                } else {
                    let kids = self.doc.children(id).to_vec();
                    let has_content = kids.iter().any(|c| match &self.doc.node(*c).kind {
                        NodeKind::Text(t) => !t.trim().is_empty(),
                        _ => true,
                    });
                    for c in kids {
                        self.block_child(c, depth + 1);
                    }
                    if has_content {
                        self.newline(depth);
                    }
                    self.close_tag(el);
                }
            }
        }
    }

    fn inline_node_trimmed(&mut self, id: NodeId, first: bool, last: bool) {
        if let NodeKind::Text(t) = &self.doc.node(id).kind {
            let mut s = collapse_ws(t);
            if first {
                s = s.trim_start().to_string();
            }
            if last {
                s = s.trim_end().to_string();
            }
            self.out.push_str(&escape_text(&s));
        } else {
            self.inline_node(id);
        }
    }

    fn raw_node(&mut self, id: NodeId) {
        match &self.doc.node(id).kind {
            NodeKind::Text(t) => self.out.push_str(&escape_text(t)),
            _ => self.inline_node(id),
        }
    }

    fn inline_node(&mut self, id: NodeId) {
        match &self.doc.node(id).kind {
            NodeKind::Document | NodeKind::Doctype(_) => {}
            NodeKind::Comment(c) => self.out.push_str(&format!("<!--{c}-->")),
            NodeKind::Text(t) => {
                let parent_tag = self.doc.parent(id).and_then(|p| self.doc.tag(p)).unwrap_or("");
                if matches!(parent_tag, "script" | "style") {
                    self.out.push_str(t);
                } else if matches!(parent_tag, "pre" | "textarea") {
                    self.out.push_str(&escape_text(t));
                } else {
                    self.out.push_str(&escape_text(&collapse_ws(t)));
                }
            }
            NodeKind::Element(el) => {
                self.open_tag(id, el);
                if is_void(&el.tag) {
                    return;
                }
                for c in self.doc.children(id).to_vec() {
                    self.inline_node(c);
                }
                self.close_tag(el);
            }
        }
    }
}

fn is_boolean_attr(name: &str) -> bool {
    matches!(
        name,
        "checked" | "disabled" | "selected" | "readonly" | "required" | "multiple" | "autofocus"
            | "hidden" | "defer" | "async" | "novalidate" | "open" | "controls" | "autoplay" | "loop"
            | "muted" | "playsinline" | "allowfullscreen" | "itemscope"
    )
}

pub fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut last_ws = false;
    for c in s.chars() {
        if c.is_ascii_whitespace() {
            if !last_ws {
                out.push(' ');
            }
            last_ws = true;
        } else {
            out.push(c);
            last_ws = false;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_basic_document() {
        let src = "<!DOCTYPE html><html><head><title>Hi &amp; bye</title></head><body><p class=lead>Hello <b>world</b><p>Second<br>line</body></html>";
        let doc = parse_document(src);
        let body = doc.body().unwrap();
        let ps: Vec<_> = doc.element_children(body).collect();
        assert_eq!(ps.len(), 2, "implied </p>");
        assert_eq!(doc.element(ps[0]).unwrap().attr("class"), Some("lead"));
        assert_eq!(doc.title().as_deref(), Some("Hi & bye"));
        let out = write_document(&doc, &WriteOptions::default());
        assert!(out.starts_with("<!DOCTYPE html>"));
        assert!(out.contains("<p class=\"lead\">Hello <b>world</b></p>"), "{out}");
        assert!(out.contains("Second<br>line"));
    }

    #[test]
    fn roundtrip_is_stable() {
        let src = r#"<!DOCTYPE html>
<html lang="en">
  <head>
    <meta charset="utf-8">
    <style>
      body { color: red; }
    </style>
  </head>
  <body>
    <ul>
      <li>One
      <li>Two
    </ul>
    <script>if (a < b && c) { go(); }</script>
    <pre>  keep
   this</pre>
    <input type="checkbox" checked>
  </body>
</html>"#;
        let doc = parse_document(src);
        let once = write_document(&doc, &WriteOptions::default());
        let twice = write_document(&parse_document(&once), &WriteOptions::default());
        assert_eq!(once, twice);
        assert!(once.contains("if (a < b && c)"));
        assert!(once.contains("<pre>  keep\n   this</pre>"));
        assert!(once.contains("<input type=\"checkbox\" checked>"));
        assert!(once.contains("<li>One</li>"));
    }

    #[test]
    fn fragment_and_structure() {
        let (doc, kids) = parse_fragment("<section><h2>Title</h2></section>\n<p>x</p>");
        assert_eq!(kids.len(), 2);
        let mut d = parse_document("<h1>Bare</h1>");
        d.ensure_structure();
        let body = d.body().unwrap();
        assert_eq!(d.tag(d.element_children(body).next().unwrap()), Some("h1"));
        let _ = doc;
    }

    #[test]
    fn entities() {
        assert_eq!(decode_entities("a &lt; b &#65;&#x42; &nbsp;&unknown; & c"), "a < b AB \u{a0}&unknown; & c");
    }
}
