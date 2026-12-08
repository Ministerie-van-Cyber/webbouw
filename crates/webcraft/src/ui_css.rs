//! The "CSS rules" panel: browse and edit every rule of every stylesheet of the page.

use egui::{RichText, Ui};
use webcraft_core::css::{self, RuleRef};
use webcraft_core::page::SheetSource;

use crate::app::{CodeTab, NewRuleDialog, StyleTarget, WebCraftApp};

enum CssEdit {
    Selector(SheetSource, RuleRef, String),
    Decl(SheetSource, RuleRef, String, String),
    Rename(SheetSource, RuleRef, String, String),
    Delete(SheetSource, RuleRef),
    Target(SheetSource, RuleRef),
}

impl WebCraftApp {
    pub fn css_ui(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.label("🔍");
            ui.add(egui::TextEdit::singleline(&mut self.css_filter).hint_text("Filter by selector or property").desired_width(f32::INFINITY));
        });
        ui.horizontal(|ui| {
            if ui.button("+ Rule").clicked() {
                let sheets = self.page().sheets().len();
                self.new_rule = Some(NewRuleDialog { selector: ".new-class".into(), media: String::new(), use_media: false, sheet: sheets.saturating_sub(1) });
            }
            if ui.button("+ <style>").on_hover_text("Add a style element to the head").clicked() {
                self.page().checkpoint("Add style element");
                let head = self.ps_ref().page.doc.head();
                if let Some(h) = head {
                    let st = self.page().doc.create_element("style");
                    self.page().doc.append(h, st);
                    self.page().touch();
                }
            }
            if ui.button("+ CSS file…").on_hover_text("Create a stylesheet file and link it").clicked() {
                self.new_css_file();
            }
            ui.menu_button("+ Framework", |ui| {
                for fw in [webcraft_core::frameworks::Framework::Bootstrap, webcraft_core::frameworks::Framework::Tailwind] {
                    let linked = webcraft_core::frameworks::uses(&self.ps_ref().page.doc, fw);
                    if ui.add_enabled(!linked, egui::Button::new(if linked { format!("{} (linked)", fw.name()) } else { format!("Add {}", fw.name()) })).clicked() {
                        self.add_framework(fw);
                        ui.close_menu();
                    }
                }
            });
        });
        ui.separator();
        let filter = self.css_filter.to_lowercase();
        let sheets: Vec<_> = self.page().sheets().to_vec();
        let mut edits = Vec::new();
        let selected = self.selected();
        let matching: Vec<(SheetSource, RuleRef)> = {
            let m = self.matched_rules();
            m.iter().filter_map(|mr| sheets.get(mr.sheet).map(|s| (s.source, mr.rule))).collect()
        };
        if sheets.is_empty() {
            ui.label(RichText::new("This page has no stylesheets yet. Add a rule to create one.").weak());
        }
        for info in &sheets {
            let (local, editable) = match info.source {
                SheetSource::External(i) => {
                    let l = self.ps_ref().page.externals.get(i).map_or(false, |e| e.local);
                    (l, l)
                }
                SheetSource::StyleElement(_) => (true, true),
                SheetSource::Generated => (false, false),
            };
            let rules = info.sheet.rules();
            let note = match info.source {
                SheetSource::Generated => " – generated from classes, read-only",
                _ if !local => " – remote, read-only",
                _ => "",
            };
            let title = format!("{}  ({} rules){note}", info.name, rules.len());
            egui::CollapsingHeader::new(RichText::new(title).strong()).id_salt(("sheet", format!("{:?}", info.source))).default_open(editable).show(ui, |ui| {
                ui.horizontal(|ui| {
                    if ui.small_button(if editable { "Edit source" } else { "View source" }).clicked() {
                        self.show_code = true;
                        self.code.tab = CodeTab::Sheet(info.source);
                        self.code.dirty = false;
                        self.code.synced = None;
                    }
                });
                for (rref, media, rule) in rules {
                    let text_match = filter.is_empty()
                        || rule.selector.to_lowercase().contains(&filter)
                        || rule.declarations.iter().any(|d| d.property.contains(&filter) || d.value.to_lowercase().contains(&filter));
                    if !text_match {
                        continue;
                    }
                    let is_match = matching.contains(&(info.source, rref));
                    let mut header = RichText::new(&rule.selector).monospace();
                    if is_match {
                        header = header.color(crate::ui_canvas::ACCENT).strong();
                    }
                    let header_text = match media {
                        Some(q) => RichText::new(format!("@media {q}  ›  {}", rule.selector)).monospace(),
                        None => header,
                    };
                    egui::CollapsingHeader::new(header_text)
                        .id_salt(("rule", format!("{:?}", info.source), rref.item, rref.sub))
                        .default_open(false)
                        .show(ui, |ui| {
                            ui.add_enabled_ui(editable, |ui| {
                                ui.horizontal(|ui| {
                                    let mut sel = rule.selector.clone();
                                    if ui.add(egui::TextEdit::singleline(&mut sel).desired_width(ui.available_width() - 60.0).font(egui::TextStyle::Monospace)).changed() {
                                        edits.push(CssEdit::Selector(info.source, rref, sel));
                                    }
                                    if ui.small_button("Delete").on_hover_text("Delete rule").clicked() {
                                        edits.push(CssEdit::Delete(info.source, rref));
                                    }
                                });
                                egui::Grid::new(("decls", format!("{:?}", info.source), rref.item, rref.sub)).num_columns(3).spacing([4.0, 2.0]).show(ui, |ui| {
                                    for d in &rule.declarations {
                                        let mut p = d.property.clone();
                                        if ui.add(egui::TextEdit::singleline(&mut p).desired_width(110.0).font(egui::TextStyle::Monospace)).lost_focus() && p != d.property {
                                            edits.push(CssEdit::Rename(info.source, rref, d.property.clone(), p));
                                        }
                                        let mut v = if d.important { format!("{} !important", d.value) } else { d.value.clone() };
                                        if ui.add(egui::TextEdit::singleline(&mut v).desired_width(150.0).font(egui::TextStyle::Monospace)).changed() && !v.trim().is_empty() {
                                            edits.push(CssEdit::Decl(info.source, rref, d.property.clone(), v));
                                        }
                                        if ui.small_button("×").clicked() {
                                            edits.push(CssEdit::Decl(info.source, rref, d.property.clone(), String::new()));
                                        }
                                        ui.end_row();
                                    }
                                });
                                ui.horizontal(|ui| {
                                    if ui.small_button("+ property").clicked() {
                                        edits.push(CssEdit::Decl(info.source, rref, "color".into(), "inherit".into()));
                                    }
                                    if is_match && selected.is_some() && ui.small_button("Edit in Style tab").clicked() {
                                        edits.push(CssEdit::Target(info.source, rref));
                                    }
                                });
                            });
                        });
                }
            });
        }
        for e in edits {
            match e {
                CssEdit::Selector(src, r, sel) => {
                    self.page().checkpoint_coalesce(&format!("sel:{src:?}:{r:?}"), "Edit selector");
                    self.page().edit_sheet(src, |s| {
                        if let Some(rule) = s.rule_mut(r) {
                            rule.selector = sel;
                        }
                    });
                }
                CssEdit::Decl(src, r, p, v) => {
                    self.page().checkpoint_coalesce(&format!("decl:{src:?}:{r:?}:{p}"), &format!("Set {p}"));
                    self.page().edit_sheet(src, |s| {
                        if let Some(rule) = s.rule_mut(r) {
                            rule.set(&p, &v);
                        }
                    });
                }
                CssEdit::Rename(src, r, old, new) => {
                    self.page().checkpoint("Rename property");
                    self.page().edit_sheet(src, |s| {
                        if let Some(rule) = s.rule_mut(r) {
                            if let Some(d) = rule.declarations.iter_mut().find(|d| d.property == old) {
                                d.property = new.trim().to_ascii_lowercase();
                            }
                            rule.declarations.retain(|d| !d.property.is_empty());
                        }
                    });
                }
                CssEdit::Delete(src, r) => {
                    self.page().checkpoint("Delete rule");
                    self.page().edit_sheet(src, |s| s.remove_rule(r));
                    self.style_target = StyleTarget::Inline;
                }
                CssEdit::Target(src, r) => {
                    self.style_target = StyleTarget::Rule(src, r);
                    self.right_tab = crate::app::RightTab::Style;
                }
            }
        }
        let _ = css::Rule::default();
    }

    fn new_css_file(&mut self) {
        let Some(base) = self.ps_ref().page.base_dir() else {
            self.set_status("Save the page first so the stylesheet can be created next to it");
            return;
        };
        let Some(path) = rfd::FileDialog::new().add_filter("CSS", &["css"]).set_directory(&base).set_file_name("style.css").save_file() else { return };
        if !path.exists() {
            if let Err(e) = std::fs::write(&path, "/* WebCraft stylesheet */\n") {
                self.set_status(format!("Could not create file: {e}"));
                return;
            }
        }
        let href = crate::ui_side::relative_path(&base, &path);
        self.page().checkpoint("Link stylesheet");
        let head = self.ps_ref().page.doc.head();
        if let Some(h) = head {
            let link = self.page().doc.create_element("link");
            if let Some(el) = self.page().doc.element_mut(link) {
                el.set_attr("rel", "stylesheet");
                el.set_attr("href", &href);
            }
            self.page().doc.append(h, link);
        }
        self.page().load_externals();
        self.page().touch();
        self.refresh_project();
        self.set_status(format!("Linked {href}"));
    }
}
