//! The DOM tree panel and shared element commands.

use egui::{pos2, vec2, Align, Color32, FontId, Rect, RichText, Sense, Stroke, Ui};
use webbouw_core::dom::{Document, NodeId, NodeKind};
use webbouw_core::page::InsertPosition;

use crate::app::{DragPayload, WebbouwApp};
pub use crate::components_ui::CompInfo;
use crate::ui_canvas::ACCENT;

#[derive(Clone, Copy, Debug)]
pub enum ElementCommand {
    SelectParent,
    EditText,
    Cut,
    Copy,
    PasteInside,
    PasteAfter,
    Duplicate,
    Delete,
    MoveUp,
    MoveDown,
    Wrap(&'static str),
    Unwrap,
    ChangeTag(&'static str),
    SplitParent,
    MergeSelectedInto,
    ToggleHidden,
    SaveAsBlock,
    /// Run saved AI prompt `n` on the element.
    AskAi(usize),
    /// Open the AI panel to ask about the element.
    AskAiCustom,
    MakeComponent,
    UpdateComponent,
    RevertComponent,
    DetachComponent,
    ToggleEditable,
}

/// Extra, state-dependent entries for the element menu.
#[derive(Default, Clone)]
pub struct MenuExtras {
    /// Names of the saved AI prompts; empty when the AI assistant is off.
    pub ai_prompts: Vec<String>,
    pub ai_enabled: bool,
    /// How many elements are selected.
    pub selected: usize,
    /// The element is hidden on the canvas.
    pub hidden: bool,
}

/// Shows element commands in a menu; returns the chosen one.
pub fn element_commands(ui: &mut Ui, enabled: bool, extras: &MenuExtras, comp: &CompInfo) -> Option<ElementCommand> {
    use ElementCommand::*;
    let mut out = None;
    ui.add_enabled_ui(enabled, |ui| {
        let items: &[(&str, ElementCommand)] = &[
            ("Select parent\tEsc", SelectParent),
            ("Edit text\tEnter", EditText),
        ];
        let items2: &[(&str, ElementCommand)] = &[
            ("Cut\tCtrl+X", Cut),
            ("Copy\tCtrl+C", Copy),
            ("Paste inside", PasteInside),
            ("Paste after", PasteAfter),
            ("Duplicate\tCtrl+D", Duplicate),
            ("Delete\tDel", Delete),
        ];
        let items3: &[(&str, ElementCommand)] = &[("Move up\tAlt+↑", MoveUp), ("Move down\tAlt+↓", MoveDown)];
        for (i, group) in [items, items2, items3].into_iter().enumerate() {
            if i > 0 {
                ui.separator();
            }
            for (label, cmd) in group {
                if ui.add(crate::app::mbtn(label)).clicked() {
                    out = Some(*cmd);
                    ui.close_menu();
                }
            }
        }
        ui.menu_button("Wrap in", |ui| {
            for tag in ["div", "section", "a", "span", "header", "footer", "article", "li"] {
                if ui.button(format!("<{tag}>")).clicked() {
                    out = Some(Wrap(tag));
                    ui.close_menu();
                }
            }
        });
        if ui.button("Unwrap (keep children)").clicked() {
            out = Some(Unwrap);
            ui.close_menu();
        }
        ui.menu_button("Change tag to", |ui| {
            for tag in ["div", "section", "article", "header", "footer", "nav", "aside", "main", "p", "h1", "h2", "h3", "h4", "span", "a", "button", "li", "blockquote"] {
                if ui.button(format!("<{tag}>")).clicked() {
                    out = Some(ChangeTag(tag));
                    ui.close_menu();
                }
            }
        });
        if ui.button("Split parent here").on_hover_text("This element and the ones after it move into a copy of the parent").clicked() {
            out = Some(SplitParent);
            ui.close_menu();
        }
        let merge = ui.add_enabled(extras.selected > 1, egui::Button::new("Move selected into this"));
        if merge.on_hover_text("Select elements with Ctrl+click first; they are moved to the end of this element").clicked() {
            out = Some(MergeSelectedInto);
            ui.close_menu();
        }
        let label = if extras.hidden { "Show on canvas" } else { "Hide on canvas" };
        if ui.button(label).on_hover_text("Only in Webbouw, to get it out of the way; the page is not changed").clicked() {
            out = Some(ToggleHidden);
            ui.close_menu();
        }
        ui.separator();
        if ui.button("Save as block…").on_hover_text("Reuse it from the library in any project").clicked() {
            out = Some(SaveAsBlock);
            ui.close_menu();
        }
        ui.menu_button("♦ Component", |ui| {
            let mut item = |ui: &mut Ui, label: &str, hint: &str, cmd: ElementCommand| {
                if ui.button(label).on_hover_text(hint).clicked() {
                    out = Some(cmd);
                    ui.close_menu();
                }
            };
            match &comp.instance {
                Some(name) => {
                    item(ui, &format!("Update all “{name}” copies from this one"), "Make this copy the component and update every page", UpdateComponent);
                    item(ui, "Revert this copy", "Throw away changes to this copy (editable areas are kept)", RevertComponent);
                    item(ui, "Detach from component", "Keep this copy as plain HTML", DetachComponent);
                }
                None => item(ui, "Create component…", "Reuse this element on many pages and edit all copies at once", MakeComponent),
            }
            if comp.can_mark {
                ui.separator();
                if comp.editable {
                    item(ui, "Remove editable area", "Content here follows the component or master page again", ToggleEditable);
                } else {
                    item(ui, "Make editable area", "In a component: each copy keeps its own content here.\nOn a page: the page becomes a master page; pages made from it fill this area themselves.", ToggleEditable);
                }
            }
        });
        if extras.ai_enabled {
            ui.menu_button("✨ Ask AI", |ui| {
                for (i, name) in extras.ai_prompts.iter().enumerate() {
                    if ui.button(name).clicked() {
                        out = Some(AskAi(i));
                        ui.close_menu();
                    }
                }
                ui.separator();
                if ui.button("Ask something else…").clicked() {
                    out = Some(AskAiCustom);
                    ui.close_menu();
                }
            });
        }
    });
    out
}

impl WebbouwApp {
    pub fn apply_command(&mut self, cmd: ElementCommand, id: NodeId) {
        use ElementCommand::*;
        if !self.ps_ref().page.doc.exists(id) {
            return;
        }
        match cmd {
            SelectParent => {
                let doc = &self.ps_ref().page.doc;
                let p = doc.parent(id).filter(|p| doc.is_element(*p));
                if p.is_some() {
                    self.select(p);
                }
            }
            EditText => {
                let rect = self.ps_ref().layout.as_ref().and_then(|(_, l)| l.box_of(id).map(|b| b.rect));
                if let Some(r) = rect {
                    self.start_inline_edit(id, r);
                }
            }
            Cut => self.cut(id),
            Copy => self.copy(id),
            PasteInside | PasteAfter => {
                if let Some(c) = self.clipboard.clone() {
                    let pos = if matches!(cmd, PasteInside) { InsertPosition::Inside } else { InsertPosition::After };
                    if self.ps_ref().page.can_place(None, id, pos) {
                        self.page().checkpoint("Paste");
                        let ids = self.page().insert_html(&c, id, pos);
                        if let Some(f) = ids.first() {
                            self.select(Some(*f));
                        }
                    }
                } else {
                    self.set_status("Clipboard is empty");
                }
            }
            Duplicate => {
                let n = self.take_repeat();
                self.duplicate_selected(id, n);
            }
            Delete => self.delete_selected(id),
            ChangeTag(tag) => self.change_tag(id, tag),
            SplitParent => self.split_parent(id),
            MergeSelectedInto => self.merge_selected_into(id),
            ToggleHidden => self.toggle_hidden(id),
            MoveUp => self.move_sibling(id, true),
            MoveDown => self.move_sibling(id, false),
            Wrap(tag) => self.wrap(id, tag),
            Unwrap => self.unwrap(id),
            SaveAsBlock => self.start_save_block(id),
            AskAi(i) => {
                self.select(Some(id));
                self.ai_run_saved_prompt(i);
            }
            AskAiCustom => {
                self.select(Some(id));
                self.ai.focus_input();
            }
            MakeComponent => self.start_create_component(id),
            UpdateComponent => self.update_component_from(id),
            RevertComponent => self.revert_instance(id),
            DetachComponent => self.detach_instance(id),
            ToggleEditable => self.toggle_editable(id),
        }
    }

    pub fn tree_ui(&mut self, ui: &mut Ui) {
        let mut actions = TreeActions::default();
        let selected = self.selected();
        let scroll = std::mem::take(&mut self.ps().scroll_to_selection_tree);
        let hovered_canvas = self.ps_ref().hovered;
        let extras = self.menu_extras();
        egui::ScrollArea::both().auto_shrink([false, false]).id_salt(("tree", self.active)).show(ui, |ui| {
            let ps = self.ps_ref();
            let doc = &ps.page.doc;
            let ctx = TreeCtx { doc, expanded: &ps.expanded, selected, extra: &ps.extra, hidden: &ps.hidden, hovered: hovered_canvas, scroll, extras: &extras };
            for c in doc.children(doc.root()).to_vec() {
                if doc.is_element(c) {
                    tree_node(ui, &ctx, c, 0, &mut actions);
                }
            }
            ui.add_space(40.0);
        });
        if let Some(t) = actions.toggle {
            let ps = self.ps();
            if !ps.expanded.remove(&t) {
                ps.expanded.insert(t);
            }
        }
        if let Some(s) = actions.select {
            let m = ui.input(|i| i.modifiers);
            if m.command {
                self.ps().toggle_selected(s);
            } else if m.shift && selected.is_some() {
                self.select_range(selected.unwrap(), s);
            } else {
                self.select(Some(s));
            }
            self.ps().scroll_to_selection = true;
        }
        if let Some(h) = actions.hover {
            self.ps().hovered = Some(h);
        }
        if let Some((payload, target, pos)) = actions.drop {
            let copy = ui.input(|i| i.modifiers.alt);
            self.handle_drop(payload, target, pos, copy);
        }
        if let Some((cmd, id)) = actions.command {
            self.apply_command(cmd, id);
        }
    }
}

#[derive(Default)]
struct TreeActions {
    toggle: Option<NodeId>,
    select: Option<NodeId>,
    hover: Option<NodeId>,
    drop: Option<(DragPayload, NodeId, InsertPosition)>,
    command: Option<(ElementCommand, NodeId)>,
}

struct TreeCtx<'a> {
    doc: &'a Document,
    expanded: &'a std::collections::HashSet<NodeId>,
    selected: Option<NodeId>,
    extra: &'a [NodeId],
    hidden: &'a std::collections::HashSet<NodeId>,
    hovered: Option<NodeId>,
    scroll: bool,
    extras: &'a MenuExtras,
}

const ROW_H: f32 = 20.0;
const INDENT: f32 = 14.0;

fn tree_node(ui: &mut Ui, cx: &TreeCtx, id: NodeId, depth: usize, actions: &mut TreeActions) {
    let doc = cx.doc;
    let Some(el) = doc.element(id) else { return };
    let kids: Vec<NodeId> = doc
        .children(id)
        .iter()
        .copied()
        .filter(|c| match &doc.node(*c).kind {
            NodeKind::Element(_) => true,
            NodeKind::Text(t) => !t.trim().is_empty(),
            _ => false,
        })
        .collect();
    let has_kids = kids.iter().any(|c| doc.is_element(*c)) || (kids.len() > 1);
    let expanded = cx.expanded.contains(&id);
    let width = ui.available_width().max(180.0);
    let (rect, resp) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::click_and_drag());
    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    let is_sel = cx.selected == Some(id);
    if !is_sel && cx.extra.contains(&id) {
        painter.rect_filled(rect, 2.0, ACCENT.gamma_multiply(0.28));
    }
    if is_sel {
        painter.rect_filled(rect, 2.0, ACCENT.gamma_multiply(0.45));
        if cx.scroll {
            ui.scroll_to_rect(rect, Some(Align::Center));
        }
    } else if resp.hovered() || cx.hovered == Some(id) {
        painter.rect_filled(rect, 2.0, visuals.widgets.hovered.bg_fill.gamma_multiply(0.6));
    }
    let x0 = rect.min.x + 4.0 + depth as f32 * INDENT;
    let toggle_rect = Rect::from_min_size(pos2(x0, rect.min.y), vec2(14.0, ROW_H));
    if has_kids {
        let tri = if expanded { "▼" } else { "►" };
        painter.text(toggle_rect.center(), egui::Align2::CENTER_CENTER, tri, FontId::proportional(9.0), visuals.weak_text_color());
    }
    // Label: tag, #id, .classes, text preview.
    let mut job = egui::text::LayoutJob::default();
    let tag_color = if visuals.dark_mode { Color32::from_rgb(130, 180, 255) } else { Color32::from_rgb(20, 80, 180) };
    let id_color = if visuals.dark_mode { Color32::from_rgb(255, 190, 120) } else { Color32::from_rgb(170, 90, 0) };
    let cls_color = if visuals.dark_mode { Color32::from_rgb(160, 220, 160) } else { Color32::from_rgb(30, 120, 40) };
    let font = FontId::proportional(13.0);
    if el.attr(webbouw_core::components::COMPONENT_ATTR).is_some() {
        job.append("♦ ", 0.0, egui::TextFormat::simple(font.clone(), crate::components_ui::COMPONENT_COLOR));
    }
    if el.attr(webbouw_core::components::EDITABLE_ATTR).is_some() {
        job.append("✏ ", 0.0, egui::TextFormat::simple(font.clone(), crate::components_ui::EDITABLE_COLOR));
    }
    job.append(&el.tag, 0.0, egui::TextFormat::simple(font.clone(), tag_color));
    if let Some(i) = el.id() {
        job.append(&format!("#{i}"), 0.0, egui::TextFormat::simple(font.clone(), id_color));
    }
    for c in el.classes() {
        job.append(&format!(".{c}"), 0.0, egui::TextFormat::simple(font.clone(), cls_color));
    }
    if !has_kids || !expanded {
        let text = doc.text_content(id);
        let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() && !matches!(el.tag.as_str(), "style" | "script") {
            let short: String = t.chars().take(40).collect();
            job.append(&format!("  {short}"), 0.0, egui::TextFormat::simple(FontId::proportional(12.0), visuals.weak_text_color()));
        }
    }
    if cx.hidden.contains(&id) {
        job.append("  (hidden)", 0.0, egui::TextFormat::simple(FontId::proportional(11.0), visuals.weak_text_color()));
        for s in &mut job.sections {
            s.format.color = s.format.color.gamma_multiply(0.5);
        }
    }
    let galley = ui.fonts(|f| f.layout_job(job));
    painter.galley(pos2(x0 + 16.0, rect.center().y - galley.size().y / 2.0), galley, visuals.text_color());

