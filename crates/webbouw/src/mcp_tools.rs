//! The MCP tools: executed on the UI thread against the pages open in Webbouw, so every
//! change is visible right away and can be undone with Ctrl+Z.

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;

use webbouw_core::frameworks::{self, Framework};
use serde_json::{json, Map, Value};
use webbouw_core::css;
use webbouw_core::dom::{Document, NodeId};
use webbouw_core::html::{self, WriteOptions};
use webbouw_core::library::{BLOCKS, TEMPLATES};
use webbouw_core::page::{InsertPosition, Page, SheetSource};

use crate::app::{PageState, WebbouwApp, DEVICES};
use crate::mcp::{self, McpServer};

/// A reply that has to wait for the next frame (screenshots).
pub struct PendingShot {
    pub reply: ShotReply,
    pub full_window: bool,
}

/// Where a finished screenshot goes: an MCP client (JSON-RPC reply) or the built-in AI panel
/// (the bare tool result `{content, isError}`).
pub enum ShotReply {
    Mcp(Value, Sender<Option<Value>>),
    Ai(Sender<Value>),
}

enum Outcome {
    Done(Value),
    Screenshot { full_window: bool },
}

type ToolResult = Result<Outcome, String>;

fn done(text: impl Into<String>) -> ToolResult {
    Ok(Outcome::Done(mcp::text_content(text)))
}

