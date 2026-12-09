//! Visual controls for Bootstrap and Tailwind classes: pick spacing, colours, flex and grid
//! settings per breakpoint instead of typing class names.

use egui::{Color32, RichText, Ui};
use webcraft_core::dom::{Element, NodeId};
use webcraft_core::frameworks::{self, Framework};
use webcraft_core::tailwind_colors::PALETTE;

use crate::app::WebCraftApp;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    List,
    Color,
}

/// A set of mutually exclusive classes: `stem` + value, e.g. `p-3` or `md:justify-center`.
struct Group {
    label: &'static str,
    stem: &'static str,
    values: &'static [&'static str],
    responsive: bool,
    kind: Kind,
}

const fn g(label: &'static str, stem: &'static str, values: &'static [&'static str], responsive: bool) -> Group {
    Group { label, stem, values, responsive, kind: Kind::List }
}

const fn color(label: &'static str, stem: &'static str, values: &'static [&'static str]) -> Group {
    Group { label, stem, values, responsive: false, kind: Kind::Color }
}

struct Section {
    title: &'static str,
    groups: &'static [Group],
    /// Only shown when this returns true for the element.
    when: fn(&Element, Framework) -> bool,
}

fn always(_: &Element, _: Framework) -> bool {
    true
}

fn is_flex(e: &Element, fw: Framework) -> bool {
    e.classes().any(|c| {
        let c = c.rsplit(':').next().unwrap_or(c);
        match fw {
            Framework::Bootstrap => c == "d-flex" || c == "d-inline-flex" || (c.starts_with("d-") && c.ends_with("-flex")) || c == "row",
            Framework::Tailwind => c == "flex" || c == "inline-flex",
        }
    })
}

fn is_grid_tw(e: &Element, _: Framework) -> bool {
    e.classes().any(|c| c.rsplit(':').next() == Some("grid") || c.rsplit(':').next() == Some("inline-grid"))
}

fn is_row(e: &Element, _: Framework) -> bool {
    e.has_class("row")
}

fn is_col(e: &Element, _: Framework) -> bool {
    e.classes().any(|c| c == "col" || c.starts_with("col-"))
}

fn is_button(e: &Element, _: Framework) -> bool {
    e.has_class("btn") || e.tag == "button"
}

const BS_COLORS: &[&str] = &["primary", "secondary", "success", "danger", "warning", "info", "light", "dark", "body", "muted", "white"];
const BS_BG: &[&str] = &["primary", "secondary", "success", "danger", "warning", "info", "light", "dark", "body", "white", "transparent"];
const BS_SPACE: &[&str] = &["0", "1", "2", "3", "4", "5"];
const BS_MARGIN: &[&str] = &["0", "1", "2", "3", "4", "5", "auto"];

const BOOTSTRAP: &[Section] = &[
    Section {
        title: "Layout",
        when: always,
        groups: &[
            g("Display", "d", &["none", "inline", "inline-block", "block", "grid", "flex", "inline-flex"], true),
            g("Width", "w", &["25", "50", "75", "100", "auto"], false),
            g("Text align", "text", &["start", "center", "end"], true),
        ],
    },
    Section {
        title: "Spacing",
        when: always,
        groups: &[
            g("Padding", "p", BS_SPACE, true),
            g("Padding X", "px", BS_SPACE, true),
            g("Padding Y", "py", BS_SPACE, true),
            g("Margin", "m", BS_MARGIN, true),
            g("Margin X", "mx", BS_MARGIN, true),
            g("Margin Y", "my", BS_MARGIN, true),
            g("Margin top", "mt", BS_MARGIN, true),
            g("Margin bottom", "mb", BS_MARGIN, true),
        ],
    },
    Section {
        title: "Text & colour",
        when: always,
        groups: &[
            g("Size", "fs", &["1", "2", "3", "4", "5", "6"], false),
            g("Weight", "fw", &["light", "normal", "semibold", "bold"], false),
            color("Text colour", "text", BS_COLORS),
            color("Background", "bg", BS_BG),
        ],
    },
    Section {
        title: "Border & shadow",
        when: always,
        groups: &[
            g("Border", "border", &["", "0", "1", "2", "3"], false),
            g("Rounded", "rounded", &["", "0", "1", "2", "3", "4", "5", "circle", "pill"], false),
            g("Shadow", "shadow", &["none", "sm", "", "lg"], false),
        ],
    },
    Section {
        title: "Flex",
        when: is_flex,
        groups: &[
            g("Direction", "flex", &["row", "column", "row-reverse", "column-reverse"], true),
            g("Wrap", "flex", &["wrap", "nowrap"], true),
            g("Justify", "justify-content", &["start", "center", "end", "between", "around", "evenly"], true),
            g("Align items", "align-items", &["start", "center", "end", "baseline", "stretch"], true),
            g("Gap", "gap", BS_SPACE, true),
        ],
    },
    Section {
        title: "Row",
        when: is_row,
        groups: &[
            g("Columns per row", "row-cols", &["1", "2", "3", "4", "5", "6", "auto"], true),
            g("Gutter", "g", BS_SPACE, true),
        ],
    },
    Section {
        title: "Column",
        when: is_col,
        groups: &[
            g("Width (of 12)", "col", &["", "auto", "1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"], true),
            g("Offset", "offset", &["0", "1", "2", "3", "4", "5", "6"], true),
            g("Order", "order", &["first", "0", "1", "2", "3", "4", "5", "last"], true),
        ],
    },
    Section {
        title: "Button",
        when: is_button,
        groups: &[
            g(
                "Style",
                "btn",
                &[
                    "primary", "secondary", "success", "danger", "warning", "info", "light", "dark", "link", "outline-primary", "outline-secondary", "outline-success",
                    "outline-danger", "outline-dark",
                ],
                false,
            ),
            g("Size", "btn", &["sm", "lg"], false),
        ],
    },
];

