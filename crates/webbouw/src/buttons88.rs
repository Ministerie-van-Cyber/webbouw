//! Style presets menu and the 88×31 button placer.

use egui::{Color32, RichText, Ui, Vec2};
use webbouw_core::dom::NodeId;
use webbouw_core::page::SheetSource;
use webbouw_core::presets::{self, Button88, ButtonLayout, ButtonSet, Crt, Preset, TextStyle};

use crate::app::WebbouwApp;

const BTN_SIZE: Vec2 = Vec2::new(88.0, 31.0);

#[derive(Default)]
pub struct Buttons88State {
    pub open: bool,
    pub set: ButtonSet,
    /// The button container being edited; `None` inserts a new one.
    pub editing: Option<NodeId>,
}

/// Rough colours of the text-button styles for the dialog preview (fill, text, border).
fn style_colors(s: TextStyle) -> (Color32, Color32, Color32) {
    match s {
        TextStyle::Classic => (Color32::from_rgb(0xc0, 0xc0, 0xc0), Color32::from_rgb(0, 0, 0x80), Color32::WHITE),
        TextStyle::Neon => (Color32::BLACK, Color32::from_rgb(0, 0xf0, 0xff), Color32::from_rgb(0xff, 0x2b, 0xd6)),
        TextStyle::Night => (Color32::from_rgb(0x0d, 0x12, 0x59), Color32::from_rgb(0xff, 0xff, 0x66), Color32::from_rgb(0x66, 0x66, 0xff)),
        TextStyle::Candy => (Color32::from_rgb(0xe5, 0x66, 0xe5), Color32::WHITE, Color32::from_rgb(0x66, 0, 0x66)),
    }
}

fn is_remote(src: &str) -> bool {
    src.starts_with("http:") || src.starts_with("https:") || src.starts_with("//") || src.starts_with("data:")
}

impl WebbouwApp {
    /// Applies a style preset to the active page (undoable).
    pub fn apply_style_preset(&mut self, preset: &'static Preset) {
        if self.pages.is_empty() {
            return;
        }
        self.page().checkpoint(&format!("Style preset {}", preset.name));
        let target = self.default_sheet();
        self.page().edit_sheet(target, |s| presets::apply_to_sheet(s, preset));
        presets::set_fonts_link(self.page(), preset);
        self.page().touch();
        self.set_status(format!("Applied the “{}” style preset", preset.name));
    }