pub fn tools() -> Value {
    let target = json!({
        "id": {"type": "integer", "description": "element id from get_outline or query"},
        "selector": {"type": "string", "description": "CSS selector; the first match is used"}
    });
    let with_target = |extra: Value, required: &[&str]| {
        let mut props = target.as_object().unwrap().clone();
        props.insert("page".into(), json!({"type": ["integer", "string"], "description": "page index or file name; default: the active page"}));
        if let Value::Object(e) = extra {
            props.extend(e);
        }
        json!({"type": "object", "properties": props, "required": required})
    };
    let page_only = |extra: Value, required: &[&str]| {
        let mut props = Map::new();
        props.insert("page".into(), json!({"type": ["integer", "string"], "description": "page index or file name; default: the active page"}));
        if let Value::Object(e) = extra {
            props.extend(e);
        }
        json!({"type": "object", "properties": props, "required": required})
    };
    let templates: Vec<&str> = TEMPLATES.iter().map(|t| t.name).collect();
    let blocks: Vec<&str> = BLOCKS.iter().map(|b| b.name).collect();
    let position = json!({"type": "string", "enum": ["before", "after", "inside", "inside_start"], "description": "default: inside"});
    json!([
        {"name": "get_status", "description": "List the open pages (index, file, unsaved changes), the active page, project folder, device width, selected element and live preview URL.",
         "inputSchema": {"type": "object", "properties": {}}},
        {"name": "new_page", "description": "Create a new page from a template or from your own HTML. With `path` it is saved to that file right away.",
         "inputSchema": {"type": "object", "properties": {
            "template": {"type": "string", "enum": templates, "description": "default: Blank page"},
            "html": {"type": "string", "description": "full HTML document (instead of a template)"},
            "path": {"type": "string", "description": "absolute path of the .html file to create"}}}},
        {"name": "open", "description": "Open an HTML file, or a site folder (opens its index.html and shows its files).",
         "inputSchema": {"type": "object", "properties": {"path": {"type": "string"}}, "required": ["path"]}},
        {"name": "switch_page", "description": "Make another open page the active tab.",
         "inputSchema": page_only(json!({}), &["page"])},
        {"name": "save_page", "description": "Save a page and its changed local stylesheets. Unsaved new pages need `path`.",
         "inputSchema": page_only(json!({"path": {"type": "string", "description": "save as this file (absolute path)"}}), &[])},
        {"name": "close_page", "description": "Close a page. Refuses when it has unsaved changes unless discard=true.",
         "inputSchema": page_only(json!({"discard": {"type": "boolean"}}), &[])},
        {"name": "get_outline", "description": "The element tree of a page with ids, tags, ids/classes and a text preview.",
         "inputSchema": page_only(json!({"max_depth": {"type": "integer", "description": "default 12"}}), &[])},
        {"name": "query", "description": "Find elements matching a CSS selector; returns ids and short labels.",
         "inputSchema": page_only(json!({"selector": {"type": "string"}}), &["selector"])},
        {"name": "get_html", "description": "HTML source of the whole page, or of one element when id/selector is given.",
         "inputSchema": with_target(json!({}), &[])},
        {"name": "set_page_html", "description": "Replace the whole document with new HTML.",
         "inputSchema": page_only(json!({"html": {"type": "string"}}), &["html"])},
        {"name": "replace_element", "description": "Replace an element (outer HTML) with new HTML.",
         "inputSchema": with_target(json!({"html": {"type": "string"}}), &["html"])},
        {"name": "set_inner_html", "description": "Replace the contents of an element.",
         "inputSchema": with_target(json!({"html": {"type": "string"}}), &["html"])},
        {"name": "set_text", "description": "Replace the contents of an element with plain text.",
         "inputSchema": with_target(json!({"text": {"type": "string"}}), &["text"])},
        {"name": "insert_html", "description": "Insert an HTML snippet relative to an element (default target: body).",
         "inputSchema": with_target(json!({"html": {"type": "string"}, "position": position}), &["html"])},
        {"name": "insert_block", "description": "Insert a ready-made building block from the library (its CSS is added to the page when missing).",
         "inputSchema": with_target(json!({"name": {"type": "string", "enum": blocks}, "position": position}), &["name"])},
        {"name": "remove_element", "description": "Delete an element.",
         "inputSchema": with_target(json!({}), &[])},
        {"name": "move_element", "description": "Move an element relative to another one.",
         "inputSchema": with_target(json!({
            "to_id": {"type": "integer"}, "to_selector": {"type": "string"}, "position": position}), &[])},
        {"name": "set_attributes", "description": "Set attributes of an element; a null value removes the attribute. add_class/remove_class edit the class list.",
         "inputSchema": with_target(json!({
            "attributes": {"type": "object", "additionalProperties": {"type": ["string", "null"]}},
            "add_class": {"type": "array", "items": {"type": "string"}},
            "remove_class": {"type": "array", "items": {"type": "string"}}}), &[])},
        {"name": "set_inline_style", "description": "Set CSS properties in an element's style attribute; an empty value removes the property.",
         "inputSchema": with_target(json!({"properties": {"type": "object", "additionalProperties": {"type": "string"}}}), &["properties"])},
        {"name": "get_css", "description": "List the page's stylesheets (<style> elements and linked .css files) with their full text.",
         "inputSchema": page_only(json!({}), &[])},
        {"name": "set_css_rule", "description": "Create or update the CSS rule for a selector (optionally inside a media query). Properties with an empty value are removed. Goes into the page's main stylesheet unless `sheet` is given.",
         "inputSchema": page_only(json!({
            "selector": {"type": "string"},
            "properties": {"type": "object", "additionalProperties": {"type": "string"}},
            "media": {"type": "string", "description": "e.g. (max-width: 800px)"},
            "sheet": {"type": "integer", "description": "stylesheet index from get_css"}}), &["selector", "properties"])},
        {"name": "remove_css_rule", "description": "Delete the CSS rule(s) with exactly this selector (and media query).",
         "inputSchema": page_only(json!({"selector": {"type": "string"}, "media": {"type": "string"}}), &["selector"])},
        {"name": "set_stylesheet", "description": "Replace the full text of a stylesheet.",
         "inputSchema": page_only(json!({"sheet": {"type": "integer"}, "css": {"type": "string"}}), &["sheet", "css"])},
        {"name": "check_page", "description": "Check the page for problems: broken links/images, missing alt texts and form labels, heading order, duplicate ids, missing title/lang/viewport. Returns a list with element ids.",
         "inputSchema": page_only(json!({}), &[])},
        {"name": "apply_style_preset", "description": "Give the page a whole-site look: colours, fonts and base styles as CSS variables (--wc-bg, --wc-fg, --wc-accent, --wc-accent2, --wc-panel, --wc-font, --wc-display…). Replaces an earlier preset. The library's Cyberpunk and Retro blocks follow these colours.",
         "inputSchema": page_only(json!({"preset": {"type": "string", "enum": webbouw_core::presets::PRESETS.iter().map(|p| p.name).collect::<Vec<_>>()}}), &["preset"])},
        {"name": "set_crt_effect", "description": "Turn the CRT screen of a Cyberpunk preset (scanlines and dark corners over the whole page) on or off, or set its strength. Needs a Cyberpunk preset on the page (apply_style_preset).",
         "inputSchema": page_only(json!({
            "enabled": {"type": "boolean", "description": "false turns both layers off; true without strengths uses the defaults (0.18 and 0.65)"},
            "scanlines": {"type": "number", "minimum": 0, "maximum": 1, "description": "Darkness of the scanlines (--wc-scanlines)"},
            "vignette": {"type": "number", "minimum": 0, "maximum": 1, "description": "Darkness of the corners (--wc-vignette)"}}), &[])},
        {"name": "insert_88x31_buttons", "description": "Insert a wall (side by side) or list (one per line, with the site name and text after it) of 88x31 retro link buttons. A button without an image is drawn as a text button.",
         "inputSchema": with_target(json!({
            "position": position,
            "layout": {"type": "string", "enum": ["wall", "list"]},
            "new_tab": {"type": "boolean"},
            "buttons": {"type": "array", "items": {"type": "object", "properties": {
                "label": {"type": "string", "description": "site name; text of a text button and the tooltip"},
                "href": {"type": "string"},
                "image": {"type": "string", "description": "path or URL of an 88x31 image; omit for a text button"},
                "note": {"type": "string", "description": "text after the button (list layout)"},
                "style": {"type": "string", "enum": ["classic", "neon", "night", "candy"]}
            }, "required": ["label"]}}
         }), &["buttons"])},
        {"name": "apply_text_effect", "description": "Put a text effect (neon glow, glitch, highlighter, flicker, redacted, rainbow, blink, …) on an element, or with `text` on the first occurrence of that text inside it (wrapped in a <span>). Calling it again on an element that has the effect removes it.",
         "inputSchema": with_target(json!({
            "effect": {"type": "string", "enum": webbouw_core::text_fx::EFFECTS.iter().map(|e| e.class).collect::<Vec<_>>(), "description": webbouw_core::text_fx::EFFECTS.iter().map(|e| format!("{}: {}", e.class, e.description)).collect::<Vec<_>>().join("; ")},
            "text": {"type": "string", "description": "only this part of the element's text"}
         }), &["effect"])},
        {"name": "list_components", "description": "List the site's reusable components (shared header, footer, cards…) with their HTML. Instances carry data-wc-component=\"name\"; parts marked data-wc-editable differ per copy. Use insert_component to reuse one; after editing a copy, update_component pushes it to every page.",
         "inputSchema": page_only(json!({}), &[])},
        {"name": "insert_component", "description": "Insert a copy of one of the site's components (see list_components).",
         "inputSchema": with_target(json!({"name": {"type": "string"}, "position": position}), &["name"])},
        {"name": "update_component", "description": "Make the given component copy (or the copy containing the element) the component's definition, and update every copy on all pages of the site.",
         "inputSchema": with_target(json!({}), &[])},
        {"name": "add_framework", "description": "Link a CSS framework into the page: Bootstrap 5 (CSS + JS bundle from the jsDelivr CDN) or Tailwind CSS (Play CDN script; Webbouw generates the utilities for the canvas). After that, style with the framework's classes via set_attributes/insert_html.",
         "inputSchema": page_only(json!({"framework": {"type": "string", "enum": ["bootstrap", "tailwind"]}}), &["framework"])},
        {"name": "select", "description": "Select an element in the editor so the user sees it (scrolls to it).",
         "inputSchema": with_target(json!({}), &[])},
        {"name": "set_device", "description": "Switch the canvas to a device preset or a custom width (media queries follow).",
         "inputSchema": {"type": "object", "properties": {
            "device": {"type": "string", "enum": ["Desktop", "Laptop", "Tablet", "Mobile"]},
            "width": {"type": "integer", "minimum": 240, "maximum": 2560}}}},
        {"name": "undo", "description": "Undo the last change of the active page.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "redo", "description": "Redo the last undone change of the active page.", "inputSchema": {"type": "object", "properties": {}}},
        {"name": "get_screenshot", "description": "A PNG of what Webbouw shows: the visible part of the page canvas (or the whole window with full_window=true).",
         "inputSchema": {"type": "object", "properties": {"full_window": {"type": "boolean"}}}},
        {"name": "list_library", "description": "List the page templates and building blocks.", "inputSchema": {"type": "object", "properties": {}}}
    ])
}

fn parse_position(a: &Value) -> Result<InsertPosition, String> {
    Ok(match a.get("position").and_then(Value::as_str).unwrap_or("inside") {
        "before" => InsertPosition::Before,
        "after" => InsertPosition::After,
        "inside" => InsertPosition::Inside,
        "inside_start" => InsertPosition::InsideStart,
        p => return Err(format!("unknown position '{p}'")),
    })
}

fn str_arg<'a>(a: &'a Value, k: &str) -> Result<&'a str, String> {
    a.get(k).and_then(Value::as_str).ok_or_else(|| format!("missing '{k}'"))
}

