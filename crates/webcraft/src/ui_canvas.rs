//! The design canvas: renders the page at the chosen device size and handles selection,
//! hover, drag & drop, context menus and in-place text editing.

use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, FontId, Key, KeyboardShortcut, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use webcraft_core::dom::NodeId;
use webcraft_core::page::InsertPosition;

use crate::app::{DragPayload, LayoutKey, WebCraftApp};
use crate::layout::{layout_document, scale_style, Layout, LayoutParams};
use crate::paint::paint_layout;

pub const ACCENT: Color32 = Color32::from_rgb(76, 125, 255);
const HOVER: Color32 = Color32::from_rgb(120, 170, 255);
const MARGIN_TINT: Color32 = Color32::from_rgba_premultiplied(120, 80, 20, 70);
const PADDING_TINT: Color32 = Color32::from_rgba_premultiplied(40, 110, 40, 70);

impl WebCraftApp {
    pub fn ensure_layout(&mut self, ctx: &egui::Context) -> Arc<Layout> {
        let (vw, vh) = self.viewport();
        let zoom = self.zoom;
        let key = LayoutKey {
            revision: self.ps_ref().page.revision(),
            viewport: self.viewport_key(),
            zoom: zoom.to_bits(),
            images: self.images.generation,
        };
        if let Some((k, l)) = &self.ps_ref().layout {
            if k.revision == key.revision && k.viewport == key.viewport && k.zoom == key.zoom && k.images == key.images {
                return l.clone();
            }
        }
        let styles = self.computed_styles();
        let mut scaled = (*styles).clone();
        for s in scaled.values_mut() {
            scale_style(s, zoom);
        }
        let base = self.ps_ref().page.base_dir().or_else(|| self.project_root.clone());
        self.images.set_base(base);
        let params = LayoutParams { viewport: vec2(vw, vh), zoom };
        let images = &mut self.images;
        let doc = &self.pages[self.active].page.doc;
        let layout = Arc::new(ctx.fonts(|f| layout_document(doc, &scaled, f, images, &params)));
        let key = LayoutKey { images: self.images.generation, ..key };
        self.ps().layout = Some((key, layout.clone()));
        layout
    }

    /// Computes where a dragged element would land.
    fn drop_target(&self, layout: &Layout, p: Pos2, dragged: Option<NodeId>) -> Option<(NodeId, InsertPosition, Rect)> {
        let page = &self.ps_ref().page;
        let doc = &page.doc;
        let hit = layout.hit(p);
        let (node, rect, inline, horizontal_parent) = match hit {
            Some(h) => {
                let parent_h = doc.parent(h.node).and_then(|par| layout.box_of(par)).map_or(false, |b| b.horizontal_children);
                (h.node, h.rect, h.inline, parent_h)
            }
            None => {
                let body = doc.body()?;
                let r = layout.box_of(body)?.rect;
                (body, r, false, false)
            }
        };
        let node = if doc.tag(node) == Some("html") { doc.body()? } else { node };
        if let Some(d) = dragged {
            if doc.is_ancestor_of(d, node) {
                return None;
            }
        }
        let tag = doc.tag(node).unwrap_or("");
        let structural = matches!(tag, "body" | "html" | "head");
        let text_like = doc.has_only_inline_content(node) && !doc.text_content(node).trim().is_empty();
        let can_inside = page.can_place(dragged, node, InsertPosition::Inside) && !text_like && !inline;
        let horizontal = horizontal_parent || inline;
        let f = if horizontal { (p.x - rect.min.x) / rect.width().max(1.0) } else { (p.y - rect.min.y) / rect.height().max(1.0) };
        let pos = if structural {
            InsertPosition::Inside
        } else if can_inside {
            if f < 0.25 {
                InsertPosition::Before
            } else if f > 0.75 {
                InsertPosition::After
            } else {
                InsertPosition::Inside
            }
        } else if f < 0.5 {
            InsertPosition::Before
        } else {
            InsertPosition::After
        };
        if !page.can_place(dragged, node, pos) {
            return None;
        }
        Some((node, pos, rect))
    }

