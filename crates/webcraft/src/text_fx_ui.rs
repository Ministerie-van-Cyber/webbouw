//! Text effects in the editor: on a selected part of the text (inline editor) or on a whole
//! element (Element panel).

use egui::{Color32, RichText, Ui};
use webcraft_core::dom::NodeId;
use webcraft_core::text_fx::{self, TextEffect, EFFECTS};

use crate::app::WebCraftApp;

const FX_COLOR: Color32 = Color32::from_rgb(0, 200, 230);

impl WebCraftApp {
    /// Which effect group fits the page: the group of its style preset, else the group whose
    /// blocks (`cy-…` / `rt-…` classes) it uses.
    pub fn effect_group(&mut self) -> Option<&'static str> {
        if let Some(p) = self.current_preset() {
            return Some(p.group);
        }
        let doc = &self.ps_ref().page.doc;
        let mut cy = false;
        let mut rt = false;
        for n in doc.descendants(doc.root()) {
            if let Some(c) = doc.element(n).and_then(|e| e.attr("class")) {
                cy |= c.split_whitespace().any(|c| c.starts_with("cy-"));
                rt |= c.split_whitespace().any(|c| c.starts_with("rt-"));
            }
        }
        match (cy, rt) {
            (true, _) => Some("Cyberpunk"),
            (false, true) => Some("Retro"),
            _ => None,
        }
    }

    /// Adds the CSS an effect needs to the page (part of the current undo step).
    fn ensure_effect_css(&mut self, fx: &TextEffect) {
        self.add_missing_css(fx.css);
    }

    /// Turns an effect on or off for a whole element.
    pub fn toggle_text_effect(&mut self, node: NodeId, fx: &'static TextEffect) {
        if self.pages.is_empty() || !self.ps_ref().page.doc.is_element(node) {
            return;
        }
        let has = self.ps_ref().page.doc.element(node).is_some_and(|e| e.has_class(fx.class));
        self.page().checkpoint(&format!("{} {}", if has { "Remove" } else { "Add" }, fx.name));
        let text = self.ps_ref().page.doc.text_content(node);
        if let Some(el) = self.page().doc.element_mut(node) {
            if has {
                el.remove_class(fx.class);
                let still = el.attr("class").map(text_fx::effects_in).unwrap_or_default().iter().any(|e| e.needs_data_text);
                if fx.needs_data_text && !still {
                    el.remove_attr("data-text");
                }
            } else {
                el.add_class(fx.class);
                if fx.needs_data_text {
                    el.set_attr("data-text", text.trim());
                }
            }
        }
        if !has {
            self.ensure_effect_css(fx);
        }
        self.page().touch();
        self.set_status(format!("{} effect “{}”", if has { "Removed" } else { "Added" }, fx.name));
    }

    /// Applies an effect from the inline text editor: wraps the selected text in a span, or puts
    /// the effect on the whole element when nothing is selected.
    fn inline_effect(&mut self, fx: &'static TextEffect) {
        let Some(ed) = &self.inline_edit else { return };
        let node = ed.node;
        let sel = ed.sel.filter(|(a, b)| a != b);
        let Some((a, b)) = sel else {
            self.toggle_text_effect(node, fx);
            if let Some(ed) = &mut self.inline_edit {
                ed.focus = true;
            }
            return;
        };
        let text = ed.text.clone();
        let (sa, sb) = (text_fx::char_to_byte(&text, a.min(b)), text_fx::char_to_byte(&text, a.max(b)));
        let Some((new, range)) = text_fx::wrap_range(&text, sa, sb, fx) else { return };
        self.page().checkpoint(&format!("Add {}", fx.name));
        self.ensure_effect_css(fx);
        self.page().touch();
        if let Some(ed) = &mut self.inline_edit {
            let ca = new[..range.start].chars().count();
            let cb = ca + new[range.clone()].chars().count();
            ed.text = new;
            ed.sel = Some((ca, cb));
            ed.set_cursor = Some((ca, cb));
            ed.focus = true;
        }
        self.set_status(format!("“{}” applied to the selected text – press Enter to keep it", fx.name));
    }

    /// Effect buttons in the inline text editor.
    pub fn inline_effects_bar(&mut self, ui: &mut Ui) {
        let group = self.effect_group();
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if let Some(g) = group {
                ui.label(RichText::new(format!("{g} effects:")).small().color(FX_COLOR));
                for fx in EFFECTS.iter().filter(|e| e.group == g) {
                    if ui.small_button(fx.name).on_hover_text(format!("{}\nSelect words first; with nothing selected it applies to the whole element.", fx.description)).clicked() {
                        chosen = Some(fx);
                    }
                }
            }
            let more = if group.is_some() { "More…" } else { "✨ Text effects…" };
            ui.menu_button(RichText::new(more).small(), |ui| {
                for g in text_fx::GROUPS.iter().filter(|g| Some(**g) != group) {
                    ui.label(RichText::new(*g).small().weak());
                    for fx in EFFECTS.iter().filter(|e| e.group == *g) {
                        if ui.button(fx.name).on_hover_text(fx.description).clicked() {
                            chosen = Some(fx);
                            ui.close_menu();
                        }
                    }
                }
            });
        });
        if let Some(fx) = chosen {
            self.inline_effect(fx);
        }
    }

    /// "Text effects" section of the Element panel.
    pub fn text_effects_section(&mut self, ui: &mut Ui, id: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let Some(el) = doc.element(id) else { return };
        if matches!(el.tag.as_str(), "html" | "head" | "body") || webcraft_core::dom::is_void(&el.tag) || !doc.has_only_inline_content(id) || doc.text_content(id).trim().is_empty() {
            return;
        }
        let classes = el.attr("class").unwrap_or("").to_string();
        let active = text_fx::effects_in(&classes);
        let wrapper = el.tag == "span" && !active.is_empty() && text_fx::only_effects(&classes);
        let group = self.effect_group();
        if group.is_none() && active.is_empty() {
            return;
        }
        let mut toggle = None;
        let mut unwrap = false;
        egui::CollapsingHeader::new(RichText::new("✨ Text effects").color(FX_COLOR)).default_open(true).show(ui, |ui| {
            let groups: Vec<&str> = match group {
                Some(g) => std::iter::once(g).chain(text_fx::GROUPS.iter().copied().filter(|x| *x != g)).collect(),
                None => text_fx::GROUPS.to_vec(),
            };
            for (i, g) in groups.iter().enumerate() {
                let show = |ui: &mut Ui, toggle: &mut Option<&'static TextEffect>| {
                    ui.horizontal_wrapped(|ui| {
                        for fx in EFFECTS.iter().filter(|e| e.group == *g) {
                            let on = active.iter().any(|a| a.class == fx.class);
                            if ui.selectable_label(on, fx.name).on_hover_text(fx.description).clicked() {
                                *toggle = Some(fx);
                            }
                        }
                    });
                };
                if i == 0 && group.is_some() {
                    show(ui, &mut toggle);
                } else {
                    egui::CollapsingHeader::new(RichText::new(*g).small()).id_salt(("fxgroup", *g)).default_open(active.iter().any(|a| a.group == *g)).show(ui, |ui| show(ui, &mut toggle));
                }
            }
            if wrapper && ui.small_button("Remove effect span").on_hover_text("Keep the text, drop the <span> and its effects").clicked() {
                unwrap = true;
            }
            ui.label(RichText::new("For part of the text: double-click the element, select words, then pick an effect.").small().weak());
        });
        if let Some(fx) = toggle {
            self.toggle_text_effect(id, fx);
        }
        if unwrap {
            let parent = self.ps_ref().page.doc.parent(id);
            self.page().checkpoint("Remove effect span");
            self.page().doc.unwrap(id);
            self.page().touch();
            self.select(parent);
        }
    }
}
