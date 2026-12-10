//! Application state, actions, menus and the overall window layout.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::{Context, Key, KeyboardShortcut, Modifiers, RichText};
use webbouw_core::css::{self, RuleRef};
use webbouw_core::dom::NodeId;
use webbouw_core::html::{self, WriteOptions};
use webbouw_core::frameworks::{self, Framework};
use webbouw_core::library::{BLOCKS, TEMPLATES};
use webbouw_core::page::{InsertPosition, Page, SheetSource};
use webbouw_core::style::{self, ComputedStyle, MatchedRule};

use crate::images::ImageCache;
use crate::layout::Layout;
use crate::mcp::McpServer;
use crate::mcp_tools::PendingShot;
use crate::nietje::{self, Nietje};
use crate::preview::{self, PreviewServer};
use crate::welcome::Thumbnails;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DragPayload {
    Node(NodeId),
    Block(usize),
    /// One of the user's saved blocks.
    MyBlock(usize),
    /// One of the site's components (index into the component list).
    Component(usize),
    /// A file from the Assets panel (index into its list).
    Asset(usize),
}

#[derive(Clone, Copy, PartialEq)]
pub struct Device {
    pub name: &'static str,
    pub icon: &'static str,
    pub width: f32,
    pub height: f32,
}

pub const DEVICES: &[Device] = &[
    Device { name: "Desktop", icon: "🖥", width: 1280.0, height: 800.0 },
    Device { name: "Laptop", icon: "💻", width: 1024.0, height: 768.0 },
    Device { name: "Tablet", icon: "📟", width: 768.0, height: 1024.0 },
    Device { name: "Mobile", icon: "📱", width: 375.0, height: 812.0 },
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LeftTab {
    Library,
    Project,
    Assets,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RightTab {
    Element,
    Style,
    Css,
    History,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StyleTarget {
    Inline,
    Rule(SheetSource, RuleRef),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum InsertMode {
    Smart,
    After,
    Before,
    Inside,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum CodeTab {
    PageHtml,
    ElementHtml,
    Sheet(SheetSource),
}

pub struct CodeEditor {
    pub tab: CodeTab,
    pub text: String,
    pub dirty: bool,
    pub synced: Option<(u64, Option<NodeId>, CodeTab)>,
    pub error: Option<String>,
}

pub struct InlineEdit {
    pub node: NodeId,
    pub text: String,
    pub rect: egui::Rect,
    pub focus: bool,
    /// Last text selection (char indices) while the editor had focus.
    pub sel: Option<(usize, usize)>,
    /// Selection to restore on the next frame (after an effect was applied).
    pub set_cursor: Option<(usize, usize)>,
}

pub struct LayoutKey {
    pub revision: u64,
    pub viewport: (u32, u32),
    pub zoom: u32,
    pub images: u64,
}

pub struct PageState {
    pub page: Page,
    pub selected: Option<NodeId>,
    /// More selected elements (Ctrl+click), besides `selected`.
    pub extra: Vec<NodeId>,
    /// Elements hidden on the canvas only (not in the saved page).
    pub hidden: HashSet<NodeId>,
    pub hovered: Option<NodeId>,
    pub expanded: HashSet<NodeId>,
    pub layout: Option<(LayoutKey, Arc<Layout>)>,
    /// Layout of the side view, when it is open.
    pub layout2: Option<(LayoutKey, Arc<Layout>)>,
    /// Unscaled computed styles per viewport (main view first; a few are kept).
    pub styles: Vec<(u64, (u32, u32), Arc<HashMap<NodeId, ComputedStyle>>)>,
    pub matched: Option<((u64, Option<NodeId>, (u32, u32)), Vec<MatchedRule>)>,
    /// Full-screen overlay layers (CRT effect) per revision and viewport.
    pub overlay: Vec<(u64, (u32, u32), Arc<webbouw_core::screen_fx::ScreenOverlay>)>,
    /// The page's `@keyframes` per revision.
    pub keyframes: Option<(u64, Arc<webbouw_core::style::anim::Keyframes>)>,
    pub scroll_to_selection: bool,
    pub scroll_to_selection_tree: bool,
}

impl PageState {
    pub fn new(page: Page) -> Self {
        let mut expanded = HashSet::new();
        if let Some(h) = page.doc.html_element() {
            expanded.insert(h);
        }
        if let Some(b) = page.doc.body() {
            expanded.insert(b);
        }
        Self {
            page,
            selected: None,
            extra: Vec::new(),
            hidden: HashSet::new(),
            hovered: None,
            expanded,
            layout: None,
            layout2: None,
            styles: Vec::new(),
            matched: None,
            overlay: Vec::new(),
            keyframes: None,
            scroll_to_selection: false,
            scroll_to_selection_tree: false,
        }
    }

    pub fn select(&mut self, id: Option<NodeId>) {
        if self.selected != id {
            self.scroll_to_selection_tree = true;
        }
        self.selected = id;
        self.extra.clear();
        if let Some(id) = id {
            let anc: Vec<NodeId> = self.page.doc.ancestors(id).collect();
            self.expanded.extend(anc);
        }
    }
}

impl PageState {
    /// Adds an element to the selection, or takes it out (Ctrl+click).
    pub fn toggle_selected(&mut self, id: NodeId) {
        if self.selected.is_none() {
            self.select(Some(id));
        } else if self.selected == Some(id) {
            self.selected = if self.extra.is_empty() { None } else { Some(self.extra.remove(0)) };
        } else if let Some(i) = self.extra.iter().position(|n| *n == id) {
            self.extra.remove(i);
        } else {
            self.extra.push(id);
        }
    }

    /// All selected elements in document order, without ones inside another selected one.
    pub fn selection(&self) -> Vec<NodeId> {
        let doc = &self.page.doc;
        let mut all: Vec<NodeId> = self.selected.into_iter().chain(self.extra.iter().copied()).filter(|n| doc.exists(*n)).collect();
        all.dedup();
        let order = doc.descendants(doc.root());
        all.sort_by_key(|n| order.iter().position(|o| o == n).unwrap_or(usize::MAX));
        let outer: Vec<NodeId> = all.iter().copied().filter(|n| !all.iter().any(|a| a != n && doc.is_ancestor_of(*a, *n))).collect();
        outer
    }
}

pub struct NewPageDialog {
    pub template: usize,
    pub file_name: String,
    /// Make the page from this master page instead of a template.
    pub master: Option<PathBuf>,
}

pub struct NewProjectDialog {
    pub name: String,
    pub location: PathBuf,
    pub template: usize,
    pub error: Option<String>,
}

impl Default for NewProjectDialog {
    fn default() -> Self {
        let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")).map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
        let docs = home.join("Documents");
        let base = if docs.is_dir() { docs } else { home };
        Self { name: "my-site".into(), location: base.join("Webbouw"), template: 1, error: None }
    }
}

/// Command-line choices that override saved settings.
#[derive(Default)]
pub struct StartOptions {
    pub paths: Vec<String>,
    pub mcp: Option<bool>,
}

pub struct NewRuleDialog {
    pub selector: String,
    pub media: String,
    pub use_media: bool,
    pub sheet: usize,
}

pub struct WebbouwApp {
    pub pages: Vec<PageState>,
    pub active: usize,
    pub project_root: Option<PathBuf>,
    pub project_files: Vec<PathBuf>,
    pub device: Device,
    pub custom_width: f32,
    /// Width of the second view next to the canvas, when open.
    pub split_width: Option<f32>,
    /// Selection the side view last scrolled to.
    pub split_seen: Option<NodeId>,
    /// A column whose width is being dragged, and the span it would get.
    pub col_drag: Option<(NodeId, u8, &'static str)>,
    /// Span picker opened by clicking a column grip: column, breakpoint, position.
    pub col_popup: Option<(NodeId, &'static str, egui::Pos2)>,
    /// Breakpoints of the active page: (revision, page index, list).
    pub breakpoints: Option<(u64, usize, Vec<webbouw_core::css::Breakpoint>)>,
    pub zoom: f32,
    pub fit: bool,
    pub left_tab: LeftTab,
    pub right_tab: RightTab,
    pub show_code: bool,
    pub code: CodeEditor,
    pub images: ImageCache,
    pub preview: Option<PreviewServer>,
    pub preview_synced: (u64, usize),
    pub clipboard: Option<String>,
    pub status: Option<(String, Instant)>,
    pub library_filter: String,
    pub insert_mode: InsertMode,
    pub style_target: StyleTarget,
    pub new_class: String,
    pub new_attr: (String, String),
    pub new_prop: (String, String),
    pub css_filter: String,
    pub new_page: Option<NewPageDialog>,
    pub new_rule: Option<NewRuleDialog>,
    pub recent: Vec<String>,
    pub inline_edit: Option<InlineEdit>,
    pub show_outlines: bool,
    /// Grid tracks, Bootstrap columns and flex items of the selection on the canvas.
    pub show_guides: bool,
    /// Paint full-screen effects such as the CRT screen on the canvas.
    pub show_screen_fx: bool,
    /// Column overlay: every framework column shows the span that applies.
    pub show_col_spans: bool,
    /// The floating quick-class palette.
    pub palette_open: bool,
    /// Where to open the palette next (set by Shift twice).
    pub palette_pos: Option<egui::Pos2>,
    /// Palette in paint mode, and the class it paints with once one is chosen.
    pub palette_paint: bool,
    pub brush: Option<crate::ui_framework::Brush>,
    /// One of the palette's menus was open last frame.
    pub palette_menu_open: bool,
    /// Shift twice: whether Shift was down last frame, and when it was last pressed alone.
    shift_down: bool,
    shift_tap: Option<Instant>,
    /// Repeat count typed with the digit keys, and when.
    pub repeat: Option<(u32, Instant)>,
    /// Breakpoint the framework controls edit ("" = all widths).
    pub fw_breakpoint: String,
    pub confirm_quit: bool,
    pub confirm_close: Option<usize>,
    pub allow_quit: bool,
    pub show_about: bool,
    pub context_node: Option<NodeId>,
    pub dark: bool,
    pub new_project: Option<NewProjectDialog>,
    pub thumbs: Thumbnails,
    pub app_icon: Option<egui::TextureHandle>,
    pub mcp: Option<McpServer>,
    pub mcp_enabled: bool,
    pub mcp_calls: u64,
    pub show_mcp: bool,
    pub pending_shots: Vec<PendingShot>,
    pub ai: crate::ai::AiPanel,
    pub tools: crate::tools::ToolsState,
    pub components: crate::components_ui::ComponentsState,
    pub buttons88: crate::buttons88::Buttons88State,
    pub assets: crate::assets::AssetsState,
    pub publish: crate::publish::PublishState,
    /// The visible part of the page on the canvas (screen points), for screenshots.
    pub canvas_rect: Option<egui::Rect>,
    pub nietje: Nietje,
    last_title: String,
}

impl WebbouwApp {
    pub fn new(cc: &eframe::CreationContext<'_>, opts: StartOptions) -> Self {
        crate::setup_fonts(&cc.egui_ctx);
        let recent: Vec<String> = cc.storage.and_then(|s| eframe::get_value(s, "recent")).unwrap_or_default();
        let dark: bool = cc.storage.and_then(|s| eframe::get_value(s, "dark")).unwrap_or(true);
        let mcp_saved: bool = cc.storage.and_then(|s| eframe::get_value(s, "mcp")).unwrap_or(false);
        let nietje_mode: nietje::Mode = cc.storage.and_then(|s| eframe::get_value(s, "nietje")).unwrap_or(nietje::Mode::Helpful);
        let ai_settings: crate::ai::AiSettings = cc.storage.and_then(|s| eframe::get_value(s, "ai")).unwrap_or_default();
        cc.egui_ctx.set_theme(if dark { egui::Theme::Dark } else { egui::Theme::Light });
        let mut app = Self {
            pages: Vec::new(),
            active: 0,
            project_root: None,
            project_files: Vec::new(),
            device: DEVICES[0],
            custom_width: 1280.0,
            split_width: None,
            split_seen: None,
            breakpoints: None,
            zoom: 1.0,
            fit: true,
            left_tab: LeftTab::Library,
            right_tab: RightTab::Element,
            show_code: false,
            code: CodeEditor { tab: CodeTab::PageHtml, text: String::new(), dirty: false, synced: None, error: None },
            images: ImageCache::default(),
            preview: None,
            preview_synced: (0, usize::MAX),
            clipboard: None,
            status: None,
            library_filter: String::new(),
            insert_mode: InsertMode::Smart,
            style_target: StyleTarget::Inline,
            new_class: String::new(),
            new_attr: (String::new(), String::new()),
            new_prop: (String::new(), String::new()),
            css_filter: String::new(),
            new_page: None,
            new_rule: None,
            recent,
            inline_edit: None,
            show_outlines: false,
            col_drag: None,
            col_popup: None,
            repeat: None,
            show_guides: true,
            show_screen_fx: cc.storage.and_then(|s| eframe::get_value(s, "screen_fx")).unwrap_or(true),
            palette_open: false,
            palette_pos: None,
            palette_paint: false,
            brush: None,
            palette_menu_open: false,
            shift_down: false,
            shift_tap: None,
            show_col_spans: cc.storage.and_then(|s| eframe::get_value(s, "col_spans")).unwrap_or(false),
            fw_breakpoint: String::new(),
            confirm_quit: false,
            confirm_close: None,
            allow_quit: false,
            show_about: false,
            context_node: None,
            dark,
            new_project: None,
            thumbs: Thumbnails::default(),
            app_icon: None,
            mcp: None,
            mcp_enabled: false,
            mcp_calls: 0,
            show_mcp: false,
            pending_shots: Vec::new(),
            ai: crate::ai::AiPanel::new(ai_settings),
            tools: Default::default(),
            components: Default::default(),
            buttons88: Default::default(),
            assets: Default::default(),
            publish: crate::publish::PublishState::new(cc.storage.and_then(|s| eframe::get_value(s, "publish")).unwrap_or_default()),
            canvas_rect: None,
            nietje: Nietje::new(nietje_mode),
            last_title: String::new(),
        };
        if opts.mcp.unwrap_or(mcp_saved) {
            app.set_mcp_enabled(&cc.egui_ctx, true);
        }
        for a in opts.paths {
            let p = PathBuf::from(&a);
            if p.is_dir() {
                app.open_folder(p);
            } else if p.exists() {
                app.open_page(&p);
            } else {
                app.set_status(format!("Not found: {a}"));
            }
        }
        app
    }

    // -----------------------------------------------------------------------------------------
    // Accessors
    // -----------------------------------------------------------------------------------------

    pub fn ps(&mut self) -> &mut PageState {
        let i = self.active.min(self.pages.len().saturating_sub(1));
        &mut self.pages[i]
    }

    pub fn ps_ref(&self) -> &PageState {
        &self.pages[self.active.min(self.pages.len().saturating_sub(1))]
    }

    pub fn page(&mut self) -> &mut Page {
        &mut self.ps().page
    }

    pub fn selected(&self) -> Option<NodeId> {
        self.ps_ref().selected.filter(|s| self.ps_ref().page.doc.exists(*s))
    }

    pub fn viewport(&self) -> (f32, f32) {
        if self.device.name == "Custom" {
            (self.custom_width, 800.0)
        } else {
            (self.device.width, self.device.height)
        }
    }

    pub fn viewport_key(&self) -> (u32, u32) {
        let (w, h) = self.viewport();
        (w as u32, h as u32)
    }

    pub fn set_status(&mut self, s: impl Into<String>) {
        self.status = Some((s.into(), Instant::now()));
    }

    /// Unscaled computed styles of the active page at a viewport size (cached).
    pub fn styles_at(&mut self, vp: (f32, f32)) -> Arc<HashMap<NodeId, ComputedStyle>> {
        let vk = (vp.0 as u32, vp.1 as u32);
        let ps = self.ps();
        let rev = ps.page.revision();
        ps.styles.retain(|(r, _, _)| *r == rev);
        if let Some((_, _, s)) = ps.styles.iter().find(|(_, v, _)| *v == vk) {
            return s.clone();
        }
        let sheets: Vec<css::Stylesheet> = ps.page.sheets().iter().map(|s| s.sheet.clone()).collect();
        let refs: Vec<&css::Stylesheet> = sheets.iter().collect();
        let mut map = style::compute_styles(&ps.page.doc, &refs, vp).map;
        for h in &ps.hidden {
            if let Some(s) = map.get_mut(h) {
                s.display = style::Display::None;
            }
        }
        let styles = Arc::new(map);
        if ps.styles.len() >= 4 {
            ps.styles.remove(0);
        }
        ps.styles.push((rev, vk, styles.clone()));
        styles
    }

    /// The page's full-screen overlay layers at a viewport size (cached).
    pub fn screen_overlay(&mut self, vp: (f32, f32)) -> Arc<webbouw_core::screen_fx::ScreenOverlay> {
        let vk = (vp.0 as u32, vp.1 as u32);
        let rev = self.ps_ref().page.revision();
        self.ps().overlay.retain(|(r, _, _)| *r == rev);
        if let Some((_, _, o)) = self.ps_ref().overlay.iter().find(|(_, v, _)| *v == vk) {
            return o.clone();
        }
        let styles = self.styles_at(vp);
        let ps = self.ps();
        let vars = ps.page.doc.body().and_then(|b| styles.get(&b)).map(|s| s.vars.clone()).unwrap_or_default();
        let sheets: Vec<css::Stylesheet> = ps.page.sheets().iter().map(|s| s.sheet.clone()).collect();
        let refs: Vec<&css::Stylesheet> = sheets.iter().collect();
        let o = Arc::new(webbouw_core::screen_fx::screen_overlay(&refs, &vars, vp));
        if ps.overlay.len() >= 4 {
            ps.overlay.remove(0);
        }
        ps.overlay.push((rev, vk, o.clone()));
        o
    }

    /// The active page's `@keyframes` (cached).
    pub fn keyframes(&mut self) -> Arc<webbouw_core::style::anim::Keyframes> {
        let ps = self.ps();
        let rev = ps.page.revision();
        if let Some((r, k)) = &ps.keyframes {
            if *r == rev {
                return k.clone();
            }
        }
        let sheets: Vec<css::Stylesheet> = ps.page.sheets().iter().map(|s| s.sheet.clone()).collect();
        let refs: Vec<&css::Stylesheet> = sheets.iter().collect();
        let k = Arc::new(webbouw_core::style::anim::keyframes(&refs));
        ps.keyframes = Some((rev, k.clone()));
        k
    }

    /// Author rules matching the selected element (cached).
    pub fn matched_rules(&mut self) -> Vec<MatchedRule> {
        let vp = self.viewport();
        let vk = self.viewport_key();
        let sel = self.selected();
        let ps = self.ps();
        let key = (ps.page.revision(), sel, vk);
        if let Some((k, m)) = &ps.matched {
            if *k == key {
                return m.clone();
            }
        }
        let m = match sel {
            Some(id) if ps.page.doc.is_element(id) => {
                let sheets: Vec<css::Stylesheet> = ps.page.sheets().iter().map(|s| s.sheet.clone()).collect();
                let refs: Vec<&css::Stylesheet> = sheets.iter().collect();
                style::matching_rules(&ps.page.doc, &refs, id, vp)
            }
            _ => Vec::new(),
        };
        ps.matched = Some((key, m.clone()));
        m
    }

    // -----------------------------------------------------------------------------------------
    // Files
    // -----------------------------------------------------------------------------------------

    fn push_recent(&mut self, p: &Path) {
        let s = p.to_string_lossy().to_string();
        self.recent.retain(|r| *r != s);
        self.recent.insert(0, s);
        self.recent.truncate(12);
    }

    pub fn open_page(&mut self, path: &Path) {
        if let Some(i) = self.pages.iter().position(|p| p.page.path.as_deref() == Some(path)) {
            self.active = i;
            return;
        }
        match Page::open(path) {
            Ok(page) => {
                // Replace an untouched starter page.
                if self.pages.len() == 1 && self.pages[0].page.path.is_none() && !self.pages[0].page.dirty {
                    self.pages.clear();
                }
                self.pages.push(PageState::new(page));
                self.active = self.pages.len() - 1;
                self.push_recent(path);
                self.code.synced = None;
                self.set_status(format!("Opened {}", path.display()));
            }
            Err(e) => self.set_status(format!("Could not open {}: {e}", path.display())),
        }
    }

    pub fn open_folder(&mut self, root: PathBuf) {
        self.project_root = Some(root.clone());
        self.refresh_project();
        self.left_tab = LeftTab::Project;
        self.push_recent(&root);
        let index = ["index.html", "index.htm"].iter().map(|n| root.join(n)).find(|p| p.exists());
        if let Some(i) = index {
            self.open_page(&i);
        }
    }

    pub fn refresh_project(&mut self) {
        let mut files = Vec::new();
        if let Some(root) = &self.project_root {
            walk(root, 0, &mut files);
        }
        files.sort();
        self.project_files = files;
        self.images.clear();
    }

    pub fn dialog_open_file(&mut self) {
        let mut d = rfd::FileDialog::new().add_filter("HTML", &["html", "htm"]);
        if let Some(r) = &self.project_root {
            d = d.set_directory(r);
        }
        if let Some(p) = d.pick_file() {
            self.open_page(&p);
        }
    }

    pub fn dialog_open_folder(&mut self) {
        if let Some(p) = rfd::FileDialog::new().pick_folder() {
            self.open_folder(p);
        }
    }

    pub fn save_active(&mut self) -> bool {
        if self.ps().page.path.is_none() {
            return self.save_active_as();
        }
        match self.page().save() {
            Ok(written) => {
                let n = written.len();
                self.set_status(format!("Saved {n} file{}", if n == 1 { "" } else { "s" }));
                self.refresh_project_if_needed();
                self.after_save_master_check();
                true
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                false
            }
        }
    }

    pub fn save_active_as(&mut self) -> bool {
        let mut d = rfd::FileDialog::new().add_filter("HTML", &["html", "htm"]).set_file_name(self.ps().page.display_name());
        if let Some(r) = self.ps().page.base_dir().or_else(|| self.project_root.clone()) {
            d = d.set_directory(r);
        }
        let Some(path) = d.save_file() else { return false };
        match self.page().save_as(path.clone()) {
            Ok(_) => {
                self.push_recent(&path);
                self.set_status(format!("Saved {}", path.display()));
                self.refresh_project_if_needed();
                true
            }
            Err(e) => {
                self.set_status(format!("Save failed: {e}"));
                false
            }
        }
    }

    pub fn save_all(&mut self) {
        let current = self.active;
        for i in 0..self.pages.len() {
            if self.pages[i].page.dirty || self.pages[i].page.externals.iter().any(|e| e.dirty) {
                self.active = i;
                self.save_active();
            }
        }
        self.active = current;
    }

    fn refresh_project_if_needed(&mut self) {
        if self.project_root.is_some() {
            let root = self.project_root.clone();
            let mut files = Vec::new();
            if let Some(r) = &root {
                walk(r, 0, &mut files);
            }
            files.sort();
            self.project_files = files;
        }
    }

    pub fn open_new_page_dialog(&mut self, master: Option<PathBuf>) {
        self.scan_masters();
        self.new_page = Some(NewPageDialog { template: 0, file_name: "page.html".into(), master });
    }

    pub fn create_page(&mut self, template: usize, file_name: &str) {
        let mut page = Page::from_html(TEMPLATES[template].html, None);
        if file_name.trim().is_empty() {
            // An untitled page; Save asks where to put it.
            page.dirty = false;
            self.pages.push(PageState::new(page));
            self.active = self.pages.len() - 1;
            self.code.synced = None;
            return;
        }
        let name = if file_name.trim().is_empty() { "untitled.html".to_string() } else { file_name.trim().to_string() };
        let name = if name.ends_with(".html") || name.ends_with(".htm") { name } else { format!("{name}.html") };
        if let Some(root) = &self.project_root {
            let path = root.join(&name);
            if path.exists() {
                self.set_status(format!("{name} already exists"));
                return;
            }
            page.path = Some(path.clone());
            match page.save() {
                Ok(_) => self.set_status(format!("Created {}", path.display())),
                Err(e) => self.set_status(format!("Could not create page: {e}")),
            }
            self.refresh_project_if_needed();
        } else {
            page.dirty = true;
        }
        self.pages.push(PageState::new(page));
        self.active = self.pages.len() - 1;
        self.code.synced = None;
    }

    pub fn close_page(&mut self, i: usize, force: bool) {
        if i >= self.pages.len() {
            return;
        }
        if !force && self.pages[i].page.dirty {
            self.confirm_close = Some(i);
            return;
        }
        self.pages.remove(i);
        self.active = self.active.min(self.pages.len().saturating_sub(1));
        self.code.synced = None;
        self.inline_edit = None;
        if self.pages.is_empty() {
            // Back to the start screen.
            self.new_rule = None;
            self.canvas_rect = None;
            self.style_target = StyleTarget::Inline;
        }
    }

    /// Closes every page (asking about unsaved ones one at a time) and shows the start screen.
    pub fn close_all(&mut self) {
        let mut i = self.pages.len();
        while i > 0 {
            i -= 1;
            let p = &self.pages[i].page;
            if p.dirty || p.externals.iter().any(|e| e.dirty) {
                self.active = i;
                self.confirm_close = Some(i);
                return;
            }
            self.close_page(i, true);
        }
    }

    pub fn any_dirty(&self) -> bool {
        self.pages.iter().any(|p| p.page.dirty || p.page.externals.iter().any(|e| e.dirty))
    }

    // -----------------------------------------------------------------------------------------
    // Editing actions
    // -----------------------------------------------------------------------------------------

    pub fn select(&mut self, id: Option<NodeId>) {
        let changed = self.ps().selected != id;
        self.ps().select(id);
        if changed {
            self.style_target = StyleTarget::Inline;
            self.inline_edit = None;
        }
    }

    pub fn undo(&mut self) {
        if let Some(l) = self.page().undo() {
            self.set_status(format!("Undo: {l}"));
            self.after_history();
        }
    }

    pub fn redo(&mut self) {
        if let Some(l) = self.page().redo() {
            self.set_status(format!("Redo: {l}"));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        let ps = self.ps();
        if let Some(s) = ps.selected {
            if !ps.page.doc.exists(s) || ps.page.doc.parent(s).is_none() {
                ps.selected = None;
            }
        }
        self.code.dirty = false;
        self.inline_edit = None;
    }

    pub(crate) fn is_structural(&self, id: NodeId) -> bool {
        let doc = &self.ps_ref().page.doc;
        matches!(doc.tag(id), Some("html" | "head" | "body")) || doc.parent(id) == Some(doc.root()) || id == doc.root()
    }

    /// The elements an edit command works on: the whole selection when `id` is part of it,
    /// else just `id`.
    pub fn targets(&self, id: NodeId) -> Vec<NodeId> {
        let sel = self.ps_ref().selection();
        if sel.len() > 1 && sel.contains(&id) {
            sel.into_iter().filter(|n| !self.is_structural(*n)).collect()
        } else {
            vec![id]
        }
    }

    /// Selects `from`, `to` and the siblings between them (Shift+click in the tree).
    pub fn select_range(&mut self, from: NodeId, to: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let (pa, pb) = (doc.parent(from), doc.parent(to));
        if pa.is_none() || pa != pb {
            self.ps().toggle_selected(to);
            return;
        }
        let sibs: Vec<NodeId> = doc.element_children(pa.unwrap()).collect();
        let (Some(i), Some(j)) = (sibs.iter().position(|n| *n == from), sibs.iter().position(|n| *n == to)) else { return };
        let (lo, hi) = (i.min(j), i.max(j));
        let ps = self.ps();
        ps.extra = sibs[lo..=hi].iter().copied().filter(|n| *n != from).collect();
    }

    /// Deletes the selection (or `id`).
    pub fn delete_selected(&mut self, id: NodeId) {
        let t = self.targets(id);
        if t.len() < 2 {
            return self.delete(id);
        }
        self.page().checkpoint(&format!("Delete {} elements", t.len()));
        let parent = self.ps_ref().page.doc.parent(t[0]);
        for n in &t {
            self.page().doc.remove(*n);
        }
        self.page().touch();
        self.select(parent);
    }

    /// Duplicates the selection (or `id`), `times` copies each; the copies are selected.
    pub fn duplicate_selected(&mut self, id: NodeId, times: u32) {
        let t = self.targets(id);
        if t.iter().any(|n| self.is_structural(*n)) {
            return;
        }
        let times = times.max(1);
        self.page().checkpoint(if t.len() > 1 || times > 1 { "Duplicate elements" } else { "Duplicate" });
        let mut copies = Vec::new();
        for n in &t {
            let mut anchor = *n;
            for _ in 0..times {
                let c = self.page().doc.duplicate(*n);
                self.page().doc.insert_after(anchor, c);
                anchor = c;
                copies.push(c);
            }
        }
        self.page().touch();
        self.select(copies.first().copied());
        for c in copies.iter().skip(1) {
            self.ps().extra.push(*c);
        }
        if copies.len() > 1 {
            self.set_status(format!("Made {} copies", copies.len()));
        }
    }

    /// Changes an element's tag, keeping its attributes and content.
    pub fn change_tag(&mut self, id: NodeId, tag: &str) {
        if self.is_structural(id) || self.ps_ref().page.doc.tag(id) == Some(tag) {
            return;
        }
        self.page().checkpoint(&format!("Change to <{tag}>"));
        if let Some(e) = self.page().doc.element_mut(id) {
            e.tag = tag.to_string();
        }
        self.page().touch();
    }

    /// Splits the parent of `id`: `id` and everything after it move into a copy of the parent
    /// placed right after it.
    pub fn split_parent(&mut self, id: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let Some(parent) = doc.parent(id).filter(|p| doc.is_element(*p) && !self.is_structural(*p)) else {
            self.set_status("This element's parent can't be split");
            return;
        };
        let kids = doc.children(parent).to_vec();
        let Some(i) = kids.iter().position(|k| *k == id) else { return };
        if i == 0 {
            self.set_status("Nothing before this element: the parent stays as it is");
            return;
        }
        self.page().checkpoint("Split parent");
        let copy = self.page().doc.duplicate(parent);
        for c in self.page().doc.children(copy).to_vec() {
            self.page().doc.remove(c);
        }
        self.page().doc.insert_after(parent, copy);
        for k in &kids[i..] {
            self.page().doc.append(copy, *k);
        }
        self.page().touch();
        self.select(Some(copy));
    }

    /// Moves every other selected element into `target`, at the end.
    pub fn merge_selected_into(&mut self, target: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let nodes: Vec<NodeId> = self.ps_ref().selection().into_iter().filter(|n| *n != target && !doc.is_ancestor_of(*n, target) && !self.is_structural(*n)).collect();
        if nodes.is_empty() || !self.ps_ref().page.can_place(None, target, InsertPosition::Inside) {
            self.set_status("Select the elements to merge first (Ctrl+click), then right-click where they should go");
            return;
        }
        self.page().checkpoint("Merge into element");
        self.page().place(&nodes, target, InsertPosition::Inside);
        self.page().touch();
        self.select(Some(target));
    }

    /// Hides an element on the canvas only, or shows it again.
    pub fn toggle_hidden(&mut self, id: NodeId) {
        let ps = self.ps();
        if !ps.hidden.remove(&id) {
            ps.hidden.insert(id);
        }
        ps.styles.clear();
        ps.layout = None;
        ps.layout2 = None;
        ps.overlay.clear();
        let hidden = ps.hidden.contains(&id);
        self.set_status(if hidden { "Hidden on the canvas (the page itself is unchanged)" } else { "Shown on the canvas again" });
    }

    pub fn delete(&mut self, id: NodeId) {
        if self.is_structural(id) {
            self.set_status("The html, head and body elements can't be removed");
            return;
        }
        let doc = &self.ps_ref().page.doc;
        let next = doc.parent(id).and_then(|p| {
            let sibs: Vec<NodeId> = doc.element_children(p).collect();
            let i = sibs.iter().position(|s| *s == id)?;
            sibs.get(i + 1).or(if i > 0 { sibs.get(i - 1) } else { None }).copied().or(Some(p))
        });
        let label = doc.label(id);
        self.page().checkpoint(&format!("Delete {label}"));
        self.page().doc.remove(id);
        self.page().touch();
        self.select(next);
    }

    pub fn duplicate(&mut self, id: NodeId) {
        if self.is_structural(id) {
            return;
        }
        self.page().checkpoint("Duplicate");
        let copy = self.page().doc.duplicate(id);
        self.page().doc.insert_after(id, copy);
        self.page().touch();
        self.select(Some(copy));
    }

    pub fn move_sibling(&mut self, id: NodeId, up: bool) {
        if self.is_structural(id) {
            return;
        }
        let doc = &self.ps_ref().page.doc;
        let Some(parent) = doc.parent(id) else { return };
        let sibs: Vec<NodeId> = doc.element_children(parent).collect();
        let Some(i) = sibs.iter().position(|s| *s == id) else { return };
        let target = if up { i.checked_sub(1).map(|j| sibs[j]) } else { sibs.get(i + 1).copied() };
        let Some(t) = target else { return };
        self.page().checkpoint(if up { "Move up" } else { "Move down" });
        if up {
            self.page().doc.insert_before(t, id);
        } else {
            self.page().doc.insert_after(t, id);
        }
        self.page().touch();
    }

    pub fn wrap(&mut self, id: NodeId, tag: &str) {
        if self.is_structural(id) {
            return;
        }
        self.page().checkpoint(&format!("Wrap in {tag}"));
        let w = self.page().doc.wrap(id, tag);
        self.page().touch();
        self.select(Some(w));
    }

    pub fn unwrap(&mut self, id: NodeId) {
        if self.is_structural(id) {
            return;
        }
        let first = self.ps_ref().page.doc.element_children(id).next();
        self.page().checkpoint("Unwrap");
        self.page().doc.unwrap(id);
        self.page().touch();
        self.select(first);
    }

    pub fn copy(&mut self, id: NodeId) {
        let html = html::write_node(&self.ps_ref().page.doc, id, &WriteOptions::default());
        self.clipboard = Some(html.clone());
        self.set_status("Element copied");
    }

    pub fn cut(&mut self, id: NodeId) {
        if self.is_structural(id) {
            return;
        }
        self.copy(id);
        self.delete(id);
    }

    pub fn paste(&mut self, html_src: &str) {
        let target = self.selected().or_else(|| self.ps_ref().page.doc.body());
        let Some(target) = target else { return };
        let pos = self.smart_position(target);
        self.page().checkpoint("Paste");
        let ids = self.page().insert_html(html_src, target, pos);
        if let Some(first) = ids.first() {
            self.select(Some(*first));
        }
    }

    /// Where a new element goes relative to `target` given the insert mode.
    pub fn smart_position(&self, target: NodeId) -> InsertPosition {
        let page = &self.ps_ref().page;
        let mode = self.insert_mode;
        let can_inside = page.can_place(None, target, InsertPosition::Inside);
        let can_sibling = page.can_place(None, target, InsertPosition::After);
        match mode {
            InsertMode::After if can_sibling => InsertPosition::After,
            InsertMode::Before if can_sibling => InsertPosition::Before,
            InsertMode::Inside if can_inside => InsertPosition::Inside,
            _ => {
                let doc = &page.doc;
                let tag = doc.tag(target).unwrap_or("");
                let container = matches!(
                    tag,
                    "body" | "main" | "section" | "div" | "article" | "aside" | "header" | "footer" | "nav" | "form" | "ul" | "ol" | "figure" | "td" | "th" | "li"
                );
                let has_text = doc.children(target).iter().any(|c| matches!(&doc.node(*c).kind, webbouw_core::NodeKind::Text(t) if !t.trim().is_empty()));
                if (container && !has_text && can_inside) || !can_sibling {
                    InsertPosition::Inside
                } else {
                    InsertPosition::After
                }
            }
        }
    }

    pub fn insert_block(&mut self, idx: usize, target: Option<NodeId>, pos: Option<InsertPosition>) {
        let block = &BLOCKS[idx];
        for _ in 0..self.take_repeat() {
            self.insert_snippet(block.name, block.html, block.css, block.framework(), target, pos);
        }
    }

    /// Inserts HTML (plus the CSS rules it needs and, optionally, a framework) at the target.
    pub fn insert_snippet(&mut self, name: &str, html: &str, css: &str, framework: Option<Framework>, target: Option<NodeId>, pos: Option<InsertPosition>) {
        let target = target.or_else(|| self.selected()).or_else(|| self.ps_ref().page.doc.body());
        let Some(target) = target else { return };
        let pos = pos.unwrap_or_else(|| self.smart_position(target));
        if !self.ps_ref().page.can_place(None, target, pos) {
            self.set_status("Can't insert there");
            return;
        }
        self.page().checkpoint(&format!("Insert {name}"));
        let mut linked = None;
        if let Some(fw) = framework {
            if frameworks::ensure(self.page(), fw) {
                linked = Some(fw.name());
            }
        }
        let ids = self.page().insert_html(html, target, pos);
        if !css.trim().is_empty() {
            self.add_missing_css(css);
        }
        if let Some(first) = ids.iter().find(|n| self.ps_ref().page.doc.is_element(**n)).or(ids.first()) {
            self.select(Some(*first));
            self.ps().scroll_to_selection = true;
        }
        match linked {
            Some(fw) => self.set_status(format!("Inserted {name} and linked {fw} into the page")),
            None => self.set_status(format!("Inserted {name}")),
        }
    }

    /// Links Bootstrap or Tailwind into the active page (undoable).
    pub fn add_framework(&mut self, fw: Framework) {
        if self.pages.is_empty() {
            return;
        }
        if frameworks::uses(&self.ps_ref().page.doc, fw) {
            self.set_status(format!("{} is already linked in this page", fw.name()));
            return;
        }
        self.page().checkpoint(&format!("Add {}", fw.name()));
        frameworks::ensure(self.page(), fw);
        self.set_status(format!("{} added – its classes now style the canvas", fw.name()));
    }

    /// Adds rules whose selectors don't exist yet in any of the page's stylesheets.
    /// Adds the rules (and keyframes / media rules) of a snippet that the page does not have yet.
    pub fn add_missing_css(&mut self, css_src: &str) {
        let existing: HashSet<String> = self
            .page()
            .sheets()
            .iter()
            .flat_map(|s| s.sheet.rules().into_iter().filter(|(_, m, _)| m.is_none()).map(|(_, _, r)| r.selector.clone()).collect::<Vec<_>>())
            .collect();
        let mut add = css::parse_stylesheet(css_src);
        add.items.retain(|i| !matches!(i, css::Item::Rule(r) if existing.contains(&r.selector)));
        if add.items.is_empty() {
            return;
        }
        let src = add.to_css();
        let target = self.default_sheet();
        let Some(mut sheet) = self.page().sheets().iter().find(|s| s.source == target).map(|s| s.sheet.clone()) else { return };
        if webbouw_core::presets::merge_css(&mut sheet, &src, false) {
            self.page().edit_sheet(target, |s| *s = sheet);
        }
    }

    /// The stylesheet new rules go into: the last local external sheet, else the last `<style>`.
    pub fn default_sheet(&mut self) -> SheetSource {
        let page = self.page();
        let locals: Vec<bool> = page.externals.iter().map(|e| e.local).collect();
        let ext = page.sheets().iter().rev().find(|s| match s.source {
            SheetSource::External(i) => locals.get(i).copied().unwrap_or(false),
            _ => false,
        });
        if let Some(e) = ext {
            return e.source;
        }
        page.ensure_style_element()
    }

    pub fn move_node(&mut self, node: NodeId, target: NodeId, pos: InsertPosition) {
        if node == target || self.is_structural(node) {
            return;
        }
        if !self.ps_ref().page.can_place(Some(node), target, pos) {
            self.set_status("Can't move an element there");
            return;
        }
        let mut nodes = self.targets(node);
        nodes.retain(|n| *n != target && !self.ps_ref().page.doc.is_ancestor_of(*n, target));
        let keep = self.ps_ref().selection();
        self.page().checkpoint(if nodes.len() > 1 { "Move elements" } else { "Move element" });
        self.page().place(&nodes, target, pos);
        self.page().touch();
        self.select(Some(node));
        if keep.len() > 1 {
            self.ps().extra = keep.into_iter().filter(|n| *n != node).collect();
        }
    }

    /// The repeat count for the next duplicate or insert (1 when none was typed).
    pub fn take_repeat(&mut self) -> u32 {
        self.repeat.take().filter(|(_, t)| t.elapsed().as_secs_f32() <= 4.0).map_or(1, |(n, _)| n.max(1))
    }

    /// Puts a copy of `node` at the position (Alt + drag).
    pub fn copy_node_to(&mut self, node: NodeId, target: NodeId, pos: InsertPosition) {
        if self.is_structural(node) || !self.ps_ref().page.can_place(None, target, pos) {
            return;
        }
        let nodes = self.targets(node);
        self.page().checkpoint(if nodes.len() > 1 { "Copy elements" } else { "Copy element" });
        let copies: Vec<NodeId> = nodes.iter().map(|n| self.page().doc.duplicate(*n)).collect();
        self.page().place(&copies, target, pos);
        self.page().touch();
        self.select(copies.first().copied());
        for c in copies.iter().skip(1) {
            self.ps().extra.push(*c);
        }
    }

    /// Drops a dragged item; `copy` (Alt held) copies an element instead of moving it.
    pub fn handle_drop(&mut self, payload: DragPayload, target: NodeId, pos: InsertPosition, copy: bool) {
        match payload {
            DragPayload::Node(n) if copy => self.copy_node_to(n, target, pos),
            DragPayload::Node(n) => self.move_node(n, target, pos),
            DragPayload::Block(i) => self.insert_block(i, Some(target), Some(pos)),
            DragPayload::MyBlock(i) => self.insert_my_block(i, Some(target), Some(pos)),
            DragPayload::Asset(i) => self.use_asset(i, Some(target), Some(pos)),
            DragPayload::Component(i) => {
                if let Some(name) = self.components.list.get(i).map(|c| c.name.clone()) {
                    self.insert_component(&name, Some(target), Some(pos));
                }
            }
        }
    }

    pub fn start_inline_edit(&mut self, id: NodeId, rect: egui::Rect) {
        let doc = &self.ps_ref().page.doc;
        if !doc.is_element(id) || self.is_structural(id) {
            return;
        }
        if !doc.has_only_inline_content(id) || doc.tag(id).map_or(true, |t| webbouw_core::dom::is_void(t)) {
            self.set_status("This element contains blocks – select a text element to edit its text");
            return;
        }
        let text = html::write_inner(doc, id);
        self.inline_edit = Some(InlineEdit { node: id, text, rect, focus: true, sel: None, set_cursor: None });
    }

    pub fn commit_inline_edit(&mut self) {
        let Some(ed) = self.inline_edit.take() else { return };
        if !self.ps_ref().page.doc.exists(ed.node) {
            return;
        }
        let current = html::write_inner(&self.ps_ref().page.doc, ed.node);
        if current == ed.text {
            return;
        }
        self.page().checkpoint("Edit text");
        set_inner_html(self.page(), ed.node, &ed.text);
        self.page().touch();
    }

    // -----------------------------------------------------------------------------------------
    // Style editing
    // -----------------------------------------------------------------------------------------

    pub fn target_declarations(&mut self) -> Vec<css::Declaration> {
        let Some(sel) = self.selected() else { return Vec::new() };
        match self.style_target {
            StyleTarget::Inline => css::parse_declarations(self.ps_ref().page.doc.element(sel).and_then(|e| e.attr("style")).unwrap_or("")),
            StyleTarget::Rule(src, rref) => self
                .page()
                .sheets()
                .iter()
                .find(|s| s.source == src)
                .and_then(|s| s.sheet.rule(rref).map(|r| r.declarations.clone()))
                .unwrap_or_default(),
        }
    }

    pub fn set_style_prop(&mut self, prop: &str, value: &str) {
        let Some(sel) = self.selected() else { return };
        let key = format!("style:{prop}:{:?}", self.style_target);
        self.page().checkpoint_coalesce(&key, &format!("Set {prop}"));
        match self.style_target {
            StyleTarget::Inline => {
                let page = self.page();
                if let Some(el) = page.doc.element_mut(sel) {
                    let mut decls = css::parse_declarations(el.attr("style").unwrap_or(""));
                    css::set_declaration(&mut decls, prop, value);
                    if decls.is_empty() {
                        el.remove_attr("style");
                    } else {
                        el.set_attr("style", &css::declarations_to_inline(&decls));
                    }
                }
                page.touch();
            }
            StyleTarget::Rule(src, rref) => {
                self.page().edit_sheet(src, |s| {
                    if let Some(r) = s.rule_mut(rref) {
                        r.set(prop, value);
                    }
                });
            }
        }
    }

    /// Keeps the style target valid after edits elsewhere.
    pub fn validate_style_target(&mut self) {
        if let StyleTarget::Rule(src, rref) = self.style_target {
            let ok = self.page().sheets().iter().any(|s| s.source == src && s.sheet.rule(rref).is_some());
            if !ok {
                self.style_target = StyleTarget::Inline;
            }
        }
    }

    pub fn create_rule(&mut self, selector: &str, media: Option<&str>, sheet_idx: usize) {
        let src = {
            let sheets = self.page().sheets();
            sheets.get(sheet_idx).map(|s| s.source)
        };
        let src = src.filter(|s| self.ps_ref().page.is_sheet_editable(*s));
        let src = match src {
            Some(s) => s,
            None => self.default_sheet(),
        };
        self.page().checkpoint(&format!("Add rule {selector}"));
        let mut created = None;
        self.page().edit_sheet(src, |s| {
            created = Some(s.add_rule(css::Rule::new(selector), media));
        });
        if let Some(r) = created {
            self.style_target = StyleTarget::Rule(src, r);
        }
        // Make sure the selected element actually gets a class used in the selector.
        if let (Some(sel), Some(class)) = (self.selected(), selector.strip_prefix('.')) {
            if class.chars().all(|c| c.is_alphanumeric() || c == '-' || c == '_') {
                if let Some(el) = self.page().doc.element_mut(sel) {
                    el.add_class(class);
                }
                self.page().touch();
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Live preview
    // -----------------------------------------------------------------------------------------

    pub fn start_preview(&mut self) {
        if self.preview.is_none() {
            match PreviewServer::start() {
                Ok(s) => self.preview = Some(s),
                Err(e) => {
                    self.set_status(format!("Could not start preview server: {e}"));
                    return;
                }
            }
        }
        self.preview_synced = (0, usize::MAX);
        self.sync_preview();
        if let Some(p) = &self.preview {
            let url = p.url();
            if preview::open_in_browser(&url).is_err() {
                self.set_status(format!("Open {url} in your browser"));
            } else {
                self.set_status(format!("Live preview at {url}"));
            }
        }
    }

    pub fn sync_preview(&mut self) {
        let Some(server) = &self.preview else { return };
        if let Some(id) = server.take_clicked() {
            let node = NodeId(id);
            if self.ps_ref().page.doc.exists(node) {
                self.select(Some(node));
                self.ps().scroll_to_selection = true;
            }
        }
        let active = self.active;
        let rev = self.ps_ref().page.revision();
        let server = self.preview.as_ref().unwrap();
        server.set_selected(self.selected().map(|n| n.0));
        if self.preview_synced == (rev, active) {
            return;
        }
        let ps = &self.pages[active];
        let html = html::write_document(&ps.page.doc, &WriteOptions { annotate_ids: true, ..Default::default() });
        let root = ps.page.base_dir();
        let page_path = ps
            .page
            .path
            .as_ref()
            .and_then(|p| p.file_name())
            .map(|f| format!("/{}", f.to_string_lossy()))
            .unwrap_or_else(|| "/index.html".into());
        let mut overrides = HashMap::new();
        for ext in &ps.page.externals {
            if ext.local {
                overrides.insert(format!("/{}", ext.href.trim_start_matches("./").trim_start_matches('/')), ext.sheet.to_css());
            }
        }
        self.preview.as_ref().unwrap().update(html, rev, root, page_path, overrides);
        self.preview_synced = (rev, active);
    }

    // -----------------------------------------------------------------------------------------
    // Frame
    // -----------------------------------------------------------------------------------------

    fn shortcuts(&mut self, ctx: &Context) {
        let cmd = Modifiers::COMMAND;
        let sc = |m: Modifiers, k: Key| KeyboardShortcut::new(m, k);
        let typing = ctx.wants_keyboard_input();
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd | Modifiers::SHIFT, Key::O))) {
            self.dialog_open_folder();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::O))) {
            self.dialog_open_file();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::N))) {
            self.open_new_page_dialog(None);
        }
        if self.pages.is_empty() {
            return;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::W))) {
            let a = self.active;
            self.close_page(a, false);
            return;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd | Modifiers::SHIFT, Key::S))) {
            self.save_active_as();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::S))) {
            self.save_active();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::P))) {
            self.start_preview();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::F))) {
            self.open_find();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::Plus)) || i.consume_shortcut(&sc(cmd, Key::Equals))) {
            self.zoom = (self.zoom * 1.1).min(3.0);
            self.fit = false;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::Minus))) {
            self.zoom = (self.zoom / 1.1).max(0.25);
            self.fit = false;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::Num0))) {
            self.zoom = 1.0;
            self.fit = false;
        }
        // Esc aborts a drag & drop.
        if egui::DragAndDrop::has_any_payload(ctx) && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            egui::DragAndDrop::clear_payload(ctx);
            self.set_status("Drag cancelled");
        }
        // Esc closes an open menu or picker first, without also selecting the parent.
        let menu_open = self.palette_menu_open || self.col_popup.is_some() || ctx.memory(|m| m.any_popup_open());
        // Esc stops painting with the quick palette.
        if self.brush.is_some() && !menu_open && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
            self.brush = None;
            self.set_status("Painting stopped");
        }
        // Shift twice (on its own) opens or closes the quick palette at the pointer.
        let (shift, other) = ctx.input(|i| {
            let other = i.events.iter().any(|e| matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::PointerButton { .. }));
            (i.modifiers.shift && !i.modifiers.ctrl && !i.modifiers.alt && !i.modifiers.command, other)
        });
        if other {
            self.shift_tap = None;
        }
        if shift && !self.shift_down && !typing {
            if self.shift_tap.is_some_and(|t| t.elapsed() < Duration::from_millis(400)) {
                self.shift_tap = None;
                self.palette_open = !self.palette_open;
                if self.palette_open {
                    self.palette_pos = ctx.input(|i| i.pointer.hover_pos()).map(|p| p + egui::vec2(12.0, 12.0));
                } else {
                    self.brush = None;
                }
            } else {
                self.shift_tap = Some(Instant::now());
            }
        }
        self.shift_down = shift;
        if typing {
            return;
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd | Modifiers::SHIFT, Key::Z)) || i.consume_shortcut(&sc(cmd, Key::Y))) {
            self.redo();
        }
        if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::Z))) {
            self.undo();
        }
        // Repeat count: digits typed before Duplicate or an insert make that many copies.
        let digits = [Key::Num0, Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        for (d, k) in digits.iter().enumerate() {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, *k)) {
                let fresh = self.repeat.is_none_or(|(_, t)| t.elapsed().as_secs_f32() > 4.0);
                let cur = if fresh { 0 } else { self.repeat.map_or(0, |r| r.0) };
                let n = (cur * 10 + d as u32).min(100);
                self.repeat = Some((n, Instant::now()));
                self.set_status(format!("×{n}: the next Duplicate (Ctrl+D) or insert makes {n} copies"));
            }
        }
        if self.repeat.is_some_and(|(_, t)| t.elapsed().as_secs_f32() > 4.0) {
            self.repeat = None;
        }
        let sel = self.selected();
        if let Some(id) = sel {
            if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Delete) || i.consume_key(Modifiers::NONE, Key::Backspace)) {
                self.delete_selected(id);
            }
            if ctx.input_mut(|i| i.consume_shortcut(&sc(cmd, Key::D))) {
                let n = self.take_repeat();
                self.duplicate_selected(id, n);
            }
            if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowUp)) {
                self.move_sibling(id, true);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::ALT, Key::ArrowDown)) {
                self.move_sibling(id, false);
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowUp)) {
                let doc = &self.ps_ref().page.doc;
                let prev = doc.parent(id).and_then(|p| {
                    let sibs: Vec<NodeId> = doc.element_children(p).collect();
                    let i = sibs.iter().position(|s| *s == id)?;
                    i.checked_sub(1).map(|j| sibs[j])
                });
                if let Some(p) = prev {
                    self.select(Some(p));
                    self.ps().scroll_to_selection = true;
                }
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowDown)) {
                let doc = &self.ps_ref().page.doc;
                let next = doc.parent(id).and_then(|p| {
                    let sibs: Vec<NodeId> = doc.element_children(p).collect();
                    let i = sibs.iter().position(|s| *s == id)?;
                    sibs.get(i + 1).copied()
                });
                if let Some(n) = next {
                    self.select(Some(n));
                    self.ps().scroll_to_selection = true;
                }
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowLeft) || (!menu_open && i.consume_key(Modifiers::NONE, Key::Escape))) {
                let doc = &self.ps_ref().page.doc;
                if let Some(p) = doc.parent(id).filter(|p| doc.is_element(*p)) {
                    self.select(Some(p));
                }
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight)) {
                let first = self.ps_ref().page.doc.element_children(id).next();
                if first.is_some() {
                    self.select(first);
                }
            } else if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter) || i.consume_key(Modifiers::NONE, Key::F2)) {
                let rect = self.ps_ref().layout.as_ref().and_then(|(_, l)| l.box_of(id).map(|b| b.rect));
                if let Some(r) = rect {
                    self.start_inline_edit(id, r);
                }
            }
        }
        // Clipboard events (egui turns Ctrl+C/X/V into events).
        let events = ctx.input(|i| i.events.clone());
        for e in events {
            match e {
                egui::Event::Copy => {
                    if let Some(id) = sel {
                        self.copy(id);
                        if let Some(c) = &self.clipboard {
                            ctx.copy_text(c.clone());
                        }
                    }
                }
                egui::Event::Cut => {
                    if let Some(id) = sel {
                        self.cut(id);
                        if let Some(c) = &self.clipboard {
                            ctx.copy_text(c.clone());
                        }
                    }
                }
                egui::Event::Paste(text) => {
                    let src = if text.trim_start().starts_with('<') { text } else { self.clipboard.clone().unwrap_or(text) };
                    self.paste(&src);
                }
                _ => {}
            }
        }
    }

    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("File", |ui| {
                if ui.add(crate::app::mbtn("New page…\tCtrl+N")).clicked() {
                    self.open_new_page_dialog(None);
                    ui.close_menu();
                }
                if ui.add(crate::app::mbtn("Open page…\tCtrl+O")).clicked() {
                    ui.close_menu();
                    self.dialog_open_file();
                }
                if ui.add(crate::app::mbtn("Open folder…\tCtrl+Shift+O")).clicked() {
                    ui.close_menu();
                    self.dialog_open_folder();
                }
                if ui.button("New project…").clicked() {
                    ui.close_menu();
                    self.new_project = Some(NewProjectDialog::default());
                }
                ui.menu_button("Open recent", |ui| {
                    if self.recent.is_empty() {
                        ui.label("Nothing yet");
                    }
                    for r in self.recent.clone() {
                        if ui.button(&r).clicked() {
                            ui.close_menu();
                            let p = PathBuf::from(&r);
                            if p.is_dir() {
                                self.open_folder(p);
                            } else {
                                self.open_page(&p);
                            }
                        }
                    }
                });
                ui.separator();
                let has_page = !self.pages.is_empty();
                if ui.add_enabled(has_page, crate::app::mbtn("Save\tCtrl+S")).clicked() {
                    ui.close_menu();
                    self.save_active();
                }
                if ui.add_enabled(has_page, crate::app::mbtn("Save as…\tCtrl+Shift+S")).clicked() {
                    ui.close_menu();
                    self.save_active_as();
                }
                if ui.add_enabled(has_page, egui::Button::new("Save all")).clicked() {
                    ui.close_menu();
                    self.save_all();
                }
                ui.separator();
                if ui.add_enabled(has_page || self.project_root.is_some(), egui::Button::new("Export & publish…")).on_hover_text("Export to a folder or ZIP, or upload with FTP").clicked() {
                    ui.close_menu();
                    self.open_publish();
                }
                ui.separator();
                if ui.add_enabled(has_page, crate::app::mbtn("Close page\tCtrl+W")).clicked() {
                    ui.close_menu();
                    let a = self.active;
                    self.close_page(a, false);
                }
                if ui.add_enabled(has_page, egui::Button::new("Close all (start screen)")).clicked() {
                    ui.close_menu();
                    self.close_all();
                }
                if ui.button("Quit").clicked() {
                    ui.close_menu();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
            ui.add_enabled_ui(!self.pages.is_empty(), |ui| ui.menu_button("Edit", |ui| {
                let undo = self.ps_ref().page.undo_label().map(|l| format!("Undo {l}\tCtrl+Z")).unwrap_or("Undo\tCtrl+Z".into());
                if ui.add_enabled(self.ps_ref().page.can_undo(), crate::app::mbtn(&undo)).clicked() {
                    ui.close_menu();
                    self.undo();
                }
                let redo = self.ps_ref().page.redo_label().map(|l| format!("Redo {l}\tCtrl+Y")).unwrap_or("Redo\tCtrl+Y".into());
                if ui.add_enabled(self.ps_ref().page.can_redo(), crate::app::mbtn(&redo)).clicked() {
                    ui.close_menu();
                    self.redo();
                }
                ui.separator();
                if ui.add(crate::app::mbtn("Find & replace…\tCtrl+F")).clicked() {
                    ui.close_menu();
                    self.open_find();
                }
                ui.separator();
                let sel = self.selected();
                let extras = self.menu_extras();
                let comp = sel.map(|n| crate::ui_tree::CompInfo::of(&self.ps_ref().page.doc, n)).unwrap_or_default();
                if let Some(cmd) = crate::ui_tree::element_commands(ui, sel.is_some(), &extras, &comp) {
                    if let Some(id) = sel {
                        self.apply_command(cmd, id);
                    }
                }
            }));
            ui.menu_button("View", |ui| {
                for d in DEVICES {
                    if ui.selectable_label(self.device == *d, format!("{} {} ({}px)", d.icon, d.name, d.width)).clicked() {
                        self.device = *d;
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.add(crate::app::mbtn("Zoom in\tCtrl++")).clicked() {
                    self.zoom = (self.zoom * 1.1).min(3.0);
            self.fit = false;
                }
                if ui.add(crate::app::mbtn("Zoom out\tCtrl+-")).clicked() {
                    self.zoom = (self.zoom / 1.1).max(0.25);
            self.fit = false;
                }
                if ui.add(crate::app::mbtn("Actual size\tCtrl+0")).clicked() {
                    self.zoom = 1.0;
            self.fit = false;
                }
                ui.separator();
                ui.checkbox(&mut self.show_code, "Code editor");
                ui.checkbox(&mut self.show_outlines, "Element outlines");
                ui.checkbox(&mut self.show_guides, "Layout guides (grid, columns, flex)");
                ui.checkbox(&mut self.show_col_spans, "Column spans (Bootstrap / Tailwind grid)");
                if ui.checkbox(&mut self.palette_open, "Quick classes palette\tShift Shift").changed() && !self.palette_open {
                    self.brush = None;
                }
                ui.checkbox(&mut self.show_screen_fx, "Effects (CRT, glow, glitch)")
                    .on_hover_text("Show the page's CRT screen, text glow and glitch animations on the canvas. Turn off for precise work; the page itself keeps them.");
                if ui.checkbox(&mut self.dark, "Dark theme").changed() {
                    ui.ctx().set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
                }
                ui.separator();
                ui.menu_button("Nietje (assistant)", |ui| {
                    for m in nietje::Mode::ALL {
                        if ui.selectable_label(self.nietje.mode == m, m.label()).clicked() {
                            self.nietje.mode = m;
                            ui.close_menu();
                        }
                    }
                });
            });
            ui.menu_button("Tools", |ui| {
                let has_page = !self.pages.is_empty();
                if ui.add_enabled(has_page, egui::Button::new("Check page…")).on_hover_text("Broken links and images, alt texts, labels, headings, ids").clicked() {
                    self.tools.check.open = true;
                    ui.close_menu();
                }
                if ui.add_enabled(has_page, crate::app::mbtn("Find & replace…\tCtrl+F")).clicked() {
                    self.open_find();
                    ui.close_menu();
                }
                if ui.add_enabled(has_page, egui::Button::new("Components & master pages…")).clicked() {
                    self.open_components_window();
                    ui.close_menu();
                }
                ui.separator();
                ui.add_enabled_ui(has_page, |ui| {
                    ui.menu_button("Style presets", |ui| self.style_presets_menu(ui));
                    if ui.button("88×31 buttons…").on_hover_text("Place a wall or list of 88×31 link buttons").clicked() {
                        let sel = self.selected();
                        let root = sel.and_then(|n| webbouw_core::presets::buttons_root(&self.ps_ref().page.doc, n));
                        self.open_buttons88(root);
                        ui.close_menu();
                    }
                    ui.menu_button("Frameworks", |ui| {
                        for fw in [Framework::Bootstrap, Framework::Tailwind] {
                            let linked = has_page && frameworks::uses(&self.ps_ref().page.doc, fw);
                            let label = if linked { format!("✔ {} linked", fw.name()) } else { format!("Add {}", fw.name()) };
                            if ui.add_enabled(!linked, egui::Button::new(label)).clicked() {
                                self.add_framework(fw);
                                ui.close_menu();
                            }
                        }
                    });
                });
                ui.separator();
                let mut ai_on = self.ai.settings.enabled;
                if ui.checkbox(&mut ai_on, "AI assistant (bring your own model)").changed() {
                    self.ai.settings.enabled = ai_on;
                    self.ai.open = ai_on;
                    if ai_on && self.ai.settings.configs.is_empty() {
                        self.ai.show_settings = true;
                    }
                }
                if ui.button("AI settings…").clicked() {
                    self.ai.show_settings = true;
                    ui.close_menu();
                }
                ui.separator();
                let mut on = self.mcp_enabled;
                if ui.checkbox(&mut on, "MCP server for AI assistants").changed() {
                    let ctx = ui.ctx().clone();
                    self.set_mcp_enabled(&ctx, on);
                }
                if ui.button("MCP setup…").clicked() {
                    self.show_mcp = true;
                    ui.close_menu();
                }
            });
            ui.menu_button("Preview", |ui| {
                if ui.add_enabled(!self.pages.is_empty(), crate::app::mbtn("Open live preview in browser\tCtrl+P")).clicked() {
                    ui.close_menu();
                    self.start_preview();
                }
                if let Some(p) = &self.preview {
                    ui.label(RichText::new(p.url()).small());
                }
            });
            ui.menu_button("Help", |ui| {
                if ui.button("About Webbouw").clicked() {
                    self.show_about = true;
                    ui.close_menu();
                }
            });
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            if ui.button("New").on_hover_text("New page (Ctrl+N)").clicked() {
                self.open_new_page_dialog(None);
            }
            if ui.button("Open").on_hover_text("Open page (Ctrl+O)").clicked() {
                self.dialog_open_file();
            }
            if ui.button("Save").on_hover_text("Save (Ctrl+S)").clicked() {
                self.save_active();
            }
            ui.separator();
            if ui.add_enabled(self.ps_ref().page.can_undo(), egui::Button::new("Undo")).on_hover_text("Undo (Ctrl+Z)").clicked() {
                self.undo();
            }
            if ui.add_enabled(self.ps_ref().page.can_redo(), egui::Button::new("Redo")).on_hover_text("Redo (Ctrl+Y)").clicked() {
                self.redo();
            }
            ui.separator();
            for d in DEVICES {
                if ui
                    .selectable_label(self.device == *d, format!("{} {}", d.icon, d.name))
                    .on_hover_text(format!("{} × {} px", d.width, d.height))
                    .clicked()
                {
                    self.device = *d;
                }
            }
            let custom = self.device.name == "Custom";
            if ui.selectable_label(custom, "↔ Custom").clicked() {
                self.device = Device { name: "Custom", icon: "↔", width: self.custom_width, height: 800.0 };
            }
            if custom {
                ui.add(egui::DragValue::new(&mut self.custom_width).range(240.0..=2560.0).suffix(" px").speed(4.0));
            }
            ui.separator();
            ui.label("Zoom");
            let mut pct = (self.zoom * 100.0).round();
            if ui.add(egui::DragValue::new(&mut pct).range(25.0..=300.0).suffix("%").speed(1.0)).changed() {
                self.zoom = pct / 100.0;
                self.fit = false;
            }
            ui.toggle_value(&mut self.fit, "Fit").on_hover_text("Zoom so the page width fits the window");
            ui.separator();
            ui.toggle_value(&mut self.show_code, "</> Code");
            ui.toggle_value(&mut self.show_outlines, "Outlines");
            ui.toggle_value(&mut self.show_col_spans, "Cols").on_hover_text("Show every column with the span that applies at this width");
            ui.separator();
            if self.ai.settings.enabled {
                let label = if self.ai.busy() { "✨ AI ●" } else { "✨ AI" };
                ui.toggle_value(&mut self.ai.open, label).on_hover_text("Show the AI assistant next to the canvas");
            }
            let label = if self.preview.is_some() { "🌐 Preview ●" } else { "🌐 Preview" };
            if ui.button(label).on_hover_text("Open a live preview in your browser (Ctrl+P)").clicked() {
                self.start_preview();
            }
        });
    }

    fn page_tabs(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let mut close = None;
            for i in 0..self.pages.len() {
                let p = &self.pages[i].page;
                let dirty = p.dirty || p.externals.iter().any(|e| e.dirty);
                let name = format!("{}{}", p.display_name(), if dirty { " ●" } else { "" });
                let r = ui.selectable_label(self.active == i, name);
                if r.clicked() {
                    self.active = i;
                    self.code.synced = None;
                }
                if r.middle_clicked() {
                    close = Some(i);
                }
                if ui.small_button("×").on_hover_text("Close").clicked() {
                    close = Some(i);
                }
                ui.add_space(6.0);
            }
            if let Some(i) = close {
                self.close_page(i, false);
            }
        });
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            // Breadcrumb.
            if let Some(sel) = self.selected() {
                let doc = &self.ps_ref().page.doc;
                let mut chain: Vec<NodeId> = doc.ancestors(sel).filter(|a| doc.is_element(*a)).collect();
                chain.reverse();
                chain.push(sel);
                let labels: Vec<(NodeId, String)> = chain.iter().map(|n| (*n, doc.label(*n))).collect();
                let mut clicked = None;
                for (i, (n, l)) in labels.iter().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new("›").weak());
                    }
                    let text = if *n == sel { RichText::new(l).strong() } else { RichText::new(l) };
                    if ui.add(egui::Label::new(text.small()).sense(egui::Sense::click())).clicked() {
                        clicked = Some(*n);
                    }
                }
                if let Some(c) = clicked {
                    self.select(Some(c));
                }
                let more = self.ps_ref().extra.len();
                if more > 0 {
                    ui.label(RichText::new(format!("  + {more} more selected (Ctrl+click to change)")).small().color(crate::ui_canvas::ACCENT));
                }
            } else {
                ui.label(RichText::new("No element selected – click an element on the page (Ctrl+click for more)").weak().small());
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let (w, h) = self.viewport();
                ui.label(RichText::new(format!("{w}×{h} · {:.0}%", self.zoom * 100.0)).small().weak());
                if let Some((s, t)) = &self.status {
                    if t.elapsed() < Duration::from_secs(6) {
                        ui.label(RichText::new(s).small());
                    }
                }
            });
        });
    }

    fn dialogs(&mut self, ctx: &Context) {
        self.ai_settings_window(ctx);
        self.find_window(ctx);
        self.check_window(ctx);
        self.save_block_dialog(ctx);
        self.create_component_dialog(ctx);
        self.components_window(ctx);
        self.buttons88_window(ctx);
        self.publish_window(ctx);
        self.project_dialog(ctx);
        self.mcp_window(ctx);
        // New page.
        if let Some(mut d) = self.new_page.take() {
            let mut open = true;
            let mut create = false;
            egui::Window::new("New page").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
                ui.label("Start from a template:");
                for (i, t) in TEMPLATES.iter().enumerate() {
                    if ui.radio(d.master.is_none() && d.template == i, RichText::new(t.name).strong()).clicked() {
                        d.template = i;
                        d.master = None;
                    }
                    ui.label(RichText::new(t.description).small().weak());
                }
                if !self.components.masters.is_empty() {
                    ui.separator();
                    ui.label("Or from a master page (shares its layout, updates with it):");
                    let site = self.site_root();
                    for m in &self.components.masters {
                        let rel = site.as_ref().and_then(|s| m.strip_prefix(s).ok()).unwrap_or(m).display().to_string();
                        if ui.radio(d.master.as_ref() == Some(m), RichText::new(rel).strong()).clicked() {
                            d.master = Some(m.clone());
                        }
                    }
                }
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label("File name");
                    ui.text_edit_singleline(&mut d.file_name);
                });
                if self.project_root.is_none() && d.master.is_none() {
                    ui.label(RichText::new("No folder open: the page stays unsaved until you use Save as.").small().weak());
                }
                if ui.button("Create").clicked() {
                    create = true;
                }
            });
            if create {
                let (t, n) = (d.template, d.file_name.clone());
                match d.master.clone() {
                    Some(m) => self.create_page_from_master(&m, &n),
                    None => self.create_page(t, &n),
                }
            } else if open {
                self.new_page = Some(d);
            }
        }
        // New CSS rule.
        if let Some(mut d) = self.new_rule.take() {
            let mut open = true;
            let mut create = false;
            let names: Vec<(usize, String)> = {
                let all: Vec<(usize, SheetSource, String)> = self.page().sheets().iter().enumerate().map(|(i, s)| (i, s.source, s.name.clone())).collect();
                let page = &self.ps_ref().page;
                all.into_iter().filter(|(_, src, _)| page.is_sheet_editable(*src)).map(|(i, _, n)| (i, n)).collect()
            };
            if !names.iter().any(|(i, _)| *i == d.sheet) {
                d.sheet = names.last().map_or(usize::MAX, |(i, _)| *i);
            }
            egui::Window::new("New CSS rule").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Selector");
                    ui.text_edit_singleline(&mut d.selector);
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut d.use_media, "Only when");
                    ui.add_enabled(d.use_media, egui::TextEdit::singleline(&mut d.media).desired_width(180.0));
                });
                if !names.is_empty() {
                    let current = names.iter().find(|(i, _)| *i == d.sheet).map(|(_, n)| n.clone()).unwrap_or_default();
                    egui::ComboBox::from_label("Stylesheet").selected_text(current).show_ui(ui, |ui| {
                        for (i, n) in names.iter() {
                            ui.selectable_value(&mut d.sheet, *i, n);
                        }
                    });
                }
                if !d.selector.trim().is_empty() && css::parse_selector_list(&d.selector).is_empty() {
                    ui.colored_label(egui::Color32::LIGHT_RED, "This selector can't be parsed");
                }
                if ui.button("Create rule").clicked() {
                    create = true;
                }
            });
            if create && !d.selector.trim().is_empty() {
                let media = if d.use_media { Some(d.media.clone()) } else { None };
                let sel = d.selector.trim().to_string();
                self.create_rule(&sel, media.as_deref(), d.sheet);
                self.right_tab = RightTab::Style;
            } else if open && !create {
                self.new_rule = Some(d);
            }
        }
        if let Some(i) = self.confirm_close {
            let mut keep = true;
            egui::Window::new("Unsaved changes").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label(format!("{} has unsaved changes.", self.pages.get(i).map(|p| p.page.display_name()).unwrap_or_default()));
                ui.horizontal(|ui| {
                    if ui.button("Save").clicked() {
                        let a = self.active;
                        self.active = i;
                        if self.save_active() {
                            self.close_page(i, true);
                        }
                        self.active = a.min(self.pages.len().saturating_sub(1));
                        keep = false;
                    }
                    if ui.button("Discard").clicked() {
                        self.close_page(i, true);
                        keep = false;
                    }
                    if ui.button("Cancel").clicked() {
                        keep = false;
                    }
                });
            });
            if !keep {
                self.confirm_close = None;
            }
        }
        if self.confirm_quit {
            egui::Window::new("Quit Webbouw?").collapsible(false).resizable(false).show(ctx, |ui| {
                ui.label("Some pages have unsaved changes.");
                ui.horizontal(|ui| {
                    if ui.button("Save all and quit").clicked() {
                        self.save_all();
                        if !self.any_dirty() {
                            self.allow_quit = true;
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        self.confirm_quit = false;
                    }
                    if ui.button("Quit without saving").clicked() {
                        self.allow_quit = true;
                        self.confirm_quit = false;
                        ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                    if ui.button("Cancel").clicked() {
                        self.confirm_quit = false;
                    }
                });
            });
        }
        if self.show_about {
            egui::Window::new("About Webbouw").collapsible(false).resizable(false).open(&mut self.show_about).show(ctx, |ui| {
                ui.heading("Webbouw");
                ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                ui.label("A visual HTML & CSS editor written entirely in Rust.");
                ui.separator();
                ui.label(RichText::new("Shortcuts").strong());
                for (k, v) in [
                    ("Click / ↑ ↓ ← →", "Select element / sibling / parent / child"),
                    ("Double-click / Enter", "Edit text in place"),
                    ("Drag", "Move element (canvas or tree)"),
                    ("Del", "Delete element"),
                    ("Ctrl+D", "Duplicate"),
                    ("Alt+↑ / Alt+↓", "Move up / down"),
                    ("Ctrl+C / X / V", "Copy / cut / paste element"),
                    ("Ctrl+Z / Ctrl+Y", "Undo / redo"),
                    ("Ctrl+N / Ctrl+O", "New page / open page"),
                    ("Ctrl+Shift+O", "Open folder"),
                    ("Ctrl+W", "Close page (all closed: start screen)"),
                    ("Ctrl+S", "Save page and stylesheets"),
                    ("Ctrl+P", "Live preview in browser"),
                    ("Ctrl+Enter", "Apply code editor changes"),
                ] {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(k).monospace());
                        ui.label(v);
                    });
                }
            });
        }
    }
}

