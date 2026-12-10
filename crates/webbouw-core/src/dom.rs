//! Arena based HTML document tree.
//!
//! Node ids are stable for the lifetime of a [`Document`] (and survive cloning),
//! which makes snapshot based undo/redo and selection tracking trivial.

use std::fmt;

#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub struct NodeId(pub u32);

impl fmt::Debug for NodeId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "#{}", self.0)
    }
}

impl NodeId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum NodeKind {
    Document,
    Doctype(String),
    Element(Element),
    Text(String),
    Comment(String),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Element {
    pub tag: String,
    pub attrs: Vec<(String, String)>,
}

impl Element {
    pub fn new(tag: &str) -> Self {
        Self { tag: tag.to_ascii_lowercase(), attrs: Vec::new() }
    }

    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v.as_str())
    }

    pub fn set_attr(&mut self, name: &str, value: &str) {
        if let Some(slot) = self.attrs.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name)) {
            slot.1 = value.to_string();
        } else {
            self.attrs.push((name.to_ascii_lowercase(), value.to_string()));
        }
    }

    pub fn remove_attr(&mut self, name: &str) {
        self.attrs.retain(|(k, _)| !k.eq_ignore_ascii_case(name));
    }

    pub fn id(&self) -> Option<&str> {
        self.attr("id").filter(|s| !s.is_empty())
    }

    pub fn classes(&self) -> impl Iterator<Item = &str> {
        self.attr("class").unwrap_or("").split_ascii_whitespace()
    }

    pub fn has_class(&self, class: &str) -> bool {
        self.classes().any(|c| c == class)
    }

    pub fn add_class(&mut self, class: &str) {
        if class.is_empty() || self.has_class(class) {
            return;
        }
        let mut list: Vec<String> = self.classes().map(str::to_string).collect();
        list.push(class.to_string());
        self.set_attr("class", &list.join(" "));
    }

    pub fn remove_class(&mut self, class: &str) {
        let list: Vec<String> = self.classes().filter(|c| *c != class).map(str::to_string).collect();
        if list.is_empty() {
            self.remove_attr("class");
        } else {
            self.set_attr("class", &list.join(" "));
        }
    }
}

#[derive(Clone, Debug)]
pub struct Node {
    pub kind: NodeKind,
    pub parent: Option<NodeId>,
    pub children: Vec<NodeId>,
}

#[derive(Clone, Debug)]
pub struct Document {
    nodes: Vec<Option<Node>>,
    root: NodeId,
}

impl Default for Document {
    fn default() -> Self {
        Self::new()
    }
}

pub const VOID_ELEMENTS: &[&str] = &[
    "area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "param", "source",
    "track", "wbr",
];

pub fn is_void(tag: &str) -> bool {
    VOID_ELEMENTS.contains(&tag)
}

impl Document {
    pub fn new() -> Self {
        let root = Node { kind: NodeKind::Document, parent: None, children: Vec::new() };
        Self { nodes: vec![Some(root)], root: NodeId(0) }
    }

    pub fn root(&self) -> NodeId {
        self.root
    }

    pub fn create(&mut self, kind: NodeKind) -> NodeId {
        let id = NodeId(self.nodes.len() as u32);
        self.nodes.push(Some(Node { kind, parent: None, children: Vec::new() }));
        id
    }

    pub fn create_element(&mut self, tag: &str) -> NodeId {
        self.create(NodeKind::Element(Element::new(tag)))
    }

    pub fn create_text(&mut self, text: &str) -> NodeId {
        self.create(NodeKind::Text(text.to_string()))
    }

    pub fn exists(&self, id: NodeId) -> bool {
        self.nodes.get(id.index()).map_or(false, Option::is_some)
    }

