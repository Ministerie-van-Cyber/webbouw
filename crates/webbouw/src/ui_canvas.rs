//! The design canvas: renders the page at the chosen device size and handles selection,
//! hover, drag & drop, context menus and in-place text editing.

use std::sync::Arc;

use egui::{pos2, vec2, Align2, Color32, FontId, Key, KeyboardShortcut, Modifiers, Pos2, Rect, Sense, Stroke, StrokeKind, Ui};
use webbouw_core::dom::NodeId;
use webbouw_core::page::InsertPosition;

use crate::app::{DragPayload, LayoutKey, WebbouwApp};
use crate::layout::{layout_document, scale_style, Layout, LayoutParams};
use crate::paint::{paint_layout, paint_screen_overlay};

pub const ACCENT: Color32 = Color32::from_rgb(76, 125, 255);
const HOVER: Color32 = Color32::from_rgb(120, 170, 255);
const MARGIN_TINT: Color32 = Color32::from_rgba_premultiplied(120, 80, 20, 70);
const PADDING_TINT: Color32 = Color32::from_rgba_premultiplied(40, 110, 40, 70);

impl WebbouwApp {
    pub fn ensure_layout(&mut self, ctx: &egui::Context) -> Arc<Layout> {
        let (vw, vh) = self.viewport();
        let zoom = self.zoom;
        self.layout_at(ctx, (vw, vh), zoom, false)
    }

    /// Lays the active page out at a viewport size and zoom; `side` selects the side view's cache.
    pub fn layout_at(&mut self, ctx: &egui::Context, (vw, vh): (f32, f32), zoom: f32, side: bool) -> Arc<Layout> {
        let key = LayoutKey {
            revision: self.ps_ref().page.revision(),
            viewport: (vw as u32, vh as u32),
            zoom: zoom.to_bits(),
            images: self.images.generation,
        };
        let cached = if side { &self.ps_ref().layout2 } else { &self.ps_ref().layout };
        if let Some((k, l)) = cached {
            if k.revision == key.revision && k.viewport == key.viewport && k.zoom == key.zoom && k.images == key.images {
                return l.clone();
            }
        }
        let styles = self.styles_at((vw, vh));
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
        if side {
            self.ps().layout2 = Some((key, layout.clone()));
        } else {
            self.ps().layout = Some((key, layout.clone()));
        }
        layout
    }

    pub fn canvas_ui(&mut self, ui: &mut Ui) {
        self.breakpoint_bar(ui);
        let Some(w2) = self.split_width else {
            self.main_canvas(ui);
            return;
        };
        let full = ui.available_rect_before_wrap();
        let pane = (w2 * 0.9 + 60.0).min(full.width() * 0.4).max(240.0).min(full.width() - 200.0).max(120.0);
        let left = Rect::from_min_max(full.min, pos2(full.max.x - pane - 3.0, full.max.y));
        let right = Rect::from_min_max(pos2(full.max.x - pane, full.min.y), full.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(left), |ui| {
            ui.set_clip_rect(left.intersect(ui.clip_rect()));
            self.main_canvas(ui)
        });
        ui.painter().vline(full.max.x - pane - 1.5, full.y_range(), ui.visuals().widgets.noninteractive.bg_stroke);
        ui.scope_builder(egui::UiBuilder::new().max_rect(right), |ui| {
            ui.set_clip_rect(right.intersect(ui.clip_rect()));
            self.side_view(ui, w2)
        });
    }

    /// The active page's breakpoints (cached per revision).
    pub fn page_breakpoints(&mut self) -> Vec<webbouw_core::css::Breakpoint> {
        let rev = self.ps_ref().page.revision();
        if let Some((r, i, b)) = &self.breakpoints {
            if *r == rev && *i == self.active {
                return b.clone();
            }
        }
        let mut b = webbouw_core::css::breakpoints(self.page().sheets().iter().map(|s| &s.sheet));
        if webbouw_core::tailwind::uses_tailwind(&self.ps_ref().page.doc) {
            // Tailwind's sm/md/lg/xl/2xl, also before any responsive class is used.
            for px in [640.0, 768.0, 1024.0, 1280.0, 1536.0] {
                if !b.iter().any(|x| x.px == px && x.min) {
                    b.push(webbouw_core::css::Breakpoint { px, min: true, rules: 0 });
                }
            }
            b.sort_by(|x, y| x.px.total_cmp(&y.px));
        }
        self.breakpoints = Some((rev, self.active, b.clone()));
        b
    }

    /// Shows the canvas at `width` (switching to a custom width).
    pub fn set_canvas_width(&mut self, width: f32) {
        let w = width.clamp(240.0, 2560.0).round();
        self.custom_width = w;
        self.device = crate::app::Device { name: "Custom", icon: "↔", width: w, height: 800.0 };
    }

