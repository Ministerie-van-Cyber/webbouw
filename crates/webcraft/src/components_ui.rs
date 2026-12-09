//! Components and master pages in the editor: creating them, keeping every page of the
//! site in step, and showing where they are on the canvas and in the tree.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{Color32, RichText, Ui};
use webcraft_core::components::{self as comp, Component, COMPONENT_ATTR, EDITABLE_ATTR};
use webcraft_core::dom::{Document, NodeId};
use webcraft_core::html::{self, WriteOptions};
use webcraft_core::page::InsertPosition;

use crate::app::WebCraftApp;

/// Outline colour of component instances.
pub const COMPONENT_COLOR: Color32 = Color32::from_rgb(168, 85, 247);
/// Outline colour of editable areas.
pub const EDITABLE_COLOR: Color32 = Color32::from_rgb(34, 197, 94);

#[derive(Default)]
pub struct ComponentsState {
    /// Components of the current site.
    pub list: Vec<Component>,
    scanned: Option<(PathBuf, Instant)>,
    pub create: Option<CreateDialog>,
    pub window_open: bool,
    /// Master pages of the site, found when the window or the new-page dialog opens.
    pub masters: Vec<PathBuf>,
    /// After saving a master page: the pages made from it.
    pub master_prompt: Option<(PathBuf, Vec<PathBuf>)>,
    /// (page revision, node) → whether that instance differs from its definition.
    diff_cache: Option<((u64, usize, NodeId), bool)>,
}

pub struct CreateDialog {
    pub node: NodeId,
    pub name: String,
}

/// What the element menu needs to know about components for one element.
#[derive(Default, Clone)]
pub struct CompInfo {
    /// The component the element belongs to (its own or an ancestor's).
    pub instance: Option<String>,
    /// The element itself is an editable area.
    pub editable: bool,
    /// Editable areas can be made here (not html/head/body).
    pub can_mark: bool,
}

impl CompInfo {
    pub fn of(doc: &Document, id: NodeId) -> Self {
        let Some(el) = doc.element(id) else { return Self::default() };
        Self {
            instance: comp::instance_root(doc, id).and_then(|r| comp::component_of(doc, r)).map(str::to_string),
            editable: el.attr(EDITABLE_ATTR).is_some(),
            can_mark: !matches!(el.tag.as_str(), "html" | "head" | "body" | "title" | "meta" | "link" | "script" | "style"),
        }
    }
}

/// The HTML pages of a site (not the component definitions).
pub fn site_pages(site: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 6 || out.len() > 2000 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target" | "vendor" | comp::COMPONENTS_DIR) {
                continue;
            }
            if p.is_dir() {
                walk(&p, depth + 1, out);
            } else if matches!(p.extension().and_then(|x| x.to_str()), Some("html" | "htm")) {
                out.push(p);
            }
        }
    }
    walk(site, 0, &mut out);
    out.sort();
    out
}

impl WebCraftApp {
    /// The folder that holds the site: the open folder, or the active page's folder.
    pub fn site_root(&self) -> Option<PathBuf> {
        self.project_root.clone().or_else(|| self.pages.get(self.active).and_then(|p| p.page.base_dir()))
    }

    /// Re-reads the component list now and then (and when the site changes).
    pub fn refresh_components(&mut self, force: bool) {
        let site = self.site_root();
        let stale = match (&self.components.scanned, &site) {
            (Some((p, t)), Some(s)) => p != s || t.elapsed() > Duration::from_secs(3),
            (None, Some(_)) => true,
            (_, None) => {
                self.components.list.clear();
                self.components.scanned = None;
                return;
            }
        };
        if let Some(s) = site {
            if stale || force {
                self.components.list = comp::list_components(&s);
                self.components.scanned = Some((s, Instant::now()));
            }
        }
    }

    pub fn component_html(&mut self, name: &str) -> Option<String> {
        self.refresh_components(false);
        self.components.list.iter().find(|c| c.name == name).map(|c| c.html.clone())
    }

    // -----------------------------------------------------------------------------------------
    // Site-wide changes