    pub fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id.index()).and_then(Option::as_ref)
    }

    pub fn node(&self, id: NodeId) -> &Node {
        self.get(id).expect("dangling node id")
    }

    pub fn node_mut(&mut self, id: NodeId) -> &mut Node {
        self.nodes[id.index()].as_mut().expect("dangling node id")
    }

    pub fn element(&self, id: NodeId) -> Option<&Element> {
        match &self.get(id)?.kind {
            NodeKind::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn element_mut(&mut self, id: NodeId) -> Option<&mut Element> {
        match &mut self.nodes.get_mut(id.index())?.as_mut()?.kind {
            NodeKind::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn tag(&self, id: NodeId) -> Option<&str> {
        self.element(id).map(|e| e.tag.as_str())
    }

    pub fn is_element(&self, id: NodeId) -> bool {
        self.element(id).is_some()
    }

    pub fn parent(&self, id: NodeId) -> Option<NodeId> {
        self.get(id)?.parent
    }

    pub fn children(&self, id: NodeId) -> &[NodeId] {
        self.get(id).map_or(&[], |n| n.children.as_slice())
    }

    pub fn element_children(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        self.children(id).iter().copied().filter(move |c| self.is_element(*c))
    }

    /// Every node id that is currently alive in the tree (attached to the root).
    pub fn descendants(&self, id: NodeId) -> Vec<NodeId> {
        let mut out = Vec::new();
        let mut stack = vec![id];
        while let Some(n) = stack.pop() {
            out.push(n);
            for c in self.children(n).iter().rev() {
                stack.push(*c);
            }
        }
        out
    }

    pub fn ancestors(&self, id: NodeId) -> impl Iterator<Item = NodeId> + '_ {
        std::iter::successors(self.parent(id), move |p| self.parent(*p))
    }

    pub fn is_ancestor_of(&self, ancestor: NodeId, node: NodeId) -> bool {
        ancestor == node || self.ancestors(node).any(|a| a == ancestor)
    }

    pub fn index_in_parent(&self, id: NodeId) -> Option<usize> {
        let p = self.parent(id)?;
        self.children(p).iter().position(|c| *c == id)
    }

    pub fn append(&mut self, parent: NodeId, child: NodeId) {
        self.detach(child);
        self.node_mut(child).parent = Some(parent);
        self.node_mut(parent).children.push(child);
    }

    pub fn insert_at(&mut self, parent: NodeId, index: usize, child: NodeId) {
        self.detach(child);
        self.node_mut(child).parent = Some(parent);
        let kids = &mut self.node_mut(parent).children;
        let index = index.min(kids.len());
        kids.insert(index, child);
    }

    pub fn insert_before(&mut self, reference: NodeId, child: NodeId) {
        if reference == child {
            return;
        }
        self.detach(child);
        let Some(parent) = self.parent(reference) else { return };
        let idx = self.index_in_parent(reference).unwrap_or(0);
        self.insert_at(parent, idx, child);
    }

    pub fn insert_after(&mut self, reference: NodeId, child: NodeId) {
        if reference == child {
            return;
        }
        self.detach(child);
        let Some(parent) = self.parent(reference) else { return };
        let idx = self.index_in_parent(reference).map_or(0, |i| i + 1);
        self.insert_at(parent, idx, child);
    }

    /// Removes the node from its parent but keeps it (and its subtree) in the arena.
    pub fn detach(&mut self, id: NodeId) {
        if let Some(parent) = self.parent(id) {
            self.node_mut(parent).children.retain(|c| *c != id);
            self.node_mut(id).parent = None;
        }
    }

    /// Detaches and frees the node and its whole subtree.
    pub fn remove(&mut self, id: NodeId) {
        if id == self.root {
            return;
        }
        self.detach(id);
        for n in self.descendants(id) {
            self.nodes[n.index()] = None;
        }
    }

    /// Deep-copies `id` (which may come from `src`) into this document; the copy is detached.
    pub fn import_subtree(&mut self, src: &Document, id: NodeId) -> NodeId {
        let kind = src.node(id).kind.clone();
        let new = self.create(kind);
        for c in src.children(id).to_vec() {
            let nc = self.import_subtree(src, c);
            self.append(new, nc);
        }
        new
    }

    pub fn duplicate(&mut self, id: NodeId) -> NodeId {
        let copy = self.clone();
        let new = self.import_subtree(&copy, id);
        if let Some(el) = self.element_mut(new) {
            // Ids must stay unique.
            if el.id().is_some() {
                el.remove_attr("id");
            }
        }
        new
    }

    /// Wraps `id` in a new element with the given tag; returns the wrapper.
    pub fn wrap(&mut self, id: NodeId, tag: &str) -> NodeId {
        let wrapper = self.create_element(tag);
        self.insert_before(id, wrapper);
        self.append(wrapper, id);
        wrapper
    }

    /// Replaces the element with its children.
    pub fn unwrap(&mut self, id: NodeId) {
        let Some(parent) = self.parent(id) else { return };
        let mut idx = self.index_in_parent(id).unwrap_or(0);
        for c in self.children(id).to_vec() {
            self.insert_at(parent, idx, c);
            idx += 1;
        }
        self.remove(id);
    }

    pub fn find_first(&self, from: NodeId, tag: &str) -> Option<NodeId> {
        self.descendants(from).into_iter().find(|n| self.tag(*n) == Some(tag))
    }

    pub fn find_all(&self, from: NodeId, tag: &str) -> Vec<NodeId> {
        self.descendants(from).into_iter().filter(|n| self.tag(*n) == Some(tag)).collect()
    }

    pub fn html_element(&self) -> Option<NodeId> {
        self.element_children(self.root).find(|c| self.tag(*c) == Some("html"))
    }

    pub fn head(&self) -> Option<NodeId> {
        self.find_first(self.root, "head")
    }

    pub fn body(&self) -> Option<NodeId> {
        self.find_first(self.root, "body")
    }

    /// Concatenated text content of a subtree.
    pub fn text_content(&self, id: NodeId) -> String {
        let mut s = String::new();
        for n in self.descendants(id) {
            if let NodeKind::Text(t) = &self.node(n).kind {
                s.push_str(t);
            }
        }
        s
    }

    /// Replaces all children with a single text node.
    pub fn set_text_content(&mut self, id: NodeId, text: &str) {
        for c in self.children(id).to_vec() {
            self.remove(c);
        }
        if !text.is_empty() {
            let t = self.create_text(text);
            self.append(id, t);
        }
    }

    /// True if all children are text / inline phrasing content (text can be edited as a whole).
    pub fn has_only_inline_content(&self, id: NodeId) -> bool {
        self.children(id).iter().all(|c| match &self.node(*c).kind {
            NodeKind::Text(_) | NodeKind::Comment(_) => true,
            NodeKind::Element(e) => crate::html::is_inline_tag(&e.tag) && self.has_only_inline_content(*c),
            _ => false,
        })
    }

    /// Short human readable label, e.g. `div#main.card.wide`.
    pub fn label(&self, id: NodeId) -> String {
        match &self.node(id).kind {
            NodeKind::Document => "document".into(),
            NodeKind::Doctype(_) => "!DOCTYPE".into(),
            NodeKind::Comment(_) => "<!-- -->".into(),
            NodeKind::Text(t) => {
                let t = t.trim();
                let short: String = t.chars().take(30).collect();
                if t.chars().count() > 30 {
                    format!("\"{short}…\"")
                } else {
                    format!("\"{short}\"")
                }
            }
            NodeKind::Element(e) => {
                let mut s = e.tag.clone();
                if let Some(id) = e.id() {
                    s.push('#');
                    s.push_str(id);
                }
                for c in e.classes() {
                    s.push('.');
                    s.push_str(c);
                }
                s
            }
        }
    }

    /// Path of child indices from the root; stable across re-parsing of identical markup.
    pub fn path_of(&self, id: NodeId) -> Vec<usize> {
        let mut path = Vec::new();
        let mut cur = id;
        while let Some(i) = self.index_in_parent(cur) {
            path.push(i);
            cur = self.parent(cur).unwrap();
        }
        path.reverse();
        path
    }

    pub fn node_at_path(&self, path: &[usize]) -> Option<NodeId> {
        let mut cur = self.root;
        for i in path {
            cur = *self.children(cur).get(*i)?;
        }
        Some(cur)
    }

    /// Makes sure the document has `<html><head></head><body></body></html>` and moves stray
    /// content into the body.
    pub fn ensure_structure(&mut self) {
        let root = self.root;
        let found_html = self.html_element();
        let html = match found_html {
            Some(h) => h,
            None => {
                let h = self.create_element("html");
                let doctype_pos = self
                    .children(root)
                    .iter()
                    .position(|c| matches!(self.node(*c).kind, NodeKind::Doctype(_)))
                    .map_or(0, |i| i + 1);
                let strays: Vec<NodeId> = self
                    .children(root)
                    .iter()
                    .copied()
                    .filter(|c| !matches!(self.node(*c).kind, NodeKind::Doctype(_)))
                    .collect();
                self.insert_at(root, doctype_pos, h);
                for s in strays {
                    self.append(h, s);
                }
                h
            }
        };
        if !self.children(root).iter().any(|c| matches!(self.node(*c).kind, NodeKind::Doctype(_))) {
            let d = self.create(NodeKind::Doctype("html".into()));
            self.insert_at(root, 0, d);
        }
        let found_head = self.element_children(html).find(|c| self.tag(*c) == Some("head"));
        let head = match found_head {
            Some(h) => h,
            None => {
                let h = self.create_element("head");
                self.insert_at(html, 0, h);
                h
            }
        };
        let found_body = self.element_children(html).find(|c| self.tag(*c) == Some("body"));
        let body = match found_body {
            Some(b) => b,
            None => {
                let b = self.create_element("body");
                self.append(html, b);
                b
            }
        };
        // Move stray html children into head/body.
        for c in self.children(html).to_vec() {
            if c == head || c == body {
                continue;
            }
            let is_head_content = matches!(
                self.tag(c),
                Some("title" | "meta" | "link" | "style" | "base")
            );
            let whitespace = matches!(&self.node(c).kind, NodeKind::Text(t) if t.trim().is_empty());
            if whitespace {
                continue;
            }
            if is_head_content {
                self.append(head, c);
            } else {
                self.append(body, c);
            }
        }
    }

    /// The id that the next created node will receive; useful for tests.
    pub fn len(&self) -> usize {
        self.nodes.iter().filter(|n| n.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() <= 1
    }

    pub fn title(&self) -> Option<String> {
        self.find_first(self.root, "title").map(|t| self.text_content(t).trim().to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tree_ops() {
        let mut d = Document::new();
        let root = d.root();
        let a = d.create_element("div");
        let b = d.create_element("p");
        let c = d.create_element("span");
        d.append(root, a);
        d.append(a, b);
        d.insert_before(b, c);
        assert_eq!(d.children(a), &[c, b]);
        d.insert_after(b, c);
        assert_eq!(d.children(a), &[b, c]);
        let w = d.wrap(b, "section");
        assert_eq!(d.children(a), &[w, c]);
        assert_eq!(d.parent(b), Some(w));
        d.unwrap(w);
        assert_eq!(d.children(a), &[b, c]);
        assert!(!d.exists(w));
        let dup = d.duplicate(b);
        assert!(d.parent(dup).is_none());
        d.remove(a);
        assert!(!d.exists(b));
    }

    #[test]
    fn classes() {
        let mut e = Element::new("div");
        e.add_class("a");
        e.add_class("b");
        e.add_class("a");
        assert_eq!(e.attr("class"), Some("a b"));
        e.remove_class("a");
        assert_eq!(e.attr("class"), Some("b"));
        e.remove_class("b");
        assert_eq!(e.attr("class"), None);
    }
}
