//! The start screen shown when no page is open: new page or project from a template, open a
//! page or folder, recent files, and a few settings.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::{vec2, Color32, RichText, Sense, Stroke, StrokeKind, Ui};
use webbouw_core::library::TEMPLATES;
use webbouw_core::page::Page;
use webbouw_core::style;

use crate::app::{NewProjectDialog, WebbouwApp};
use crate::images::ImageCache;
use crate::layout::{layout_document, scale_style, Layout, LayoutParams};
use crate::nietje::Mode;
use crate::paint::paint_layout;

const THUMB: egui::Vec2 = egui::Vec2::new(232.0, 150.0);
const THUMB_VIEWPORT: f32 = 1280.0;

/// Rendered template previews for the gallery.
#[derive(Default)]
pub struct Thumbnails {
    layouts: Vec<Arc<Layout>>,
    images: ImageCache,
}

impl Thumbnails {
    fn ensure(&mut self, ctx: &egui::Context) {
        if self.layouts.len() == TEMPLATES.len() {
            return;
        }
        let zoom = THUMB.x / THUMB_VIEWPORT;
        let viewport = vec2(THUMB_VIEWPORT, THUMB.y / zoom);
        self.layouts = TEMPLATES
            .iter()
            .map(|t| {
                let mut page = Page::from_html(t.html, None);
                let sheets: Vec<_> = page.sheets().iter().map(|s| s.sheet.clone()).collect();
                let refs: Vec<_> = sheets.iter().collect();
                let mut styles = style::compute_styles(&page.doc, &refs, (viewport.x, viewport.y)).map;
                for s in styles.values_mut() {
                    scale_style(s, zoom);
                }
                let params = LayoutParams { viewport, zoom };
                let images = &mut self.images;
                Arc::new(ctx.fonts(|f| layout_document(&page.doc, &styles, f, images, &params)))
            })
            .collect();
    }
}

fn section(ui: &mut Ui, title: &str) {
    ui.add_space(6.0);
    ui.label(RichText::new(title).size(13.0).strong().color(ui.visuals().weak_text_color()));
    ui.add_space(4.0);
}

