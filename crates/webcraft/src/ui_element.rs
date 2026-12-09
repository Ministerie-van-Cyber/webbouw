//! The "Element" inspector: tag, id, classes, attributes and content.

use std::collections::BTreeSet;

use egui::{RichText, Ui};
use webcraft_core::dom::NodeId;
use webcraft_core::html;

use crate::app::{set_inner_html, WebCraftApp};
use crate::ui_tree::ElementCommand;

impl WebCraftApp {
    fn set_attr(&mut self, id: NodeId, name: &str, value: Option<&str>) {
        self.page().checkpoint_coalesce(&format!("attr:{}:{name}", id.0), &format!("Edit {name}"));
        if let Some(el) = self.page().doc.element_mut(id) {
            match value {
                Some(v) => el.set_attr(name, v),
                None => el.remove_attr(name),
            }
        }
        self.page().touch();
    }

    /// All class names used in the page's stylesheets (for suggestions).
    pub fn known_classes(&mut self) -> Vec<String> {
        let mut set = BTreeSet::new();
        for s in self.page().sheets() {
            if s.source == webcraft_core::page::SheetSource::Generated {
                continue;
            }
            for (_, _, r) in s.sheet.rules() {
                for part in r.selector.split(|c: char| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '.')) {
                    for (i, cls) in part.split('.').enumerate() {
                        if i > 0 && !cls.is_empty() {
                            set.insert(cls.to_string());
                        }
                    }
                }
            }
        }
        set.into_iter().collect()
    }

    pub fn element_ui(&mut self, ui: &mut Ui) {
        let Some(id) = self.selected() else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Select an element on the page or in the tree.").weak());
            });
            return;
        };
        let Some(el) = self.ps_ref().page.doc.element(id).cloned() else { return };
        let structural = matches!(el.tag.as_str(), "html" | "head" | "body");

        // Header.
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("<{}>", el.tag)).heading().monospace());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !structural {
                    if ui.small_button("Delete").on_hover_text("Delete (Del)").clicked() {
                        self.apply_command(ElementCommand::Delete, id);
                    }
                    if ui.small_button("Duplicate").on_hover_text("Duplicate (Ctrl+D)").clicked() {
                        self.apply_command(ElementCommand::Duplicate, id);
                    }
                    if ui.small_button("↓").on_hover_text("Move down (Alt+↓)").clicked() {
                        self.apply_command(ElementCommand::MoveDown, id);
                    }
                    if ui.small_button("↑").on_hover_text("Move up (Alt+↑)").clicked() {
                        self.apply_command(ElementCommand::MoveUp, id);
                    }
                }
                if ui.small_button("Parent").on_hover_text("Select parent (Esc)").clicked() {
                    self.apply_command(ElementCommand::SelectParent, id);
                }
            });
        });
        ui.separator();
        self.component_bar(ui, id);
        self.buttons88_bar(ui, id);
        self.text_effects_section(ui, id);

        egui::Grid::new("el_basics").num_columns(2).spacing([8.0, 6.0]).show(ui, |ui| {
            ui.label("Tag");
            let mut tag = el.tag.clone();
            ui.add_enabled_ui(!structural, |ui| {
                let r = ui.add(egui::TextEdit::singleline(&mut tag).desired_width(120.0));
                if r.lost_focus() && tag.trim() != el.tag && !tag.trim().is_empty() && tag.trim().chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
                    self.page().checkpoint("Change tag");
                    if let Some(e) = self.page().doc.element_mut(id) {
                        e.tag = tag.trim().to_ascii_lowercase();
                    }
                    self.page().touch();
                }
            });
            ui.end_row();

            ui.label("ID");
            let mut idv = el.attr("id").unwrap_or("").to_string();
            if ui.add(egui::TextEdit::singleline(&mut idv).desired_width(f32::INFINITY)).changed() {
                let v = idv.trim().replace(' ', "-");
                self.set_attr(id, "id", if v.is_empty() { None } else { Some(&v) });
            }
            ui.end_row();
        });

        // Classes.
        ui.add_space(6.0);
        ui.label(RichText::new("Classes").strong());
        ui.horizontal_wrapped(|ui| {
            let mut remove = None;
            // One widget per class so long (Tailwind/Bootstrap) class lists wrap.
            let fill = ui.visuals().selection.bg_fill.gamma_multiply(0.5);
            for c in el.classes() {
                let chip = egui::Button::new(RichText::new(format!(".{c}  ×")).monospace()).fill(fill).corner_radius(8.0);
                if ui.add(chip).on_hover_text(format!("Remove class {c}")).clicked() {
                    remove = Some(c.to_string());
                }
            }
            if let Some(c) = remove {
                self.page().checkpoint("Remove class");
                if let Some(e) = self.page().doc.element_mut(id) {
                    e.remove_class(&c);
                }
                self.page().touch();
            }
        });
        let known = self.known_classes();
        ui.horizontal(|ui| {
            let r = ui.add(egui::TextEdit::singleline(&mut self.new_class).hint_text("add class").desired_width(140.0));
            let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.button("+").clicked() || enter) && !self.new_class.trim().is_empty() {
                let classes: Vec<String> = self.new_class.split_whitespace().map(|s| s.trim_start_matches('.').to_string()).collect();
                self.page().checkpoint("Add class");
                if let Some(e) = self.page().doc.element_mut(id) {
                    for c in classes {
                        e.add_class(&c);
                    }
                }
                self.page().touch();
                self.new_class.clear();
            }
            let unused: Vec<String> = known.iter().filter(|k| !el.has_class(k)).cloned().collect();
            if !unused.is_empty() {
                ui.menu_button("▼", |ui| {
                    ui.set_max_height(300.0);
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        for k in unused {
                            if ui.button(format!(".{k}")).clicked() {
                                self.page().checkpoint("Add class");
                                if let Some(e) = self.page().doc.element_mut(id) {
                                    e.add_class(&k);
                                }
                                self.page().touch();
                                ui.close_menu();
                            }
                        }
                    });
                })
                .response
                .on_hover_text("Classes defined in the stylesheets");
            }
        });
        // Autocomplete: Tailwind utilities (when the page uses Tailwind) and classes from the stylesheets.
        let word = if self.new_class.ends_with(char::is_whitespace) { "" } else { self.new_class.split_whitespace().last().unwrap_or("") };
        let word = word.trim_start_matches('.').to_string();
        if !word.is_empty() {
            let mut hints: Vec<String> = Vec::new();
            if webcraft_core::tailwind::uses_tailwind(&self.ps_ref().page.doc) {
                hints.extend(webcraft_core::tailwind::suggestions(&word, 14));
            }
            for k in known.iter().filter(|k| k.starts_with(word.as_str()) && **k != word) {
                if hints.len() >= 20 {
                    break;
                }
                if !hints.contains(k) {
                    hints.push(k.clone());
                }
            }
            hints.retain(|h| !el.has_class(h));
            if !hints.is_empty() {
                let mut pick = None;
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = egui::vec2(3.0, 3.0);
                    for h in &hints {
                        if ui.add(egui::Button::new(RichText::new(h).monospace().small())).clicked() {
                            pick = Some(h.clone());
                        }
                    }
                });
                if let Some(h) = pick {
                    let mut words: Vec<String> = self.new_class.split_whitespace().map(str::to_string).collect();
                    words.pop();
                    words.push(h);
                    let classes = words;
                    self.page().checkpoint("Add class");
                    if let Some(e) = self.page().doc.element_mut(id) {
                        for c in classes {
                            e.add_class(c.trim_start_matches('.'));
                        }
                    }
                    self.page().touch();
                    self.new_class.clear();
                }
            }
        }

        self.framework_controls(ui, id);

        // Element specific helpers.
        match el.tag.as_str() {
            "img" => {
                ui.add_space(6.0);
                ui.label(RichText::new("Image").strong());
                ui.horizontal(|ui| {
                    let mut src = el.attr("src").unwrap_or("").to_string();
                    if ui.add(egui::TextEdit::singleline(&mut src).hint_text("src").desired_width(ui.available_width() - 70.0)).changed() {
                        self.set_attr(id, "src", Some(&src));
                    }
                    if ui.button("Browse…").clicked() {
                        let mut d = rfd::FileDialog::new().add_filter("Images", &["png", "jpg", "jpeg", "gif", "webp", "svg", "bmp"]);
                        if let Some(b) = self.ps_ref().page.base_dir().or_else(|| self.project_root.clone()) {
                            d = d.set_directory(b);
                        }
                        if let Some(p) = d.pick_file() {
                            let rel = self.relative_to_page(&p);
                            self.page().checkpoint("Set image");
                            if let Some(e) = self.page().doc.element_mut(id) {
                                e.set_attr("src", &rel);
                                e.remove_attr("width");
                                e.remove_attr("height");
                            }
                            self.page().touch();
                        }
                    }
                });
                let mut alt = el.attr("alt").unwrap_or("").to_string();
                ui.horizontal(|ui| {
                    ui.label("Alt text");
                    if ui.text_edit_singleline(&mut alt).changed() {
                        self.set_attr(id, "alt", Some(&alt));
                    }
                });
            }
            "a" => {
                ui.add_space(6.0);
                ui.label(RichText::new("Link").strong());
                let mut href = el.attr("href").unwrap_or("").to_string();
                ui.horizontal(|ui| {
                    ui.label("URL");
                    if ui.add(egui::TextEdit::singleline(&mut href).desired_width(f32::INFINITY)).changed() {
                        self.set_attr(id, "href", Some(&href));
                    }
                });
                let mut blank = el.attr("target") == Some("_blank");
                if ui.checkbox(&mut blank, "Open in new tab").changed() {
                    self.set_attr(id, "target", if blank { Some("_blank") } else { None });
                    if blank {
                        self.set_attr(id, "rel", Some("noopener"));
                    }
                }
                let pages: Vec<String> = self
                    .project_files
                    .iter()
                    .filter(|f| f.extension().map_or(false, |e| e == "html" || e == "htm"))
                    .map(|f| self.relative_to_page(f))
                    .collect();
                if !pages.is_empty() {
                    ui.menu_button("Link to page ▼", |ui| {
                        for p in pages {
                            if ui.button(&p).clicked() {
                                self.set_attr(id, "href", Some(&p));
                                ui.close_menu();
                            }
                        }
                    });
                }
            }
            _ => {}
        }

        // Content.
        let doc = &self.ps_ref().page.doc;
        if !structural && doc.has_only_inline_content(id) && !webcraft_core::dom::is_void(&el.tag) && !matches!(el.tag.as_str(), "style" | "script") {
            ui.add_space(6.0);
            ui.label(RichText::new("Content").strong()).on_hover_text("Inner HTML – inline tags like <b> and <a> are allowed");
            let mut inner = html::write_inner(doc, id);
            let r = ui.add(egui::TextEdit::multiline(&mut inner).desired_rows(3).desired_width(f32::INFINITY));
            if r.changed() {
                self.page().checkpoint_coalesce(&format!("content:{}", id.0), "Edit text");
                set_inner_html(self.page(), id, &inner);
                self.page().touch();
            }
        } else if matches!(el.tag.as_str(), "style" | "script") {
            ui.add_space(6.0);
            ui.label(RichText::new("Edit this element's code in the code editor (</> Code).").weak());
        }

        // Attributes.
        ui.add_space(8.0);
        ui.label(RichText::new("Attributes").strong());
        let mut edits: Vec<(String, Option<String>)> = Vec::new();
        egui::Grid::new("attrs").num_columns(3).striped(true).spacing([6.0, 4.0]).show(ui, |ui| {
            for (k, v) in &el.attrs {
                if k == "class" || k == "id" {
                    continue;
                }
                ui.label(RichText::new(k).monospace());
                let mut val = v.clone();
                if ui.add(egui::TextEdit::singleline(&mut val).desired_width(170.0)).changed() {
                    edits.push((k.clone(), Some(val)));
                }
                if ui.small_button("×").clicked() {
                    edits.push((k.clone(), None));
                }
                ui.end_row();
            }
            ui.add(egui::TextEdit::singleline(&mut self.new_attr.0).hint_text("name").desired_width(80.0));
            ui.add(egui::TextEdit::singleline(&mut self.new_attr.1).hint_text("value").desired_width(170.0));
            if ui.small_button("+").clicked() && !self.new_attr.0.trim().is_empty() {
                let name = self.new_attr.0.trim().to_ascii_lowercase();
                edits.push((name, Some(self.new_attr.1.clone())));
                self.new_attr = (String::new(), String::new());
            }
            ui.end_row();
        });
        for (k, v) in edits {
            self.set_attr(id, &k, v.as_deref());
        }

        // Size info from layout.
        if let Some((_, layout)) = &self.ps_ref().layout {
            if let Some(b) = layout.box_of(id) {
                ui.add_space(8.0);
                ui.label(
                    RichText::new(format!(
                        "Rendered size: {:.0} × {:.0} px",
                        b.rect.width() / self.zoom,
                        b.rect.height() / self.zoom
                    ))
                    .small()
                    .weak(),
                );
            }
        }
    }
}
