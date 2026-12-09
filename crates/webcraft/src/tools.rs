//! Smaller tools: undo history panel, find & replace, page check, reloading files changed by
//! other programs, and the user's own saved blocks.

use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Color32, RichText, Ui};
use serde::{Deserialize, Serialize};
use webcraft_core::check::{self, Issue, Match, Severity};
use webcraft_core::css;
use webcraft_core::dom::NodeId;
use webcraft_core::html::{self, WriteOptions};
use webcraft_core::page::InsertPosition;

use crate::app::WebCraftApp;

// ---------------------------------------------------------------------------------------------
// State

#[derive(Default)]
pub struct FindState {
    pub open: bool,
    pub needle: String,
    pub replace: String,
    pub case: bool,
    pub attrs: bool,
    focus: bool,
    cache: Option<((u64, String, bool, bool), Vec<Match>)>,
}

#[derive(Default)]
pub struct CheckState {
    pub open: bool,
    issues: Option<(u64, usize, Vec<Issue>)>,
    hide_tips: bool,
}

/// A block the user saved from a page, available in the library of every project.
#[derive(Clone, Serialize, Deserialize)]
pub struct CustomBlock {
    pub name: String,
    pub html: String,
    #[serde(default)]
    pub css: String,
}

pub struct SaveBlockDialog {
    pub node: NodeId,
    pub name: String,
    pub with_css: bool,
}

pub struct ToolsState {
    pub find: FindState,
    pub check: CheckState,
    pub my_blocks: Vec<CustomBlock>,
    pub save_block: Option<SaveBlockDialog>,
    last_disk_check: Instant,
    /// Pages (by file) whose file changed on disk while they had unsaved edits.
    pub conflicts: HashSet<PathBuf>,
}

impl Default for ToolsState {
    fn default() -> Self {
        ToolsState {
            find: FindState::default(),
            check: CheckState::default(),
            my_blocks: load_blocks(),
            save_block: None,
            last_disk_check: Instant::now(),
            conflicts: HashSet::new(),
        }
    }
}

fn blocks_path() -> Option<PathBuf> {
    eframe::storage_dir("webcraft").map(|d| d.join("blocks.json"))
}