impl WebbouwApp {
    fn project_dialog(&mut self, ctx: &Context) {
        let Some(mut d) = self.new_project.take() else { return };
        let mut open = true;
        let mut create = false;
        egui::Window::new("New project").collapsible(false).resizable(false).open(&mut open).show(ctx, |ui| {
            egui::Grid::new("new-project").num_columns(2).spacing([10.0, 8.0]).show(ui, |ui| {
                ui.label("Name");
                ui.add(egui::TextEdit::singleline(&mut d.name).desired_width(260.0));
                ui.end_row();
                ui.label("Location");
                ui.horizontal(|ui| {
                    ui.label(RichText::new(crate::welcome::tilde(&d.location)).monospace());
                    if ui.small_button("Change…").clicked() {
                        if let Some(p) = rfd::FileDialog::new().set_directory(&d.location).pick_folder() {
                            d.location = p;
                        }
                    }
                });
                ui.end_row();
                ui.label("Template");
                egui::ComboBox::from_id_salt("project-template").selected_text(TEMPLATES[d.template].name).show_ui(ui, |ui| {
                    for (i, t) in TEMPLATES.iter().enumerate() {
                        ui.selectable_value(&mut d.template, i, t.name).on_hover_text(t.description);
                    }
                });
                ui.end_row();
            });
            ui.label(RichText::new(format!("Creates {}", crate::welcome::tilde(&d.location.join(d.name.trim()).join("index.html")))).small().weak());
            if let Some(e) = &d.error {
                ui.colored_label(egui::Color32::LIGHT_RED, e);
            }
            ui.add_space(4.0);
            if ui.button("Create project").clicked() || ui.input(|i| i.key_pressed(Key::Enter)) {
                create = true;
            }
        });
        if create {
            let (loc, name, t) = (d.location.clone(), d.name.clone(), d.template);
            match self.create_project(&loc, &name, t) {
                Ok(dir) => self.set_status(format!("Created project {}", dir.display())),
                Err(e) => {
                    d.error = Some(e);
                    self.new_project = Some(d);
                }
            }
        } else if open {
            self.new_project = Some(d);
        }
    }