    pub fn canvas_ui(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let (vw, _vh) = self.viewport();
        if self.fit {
            let avail = ui.available_width();
            if avail > 200.0 {
                let z = ((avail - 60.0) / vw).clamp(0.25, 1.0);
                // Avoid relayout for sub-pixel changes.
                if (z - self.zoom).abs() > 0.004 {
                    self.zoom = z;
                }
            }
        }
        let layout = self.ensure_layout(&ctx);
        let margin = 28.0;
        let scroll_to = if self.ps_ref().scroll_to_selection {
            self.ps().scroll_to_selection = false;
            self.selected().and_then(|s| layout.box_of(s).map(|b| b.rect))
        } else {
            None
        };

        egui::ScrollArea::both().auto_shrink([false, false]).id_salt(("canvas", self.active)).show(ui, |ui| {
            let avail = ui.available_size();
            let page_size = layout.size;
            let total = vec2((page_size.x + 2.0 * margin).max(avail.x), (page_size.y + 2.0 * margin).max(avail.y));
            let (rect, response) = ui.allocate_exact_size(total, Sense::click_and_drag());
            let origin = pos2(rect.min.x + ((total.x - page_size.x) / 2.0).max(margin), rect.min.y + margin);
            let page_rect = Rect::from_min_size(origin, page_size);
            let painter = ui.painter_at(rect);

            if let Some(r) = scroll_to {
                ui.scroll_to_rect(r.translate(origin.to_vec2()), Some(egui::Align::Center));
            }

            // Page.
            painter.add(egui::epaint::Shadow { offset: [0, 4], blur: 18, spread: 0, color: Color32::from_black_alpha(70) }.as_shape(page_rect, 0.0));
            painter.rect_filled(page_rect, 0.0, layout.page_bg);
            let page_painter = painter.with_clip_rect(page_rect.intersect(painter.clip_rect()));
            self.canvas_rect = Some(page_rect.intersect(painter.clip_rect()));
            paint_layout(&page_painter, &layout, origin.to_vec2(), &mut self.images);
            // Device label.
            painter.text(
                page_rect.left_top() - vec2(0.0, 6.0),
                Align2::LEFT_BOTTOM,
                format!("{} · {}px", self.device.name, vw),
                FontId::proportional(11.0),
                ui.visuals().weak_text_color(),
            );

            let to_page = |p: Pos2| pos2(p.x - origin.x, p.y - origin.y);
            let to_screen = |r: Rect| r.translate(origin.to_vec2());

            if self.show_outlines {
                for b in &layout.boxes {
                    if !b.inline {
                        page_painter.rect_stroke(to_screen(b.rect), 0.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 140, 200, 90)), StrokeKind::Inside);
                    }
                }
            }

            // Components and editable areas.
            {
                let doc = &self.ps_ref().page.doc;
                for b in &layout.boxes {
                    if b.inline {
                        continue;
                    }
                    let Some(el) = doc.element(b.node) else { continue };
                    let color = if el.attr(webcraft_core::components::COMPONENT_ATTR).is_some() {
                        crate::components_ui::COMPONENT_COLOR
                    } else if el.attr(webcraft_core::components::EDITABLE_ATTR).is_some() {
                        crate::components_ui::EDITABLE_COLOR
                    } else {
                        continue;
                    };
                    page_painter.rect_stroke(to_screen(b.rect), 0.0, Stroke::new(1.0_f32, color.gamma_multiply(0.7)), StrokeKind::Inside);
                }
            }

            // Hover.
            let pointer = ctx.pointer_hover_pos().filter(|p| rect.contains(*p) && ui.clip_rect().contains(*p));
            let hovered = pointer.and_then(|p| layout.hit(to_page(p))).map(|h| h.node);
            self.ps().hovered = hovered;

            let dragging = egui::DragAndDrop::payload::<DragPayload>(&ctx);
            if dragging.is_none() {
                if let Some(h) = hovered.filter(|h| Some(*h) != self.selected()) {
                    if let Some(b) = layout.box_of(h) {
                        let r = to_screen(b.rect);
                        page_painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, HOVER), StrokeKind::Outside);
                        let label = self.ps_ref().page.doc.label(h);
                        badge(&painter, r, &label, HOVER.gamma_multiply(0.85));
                    }
                }
            }

            // Selection with box model.
            if let Some(sel) = self.selected() {
                if let Some(b) = layout.box_of(sel) {
                    let r = to_screen(b.rect);
                    let m = b.margin;
                    let mrect = Rect::from_min_max(pos2(r.min.x - m[3], r.min.y - m[0]), pos2(r.max.x + m[1], r.max.y + m[2]));
                    let bw = b.border;
                    let prect = Rect::from_min_max(pos2(r.min.x + bw[3], r.min.y + bw[0]), pos2(r.max.x - bw[1], r.max.y - bw[2]));
                    let p = b.padding;
                    let crect = Rect::from_min_max(pos2(prect.min.x + p[3], prect.min.y + p[0]), pos2(prect.max.x - p[1], prect.max.y - p[2]));
                    if !b.inline {
                        ring(&page_painter, mrect, r, MARGIN_TINT);
                        ring(&page_painter, prect, crect, PADDING_TINT);
                    }
                    page_painter.rect_stroke(r, 0.0, Stroke::new(2.0_f32, ACCENT), StrokeKind::Outside);
                    let label = format!("{}  {}×{}", self.ps_ref().page.doc.label(sel), (b.rect.width() / self.zoom).round(), (b.rect.height() / self.zoom).round());
                    badge(&painter, r, &label, ACCENT);
                }
            }

            // Drag & drop.
            if let (Some(payload), Some(p)) = (dragging.as_deref().copied(), pointer) {
                let dragged = if let DragPayload::Node(n) = payload { Some(n) } else { None };
                if let Some((target, pos, trect)) = self.drop_target(&layout, to_page(p), dragged) {
                    let r = to_screen(trect);
                    let horizontal = {
                        let doc = &self.ps_ref().page.doc;
                        doc.parent(target).and_then(|par| layout.box_of(par)).map_or(false, |b| b.horizontal_children)
                            || layout.box_of(target).map_or(false, |b| b.inline)
                    };
                    let stroke = Stroke::new(3.0_f32, Color32::from_rgb(255, 140, 0));
                    match pos {
                        InsertPosition::Before if horizontal => {
                            painter.line_segment([r.left_top(), r.left_bottom()], stroke);
                        }
                        InsertPosition::After if horizontal => {
                            painter.line_segment([r.right_top(), r.right_bottom()], stroke);
                        }
                        InsertPosition::Before => {
                            painter.line_segment([r.left_top(), r.right_top()], stroke);
                        }
                        InsertPosition::After => {
                            painter.line_segment([r.left_bottom(), r.right_bottom()], stroke);
                        }
                        _ => {
                            painter.rect_stroke(r, 0.0, Stroke::new(2.0_f32, Color32::from_rgb(255, 140, 0)), StrokeKind::Inside);
                            painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 140, 0, 24));
                        }
                    }
                    let what = match pos {
                        InsertPosition::Before => "before",
                        InsertPosition::After => "after",
                        _ => "inside",
                    };
                    badge(&painter, r, &format!("{what} {}", self.ps_ref().page.doc.label(target)), Color32::from_rgb(230, 120, 0));
                    if ctx.input(|i| i.pointer.any_released()) {
                        egui::DragAndDrop::clear_payload(&ctx);
                        self.handle_drop(payload, target, pos);
                    }
                }
            }

            // Clicks.
            if response.clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    let hit = layout.hit(to_page(p)).map(|h| h.node);
                    if self.inline_edit.is_some() {
                        self.commit_inline_edit();
                    }
                    self.select(hit);
                }
            }
            if response.double_clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    if let Some(h) = layout.hit(to_page(p)) {
                        let (node, r) = (h.node, h.rect);
                        self.select(Some(node));
                        self.start_inline_edit(node, r);
                    }
                }
            }
            if response.secondary_clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    let hit = layout.hit(to_page(p)).map(|h| h.node);
                    self.select(hit);
                    self.context_node = hit;
                }
            }
            if response.drag_started() {
                if let Some(p) = response.interact_pointer_pos() {
                    if let Some(h) = layout.hit(to_page(p)) {
                        let node = h.node;
                        let doc = &self.ps_ref().page.doc;
                        if !matches!(doc.tag(node), Some("html" | "body" | "head")) {
                            self.select(Some(node));
                            egui::DragAndDrop::set_payload(&ctx, DragPayload::Node(node));
                        }
                    }
                }
            }
            response.context_menu(|ui| {
                let node = self.context_node;
                if let Some(n) = node {
                    ui.label(egui::RichText::new(self.ps_ref().page.doc.label(n)).strong());
                    ui.separator();
                }
                let extras = self.menu_extras();
                let comp = node.map(|n| crate::ui_tree::CompInfo::of(&self.ps_ref().page.doc, n)).unwrap_or_default();
                if let Some(cmd) = crate::ui_tree::element_commands(ui, node.is_some(), &extras, &comp) {
                    if let Some(n) = node {
                        self.apply_command(cmd, n);
                    }
                }
            });

            // In-place text editing.
            if let Some(ed) = &self.inline_edit {
                if let Some(b) = layout.box_of(ed.node) {
                    let r = to_screen(b.rect);
                    if let Some(ed) = &mut self.inline_edit {
                        ed.rect = r;
                    }
                }
            }
        });

        self.inline_edit_ui(&ctx);
    }

    fn inline_edit_ui(&mut self, ctx: &egui::Context) {
        let Some(ed) = &mut self.inline_edit else { return };
        let mut commit = false;
        let mut cancel = false;
        let width = ed.rect.width().max(260.0);
        egui::Area::new(egui::Id::new("inline_edit"))
            .fixed_pos(ed.rect.left_top())
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    ui.label(egui::RichText::new("Edit text (HTML allowed) · Enter = apply · Shift+Enter = new line · Esc = cancel").small().weak());
                    let te = egui::TextEdit::multiline(&mut ed.text)
                        .desired_width(width)
                        .desired_rows(2)
                        .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter));
                    let resp = ui.add(te);
                    if ed.focus {
                        resp.request_focus();
                        ed.focus = false;
                    }
                    if resp.has_focus() || resp.lost_focus() {
                        if ui.input(|i| i.key_pressed(Key::Escape)) {
                            cancel = true;
                        } else if ui.input(|i| i.key_pressed(Key::Enter) && !i.modifiers.shift) {
                            commit = true;
                        }
                    }
                    ui.horizontal(|ui| {
                        if ui.button("Apply").clicked() {
                            commit = true;
                        }
                        if ui.button("Cancel").clicked() {
                            cancel = true;
                        }
                    });
                });
            });
        if cancel {
            self.inline_edit = None;
        } else if commit {
            if let Some(ed) = &mut self.inline_edit {
                ed.text = ed.text.trim_end_matches('\n').to_string();
            }
            self.commit_inline_edit();
        }
    }
}

