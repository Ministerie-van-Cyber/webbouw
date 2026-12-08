//! The visual style editor: choose a target (inline style or a matching CSS rule) and edit
//! its properties with grouped controls, a box model widget and a raw declaration list.

use egui::{pos2, vec2, Color32, Rect, RichText, Sense, Ui};
use webcraft_core::css::{self, Declaration};
use webcraft_core::page::SheetSource;
use webcraft_core::style::{parse_color, split_value};

use crate::app::{NewRuleDialog, StyleTarget, WebCraftApp};

#[derive(Clone, Copy)]
enum Ctl {
    Text,
    Color,
    Choice(&'static [&'static str]),
}

use Ctl::*;

const GROUPS: &[(&str, &[(&str, Ctl)])] = &[
    (
        "Layout",
        &[
            ("display", Choice(&["block", "inline", "inline-block", "flex", "inline-flex", "grid", "none"])),
            ("position", Choice(&["static", "relative", "absolute", "fixed", "sticky"])),
            ("top", Text),
            ("right", Text),
            ("bottom", Text),
            ("left", Text),
            ("z-index", Text),
            ("overflow", Choice(&["visible", "hidden", "auto", "scroll"])),
        ],
    ),
    (
        "Flex & grid",
        &[
            ("flex-direction", Choice(&["row", "column", "row-reverse", "column-reverse"])),
            ("flex-wrap", Choice(&["nowrap", "wrap"])),
            ("justify-content", Choice(&["flex-start", "center", "flex-end", "space-between", "space-around", "space-evenly"])),
            ("align-items", Choice(&["stretch", "flex-start", "center", "flex-end", "baseline"])),
            ("gap", Text),
            ("flex", Choice(&["1", "auto", "none", "0 0 auto", "1 1 0"])),
            ("align-self", Choice(&["auto", "stretch", "flex-start", "center", "flex-end"])),
            ("order", Text),
            ("grid-template-columns", Choice(&["1fr 1fr", "repeat(3, 1fr)", "repeat(4, 1fr)", "repeat(auto-fit, minmax(220px, 1fr))", "200px 1fr"])),
            ("grid-column", Choice(&["span 2", "span 3", "1 / -1"])),
        ],
    ),
    (
        "Size",
        &[
            ("width", Text),
            ("height", Text),
            ("min-width", Text),
            ("max-width", Text),
            ("min-height", Text),
            ("max-height", Text),
            ("box-sizing", Choice(&["content-box", "border-box"])),
            ("aspect-ratio", Choice(&["1 / 1", "4 / 3", "16 / 9"])),
        ],
    ),
    (
        "Typography",
        &[
            ("font-family", Choice(&["system-ui, sans-serif", "Arial, Helvetica, sans-serif", "Georgia, serif", "'Times New Roman', serif", "ui-monospace, monospace"])),
            ("font-size", Text),
            ("font-weight", Choice(&["300", "400", "500", "600", "700", "800", "normal", "bold"])),
            ("font-style", Choice(&["normal", "italic"])),
            ("line-height", Text),
            ("color", Color),
            ("text-align", Choice(&["left", "center", "right", "justify"])),
            ("text-decoration", Choice(&["none", "underline", "line-through"])),
            ("text-transform", Choice(&["none", "uppercase", "lowercase", "capitalize"])),
            ("letter-spacing", Text),
            ("white-space", Choice(&["normal", "nowrap", "pre", "pre-wrap"])),
        ],
    ),
    (
        "Background",
        &[
            ("background-color", Color),
            ("background", Choice(&["linear-gradient(135deg, #3b5bdb, #7048e8)", "linear-gradient(to bottom, #ffffff, #f1f3f9)", "none"])),
            ("background-image", Text),
            ("background-size", Choice(&["auto", "cover", "contain"])),
        ],
    ),
    (
        "Border & shadow",
        &[
            ("border", Choice(&["1px solid #dddddd", "2px solid currentColor", "none"])),
            ("border-radius", Choice(&["4px", "8px", "12px", "50%", "999px"])),
            ("border-color", Color),
            ("border-width", Text),
            ("border-style", Choice(&["none", "solid", "dashed", "dotted", "double"])),
            ("box-shadow", Choice(&["0 2px 6px rgba(0,0,0,.12)", "0 8px 24px rgba(0,0,0,.15)", "none"])),
        ],
    ),
    (
        "Effects",
        &[
            ("opacity", Text),
            ("cursor", Choice(&["auto", "pointer", "default", "text", "move", "not-allowed"])),
            ("transition", Choice(&["all .2s ease", "none"])),
            ("transform", Choice(&["none", "translateY(-2px)", "scale(1.05)", "rotate(3deg)"])),
        ],
    ),
];