    fn mcp_window(&mut self, ctx: &Context) {
        if !self.show_mcp {
            return;
        }
        let mut open = true;
        egui::Window::new("MCP server").collapsible(false).resizable(false).default_width(520.0).open(&mut open).show(ctx, |ui| {
            ui.label("MCP lets AI assistants such as Claude read and edit the pages open in Webbouw: inspect the outline, change HTML and CSS, insert blocks, take screenshots and save. Every change shows up live and can be undone with Ctrl+Z.");
            ui.add_space(6.0);
            let mut on = self.mcp_enabled;
            if ui.checkbox(&mut on, RichText::new("Enable the MCP server").strong()).changed() {
                self.set_mcp_enabled(ctx, on);
            }
            ui.label(RichText::new("It only listens on this computer (127.0.0.1) and refuses requests from websites.").small().weak());
            let url = self.mcp.as_ref().map(|m| m.url()).unwrap_or_else(|| format!("http://127.0.0.1:{}/mcp", crate::mcp::DEFAULT_PORT));
            ui.separator();
            if self.mcp.is_some() {
                ui.label(format!("Running on {url} · {} calls so far", self.mcp_calls));
            } else {
                ui.label(RichText::new("Not running").weak());
            }
            ui.add_space(6.0);
            let snippet = |ui: &mut egui::Ui, title: &str, text: String| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(title).strong());
                    if ui.small_button("Copy").clicked() {
                        ui.ctx().copy_text(text.clone());
                    }
                });
                let mut t = text;
                ui.add(egui::TextEdit::multiline(&mut t).code_editor().desired_rows(1).desired_width(f32::INFINITY).interactive(true));
            };
            snippet(ui, "Claude Code (terminal)", crate::mcp::claude_code_command(&url));
            ui.add_space(4.0);
            snippet(ui, "Claude Desktop & other stdio clients (config file)", crate::mcp::desktop_config(&url));
            ui.label(RichText::new("Claude Desktop: Settings → Developer → Edit Config, paste the webbouw entry, restart Claude Desktop. Keep Webbouw running with MCP enabled.").small().weak());
        });
        if !open {
            self.show_mcp = false;
        }
    }
}