fn load_blocks() -> Vec<CustomBlock> {
    blocks_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

fn store_blocks(blocks: &[CustomBlock]) -> Result<(), String> {
    let p = blocks_path().ok_or("no data folder")?;
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    std::fs::write(&p, serde_json::to_string_pretty(blocks).unwrap_or_default()).map_err(|e| e.to_string())
}

impl WebCraftApp {
    // -----------------------------------------------------------------------------------------
    // History

    pub fn history_ui(&mut self, ui: &mut Ui) {
        let (undo, redo) = self.ps_ref().page.history_labels();
        ui.label(RichText::new("Click a step to go back (or forward) to it.").small().weak());
        ui.add_space(4.0);
        let mut go: Option<(bool, usize)> = None; // (undo?, steps)
        for (i, l) in redo.iter().enumerate().rev() {
            if ui.add(egui::Button::new(RichText::new(l).weak().italics()).frame(false)).on_hover_text("Redo up to here").clicked() {
                go = Some((false, i + 1));
            }
        }
        ui.horizontal(|ui| {
            ui.label(RichText::new("●").color(crate::ui_canvas::ACCENT));
            ui.label(RichText::new(if undo.is_empty() { "Opened" } else { undo.last().map(String::as_str).unwrap_or("") }).strong());
            ui.label(RichText::new("(now)").small().weak());
        });
        let n = undo.len();
        for (k, l) in undo.iter().enumerate().rev().skip(1) {
            if ui.add(egui::Button::new(l).frame(false)).on_hover_text("Undo back to this step").clicked() {
                go = Some((true, n - 1 - k));
            }
        }
        if n > 0 && ui.add(egui::Button::new(RichText::new("Opened").weak()).frame(false)).clicked() {
            go = Some((true, n));
        }
        if let Some((back, steps)) = go {
            for _ in 0..steps {
                if back {
                    self.undo();
                } else {
                    self.redo();
                }
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Find & replace

    pub fn open_find(&mut self) {
        self.tools.find.open = true;
        self.tools.find.focus = true;
    }

    pub fn find_window(&mut self, ctx: &egui::Context) {
        if !self.tools.find.open || self.pages.is_empty() {
            return;
        }
        let mut open = true;
        let mut select = None;
        let mut replace_all = false;
        let mut replace_one: Option<Match> = None;
        let rev = self.ps_ref().page.revision();
        let f = &mut self.tools.find;
        let key = (rev, f.needle.clone(), f.case, f.attrs);
        if f.cache.as_ref().map(|c| &c.0) != Some(&key) {
            let m = check::find(&self.pages[self.active].page.doc, &f.needle, f.case, f.attrs);
            f.cache = Some((key, m));
        }
        egui::Window::new("Find & replace").open(&mut open).default_width(380.0).resizable(true).show(ctx, |ui| {
            let f = &mut self.tools.find;
            egui::Grid::new("find_grid").num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                ui.label("Find");
                let r = ui.add(egui::TextEdit::singleline(&mut f.needle).desired_width(260.0));
                if f.focus {
                    r.request_focus();
                    f.focus = false;
                }
                ui.end_row();
                ui.label("Replace");
                ui.add(egui::TextEdit::singleline(&mut f.replace).desired_width(260.0));
                ui.end_row();
            });
            ui.horizontal(|ui| {
                ui.checkbox(&mut f.case, "Match case");
                ui.checkbox(&mut f.attrs, "Also in attributes (links, classes, alt…)");
            });
            let matches = f.cache.as_ref().map(|c| c.1.clone()).unwrap_or_default();
            ui.horizontal(|ui| {
                ui.label(if f.needle.is_empty() { String::new() } else { format!("{} match{}", matches.len(), if matches.len() == 1 { "" } else { "es" }) });
                if ui.add_enabled(!matches.is_empty(), egui::Button::new("Replace all")).clicked() {
                    replace_all = true;
                }
            });
            ui.separator();
            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                for m in &matches {
                    ui.horizontal(|ui| {
                        let doc = &self.pages[self.active].page.doc;
                        let tag = doc.tag(m.node).unwrap_or("");
                        let where_ = match &m.attr {
                            Some(a) => format!("<{tag} {a}>"),
                            None => format!("<{tag}>"),
                        };
                        if ui.add(egui::Button::new(RichText::new(where_).monospace().small()).frame(false)).clicked() {
                            select = Some(m.node);
                        }
                        if ui.add(egui::Label::new(RichText::new(&m.snippet).small()).sense(egui::Sense::click()).truncate()).clicked() {
                            select = Some(m.node);
                        }
                        if ui.small_button("Replace").clicked() {
                            replace_one = Some(m.clone());
                        }
                    });
                }
            });
        });
        let (needle, with, case, attrs) = {
            let f = &self.tools.find;
            (f.needle.clone(), f.replace.clone(), f.case, f.attrs)
        };
        if replace_all {
            self.page().checkpoint(&format!("Replace “{needle}”"));
            let n = check::replace_all(&mut self.page().doc, &needle, &with, case, attrs);
            self.page().touch();
            self.set_status(format!("Replaced {n} occurrence{}", if n == 1 { "" } else { "s" }));
        }
        if let Some(m) = replace_one {
            // Replace within this element only (its own text, or the one attribute).
            self.page().checkpoint(&format!("Replace “{needle}”"));
            let doc = &mut self.page().doc;
            match &m.attr {
                Some(a) => {
                    if let Some(e) = doc.element_mut(m.node) {
                        if let Some(v) = e.attr(a).map(str::to_string) {
                            let nv = replace_case(&v, &needle, &with, case);
                            e.set_attr(a, &nv);
                        }
                    }
                }
                None => {
                    for c in doc.children(m.node).to_vec() {
                        if let webcraft_core::dom::NodeKind::Text(t) = &mut doc.node_mut(c).kind {
                            *t = replace_case(t, &needle, &with, case);
                        }
                    }
                }
            }
            self.page().touch();
            select = Some(m.node);
        }
        if let Some(n) = select {
            self.select(Some(n));
            self.ps().scroll_to_selection = true;
        }
        if !open {
            self.tools.find.open = false;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Page check

    pub fn check_window(&mut self, ctx: &egui::Context) {
        if !self.tools.check.open || self.pages.is_empty() {
            return;
        }
        let rev = self.ps_ref().page.revision();
        let key_ok = self.tools.check.issues.as_ref().is_some_and(|(r, a, _)| *r == rev && *a == self.active);
        if !key_ok {
            let issues = check::check(&self.ps_ref().page);
            self.tools.check.issues = Some((rev, self.active, issues));
        }
        let issues = self.tools.check.issues.as_ref().map(|i| i.2.clone()).unwrap_or_default();
        let mut open = true;
        let mut select = None;
        let mut ask_ai = false;
        egui::Window::new(format!("Check {}", self.ps_ref().page.display_name())).open(&mut open).default_width(440.0).resizable(true).show(ctx, |ui| {
            let errors = issues.iter().filter(|i| i.severity == Severity::Error).count();
            let warnings = issues.iter().filter(|i| i.severity == Severity::Warning).count();
            let tips = issues.len() - errors - warnings;
            ui.horizontal(|ui| {
                if issues.is_empty() {
                    ui.colored_label(Color32::from_rgb(90, 180, 110), "✔ No problems found.");
                } else {
                    ui.label(format!("{errors} errors · {warnings} warnings · {tips} tips"));
                }
                ui.checkbox(&mut self.tools.check.hide_tips, "Hide tips");
            });
            ui.label(RichText::new("Checks links and images, alt texts, form labels, headings, ids and page metadata. Updates as you edit.").small().weak());
            ui.separator();
            egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                for i in &issues {
                    if self.tools.check.hide_tips && i.severity == Severity::Info {
                        continue;
                    }
                    let color = match i.severity {
                        Severity::Error => Color32::from_rgb(225, 95, 95),
                        Severity::Warning => Color32::from_rgb(230, 165, 60),
                        Severity::Info => Color32::from_rgb(110, 160, 230),
                    };
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(i.severity.label()).small().strong().color(color));
                        let r = ui.add(egui::Label::new(&i.message).sense(egui::Sense::click()));
                        if let Some(n) = i.node {
                            if r.on_hover_text("Click to select the element").clicked() {
                                select = Some(n);
                            }
                        }
                    });
                }
            });
            if self.ai.settings.enabled && issues.iter().any(|i| i.severity != Severity::Info) {
                ui.separator();
                if ui.button("✨ Ask the AI assistant to fix these").clicked() {
                    ask_ai = true;
                }
            }
        });
        if let Some(n) = select {
            if self.ps_ref().page.doc.exists(n) {
                self.select(Some(n));
                self.ps().scroll_to_selection = true;
            }
        }
        if ask_ai {
            let list: Vec<String> = issues.iter().filter(|i| i.severity != Severity::Info).map(|i| {
                let at = i.node.map(|n| format!(" (element id {})", n.0)).unwrap_or_default();
                format!("- {}{at}", i.message)
            }).collect();
            let prompt = format!("WebCraft's page check found these problems. Fix what you can (ask me for things only I know, like real link targets or image descriptions you can't infer):\n{}", list.join("\n"));
            self.ai_queue_prompt(&prompt);
        }
        if !open {
            self.tools.check.open = false;
        }
    }

    // -----------------------------------------------------------------------------------------
    // Files changed by other programs

    /// Reloads pages whose files were changed outside WebCraft (e.g. in VS Code). Pages with
    /// unsaved edits get a banner instead.
    pub fn watch_disk(&mut self, ctx: &egui::Context) {
        let since = self.tools.last_disk_check.elapsed();
        if since < Duration::from_secs(1) {
            // Keep a wake-up scheduled even when the window is idle.
            ctx.request_repaint_after(Duration::from_secs(1) - since);
            return;
        }
        self.tools.last_disk_check = Instant::now();
        ctx.request_repaint_after(Duration::from_secs(1));
        for i in 0..self.pages.len() {
            let page = &self.pages[i].page;
            if !page.changed_on_disk() {
                continue;
            }
            let Some(path) = page.path.clone() else { continue };
            if !path.exists() {
                continue;
            }
            let unsaved = page.dirty || page.externals.iter().any(|e| e.dirty);
            if unsaved {
                self.tools.conflicts.insert(path);
            } else {
                self.reload_page(i);
            }
        }
    }

    pub fn reload_page(&mut self, i: usize) {
        let ps = &mut self.pages[i];
        let sel_path = ps.selected.map(|s| ps.page.doc.path_of(s));
        let name = ps.page.display_name();
        match ps.page.reload_from_disk() {
            Ok(()) => {
                ps.selected = sel_path.and_then(|p| ps.page.doc.node_at_path(&p)).filter(|n| ps.page.doc.is_element(*n));
                ps.layout = None;
                ps.layout2 = None;
                if let Some(p) = &ps.page.path {
                    self.tools.conflicts.remove(p);
                }
                self.code.synced = None;
                self.set_status(format!("Reloaded {name} (changed on disk; Ctrl+Z goes back)"));
            }
            Err(e) => self.set_status(format!("Could not reload {name}: {e}")),
        }
    }

    /// Banner above the canvas when the active page changed on disk and has unsaved edits.
    pub fn disk_conflict_banner(&mut self, ui: &mut Ui) {
        let Some(path) = self.ps_ref().page.path.clone() else { return };
        if !self.tools.conflicts.contains(&path) {
            return;
        }
        egui::Frame::NONE.fill(Color32::from_rgb(110, 80, 20)).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new("This file was changed by another program, and you have unsaved edits.").color(Color32::WHITE));
                if ui.button("Load their version").clicked() {
                    let i = self.active;
                    self.reload_page(i);
                }
                if ui.button("Keep mine").clicked() {
                    self.page().accept_disk_state();
                    self.tools.conflicts.remove(&path);
                }
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // My blocks

    pub fn start_save_block(&mut self, node: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let name = doc
            .element(node)
            .map(|e| e.classes().next().map(str::to_string).or_else(|| e.id().map(str::to_string)).unwrap_or_else(|| e.tag.clone()))
            .unwrap_or_default();
        self.tools.save_block = Some(SaveBlockDialog { node, name, with_css: true });
    }

    /// CSS rules from the page's own stylesheets that style the element or its descendants.
    fn css_for_subtree(&mut self, node: NodeId) -> String {
        let infos: Vec<_> = self.page().sheets().to_vec();
        let page = &self.ps_ref().page;
        let doc = &page.doc;
        let mut nodes = doc.descendants(node);
        nodes.push(node);
        nodes.retain(|n| doc.is_element(*n));
        let mut out = css::Stylesheet::default();
        for info in infos {
            if !page.is_sheet_editable(info.source) {
                continue;
            }
            for (_, media, rule) in info.sheet.rules() {
                // Page-wide rules (resets, body/html styles) belong to the page, not the block.
                let global = rule.selector.split(',').all(|s| {
                    let s = s.trim().to_ascii_lowercase();
                    s.split(|c: char| c.is_whitespace() || c == '>').all(|p| p.is_empty() || matches!(p, "*" | "html" | "body" | ":root" | "*::before" | "*::after"))
                });
                if global {
                    continue;
                }
                let list = css::parse_selector_list(&rule.selector);
                if nodes.iter().any(|n| css::match_list(doc, *n, &list).is_some()) {
                    out.add_rule(rule.clone(), media);
                }
            }
        }
        out.to_css()
    }

    pub fn save_block_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.tools.save_block.take() else { return };
        let mut open = true;
        let mut save = false;
        egui::Window::new("Save as block").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Name");
                ui.text_edit_singleline(&mut d.name);
            });
            ui.checkbox(&mut d.with_css, "Include the CSS rules it uses");
            ui.label(RichText::new("Saved blocks appear under “My blocks” in the library of every project.").small().weak());
            if ui.add_enabled(!d.name.trim().is_empty(), egui::Button::new("Save block")).clicked() {
                save = true;
            }
        });
        if save && !self.pages.is_empty() && self.ps_ref().page.doc.exists(d.node) {
            let html = html::write_node(&self.ps_ref().page.doc, d.node, &WriteOptions::default());
            let css = if d.with_css { self.css_for_subtree(d.node) } else { String::new() };
            let name = d.name.trim().to_string();
            self.tools.my_blocks.retain(|b| b.name != name);
            self.tools.my_blocks.push(CustomBlock { name: name.clone(), html, css });
            match store_blocks(&self.tools.my_blocks) {
                Ok(()) => self.set_status(format!("Saved block “{name}”")),
                Err(e) => self.set_status(format!("Could not save the block: {e}")),
            }
        } else if open && !save {
            self.tools.save_block = Some(d);
        }
    }

    pub fn delete_my_block(&mut self, i: usize) {
        if i < self.tools.my_blocks.len() {
            let b = self.tools.my_blocks.remove(i);
            let _ = store_blocks(&self.tools.my_blocks);
            self.set_status(format!("Deleted block “{}”", b.name));
        }
    }

    pub fn insert_my_block(&mut self, i: usize, target: Option<NodeId>, pos: Option<InsertPosition>) {
        let Some(b) = self.tools.my_blocks.get(i).cloned() else { return };
        self.insert_snippet(&b.name, &b.html, &b.css, None, target, pos);
    }
}

fn replace_case(hay: &str, needle: &str, with: &str, case: bool) -> String {
    if case || needle.is_empty() {
        return hay.replace(needle, with);
    }
    let lower = hay.to_lowercase();
    if lower.len() != hay.len() {
        return hay.replace(needle, with);
    }
    let nl = needle.to_lowercase();
    let mut out = String::new();
    let mut i = 0;
    while let Some(p) = lower[i..].find(&nl) {
        out.push_str(&hay[i..i + p]);
        out.push_str(with);
        i += p + nl.len();
    }
    out.push_str(&hay[i..]);
    out
}