    /// Runs `f` on every page of the site: open pages in memory (undoable, saved by the
    /// user), the others directly on disk. `f` gets the page's folder and returns whether it
    /// changed anything. Returns the number of pages changed.
    fn for_each_site_page(&mut self, label: &str, mut f: impl FnMut(&mut Document, &Path) -> bool) -> usize {
        let site = self.site_root();
        let mut changed = 0;
        let mut open_paths = Vec::new();
        for i in 0..self.pages.len() {
            let dir = self.pages[i].page.base_dir().or_else(|| site.clone()).unwrap_or_default();
            if let Some(p) = &self.pages[i].page.path {
                open_paths.push(p.clone());
            }
            let mut doc = self.pages[i].page.doc.clone();
            if f(&mut doc, &dir) {
                let ps = &mut self.pages[i];
                ps.page.checkpoint(label);
                ps.page.doc = doc;
                ps.page.touch();
                if ps.selected.is_some_and(|s| !ps.page.doc.exists(s) || ps.page.doc.parent(s).is_none()) {
                    ps.selected = None;
                }
                changed += 1;
            }
        }
        let Some(site) = site else { return changed };
        for path in site_pages(&site) {
            if open_paths.contains(&path) {
                continue;
            }
            let Ok(src) = std::fs::read_to_string(&path) else { continue };
            let mut doc = html::parse_document(&src);
            let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
            if f(&mut doc, &dir) {
                match std::fs::write(&path, html::write_document(&doc, &WriteOptions::default())) {
                    Ok(()) => changed += 1,
                    Err(e) => self.set_status(format!("Could not write {}: {e}", path.display())),
                }
            }
        }
        if self.pages.get(self.active).is_some() {
            self.code.synced = None;
        }
        changed
    }

    // -----------------------------------------------------------------------------------------
    // Components

    pub fn start_create_component(&mut self, node: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let name = doc
            .element(node)
            .map(|e| e.classes().next().map(str::to_string).or_else(|| e.id().map(str::to_string)).unwrap_or_else(|| e.tag.clone()))
            .unwrap_or_default();
        self.components.create = Some(CreateDialog { node, name });
    }

    fn create_component(&mut self, node: NodeId, display: &str) -> Result<(), String> {
        let Some(site) = self.site_root() else {
            return Err("Save the page or open a site folder first: components are stored with the site".into());
        };
        let name = comp::slug(display);
        if name.is_empty() {
            return Err("Give the component a name".into());
        }
        let dir = comp::components_dir(&site);
        let path = dir.join(format!("{name}.html"));
        if path.exists() {
            return Err(format!("A component called “{name}” already exists"));
        }
        let doc = &self.ps_ref().page.doc;
        if comp::instance_root(doc, node).is_some() {
            return Err("This element is already part of a component".into());
        }
        let def = comp::definition_from(doc, node, &name);
        std::fs::create_dir_all(&dir).and_then(|_| std::fs::write(&path, def)).map_err(|e| format!("Could not save the component: {e}"))?;
        self.page().checkpoint(&format!("Make component {name}"));
        if let Some(el) = self.page().doc.element_mut(node) {
            el.set_attr(COMPONENT_ATTR, &name);
        }
        self.page().touch();
        self.refresh_components(true);
        self.set_status(format!("Created component “{name}”: find it in the library; mark parts that differ per copy as editable areas"));
        Ok(())
    }