/// Replaces an element's children with parsed HTML.
pub fn set_inner_html(page: &mut Page, id: NodeId, src: &str) {
    // Glitch headings show copies of their text from `data-text`: keep it in step when it
    // matched the old text.
    let old_text = page.doc.text_content(id);
    let synced = page.doc.element(id).and_then(|e| e.attr("data-text")).is_some_and(|t| t.trim() == old_text.trim());
    for c in page.doc.children(id).to_vec() {
        page.doc.remove(c);
    }
    let (frag, _) = html::parse_fragment(src);
    for c in frag.children(frag.root()).to_vec() {
        let n = page.doc.import_subtree(&frag, c);
        page.doc.append(id, n);
    }
    if synced {
        let text = page.doc.text_content(id);
        if let Some(el) = page.doc.element_mut(id) {
            el.set_attr("data-text", text.trim());
        }
    }
}

fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 6 || out.len() > 5000 {
        return;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target" | "vendor") {
            continue;
        }
        if p.is_dir() {
            walk(&p, depth + 1, out);
        } else {
            out.push(p);
        }
    }
}

impl eframe::App for WebbouwApp {
    fn update(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        // Close handling.
        if ctx.input(|i| i.viewport().close_requested()) && !self.allow_quit && self.any_dirty() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            self.confirm_quit = true;
        }
        // Files dropped on the window.
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|f| f.path.clone()).collect());
        for p in dropped {
            if p.is_dir() {
                self.open_folder(p);
            } else if matches!(p.extension().and_then(|e| e.to_str()), Some("html" | "htm")) {
                self.open_page(&p);
            } else {
                self.set_status(format!("Drop an .html file or a folder ({} is neither)", p.display()));
            }
        }
        let title = if self.pages.is_empty() {
            "Webbouw".to_string()
        } else {
            let p = &self.ps_ref().page;
            format!("{}{} — Webbouw", p.display_name(), if p.dirty { " ●" } else { "" })
        };
        if self.last_title != title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
        self.poll_mcp(ctx);
        self.poll_ai(ctx);
        if !self.pages.is_empty() {
            self.watch_disk(ctx);
        }

        if self.inline_edit.is_none() && self.new_page.is_none() && self.new_rule.is_none() && self.new_project.is_none() {
            self.shortcuts(ctx);
        }

        if self.pages.is_empty() {
            egui::TopBottomPanel::top("menu").show(ctx, |ui| self.menu_bar(ui));
            if let Some((s, t)) = &self.status {
                if t.elapsed() < Duration::from_secs(6) {
                    let s = s.clone();
                    egui::TopBottomPanel::bottom("status").show(ctx, |ui| ui.label(RichText::new(s).small()));
                }
            }
            let area = egui::CentralPanel::default().show(ctx, |ui| self.welcome_ui(ui)).response.rect;
            self.dialogs(ctx);
            self.nietje_tick();
            self.nietje_show(ctx, area);
            if self.mcp.is_some() {
                ctx.request_repaint_after(Duration::from_millis(500));
            }
            return;
        }
        self.validate_style_target();

        egui::TopBottomPanel::top("menu").show(ctx, |ui| {
            self.menu_bar(ui);
            self.toolbar(ui);
        });
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| self.status_bar(ui));

        egui::SidePanel::left("left").default_width(270.0).width_range(200.0..=480.0).show(ctx, |ui| {
            egui::TopBottomPanel::bottom("tree_panel").resizable(true).default_height(ui.available_height() * 0.5).show_inside(ui, |ui| {
                ui.add_space(4.0);
                ui.label(RichText::new("DOM tree").strong());
                ui.separator();
                self.tree_ui(ui);
            });
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.left_tab, LeftTab::Library, "Library");
                ui.selectable_value(&mut self.left_tab, LeftTab::Project, "Project");
                ui.selectable_value(&mut self.left_tab, LeftTab::Assets, "Assets");
            });
            ui.separator();
            match self.left_tab {
                LeftTab::Library => self.library_ui(ui),
                LeftTab::Project => self.project_ui(ui),
                LeftTab::Assets => self.assets_ui(ui),
            }
        });

        egui::SidePanel::right("right").default_width(330.0).width_range(260.0..=560.0).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.right_tab, RightTab::Element, "Element");
                ui.selectable_value(&mut self.right_tab, RightTab::Style, "Style");
                ui.selectable_value(&mut self.right_tab, RightTab::Css, "CSS rules");
                ui.selectable_value(&mut self.right_tab, RightTab::History, "History");
            });
            ui.separator();
            egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| match self.right_tab {
                RightTab::Element => self.element_ui(ui),
                RightTab::Style => self.style_ui(ui),
                RightTab::Css => self.css_ui(ui),
                RightTab::History => self.history_ui(ui),
            });
        });

        if self.ai.settings.enabled && self.ai.open {
            egui::SidePanel::right("ai").default_width(340.0).width_range(260.0..=640.0).show(ctx, |ui| self.ai_panel_ui(ui));
        }

        if self.show_code {
            egui::TopBottomPanel::bottom("code").resizable(true).default_height(260.0).height_range(120.0..=800.0).show(ctx, |ui| {
                self.code_ui(ui);
            });
        }

        let central = egui::CentralPanel::default()
            .frame(egui::Frame::NONE.fill(ctx.style().visuals.extreme_bg_color))
            .show(ctx, |ui| {
                egui::Frame::NONE.inner_margin(egui::Margin::symmetric(6, 2)).fill(ctx.style().visuals.panel_fill).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    self.page_tabs(ui);
                });
                if self.pages.is_empty() {
                    return;
                }
                self.disk_conflict_banner(ui);
                self.master_banner(ui);
                self.canvas_ui(ui);
            })
            .response
            .rect;

        self.dialogs(ctx);
        if !self.pages.is_empty() {
            self.quick_palette(ctx);
            self.sync_preview();
            self.nietje_tick();
        }
        self.nietje_show(ctx, central);
        if self.preview.is_some() || self.mcp.is_some() {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        eframe::set_value(storage, "recent", &self.recent);
        eframe::set_value(storage, "dark", &self.dark);
        eframe::set_value(storage, "screen_fx", &self.show_screen_fx);
        eframe::set_value(storage, "col_spans", &self.show_col_spans);
        eframe::set_value(storage, "mcp", &self.mcp_enabled);
        eframe::set_value(storage, "nietje", &self.nietje.mode);
        eframe::set_value(storage, "ai", &self.ai.settings);
        eframe::set_value(storage, "publish", &self.publish.settings);
    }
}

