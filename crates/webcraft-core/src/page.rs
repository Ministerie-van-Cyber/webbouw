//! A page being edited: document, its stylesheets and undo history.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use crate::css::{self, Stylesheet};
use crate::dom::{Document, NodeId, NodeKind};
use crate::html::{self, WriteOptions};

#[derive(Clone, Debug)]
pub struct ExternalSheet {
    pub href: String,
    pub path: PathBuf,
    pub sheet: Stylesheet,
    pub dirty: bool,
    /// False if the file could not be read (e.g. a CDN url); such sheets are never written.
    pub local: bool,
}

/// Where a stylesheet comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SheetSource {
    /// A `<style>` element in the document.
    StyleElement(NodeId),
    /// Index into [`Page::externals`].
    External(usize),
}

#[derive(Clone, Debug)]
pub struct SheetInfo {
    pub source: SheetSource,
    pub sheet: Stylesheet,
    pub name: String,
}

#[derive(Clone)]
struct Snapshot {
    doc: Document,
    externals: Vec<Stylesheet>,
    label: String,
}

#[derive(Default)]
struct History {
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    last_key: Option<String>,
    last_time: Option<Instant>,
}

const MAX_HISTORY: usize = 300;

pub struct Page {
    pub path: Option<PathBuf>,
    pub doc: Document,
    pub externals: Vec<ExternalSheet>,
    pub dirty: bool,
    revision: u64,
    history: History,
    sheets_cache: Option<(u64, Vec<SheetInfo>)>,
}

impl Page {
    pub fn new(doc: Document) -> Self {
        let mut doc = doc;
        doc.ensure_structure();
        Self {
            path: None,
            doc,
            externals: Vec::new(),
            dirty: false,
            revision: 1,
            history: History::default(),
            sheets_cache: None,
        }
    }

    pub fn from_html(src: &str, path: Option<PathBuf>) -> Self {
        let mut page = Self::new(html::parse_document(src));
        page.path = path;
        page.load_externals();
        page
    }

    pub fn open(path: &Path) -> std::io::Result<Self> {
        let src = std::fs::read_to_string(path)?;
        Ok(Self::from_html(&src, Some(path.to_path_buf())))
    }

    pub fn base_dir(&self) -> Option<PathBuf> {
        self.path.as_ref().and_then(|p| p.parent().map(Path::to_path_buf))
    }

    pub fn display_name(&self) -> String {
        self.path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| f.to_string_lossy().to_string())
            .unwrap_or_else(|| "untitled.html".into())
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Call after any mutation (checkpoint first!).
    pub fn touch(&mut self) {
        self.revision += 1;
        self.dirty = true;
        self.sheets_cache = None;
    }

    /// Reads `<link rel="stylesheet" href="...">` files relative to the page.
    pub fn load_externals(&mut self) {
        let base = self.base_dir();
        let mut list = Vec::new();
        for id in self.doc.find_all(self.doc.root(), "link") {
            let el = self.doc.element(id).unwrap();
            if !el.attr("rel").unwrap_or("").to_ascii_lowercase().contains("stylesheet") {
                continue;
            }
            let Some(href) = el.attr("href") else { continue };
            if let Some(existing) = self.externals.iter().find(|e| e.href == href) {
                list.push(existing.clone());
                continue;
            }
            let remote = href.starts_with("http:") || href.starts_with("https:") || href.starts_with("//");
            let path = base.clone().unwrap_or_default().join(href.split(['?', '#']).next().unwrap_or(href));
            let (sheet, local) = if remote {
                (Stylesheet::default(), false)
            } else {
                match std::fs::read_to_string(&path) {
                    Ok(s) => (css::parse_stylesheet(&s), true),
                    Err(_) => (Stylesheet::default(), false),
                }
            };
            list.push(ExternalSheet { href: href.to_string(), path, sheet, dirty: false, local });
        }
        self.externals = list;
        self.sheets_cache = None;
    }

