//! The bottom code editor: page HTML, selected element HTML and stylesheet sources.

use egui::{Key, RichText, Ui};
use webcraft_core::html::{self, WriteOptions};
use webcraft_core::page::SheetSource;

use crate::app::{CodeTab, WebCraftApp};
use crate::highlight::{highlight, Lang};

impl WebCraftApp {
    fn code_source(&mut self, tab: &CodeTab) -> String {
        match tab {
            CodeTab::PageHtml => self.ps_ref().page.to_html(),
            CodeTab::ElementHtml => match self.selected() {
                Some(id) => html::write_node(&self.ps_ref().page.doc, id, &WriteOptions::default()),
                None => "<!-- Select an element to edit its HTML -->".into(),
            },
            CodeTab::Sheet(src) => self.page().sheet_text(*src),
        }
    }

    fn apply_code(&mut self) {
        let text = self.code.text.clone();
        self.code.error = None;
        match self.code.tab.clone() {
            CodeTab::PageHtml => {
                let path = self.selected().map(|s| self.ps_ref().page.doc.path_of(s));
                self.page().checkpoint("Edit page HTML");
                self.page().replace_html(&text);
                let sel = path.and_then(|p| self.ps_ref().page.doc.node_at_path(&p)).filter(|n| self.ps_ref().page.doc.is_element(*n));
                self.ps().selected = sel;
            }
            CodeTab::ElementHtml => {
                let Some(id) = self.selected() else { return };
                if matches!(self.ps_ref().page.doc.tag(id), Some("html" | "head" | "body")) {
                    // Replace only the contents of structural elements.
                    let inner = extract_inner(&text);
                    self.page().checkpoint("Edit element HTML");
                    crate::app::set_inner_html(self.page(), id, &inner);
                    self.page().touch();
                } else {
                    if html::parse_fragment(&text).1.is_empty() {
                        self.code.error = Some("No element found in the code – use Delete to remove an element.".into());
                        return;
                    }
                    self.page().checkpoint("Edit element HTML");
                    let ids = self.page().replace_node_html(id, &text);
                    let first = ids.into_iter().find(|n| self.ps_ref().page.doc.is_element(*n));
                    self.ps().selected = first;
                }
            }
            CodeTab::Sheet(src) => {
                if !self.ps_ref().page.is_sheet_editable(src) {
                    self.code.error = Some("This stylesheet is read-only.".into());
                    return;
                }
                self.page().checkpoint("Edit stylesheet");
                self.page().set_sheet_text(src, &text);
            }
        }
        self.code.dirty = false;
        self.code.synced = None;
        self.set_status("Code applied");
    }

    pub fn code_ui(&mut self, ui: &mut Ui) {
        let sheets: Vec<(SheetSource, String)> = self.page().sheets().iter().map(|s| (s.source, s.name.clone())).collect();
        // Tabs.
        let mut new_tab = None;
        ui.horizontal(|ui| {
            let tabs: Vec<(CodeTab, String)> = [(CodeTab::PageHtml, "Page HTML".to_string()), (CodeTab::ElementHtml, "Selected element".to_string())]
                .into_iter()
                .chain(sheets.iter().map(|(s, n)| (CodeTab::Sheet(*s), n.clone())))
                .collect();
            for (t, name) in tabs {
                if ui.selectable_label(self.code.tab == t, name).clicked() && self.code.tab != t {
                    new_tab = Some(t);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("×").on_hover_text("Close code editor").clicked() {
                    self.show_code = false;
                }
                let apply = ui.add_enabled(self.code.dirty, egui::Button::new("Apply (Ctrl+Enter)"));
                if apply.clicked() {
                    self.apply_code();
                }
                if ui.add_enabled(self.code.dirty, egui::Button::new("Revert")).clicked() {
                    self.code.dirty = false;
                    self.code.synced = None;
                }
                if self.code.dirty {
                    ui.label(RichText::new("modified").color(egui::Color32::from_rgb(230, 160, 40)));
                }
            });
        });
        if let Some(t) = new_tab {
            if self.code.dirty {
                self.set_status("Unapplied code changes were discarded");
            }
            self.code.tab = t;
            self.code.dirty = false;
            self.code.synced = None;
        }
        // Validate sheet tab.
        if let CodeTab::Sheet(src) = self.code.tab {
            if !sheets.iter().any(|(s, _)| *s == src) {
                self.code.tab = CodeTab::PageHtml;
                self.code.synced = None;
            }
        }
        // Sync from the document.
        let key = (self.ps_ref().page.revision(), if self.code.tab == CodeTab::ElementHtml { self.selected() } else { None }, self.code.tab.clone());
        if !self.code.dirty && self.code.synced.as_ref() != Some(&key) {
            let tab = self.code.tab.clone();
            self.code.text = self.code_source(&tab);
            self.code.synced = Some(key);
        }
        if let Some(e) = &self.code.error {
            ui.colored_label(egui::Color32::LIGHT_RED, e);
        }
        let read_only = match self.code.tab {
            CodeTab::Sheet(src) => !self.ps_ref().page.is_sheet_editable(src),
            _ => false,
        };
        if read_only {
            ui.label(RichText::new("Read-only: this stylesheet comes from a framework (CDN link or generated from Tailwind classes).").weak().small());
        }
        let lang = if matches!(self.code.tab, CodeTab::Sheet(_)) { Lang::Css } else { Lang::Html };
        let dark = ui.visuals().dark_mode;
        let mut layouter = |ui: &Ui, text: &str, wrap: f32| {
            // Highlighting very large framework sheets every frame is too slow.
            if text.len() > 60_000 {
                let font = egui::FontId::monospace(13.0);
                let color = ui.visuals().text_color();
                let mut job = egui::text::LayoutJob::simple(text.to_string(), font, color, wrap);
                job.wrap.max_width = wrap;
                return ui.fonts(|f| f.layout_job(job));
            }
            let mut job = highlight(text, lang, dark, 13.0);
            job.wrap.max_width = wrap;
            ui.fonts(|f| f.layout_job(job))
        };
        let mut apply = false;
        egui::ScrollArea::both().id_salt("code_scroll").auto_shrink([false, false]).show(ui, |ui| {
            if read_only {
                let mut text = self.code.text.as_str();
                ui.add(egui::TextEdit::multiline(&mut text).code_editor().desired_width(f32::INFINITY).desired_rows(12).layouter(&mut layouter));
                return;
            }
            let resp = ui.add(
                egui::TextEdit::multiline(&mut self.code.text)
                    .code_editor()
                    .desired_width(f32::INFINITY)
                    .desired_rows(12)
                    .lock_focus(true)
                    .layouter(&mut layouter),
            );
            if resp.changed() {
                self.code.dirty = true;
            }
            if resp.has_focus() && ui.input(|i| i.modifiers.command && i.key_pressed(Key::Enter)) {
                apply = true;
            }
        });
        if apply && self.code.dirty {
            self.apply_code();
        }
    }
}

/// For `<body>…</body>` style input returns the inner part, otherwise the text itself.
fn extract_inner(text: &str) -> String {
    let t = text.trim();
    if t.starts_with('<') {
        if let (Some(open_end), Some(close)) = (t.find('>'), t.rfind("</")) {
            if close > open_end {
                return t[open_end + 1..close].to_string();
            }
        }
    }
    t.to_string()
}