fn decl_value(decls: &[Declaration], prop: &str) -> String {
    decls
        .iter()
        .rev()
        .find(|d| d.property == prop)
        .map(|d| if d.important { format!("{} !important", d.value) } else { d.value.clone() })
        .unwrap_or_default()
}

/// Value for one side of a box property, from longhand or shorthand.
fn side_value(decls: &[Declaration], prop: &str, side: usize) -> String {
    let sides = ["top", "right", "bottom", "left"];
    for d in decls.iter().rev() {
        if d.property == format!("{prop}-{}", sides[side]) {
            return d.value.clone();
        }
        if d.property == prop {
            let parts = split_value(&d.value);
            let idx = match (parts.len(), side) {
                (1, _) => 0,
                (2, 0 | 2) => 0,
                (2, _) => 1,
                (3, 0) => 0,
                (3, 1 | 3) => 1,
                (3, _) => 2,
                (_, s) => s,
            };
            return parts.get(idx).map(|s| s.to_string()).unwrap_or_default();
        }
    }
    String::new()
}

impl WebCraftApp {
    pub fn style_ui(&mut self, ui: &mut Ui) {
        let Some(sel) = self.selected() else {
            ui.add_space(20.0);
            ui.vertical_centered(|ui| ui.label(RichText::new("Select an element to style it.").weak()));
            return;
        };
        if !self.ps_ref().page.doc.is_element(sel) {
            return;
        }
        let matched = self.matched_rules();
        let sheet_names: Vec<(SheetSource, String)> = self.page().sheets().iter().map(|s| (s.source, s.name.clone())).collect();

        // Target picker.
        ui.label(RichText::new("Apply styles to").strong());
        let label = self.ps_ref().page.doc.label(sel);
        ui.radio_value(&mut self.style_target, StyleTarget::Inline, RichText::new(format!("{label}  (inline style)")).monospace())
            .on_hover_text("Styles are written into this element's style attribute");
        let mut framework_rules: Vec<String> = Vec::new();
        for m in &matched {
            let src = sheet_names.get(m.sheet).map(|s| s.0);
            let Some(src) = src else { continue };
            if !self.ps_ref().page.is_sheet_editable(src) {
                framework_rules.push(m.selector.clone());
                continue;
            }
            let mut text = RichText::new(&m.selector).monospace();
            if !m.media_active {
                text = text.weak();
            }
            let target = StyleTarget::Rule(src, m.rule);
            let r = ui.radio_value(&mut self.style_target, target, text);
            let mut info = sheet_names.get(m.sheet).map(|s| s.1.clone()).unwrap_or_default();
            if let Some(q) = &m.media {
                info.push_str(&format!("  @media {q}{}", if m.media_active { "" } else { " (inactive at this width)" }));
            }
            r.on_hover_text(info);
        }
        if !framework_rules.is_empty() {
            let shown: Vec<&str> = framework_rules.iter().rev().take(12).map(|s| s.as_str()).collect();
            ui.label(RichText::new(format!("Framework rules: {}{}", shown.join("  "), if framework_rules.len() > 12 { "  …" } else { "" })).small().weak().monospace())
                .on_hover_text("Rules from Bootstrap or generated Tailwind utilities are read-only. Change classes in the Element tab, or override them here.");
        }
        ui.horizontal(|ui| {
            if ui.button("+ New CSS rule…").clicked() {
                let el = self.ps_ref().page.doc.element(sel).unwrap();
                let selector = if el.classes().next().is_some() {
                    el.classes().map(|c| format!(".{c}")).collect::<String>()
                } else if let Some(i) = el.id() {
                    format!("#{i}")
                } else {
                    format!(".{}-style", el.tag)
                };
                let (w, _) = self.viewport();
                let narrow = w < 1200.0;
                let sheet = sheet_names.len().saturating_sub(1);
                self.new_rule = Some(NewRuleDialog { selector, media: format!("(max-width: {w}px)"), use_media: narrow, sheet });
            }
        });
        ui.separator();

        let decls = self.target_declarations();
        let mut changes: Vec<(String, String)> = Vec::new();

        // Box model.
        egui::CollapsingHeader::new(RichText::new("Spacing (margin / padding)").strong()).default_open(true).show(ui, |ui| {
            box_model(ui, &decls, &mut changes);
        });

        for (group, props) in GROUPS {
            let set_count = props.iter().filter(|(p, _)| !decl_value(&decls, p).is_empty()).count();
            let title = if set_count > 0 { format!("{group}  ({set_count})") } else { group.to_string() };
            egui::CollapsingHeader::new(RichText::new(title).strong())
                .id_salt(group)
                .default_open(matches!(*group, "Typography" | "Background") || set_count > 0)
                .show(ui, |ui| {
                    egui::Grid::new(("grid", *group)).num_columns(2).spacing([6.0, 4.0]).show(ui, |ui| {
                        for (prop, ctl) in props.iter() {
                            ui.label(RichText::new(*prop).small());
                            let current = decl_value(&decls, prop);
                            if let Some(v) = control(ui, prop, &current, *ctl) {
                                changes.push((prop.to_string(), v));
                            }
                            ui.end_row();
                        }
                    });
                });
        }

        // All declarations.
        egui::CollapsingHeader::new(RichText::new(format!("All declarations ({})", decls.len())).strong()).default_open(true).show(ui, |ui| {
            egui::Grid::new("all_decls").num_columns(3).striped(true).spacing([6.0, 3.0]).show(ui, |ui| {
                for d in &decls {
                    ui.label(RichText::new(&d.property).monospace().small());
                    let mut v = if d.important { format!("{} !important", d.value) } else { d.value.clone() };
                    if ui.add(egui::TextEdit::singleline(&mut v).desired_width(160.0)).changed() {
                        changes.push((d.property.clone(), if v.is_empty() { " ".into() } else { v }));
                    }
                    if ui.small_button("×").clicked() {
                        changes.push((d.property.clone(), String::new()));
                    }
                    ui.end_row();
                }
                ui.add(egui::TextEdit::singleline(&mut self.new_prop.0).hint_text("property").desired_width(90.0));
                ui.add(egui::TextEdit::singleline(&mut self.new_prop.1).hint_text("value").desired_width(160.0));
                if ui.small_button("+").clicked() && !self.new_prop.0.trim().is_empty() && !self.new_prop.1.trim().is_empty() {
                    changes.push((self.new_prop.0.trim().to_string(), self.new_prop.1.clone()));
                    self.new_prop = (String::new(), String::new());
                }
                ui.end_row();
            });
        });

        if let StyleTarget::Rule(src, rref) = self.style_target {
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                if ui.button("Delete this rule").clicked() {
                    self.page().checkpoint("Delete rule");
                    self.page().edit_sheet(src, |s| s.remove_rule(rref));
                    self.style_target = StyleTarget::Inline;
                }
            });
        }

        for (p, v) in changes {
            // A value of a single space means "keep the declaration while typing".
            if v == " " {
                continue;
            }
            self.set_style_prop(&p, &v);
        }
    }
}