/// A large, flat, full-width button with a title and a hint.
fn action(ui: &mut Ui, title: &str, hint: &str, shortcut: &str) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(vec2(w, 44.0), Sense::click());
    let v = ui.visuals();
    let fill = if resp.hovered() { v.widgets.hovered.weak_bg_fill } else { v.faint_bg_color };
    ui.painter().rect(rect, 6.0, fill, Stroke::NONE, StrokeKind::Inside);
    let text = v.strong_text_color();
    let weak = v.weak_text_color();
    ui.painter().text(rect.left_top() + vec2(12.0, 7.0), egui::Align2::LEFT_TOP, title, egui::FontId::proportional(15.0), text);
    ui.painter().text(rect.left_top() + vec2(12.0, 26.0), egui::Align2::LEFT_TOP, hint, egui::FontId::proportional(11.5), weak);
    if !shortcut.is_empty() {
        ui.painter().text(rect.right_center() - vec2(12.0, 0.0), egui::Align2::RIGHT_CENTER, shortcut, egui::FontId::monospace(11.5), weak);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

impl WebbouwApp {
    pub fn welcome_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        self.thumbs.ensure(&ctx);
        egui::ScrollArea::vertical().auto_shrink([false, false]).show(ui, |ui| {
            let full = ui.available_width();
            let width = full.min(1080.0);
            ui.add_space(28.0);
            ui.horizontal(|ui| {
                ui.add_space(((full - width) / 2.0).max(0.0));
                ui.vertical(|ui| {
                    ui.set_width(width);
                    self.welcome_header(ui);
                    ui.add_space(18.0);
                    ui.columns(2, |cols| {
                        cols[0].set_max_width(width * 0.42);
                        self.welcome_start(&mut cols[0]);
                        self.welcome_recent(&mut cols[1]);
                    });
                    ui.add_space(14.0);
                    self.welcome_gallery(ui, width);
                    ui.add_space(18.0);
                    ui.separator();
                    self.welcome_settings(ui);
                    ui.add_space(20.0);
                });
            });
        });
    }

    fn welcome_header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let tex = self.app_icon.get_or_insert_with(|| {
                let img = egui::ColorImage::from_rgba_unmultiplied([128, 128], &crate::icon::rgba(128));
                ui.ctx().load_texture("webbouw-icon", img, egui::TextureOptions::LINEAR)
            });
            ui.add(egui::Image::new((tex.id(), vec2(64.0, 64.0))));
            ui.add_space(8.0);
            ui.vertical(|ui| {
                ui.add_space(6.0);
                ui.label(RichText::new("Webbouw").size(30.0).strong());
                ui.label(RichText::new(format!("Visual HTML & CSS editor · Ministerie van Cyber · version {}", env!("CARGO_PKG_VERSION"))).weak());
            });
        });
    }

    fn welcome_start(&mut self, ui: &mut Ui) {
        section(ui, "START");
        if action(ui, "New page", "An empty page; save it wherever you like", "Ctrl+N") {
            self.create_page(0, "");
        }
        ui.add_space(4.0);
        if action(ui, "New project…", "A site folder with an index.html from a template", "") {
            self.new_project = Some(NewProjectDialog::default());
        }
        ui.add_space(4.0);
        if action(ui, "Open page…", "Open an .html file", "Ctrl+O") {
            self.dialog_open_file();
        }
        ui.add_space(4.0);
        if action(ui, "Open folder…", "Open a site folder and browse its files", "Ctrl+Shift+O") {
            self.dialog_open_folder();
        }
    }

    fn welcome_recent(&mut self, ui: &mut Ui) {
        section(ui, "RECENT");
        if self.recent.is_empty() {
            ui.label(RichText::new("Pages and folders you open show up here.").weak());
            return;
        }
        let mut open: Option<PathBuf> = None;
        let mut remove: Option<String> = None;
        for r in self.recent.clone().iter().take(10) {
            let p = PathBuf::from(r);
            let exists = p.exists();
            let is_dir = p.is_dir();
            let name = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_else(|| r.clone());
            let parent = p.parent().map(|x| tilde(x)).unwrap_or_default();
            ui.horizontal(|ui| {
                let w = ui.available_width() - 28.0;
                let (rect, resp) = ui.allocate_exact_size(vec2(w, 36.0), if exists { Sense::click() } else { Sense::hover() });
                let v = ui.visuals();
                if resp.hovered() && exists {
                    ui.painter().rect_filled(rect, 5.0, v.widgets.hovered.weak_bg_fill);
                }
                let kind = if is_dir { "folder" } else { "page" };
                let col = if exists { v.strong_text_color() } else { v.weak_text_color() };
                let badge_col = if is_dir { Color32::from_rgb(230, 170, 60) } else { crate::ui_canvas::ACCENT };
                let b = egui::Rect::from_min_size(rect.left_top() + vec2(6.0, 8.0), vec2(20.0, 20.0));
                ui.painter().rect_filled(b, 4.0, if exists { badge_col } else { v.weak_text_color() });
                ui.painter().text(b.center(), egui::Align2::CENTER_CENTER, if is_dir { "D" } else { "<>" }, egui::FontId::proportional(10.0), Color32::WHITE);
                ui.painter().text(rect.left_top() + vec2(34.0, 3.0), egui::Align2::LEFT_TOP, &name, egui::FontId::proportional(14.0), col);
                let sub = if exists { format!("{kind} · {parent}") } else { format!("missing · {parent}") };
                ui.painter().text(rect.left_top() + vec2(34.0, 20.0), egui::Align2::LEFT_TOP, sub, egui::FontId::proportional(11.0), v.weak_text_color());
                if resp.on_hover_text(r).clicked() {
                    open = Some(p.clone());
                }
                if ui.small_button("×").on_hover_text("Remove from list").clicked() {
                    remove = Some(r.clone());
                }
            });
        }
        if let Some(r) = remove {
            self.recent.retain(|x| *x != r);
        }
        if let Some(p) = open {
            if p.is_dir() {
                self.open_folder(p);
            } else {
                self.open_page(&p);
            }
        }
    }

    fn welcome_gallery(&mut self, ui: &mut Ui, width: f32) {
        section(ui, "START FROM A TEMPLATE");
        let per_row = ((width + 16.0) / (THUMB.x + 16.0)).floor().max(1.0) as usize;
        let mut chosen = None;
        for row in (0..TEMPLATES.len()).collect::<Vec<_>>().chunks(per_row) {
            ui.horizontal(|ui| {
                for &i in row {
                    let t = &TEMPLATES[i];
                    let (rect, resp) = ui.allocate_exact_size(THUMB + vec2(0.0, 44.0), Sense::click());
                    let thumb = egui::Rect::from_min_size(rect.min, THUMB);
                    let painter = ui.painter_at(thumb);
                    painter.rect_filled(thumb, 6.0, Color32::WHITE);
                    if let Some(l) = self.thumbs.layouts.get(i).cloned() {
                        if l.page_bg != Color32::TRANSPARENT {
                            painter.rect_filled(thumb, 6.0, l.page_bg);
                        }
                        let images = &mut self.thumbs.images;
                        paint_layout(&painter, &l, thumb.min.to_vec2(), images, None);
                    }
                    let v = ui.visuals();
                    let stroke = if resp.hovered() { Stroke::new(2.0_f32, crate::ui_canvas::ACCENT) } else { Stroke::new(1.0_f32, v.widgets.noninteractive.bg_stroke.color) };
                    ui.painter().rect_stroke(thumb, 6.0, stroke, StrokeKind::Outside);
                    ui.painter().text(rect.left_top() + vec2(2.0, THUMB.y + 8.0), egui::Align2::LEFT_TOP, t.name, egui::FontId::proportional(14.0), v.strong_text_color());
                    let desc: String = t.description.chars().take(40).collect();
                    ui.painter().text(rect.left_top() + vec2(2.0, THUMB.y + 26.0), egui::Align2::LEFT_TOP, desc, egui::FontId::proportional(11.0), v.weak_text_color());
                    if resp.on_hover_text(format!("{}\nClick to start a new page from this template", t.description)).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        chosen = Some(i);
                    }
                    ui.add_space(16.0);
                }
            });
            ui.add_space(10.0);
        }
        if let Some(i) = chosen {
            self.create_page(i, "");
        }
    }

    fn welcome_settings(&mut self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Nietje").strong()).on_hover_text("An optional assistant with tips (a staple, not a paperclip)");
            for m in Mode::ALL {
                if ui.selectable_label(self.nietje.mode == m, m.label()).clicked() {
                    self.nietje.mode = m;
                }
            }
            ui.add_space(20.0);
            let mut mcp = self.mcp_enabled;
            if ui.checkbox(&mut mcp, "MCP server for AI assistants").on_hover_text("Lets Claude & co read and edit your open pages").changed() {
                let ctx = ui.ctx().clone();
                self.set_mcp_enabled(&ctx, mcp);
            }
            if ui.small_button("Setup…").clicked() {
                self.show_mcp = true;
            }
            ui.add_space(20.0);
            let mut ai = self.ai.settings.enabled;
            if ui.checkbox(&mut ai, "AI assistant").on_hover_text("A chat panel next to the canvas. Bring your own model: Claude, ChatGPT, Gemini, … or a local model (Ollama, LM Studio, llama.cpp)").changed() {
                self.ai.settings.enabled = ai;
                self.ai.open = ai;
                if ai {
                    self.ai.show_settings = true;
                }
            }
            if ui.small_button("AI settings…").clicked() {
                self.ai.show_settings = true;
            }
            ui.add_space(20.0);
            if ui.checkbox(&mut self.dark, "Dark theme").changed() {
                ui.ctx().set_theme(if self.dark { egui::Theme::Dark } else { egui::Theme::Light });
            }
        });
    }

    /// Creates `<location>/<name>/index.html` from a template and opens the folder.
    pub fn create_project(&mut self, location: &Path, name: &str, template: usize) -> Result<PathBuf, String> {
        let name = name.trim();
        if name.is_empty() || name.contains(['/', '\\']) {
            return Err("Give the project a name (no slashes)".into());
        }
        let dir = location.join(name);
        let index = dir.join("index.html");
        if index.exists() {
            return Err(format!("{} already exists", index.display()));
        }
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not create {}: {e}", dir.display()))?;
        let mut page = Page::from_html(TEMPLATES[template].html, None);
        page.save_as(index).map_err(|e| e.to_string())?;
        self.open_folder(dir.clone());
        Ok(dir)
    }
}

/// Shortens a path under the home directory to `~/…`.
pub fn tilde(p: &Path) -> String {
    let s = p.to_string_lossy().to_string();
    if let Some(home) = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE")) {
        let h = home.to_string_lossy().to_string();
        if !h.is_empty() && s.starts_with(&h) {
            return format!("~{}", &s[h.len()..]);
        }
    }
    s
}