/// All elements below `from` (document order) matching a CSS selector.
pub fn query_selector_all(doc: &Document, selector: &str) -> Result<Vec<NodeId>, String> {
    let list = css::parse_selector_list(selector);
    if list.is_empty() {
        return Err(format!("can't parse selector '{selector}'"));
    }
    Ok(doc.descendants(doc.root()).into_iter().filter(|n| doc.is_element(*n) && css::match_list(doc, *n, &list).is_some()).collect())
}

fn short(s: &str, n: usize) -> String {
    let s: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if s.chars().count() > n {
        format!("{}…", s.chars().take(n).collect::<String>())
    } else {
        s
    }
}

fn describe(doc: &Document, id: NodeId) -> String {
    let mut s = format!("#{} <{}>", id.0, doc.label(id));
    if doc.has_only_inline_content(id) {
        let t = doc.text_content(id);
        if !t.trim().is_empty() {
            s.push_str(&format!(" \"{}\"", short(&t, 60)));
        }
    }
    s
}

fn outline(doc: &Document, id: NodeId, depth: usize, max: usize, out: &mut String) {
    if doc.is_element(id) {
        out.push_str(&"  ".repeat(depth));
        out.push_str(&describe(doc, id));
        out.push('\n');
        if depth >= max {
            let n = doc.element_children(id).count();
            if n > 0 {
                out.push_str(&format!("{}  … {n} more children\n", "  ".repeat(depth)));
            }
            return;
        }
        if doc.has_only_inline_content(id) {
            return;
        }
    }
    let next = if doc.is_element(id) { depth + 1 } else { depth };
    for c in doc.element_children(id).collect::<Vec<_>>() {
        outline(doc, c, next, max, out);
    }
}

impl WebbouwApp {
    /// Starts or stops the MCP endpoint.
    pub fn set_mcp_enabled(&mut self, ctx: &egui::Context, on: bool) {
        self.mcp_enabled = on;
        if on && self.mcp.is_none() {
            match McpServer::start(ctx.clone()) {
                Ok(s) => {
                    self.set_status(format!("MCP server on {}", s.url()));
                    self.mcp = Some(s);
                }
                Err(e) => {
                    self.mcp_enabled = false;
                    self.set_status(format!("Could not start the MCP server: {e}"));
                }
            }
        } else if !on {
            self.mcp = None;
        }
    }

    /// Runs queued MCP calls; call once per frame.
    pub fn poll_mcp(&mut self, ctx: &egui::Context) {
        // Finish screenshots requested on an earlier frame.
        if !self.pending_shots.is_empty() {
            let shot = ctx.input(|i| {
                i.raw.events.iter().rev().find_map(|e| match e {
                    egui::Event::Screenshot { image, .. } => Some(image.clone()),
                    _ => None,
                })
            });
            if let Some(img) = shot {
                let ppp = ctx.pixels_per_point();
                for p in std::mem::take(&mut self.pending_shots) {
                    let region = if p.full_window { None } else { self.canvas_rect };
                    let res = match screenshot_png(&img, region, ppp) {
                        Ok(png) => json!({"content": [{"type": "image", "data": mcp::base64(&png), "mimeType": "image/png"}]}),
                        Err(e) => mcp::tool_error(e),
                    };
                    match p.reply {
                        ShotReply::Mcp(id, tx) => {
                            let _ = tx.send(Some(mcp::result(id, res)));
                        }
                        ShotReply::Ai(tx) => {
                            let _ = tx.send(res);
                        }
                    }
                }
            } else {
                ctx.request_repaint();
            }
        }
        let Some(server) = &self.mcp else { return };
        let mut calls = Vec::new();
        while let Some(c) = server.try_recv() {
            calls.push(c);
        }
        for call in calls {
            let msg = &call.msg;
            let id = msg.get("id").cloned();
            let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
            let params = msg.get("params").cloned().unwrap_or(Value::Null);
            let Some(id) = id else {
                // Notifications (initialized, cancelled, …) need no answer.
                let _ = call.reply.send(None);
                continue;
            };
            let reply = match method {
                "initialize" => mcp::result(id, mcp::initialize_result(&params)),
                "ping" => mcp::result(id, json!({})),
                "tools/list" => mcp::result(id, json!({"tools": tools()})),
                "tools/call" => {
                    let name = params.get("name").and_then(Value::as_str).unwrap_or("").to_string();
                    let args = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
                    match self.call_tool(&name, &args) {
                        Ok(Outcome::Done(v)) => mcp::result(id, v),
                        Ok(Outcome::Screenshot { full_window }) => {
                            self.pending_shots.push(PendingShot { reply: ShotReply::Mcp(id, call.reply), full_window });
                            ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                            ctx.request_repaint();
                            continue;
                        }
                        Err(e) => mcp::result(id, mcp::tool_error(e)),
                    }
                }
                "resources/list" => mcp::result(id, json!({"resources": []})),
                "prompts/list" => mcp::result(id, json!({"prompts": []})),
                m => mcp::error(id, -32601, format!("Method not found: {m}")),
            };
            let _ = call.reply.send(Some(reply));
            self.mcp_calls += 1;
        }
    }