/// One property editor. Returns a new value when edited (empty = remove).
fn control(ui: &mut Ui, prop: &str, current: &str, ctl: Ctl) -> Option<String> {
    let mut out = None;
    ui.horizontal(|ui| {
        let mut v = current.to_string();
        let width = match ctl {
            Ctl::Color => 120.0,
            Ctl::Choice(_) => 140.0,
            Ctl::Text => 160.0,
        };
        let r = ui.add(egui::TextEdit::singleline(&mut v).desired_width(width).hint_text("–"));
        if r.changed() {
            out = Some(v.clone());
        }
        // Arrow keys nudge numeric values.
        if r.has_focus() {
            let delta = ui.input(|i| if i.key_pressed(egui::Key::ArrowUp) { 1.0 } else if i.key_pressed(egui::Key::ArrowDown) { -1.0 } else { 0.0 });
            if delta != 0.0 {
                let step = if ui.input(|i| i.modifiers.shift) { 10.0 } else { 1.0 };
                if let Some(n) = nudge(&v, delta * step) {
                    out = Some(n);
                }
            }
        }
        match ctl {
            Ctl::Color => {
                let mut c = parse_color(current).map(|c| Color32::from_rgba_unmultiplied(c.0[0], c.0[1], c.0[2], c.0[3])).unwrap_or(Color32::TRANSPARENT);
                if ui.color_edit_button_srgba(&mut c).changed() {
                    let [r, g, b, a] = c.to_srgba_unmultiplied();
                    out = Some(if a == 255 { format!("#{r:02x}{g:02x}{b:02x}") } else { format!("rgba({r}, {g}, {b}, {:.2})", a as f32 / 255.0) });
                }
            }
            Ctl::Choice(options) => {
                ui.menu_button("▼", |ui| {
                    for o in options {
                        if ui.selectable_label(current == *o, *o).clicked() {
                            out = Some(o.to_string());
                            ui.close_menu();
                        }
                    }
                });
            }
            Ctl::Text => {}
        }
        if !current.is_empty() && ui.small_button("×").on_hover_text(format!("Remove {prop}")).clicked() {
            out = Some(String::new());
        }
    });
    out
}

