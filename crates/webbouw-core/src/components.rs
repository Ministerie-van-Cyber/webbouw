//! Reusable components and master pages.
//!
//! Both are plain HTML with a few `data-wc-*` attributes, so pages stay
//! ordinary HTML files that any other tool can open:
//!
//! * `data-wc-component="card"` marks an instance of the component stored in
//!   `_components/card.html` in the site folder.
//! * `data-wc-editable="content"` marks an editable area: its content belongs
//!   to the page (or the component instance) and survives updates.
//! * `<html data-wc-master="master.html">` says a page was made from a master
//!   page; everything outside its editable areas follows the master.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::dom::{Document, NodeId};
use crate::html::{self, WriteOptions};

pub const COMPONENT_ATTR: &str = "data-wc-component";
pub const EDITABLE_ATTR: &str = "data-wc-editable";
pub const MASTER_ATTR: &str = "data-wc-master";
/// The folder (inside the site folder) that holds component definitions.
pub const COMPONENTS_DIR: &str = "_components";

/// A component definition on disk.
#[derive(Clone, Debug)]
pub struct Component {
    /// The slug used in `data-wc-component`; also the file stem.
    pub name: String,
    pub path: PathBuf,
    pub html: String,
}

/// Turns a display name into a file-safe slug ("Product card" → "product-card").
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    out.trim_end_matches('-').to_string()
}

pub fn components_dir(site: &Path) -> PathBuf {
    site.join(COMPONENTS_DIR)
}