    /// Runs one tool for the built-in AI panel; the result (`{content, isError}`) is sent to `reply`,
    /// immediately or – for screenshots – after the next frame.
    pub fn run_tool_for_ai(&mut self, ctx: &egui::Context, name: &str, args: &Value, reply: Sender<Value>) {
        match self.call_tool(name, args) {
            Ok(Outcome::Done(v)) => {
                let _ = reply.send(v);
            }
            Ok(Outcome::Screenshot { full_window }) => {
                self.pending_shots.push(PendingShot { reply: ShotReply::Ai(reply), full_window });
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
                ctx.request_repaint();
            }
            Err(e) => {
                let _ = reply.send(mcp::tool_error(e));
            }
        }
    }

    fn mcp_page_arg(&mut self, a: &Value) -> Result<(), String> {
        if self.pages.is_empty() {
            return Err("No page is open. Use new_page or open first.".into());
        }
        match a.get("page") {
            None | Some(Value::Null) => Ok(()),
            Some(Value::Number(n)) => {
                let i = n.as_u64().unwrap_or(u64::MAX) as usize;
                if i < self.pages.len() {
                    self.switch_to(i);
                    Ok(())
                } else {
                    Err(format!("no page with index {i} (there are {})", self.pages.len()))
                }
            }
            Some(Value::String(s)) => {
                let i = self.pages.iter().position(|p| {
                    p.page.display_name() == *s || p.page.path.as_ref().is_some_and(|path| path.to_string_lossy() == *s || path.ends_with(s))
                });
                match i {
                    Some(i) => {
                        self.switch_to(i);
                        Ok(())
                    }
                    None => Err(format!("no open page called '{s}'")),
                }
            }
            Some(_) => Err("'page' must be an index or a file name".into()),
        }
    }

    fn switch_to(&mut self, i: usize) {
        if self.active != i {
            self.active = i;
            self.code.synced = None;
        }
    }

    fn mcp_target(&mut self, a: &Value, default_body: bool) -> Result<NodeId, String> {
        self.mcp_page_arg(a)?;
        let doc = &self.ps_ref().page.doc;
        if let Some(id) = a.get("id").and_then(Value::as_u64) {
            let n = NodeId(id as u32);
            if doc.exists(n) && doc.is_element(n) && (n == doc.root() || doc.parent(n).is_some()) {
                return Ok(n);
            }
            return Err(format!("no element with id {id} (ids change when the page is reloaded; call get_outline)"));
        }
        if let Some(sel) = a.get("selector").and_then(Value::as_str) {
            return query_selector_all(doc, sel)?.first().copied().ok_or_else(|| format!("nothing matches '{sel}'"));
        }
        if default_body {
            return doc.body().ok_or_else(|| "the page has no body".to_string());
        }
        Err("give an element 'id' or 'selector'".into())
    }

    fn after_mcp_edit(&mut self, select: Option<NodeId>) {
        if let Some(s) = self.ps_ref().selected {
            let doc = &self.ps_ref().page.doc;
            if !doc.exists(s) || doc.parent(s).is_none() {
                self.ps().selected = None;
            }
        }
        if let Some(n) = select {
            self.select(Some(n));
            self.ps().scroll_to_selection = true;
        }
        self.code.dirty = false;
        self.inline_edit = None;
    }

