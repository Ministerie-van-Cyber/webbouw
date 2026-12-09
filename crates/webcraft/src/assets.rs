//! The Assets panel: images, fonts and media of the site, with thumbnails, where they are
//! used, and quick ways to put them on the page.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use egui::{vec2, Color32, RichText, Sense, Ui};
use webcraft_core::export;
use webcraft_core::page::InsertPosition;

use crate::app::{DragPayload, WebCraftApp};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AssetKind {
    Image,
    Font,
    Media,
    Document,
}

impl AssetKind {
    fn of(p: &Path) -> Option<Self> {
        let ext = p.extension()?.to_str()?.to_ascii_lowercase();
        Some(match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "avif" | "ico" | "bmp" => AssetKind::Image,
            "woff" | "woff2" | "ttf" | "otf" => AssetKind::Font,
            "mp4" | "webm" | "ogv" | "mp3" | "ogg" | "wav" => AssetKind::Media,
            "pdf" | "zip" | "txt" | "csv" | "docx" | "xlsx" => AssetKind::Document,
            _ => return None,
        })
    }

    fn folder(self) -> &'static str {
        match self {
            AssetKind::Image => "img",
            AssetKind::Font => "fonts",
            AssetKind::Media => "media",
            AssetKind::Document => "files",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Asset {
    pub path: PathBuf,
    /// Relative to the site folder, with forward slashes.
    pub rel: String,
    pub kind: AssetKind,
    pub bytes: u64,
    pub used: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum AssetFilter {
    #[default]
    All,
    Images,
    Fonts,
    Media,
    Unused,
}

#[derive(Default)]
pub struct AssetsState {
    pub list: Vec<Asset>,
    scanned: Option<(PathBuf, Instant)>,
    pub filter: AssetFilter,
    pub search: String,
}

/// Scans a site for assets and marks which ones its pages and stylesheets use.
pub fn scan(site: &Path) -> Vec<Asset> {
    let mut files = Vec::new();
    fn walk(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
        if depth > 6 || out.len() > 5000 {
            return;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') || matches!(name.as_str(), "node_modules" | "target") {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                walk(&p, depth + 1, out);
            } else {
                out.push(p);
            }
        }
    }
    walk(site, 0, &mut files);
    // What the pages and stylesheets reference.
    let mut used: HashSet<PathBuf> = HashSet::new();
    for f in &files {
        let ext = f.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase());
        let refs = match ext.as_deref() {
            Some("html" | "htm") => std::fs::read_to_string(f).map(|s| export::html_refs(&s)).unwrap_or_default(),
            Some("css") => std::fs::read_to_string(f).map(|s| export::css_refs(&s)).unwrap_or_default(),
            _ => continue,
        };
        let dir = f.parent().unwrap_or(site);
        for r in refs {
            let r = r.trim();
            if r.is_empty() || r.contains(':') || r.starts_with('#') || r.starts_with("//") {
                continue;
            }
            let clean = r.split(['?', '#']).next().unwrap_or(r).replace("%20", " ");
            let p = if let Some(abs) = clean.strip_prefix('/') { site.join(abs) } else { dir.join(&clean) };
            used.insert(normalize(&p));
        }
    }
    let mut out: Vec<Asset> = files
        .into_iter()
        .filter_map(|p| {
            let kind = AssetKind::of(&p)?;
            let rel = p.strip_prefix(site).ok()?.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/");
            let bytes = std::fs::metadata(&p).map(|m| m.len()).unwrap_or(0);
            let used = used.contains(&normalize(&p));
            Some(Asset { path: p, rel, kind, bytes, used })
        })
        .collect();
    out.sort_by(|a, b| a.rel.to_lowercase().cmp(&b.rel.to_lowercase()));
    out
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

fn size_text(b: u64) -> String {
    if b >= 1 << 20 {
        format!("{:.1} MB", b as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", b.div_ceil(1024))
    }
}

/// A file name in `dir` that does not exist yet ("photo.jpg", "photo-2.jpg", …).
pub(crate) fn free_name(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.to_string(), String::new()),
    };
    (2..).map(|i| dir.join(format!("{stem}-{i}{ext}"))).find(|p| !p.exists()).unwrap_or(p)
}