    /// The preset the active page currently uses, if any.
    pub fn current_preset(&mut self) -> Option<&'static Preset> {
        if self.pages.is_empty() {
            return None;
        }
        self.page().sheets().iter().rev().find_map(|s| presets::detect(&s.sheet))
    }

    /// The stylesheet that holds the page's preset.
    fn preset_sheet(&mut self) -> Option<SheetSource> {
        self.page().sheets().iter().rev().find(|s| presets::detect(&s.sheet).is_some()).map(|s| s.source)
    }

    /// The CRT strength of the page's Cyberpunk preset, if it has one.
    pub fn current_crt(&mut self) -> Option<Crt> {
        if self.pages.is_empty() {
            return None;
        }
        self.page().sheets().iter().rev().find_map(|s| presets::crt(&s.sheet))
    }

    /// Sets the CRT strength of the page's Cyberpunk preset (undoable; slider drags merge into
    /// one step). Returns false when the page has no Cyberpunk preset.
    pub fn set_crt(&mut self, value: Crt) -> bool {
        if self.current_crt().is_none() {
            return false;
        }
        let Some(src) = self.preset_sheet() else { return false };
        self.page().checkpoint_coalesce("preset-crt", "CRT effect");
        self.page().edit_sheet(src, |s| {
            presets::set_crt(s, value);
        });
        self.page().touch();
        true
    }

    fn crt_controls(&mut self, ui: &mut Ui) {
        let Some(mut crt) = self.current_crt() else { return };
        ui.separator();
        let mut on = crt.is_on();
        if ui.checkbox(&mut on, "CRT effect").on_hover_text("Scanlines and dark corners over the whole page, like an old monitor").changed() {
            let v = if on { Crt::DEFAULT } else { Crt::OFF };
            self.set_crt(v);
            self.set_status(if on { "CRT effect on" } else { "CRT effect off" });
            return;
        }
        let before = crt;
        ui.add(egui::Slider::new(&mut crt.scanlines, 0.0..=0.6).step_by(0.01).text("Scanlines")).on_hover_text("Darkness of the lines (--wc-scanlines)");
        ui.add(egui::Slider::new(&mut crt.vignette, 0.0..=1.0).step_by(0.01).text("Vignette")).on_hover_text("Darkness of the corners (--wc-vignette)");
        if crt != before {
            self.set_crt(crt);
        }
        ui.label(RichText::new("Shows on the canvas too (View → Screen effects).").small().weak());
    }

    pub fn style_presets_menu(&mut self, ui: &mut Ui) {
        let current = self.current_preset().map(|p| p.name);
        for (gi, group) in presets::GROUPS.iter().enumerate() {
            if gi > 0 {
                ui.separator();
            }
            ui.label(RichText::new(*group).small().weak());
            for p in presets::PRESETS.iter().filter(|p| p.group == *group) {
                let label = if current == Some(p.name) { format!("✔ {}", p.name) } else { p.name.to_string() };
                if ui.button(label).on_hover_text(p.description).clicked() {
                    self.apply_style_preset(p);
                    ui.close_menu();
                }
            }
        }
        self.crt_controls(ui);
        ui.separator();
        ui.label(
            RichText::new("Sets colours, fonts and base styles in the page's stylesheet.\nThe Cyberpunk and Retro blocks follow the preset colours.")
                .small()
                .weak(),
        );
    }

    /// Opens the 88×31 dialog, for the button container `edit` or for a new one.
    pub fn open_buttons88(&mut self, edit: Option<NodeId>) {
        let st = &mut self.buttons88;
        st.open = true;
        st.editing = None;
        st.set = ButtonSet {
            buttons: vec![
                Button88 { label: "My site".into(), href: "index.html".into(), style: TextStyle::Classic, ..Default::default() },
                Button88 { label: "A friend".into(), href: "https://example.com/".into(), note: "cool pixel art".into(), style: TextStyle::Neon, ..Default::default() },
            ],
            layout: ButtonLayout::Wall,
            new_tab: true,
        };
        if let Some(root) = edit.filter(|_| !self.pages.is_empty()) {
            let set = presets::parse_buttons(&self.ps_ref().page.doc, root);
            let st = &mut self.buttons88;
            st.set = set;
            st.editing = Some(root);
        }
    }

    /// Copies a picked image into the site's `img/buttons/` folder and returns its page-relative path.
    fn import_button_image(&mut self, file: &std::path::Path) -> Option<String> {
        let Some(site) = self.site_root() else {
            self.set_status("Save the page or open a site folder first, so the button image can be copied into the site");
            return None;
        };
        let dest = if file.starts_with(&site) {
            file.to_path_buf()
        } else {
            let dir = site.join("img").join("buttons");
            let name = file.file_name()?.to_string_lossy().to_string();
            let dest = crate::assets::free_name(&dir, &name);
            if let Err(e) = std::fs::create_dir_all(&dir).and_then(|_| std::fs::copy(file, &dest)) {
                self.set_status(format!("Could not copy {name}: {e}"));
                return None;
            }
            dest
        };
        Some(self.relative_to_page(&dest))
    }

    pub fn buttons88_window(&mut self, ctx: &egui::Context) {
        if !self.buttons88.open {
            return;
        }
        let mut st = std::mem::take(&mut self.buttons88);
        if let Some(root) = st.editing {
            if self.pages.is_empty() || !self.ps_ref().page.doc.exists(root) {
                st.editing = None;
            }
        }
        let mut open = true;
        let mut apply = false;
        let mut cancel = false;
        let mut browse: Option<usize> = None;
        let mut add_images = false;
        let mut action: Option<(usize, i32)> = None; // (row, -1 up / 1 down / 0 delete)
        let title = if st.editing.is_some() { "Edit 88×31 buttons" } else { "88×31 buttons" };
        egui::Window::new(title).default_width(560.0).open(&mut open).show(ctx, |ui| {
            ui.label(RichText::new("Little 88×31 link buttons, the badge wall of the old web. Use an image, or let Webbouw draw a text button.").weak());
            ui.horizontal(|ui| {
                ui.label("Layout");
                ui.selectable_value(&mut st.set.layout, ButtonLayout::Wall, "Wall").on_hover_text("Buttons side by side");
                ui.selectable_value(&mut st.set.layout, ButtonLayout::List, "List").on_hover_text("One per line, with the site name and your text after it");
                ui.separator();
                ui.checkbox(&mut st.set.new_tab, "Open in a new tab");
            });
            ui.separator();
            let rows = st.set.buttons.len();
            egui::ScrollArea::vertical().max_height(420.0).auto_shrink([false, true]).show(ui, |ui| {
                for (i, b) in st.set.buttons.iter_mut().enumerate() {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            // Preview.
                            let (rect, _) = ui.allocate_exact_size(BTN_SIZE, egui::Sense::hover());
                            let painter = ui.painter_at(rect);
                            let img = if b.image.trim().is_empty() || is_remote(b.image.trim()) { None } else { self.images.texture(ctx, b.image.trim()) };
                            match img {
                                Some((tex, _)) => {
                                    painter.image(tex, rect, egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                }
                                None if !b.image.trim().is_empty() => {
                                    painter.rect_filled(rect, 0.0, Color32::from_gray(60));
                                    let t = if is_remote(b.image.trim()) { "web image" } else { "not found" };
                                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(10.0), Color32::from_gray(200));
                                }
                                None => {
                                    let (fill, text, border) = style_colors(b.style);
                                    painter.rect_filled(rect, 0.0, fill);
                                    painter.rect_stroke(rect.shrink(0.5), 0.0, egui::Stroke::new(1.0_f32, border), egui::StrokeKind::Inside);
                                    let label = if b.label.trim().is_empty() { "MY SITE".to_string() } else { b.label.trim().to_string() };
                                    let label = if b.style == TextStyle::Neon { label.to_uppercase() } else { label };
                                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, label, egui::FontId::proportional(10.0), text);
                                }
                            }
                            ui.add_space(6.0);
                            egui::Grid::new(("b88row", i)).num_columns(2).spacing([6.0, 3.0]).show(ui, |ui| {
                                ui.label("Site name");
                                ui.add(egui::TextEdit::singleline(&mut b.label).desired_width(220.0).hint_text("Shown on text buttons and as the tooltip"));
                                ui.end_row();
                                ui.label("Link");
                                ui.add(egui::TextEdit::singleline(&mut b.href).desired_width(220.0).hint_text("https://…"));
                                ui.end_row();
                                ui.label("Image");
                                ui.horizontal(|ui| {
                                    ui.add(egui::TextEdit::singleline(&mut b.image).desired_width(150.0).hint_text("empty = text button"));
                                    if ui.small_button("Browse…").clicked() {
                                        browse = Some(i);
                                    }
                                });
                                ui.end_row();
                                if b.image.trim().is_empty() {
                                    ui.label("Style");
                                    egui::ComboBox::from_id_salt(("b88style", i)).selected_text(b.style.label()).show_ui(ui, |ui| {
                                        for s in TextStyle::ALL {
                                            ui.selectable_value(&mut b.style, s, s.label());
                                        }
                                    });
                                    ui.end_row();
                                }
                                ui.label("Text after");
                                ui.add(egui::TextEdit::singleline(&mut b.note).desired_width(220.0).hint_text("shown in the List layout"));
                                ui.end_row();
                            });
                            ui.with_layout(egui::Layout::top_down(egui::Align::Max), |ui| {
                                if ui.small_button("×").on_hover_text("Remove").clicked() {
                                    action = Some((i, 0));
                                }
                                if ui.add_enabled(i > 0, egui::Button::new("↑").small()).clicked() {
                                    action = Some((i, -1));
                                }
                                if ui.add_enabled(i + 1 < rows, egui::Button::new("↓").small()).clicked() {
                                    action = Some((i, 1));
                                }
                            });
                        });
                    });
                }
            });
            ui.horizontal(|ui| {
                if ui.button("+ Add button").clicked() {
                    st.set.buttons.push(Button88 { label: "New site".into(), ..Default::default() });
                }
                if ui.button("+ Add images…").on_hover_text("Pick several 88×31 images at once (GIF, PNG…); they are copied to img/buttons/").clicked() {
                    add_images = true;
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                let verb = if st.editing.is_some() { "Update buttons" } else { "Insert buttons" };
                if ui.add_enabled(!st.set.buttons.is_empty(), egui::Button::new(RichText::new(verb).strong())).clicked() {
                    apply = true;
                }
                if ui.button("Cancel").clicked() {
                    cancel = true;
                }
                if st.editing.is_none() {
                    ui.label(RichText::new("Inserted after the selected element").weak().small());
                }
            });
        });
        if let Some((i, op)) = action {
            match op {
                0 => {
                    st.set.buttons.remove(i);
                }
                -1 => st.set.buttons.swap(i, i - 1),
                _ => st.set.buttons.swap(i, i + 1),
            }
        }
        if let Some(i) = browse {
            if let Some(f) = rfd::FileDialog::new().set_title("Choose an 88×31 button image").add_filter("Images", &["gif", "png", "jpg", "jpeg", "webp", "svg"]).pick_file() {
                if let Some(src) = self.import_button_image(&f) {
                    let b = &mut st.set.buttons[i];
                    b.image = src;
                    if b.label.trim().is_empty() || b.label == "New site" {
                        b.label = f.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_default();
                    }
                }
            }
        }
        if add_images {
            if let Some(files) = rfd::FileDialog::new().set_title("Choose 88×31 button images").add_filter("Images", &["gif", "png", "jpg", "jpeg", "webp", "svg"]).pick_files() {
                for f in files {
                    if let Some(src) = self.import_button_image(&f) {
                        let label = f.file_stem().map(|s| s.to_string_lossy().replace(['-', '_'], " ")).unwrap_or_default();
                        st.set.buttons.push(Button88 { image: src, label, ..Default::default() });
                    }
                }
                self.refresh_assets(true);
            }
        }
        st.open = open && !cancel && !apply;
        let set = st.set.clone();
        let editing = st.editing;
        self.buttons88 = st;
        if apply {
            self.place_buttons88(&set, editing);
        }
    }

    fn place_buttons88(&mut self, set: &ButtonSet, editing: Option<NodeId>) {
        if self.pages.is_empty() {
            return;
        }
        let html = presets::buttons_html(set);
        match editing {
            Some(root) => {
                self.page().checkpoint("Edit 88×31 buttons");
                let ids = self.page().replace_node_html(root, &html);
                self.add_missing_css(presets::BUTTONS_CSS);
                self.page().touch();
                if let Some(first) = ids.into_iter().find(|n| self.ps_ref().page.doc.is_element(*n)) {
                    self.select(Some(first));
                }
                self.set_status(format!("Updated {} button{}", set.buttons.len(), if set.buttons.len() == 1 { "" } else { "s" }));
            }
            None => self.insert_snippet("88×31 buttons", &html, presets::BUTTONS_CSS, None, None, None),
        }
    }

    /// Element panel strip shown when the selection is part of an 88×31 button set.
    pub fn buttons88_bar(&mut self, ui: &mut Ui, id: NodeId) {
        let Some(root) = presets::buttons_root(&self.ps_ref().page.doc, id) else { return };
        let count = presets::parse_buttons(&self.ps_ref().page.doc, root).buttons.len();
        egui::Frame::NONE.fill(Color32::from_rgb(0, 140, 160).gamma_multiply(0.2)).corner_radius(4.0).inner_margin(6.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("■ 88×31 buttons ({count})")).strong());
                if ui.button("Edit buttons…").clicked() {
                    self.open_buttons88(Some(root));
                }
            });
        });
        ui.add_space(4.0);
    }
}