    /// All stylesheets in document (cascade) order.
    pub fn sheets(&mut self) -> &[SheetInfo] {
        if self.sheets_cache.as_ref().map_or(true, |(r, _)| *r != self.revision) {
            let mut out = Vec::new();
            for id in self.doc.descendants(self.doc.root()) {
                match self.doc.tag(id) {
                    Some("style") => {
                        let media = self.doc.element(id).and_then(|e| e.attr("media")).unwrap_or("");
                        if media.contains("print") {
                            continue;
                        }
                        let text = self.doc.text_content(id);
                        let n = out.iter().filter(|s: &&SheetInfo| matches!(s.source, SheetSource::StyleElement(_))).count();
                        out.push(SheetInfo {
                            source: SheetSource::StyleElement(id),
                            sheet: css::parse_stylesheet(&text),
                            name: format!("<style> #{}", n + 1),
                        });
                    }
                    Some("link") => {
                        let href = self.doc.element(id).and_then(|e| e.attr("href")).unwrap_or("");
                        if let Some(i) = self.externals.iter().position(|e| e.href == href) {
                            out.push(SheetInfo {
                                source: SheetSource::External(i),
                                sheet: self.externals[i].sheet.clone(),
                                name: href.to_string(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            self.sheets_cache = Some((self.revision, out));
        }
        &self.sheets_cache.as_ref().unwrap().1
    }

    /// Edits a stylesheet in place; caller must checkpoint before.
    pub fn edit_sheet(&mut self, source: SheetSource, f: impl FnOnce(&mut Stylesheet)) {
        match source {
            SheetSource::StyleElement(id) => {
                if !self.doc.exists(id) {
                    return;
                }
                let mut sheet = css::parse_stylesheet(&self.doc.text_content(id));
                f(&mut sheet);
                let text = format!("\n{}", sheet.to_css());
                self.doc.set_text_content(id, &text);
            }
            SheetSource::External(i) => {
                if let Some(ext) = self.externals.get_mut(i) {
                    f(&mut ext.sheet);
                    ext.dirty = true;
                }
            }
        }
        self.touch();
    }

    pub fn sheet_text(&mut self, source: SheetSource) -> String {
        match source {
            SheetSource::StyleElement(id) => self.doc.text_content(id).trim_matches('\n').to_string(),
            SheetSource::External(i) => self.externals.get(i).map(|e| e.sheet.to_css()).unwrap_or_default(),
        }
    }

    pub fn set_sheet_text(&mut self, source: SheetSource, text: &str) {
        match source {
            SheetSource::StyleElement(id) => {
                self.doc.set_text_content(id, &format!("\n{}\n", text.trim_end()));
            }
            SheetSource::External(i) => {
                if let Some(ext) = self.externals.get_mut(i) {
                    ext.sheet = css::parse_stylesheet(text);
                    ext.dirty = true;
                }
            }
        }
        self.touch();
    }

    /// The first `<style>` in the head, created if missing.
    pub fn ensure_style_element(&mut self) -> SheetSource {
        if let Some(s) = self.sheets().iter().rev().find(|s| matches!(s.source, SheetSource::StyleElement(_))) {
            return s.source;
        }
        let head = self.doc.head().expect("structure ensured");
        let style = self.doc.create_element("style");
        self.doc.append(head, style);
        self.touch();
        SheetSource::StyleElement(style)
    }

    // -----------------------------------------------------------------------------------------
    // Undo / redo
    // -----------------------------------------------------------------------------------------

    fn snapshot(&self, label: &str) -> Snapshot {
        Snapshot {
            doc: self.doc.clone(),
            externals: self.externals.iter().map(|e| e.sheet.clone()).collect(),
            label: label.to_string(),
        }
    }

    /// Records the current state so the next change can be undone.
    pub fn checkpoint(&mut self, label: &str) {
        self.history.last_key = None;
        self.push_undo(label);
    }

    /// Like [`checkpoint`] but merges repeated edits with the same key (e.g. typing).
    pub fn checkpoint_coalesce(&mut self, key: &str, label: &str) {
        let recent = self.history.last_time.map_or(false, |t| t.elapsed() < Duration::from_millis(1200));
        if recent && self.history.last_key.as_deref() == Some(key) {
            self.history.last_time = Some(Instant::now());
            return;
        }
        self.push_undo(label);
        self.history.last_key = Some(key.to_string());
    }

    fn push_undo(&mut self, label: &str) {
        let snap = self.snapshot(label);
        self.history.undo.push(snap);
        if self.history.undo.len() > MAX_HISTORY {
            self.history.undo.remove(0);
        }
        self.history.redo.clear();
        self.history.last_time = Some(Instant::now());
    }

    fn restore(&mut self, snap: Snapshot) {
        self.doc = snap.doc;
        for (ext, sheet) in self.externals.iter_mut().zip(snap.externals) {
            if ext.sheet != sheet {
                ext.dirty = true;
            }
            ext.sheet = sheet;
        }
        self.history.last_key = None;
        self.touch();
    }

    pub fn undo(&mut self) -> Option<String> {
        let snap = self.history.undo.pop()?;
        let label = snap.label.clone();
        let current = self.snapshot(&label);
        self.history.redo.push(current);
        self.restore(snap);
        Some(label)
    }

    pub fn redo(&mut self) -> Option<String> {
        let snap = self.history.redo.pop()?;
        let label = snap.label.clone();
        let current = self.snapshot(&label);
        self.history.undo.push(current);
        self.restore(snap);
        Some(label)
    }

    pub fn can_undo(&self) -> bool {
        !self.history.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.history.redo.is_empty()
    }

    pub fn undo_label(&self) -> Option<&str> {
        self.history.undo.last().map(|s| s.label.as_str())
    }

    pub fn redo_label(&self) -> Option<&str> {
        self.history.redo.last().map(|s| s.label.as_str())
    }

    // -----------------------------------------------------------------------------------------
    // Serialization
    // -----------------------------------------------------------------------------------------

    pub fn to_html(&self) -> String {
        html::write_document(&self.doc, &WriteOptions::default())
    }

    /// Saves the page (and modified local stylesheets). Returns written paths.
    pub fn save(&mut self) -> std::io::Result<Vec<PathBuf>> {
        let Some(path) = self.path.clone() else {
            return Err(std::io::Error::new(std::io::ErrorKind::Other, "page has no file path"));
        };
        let mut written = Vec::new();
        std::fs::write(&path, self.to_html())?;
        written.push(path);
        for ext in &mut self.externals {
            if ext.dirty && ext.local {
                std::fs::write(&ext.path, ext.sheet.to_css())?;
                ext.dirty = false;
                written.push(ext.path.clone());
            }
        }
        self.dirty = false;
        Ok(written)
    }

    pub fn save_as(&mut self, path: PathBuf) -> std::io::Result<Vec<PathBuf>> {
        let old_base = self.base_dir();
        self.path = Some(path);
        let new_base = self.base_dir();
        if old_base != new_base {
            // Stylesheets are written next to the new page location.
            if let Some(base) = &new_base {
                for ext in &mut self.externals {
                    if ext.local {
                        ext.path = base.join(&ext.href);
                        ext.dirty = true;
                        if let Some(dir) = ext.path.parent() {
                            std::fs::create_dir_all(dir)?;
                        }
                    }
                }
            }
        }
        self.save()
    }

    /// Replaces the document with re-parsed HTML (from the code editor).
    pub fn replace_html(&mut self, src: &str) {
        let mut doc = html::parse_document(src);
        doc.ensure_structure();
        self.doc = doc;
        self.load_externals();
        self.touch();
    }

    /// Replaces a single element by parsed HTML; returns the new nodes.
    pub fn replace_node_html(&mut self, id: NodeId, src: &str) -> Vec<NodeId> {
        let (frag, roots) = html::parse_fragment(src);
        let mut new_ids = Vec::new();
        for r in roots {
            let n = self.doc.import_subtree(&frag, r);
            self.doc.insert_before(id, n);
            new_ids.push(n);
        }
        self.doc.remove(id);
        self.touch();
        new_ids
    }

    /// Inserts an HTML snippet relative to `target`.
    pub fn insert_html(&mut self, src: &str, target: NodeId, position: InsertPosition) -> Vec<NodeId> {
        let (frag, roots) = html::parse_fragment(src);
        let mut new_ids = Vec::new();
        for r in roots {
            new_ids.push(self.doc.import_subtree(&frag, r));
        }
        self.place(&new_ids, target, position);
        self.touch();
        new_ids
    }

    /// Moves (or places freshly created) nodes relative to `target`.
    pub fn place(&mut self, nodes: &[NodeId], target: NodeId, position: InsertPosition) {
        let mut anchor = target;
        for (i, n) in nodes.iter().enumerate() {
            if self.doc.is_ancestor_of(*n, target) {
                continue; // can't move into itself
            }
            match (position, i) {
                (InsertPosition::Before, _) => self.doc.insert_before(target, *n),
                (InsertPosition::After, _) => {
                    self.doc.insert_after(anchor, *n);
                    anchor = *n;
                }
                (InsertPosition::Inside, _) => self.doc.append(target, *n),
                (InsertPosition::InsideStart, 0) => self.doc.insert_at(target, 0, *n),
                (InsertPosition::InsideStart, _) => {
                    self.doc.insert_after(anchor, *n);
                }
            }
            if position == InsertPosition::InsideStart {
                anchor = *n;
            }
        }
    }

    /// Checks whether `position` relative to `target` produces a valid tree.
    pub fn can_place(&self, node: Option<NodeId>, target: NodeId, position: InsertPosition) -> bool {
        if let Some(n) = node {
            if self.doc.is_ancestor_of(n, target) {
                return false;
            }
        }
        match position {
            InsertPosition::Inside | InsertPosition::InsideStart => match &self.doc.node(target).kind {
                NodeKind::Element(e) => !crate::dom::is_void(&e.tag) && !matches!(e.tag.as_str(), "script" | "style" | "textarea" | "title"),
                _ => false,
            },
            _ => {
                let p = self.doc.parent(target);
                p.is_some() && p != Some(self.doc.root()) && !matches!(self.doc.tag(target), Some("html" | "head" | "body"))
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InsertPosition {
    Before,
    After,
    Inside,
    InsideStart,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn undo_redo_and_styles() {
        let mut p = Page::from_html("<html><head><style>p{color:red}</style></head><body><p>a</p></body></html>", None);
        let body = p.doc.body().unwrap();
        p.checkpoint("insert");
        let ids = p.insert_html("<h1>Title</h1>", body, InsertPosition::InsideStart);
        assert_eq!(p.doc.tag(p.doc.element_children(body).next().unwrap()), Some("h1"));
        assert_eq!(ids.len(), 1);
        let src = p.sheets()[0].source;
        p.checkpoint("css");
        p.edit_sheet(src, |s| {
            s.add_rule(css::Rule { selector: "h1".into(), declarations: vec![css::Declaration::new("color", "blue")] }, None);
        });
        assert_eq!(p.sheets()[0].sheet.rules().len(), 2);
        assert_eq!(p.undo().as_deref(), Some("css"));
        assert_eq!(p.sheets()[0].sheet.rules().len(), 1);
        p.undo();
        assert_eq!(p.doc.tag(p.doc.element_children(body).next().unwrap()), Some("p"));
        p.redo();
        assert_eq!(p.doc.tag(p.doc.element_children(body).next().unwrap()), Some("h1"));
        assert!(p.can_redo());
    }

    #[test]
    fn coalescing() {
        let mut p = Page::from_html("<p>x</p>", None);
        p.checkpoint_coalesce("text", "typing");
        p.checkpoint_coalesce("text", "typing");
        p.checkpoint_coalesce("text", "typing");
        assert!(p.undo().is_some());
        assert!(!p.can_undo());
    }

    #[test]
    fn save_roundtrip() {
        let dir = std::env::temp_dir().join(format!("webcraft-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("site.css"), ".a { color: red }").unwrap();
        std::fs::write(dir.join("index.html"), r#"<link rel="stylesheet" href="site.css"><p class="a">x</p>"#).unwrap();
        let mut p = Page::open(&dir.join("index.html")).unwrap();
        assert_eq!(p.externals.len(), 1);
        assert!(p.externals[0].local);
        let src = p.sheets()[0].source;
        p.edit_sheet(src, |s| s.rules().len().eq(&1).then_some(()).unwrap());
        p.edit_sheet(src, |s| {
            let r = s.rules()[0].0;
            s.rule_mut(r).unwrap().set("color", "blue");
        });
        let written = p.save().unwrap();
        assert_eq!(written.len(), 2);
        assert!(std::fs::read_to_string(dir.join("site.css")).unwrap().contains("color: blue"));
        let html = std::fs::read_to_string(dir.join("index.html")).unwrap();
        assert!(html.contains("<link rel=\"stylesheet\" href=\"site.css\">"), "{html}");
        std::fs::remove_dir_all(dir).ok();
    }
}