/// Increments the first number in a CSS value (`12px` → `13px`).
fn nudge(v: &str, delta: f32) -> Option<String> {
    let v = if v.trim().is_empty() { "0px" } else { v.trim() };
    let start = v.find(|c: char| c.is_ascii_digit() || c == '-' || c == '.')?;
    let end = v[start..].find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).map_or(v.len(), |e| start + e);
    let n: f32 = v[start..end].parse().ok()?;
    let new = n + delta;
    let num = if new.fract().abs() < 1e-4 { format!("{}", new.round() as i64) } else { format!("{new:.2}") };
    Some(format!("{}{}{}", &v[..start], num, &v[end..]))
}

fn box_model(ui: &mut Ui, decls: &[Declaration], changes: &mut Vec<(String, String)>) {
    let width = ui.available_width().min(320.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 150.0), Sense::hover());
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
    let ui_outer = &mut *ui;
    let ui = &mut child;
    let p = ui.painter().clone();
    let dark = ui.visuals().dark_mode;
    let margin_col = if dark { Color32::from_rgb(90, 70, 40) } else { Color32::from_rgb(249, 204, 157) };
    let pad_col = if dark { Color32::from_rgb(50, 80, 50) } else { Color32::from_rgb(195, 222, 183) };
    let content_col = if dark { Color32::from_rgb(45, 65, 95) } else { Color32::from_rgb(160, 197, 232) };
    let outer = rect;
    let inner = outer.shrink2(vec2(56.0, 30.0));
    let content = inner.shrink2(vec2(56.0, 30.0));
    p.rect_filled(outer, 4.0, margin_col);
    p.rect_filled(inner, 2.0, pad_col);
    p.rect_filled(content, 2.0, content_col);
    p.text(outer.left_top() + vec2(4.0, 2.0), egui::Align2::LEFT_TOP, "margin", egui::FontId::proportional(10.0), ui.visuals().text_color());
    p.text(inner.left_top() + vec2(4.0, 2.0), egui::Align2::LEFT_TOP, "padding", egui::FontId::proportional(10.0), ui.visuals().text_color());
    let fw = 44.0;
    let fh = 18.0;
    let field = |center: egui::Pos2| Rect::from_center_size(center, vec2(fw, fh));
    let spots = |o: Rect, i: Rect| {
        [
            pos2(o.center().x, (o.min.y + i.min.y) / 2.0),
            pos2((i.max.x + o.max.x) / 2.0, o.center().y),
            pos2(o.center().x, (i.max.y + o.max.y) / 2.0),
            pos2((o.min.x + i.min.x) / 2.0, o.center().y),
        ]
    };
    let sides = ["top", "right", "bottom", "left"];
    for (prop, o, i) in [("margin", outer, inner), ("padding", inner, content)] {
        for (s, c) in spots(o, i).into_iter().enumerate() {
            let mut v = side_value(decls, prop, s);
            let r = ui.put(field(c), egui::TextEdit::singleline(&mut v).hint_text("·").horizontal_align(egui::Align::Center).font(egui::TextStyle::Small));
            if r.changed() {
                changes.push((format!("{prop}-{}", sides[s]), v.clone()));
            }
            if r.has_focus() {
                let delta = ui.input(|inp| if inp.key_pressed(egui::Key::ArrowUp) { 1.0 } else if inp.key_pressed(egui::Key::ArrowDown) { -1.0 } else { 0.0 });
                if delta != 0.0 {
                    if let Some(n) = nudge(&v, delta) {
                        changes.push((format!("{prop}-{}", sides[s]), n));
                    }
                }
            }
        }
    }
    let ui = ui_outer;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Shortcuts:").small().weak());
        if ui.small_button("center block").on_hover_text("margin-left/right: auto").clicked() {
            changes.push(("margin-left".into(), "auto".into()));
            changes.push(("margin-right".into(), "auto".into()));
        }
        if ui.small_button("no margin").clicked() {
            for s in sides {
                changes.push((format!("margin-{s}"), String::new()));
            }
            changes.push(("margin".into(), "0".into()));
        }
    });
    let _ = css::Declaration::default();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nudging() {
        assert_eq!(nudge("12px", 1.0).as_deref(), Some("13px"));
        assert_eq!(nudge("1.5em", 1.0).as_deref(), Some("2.50em"));
        assert_eq!(nudge("", 1.0).as_deref(), Some("1px"));
        assert_eq!(nudge("auto", 1.0), None);
    }

    #[test]
    fn sides_from_shorthand() {
        let d = css::parse_declarations("margin: 1px 2px 3px; padding-left: 9px; padding: 4px");
        assert_eq!(side_value(&d, "margin", 0), "1px");
        assert_eq!(side_value(&d, "margin", 1), "2px");
        assert_eq!(side_value(&d, "margin", 2), "3px");
        assert_eq!(side_value(&d, "margin", 3), "2px");
        assert_eq!(side_value(&d, "padding", 3), "4px");
    }
}