    /// The strip above the canvas: the page's breakpoints and the side view switch.
    fn breakpoint_bar(&mut self, ui: &mut Ui) {
        let bps = self.page_breakpoints();
        let (vw, vh) = self.viewport();
        let mut set_width = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.label(egui::RichText::new("Breakpoints").small().weak());
            if bps.is_empty() {
                ui.label(egui::RichText::new("none – add rules “only when” a width applies in the Style panel").small().weak());
            }
            for b in &bps {
                let query = if b.min { format!("(min-width: {}px)", b.px) } else { format!("(max-width: {}px)", b.px) };
                let active = webbouw_core::css::media_matches(&query, vw, vh);
                let text = if b.min { format!("≥{}", b.px) } else { format!("≤{}", b.px) };
                let resp = ui
                    .selectable_label(active, egui::RichText::new(text).small())
                    .on_hover_text(format!("{query}\n{} rule{} · click to view the page at this width", b.rules, if b.rules == 1 { "" } else { "s" }));
                if resp.clicked() {
                    // Just inside the range the query covers.
                    set_width = Some(b.px.floor());
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let mut on = self.split_width.is_some();
                if ui.toggle_value(&mut on, egui::RichText::new("Side view").small()).on_hover_text("Show the page at a second width next to the canvas").changed() {
                    self.split_width = if on { Some(if vw > 500.0 { 375.0 } else { 1280.0 }) } else { None };
                }
            });
        });
        if let Some(w) = set_width {
            self.set_canvas_width(w);
        }
    }

    /// A second, smaller view of the page at another width: hover and click to select.
    fn side_view(&mut self, ui: &mut Ui, width: f32) {
        let ctx = ui.ctx().clone();
        let height = crate::app::DEVICES.iter().find(|d| d.width == width).map_or(800.0, |d| d.height);
        ui.horizontal(|ui| {
            egui::ComboBox::from_id_salt("side_width")
                .selected_text(egui::RichText::new(format!("{width}px")).small())
                .width(90.0)
                .show_ui(ui, |ui| {
                    for d in crate::app::DEVICES {
                        if ui.selectable_label(d.width == width, format!("{} {} ({}px)", d.icon, d.name, d.width)).clicked() {
                            self.split_width = Some(d.width);
                        }
                    }
                    for b in self.page_breakpoints() {
                        let w = b.px.floor();
                        if ui.selectable_label(w == width, format!("Breakpoint {w}px")).clicked() {
                            self.split_width = Some(w);
                        }
                    }
                });
            let name = crate::app::DEVICES.iter().find(|d| d.width == width).map_or("Custom", |d| d.name);
            ui.label(egui::RichText::new(name).small().weak());
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.small_button("×").on_hover_text("Close the side view").clicked() {
                    self.split_width = None;
                }
            });
        });
        let zoom = ((ui.available_width() - 32.0) / width).clamp(0.15, 1.0);
        let zoom = (zoom * 100.0).floor() / 100.0;
        let layout = self.layout_at(&ctx, (width, height), zoom, true);
        let sel = self.selected();
        let scroll_to = if sel != self.split_seen {
            self.split_seen = sel;
            sel.and_then(|s| layout.box_of(s).map(|b| b.rect))
        } else {
            None
        };
        let margin = 16.0;
        egui::ScrollArea::both().auto_shrink([false, false]).id_salt(("canvas2", self.active)).show(ui, |ui| {
            let avail = ui.available_size();
            let page_size = layout.size;
            let total = vec2((page_size.x + 2.0 * margin).max(avail.x), (page_size.y + 2.0 * margin).max(avail.y));
            let (rect, response) = ui.allocate_exact_size(total, Sense::click());
            let origin = pos2(rect.min.x + ((total.x - page_size.x) / 2.0).max(margin), rect.min.y + margin);
            let page_rect = Rect::from_min_size(origin, page_size);
            if let Some(r) = scroll_to {
                ui.scroll_to_rect(r.translate(origin.to_vec2()), Some(egui::Align::Center));
            }
            let painter = ui.painter_at(rect);
            painter.add(egui::epaint::Shadow { offset: [0, 3], blur: 12, spread: 0, color: Color32::from_black_alpha(60) }.as_shape(page_rect, 0.0));
            painter.rect_filled(page_rect, 0.0, layout.page_bg);
            let page_painter = painter.with_clip_rect(page_rect.intersect(painter.clip_rect()));
            let kf = self.show_screen_fx.then(|| self.keyframes());
            let fx = kf.as_ref().map(|k| crate::paint::Fx { time: ctx.input(|i| i.time), keyframes: k });
            paint_layout(&page_painter, &layout, origin.to_vec2(), &mut self.images, fx.as_ref());
            if fx.is_some() && layout.animated {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
            if self.show_screen_fx {
                let fx = self.screen_overlay((width, height));
                paint_screen_overlay(&page_painter, page_painter.clip_rect(), &fx, zoom);
            }
            let to_page = |p: Pos2| pos2(p.x - origin.x, p.y - origin.y);
            let to_screen = |r: Rect| r.translate(origin.to_vec2());
            let pointer = ctx.pointer_hover_pos().filter(|p| rect.contains(*p) && ui.clip_rect().contains(*p));
            let hovered = pointer.and_then(|p| layout.hit(to_page(p))).map(|h| h.node);
            if let Some(h) = hovered {
                self.ps().hovered = Some(h);
            }
            // Show what the main canvas hovers too.
            if let Some(h) = self.ps_ref().hovered.filter(|h| Some(*h) != sel) {
                if let Some(b) = layout.box_of(h) {
                    page_painter.rect_stroke(to_screen(b.rect), 0.0, Stroke::new(1.0_f32, HOVER), StrokeKind::Outside);
                }
            }
            if let Some(b) = sel.and_then(|s| layout.box_of(s)) {
                let r = to_screen(b.rect);
                page_painter.rect_stroke(r, 0.0, Stroke::new(2.0_f32, ACCENT), StrokeKind::Outside);
                badge(&painter, r, &format!("{}×{}", (b.rect.width() / zoom).round(), (b.rect.height() / zoom).round()), ACCENT);
            } else if let Some(s) = sel {
                if self.ps_ref().page.doc.exists(s) {
                    painter.text(page_rect.center_top() + vec2(0.0, 8.0), Align2::CENTER_TOP, "selection hidden at this width", FontId::proportional(11.0), ui.visuals().weak_text_color());
                }
            }
            if response.clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    let hit = layout.hit(to_page(p)).map(|h| h.node);
                    if self.inline_edit.is_some() {
                        self.commit_inline_edit();
                    }
                    self.select(hit);
                    self.split_seen = hit;
                    self.ps().scroll_to_selection = true;
                }
            }
        });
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
        // Over a row, flex or grid container but between its children (a gap, an empty
        // column): aim at the nearest child, so dropping between and into columns works.
        if layout.box_of(node).is_some_and(|b| b.horizontal_children) && !matches!(doc.tag(node), Some("body" | "html")) {
            if let Some(r) = self.column_target(layout, node, p, dragged) {
                return Some(r);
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

    /// The drop position among the children of a horizontal container, from the child
    /// nearest to `p`: inside it when it is empty, otherwise before or after it.
    fn column_target(&self, layout: &Layout, row: NodeId, p: Pos2, dragged: Option<NodeId>) -> Option<(NodeId, InsertPosition, Rect)> {
        let page = &self.ps_ref().page;
        let doc = &page.doc;
        let kids: Vec<(NodeId, Rect)> = doc.element_children(row).filter(|c| Some(*c) != dragged).filter_map(|c| layout.box_of(c).map(|b| (c, b.rect))).collect();
        // Rows wrap: a child on the pointer's line counts more than one beside it.
        let dist = |r: &Rect| {
            let dx = (r.min.x - p.x).max(p.x - r.max.x).max(0.0);
            let dy = (r.min.y - p.y).max(p.y - r.max.y).max(0.0);
            dx + dy * 4.0
        };
        let (child, rect) = kids.into_iter().min_by(|a, b| dist(&a.1).total_cmp(&dist(&b.1)))?;
        let empty = doc.children(child).iter().all(|c| !doc.is_element(*c) && doc.text_content(*c).trim().is_empty());
        if empty && rect.x_range().contains(p.x) && page.can_place(dragged, child, InsertPosition::Inside) {
            return Some((child, InsertPosition::Inside, rect));
        }
        let pos = if p.x < rect.center().x { InsertPosition::Before } else { InsertPosition::After };
        page.can_place(dragged, child, pos).then_some((child, pos, rect))
    }

    /// Grips on the right edge of a selected Bootstrap / Tailwind-grid column: drag one to
    /// set the column's width in twelfths, click it to pick a span.
    ///
    /// The blue grip edits the class that sets the width at the size the canvas shows. When
    /// that class belongs to a smaller breakpoint, a white grip below it sets a span for the
    /// current breakpoint only, so smaller screens keep theirs.
    fn column_handle(&mut self, ui: &mut Ui, layout: &Layout, painter: &egui::Painter, origin: egui::Vec2) {
        use webbouw_core::frameworks::{self, ColumnKind, Framework};
        let Some(sel) = self.selected() else { return };
        let doc = &self.ps_ref().page.doc;
        let Some(kind) = frameworks::column_kind(doc, sel) else { return };
        let (Some(col), Some(row)) = (layout.box_of(sel), doc.parent(sel).and_then(|p| layout.box_of(p))) else { return };
        let Some(el) = doc.element(sel).cloned() else { return };
        let col_r = col.rect.translate(origin);
        let row_r = row.rect.translate(origin);
        let inner_w = (row_r.width() - row.padding[1] - row.padding[3] - row.border[1] - row.border[3]).max(12.0);
        let unit = inner_w / 12.0;
        let vw = self.viewport().0;
        let fw = if kind == ColumnKind::Bootstrap { Framework::Bootstrap } else { Framework::Tailwind };
        let here = frameworks::breakpoint_at(fw, vw);
        let main_bp = frameworks::resize_breakpoint(&el, kind, vw);
        let current = frameworks::column_span(&el, kind, vw);
        let mut grips: Vec<(&'static str, bool)> = vec![(main_bp, true)];
        if main_bp != here {
            grips.push((here, false));
        }
        let h = col_r.height().max(24.0);
        let gh = (h * if grips.len() > 1 { 0.32 } else { 0.5 }).clamp(16.0, 60.0);
        let at = |bp: &str| if bp.is_empty() { "all widths".to_string() } else { format!("{bp} and up") };
        for (i, (bp, primary)) in grips.iter().copied().enumerate() {
            let cy = if grips.len() > 1 { col_r.min.y + h * (0.3 + 0.4 * i as f32) } else { col_r.min.y + h / 2.0 };
            let grip = Rect::from_center_size(pos2(col_r.max.x, cy), vec2(8.0, gh));
            let resp = ui.interact(grip, ui.id().with(("col_handle", sel, i)), Sense::click_and_drag()).on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            let active = resp.hovered() || resp.dragged();
            let (fill, line) = if primary {
                (if active { ACCENT } else { ACCENT.gamma_multiply(0.75) }, Color32::WHITE)
            } else {
                (if active { Color32::WHITE } else { Color32::from_gray(235) }, ACCENT)
            };
            painter.rect_filled(grip, 3.0, fill);
            if !primary {
                painter.rect_stroke(grip, 3.0, Stroke::new(1.0_f32, ACCENT), StrokeKind::Inside);
            }
            for dy in [-4.0, 0.0, 4.0] {
                painter.line_segment([grip.center() + vec2(-2.0, dy), grip.center() + vec2(2.0, dy)], Stroke::new(1.0_f32, line));
            }
            if resp.dragged() {
                if let Some(p) = resp.interact_pointer_pos() {
                    let span = (((p.x - col_r.min.x) / unit).round() as i32).clamp(1, 12) as u8;
                    self.col_drag = Some((sel, span, bp));
                }
            }
            if resp.clicked() {
                self.col_popup = Some((sel, bp, grip.right_center() + vec2(6.0, 0.0)));
            }
            if self.col_drag.is_some_and(|(n, _, b)| n == sel && b == bp) {
                let (_, span, _) = self.col_drag.unwrap();
                let preview = Rect::from_min_size(col_r.min, vec2(unit * span as f32, h));
                painter.rect_filled(preview, 0.0, ACCENT.gamma_multiply(0.12));
                painter.rect_stroke(preview, 0.0, Stroke::new(1.5_f32, ACCENT), StrokeKind::Inside);
                let mut probe = el.clone();
                let class = frameworks::set_column_span(&mut probe, kind, bp, span);
                let galley = painter.layout_no_wrap(format!("{class}  ·  {span}/12"), FontId::proportional(12.0), Color32::WHITE);
                let label = Rect::from_center_size(preview.center(), galley.size() + vec2(10.0, 4.0));
                painter.rect_filled(label, 3.0, ACCENT);
                painter.galley(label.min + vec2(5.0, 2.0), galley, Color32::WHITE);
                if resp.drag_stopped() {
                    self.col_drag = None;
                    self.set_span(sel, kind, bp, span);
                }
            } else if resp.hovered() {
                let now = current.map_or("auto".to_string(), |n| format!("{n}/12"));
                let tip = if primary {
                    format!("Drag to change the column width ({now}) for {}. Click to pick a span.", at(bp))
                } else {
                    format!("This width comes from a smaller screen size. Drag to set a width for {} only. Click to pick a span.", at(bp))
                };
                resp.on_hover_text(tip);
            }
        }
        // Span picker after clicking a grip.
        if let Some((n, bp, pos)) = self.col_popup.filter(|(n, _, _)| *n == sel) {
            let mut close = false;
            let area = egui::Area::new(ui.id().with("col_popup")).order(egui::Order::Foreground).fixed_pos(pos).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.label(egui::RichText::new(format!("Column width, {}", at(bp))).small().strong());
                    let cur = frameworks::governing_span(&el, kind, vw).filter(|(b, _)| *b == bp).map(|(_, s)| s);
                    egui::Grid::new("col_spans").spacing([2.0, 2.0]).show(ui, |ui| {
                        for span in 1..=12u8 {
                            if ui.selectable_label(cur == Some(span), format!("{span:>2}")).on_hover_text(format!("{span}/12")).clicked() {
                                self.set_span(n, kind, bp, span);
                                close = true;
                            }
                            if span % 6 == 0 {
                                ui.end_row();
                            }
                        }
                    });
                });
            });
            let pressed_outside = ui.input(|i| i.pointer.any_pressed() && i.pointer.interact_pos().is_some_and(|p| !area.response.rect.contains(p)));
            if close || pressed_outside || ui.input(|i| i.key_pressed(Key::Escape)) {
                self.col_popup = None;
            }
        } else if self.col_popup.is_some() {
            self.col_popup = None;
        }
    }

    /// Sets a column span as one undo step and says so in the status bar.
    fn set_span(&mut self, n: NodeId, kind: webbouw_core::frameworks::ColumnKind, bp: &str, span: u8) {
        use webbouw_core::frameworks;
        let Some(el) = self.ps_ref().page.doc.element(n).cloned() else { return };
        let mut probe = el.clone();
        let class = frameworks::set_column_span(&mut probe, kind, bp, span);
        if probe.classes().eq(el.classes()) {
            return;
        }
        self.page().checkpoint("Column width");
        if let Some(e) = self.page().doc.element_mut(n) {
            frameworks::set_column_span(e, kind, bp, span);
        }
        self.page().touch();
        let at = if bp.is_empty() { "all widths".to_string() } else { format!("{bp} and up") };
        self.set_status(format!("Column set to {class} ({span}/12, {at})"));
    }

    /// Quick actions on the selected element, at its top right corner: drag to move, select
    /// the parent, move up / down, duplicate and delete.
    fn selection_toolbar(&mut self, ui: &mut Ui, painter: &egui::Painter, sel: NodeId, r: Rect) {
        if self.is_structural(sel) {
            return;
        }
        #[derive(Clone, Copy, PartialEq)]
        enum A {
            Grab,
            Parent,
            Up,
            Down,
            Duplicate,
            Delete,
        }
        let items: [(A, &str, &str); 6] = [
            (A::Grab, "✥", "Drag to move (Alt: copy)"),
            (A::Parent, "⬉", "Select parent (Esc)"),
            (A::Up, "▲", "Move up (Alt+↑)"),
            (A::Down, "▼", "Move down (Alt+↓)"),
            (A::Duplicate, "⧉", "Duplicate (Ctrl+D)"),
            (A::Delete, "🗑", "Delete (Del)"),
        ];
        let size = vec2(20.0, 18.0);
        let w = size.x * items.len() as f32;
        let mut pos = pos2((r.max.x - w).max(r.min.x), r.min.y - size.y);
        // The tag badge sits at the top-left: go below narrow elements so both stay readable.
        if r.width() < w + 110.0 || pos.y < painter.clip_rect().min.y {
            pos.y = r.max.y.min(painter.clip_rect().max.y - size.y);
        }
        let bar = Rect::from_min_size(pos, vec2(w, size.y));
        painter.rect_filled(bar, 3.0, Color32::from_rgb(30, 34, 44));
        let mut act = None;
        for (i, (a, icon, tip)) in items.iter().enumerate() {
            let br = Rect::from_min_size(pos + vec2(size.x * i as f32, 0.0), size);
            let sense = if *a == A::Grab { Sense::click_and_drag() } else { Sense::click() };
            let resp = ui.interact(br, ui.id().with(("seltool", i)), sense);
            if resp.hovered() {
                painter.rect_filled(br.shrink(1.0), 2.0, ACCENT);
            }
            let color = if *a == A::Delete && resp.hovered() { Color32::from_rgb(255, 210, 210) } else { Color32::WHITE };
            let c = br.center();
            match a {
                // Drawn by hand: these shapes are missing from the bundled fonts.
                A::Grab => {
                    for dx in [-3.0, 3.0] {
                        for dy in [-4.0, 0.0, 4.0] {
                            painter.circle_filled(c + vec2(dx, dy), 1.3, color);
                        }
                    }
                }
                A::Duplicate => {
                    let st = Stroke::new(1.2_f32, color);
                    painter.rect_stroke(Rect::from_center_size(c + vec2(-1.5, -1.5), vec2(8.0, 8.0)), 1.0, st, StrokeKind::Middle);
                    painter.rect_filled(Rect::from_center_size(c + vec2(1.5, 1.5), vec2(8.0, 8.0)), 1.0, Color32::from_rgb(30, 34, 44));
                    painter.rect_stroke(Rect::from_center_size(c + vec2(1.5, 1.5), vec2(8.0, 8.0)), 1.0, st, StrokeKind::Middle);
                }
                _ => {
                    painter.text(c, Align2::CENTER_CENTER, *icon, FontId::proportional(12.0), color);
                }
            }
            let resp = resp.on_hover_text(*tip);
            if *a == A::Grab {
                if resp.drag_started() {
                    egui::DragAndDrop::set_payload(ui.ctx(), DragPayload::Node(sel));
                }
            } else if resp.clicked() {
                act = Some(*a);
            }
        }
        match act {
            Some(A::Parent) => {
                let doc = &self.ps_ref().page.doc;
                if let Some(p) = doc.parent(sel).filter(|p| doc.is_element(*p)) {
                    self.select(Some(p));
                }
            }
            Some(A::Up) => self.move_sibling(sel, true),
            Some(A::Down) => self.move_sibling(sel, false),
            Some(A::Duplicate) => self.duplicate(sel),
            Some(A::Delete) => self.delete(sel),
            _ => {}
        }
    }

    fn main_canvas(&mut self, ui: &mut Ui) {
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
            let kf = self.show_screen_fx.then(|| self.keyframes());
            let fx = kf.as_ref().map(|k| crate::paint::Fx { time: ctx.input(|i| i.time), keyframes: k });
            paint_layout(&page_painter, &layout, origin.to_vec2(), &mut self.images, fx.as_ref());
            if fx.is_some() && layout.animated {
                ctx.request_repaint_after(std::time::Duration::from_millis(33));
            }
            if self.show_screen_fx {
                let fx = self.screen_overlay(self.viewport());
                paint_screen_overlay(&page_painter, page_painter.clip_rect(), &fx, self.zoom);
            }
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

            // Width handle on the right edge of the page.
            let handle = Rect::from_center_size(pos2(page_rect.max.x + 7.0, page_rect.min.y + 60.0), vec2(10.0, 44.0));
            let hresp = ui.interact(handle, ui.id().with("width_handle"), Sense::drag());
            let hcol = if hresp.hovered() || hresp.dragged() { ACCENT } else { ui.visuals().weak_text_color() };
            painter.rect_filled(handle.shrink2(vec2(2.0, 0.0)), 3.0, hcol.gamma_multiply(0.6));
            for dy in [-6.0, 0.0, 6.0] {
                painter.hline(handle.x_range().shrink(3.0), handle.center().y + dy, Stroke::new(1.0_f32, Color32::from_white_alpha(160)));
            }
            if hresp.hovered() || hresp.dragged() {
                ctx.set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
            }
            let hresp = hresp.on_hover_text("Drag to change the page width");
            if hresp.drag_started() {
                self.fit = false;
            }
            if hresp.dragged() {
                // The page is centred, so both edges move.
                let w = vw + hresp.drag_delta().x * 2.0 / self.zoom;
                self.set_canvas_width(w);
            }
            if hresp.dragged() || hresp.hovered() {
                painter.text(handle.center_bottom() + vec2(0.0, 4.0), Align2::CENTER_TOP, format!("{vw}px"), FontId::proportional(11.0), ACCENT);
            }

            if self.show_outlines {
                for b in &layout.boxes {
                    if !b.inline {
                        page_painter.rect_stroke(to_screen(b.rect), 0.0, Stroke::new(1.0_f32, Color32::from_rgba_unmultiplied(120, 140, 200, 90)), StrokeKind::Inside);
                    }
                }
            }

            // Column spans: every framework column with the span that applies at this width.
            if self.show_col_spans {
                use webbouw_core::frameworks;
                let doc = &self.ps_ref().page.doc;
                let vw = self.viewport().0;
                for b in &layout.boxes {
                    let Some(kind) = frameworks::column_kind(doc, b.node) else { continue };
                    let Some(el) = doc.element(b.node) else { continue };
                    let r = to_screen(b.rect);
                    page_painter.rect_filled(r, 0.0, GUIDE.gamma_multiply(0.10));
                    page_painter.rect_stroke(r, 0.0, Stroke::new(1.0_f32, GUIDE.gamma_multiply(0.45)), StrokeKind::Inside);
                    let label = match frameworks::governing_span(el, kind, vw) {
                        Some(("", n)) => format!("{n}"),
                        Some((bp, n)) => format!("{bp}-{n}"),
                        None => "auto".to_string(),
                    };
                    let galley = page_painter.layout_no_wrap(label, FontId::proportional(10.0), Color32::WHITE);
                    let tag = Rect::from_min_size(pos2(r.max.x - galley.size().x - 7.0, r.min.y + 1.0), galley.size() + vec2(6.0, 2.0));
                    page_painter.rect_filled(tag, 2.0, GUIDE.gamma_multiply(0.85));
                    page_painter.galley(tag.min + vec2(3.0, 1.0), galley, Color32::WHITE);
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
                    let color = if el.attr(webbouw_core::components::COMPONENT_ATTR).is_some() {
                        crate::components_ui::COMPONENT_COLOR
                    } else if el.attr(webbouw_core::components::EDITABLE_ATTR).is_some() {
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

            // More selected elements.
            for n in self.ps_ref().extra.clone() {
                if let Some(b) = layout.box_of(n) {
                    let r = to_screen(b.rect);
                    page_painter.rect_stroke(r, 0.0, Stroke::new(2.0_f32, ACCENT.gamma_multiply(0.7)), StrokeKind::Outside);
                    badge(&painter, r, &self.ps_ref().page.doc.label(n), ACCENT.gamma_multiply(0.7));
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
                    if dragging.is_none() && self.inline_edit.is_none() {
                        self.selection_toolbar(ui, &painter, sel, r);
                    }
                }
            }

            // Layout guides for the selection.
            if self.show_guides {
                if let Some(b) = self.selected().and_then(|s| layout.box_of(s)) {
                    layout_guides(&page_painter, &layout, &self.ps_ref().page.doc, b, origin.to_vec2(), self.zoom);
                }
            }

            // Column width handle.
            if dragging.is_none() {
                self.column_handle(ui, &layout, &painter, origin.to_vec2());
            }

            // Drag & drop.
            if let (Some(payload), Some(p)) = (dragging.as_deref().copied(), pointer) {
                let dragged = if let DragPayload::Node(n) = payload { Some(n) } else { None };
                if let Some((target, pos, trect)) = self.drop_target(&layout, to_page(p), dragged) {
                    let copy = dragged.is_some() && ctx.input(|i| i.modifiers.alt);
                    let mut r = to_screen(trect);
                    // Empty elements have no height: show a drop zone anyway.
                    if r.height() < 16.0 {
                        r = Rect::from_min_size(r.min, vec2(r.width(), 16.0));
                    }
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
                    let verb = if copy { "copy " } else { "" };
                    badge(&painter, r, &format!("{verb}{what} {}", self.ps_ref().page.doc.label(target)), Color32::from_rgb(230, 120, 0));
                    if ctx.input(|i| i.pointer.any_released()) {
                        egui::DragAndDrop::clear_payload(&ctx);
                        self.handle_drop(payload, target, pos, copy);
                    }
                }
            }

            if self.brush.is_some() && response.hovered() {
                ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
            }
            // Clicks (Ctrl+click adds to the selection; with a palette brush, paints).
            if response.clicked() {
                if let Some(p) = response.interact_pointer_pos() {
                    let hit = layout.hit(to_page(p)).map(|h| h.node);
                    if self.inline_edit.is_some() {
                        self.commit_inline_edit();
                    }
                    match hit {
                        Some(h) if self.brush.is_some() => self.paint_with_brush(h),
                        Some(h) if ctx.input(|i| i.modifiers.command) && !self.is_structural(h) => self.ps().toggle_selected(h),
                        _ => self.select(hit),
                    }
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
                    // Right-clicking keeps a multiple selection, for "Move selected into this".
                    let keep = hit.is_some_and(|h| self.ps_ref().selection().len() > 1 && !self.ps_ref().selection().contains(&h));
                    if !keep && !hit.is_some_and(|h| self.ps_ref().extra.contains(&h)) {
                        self.select(hit);
                    }
                    self.context_node = hit;
                }
            }
            if response.drag_started() {
                // Pick up what was under the pointer when the button went down, not where it
                // is once the drag threshold is passed.
                if let Some(p) = ctx.input(|i| i.pointer.press_origin()).or(response.interact_pointer_pos()) {
                    if let Some(h) = layout.hit(to_page(p)) {
                        let node = h.node;
                        let doc = &self.ps_ref().page.doc;
                        if !matches!(doc.tag(node), Some("html" | "body" | "head")) {
                            // Dragging one of several selected elements moves them all.
                            if !self.ps_ref().selection().contains(&node) {
                                self.select(Some(node));
                            }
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
                let mut extras = self.menu_extras();
                extras.hidden = node.is_some_and(|n| self.ps_ref().hidden.contains(&n));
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
        if self.inline_edit.is_none() {
            return;
        }
        let mut commit = false;
        let mut cancel = false;
        let width = self.inline_edit.as_ref().map_or(260.0, |ed| ed.rect.width().max(360.0));
        let pos = self.inline_edit.as_ref().map(|ed| ed.rect.left_top()).unwrap_or_default();
        let te_id = egui::Id::new("inline_edit_text");
        egui::Area::new(egui::Id::new("inline_edit"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_width(width);
                    ui.label(egui::RichText::new("Edit text (HTML allowed) · Enter = apply · Shift+Enter = new line · Esc = cancel").small().weak());
                    let Some(ed) = &mut self.inline_edit else { return };
                    if let Some((a, b)) = ed.set_cursor.take() {
                        if let Some(mut st) = egui::text_edit::TextEditState::load(ui.ctx(), te_id) {
                            st.cursor.set_char_range(Some(egui::text::CCursorRange::two(egui::text::CCursor::new(a), egui::text::CCursor::new(b))));
                            st.store(ui.ctx(), te_id);
                        }
                    }
                    let out = egui::TextEdit::multiline(&mut ed.text)
                        .id(te_id)
                        .desired_width(width)
                        .desired_rows(2)
                        .return_key(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter))
                        .show(ui);
                    let resp = out.response;
                    if resp.has_focus() {
                        if let Some(r) = out.cursor_range {
                            let r = r.as_ccursor_range();
                            ed.sel = Some((r.primary.index, r.secondary.index));
                        }
                    }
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
                    self.inline_effects_bar(ui);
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

const GUIDE: Color32 = Color32::from_rgb(236, 72, 153);

/// Grid tracks, Bootstrap's 12 columns or flex items of a selected container.
fn layout_guides(p: &egui::Painter, layout: &Layout, doc: &webbouw_core::Document, b: &crate::layout::HitBox, offset: egui::Vec2, zoom: f32) {
    let content = Rect::from_min_max(
        pos2(b.rect.min.x + b.border[3] + b.padding[3], b.rect.min.y + b.border[0] + b.padding[0]),
        pos2(b.rect.max.x - b.border[1] - b.padding[1], b.rect.max.y - b.border[2] - b.padding[2]),
    )
    .translate(offset);
    let font = FontId::proportional(10.0);
    if let Some(g) = &b.grid {
        let (top, bottom) = match (g.rows.first(), g.rows.last()) {
            (Some(f), Some(l)) => (f.0 + offset.y, l.0 + l.1 + offset.y),
            _ => (content.min.y, content.max.y),
        };
        for (i, (x, w)) in g.cols.iter().enumerate() {
            let r = Rect::from_min_max(pos2(x + offset.x, top), pos2(x + w + offset.x, bottom));
            p.rect_filled(r, 0.0, GUIDE.gamma_multiply(0.08));
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, GUIDE.gamma_multiply(0.7)), StrokeKind::Inside);
            p.text(pos2(r.center().x, top + 2.0), Align2::CENTER_TOP, format!("{}", i + 1), font.clone(), GUIDE);
        }
        for (i, (y, h)) in g.rows.iter().enumerate() {
            let r = Rect::from_min_max(pos2(content.min.x, y + offset.y), pos2(content.max.x, y + h + offset.y));
            p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, GUIDE.gamma_multiply(0.45)), StrokeKind::Inside);
            p.text(pos2(content.min.x + 2.0, r.center().y), Align2::LEFT_CENTER, format!("{}", i + 1), font.clone(), GUIDE.gamma_multiply(0.8));
        }
        return;
    }
    let is_row = doc.element(b.node).is_some_and(|e| e.has_class("row"));
    if is_row {
        // Bootstrap: 12 columns with a 1.5rem gutter (half on each side of a column).
        let w = b.rect.width() / 12.0;
        let gutter = 12.0 * zoom;
        for i in 0..12 {
            let x = b.rect.min.x + offset.x + w * i as f32;
            let r = Rect::from_min_max(pos2(x + gutter, b.rect.min.y + offset.y), pos2(x + w - gutter, b.rect.max.y + offset.y));
            if r.width() > 0.0 {
                p.rect_filled(r, 0.0, GUIDE.gamma_multiply(0.07));
                p.rect_stroke(r, 0.0, Stroke::new(1.0_f32, GUIDE.gamma_multiply(0.35)), StrokeKind::Inside);
            }
            p.text(pos2(x + w / 2.0, b.rect.min.y + offset.y + 2.0), Align2::CENTER_TOP, format!("{}", i + 1), font.clone(), GUIDE.gamma_multiply(0.8));
        }
        return;
    }
    if b.horizontal_children && !b.inline {
        // Flex items: dashed outlines.
        for c in doc.children(b.node) {
            if let Some(cb) = layout.box_of(*c) {
                let r = cb.rect.translate(offset);
                let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                for w in pts.windows(2) {
                    p.extend(egui::Shape::dashed_line(&[w[0], w[1]], Stroke::new(1.0_f32, GUIDE.gamma_multiply(0.8)), 4.0, 3.0));
                }
            }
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