    if resp.hovered() {
        actions.hover = Some(id);
    }
    if resp.clicked() {
        let on_toggle = resp.interact_pointer_pos().is_some_and(|p| toggle_rect.contains(p));
        if on_toggle && has_kids {
            actions.toggle = Some(id);
        } else {
            actions.select = Some(id);
        }
    }
    if resp.double_clicked() && has_kids {
        actions.toggle = Some(id);
    }
    if resp.secondary_clicked() && cx.selected != Some(id) && !cx.extra.contains(&id) {
        actions.select = Some(id);
    }
    resp.context_menu(|ui| {
        ui.label(RichText::new(doc.label(id)).strong());
        ui.separator();
        let comp = CompInfo::of(doc, id);
        let extras = MenuExtras { hidden: cx.hidden.contains(&id), ..cx.extras.clone() };
        if let Some(cmd) = element_commands(ui, true, &extras, &comp) {
            actions.command = Some((cmd, id));
        }
    });
    let structural = matches!(el.tag.as_str(), "html" | "head" | "body");
    if resp.drag_started() && !structural {
        egui::DragAndDrop::set_payload(ui.ctx(), DragPayload::Node(id));
    }
    // Drop target.
    if let Some(payload) = resp.dnd_hover_payload::<DragPayload>() {
        if let Some(p) = ui.ctx().pointer_hover_pos() {
            let f = (p.y - rect.min.y) / rect.height();
            let can_inside = !webbouw_core::dom::is_void(&el.tag) && !matches!(el.tag.as_str(), "head" | "style" | "script" | "title");
            let pos = if structural {
                InsertPosition::Inside
            } else if f < 0.3 {
                InsertPosition::Before
            } else if f > 0.7 || !can_inside {
                if f > 0.5 || !can_inside { InsertPosition::After } else { InsertPosition::Before }
            } else {
                InsertPosition::Inside
            };
            let valid = match *payload {
                DragPayload::Node(n) => !doc.is_ancestor_of(n, id),
                DragPayload::Block(_) | DragPayload::MyBlock(_) | DragPayload::Component(_) | DragPayload::Asset(_) => true,
            };
            if valid {
                let stroke = Stroke::new(2.0_f32, Color32::from_rgb(255, 140, 0));
                let lx = x0 + 14.0;
                match pos {
                    InsertPosition::Before => {
                        ui.painter().line_segment([pos2(lx, rect.min.y), pos2(rect.max.x, rect.min.y)], stroke);
                    }
                    InsertPosition::After => {
                        ui.painter().line_segment([pos2(lx, rect.max.y), pos2(rect.max.x, rect.max.y)], stroke);
                    }
                    _ => {
                        ui.painter().rect_stroke(rect, 2.0, stroke, egui::StrokeKind::Inside);
                    }
                }
                if ui.input(|i| i.pointer.any_released()) {
                    egui::DragAndDrop::clear_payload(ui.ctx());
                    actions.drop = Some((*payload, id, pos));
                }
            }
        }
    }

    if expanded {
        for c in kids {
            match &doc.node(c).kind {
                NodeKind::Element(_) => tree_node(ui, cx, c, depth + 1, actions),
                NodeKind::Text(t) => {
                    let (r, _) = ui.allocate_exact_size(vec2(width, 18.0), Sense::hover());
                    let short: String = t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(48).collect();
                    ui.painter_at(r).text(
                        pos2(r.min.x + 4.0 + (depth + 1) as f32 * INDENT + 16.0, r.center().y),
                        egui::Align2::LEFT_CENTER,
                        format!("“{short}”"),
                        FontId::proportional(12.0),
                        ui.visuals().weak_text_color(),
                    );
                }
                _ => {}
            }
        }
    }
}