const TW_SPACE: &[&str] = &["0", "0.5", "1", "2", "3", "4", "5", "6", "8", "10", "12", "16", "20", "24"];
const TW_MARGIN: &[&str] = &["0", "0.5", "1", "2", "3", "4", "5", "6", "8", "10", "12", "16", "20", "24", "auto"];
/// Placeholder: Tailwind colours come from the palette.
const TW_COLOR: &[&str] = &[];

const TAILWIND: &[Section] = &[
    Section {
        title: "Layout",
        when: always,
        groups: &[
            g("Display", "", &["block", "inline-block", "inline", "flex", "inline-flex", "grid", "hidden"], true),
            g("Width", "w", &["full", "auto", "screen", "1/2", "1/3", "2/3", "1/4", "3/4", "fit"], true),
            g("Max width", "max-w", &["sm", "md", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl", "7xl", "prose", "full"], true),
            g("Text align", "text", &["left", "center", "right", "justify"], true),
        ],
    },
    Section {
        title: "Spacing",
        when: always,
        groups: &[
            g("Padding", "p", TW_SPACE, true),
            g("Padding X", "px", TW_SPACE, true),
            g("Padding Y", "py", TW_SPACE, true),
            g("Margin", "m", TW_MARGIN, true),
            g("Margin X", "mx", TW_MARGIN, true),
            g("Margin Y", "my", TW_MARGIN, true),
            g("Margin top", "mt", TW_MARGIN, true),
            g("Margin bottom", "mb", TW_MARGIN, true),
        ],
    },
    Section {
        title: "Text & colour",
        when: always,
        groups: &[
            g("Size", "text", &["xs", "sm", "base", "lg", "xl", "2xl", "3xl", "4xl", "5xl", "6xl"], true),
            g("Weight", "font", &["light", "normal", "medium", "semibold", "bold", "extrabold"], true),
            color("Text colour", "text", TW_COLOR),
            color("Background", "bg", TW_COLOR),
        ],
    },
    Section {
        title: "Border & shadow",
        when: always,
        groups: &[
            g("Border", "border", &["", "0", "2", "4", "8"], true),
            color("Border colour", "border", TW_COLOR),
            g("Rounded", "rounded", &["none", "sm", "", "md", "lg", "xl", "2xl", "3xl", "full"], true),
            g("Shadow", "shadow", &["none", "sm", "", "md", "lg", "xl", "2xl"], true),
        ],
    },
    Section {
        title: "Flex",
        when: is_flex,
        groups: &[
            g("Direction", "flex", &["row", "col", "row-reverse", "col-reverse"], true),
            g("Wrap", "flex", &["wrap", "nowrap"], true),
            g("Justify", "justify", &["start", "center", "end", "between", "around", "evenly"], true),
            g("Align items", "items", &["start", "center", "end", "baseline", "stretch"], true),
            g("Gap", "gap", TW_SPACE, true),
        ],
    },
    Section {
        title: "Grid",
        when: is_grid_tw,
        groups: &[
            g("Columns", "grid-cols", &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12"], true),
            g("Gap", "gap", TW_SPACE, true),
        ],
    },
    Section {
        title: "Grid item",
        when: always,
        groups: &[g("Column span", "col-span", &["1", "2", "3", "4", "5", "6", "7", "8", "9", "10", "11", "12", "full"], true)],
    },
];

fn bs_breakpoints() -> &'static [&'static str] {
    &["", "sm", "md", "lg", "xl", "xxl"]
}

fn tw_breakpoints() -> &'static [&'static str] {
    &["", "sm", "md", "lg", "xl", "2xl"]
}

/// The class for a value of a group at a breakpoint ("" = all widths).
fn class_for(fw: Framework, grp: &Group, bp: &str, value: &str) -> String {
    match fw {
        Framework::Bootstrap => {
            let mut c = grp.stem.to_string();
            if !bp.is_empty() && grp.responsive {
                c.push('-');
                c.push_str(bp);
            }
            if !value.is_empty() {
                c.push('-');
                c.push_str(value);
            }
            c
        }
        Framework::Tailwind => {
            let base = match (grp.stem.is_empty(), value.is_empty()) {
                (true, _) => value.to_string(),
                (false, true) => grp.stem.to_string(),
                (false, false) => format!("{}-{value}", grp.stem),
            };
            if bp.is_empty() || !grp.responsive {
                base
            } else {
                format!("{bp}:{base}")
            }
        }
    }
}

/// Every value a group can take, including the palette for Tailwind colours.
fn values_of(fw: Framework, grp: &Group) -> Vec<String> {
    if fw == Framework::Tailwind && grp.kind == Kind::Color {
        let mut v: Vec<String> = vec!["white".into(), "black".into(), "transparent".into()];
        for (hue, shades) in PALETTE {
            for (s, _) in shades {
                v.push(format!("{hue}-{s}"));
            }
        }
        v
    } else {
        grp.values.iter().map(|s| s.to_string()).collect()
    }
}

fn current(fw: Framework, grp: &Group, bp: &str, el: &Element) -> Option<String> {
    values_of(fw, grp).into_iter().find(|v| el.has_class(&class_for(fw, grp, bp, v)))
}

/// Approximate colour of a Bootstrap colour name.
fn bs_color(name: &str) -> Color32 {
    match name {
        "primary" => Color32::from_rgb(13, 110, 253),
        "secondary" | "muted" => Color32::from_rgb(108, 117, 125),
        "success" => Color32::from_rgb(25, 135, 84),
        "danger" => Color32::from_rgb(220, 53, 69),
        "warning" => Color32::from_rgb(255, 193, 7),
        "info" => Color32::from_rgb(13, 202, 240),
        "light" => Color32::from_rgb(248, 249, 250),
        "dark" | "body" => Color32::from_rgb(33, 37, 41),
        "white" => Color32::WHITE,
        _ => Color32::TRANSPARENT,
    }
}

fn tw_color(value: &str) -> Color32 {
    match value {
        "white" => return Color32::WHITE,
        "black" => return Color32::BLACK,
        "transparent" => return Color32::TRANSPARENT,
        _ => {}
    }
    let Some((hue, shade)) = value.rsplit_once('-') else { return Color32::TRANSPARENT };
    PALETTE
        .iter()
        .find(|(h, _)| *h == hue)
        .and_then(|(_, shades)| shades.iter().find(|(s, _)| *s == shade))
        .and_then(|(_, hex)| Color32::from_hex(hex).ok())
        .unwrap_or(Color32::TRANSPARENT)
}

fn swatch(ui: &mut Ui, c: Color32, size: f32) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::click());
    if c == Color32::TRANSPARENT {
        ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0_f32, ui.visuals().weak_text_color()), egui::StrokeKind::Inside);
        ui.painter().line_segment([rect.left_bottom(), rect.right_top()], egui::Stroke::new(1.0_f32, Color32::from_rgb(220, 60, 60)));
    } else {
        ui.painter().rect_filled(rect, 2.0, c);
        ui.painter().rect_stroke(rect, 2.0, egui::Stroke::new(1.0_f32, Color32::from_black_alpha(60)), egui::StrokeKind::Inside);
    }
    if resp.hovered() {
        ui.painter().rect_stroke(rect.expand(1.0), 2.0, egui::Stroke::new(1.5_f32, ui.visuals().strong_text_color()), egui::StrokeKind::Outside);
    }
    resp
}