    fn call_tool(&mut self, name: &str, a: &Value) -> ToolResult {
        match name {
            "get_status" => {
                let pages: Vec<Value> = self
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| {
                        json!({"index": i, "name": p.page.display_name(), "path": p.page.path.as_ref().map(|x| x.to_string_lossy().to_string()),
                            "unsaved": p.page.dirty || p.page.externals.iter().any(|e| e.dirty), "active": i == self.active})
                    })
                    .collect();
                let selected = if self.pages.is_empty() { None } else { self.selected().map(|s| describe(&self.ps_ref().page.doc, s)) };
                let (w, h) = self.viewport();
                let v = json!({
                    "pages": pages,
                    "project_folder": self.project_root.as_ref().map(|p| p.to_string_lossy().to_string()),
                    "device": self.device.name, "viewport": [w, h],
                    "selected": selected,
                    "live_preview": self.preview.as_ref().map(|p| p.url()),
                });
                done(serde_json::to_string_pretty(&v).unwrap_or_default())
            }
            "new_page" => {
                let src = if let Some(h) = a.get("html").and_then(Value::as_str) {
                    h.to_string()
                } else {
                    let t = a.get("template").and_then(Value::as_str).unwrap_or("Blank page");
                    TEMPLATES.iter().find(|x| x.name.eq_ignore_ascii_case(t)).map(|x| x.html.to_string()).ok_or_else(|| format!("unknown template '{t}'"))?
                };
                let mut page = Page::from_html(&src, None);
                page.dirty = true;
                let mut msg = String::from("Created a new unsaved page");
                if let Some(p) = a.get("path").and_then(Value::as_str) {
                    let path = PathBuf::from(p);
                    if !path.is_absolute() {
                        return Err("'path' must be absolute".into());
                    }
                    if path.exists() {
                        return Err(format!("{p} already exists; use open instead"));
                    }
                    if let Some(dir) = path.parent() {
                        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
                    }
                    page.save_as(path.clone()).map_err(|e| e.to_string())?;
                    msg = format!("Created {}", path.display());
                    self.push_recent_path(&path);
                }
                self.pages.push(PageState::new(page));
                self.switch_to(self.pages.len() - 1);
                done(format!("{msg} (page index {})", self.active))
            }
            "open" => {
                let p = PathBuf::from(str_arg(a, "path")?);
                if p.is_dir() {
                    self.open_folder(p.clone());
                    done(format!("Opened folder {} ({} pages open)", p.display(), self.pages.len()))
                } else if p.exists() {
                    self.open_page(&p);
                    if self.pages.iter().any(|x| x.page.path.as_deref() == Some(p.as_path())) {
                        done(format!("Opened {} (page index {})", p.display(), self.active))
                    } else {
                        Err(format!("could not open {}", p.display()))
                    }
                } else {
                    Err(format!("{} does not exist", p.display()))
                }
            }
            "switch_page" => {
                self.mcp_page_arg(a)?;
                done(format!("Active page: {}", self.ps_ref().page.display_name()))
            }
            "save_page" => {
                self.mcp_page_arg(a)?;
                let res = if let Some(p) = a.get("path").and_then(Value::as_str) {
                    let path = PathBuf::from(p);
                    if !path.is_absolute() {
                        return Err("'path' must be absolute".into());
                    }
                    self.push_recent_path(&path);
                    self.page().save_as(path)
                } else if self.ps_ref().page.path.is_none() {
                    return Err("this page has never been saved: pass 'path'".into());
                } else {
                    self.page().save()
                };
                let written = res.map_err(|e| e.to_string())?;
                let files: Vec<String> = written.iter().map(|p| p.to_string_lossy().to_string()).collect();
                done(format!("Saved: {}", files.join(", ")))
            }
            "close_page" => {
                self.mcp_page_arg(a)?;
                let discard = a.get("discard").and_then(Value::as_bool).unwrap_or(false);
                let p = &self.ps_ref().page;
                if !discard && (p.dirty || p.externals.iter().any(|e| e.dirty)) {
                    return Err("the page has unsaved changes: save_page first, or pass discard=true".into());
                }
                let name = p.display_name();
                let i = self.active;
                self.close_page(i, true);
                done(format!("Closed {name}"))
            }
            "get_outline" => {
                self.mcp_page_arg(a)?;
                let max = a.get("max_depth").and_then(Value::as_u64).unwrap_or(12) as usize;
                let doc = &self.ps_ref().page.doc;
                let mut out = format!("{} (title: {})\n", self.ps_ref().page.display_name(), doc.title().unwrap_or_default());
                outline(doc, doc.root(), 0, max, &mut out);
                done(out)
            }
            "query" => {
                self.mcp_page_arg(a)?;
                let doc = &self.ps_ref().page.doc;
                let found = query_selector_all(doc, str_arg(a, "selector")?)?;
                if found.is_empty() {
                    return done("No matches");
                }
                done(found.iter().take(200).map(|n| describe(doc, *n)).collect::<Vec<_>>().join("\n"))
            }
            "get_html" => {
                if a.get("id").is_some() || a.get("selector").is_some() {
                    let n = self.mcp_target(a, false)?;
                    done(html::write_node(&self.ps_ref().page.doc, n, &WriteOptions::default()))
                } else {
                    self.mcp_page_arg(a)?;
                    done(self.ps_ref().page.to_html())
                }
            }
            "set_page_html" => {
                self.mcp_page_arg(a)?;
                let src = str_arg(a, "html")?.to_string();
                self.page().checkpoint("AI: replace page");
                self.page().replace_html(&src);
                self.ps().selected = None;
                self.after_mcp_edit(None);
                done("Page replaced")
            }
            "replace_element" => {
                let n = self.mcp_target(a, false)?;
                if self.is_structural(n) {
                    return Err("html, head and body can't be replaced; use set_inner_html or set_page_html".into());
                }
                let src = str_arg(a, "html")?.to_string();
                self.page().checkpoint("AI: replace element");
                let ids = self.page().replace_node_html(n, &src);
                self.after_mcp_edit(ids.iter().copied().find(|i| self.ps_ref().page.doc.is_element(*i)));
                let doc = &self.ps_ref().page.doc;
                done(format!("Replaced with: {}", ids.iter().filter(|i| doc.is_element(**i)).map(|i| describe(doc, *i)).collect::<Vec<_>>().join(", ")))
            }
            "set_inner_html" | "set_text" => {
                let n = self.mcp_target(a, false)?;
                let src = if name == "set_text" { escape_text(str_arg(a, "text")?) } else { str_arg(a, "html")?.to_string() };
                self.page().checkpoint("AI: edit content");
                crate::app::set_inner_html(self.page(), n, &src);
                self.page().touch();
                self.after_mcp_edit(Some(n));
                done(format!("Updated {}", describe(&self.ps_ref().page.doc, n)))
            }
            "insert_html" => {
                let n = self.mcp_target(a, true)?;
                let pos = parse_position(a)?;
                if !self.ps_ref().page.can_place(None, n, pos) {
                    return Err("can't insert there (try another position)".into());
                }
                let src = str_arg(a, "html")?.to_string();
                self.page().checkpoint("AI: insert");
                let ids = self.page().insert_html(&src, n, pos);
                let doc = &self.ps_ref().page.doc;
                let els: Vec<NodeId> = ids.into_iter().filter(|i| doc.is_element(*i)).collect();
                let text = els.iter().map(|i| describe(doc, *i)).collect::<Vec<_>>().join("\n");
                self.after_mcp_edit(els.first().copied());
                done(format!("Inserted:\n{text}"))
            }
            "insert_block" => {
                let n = self.mcp_target(a, true)?;
                let pos = parse_position(a)?;
                let bname = str_arg(a, "name")?;
                let idx = BLOCKS.iter().position(|b| b.name.eq_ignore_ascii_case(bname)).ok_or_else(|| format!("unknown block '{bname}'"))?;
                if !self.ps_ref().page.can_place(None, n, pos) {
                    return Err("can't insert there (try another position)".into());
                }
                self.insert_block(idx, Some(n), Some(pos));
                let sel = self.selected();
                self.after_mcp_edit(sel);
                done(match sel {
                    Some(s) => format!("Inserted {}: {}", BLOCKS[idx].name, describe(&self.ps_ref().page.doc, s)),
                    None => format!("Inserted {}", BLOCKS[idx].name),
                })
            }
            "remove_element" => {
                let n = self.mcp_target(a, false)?;
                if self.is_structural(n) {
                    return Err("html, head and body can't be removed".into());
                }
                let label = describe(&self.ps_ref().page.doc, n);
                self.page().checkpoint("AI: delete");
                self.page().doc.remove(n);
                self.page().touch();
                self.after_mcp_edit(None);
                done(format!("Removed {label}"))
            }
            "move_element" => {
                let n = self.mcp_target(a, false)?;
                let to = {
                    let b = json!({"id": a.get("to_id"), "selector": a.get("to_selector")});
                    let b = Value::Object(b.as_object().unwrap().iter().filter(|(_, v)| !v.is_null()).map(|(k, v)| (k.clone(), v.clone())).collect());
                    self.mcp_target(&b, false).map_err(|e| format!("destination: {e}"))?
                };
                let pos = parse_position(a)?;
                if self.is_structural(n) || !self.ps_ref().page.can_place(Some(n), to, pos) {
                    return Err("can't move the element there".into());
                }
                self.page().checkpoint("AI: move");
                self.page().place(&[n], to, pos);
                self.page().touch();
                self.after_mcp_edit(Some(n));
                done(format!("Moved {}", describe(&self.ps_ref().page.doc, n)))
            }
            "set_attributes" => {
                let n = self.mcp_target(a, false)?;
                self.page().checkpoint("AI: attributes");
                let page = self.page();
                let el = page.doc.element_mut(n).ok_or("not an element")?;
                if let Some(Value::Object(attrs)) = a.get("attributes") {
                    for (k, v) in attrs {
                        match v {
                            Value::Null => el.remove_attr(k),
                            Value::String(s) => el.set_attr(k, s),
                            other => el.set_attr(k, &other.to_string()),
                        }
                    }
                }
                for c in a.get("add_class").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                    el.add_class(c);
                }
                for c in a.get("remove_class").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                    el.remove_class(c);
                }
                page.touch();
                self.after_mcp_edit(Some(n));
                done(format!("Updated {}", describe(&self.ps_ref().page.doc, n)))
            }
            "set_inline_style" => {
                let n = self.mcp_target(a, false)?;
                let props = a.get("properties").and_then(Value::as_object).ok_or("missing 'properties'")?.clone();
                self.page().checkpoint("AI: inline style");
                let page = self.page();
                let el = page.doc.element_mut(n).ok_or("not an element")?;
                let mut decls = css::parse_declarations(el.attr("style").unwrap_or(""));
                for (k, v) in &props {
                    css::set_declaration(&mut decls, k, v.as_str().unwrap_or(""));
                }
                if decls.is_empty() {
                    el.remove_attr("style");
                } else {
                    el.set_attr("style", &css::declarations_to_inline(&decls));
                }
                let style = el.attr("style").unwrap_or("").to_string();
                page.touch();
                self.after_mcp_edit(Some(n));
                done(format!("style=\"{style}\""))
            }
            "get_css" => {
                self.mcp_page_arg(a)?;
                let sheets: Vec<(String, SheetSource)> = self.page().sheets().iter().map(|s| (s.name.clone(), s.source)).collect();
                if sheets.is_empty() {
                    return done("The page has no stylesheets yet (set_css_rule creates a <style> element).");
                }
                let mut out = String::new();
                for (i, (n, src)) in sheets.iter().enumerate() {
                    if !self.ps_ref().page.is_sheet_editable(*src) {
                        let count = self.page().sheets().get(i).map_or(0, |s| s.sheet.rules().len());
                        out.push_str(&format!("=== sheet {i}: {n} (read-only framework CSS, {count} rules, text omitted) ===\n\n"));
                        continue;
                    }
                    let text = self.page().sheet_text(*src);
                    out.push_str(&format!("=== sheet {i}: {n} ===\n{text}\n\n"));
                }
                done(out)
            }
            "set_css_rule" => {
                self.mcp_page_arg(a)?;
                let selector = str_arg(a, "selector")?.trim().to_string();
                if css::parse_selector_list(&selector).is_empty() {
                    return Err(format!("can't parse selector '{selector}'"));
                }
                let media = a.get("media").and_then(Value::as_str).map(|m| m.trim().to_string()).filter(|m| !m.is_empty());
                let props = a.get("properties").and_then(Value::as_object).ok_or("missing 'properties'")?.clone();
                let src = self.mcp_sheet(a)?;
                self.page().checkpoint(&format!("AI: CSS {selector}"));
                let mut text = String::new();
                self.page().edit_sheet(src, |s| {
                    let existing = s.rules().into_iter().rev().find(|(_, m, r)| r.selector == selector && m.map(str::trim) == media.as_deref()).map(|(r, _, _)| r);
                    let r = existing.unwrap_or_else(|| s.add_rule(css::Rule::new(&selector), media.as_deref()));
                    if let Some(rule) = s.rule_mut(r) {
                        for (k, v) in &props {
                            rule.set(k, v.as_str().unwrap_or(""));
                        }
                        text = format!("{} {{ {} }}", rule.selector, css::declarations_to_inline(&rule.declarations));
                    }
                });
                self.after_mcp_edit(None);
                done(match media {
                    Some(m) => format!("@media {m} {{ {text} }}"),
                    None => text,
                })
            }
            "remove_css_rule" => {
                self.mcp_page_arg(a)?;
                let selector = str_arg(a, "selector")?.trim().to_string();
                let media = a.get("media").and_then(Value::as_str).map(|m| m.trim().to_string()).filter(|m| !m.is_empty());
                let sources: Vec<SheetSource> = self.page().sheets().iter().map(|s| s.source).collect();
                self.page().checkpoint(&format!("AI: remove CSS {selector}"));
                let mut removed = 0;
                for src in sources {
                    if !self.ps_ref().page.is_sheet_editable(src) {
                        continue;
                    }
                    self.page().edit_sheet(src, |s| loop {
                        let hit = s.rules().into_iter().rev().find(|(_, m, r)| r.selector == selector && m.map(str::trim) == media.as_deref()).map(|(r, _, _)| r);
                        match hit {
                            Some(r) => {
                                s.remove_rule(r);
                                removed += 1;
                            }
                            None => break,
                        }
                    });
                }
                self.after_mcp_edit(None);
                done(format!("Removed {removed} rule(s)"))
            }
            "set_stylesheet" => {
                self.mcp_page_arg(a)?;
                let src = self.mcp_sheet(a)?;
                let text = str_arg(a, "css")?.to_string();
                self.page().checkpoint("AI: stylesheet");
                self.page().set_sheet_text(src, &text);
                self.after_mcp_edit(None);
                done("Stylesheet replaced")
            }
            "check_page" => {
                self.mcp_page_arg(a)?;
                let issues = webbouw_core::check::check(&self.ps_ref().page);
                if issues.is_empty() {
                    return done("No problems found.");
                }
                let lines: Vec<String> = issues
                    .iter()
                    .map(|i| format!("{}: {}{}", i.severity.label(), i.message, i.node.map(|n| format!(" [#{}]", n.0)).unwrap_or_default()))
                    .collect();
                done(lines.join("\n"))
            }
            "apply_style_preset" => {
                self.mcp_page_arg(a)?;
                let name = str_arg(a, "preset")?;
                let p = webbouw_core::presets::find(name).ok_or_else(|| format!("unknown preset '{name}'"))?;
                self.apply_style_preset(p);
                let sel = self.selected();
                self.after_mcp_edit(sel);
                done(format!("Applied the {} preset ({}).", p.name, p.description))
            }
            "set_crt_effect" => {
                use webbouw_core::presets::Crt;
                self.mcp_page_arg(a)?;
                let cur = self.current_crt().ok_or("the page has no Cyberpunk style preset; apply one first with apply_style_preset")?;
                let num = |k: &str| a.get(k).and_then(Value::as_f64).map(|v| v.clamp(0.0, 1.0) as f32);
                let mut v = match a.get("enabled").and_then(Value::as_bool) {
                    Some(false) => Crt::OFF,
                    Some(true) if !cur.is_on() => Crt::DEFAULT,
                    _ => cur,
                };
                if let Some(x) = num("scanlines") {
                    v.scanlines = x;
                }
                if let Some(x) = num("vignette") {
                    v.vignette = x;
                }
                self.set_crt(v);
                let sel = self.selected();
                self.after_mcp_edit(sel);
                done(if v.is_on() { format!("CRT effect on: scanlines {:.2}, vignette {:.2}.", v.scanlines, v.vignette) } else { "CRT effect off.".to_string() })
            }
            "insert_88x31_buttons" => {
                use webbouw_core::presets::{Button88, ButtonLayout, ButtonSet, TextStyle};
                let n = self.mcp_target(a, true)?;
                let pos = parse_position(a)?;
                let s = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                let buttons: Vec<Button88> = a
                    .get("buttons")
                    .and_then(Value::as_array)
                    .ok_or("buttons must be an array")?
                    .iter()
                    .map(|b| Button88 {
                        label: s(b, "label"),
                        href: s(b, "href"),
                        image: s(b, "image"),
                        note: s(b, "note"),
                        style: match s(b, "style").as_str() {
                            "neon" => TextStyle::Neon,
                            "night" => TextStyle::Night,
                            "candy" => TextStyle::Candy,
                            _ => TextStyle::Classic,
                        },
                    })
                    .collect();
                if buttons.is_empty() {
                    return Err("give at least one button".into());
                }
                let set = ButtonSet {
                    layout: if a.get("layout").and_then(Value::as_str) == Some("list") { ButtonLayout::List } else { ButtonLayout::Wall },
                    new_tab: a.get("new_tab").and_then(Value::as_bool).unwrap_or(true),
                    buttons,
                };
                let html = webbouw_core::presets::buttons_html(&set);
                if !self.ps_ref().page.can_place(None, n, pos) {
                    return Err("can't insert there (try another position)".into());
                }
                self.insert_snippet("88×31 buttons", &html, webbouw_core::presets::BUTTONS_CSS, None, Some(n), Some(pos));
                let sel = self.selected();
                self.after_mcp_edit(sel);
                done(format!("Inserted {} button(s).", set.buttons.len()))
            }
            "apply_text_effect" => {
                let n = self.mcp_target(a, false)?;
                let ename = str_arg(a, "effect")?;
                let fx = webbouw_core::text_fx::EFFECTS
                    .iter()
                    .find(|e| e.class == ename || e.name.eq_ignore_ascii_case(ename))
                    .ok_or_else(|| format!("unknown effect '{ename}'"))?;
                match a.get("text").and_then(Value::as_str).filter(|t| !t.is_empty()) {
                    None => self.toggle_text_effect(n, fx),
                    Some(t) => {
                        let inner = html::write_inner(&self.ps_ref().page.doc, n);
                        let needle = escape_text(t);
                        let at = inner.find(&needle).or_else(|| inner.find(t)).ok_or_else(|| format!("'{t}' not found in the element's HTML: {inner}"))?;
                        let len = if inner[at..].starts_with(&needle) { needle.len() } else { t.len() };
                        let (new, _) = webbouw_core::text_fx::wrap_range(&inner, at, at + len, fx).ok_or("nothing to wrap")?;
                        self.page().checkpoint(&format!("AI: {}", fx.name));
                        crate::app::set_inner_html(self.page(), n, &new);
                        self.add_missing_css(fx.css);
                        self.page().touch();
                    }
                }
                self.after_mcp_edit(Some(n));
                done(format!("{}: {}", fx.name, describe(&self.ps_ref().page.doc, n)))
            }
            "list_components" => {
                self.mcp_page_arg(a)?;
                self.refresh_components(true);
                if self.components.list.is_empty() {
                    return done("The site has no components yet.");
                }
                let text: Vec<String> = self.components.list.iter().map(|c| format!("## {}\n{}", c.name, c.html.trim())).collect();
                done(text.join("\n\n"))
            }
            "insert_component" => {
                let n = self.mcp_target(a, true)?;
                let pos = parse_position(a)?;
                let cname = str_arg(a, "name")?.to_string();
                if self.component_html(&cname).is_none() {
                    return Err(format!("unknown component '{cname}' (see list_components)"));
                }
                if !self.ps_ref().page.can_place(None, n, pos) {
                    return Err("can't insert there (try another position)".into());
                }
                self.insert_component(&cname, Some(n), Some(pos));
                let sel = self.selected();
                self.after_mcp_edit(sel);
                done(match sel {
                    Some(s) => format!("Inserted component {cname}: {}", describe(&self.ps_ref().page.doc, s)),
                    None => format!("Inserted component {cname}"),
                })
            }
            "update_component" => {
                let n = self.mcp_target(a, false)?;
                if webbouw_core::components::instance_root(&self.ps_ref().page.doc, n).is_none() {
                    return Err("that element is not part of a component".into());
                }
                self.update_component_from(n);
                self.after_mcp_edit(Some(n));
                done(self.status.as_ref().map(|(s, _)| s.clone()).unwrap_or_else(|| "Updated".into()))
            }
            "add_framework" => {
                self.mcp_page_arg(a)?;
                let fw = match str_arg(a, "framework")? {
                    "bootstrap" => Framework::Bootstrap,
                    "tailwind" => Framework::Tailwind,
                    other => return Err(format!("unknown framework '{other}'")),
                };
                if frameworks::uses(&self.ps_ref().page.doc, fw) {
                    return done(format!("{} is already linked", fw.name()));
                }
                self.page().checkpoint(&format!("AI: add {}", fw.name()));
                frameworks::ensure(self.page(), fw);
                self.after_mcp_edit(None);
                done(format!("{} added", fw.name()))
            }
            "select" => {
                let n = self.mcp_target(a, false)?;
                self.after_mcp_edit(Some(n));
                done(format!("Selected {}", describe(&self.ps_ref().page.doc, n)))
            }
            "set_device" => {
                if let Some(w) = a.get("width").and_then(Value::as_f64) {
                    self.custom_width = w.clamp(240.0, 2560.0) as f32;
                    self.device = crate::app::Device { name: "Custom", icon: "↔", width: self.custom_width, height: 800.0 };
                } else {
                    let d = str_arg(a, "device")?;
                    self.device = *DEVICES.iter().find(|x| x.name.eq_ignore_ascii_case(d)).ok_or_else(|| format!("unknown device '{d}'"))?;
                }
                let (w, h) = self.viewport();
                done(format!("Device: {} ({w}×{h})", self.device.name))
            }
            "undo" | "redo" => {
                self.mcp_page_arg(a)?;
                let label = if name == "undo" { self.page().undo() } else { self.page().redo() };
                self.after_mcp_edit(None);
                match label {
                    Some(l) => done(format!("{}: {l}", if name == "undo" { "Undid" } else { "Redid" })),
                    None => done("Nothing to do"),
                }
            }
            "get_screenshot" => {
                let full_window = a.get("full_window").and_then(Value::as_bool).unwrap_or(false);
                if !full_window && (self.pages.is_empty() || self.canvas_rect.is_none()) {
                    return Err("no page is shown; open a page or pass full_window=true".into());
                }
                Ok(Outcome::Screenshot { full_window })
            }
            "list_library" => {
                let mut out = String::from("Templates (new_page):\n");
                for t in TEMPLATES {
                    out.push_str(&format!("- {}: {}\n", t.name, t.description));
                }
                out.push_str("\nBlocks (insert_block):\n");
                for b in BLOCKS {
                    out.push_str(&format!("- {} [{}]\n", b.name, b.category));
                }
                done(out)
            }
            _ => Err(format!("unknown tool '{name}'")),
        }
    }

    fn mcp_sheet(&mut self, a: &Value) -> Result<SheetSource, String> {
        match a.get("sheet").and_then(Value::as_u64) {
            Some(i) => {
                let src = self.page().sheets().get(i as usize).map(|s| s.source).ok_or_else(|| format!("no stylesheet {i}; see get_css"))?;
                if !self.ps_ref().page.is_sheet_editable(src) {
                    return Err(format!("stylesheet {i} is read-only (framework CSS); write to an editable sheet instead"));
                }
                Ok(src)
            }
            None => Ok(self.default_sheet()),
        }
    }

    pub fn push_recent_path(&mut self, p: &Path) {
        let s = p.to_string_lossy().to_string();
        self.recent.retain(|r| *r != s);
        self.recent.insert(0, s);
        self.recent.truncate(12);
    }
}