/// Paints the area between `outer` and `inner`.
fn ring(p: &egui::Painter, outer: Rect, inner: Rect, color: Color32) {
    if outer.width() <= 0.0 || outer.height() <= 0.0 {
        return;
    }
    let pieces = [
        Rect::from_min_max(outer.min, pos2(outer.max.x, inner.min.y)),
        Rect::from_min_max(pos2(outer.min.x, inner.max.y), outer.max),
        Rect::from_min_max(pos2(outer.min.x, inner.min.y), pos2(inner.min.x, inner.max.y)),
        Rect::from_min_max(pos2(inner.max.x, inner.min.y), pos2(outer.max.x, inner.max.y)),
    ];
    for r in pieces {
        if r.width() > 0.0 && r.height() > 0.0 {
            p.rect_filled(r, 0.0, color);
        }
    }
}

/// Small label above a rect.
pub fn badge(p: &egui::Painter, r: Rect, text: &str, color: Color32) {
    let font = FontId::proportional(11.0);
    let galley = p.layout_no_wrap(text.to_string(), font, Color32::WHITE);
    let size = galley.size() + vec2(8.0, 4.0);
    let mut pos = pos2(r.min.x, r.min.y - size.y);
    if pos.y < p.clip_rect().min.y {
        pos.y = r.min.y;
    }
    let br = Rect::from_min_size(pos, size);
    p.rect_filled(br, 2.0, color);
    p.galley(br.min + vec2(4.0, 2.0), galley, Color32::WHITE);
}