/// A menu button; text after a tab is shown as a right-aligned shortcut hint.
pub fn mbtn(text: &str) -> egui::Button<'static> {
    match text.split_once('\t') {
        Some((label, shortcut)) => egui::Button::new(label.to_string()).shortcut_text(shortcut.to_string()),
        None => egui::Button::new(text.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn multiple_selection_is_ordered_and_skips_nested() {
        let page = Page::from_html("<div class=\"row\"><div id=\"a\"><p>x</p></div><div id=\"b\"></div><div id=\"c\"></div></div>", None);
        let mut ps = PageState::new(page);
        let doc = &ps.page.doc;
        let divs = doc.find_all(doc.root(), "div");
        let (a, b, c) = (divs[1], divs[2], divs[3]);
        let p = doc.find_all(doc.root(), "p")[0];
        ps.select(Some(c));
        ps.toggle_selected(a);
        ps.toggle_selected(p);
        assert_eq!(ps.selection(), vec![a, c], "in page order, the p inside a is dropped");
        ps.toggle_selected(c);
        assert_eq!(ps.selected, Some(a));
        ps.toggle_selected(b);
        assert_eq!(ps.selection(), vec![a, b]);
        ps.select(Some(b));
        assert!(ps.extra.is_empty());
    }

    #[test]
    fn editing_a_glitch_heading_updates_its_copies() {
        let mut page = Page::from_html("<h1 class=\"cy-glitch-flash\" data-text=\"SIGNAL LOST\">SIGNAL LOST</h1><p data-text=\"custom\">x</p>", None);
        let h1 = page.doc.find_all(page.doc.root(), "h1")[0];
        set_inner_html(&mut page, h1, "Back <b>online</b>");
        assert_eq!(page.doc.element(h1).unwrap().attr("data-text"), Some("Back online"));
        // A data-text that was not a copy of the text is left alone.
        let p = page.doc.find_all(page.doc.root(), "p")[0];
        set_inner_html(&mut page, p, "y");
        assert_eq!(page.doc.element(p).unwrap().attr("data-text"), Some("custom"));
    }
}