    pub fn create_component_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut d) = self.components.create.take() else { return };
        let mut open = true;
        let mut go = false;
        egui::Window::new("Create component").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            ui.label("A component is reused on many pages. Change one copy and update them all at once.");
            ui.horizontal(|ui| {
                ui.label("Name");
                let r = ui.text_edit_singleline(&mut d.name);
                if ui.memory(|m| m.focused().is_none()) {
                    r.request_focus();
                }
                if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    go = true;
                }
            });
            ui.label(RichText::new("Tip: right-click a part of it → Component → Make editable area, for text or images that differ per copy.").small().weak());
            if ui.button("Create").clicked() {
                go = true;
            }
        });
        if go {
            match self.create_component(d.node, &d.name) {
                Ok(()) => return,
                Err(e) => self.set_status(e),
            }
        }
        if open {
            self.components.create = Some(d);
        }
    }

    pub fn insert_component(&mut self, name: &str, target: Option<NodeId>, pos: Option<InsertPosition>) {
        let Some(html) = self.component_html(name) else {
            self.set_status(format!("Component “{name}” not found"));
            return;
        };
        self.insert_snippet(&format!("component {name}"), &html, "", None, target, pos);
    }

    /// Makes this copy the definition and updates every copy in the site.
    pub fn update_component_from(&mut self, node: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let Some(inst) = comp::instance_root(doc, node) else { return };
        let Some(name) = comp::component_of(doc, inst).map(str::to_string) else { return };
        let Some(site) = self.site_root() else { return };
        let def = comp::definition_from(doc, inst, &name);
        let path = comp::components_dir(&site).join(format!("{name}.html"));
        if let Err(e) = std::fs::create_dir_all(comp::components_dir(&site)).and_then(|_| std::fs::write(&path, &def)) {
            self.set_status(format!("Could not save the component: {e}"));
            return;
        }
        self.refresh_components(true);
        let mut copies = 0;
        let pages = self.for_each_site_page(&format!("Update component {name}"), |doc, _| {
            let n = comp::update_instances(doc, &name, &def);
            copies += n;
            n > 0
        });
        self.components.diff_cache = None;
        self.set_status(format!("Updated “{name}”: {copies} other cop{} on {pages} page{}", if copies == 1 { "y" } else { "ies" }, if pages == 1 { "" } else { "s" }));
    }

    /// Throws away the changes made to one copy.
    pub fn revert_instance(&mut self, node: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let Some(inst) = comp::instance_root(doc, node) else { return };
        let Some(name) = comp::component_of(doc, inst).map(str::to_string) else { return };
        let Some(def) = self.component_html(&name) else {
            self.set_status(format!("The definition of “{name}” is missing; use Detach to keep this copy as plain HTML"));
            return;
        };
        let Some((d, droot)) = comp::parse_definition(&def) else { return };
        self.page().checkpoint(&format!("Revert to component {name}"));
        let new = comp::update_instance(&mut self.page().doc, inst, &name, &d, droot);
        self.page().touch();
        self.select(Some(new));
        self.components.diff_cache = None;
    }

    pub fn detach_instance(&mut self, node: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let Some(inst) = comp::instance_root(doc, node) else { return };
        self.page().checkpoint("Detach from component");
        comp::detach_instance(&mut self.page().doc, inst);
        self.page().touch();
        self.set_status("Detached: this copy is plain HTML now and no longer updates");
    }

    pub fn delete_component(&mut self, name: &str) {
        let Some(site) = self.site_root() else { return };
        let path = comp::components_dir(&site).join(format!("{name}.html"));
        if let Err(e) = std::fs::remove_file(&path) {
            self.set_status(format!("Could not delete the component: {e}"));
            return;
        }
        let name = name.to_string();
        let pages = self.for_each_site_page(&format!("Delete component {name}"), |doc, _| {
            let list = comp::instances(doc, Some(&name));
            for n in &list {
                comp::detach_instance(doc, *n);
            }
            !list.is_empty()
        });
        self.refresh_components(true);
        self.set_status(format!("Deleted “{name}”; its copies on {pages} page{} stay as plain HTML", if pages == 1 { "" } else { "s" }));
    }

    pub fn toggle_editable(&mut self, node: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let Some(el) = doc.element(node) else { return };
        if el.attr(EDITABLE_ATTR).is_some() {
            self.page().checkpoint("Remove editable area");
            if let Some(el) = self.page().doc.element_mut(node) {
                el.remove_attr(EDITABLE_ATTR);
            }
            self.page().touch();
            return;
        }
        // A readable name, unique within the page.
        let base = el.id().map(str::to_string).or_else(|| el.classes().next().map(str::to_string)).unwrap_or_else(|| el.tag.clone());
        let base = comp::slug(&base);
        let used: Vec<String> = doc.descendants(doc.root()).iter().filter_map(|n| doc.element(*n)?.attr(EDITABLE_ATTR).map(str::to_string)).collect();
        let mut name = base.clone();
        let mut i = 2;
        while used.contains(&name) {
            name = format!("{base}-{i}");
            i += 1;
        }
        self.page().checkpoint("Make editable area");
        if let Some(el) = self.page().doc.element_mut(node) {
            el.set_attr(EDITABLE_ATTR, &name);
        }
        self.page().touch();
        let in_component = comp::instance_root(&self.ps_ref().page.doc, node).is_some();
        self.set_status(if in_component {
            format!("“{name}” is editable: each copy keeps its own content here. Update the component to share this")
        } else {
            format!("“{name}” is editable: this page is now a master page; pages made from it keep their own content here")
        });
    }

    /// The component bar at the top of the Element panel.
    pub fn component_bar(&mut self, ui: &mut Ui, id: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let Some(inst) = comp::instance_root(doc, id) else {
            if let Some((_, name)) = comp::editable_area_of(doc, id) {
                ui.label(RichText::new(format!("✏ In editable area “{name}”")).color(EDITABLE_COLOR).small());
            }
            return;
        };
        let name = comp::component_of(doc, inst).unwrap_or_default().to_string();
        let area = comp::editable_area_of(doc, id).filter(|(a, _)| doc.is_ancestor_of(inst, *a) || *a == inst);
        let key = (self.ps_ref().page.revision(), self.active, inst);
        let differs = match self.components.diff_cache {
            Some((k, d)) if k == key => Some(d),
            _ => {
                let d = self.component_html(&name).map(|def| comp::instance_differs(&self.ps_ref().page.doc, inst, &def));
                if let Some(d) = d {
                    self.components.diff_cache = Some((key, d));
                }
                d
            }
        };
        egui::Frame::NONE.fill(COMPONENT_COLOR.gamma_multiply(0.18)).corner_radius(4.0).inner_margin(6.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("♦ Component “{name}”")).color(COMPONENT_COLOR).strong());
                match differs {
                    None => {
                        ui.label(RichText::new("definition missing").color(Color32::from_rgb(230, 120, 60)));
                    }
                    Some(true) => {
                        ui.label(RichText::new("this copy is changed").color(Color32::from_rgb(230, 170, 60)));
                    }
                    Some(false) => {
                        ui.label(RichText::new("in sync").weak());
                    }
                }
            });
            if let Some((_, a)) = &area {
                ui.label(RichText::new(format!("✏ Editable area “{a}”: changes here stay on this copy")).small().color(EDITABLE_COLOR));
            }
            ui.horizontal_wrapped(|ui| {
                if differs != Some(false) {
                    if ui.small_button("Update all copies").on_hover_text("Use this copy as the component and update it on every page").clicked() {
                        self.update_component_from(id);
                    }
                }
                if differs == Some(true) && ui.small_button("Revert").on_hover_text("Undo the changes to this copy").clicked() {
                    self.revert_instance(id);
                }
                if ui.small_button("Detach").on_hover_text("Make this copy plain HTML that no longer updates").clicked() {
                    self.detach_instance(id);
                }
                if inst != id && ui.small_button("Select component").clicked() {
                    self.select(Some(inst));
                }
            });
        });
        ui.add_space(4.0);
    }

    // -----------------------------------------------------------------------------------------
    // Master pages

    pub fn scan_masters(&mut self) {
        let Some(site) = self.site_root() else {
            self.components.masters.clear();
            return;
        };
        self.components.masters = site_pages(&site)
            .into_iter()
            .filter(|p| {
                let open = self.pages.iter().find(|ps| ps.page.path.as_deref() == Some(p.as_path()));
                match open {
                    Some(ps) => comp::is_master(&ps.page.doc),
                    None => std::fs::read_to_string(p).is_ok_and(|s| comp::is_master(&html::parse_document(&s))),
                }
            })
            .collect();
    }

    fn master_doc(&self, master: &Path) -> Option<Document> {
        if let Some(ps) = self.pages.iter().find(|ps| ps.page.path.as_deref() == Some(master)) {
            return Some(ps.page.doc.clone());
        }
        std::fs::read_to_string(master).ok().map(|s| html::parse_document(&s))
    }

    /// Pages (open or on disk) made from `master`.
    pub fn pages_using_master(&self, master: &Path) -> Vec<PathBuf> {
        let Some(site) = self.site_root() else { return Vec::new() };
        site_pages(&site)
            .into_iter()
            .filter(|p| p != master)
            .filter(|p| {
                let doc = match self.pages.iter().find(|ps| ps.page.path.as_deref() == Some(p.as_path())) {
                    Some(ps) => Some(ps.page.doc.clone()),
                    None => std::fs::read_to_string(p).ok().map(|s| html::parse_document(&s)),
                };
                let dir = p.parent().unwrap_or(Path::new(""));
                doc.and_then(|d| comp::master_of(&d)).is_some_and(|m| same_file(&dir.join(m), master))
            })
            .collect()
    }

    /// Creates a page from a master page; its links are adjusted when it lives elsewhere.
    pub fn create_page_from_master(&mut self, master: &Path, file_name: &str) {
        let Some(mut doc) = self.master_doc(master) else {
            self.set_status("Could not read the master page");
            return;
        };
        let name = file_name.trim();
        let name = if name.ends_with(".html") || name.ends_with(".htm") { name.to_string() } else { format!("{name}.html") };
        let mdir = master.parent().map(Path::to_path_buf).unwrap_or_default();
        let path = self.site_root().unwrap_or_else(|| mdir.clone()).join(&name);
        if path.exists() {
            self.set_status(format!("{name} already exists"));
            return;
        }
        let pdir = path.parent().map(Path::to_path_buf).unwrap_or_default();
        comp::rebase_links(&mut doc, &mdir, &pdir);
        if let Some(h) = doc.html_element() {
            let r = comp::relative_path(&pdir, master);
            if let Some(el) = doc.element_mut(h) {
                el.set_attr(comp::MASTER_ATTR, &r);
            }
        }
        if let Some(t) = doc.find_first(doc.root(), "title") {
            let stem = Path::new(&name).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            let mut title: String = stem.replace(['-', '_'], " ");
            if let Some(f) = title.get(0..1) {
                title = f.to_uppercase() + &title[1..];
            }
            doc.set_text_content(t, &title);
        }
        let src = html::write_document(&doc, &WriteOptions::default());
        if let Err(e) = std::fs::write(&path, src) {
            self.set_status(format!("Could not create page: {e}"));
            return;
        }
        self.refresh_project();
        self.open_page(&path);
        self.set_status(format!("Created {name} from {} – edit the green editable areas", master.file_name().unwrap_or_default().to_string_lossy()));
    }

    /// Re-applies a master page to every page made from it.
    pub fn update_pages_from_master(&mut self, master: &Path) {
        let Some(mdoc) = self.master_doc(master) else { return };
        let mdir = master.parent().map(Path::to_path_buf).unwrap_or_default();
        let master = master.to_path_buf();
        let n = self.for_each_site_page("Update from master page", |doc, dir| {
            let Some(r) = comp::master_of(doc) else { return false };
            if !same_file(&dir.join(&r), &master) {
                return false;
            }
            let mut m = mdoc.clone();
            comp::rebase_links(&mut m, &mdir, dir);
            let before = html::write_document(doc, &WriteOptions::default());
            comp::apply_master(doc, &m, &r);
            html::write_document(doc, &WriteOptions::default()) != before
        });
        self.components.master_prompt = None;
        self.set_status(format!("Updated {n} page{} from {}", if n == 1 { "" } else { "s" }, master.file_name().unwrap_or_default().to_string_lossy()));
    }

    /// After saving: offer to update the pages made from this master.
    pub fn after_save_master_check(&mut self) {
        let Some(path) = self.ps_ref().page.path.clone() else { return };
        if !comp::is_master(&self.ps_ref().page.doc) {
            return;
        }
        let users = self.pages_using_master(&path);
        if !users.is_empty() {
            self.components.master_prompt = Some((path, users));
        }
    }

    /// Banners above the canvas: updating pages after a master was saved, and a note on
    /// pages made from a master.
    pub fn master_banner(&mut self, ui: &mut Ui) {
        let path = self.ps_ref().page.path.clone();
        if let Some((master, users)) = self.components.master_prompt.clone() {
            if path.as_ref() == Some(&master) {
                egui::Frame::NONE.fill(Color32::from_rgb(30, 90, 60)).inner_margin(egui::Margin::symmetric(8, 4)).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let n = users.len();
                        ui.label(RichText::new(format!("{n} page{} {} made from this master page.", if n == 1 { "" } else { "s" }, if n == 1 { "is" } else { "are" })).color(Color32::WHITE));
                        if ui.button("Update them").on_hover_text(users.iter().map(|u| u.display().to_string()).collect::<Vec<_>>().join("\n")).clicked() {
                            self.update_pages_from_master(&master);
                        }
                        if ui.button("Not now").clicked() {
                            self.components.master_prompt = None;
                        }
                    });
                });
                return;
            }
        }
        let doc = &self.ps_ref().page.doc;
        let Some(r) = comp::master_of(doc) else { return };
        let Some(dir) = self.ps_ref().page.base_dir() else { return };
        let mpath = dir.join(&r);
        egui::Frame::NONE.fill(EDITABLE_COLOR.gamma_multiply(0.15)).inner_margin(egui::Margin::symmetric(8, 3)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Made from master page {r}: only the green editable areas belong to this page.")).small());
                if ui.small_button("Open master").clicked() {
                    self.open_page(&mpath);
                }
                if ui.small_button("Update from master").clicked() {
                    if let Some(mut m) = self.master_doc(&mpath) {
                        comp::rebase_links(&mut m, mpath.parent().unwrap_or(Path::new("")), &dir);
                        self.page().checkpoint("Update from master page");
                        comp::apply_master(&mut self.page().doc, &m, &r);
                        self.page().touch();
                        self.ps().selected = None;
                        self.code.synced = None;
                    }
                }
            });
        });
    }

    // -----------------------------------------------------------------------------------------
    // Window

    pub fn components_window(&mut self, ctx: &egui::Context) {
        if !self.components.window_open {
            return;
        }
        self.refresh_components(false);
        let mut open = true;
        let mut insert = None;
        let mut delete = None;
        let mut update_master = None;
        let mut open_page = None;
        let mut new_from = None;
        let list: Vec<String> = self.components.list.iter().map(|c| c.name.clone()).collect();
        let masters = self.components.masters.clone();
        let site = self.site_root();
        egui::Window::new("Components & master pages").default_width(420.0).open(&mut open).show(ctx, |ui| {
            let Some(site) = &site else {
                ui.label("Open a site folder (or save the page) to use components and master pages.");
                return;
            };
            ui.label(RichText::new("Components").strong());
            if list.is_empty() {
                ui.label(RichText::new("None yet. Right-click an element → Component → Create component…").weak());
            }
            for name in &list {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(format!("♦ {name}")).color(COMPONENT_COLOR));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Delete").on_hover_text("Delete the component; copies stay as plain HTML").clicked() {
                            delete = Some(name.clone());
                        }
                        if ui.small_button("Insert").clicked() {
                            insert = Some(name.clone());
                        }
                    });
                });
            }
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(RichText::new("Master pages").strong());
                if ui.small_button("Refresh").clicked() {
                    self.scan_masters();
                }
            });
            if masters.is_empty() {
                ui.label(RichText::new("None yet. Mark areas of a page as editable (right-click → Component → Make editable area) to turn it into a master page.").weak());
            }
            for m in &masters {
                let rel = m.strip_prefix(site).unwrap_or(m).display().to_string();
                ui.horizontal(|ui| {
                    if ui.link(&rel).clicked() {
                        open_page = Some(m.clone());
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("Update pages").on_hover_text("Apply the master to every page made from it").clicked() {
                            update_master = Some(m.clone());
                        }
                        if ui.small_button("New page").clicked() {
                            new_from = Some(m.clone());
                        }
                    });
                });
            }
        });
        if !open {
            self.components.window_open = false;
        }
        if let Some(n) = insert {
            self.insert_component(&n, None, None);
        }
        if let Some(n) = delete {
            self.delete_component(&n);
        }
        if let Some(m) = update_master {
            self.update_pages_from_master(&m);
        }
        if let Some(p) = open_page {
            self.open_page(&p);
        }
        if let Some(m) = new_from {
            self.open_new_page_dialog(Some(m));
        }
    }

    pub fn open_components_window(&mut self) {
        self.refresh_components(true);
        self.scan_masters();
        self.components.window_open = true;
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