impl WebCraftApp {
    /// Bootstrap / Tailwind controls in the Element panel, when the page uses a framework.
    pub fn framework_controls(&mut self, ui: &mut Ui, id: NodeId) {
        let doc = &self.ps_ref().page.doc;
        let fw = if frameworks::uses(doc, Framework::Tailwind) {
            Framework::Tailwind
        } else if frameworks::uses(doc, Framework::Bootstrap) {
            Framework::Bootstrap
        } else {
            return;
        };
        let Some(el) = doc.element(id).cloned() else { return };
        if matches!(el.tag.as_str(), "html" | "head" | "body" | "script" | "style" | "meta" | "link" | "title") {
            return;
        }
        let (sections, bps) = match fw {
            Framework::Bootstrap => (BOOTSTRAP, bs_breakpoints()),
            Framework::Tailwind => (TAILWIND, tw_breakpoints()),
        };
        let mut change: Option<(String, Vec<String>, Option<String>)> = None;
        ui.add_space(6.0);
        egui::CollapsingHeader::new(RichText::new(format!("{} classes", fw.name())).strong()).id_salt("fw_controls").default_open(true).show(ui, |ui| {
            // Breakpoint for responsive settings.
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new("At").small());
                for bp in bps {
                    let label = if bp.is_empty() { "all widths" } else { bp };
                    let used = !bp.is_empty() && el.classes().any(|c| match fw {
                        Framework::Tailwind => c.starts_with(&format!("{bp}:")),
                        Framework::Bootstrap => c.contains(&format!("-{bp}-")) || c == format!("col-{bp}"),
                    });
                    let text = if used { RichText::new(format!("{label}•")).small() } else { RichText::new(label).small() };
                    if ui.selectable_label(self.fw_breakpoint == *bp, text).on_hover_text(bp_hint(fw, bp)).clicked() {
                        self.fw_breakpoint = bp.to_string();
                    }
                }
            });
            let bp = self.fw_breakpoint.clone();
            for sec in sections {
                if !(sec.when)(&el, fw) {
                    continue;
                }
                ui.label(RichText::new(sec.title).small().weak());
                egui::Grid::new(("fw", sec.title)).num_columns(2).min_col_width(120.0).spacing([8.0, 3.0]).show(ui, |ui| {
                    for grp in sec.groups {
                        let gbp = if grp.responsive { bp.as_str() } else { "" };
                        let cur = current(fw, grp, gbp, &el);
                        let label = if grp.responsive && !gbp.is_empty() { format!("{} ({gbp})", grp.label) } else { grp.label.to_string() };
                        ui.label(RichText::new(label).small());
                        let all: Vec<String> = values_of(fw, grp).iter().map(|v| class_for(fw, grp, gbp, v)).collect();
                        let mut pick: Option<Option<String>> = None;
                        match grp.kind {
                            Kind::List => {
                                let shown = match &cur {
                                    Some(v) if v.is_empty() => "on".to_string(),
                                    Some(v) => v.clone(),
                                    None => "–".to_string(),
                                };
                                egui::ComboBox::from_id_salt(("fwc", sec.title, grp.label, grp.stem))
                                    .selected_text(RichText::new(shown).small())
                                    .width(120.0)
                                    .height(320.0)
                                    .show_ui(ui, |ui| {
                                        if ui.selectable_label(cur.is_none(), "–").clicked() {
                                            pick = Some(None);
                                        }
                                        for v in grp.values {
                                            let class = class_for(fw, grp, gbp, v);
                                            let text = if v.is_empty() { format!("on  ({class})") } else { format!("{v}  ({class})") };
                                            if ui.selectable_label(cur.as_deref() == Some(*v), RichText::new(text).small()).clicked() {
                                                pick = Some(Some(class));
                                            }
                                        }
                                    });
                            }
                            Kind::Color => {
                                ui.horizontal(|ui| {
                                    let c = cur.as_deref().map_or(Color32::TRANSPARENT, |v| if fw == Framework::Tailwind { tw_color(v) } else { bs_color(v) });
                                    let resp = swatch(ui, c, 16.0);
                                    ui.label(RichText::new(cur.clone().unwrap_or_else(|| "–".into())).small());
                                    let popup = ui.make_persistent_id(("fwcolor", grp.label, grp.stem));
                                    if resp.clicked() {
                                        ui.memory_mut(|m| m.toggle_popup(popup));
                                    }
                                    egui::popup_below_widget(ui, popup, &resp, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                                        ui.set_min_width(200.0);
                                        if ui.small_button("None").clicked() {
                                            pick = Some(None);
                                            ui.memory_mut(|m| m.close_popup());
                                        }
                                        ui.spacing_mut().item_spacing = egui::vec2(2.0, 2.0);
                                        match fw {
                                            Framework::Bootstrap => {
                                                ui.horizontal_wrapped(|ui| {
                                                    for v in grp.values {
                                                        if swatch(ui, bs_color(v), 20.0).on_hover_text(format!("{}-{v}", grp.stem)).clicked() {
                                                            pick = Some(Some(class_for(fw, grp, gbp, v)));
                                                            ui.memory_mut(|m| m.close_popup());
                                                        }
                                                    }
                                                });
                                            }
                                            Framework::Tailwind => {
                                                ui.horizontal(|ui| {
                                                    for v in ["white", "black", "transparent"] {
                                                        if swatch(ui, tw_color(v), 14.0).on_hover_text(class_for(fw, grp, gbp, v)).clicked() {
                                                            pick = Some(Some(class_for(fw, grp, gbp, v)));
                                                            ui.memory_mut(|m| m.close_popup());
                                                        }
                                                    }
                                                });
                                                for (hue, shades) in PALETTE {
                                                    ui.horizontal(|ui| {
                                                        for (s, _) in shades {
                                                            let v = format!("{hue}-{s}");
                                                            if swatch(ui, tw_color(&v), 14.0).on_hover_text(class_for(fw, grp, gbp, &v)).clicked() {
                                                                pick = Some(Some(class_for(fw, grp, gbp, &v)));
                                                                ui.memory_mut(|m| m.close_popup());
                                                            }
                                                        }
                                                    });
                                                }
                                            }
                                        }
                                    });
                                });
                            }
                        }
                        ui.end_row();
                        if let Some(p) = pick {
                            change = Some((grp.label.to_string(), all, p));
                        }
                    }
                });
            }
        });
        if let Some((label, all, new)) = change {
            self.page().checkpoint(&format!("{}: {label}", fw.name()));
            if let Some(e) = self.page().doc.element_mut(id) {
                for c in &all {
                    e.remove_class(c);
                }
                if let Some(n) = &new {
                    e.add_class(n);
                }
            }
            self.page().touch();
        }
    }
}