fn escape_text(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

/// Crops the screenshot to `region` (points), scales it down if huge and encodes a PNG.
fn screenshot_png(img: &egui::ColorImage, region: Option<egui::Rect>, ppp: f32) -> Result<Vec<u8>, String> {
    let (w, h) = (img.size[0] as u32, img.size[1] as u32);
    let (x0, y0, x1, y1) = match region {
        Some(r) => (
            ((r.min.x * ppp).max(0.0) as u32).min(w),
            ((r.min.y * ppp).max(0.0) as u32).min(h),
            ((r.max.x * ppp) as u32).min(w),
            ((r.max.y * ppp) as u32).min(h),
        ),
        None => (0, 0, w, h),
    };
    if x1 <= x0 || y1 <= y0 {
        return Err("nothing visible to capture".into());
    }
    let mut out = image::RgbaImage::new(x1 - x0, y1 - y0);
    for y in y0..y1 {
        for x in x0..x1 {
            let c = img.pixels[(y * w + x) as usize];
            out.put_pixel(x - x0, y - y0, image::Rgba([c.r(), c.g(), c.b(), 255]));
        }
    }
    let max = 1600;
    if out.width() > max || out.height() > max {
        let s = max as f32 / out.width().max(out.height()) as f32;
        out = image::imageops::resize(&out, (out.width() as f32 * s) as u32, (out.height() as f32 * s) as u32, image::imageops::FilterType::Triangle);
    }
    let mut png = Vec::new();
    out.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(png)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn query_and_outline() {
        let doc = html::parse_document("<html><body><main><h1 class=t>Hi <b>there</b></h1><p>x</p></main></body></html>");
        let found = query_selector_all(&doc, "main .t").unwrap();
        assert_eq!(found.len(), 1);
        let mut out = String::new();
        outline(&doc, doc.root(), 0, 12, &mut out);
        assert!(out.contains("<h1.t> \"Hi there\""), "{out}");
        assert!(!out.contains("<b>"), "inline children are folded into the text preview: {out}");
        assert!(query_selector_all(&doc, "!!").is_err());
    }

    #[test]
    fn tool_list_is_valid() {
        let t = tools();
        let arr = t.as_array().unwrap();
        assert!(arr.len() > 20);
        for tool in arr {
            assert!(tool["name"].is_string());
            assert_eq!(tool["inputSchema"]["type"], "object");
        }
    }
}