/// Lists the components of a site, sorted by name.
pub fn list_components(site: &Path) -> Vec<Component> {
    let mut out = Vec::new();
    let Ok(rd) = std::fs::read_dir(components_dir(site)) else { return out };
    for e in rd.flatten() {
        let p = e.path();
        if p.extension().and_then(|x| x.to_str()) != Some("html") {
            continue;
        }
        let Some(name) = p.file_stem().map(|s| s.to_string_lossy().to_string()) else { continue };
        if let Ok(html) = std::fs::read_to_string(&p) {
            out.push(Component { name, path: p, html });
        }
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    out
}

/// Parses a component definition; returns the document and its root element.
pub fn parse_definition(src: &str) -> Option<(Document, NodeId)> {
    let (doc, roots) = html::parse_fragment(src);
    let root = roots.into_iter().find(|r| doc.is_element(*r))?;
    Some((doc, root))
}

/// The component an element is an instance of.
pub fn component_of(doc: &Document, id: NodeId) -> Option<&str> {
    doc.element(id)?.attr(COMPONENT_ATTR)
}

/// The nearest component instance containing `id` (or `id` itself).
pub fn instance_root(doc: &Document, id: NodeId) -> Option<NodeId> {
    std::iter::once(id).chain(doc.ancestors(id)).find(|n| component_of(doc, *n).is_some())
}

/// The editable area containing `id` (or `id` itself), with its name.
pub fn editable_area_of(doc: &Document, id: NodeId) -> Option<(NodeId, String)> {
    std::iter::once(id)
        .chain(doc.ancestors(id))
        .find_map(|n| doc.element(n)?.attr(EDITABLE_ATTR).map(|a| (n, a.to_string())))
}

/// Instances of a component (or of any component with `None`), in document order.
pub fn instances(doc: &Document, name: Option<&str>) -> Vec<NodeId> {
    doc.descendants(doc.root())
        .into_iter()
        .filter(|n| match component_of(doc, *n) {
            Some(c) => name.is_none_or(|w| w == c),
            None => false,
        })
        .collect()
}

/// The outermost editable areas below `root` (not counting `root` itself).
pub fn editable_areas(doc: &Document, root: NodeId) -> Vec<(String, NodeId)> {
    let mut out = Vec::new();
    fn walk(doc: &Document, n: NodeId, out: &mut Vec<(String, NodeId)>) {
        for c in doc.children(n) {
            if let Some(name) = doc.element(*c).and_then(|e| e.attr(EDITABLE_ATTR)) {
                out.push((name.to_string(), *c));
            } else {
                walk(doc, *c, out);
            }
        }
    }
    walk(doc, root, &mut out);
    out
}

/// Whether a page is a master page: it has editable areas of its own (outside
/// component instances) and was not itself made from a master.
pub fn is_master(doc: &Document) -> bool {
    let Some(html) = doc.html_element() else { return false };
    if doc.element(html).and_then(|e| e.attr(MASTER_ATTR)).is_some() {
        return false;
    }
    editable_areas(doc, html).iter().any(|(_, n)| instance_root(doc, *n).is_none())
}

/// The master a page was made from (the attribute value, relative to the page).
pub fn master_of(doc: &Document) -> Option<String> {
    let html = doc.html_element()?;
    doc.element(html)?.attr(MASTER_ATTR).map(|s| s.to_string())
}

/// Replaces `target` with a copy of `troot` from `template`, keeping the
/// content of the editable areas `target` has. Returns the new node.
pub fn merge(doc: &mut Document, target: NodeId, template: &Document, troot: NodeId) -> NodeId {
    // Take the page's content out of its editable areas first.
    let mut kept: HashMap<String, Vec<NodeId>> = HashMap::new();
    for (name, area) in editable_areas(doc, target) {
        if kept.contains_key(&name) {
            continue;
        }
        let kids = doc.children(area).to_vec();
        for k in &kids {
            doc.detach(*k);
        }
        kept.insert(name, kids);
    }
    let new = doc.import_subtree(template, troot);
    if let Some(parent) = doc.parent(target) {
        let idx = doc.index_in_parent(target).unwrap_or(0);
        doc.detach(target);
        doc.insert_at(parent, idx, new);
    }
    doc.remove(target);
    for (name, area) in editable_areas(doc, new) {
        let Some(kids) = kept.remove(&name) else { continue };
        for c in doc.children(area).to_vec() {
            doc.remove(c);
        }
        for k in kids {
            doc.append(area, k);
        }
    }
    // Content of areas the template no longer has is dropped.
    for kids in kept.into_values() {
        for k in kids {
            doc.remove(k);
        }
    }
    new
}

/// Replaces one instance by the definition, keeping its editable content and its id.
pub fn update_instance(doc: &mut Document, instance: NodeId, name: &str, def: &Document, droot: NodeId) -> NodeId {
    let id = doc.element(instance).and_then(|e| e.id()).map(|s| s.to_string());
    let new = merge(doc, instance, def, droot);
    if let Some(el) = doc.element_mut(new) {
        el.set_attr(COMPONENT_ATTR, name);
        match &id {
            Some(id) => el.set_attr("id", id),
            None => el.remove_attr("id"),
        }
    }
    new
}

/// Updates every instance of `name` in a document; returns how many changed.
pub fn update_instances(doc: &mut Document, name: &str, definition: &str) -> usize {
    let Some((def, droot)) = parse_definition(definition) else { return 0 };
    let mut changed = 0;
    for inst in instances(doc, Some(name)) {
        // An instance inside an instance that was already replaced is gone.
        if !doc.exists(inst) || doc.parent(inst).is_none() {
            continue;
        }
        let before = instance_signature(doc, inst);
        let new = update_instance(doc, inst, name, &def, droot);
        if instance_signature(doc, new) != before {
            changed += 1;
        }
    }
    changed
}

/// The HTML for a new component definition made from an element.
pub fn definition_from(doc: &Document, id: NodeId, name: &str) -> String {
    let mut copy = Document::new();
    let root = copy.root();
    let n = copy.import_subtree(doc, id);
    copy.append(root, n);
    if let Some(el) = copy.element_mut(n) {
        el.set_attr(COMPONENT_ATTR, name);
        el.remove_attr("id");
    }
    let mut out = html::write_node(&copy, n, &WriteOptions::default());
    out.push('\n');
    out
}

/// The structure of an instance with its editable content left out, used to
/// tell whether an instance still matches its definition.
pub fn instance_signature(doc: &Document, id: NodeId) -> String {
    let mut copy = Document::new();
    let root = copy.root();
    let n = copy.import_subtree(doc, id);
    copy.append(root, n);
    for (_, area) in editable_areas(&copy, n) {
        for c in copy.children(area).to_vec() {
            copy.remove(c);
        }
    }
    if let Some(el) = copy.element_mut(n) {
        el.remove_attr("id");
    }
    html::write_node(&copy, n, &WriteOptions { indent: String::new(), annotate_ids: false })
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Whether an instance differs from its definition outside its editable areas.
pub fn instance_differs(doc: &Document, instance: NodeId, definition: &str) -> bool {
    let Some((def, droot)) = parse_definition(definition) else { return false };
    instance_signature(doc, instance) != instance_signature(&def, droot)
}

/// Turns an instance into ordinary HTML.
pub fn detach_instance(doc: &mut Document, instance: NodeId) {
    if let Some(el) = doc.element_mut(instance) {
        el.remove_attr(COMPONENT_ATTR);
    }
}

/// Lays a page out like its master: everything outside the editable areas is
/// taken from the master; the page keeps its editable content, title and
/// description. `master_ref` is stored on the page.
pub fn apply_master(doc: &mut Document, master: &Document, master_ref: &str) -> bool {
    let (Some(page_html), Some(master_html)) = (doc.html_element(), master.html_element()) else { return false };
    let title = doc.title();
    let desc = meta_description(doc);
    let lang = doc.element(page_html).and_then(|e| e.attr("lang")).map(|s| s.to_string());
    let new = merge(doc, page_html, master, master_html);
    if let Some(el) = doc.element_mut(new) {
        el.set_attr(MASTER_ATTR, master_ref);
        if let Some(l) = lang {
            el.set_attr("lang", &l);
        }
    }
    if let Some(t) = title {
        if let Some(tn) = doc.find_first(doc.root(), "title") {
            doc.set_text_content(tn, &t);
        }
    }
    if let Some(d) = desc {
        set_meta_description(doc, &d);
    }
    true
}

fn meta_description(doc: &Document) -> Option<String> {
    let head = doc.head()?;
    doc.find_all(head, "meta").into_iter().find_map(|m| {
        let e = doc.element(m)?;
        (e.attr("name")? == "description").then(|| e.attr("content").unwrap_or_default().to_string())
    })
}

fn set_meta_description(doc: &mut Document, text: &str) {
    let Some(head) = doc.head() else { return };
    let existing = doc.find_all(head, "meta").into_iter().find(|m| doc.element(*m).and_then(|e| e.attr("name")) == Some("description"));
    let m = match existing {
        Some(m) => m,
        None => {
            let m = doc.create_element("meta");
            doc.append(head, m);
            if let Some(e) = doc.element_mut(m) {
                e.set_attr("name", "description");
            }
            m
        }
    };
    if let Some(e) = doc.element_mut(m) {
        e.set_attr("content", text);
    }
}

/// A path from `from_dir` to `to`, with forward slashes, for links between pages.
pub fn relative_path(from_dir: &Path, to: &Path) -> String {
    let from: Vec<_> = from_dir.components().collect();
    let target: Vec<_> = to.components().collect();
    let common = from.iter().zip(&target).take_while(|(a, b)| a == b).count();
    let mut parts: Vec<String> = Vec::new();
    for _ in common..from.len() {
        parts.push("..".into());
    }
    for c in &target[common..] {
        parts.push(c.as_os_str().to_string_lossy().to_string());
    }
    parts.join("/")
}

/// Rewrites relative links (href, src, srcset, poster) in `doc`, made for a page
/// in `from_dir`, so they work from `to_dir`.
pub fn rebase_links(doc: &mut Document, from_dir: &Path, to_dir: &Path) {
    if from_dir == to_dir {
        return;
    }
    for n in doc.descendants(doc.root()) {
        let Some(el) = doc.element_mut(n) else { continue };
        for (name, value) in el.attrs.iter_mut() {
            if !matches!(name.as_str(), "href" | "src" | "poster") {
                continue;
            }
            let v = value.trim();
            if v.is_empty() || v.starts_with('#') || v.starts_with('/') || v.contains(':') {
                continue;
            }
            let (path, rest) = match v.find(['?', '#']) {
                Some(i) => (&v[..i], &v[i..]),
                None => (v, ""),
            };
            let abs = normalize(&from_dir.join(path));
            *value = format!("{}{}", relative_path(&normalize(to_dir), &abs), rest);
        }
    }
}

fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                out.pop();
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body_html(doc: &Document) -> String {
        html::write_inner(doc, doc.body().unwrap()).split_whitespace().collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Product card"), "product-card");
        assert_eq!(slug("  Hero!! v2 "), "hero-v2");
    }

    #[test]
    fn component_update_keeps_editable_content() {
        let mut doc = html::parse_document(
            r#"<html><body>
            <div class="card" data-wc-component="card" id="first"><h3 data-wc-editable="title">One</h3><p>old</p></div>
            <div class="card" data-wc-component="card"><h3 data-wc-editable="title">Two</h3><p>old</p></div>
            </body></html>"#,
        );
        let def = r##"<article class="card big" data-wc-component="card"><h3 data-wc-editable="title">Title</h3><p>new</p><a href="#">More</a></article>"##;
        assert_eq!(update_instances(&mut doc, "card", def), 2);
        let b = body_html(&doc);
        assert!(b.contains(r#"<article class="card big" data-wc-component="card" id="first"><h3 data-wc-editable="title">One</h3><p>new</p>"#), "{b}");
        assert!(b.contains(">Two</h3><p>new</p><a href=\"#\">More</a></article>"), "{b}");
        // Already up to date: nothing changes.
        assert_eq!(update_instances(&mut doc, "card", def), 0);
        let inst = instances(&doc, Some("card"))[0];
        assert!(!instance_differs(&doc, inst, def));
        let p = doc.find_first(inst, "p").unwrap();
        doc.set_text_content(p, "changed");
        assert!(instance_differs(&doc, inst, def));
        // Editable content does not count as a difference.
        let h = doc.find_first(inst, "h3").unwrap();
        doc.set_text_content(h, "Another title");
        let d2 = definition_from(&doc, inst, "card");
        assert!(!d2.contains("id="));
        assert!(!instance_differs(&doc, inst, &d2));
    }

    #[test]
    fn master_pages() {
        let master = html::parse_document(
            r#"<html lang="en"><head><title>Master</title><link rel="stylesheet" href="site.css"></head><body>
            <nav>New menu</nav><main data-wc-editable="main"><p>Content goes here</p></main><footer>New footer</footer></body></html>"#,
        );
        let mut page = html::parse_document(
            r#"<html lang="nl" data-wc-master="master.html"><head><title>About us</title><meta name="description" content="About"></head><body>
            <nav>Old menu</nav><main data-wc-editable="main"><h1>About</h1></main><footer>Old</footer></body></html>"#,
        );
        assert!(is_master(&master));
        assert!(!is_master(&page));
        assert!(apply_master(&mut page, &master, "master.html"));
        let b = body_html(&page);
        assert!(b.contains("<nav>New menu</nav>"), "{b}");
        assert!(b.contains("<h1>About</h1>"), "{b}");
        assert!(b.contains("New footer"), "{b}");
        assert!(!b.contains("Content goes here"));
        assert_eq!(page.title().as_deref(), Some("About us"));
        assert_eq!(meta_description(&page).as_deref(), Some("About"));
        assert_eq!(master_of(&page).as_deref(), Some("master.html"));
        let html_el = page.html_element().unwrap();
        assert_eq!(page.element(html_el).unwrap().attr("lang"), Some("nl"));
        assert!(page.find_first(page.root(), "link").is_some());
    }

    #[test]
    fn links_are_rebased() {
        let mut doc = html::parse_document(r##"<html><body><a href="about.html#team">a</a><img src="img/x.png"><a href="https://x.org">x</a><a href="#top">t</a></body></html>"##);
        rebase_links(&mut doc, Path::new("/site"), Path::new("/site/blog"));
        let b = body_html(&doc);
        assert!(b.contains(r#"href="../about.html#team""#), "{b}");
        assert!(b.contains(r#"src="../img/x.png""#), "{b}");
        assert!(b.contains(r#"href="https://x.org""#));
        assert!(b.contains(r##"href="#top""##));
        assert_eq!(relative_path(Path::new("/a/b"), Path::new("/a/c/d.html")), "../c/d.html");
    }
}