impl WebCraftApp {
    pub fn refresh_assets(&mut self, force: bool) {
        let Some(site) = self.site_root() else {
            self.assets.list.clear();
            self.assets.scanned = None;
            return;
        };
        let stale = match &self.assets.scanned {
            Some((p, t)) => *p != site || t.elapsed() > Duration::from_secs(5),
            None => true,
        };
        if stale || force {
            self.assets.list = scan(&site);
            self.assets.scanned = Some((site, Instant::now()));
        }
    }

    /// Copies files into the site (img/, fonts/, media/ or files/).
    fn add_asset_files(&mut self) {
        let Some(site) = self.site_root() else {
            self.set_status("Save the page or open a site folder first");
            return;
        };
        let Some(files) = rfd::FileDialog::new().set_title("Add files to the site").pick_files() else { return };
        let mut added = 0;
        for f in files {
            let kind = AssetKind::of(&f).unwrap_or(AssetKind::Document);
            let dir = site.join(kind.folder());
            if f.starts_with(&site) {
                continue; // already part of the site
            }
            let Some(name) = f.file_name().map(|n| n.to_string_lossy().to_string()) else { continue };
            let dest = free_name(&dir, &name);
            match std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(&f, &dest)) {
                Ok(_) => added += 1,
                Err(e) => self.set_status(format!("Could not copy {name}: {e}")),
            }
        }
        if added > 0 {
            self.set_status(format!("Added {added} file{} to the site", if added == 1 { "" } else { "s" }));
        }
        self.refresh_assets(true);
        self.refresh_project();
    }

    /// Uses an asset on the page: sets the selected image's source, or inserts an element.
    pub fn use_asset(&mut self, i: usize, target: Option<NodeId>, pos: Option<InsertPosition>) {
        let Some(a) = self.assets.list.get(i).cloned() else { return };
        if self.pages.is_empty() {
            return;
        }
        let src = self.relative_to_page(&a.path);
        let name = a.path.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_default();
        let esc = webcraft_core::html::escape_attr(&src);
        // Clicking an image while an <img> is selected swaps its picture.
        if target.is_none() && a.kind == AssetKind::Image {
            if let Some(sel) = self.selected() {
                if self.ps_ref().page.doc.tag(sel) == Some("img") {
                    self.page().checkpoint("Change image");
                    if let Some(e) = self.page().doc.element_mut(sel) {
                        e.set_attr("src", &src);
                    }
                    self.page().touch();
                    self.set_status(format!("Image set to {src}"));
                    return;
                }
            }
        }
        match a.kind {
            AssetKind::Image => {
                let alt = webcraft_core::html::escape_attr(&name);
                self.insert_snippet(&format!("image {}", a.rel), &format!(r#"<img src="{esc}" alt="{alt}">"#), "", None, target, pos);
            }
            AssetKind::Media => {
                let audio = matches!(a.path.extension().and_then(|x| x.to_str()), Some("mp3" | "ogg" | "wav"));
                let tag = if audio { "audio" } else { "video" };
                self.insert_snippet(&format!("{tag} {}", a.rel), &format!(r#"<{tag} src="{esc}" controls></{tag}>"#), "", None, target, pos);
            }
            AssetKind::Document => {
                let text = webcraft_core::html::escape_text(&name);
                self.insert_snippet(&format!("link {}", a.rel), &format!(r#"<a href="{esc}" download>{text}</a>"#), "", None, target, pos);
            }
            AssetKind::Font => self.add_font_face(&a, &src),
        }
    }

    /// Adds an @font-face rule for a font file to the page's stylesheet.
    fn add_font_face(&mut self, a: &Asset, src: &str) {
        let family = a.path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        let family = family.split(['-', '_']).next().unwrap_or(&family).to_string();
        let format = match a.path.extension().and_then(|x| x.to_str()).unwrap_or("") {
            "woff2" => "woff2",
            "woff" => "woff",
            "otf" => "opentype",
            _ => "truetype",
        };
        let css = format!("@font-face {{\n  font-family: \"{family}\";\n  src: url(\"{src}\") format(\"{format}\");\n  font-display: swap;\n}}\n");
        let source = {
            let page = self.page();
            let sources: Vec<_> = page.sheets().iter().map(|s| s.source).collect();
            sources.into_iter().rev().find(|s| page.is_sheet_editable(*s))
        };
        if let Some(s) = source {
            if self.page().sheet_text(s).contains(&format!("url(\"{src}\")")) {
                self.set_status(format!("The font is already set up: font-family: \"{family}\""));
                return;
            }
        }
        self.page().checkpoint("Add font");
        let source = source.unwrap_or_else(|| self.page().ensure_style_element());
        let text = self.page().sheet_text(source);
        let new = format!("{css}\n{text}");
        self.page().set_sheet_text(source, &new);
        self.set_status(format!("Added @font-face – use font-family: \"{family}\""));
    }

    pub fn assets_ui(&mut self, ui: &mut Ui) {
        let Some(site) = self.site_root() else {
            ui.label("Save the page or open a site folder to see its images, fonts and media.");
            return;
        };
        self.refresh_assets(false);
        ui.horizontal(|ui| {
            if ui.small_button("+ Add files…").on_hover_text("Copy images, fonts or media into the site").clicked() {
                self.add_asset_files();
            }
            if ui.small_button("Refresh").clicked() {
                self.refresh_assets(true);
            }
        });
        ui.horizontal(|ui| {
            ui.add(egui::TextEdit::singleline(&mut self.assets.search).hint_text("Filter").desired_width(f32::INFINITY));
        });
        ui.horizontal_wrapped(|ui| {
            for (f, label) in [(AssetFilter::All, "All"), (AssetFilter::Images, "Images"), (AssetFilter::Fonts, "Fonts"), (AssetFilter::Media, "Media"), (AssetFilter::Unused, "Unused")] {
                ui.selectable_value(&mut self.assets.filter, f, RichText::new(label).small());
            }
        });
        let search = self.assets.search.to_lowercase();
        let filter = self.assets.filter;
        let shown: Vec<(usize, Asset)> = self
            .assets
            .list
            .iter()
            .enumerate()
            .filter(|(_, a)| match filter {
                AssetFilter::All => true,
                AssetFilter::Images => a.kind == AssetKind::Image,
                AssetFilter::Fonts => a.kind == AssetKind::Font,
                AssetFilter::Media => matches!(a.kind, AssetKind::Media | AssetKind::Document),
                AssetFilter::Unused => !a.used,
            })
            .filter(|(_, a)| search.is_empty() || a.rel.to_lowercase().contains(&search))
            .map(|(i, a)| (i, a.clone()))
            .collect();
        let unused = self.assets.list.iter().filter(|a| !a.used).count();
        ui.label(
            RichText::new(format!("{} file{} · {} unused · click to use, drag onto the page", self.assets.list.len(), if self.assets.list.len() == 1 { "" } else { "s" }, unused))
                .small()
                .weak(),
        );
        ui.separator();
        let mut use_it = None;
        let ctx = ui.ctx().clone();
        egui::ScrollArea::vertical().id_salt("assets").auto_shrink([false, false]).show(ui, |ui| {
            if shown.is_empty() {
                ui.label(RichText::new("Nothing here yet.").weak());
            }
            let cell = vec2(92.0, 108.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (i, a) in &shown {
                    let (rect, resp) = ui.allocate_exact_size(cell, Sense::click_and_drag());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let v = ui.style().interact(&resp);
                    ui.painter().rect_filled(rect, 4.0, if resp.hovered() { v.bg_fill } else { ui.visuals().faint_bg_color });
                    let thumb = egui::Rect::from_min_size(rect.min + vec2(6.0, 6.0), vec2(cell.x - 12.0, 64.0));
                    match a.kind {
                        AssetKind::Image => {
                            let tex = self.images.texture(&ctx, &a.path.to_string_lossy());
                            match tex {
                                Some((id, size)) => {
                                    let scale = (thumb.width() / size.x).min(thumb.height() / size.y).min(1.0);
                                    let r = egui::Rect::from_center_size(thumb.center(), size * scale);
                                    ui.painter().image(id, r, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                }
                                None => {
                                    ui.painter().text(thumb.center(), egui::Align2::CENTER_CENTER, "🖼", egui::FontId::proportional(28.0), ui.visuals().weak_text_color());
                                }
                            }
                        }
                        k => {
                            let icon = match k {
                                AssetKind::Font => "Aa",
                                AssetKind::Media => "▶",
                                _ => "📄",
                            };
                            ui.painter().text(thumb.center(), egui::Align2::CENTER_CENTER, icon, egui::FontId::proportional(28.0), ui.visuals().text_color());
                        }
                    }
                    let name = a.path.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
                    let short: String = if name.chars().count() > 14 { name.chars().take(13).collect::<String>() + "…" } else { name.clone() };
                    ui.painter().text(egui::pos2(rect.center().x, rect.min.y + 76.0), egui::Align2::CENTER_TOP, short, egui::FontId::proportional(11.0), ui.visuals().text_color());
                    let meta = if a.used { size_text(a.bytes) } else { format!("{} · unused", size_text(a.bytes)) };
                    let mcol = if a.used { ui.visuals().weak_text_color() } else { Color32::from_rgb(230, 160, 60) };
                    ui.painter().text(egui::pos2(rect.center().x, rect.min.y + 92.0), egui::Align2::CENTER_TOP, meta, egui::FontId::proportional(10.0), mcol);
                    let resp = resp.on_hover_text(format!(
                        "{}\n{}\n{}",
                        a.rel,
                        size_text(a.bytes),
                        match a.kind {
                            AssetKind::Image => "Click: insert, or replace the selected image",
                            AssetKind::Font => "Click: add @font-face to the page",
                            _ => "Click: insert on the page",
                        }
                    ));
                    if resp.clicked() {
                        use_it = Some(*i);
                    }
                    if resp.drag_started() && a.kind != AssetKind::Font {
                        egui::DragAndDrop::set_payload(ui.ctx(), DragPayload::Asset(*i));
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Copy path").clicked() {
                            ui.ctx().copy_text(a.rel.clone());
                            ui.close_menu();
                        }
                    });
                }
            });
        });
        let _ = site;
        if let Some(i) = use_it {
            self.use_asset(i, None, None);
        }
    }
}

use webcraft_core::dom::NodeId;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_used_and_unused_assets() {
        let d = std::env::temp_dir().join(format!("wc-assets-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("img")).unwrap();
        std::fs::create_dir_all(d.join("css")).unwrap();
        std::fs::create_dir_all(d.join("fonts")).unwrap();
        std::fs::write(d.join("index.html"), r#"<img src="img/a.png"><a href="/files/x.pdf">x</a>"#).unwrap();
        std::fs::write(d.join("css/site.css"), "body{background:url(../img/bg.jpg)} @font-face{src:url('../fonts/f.woff2')}").unwrap();
        for f in ["img/a.png", "img/bg.jpg", "img/unused.gif", "fonts/f.woff2"] {
            std::fs::write(d.join(f), [0u8; 10]).unwrap();
        }
        std::fs::create_dir_all(d.join("files")).unwrap();
        std::fs::write(d.join("files/x.pdf"), "x").unwrap();
        let list = scan(&d);
        let get = |rel: &str| list.iter().find(|a| a.rel == rel).unwrap();
        assert!(get("img/a.png").used);
        assert!(get("img/bg.jpg").used);
        assert!(get("fonts/f.woff2").used);
        assert!(get("files/x.pdf").used);
        assert!(!get("img/unused.gif").used);
        assert_eq!(get("fonts/f.woff2").kind, AssetKind::Font);
        assert_eq!(free_name(&d.join("img"), "a.png"), d.join("img/a-2.png"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