fn bp_hint(fw: Framework, bp: &str) -> String {
    let px = match (fw, bp) {
        (_, "") => return "Applies at every width".into(),
        (_, "sm") => if fw == Framework::Bootstrap { 576 } else { 640 },
        (_, "md") => 768,
        (_, "lg") => if fw == Framework::Bootstrap { 992 } else { 1024 },
        (_, "xl") => if fw == Framework::Bootstrap { 1200 } else { 1280 },
        _ => if fw == Framework::Bootstrap { 1400 } else { 1536 },
    };
    format!("Applies from {px}px wide and up")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn class_names() {
        let p = &BOOTSTRAP[1].groups[0];
        assert_eq!(class_for(Framework::Bootstrap, p, "", "3"), "p-3");
        assert_eq!(class_for(Framework::Bootstrap, p, "md", "3"), "p-md-3");
        let col = &BOOTSTRAP[6].groups[0];
        assert_eq!(class_for(Framework::Bootstrap, col, "lg", ""), "col-lg");
        assert_eq!(class_for(Framework::Bootstrap, col, "lg", "6"), "col-lg-6");
        let shadow = &BOOTSTRAP[3].groups[2];
        assert_eq!(class_for(Framework::Bootstrap, shadow, "", ""), "shadow");
        let disp = &TAILWIND[0].groups[0];
        assert_eq!(class_for(Framework::Tailwind, disp, "md", "flex"), "md:flex");
        let rounded = &TAILWIND[3].groups[2];
        assert_eq!(class_for(Framework::Tailwind, rounded, "", ""), "rounded");
        let bg = &TAILWIND[2].groups[3];
        assert_eq!(class_for(Framework::Tailwind, bg, "", "sky-500"), "bg-sky-500");
        assert_eq!(tw_color("sky-500"), Color32::from_hex("#0ea5e9").unwrap());
        let mut el = Element::new("div");
        el.add_class("text-center");
        el.add_class("text-red-500");
        el.add_class("text-lg");
        assert_eq!(current(Framework::Tailwind, &TAILWIND[0].groups[3], "", &el).as_deref(), Some("center"));
        assert_eq!(current(Framework::Tailwind, &TAILWIND[2].groups[2], "", &el).as_deref(), Some("red-500"));
        assert_eq!(current(Framework::Tailwind, &TAILWIND[2].groups[0], "", &el).as_deref(), Some("lg"));
    }
}
