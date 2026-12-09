//! Library (building blocks) and project (site folder) panels.

use egui::{vec2, Color32, RichText, Sense, Ui};
use webcraft_core::library::{BLOCKS, CATEGORIES};
use webcraft_core::page::SheetSource;

use crate::app::{CodeTab, DragPayload, InsertMode, WebCraftApp};

impl WebCraftApp {
    pub fn library_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("🔍");
            ui.add(egui::TextEdit::singleline(&mut self.library_filter).hint_text("Filter blocks").desired_width(f32::INFINITY));
        });
        ui.horizontal(|ui| {
            ui.label("Insert");
            egui::ComboBox::from_id_salt("insert_mode")
                .selected_text(match self.insert_mode {
                    InsertMode::Smart => "smart",
                    InsertMode::After => "after selection",
                    InsertMode::Before => "before selection",
                    InsertMode::Inside => "inside selection",
                })
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.insert_mode, InsertMode::Smart, "smart (inside containers, else after)");
                    ui.selectable_value(&mut self.insert_mode, InsertMode::After, "after selection");
                    ui.selectable_value(&mut self.insert_mode, InsertMode::Before, "before selection");
                    ui.selectable_value(&mut self.insert_mode, InsertMode::Inside, "inside selection");
                });
        });
        ui.label(RichText::new("Click to insert, or drag onto the page / tree.").small().weak());
        ui.separator();
        let filter = self.library_filter.to_lowercase();
        let mut insert = None;
        let mut insert_mine = None;
        let mut delete_mine = None;
        let mut insert_comp = None;
        let mut manage_comps = false;
        self.refresh_components(false);
        let comps: Vec<(usize, String, String)> = self
            .components
            .list
            .iter()
            .enumerate()
            .filter(|(_, c)| filter.is_empty() || c.name.to_lowercase().contains(&filter))
            .map(|(i, c)| (i, c.name.clone(), c.html.clone()))
            .collect();
        egui::ScrollArea::vertical().id_salt("library").auto_shrink([false, false]).show(ui, |ui| {
            let mine: Vec<(usize, String, String)> = self
                .tools
                .my_blocks
                .iter()
                .enumerate()
                .filter(|(_, b)| filter.is_empty() || b.name.to_lowercase().contains(&filter))
                .map(|(i, b)| (i, b.name.clone(), b.html.clone()))
                .collect();
            if !comps.is_empty() {
                egui::CollapsingHeader::new(RichText::new("Components").strong().color(crate::components_ui::COMPONENT_COLOR)).default_open(true).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, name, html) in comps {
                            let resp = ui.add(egui::Button::new(format!("♦ {name}")).sense(Sense::click_and_drag())).on_hover_ui(|ui| {
                                ui.label(RichText::new(html.chars().take(400).collect::<String>()).monospace().small());
                            });
                            if resp.clicked() {
                                insert_comp = Some(name.clone());
                            }
                            if resp.drag_started() {
                                egui::DragAndDrop::set_payload(ui.ctx(), DragPayload::Component(i));
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Manage components…").clicked() {
                                    manage_comps = true;
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                });
            }
            if !mine.is_empty() {
                egui::CollapsingHeader::new(RichText::new("My blocks").strong()).default_open(true).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, name, html) in mine {
                            let resp = ui.add(egui::Button::new(&name).sense(Sense::click_and_drag())).on_hover_ui(|ui| {
                                ui.label(RichText::new(html.chars().take(400).collect::<String>()).monospace().small());
                            });
                            if resp.clicked() {
                                insert_mine = Some(i);
                            }
                            if resp.drag_started() {
                                egui::DragAndDrop::set_payload(ui.ctx(), DragPayload::MyBlock(i));
                            }
                            resp.context_menu(|ui| {
                                if ui.button("Delete block").clicked() {
                                    delete_mine = Some(i);
                                    ui.close_menu();
                                }
                            });
                        }
                    });
                });
            }
            for cat in CATEGORIES {
                let blocks: Vec<(usize, &webcraft_core::library::Block)> = BLOCKS
                    .iter()
                    .enumerate()
                    .filter(|(_, b)| b.category == *cat && (filter.is_empty() || b.name.to_lowercase().contains(&filter)))
                    .collect();
                if blocks.is_empty() {
                    continue;
                }
                egui::CollapsingHeader::new(RichText::new(*cat).strong()).default_open(true).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for (i, b) in blocks {
                            let text = egui::WidgetText::from(b.name);
                            let galley = text.into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
                            let size = vec2(galley.size().x + 16.0, 26.0);
                            let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
                            let v = ui.style().interact(&resp);
                            ui.painter().rect(rect, 4.0, v.bg_fill, v.bg_stroke, egui::StrokeKind::Inside);
                            ui.painter().galley(rect.center() - galley.size() / 2.0, galley, v.text_color());
                            let resp = resp.on_hover_ui(|ui| {
                                ui.label(RichText::new(b.html).monospace().small());
                            });
                            if resp.clicked() {
                                insert = Some(i);
                            }
                            if resp.drag_started() {
                                egui::DragAndDrop::set_payload(ui.ctx(), DragPayload::Block(i));
                            }
                        }
                    });
                });
            }
        });
        if let Some(i) = insert {
            self.insert_block(i, None, None);
        }
        if let Some(i) = insert_mine {
            self.insert_my_block(i, None, None);
        }
        if let Some(i) = delete_mine {
            self.delete_my_block(i);
        }
        if let Some(n) = insert_comp {
            self.insert_component(&n, None, None);
        }
        if manage_comps {
            self.open_components_window();
        }
    }

    pub fn project_ui(&mut self, ui: &mut Ui) {
        let Some(root) = self.project_root.clone() else {
            ui.label("Open a site folder to browse its pages, stylesheets and images.");
            if ui.button("Open folder…").clicked() {
                self.dialog_open_folder();
            }
            let folders: Vec<String> = self.recent.iter().filter(|r| std::path::Path::new(r).is_dir()).cloned().collect();
            if !folders.is_empty() {
                ui.separator();
                ui.label(RichText::new("Recent folders").strong());
                for f in folders {
                    if ui.link(&f).clicked() {
                        self.open_folder(f.into());
                    }
                }
            }
            return;
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(root.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default()).strong());
            if ui.small_button("Refresh").on_hover_text("Refresh").clicked() {
                self.refresh_project();
            }
            if ui.small_button("+ Page").clicked() {
                self.open_new_page_dialog(None);
            }
            if ui.small_button("Close").clicked() {
                self.project_root = None;
                self.project_files.clear();
            }
        });
        ui.label(RichText::new("Click a page to open it. Double-click an image to use it for the selected <img>.").small().weak());
        ui.separator();
        let files = self.project_files.clone();
        let mut open = None;
        let mut use_image = None;
        let mut open_css = None;
        egui::ScrollArea::vertical().id_salt("project").auto_shrink([false, false]).show(ui, |ui| {
            for f in &files {
                let rel = f.strip_prefix(&root).unwrap_or(f).to_string_lossy().replace('\\', "/");
                let ext = f.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
                let color = match ext.as_str() {
                    "html" | "htm" | "css" | "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg" | "ico" => None,
                    _ => Some(ui.visuals().weak_text_color()),
                };
                let mut text = RichText::new(rel.clone());
                if let Some(c) = color {
                    text = text.color(c);
                }
                let is_open = self.pages.iter().any(|p| p.page.path.as_deref() == Some(f.as_path()));
                if is_open {
                    text = text.strong();
                }
                let resp = ui.add(egui::Label::new(text).sense(Sense::click()).truncate());
                if resp.clicked() && matches!(ext.as_str(), "html" | "htm") {
                    open = Some(f.clone());
                }
                if resp.clicked() && ext == "css" {
                    open_css = Some(f.clone());
                }
                if resp.double_clicked() && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp" | "svg") {
                    use_image = Some(f.clone());
                }
                if resp.hovered() && matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp" | "bmp") {
                    let src = f.to_string_lossy().to_string();
                    resp.on_hover_ui(|ui| {
                        if let Some((tex, size)) = self.images.texture(ui.ctx(), &src) {
                            let scale = (200.0 / size.x).min(150.0 / size.y).min(1.0);
                            ui.image(egui::load::SizedTexture::new(tex, size * scale));
                            ui.label(RichText::new(format!("{}×{}", size.x, size.y)).small());
                        }
                    });
                }
            }
        });
        if let Some(p) = open {
            self.open_page(&p);
        }
        if let Some(p) = open_css {
            let idx = self.ps_ref().page.externals.iter().position(|e| e.path == p || e.path.canonicalize().ok() == p.canonicalize().ok());
            match idx {
                Some(i) => {
                    self.show_code = true;
                    self.code.tab = CodeTab::Sheet(SheetSource::External(i));
                    self.code.dirty = false;
                    self.code.synced = None;
                }
                None => self.set_status("This stylesheet is not linked from the current page"),
            }
        }
        if let Some(img) = use_image {
            let sel = self.selected();
            let is_img = sel.and_then(|s| self.ps_ref().page.doc.tag(s)) == Some("img");
            if let (Some(s), true) = (sel, is_img) {
                let rel = self.relative_to_page(&img);
                self.page().checkpoint("Set image");
                if let Some(el) = self.page().doc.element_mut(s) {
                    el.set_attr("src", &rel);
                    el.remove_attr("width");
                    el.remove_attr("height");
                }
                self.page().touch();
            } else {
                self.set_status("Select an <img> element first");
            }
        }
        let _ = Color32::WHITE;
    }

    /// Path of `file` relative to the active page (with forward slashes).
    pub fn relative_to_page(&self, file: &std::path::Path) -> String {
        let base = self.ps_ref().page.base_dir().or_else(|| self.project_root.clone());
        match base {
            Some(b) => relative_path(&b, file),
            None => file.to_string_lossy().replace('\\', "/"),
        }
    }
}

pub fn relative_path(base: &std::path::Path, file: &std::path::Path) -> String {
    let base = base.canonicalize().unwrap_or_else(|_| base.to_path_buf());
    let file = file.canonicalize().unwrap_or_else(|_| file.to_path_buf());
    let b: Vec<_> = base.components().collect();
    let f: Vec<_> = file.components().collect();
    let common = b.iter().zip(&f).take_while(|(x, y)| x == y).count();
    let mut parts: Vec<String> = Vec::new();
    for _ in common..b.len() {
        parts.push("..".into());
    }
    for c in &f[common..] {
        parts.push(c.as_os_str().to_string_lossy().to_string());
    }
    parts.join("/")
}
