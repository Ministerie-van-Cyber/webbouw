//! Webbouw's layout engine: lays out a styled document into positioned paint items and hit
//! boxes. It implements block flow (with sibling margin collapsing), inline formatting with
//! word wrapping and baseline alignment, flexbox, simple grids, absolute/relative positioning,
//! lists, replaced elements (images, form controls) and overflow clipping.

use std::collections::HashMap;
use std::sync::Arc;

use egui::epaint::text::{Fonts, LayoutJob, TextFormat};
use egui::{pos2, vec2, Color32, FontFamily, FontId, Galley, Pos2, Rect, Stroke, Vec2};
use webbouw_core::dom::{Document, NodeId, NodeKind};
use webbouw_core::style::{
    Align, Background, BackgroundSize, Color, ComputedStyle, Display, FontFamily as CssFont, Justify, Len,
    ListStyle, Position, TextAlign, TextTransform, Track, WhiteSpace,
};

pub trait ImageSizer {
    /// Intrinsic size (CSS px) of the image at `src`, if it can be loaded.
    fn image_size(&mut self, src: &str) -> Option<Vec2>;
}

#[derive(Clone, Debug)]
pub struct BoxPaint {
    pub rect: Rect,
    pub fill: Color32,
    pub background: Option<BgPaint>,
    pub border: [f32; 4],
    pub border_color: [Color32; 4],
    pub radius: [f32; 4],
    pub shadow: Option<(Vec2, f32, f32, Color32)>,
}

#[derive(Clone, Debug)]
pub enum BgPaint {
    Gradient { stops: Vec<Color32>, angle_deg: f32 },
    Image { src: String, size: BackgroundSize },
}

#[derive(Clone, Debug)]
pub enum Item {
    Box(BoxPaint),
    /// `node` is the element whose style the text has (for inline text).
    Text { pos: Pos2, galley: Arc<Galley>, node: Option<NodeId> },
    /// `text-shadow` behind a text (painted only with effects on).
    Glow { pos: Pos2, galley: Arc<Galley>, shadows: Arc<Vec<GlowPaint>> },
    /// A `::before` / `::after` copy of an element's text, such as a glitch layer.
    Layer(Box<LayerPaint>),
    Image { rect: Rect, src: String, radius: f32, tint: Color32 },
    Placeholder { rect: Rect, label: String },
    Bullet { center: Pos2, radius: f32, kind: ListStyle, color: Color32 },
    Check { rect: Rect, round: bool, checked: bool },
    PushClip(Rect),
    PopClip,
}

impl Item {
    fn translate(&mut self, d: Vec2) {
        match self {
            Item::Box(b) => b.rect = b.rect.translate(d),
            Item::Text { pos, .. } | Item::Glow { pos, .. } => *pos += d,
            Item::Layer(l) => {
                l.rect = l.rect.translate(d);
                l.texts.iter_mut().for_each(|t| t.0 += d);
            }
            Item::Image { rect, .. } | Item::Placeholder { rect, .. } | Item::Check { rect, .. } | Item::PushClip(rect) => {
                *rect = rect.translate(d)
            }
            Item::Bullet { center, .. } => *center += d,
            Item::PopClip => {}
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlowPaint {
    pub offset: Vec2,
    pub blur: f32,
    pub color: Color32,
}

/// A generated box that shows the element's text again (glitch layers): it is the element's
/// box moved by `offset` and the style's `translate`, cut to its `clip-path: inset()`, filled
/// with `bg`, with the texts in `color`. `style` (not zoomed for `translate` and the clip)
/// drives the animation.
#[derive(Clone, Debug)]
pub struct LayerPaint {
    pub rect: Rect,
    pub offset: Vec2,
    pub texts: Vec<(Pos2, Arc<Galley>)>,
    pub color: Color32,
    pub bg: Color32,
    pub glows: Arc<Vec<GlowPaint>>,
    pub style: Box<ComputedStyle>,
    pub zoom: f32,
}

#[derive(Clone, Debug)]
pub struct HitBox {
    pub node: NodeId,
    /// Border box.
    pub rect: Rect,
    pub margin: [f32; 4],
    pub padding: [f32; 4],
    pub border: [f32; 4],
    pub depth: usize,
    pub inline: bool,
    /// Children are laid out horizontally (flex row / inline) – used for drop indicators.
    pub horizontal_children: bool,
    /// Column and row tracks of a CSS grid container, for the grid overlay.
    pub grid: Option<GridLines>,
}

/// Tracks of a laid out grid: (start, size) pairs in page coordinates.
#[derive(Clone, Debug, Default)]
pub struct GridLines {
    pub cols: Vec<(f32, f32)>,
    pub rows: Vec<(f32, f32)>,
}

impl HitBox {
    fn translate(&mut self, d: Vec2) {
        self.rect = self.rect.translate(d);
        if let Some(g) = &mut self.grid {
            for c in &mut g.cols {
                c.0 += d.x;
            }
            for r in &mut g.rows {
                r.0 += d.y;
            }
        }
    }
}

#[derive(Default)]
pub struct Layout {
    pub items: Vec<Item>,
    pub boxes: Vec<HitBox>,
    pub size: Vec2,
    pub page_bg: Color32,
    /// Some layer is animated: keep repainting while effects are shown.
    pub animated: bool,
}

impl Layout {
    /// The deepest box at `p` (page coordinates).
    pub fn hit(&self, p: Pos2) -> Option<&HitBox> {
        self.boxes
            .iter()
            .filter(|b| b.rect.contains(p))
            .max_by(|a, b| {
                a.depth
                    .cmp(&b.depth)
                    .then_with(|| (b.rect.area()).partial_cmp(&a.rect.area()).unwrap_or(std::cmp::Ordering::Equal))
            })
    }

    pub fn box_of(&self, node: NodeId) -> Option<&HitBox> {
        self.boxes.iter().find(|b| b.node == node)
    }
}

pub struct LayoutParams {
    /// Device viewport in CSS px.
    pub viewport: Vec2,
    pub zoom: f32,
}

type Span = (Mark, Mark);

#[derive(Clone, Copy, Default)]
struct Mark {
    items: usize,
    boxes: usize,
}

#[derive(Clone, Copy, Default, Debug)]
struct BoxResult {
    /// Margin box size.
    outer: Vec2,
    /// Distance from the margin box top to the last line's baseline.
    baseline: Option<f32>,
    margin_top: f32,
    margin_bottom: f32,
}

#[derive(Clone, Copy, Default)]
struct Forced {
    width: Option<f32>,
    height: Option<f32>,
    shrink: bool,
}

pub fn color32(c: Color, opacity: f32) -> Color32 {
    let [r, g, b, a] = c.0;
    Color32::from_rgba_unmultiplied(r, g, b, (a as f32 * opacity).round().clamp(0.0, 255.0) as u8)
}

fn scale_len(l: Len, z: f32) -> Len {
    match l {
        Len::Auto => Len::Auto,
        Len::Lin { px, pct } => Len::Lin { px: px * z, pct },
    }
}

/// Scales all absolute lengths by the zoom factor so layout can happen in screen points.
pub fn scale_style(s: &mut ComputedStyle, z: f32) {
    if z == 1.0 {
        return;
    }
    let sl = |l: &mut Len| *l = scale_len(*l, z);
    s.inset.iter_mut().for_each(sl);
    s.margin.iter_mut().for_each(sl);
    s.padding.iter_mut().for_each(sl);
    for l in [&mut s.width, &mut s.height, &mut s.min_width, &mut s.min_height, &mut s.max_width, &mut s.max_height, &mut s.row_gap, &mut s.column_gap, &mut s.flex_basis] {
        *l = scale_len(*l, z);
    }
    s.font_size *= z;
    s.line_height *= z;
    s.letter_spacing *= z;
    s.border_width.iter_mut().for_each(|w| *w *= z);
    s.border_radius.iter_mut().for_each(|w| *w *= z);
    if let Some(sh) = &mut s.box_shadow {
        sh.x *= z;
        sh.y *= z;
        sh.blur *= z;
        sh.spread *= z;
    }
    for sh in &mut s.text_shadow {
        sh.x *= z;
        sh.y *= z;
        sh.blur *= z;
    }
    // `translate` and the clip stay unzoomed: keyframes use the same units (see LayerPaint).
    for l in &mut s.pseudo {
        scale_style(&mut l.style, z);
    }
    for t in &mut s.grid_columns {
        if let Track::Fixed(l) = t {
            *l = scale_len(*l, z);
        }
    }
}

pub fn font_family(s: &ComputedStyle) -> FontFamily {
    let bold = s.font_weight >= 600;
    FontFamily::Name(
        match (s.font_family, bold) {
            (CssFont::Sans, false) => "wc-sans",
            (CssFont::Sans, true) => "wc-sans-bold",
            (CssFont::Serif, false) => "wc-serif",
            (CssFont::Serif, true) => "wc-serif-bold",
            (CssFont::Mono, _) => "wc-mono",
        }
        .into(),
    )
}

const ASCENT: f32 = 0.8;

struct Engine<'a> {
    doc: &'a Document,
    styles: &'a HashMap<NodeId, ComputedStyle>,
    fonts: &'a Fonts,
    images: &'a mut dyn ImageSizer,
    zoom: f32,
    viewport: Vec2,
    out: Layout,
    /// Absolute descendants waiting for their containing block.
    abs_stack: Vec<Vec<(NodeId, f32)>>,
    opacity: f32,
    space_cache: HashMap<(FontFamily, u32), f32>,
    propagated_bg: Option<NodeId>,
}

pub fn layout_document(
    doc: &Document,
    styles: &HashMap<NodeId, ComputedStyle>,
    fonts: &Fonts,
    images: &mut dyn ImageSizer,
    params: &LayoutParams,
) -> Layout {
    let z = params.zoom;
    let viewport = params.viewport * z;
    let mut engine = Engine {
        doc,
        styles,
        fonts,
        images,
        zoom: z,
        viewport,
        out: Layout::default(),
        abs_stack: vec![Vec::new()],
        opacity: 1.0,
        space_cache: HashMap::new(),
        propagated_bg: None,
    };
    // Canvas background propagation (html, then body).
    let mut page_bg = Color32::WHITE;
    if let Some(html) = doc.html_element() {
        let hs = styles.get(&html);
        let body = doc.body();
        if let Some(hs) = hs.filter(|s| !s.background_color.is_transparent()) {
            page_bg = color32(hs.background_color, 1.0);
            engine.propagated_bg = Some(html);
        } else if let Some(bs) = body.and_then(|b| styles.get(&b)).filter(|s| !s.background_color.is_transparent()) {
            page_bg = color32(bs.background_color, 1.0);
            engine.propagated_bg = body;
        }
        let r = engine.layout_box(html, 0.0, 0.0, viewport.x, Some(viewport.y), Forced::default());
        engine.flush_absolutes(Rect::from_min_size(Pos2::ZERO, viewport), 0);
        engine.out.size = vec2(viewport.x, r.outer.y.max(viewport.y));
        engine.add_layers();
    }
    engine.out.page_bg = page_bg;
    engine.out
}

impl<'a> Engine<'a> {
    fn style(&self, id: NodeId) -> &'a ComputedStyle {
        static DEFAULT: std::sync::OnceLock<ComputedStyle> = std::sync::OnceLock::new();
        self.styles.get(&id).unwrap_or_else(|| DEFAULT.get_or_init(ComputedStyle::default))
    }

    fn mark(&self) -> Mark {
        Mark { items: self.out.items.len(), boxes: self.out.boxes.len() }
    }

    fn translate_since(&mut self, m: Mark, d: Vec2) {
        if d == Vec2::ZERO {
            return;
        }
        for it in &mut self.out.items[m.items..] {
            it.translate(d);
        }
        for b in &mut self.out.boxes[m.boxes..] {
            b.translate(d);
        }
    }

    fn span_since(&self, m: Mark) -> Span {
        (m, self.mark())
    }

    fn translate_span(&mut self, sp: Span, d: Vec2) {
        if d == Vec2::ZERO {
            return;
        }
        let (a, b) = sp;
        for it in &mut self.out.items[a.items..b.items] {
            it.translate(d);
        }
        for bx in &mut self.out.boxes[a.boxes..b.boxes] {
            bx.translate(d);
        }
    }

    fn truncate(&mut self, m: Mark) {
        self.out.items.truncate(m.items);
        self.out.boxes.truncate(m.boxes);
    }

    fn depth(&self, id: NodeId) -> usize {
        self.doc.ancestors(id).count()
    }

    fn display(&self, id: NodeId) -> Option<Display> {
        match &self.doc.node(id).kind {
            NodeKind::Element(_) => Some(self.style(id).display),
            NodeKind::Text(_) => Some(Display::Inline),
            _ => None,
        }
    }

    fn is_replaced(&self, id: NodeId) -> bool {
        matches!(
            self.doc.tag(id),
            Some("img" | "input" | "textarea" | "select" | "video" | "iframe" | "canvas" | "svg" | "audio" | "object" | "embed")
        )
    }

    fn is_out_of_flow(&self, id: NodeId) -> bool {
        self.doc.is_element(id) && matches!(self.style(id).position, Position::Absolute | Position::Fixed)
    }

    fn color(&self, c: Color) -> Color32 {
        color32(c, self.opacity)
    }

    fn glows(&self, shadows: &[webbouw_core::style::Shadow]) -> Arc<Vec<GlowPaint>> {
        Arc::new(shadows.iter().map(|sh| GlowPaint { offset: vec2(sh.x, sh.y), blur: sh.blur, color: self.color(sh.color) }).collect())
    }

    /// Adds the `::before` / `::after` copies of elements' text (glitch layers), each right
    /// after the element's last text so it paints in its place.
    fn add_layers(&mut self) {
        let norm = |t: &str| t.split_whitespace().collect::<Vec<_>>().join(" ");
        let mut inserts: Vec<(usize, Item)> = Vec::new();
        for (id, s) in self.styles.iter() {
            if s.pseudo.is_empty() || !s.visible || s.display == webbouw_core::style::Display::None {
                continue;
            }
            let text = norm(&self.doc.text_content(*id));
            let layers: Vec<_> = s.pseudo.iter().filter(|l| matches!(l.style.position, Position::Absolute | Position::Fixed) && norm(&l.text) == text).collect();
            if layers.is_empty() {
                continue;
            }
            let Some(rect) = self.out.boxes.iter().filter(|b| b.node == *id).map(|b| b.rect).reduce(|a, b| a.union(b)) else { continue };
            let mut last = None;
            let mut texts = Vec::new();
            for (i, it) in self.out.items.iter().enumerate() {
                if let Item::Text { pos, galley, node: Some(n) } = it {
                    if *n == *id || self.doc.is_ancestor_of(*id, *n) {
                        texts.push((*pos, galley.clone()));
                        last = Some(i);
                    }
                }
            }
            let Some(last) = last else { continue };
            for l in layers {
                let ls = &l.style;
                let dx = ls.inset[3].resolve(Some(rect.width())).or_else(|| ls.inset[1].resolve(Some(rect.width())).map(|r| -r)).unwrap_or(0.0);
                let dy = ls.inset[0].resolve(Some(rect.height())).or_else(|| ls.inset[2].resolve(Some(rect.height())).map(|b| -b)).unwrap_or(0.0);
                if ls.animation.is_some() {
                    self.out.animated = true;
                }
                let paint = LayerPaint {
                    rect,
                    offset: vec2(dx, dy),
                    texts: texts.clone(),
                    color: color32(ls.color, 1.0),
                    bg: color32(ls.background_color, 1.0),
                    glows: self.glows(&ls.text_shadow),
                    style: ls.clone(),
                    zoom: self.zoom,
                };
                inserts.push((last + 1, Item::Layer(Box::new(paint))));
            }
        }
        // Highest position first, so earlier positions stay valid. At one position the last
        // goes in first, so `before` ends up under `after`.
        let mut inserts: Vec<(usize, usize, Item)> = inserts.into_iter().enumerate().map(|(n, (i, it))| (i, n, it)).collect();
        inserts.sort_by_key(|(i, n, _)| std::cmp::Reverse((*i, *n)));
        for (i, _, item) in inserts {
            self.out.items.insert(i, item);
        }
    }

    // -----------------------------------------------------------------------------------------
    // Block level boxes
    // -----------------------------------------------------------------------------------------

    fn resolve4(&self, v: &[Len; 4], base: f32) -> [f32; 4] {
        [v[0].resolve_or(base, 0.0), v[1].resolve_or(base, 0.0), v[2].resolve_or(base, 0.0), v[3].resolve_or(base, 0.0)]
    }

    /// Lays out an element as a box whose margin box starts at (x, y).
    fn layout_box(&mut self, id: NodeId, x: f32, y: f32, avail_w: f32, cb_h: Option<f32>, forced: Forced) -> BoxResult {
        let s = self.style(id);
        if s.display == Display::None {
            return BoxResult::default();
        }
        let saved_opacity = self.opacity;
        self.opacity *= s.opacity;
        let mut m = self.resolve4(&s.margin, avail_w);
        let p = self.resolve4(&s.padding, avail_w);
        let b = s.borders();
        let hx = p[1] + p[3] + b[1] + b[3];
        let vx = p[0] + p[2] + b[0] + b[2];
        let box_adj = |v: f32, extra: f32| if s.border_box { (v - extra).max(0.0) } else { v };

        let specified_w = s.width.resolve(Some(avail_w)).map(|w| box_adj(w, hx));
        let mut content_w = if let Some(fw) = forced.width {
            (fw - hx).max(0.0)
        } else if let Some(w) = specified_w {
            w
        } else if self.is_replaced(id) {
            self.replaced_size(id, None, None).x
        } else if forced.shrink {
            let intrinsic = self.intrinsic_width(id, avail_w);
            (intrinsic - hx).min(avail_w - m[1] - m[3] - hx).max(0.0)
        } else {
            (avail_w - m[1] - m[3] - hx).max(0.0)
        };
        if forced.width.is_none() {
            if let Some(max) = s.max_width.resolve(Some(avail_w)) {
                content_w = content_w.min(box_adj(max, hx));
            }
            if let Some(min) = s.min_width.resolve(Some(avail_w)) {
                content_w = content_w.max(box_adj(min, hx));
            }
        }
        // Auto margins center block boxes.
        if forced.width.is_none() && !s.display.is_inline_level() {
            let free = avail_w - content_w - hx - if s.margin[1].is_auto() { 0.0 } else { m[1] } - if s.margin[3].is_auto() { 0.0 } else { m[3] };
            match (s.margin[3].is_auto(), s.margin[1].is_auto()) {
                (true, true) => {
                    m[3] = (free / 2.0).max(0.0);
                    m[1] = m[3];
                }
                (true, false) => m[3] = free.max(0.0),
                _ => {}
            }
        }

        let border_x = x + m[3];
        let border_y = y + m[0];
        let content_x = border_x + b[3] + p[3];
        let content_y = border_y + b[0] + p[0];

        let specified_h = forced
            .height
            .map(|h| (h - vx).max(0.0))
            .or_else(|| s.height.resolve(cb_h.or(if s.height.is_auto() { None } else { Some(0.0) }).filter(|_| true)).map(|h| box_adj(h, vx)))
            .or_else(|| s.aspect_ratio.map(|r| content_w / r).filter(|_| !self.is_replaced(id)));
        // Percentage heights of an indefinite containing block behave as auto.
        let specified_h = match s.height {
            Len::Lin { pct, .. } if pct != 0.0 && cb_h.is_none() && forced.height.is_none() => None,
            _ => specified_h,
        };

        let positioned = s.position != Position::Static;
        if positioned {
            self.abs_stack.push(Vec::new());
        }

        // Background placeholder; filled once the height is known.
        let bg_index = self.out.items.len();
        self.out.items.push(Item::PopClip); // placeholder
        let clip_index = if s.overflow_hidden {
            self.out.items.push(Item::PopClip);
            Some(self.out.items.len() - 1)
        } else {
            None
        };
        let box_index = self.out.boxes.len();
        self.out.boxes.push(HitBox {
            node: id,
            rect: Rect::NOTHING,
            margin: m,
            padding: p,
            border: b,
            depth: self.depth(id),
            inline: false,
            horizontal_children: (s.display.is_flex() && s.flex_direction.is_row()) || s.display.is_grid(),
            grid: None,
        });

        let inner_cb_h = specified_h;
        let (inner_h, baseline) = if self.is_replaced(id) {
            let size = self.replaced_size(id, Some(content_w), specified_h);
            let rect = Rect::from_min_size(pos2(content_x, content_y), size);
            self.paint_replaced(id, rect);
            (size.y, Some(size.y))
        } else if s.display.is_flex() {
            self.layout_flex(id, content_x, content_y, content_w, inner_cb_h)
        } else if s.display.is_grid() {
            self.layout_grid(id, content_x, content_y, content_w, inner_cb_h)
        } else {
            let children = self.doc.children(id).to_vec();
            self.layout_flow(&children, id, content_x, content_y, content_w, inner_cb_h)
        };

        let mut content_h = specified_h.unwrap_or(inner_h);
        if forced.height.is_none() {
            if let Some(max) = s.max_height.resolve(cb_h) {
                content_h = content_h.min(box_adj(max, vx));
            }
            if let Some(min) = s.min_height.resolve(cb_h.or(Some(self.viewport.y))) {
                content_h = content_h.max(box_adj(min, vx));
            }
        }
        let border_rect = Rect::from_min_size(pos2(border_x, border_y), vec2(content_w + hx, content_h + vx));

        // Fill the background placeholder.
        let paint_bg = s.visible && self.propagated_bg != Some(id);
        self.out.items[bg_index] = if paint_bg {
            self.box_paint(s, border_rect)
        } else {
            Item::Box(BoxPaint {
                rect: border_rect,
                fill: Color32::TRANSPARENT,
                background: None,
                border: if s.visible { b } else { [0.0; 4] },
                border_color: s.border_color.map(|c| self.color(c)),
                radius: s.border_radius,
                shadow: None,
            })
        };
        if let Some(ci) = clip_index {
            let clip = Rect::from_min_max(
                pos2(border_rect.min.x + b[3], border_rect.min.y + b[0]),
                pos2(border_rect.max.x - b[1], border_rect.max.y - b[2]),
            );
            self.out.items[ci] = Item::PushClip(clip);
            self.out.items.push(Item::PopClip);
        }
        self.out.boxes[box_index].rect = border_rect;

        if s.display == Display::ListItem && s.list_style != ListStyle::None {
            self.paint_marker(id, s, content_x, content_y);
        }

        if positioned {
            let pending = self.abs_stack.pop().unwrap_or_default();
            let pad_box = Rect::from_min_max(
                pos2(border_rect.min.x + b[3], border_rect.min.y + b[0]),
                pos2(border_rect.max.x - b[1], border_rect.max.y - b[2]),
            );
            for (abs, static_y) in pending {
                self.layout_absolute(abs, pad_box, static_y);
            }
        }

        self.opacity = saved_opacity;
        BoxResult {
            outer: vec2(border_rect.width() + m[1] + m[3], border_rect.height() + m[0] + m[2]),
            baseline: baseline.map(|bl| m[0] + b[0] + p[0] + bl.min(content_h)),
            margin_top: m[0],
            margin_bottom: m[2],
        }
    }

    fn box_paint(&self, s: &ComputedStyle, rect: Rect) -> Item {
        let background = match &s.background {
            Background::None => None,
            Background::Gradient { stops, angle_deg } => Some(BgPaint::Gradient {
                stops: stops.iter().map(|c| self.color(*c)).collect(),
                angle_deg: *angle_deg,
            }),
            Background::Image(src) => Some(BgPaint::Image { src: src.clone(), size: s.background_size }),
        };
        let b = s.borders();
        Item::Box(BoxPaint {
            rect,
            fill: self.color(s.background_color),
            background,
            border: b,
            border_color: s.border_color.map(|c| self.color(c)),
            radius: s.border_radius,
            shadow: s.box_shadow.as_ref().filter(|sh| !sh.inset).map(|sh| {
                (vec2(sh.x, sh.y), sh.blur, sh.spread, self.color(sh.color))
            }),
        })
    }

    fn paint_marker(&mut self, id: NodeId, s: &ComputedStyle, content_x: f32, content_y: f32) {
        let color = self.color(s.color);
        let line_mid = content_y + s.line_height / 2.0;
        match s.list_style {
            ListStyle::Decimal => {
                let parent = self.doc.parent(id);
                let start: i64 = parent
                    .and_then(|p| self.doc.element(p))
                    .and_then(|e| e.attr("start"))
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1);
                let idx = parent
                    .map(|p| self.doc.element_children(p).take_while(|c| *c != id).filter(|c| self.doc.tag(*c) == Some("li")).count())
                    .unwrap_or(0) as i64;
                let text = format!("{}.", start + idx);
                let galley = self.text_galley(&text, s, color, false);
                let pos = pos2(content_x - galley.size().x - 6.0 * self.zoom, line_mid - galley.size().y / 2.0);
                self.out.items.push(Item::Text { pos, galley, node: None });
            }
            kind => {
                let r = (s.font_size * 0.17).max(1.5);
                self.out.items.push(Item::Bullet { center: pos2(content_x - s.font_size * 0.9, line_mid), radius: r, kind, color });
            }
        }
    }

    fn layout_absolute(&mut self, id: NodeId, cb: Rect, static_y: f32) {
        let s = self.style(id);
        let left = s.inset[3].resolve(Some(cb.width()));
        let right = s.inset[1].resolve(Some(cb.width()));
        let top = s.inset[0].resolve(Some(cb.height()));
        let bottom = s.inset[2].resolve(Some(cb.height()));
        let mut forced = Forced { shrink: true, ..Default::default() };
        if s.width.is_auto() {
            if let (Some(l), Some(r)) = (left, right) {
                forced.width = Some((cb.width() - l - r).max(0.0));
            }
        }
        if s.height.is_auto() {
            if let (Some(t), Some(b)) = (top, bottom) {
                forced.height = Some((cb.height() - t - b).max(0.0));
            }
        }
        let m = self.mark();
        let r = self.layout_box(id, 0.0, 0.0, cb.width(), Some(cb.height()), forced);
        let x = match (left, right) {
            (Some(l), _) => cb.min.x + l,
            (None, Some(rr)) => cb.max.x - rr - r.outer.x,
            _ => cb.min.x,
        };
        let y = match (top, bottom) {
            (Some(t), _) => cb.min.y + t,
            (None, Some(bb)) => cb.max.y - bb - r.outer.y,
            _ => static_y,
        };
        self.translate_since(m, vec2(x, y));
    }

    fn flush_absolutes(&mut self, cb: Rect, level: usize) {
        if let Some(list) = self.abs_stack.get_mut(level).map(std::mem::take) {
            for (abs, static_y) in list {
                self.layout_absolute(abs, cb, static_y);
            }
        }
    }

    fn defer_absolute(&mut self, id: NodeId, static_y: f32) {
        if self.style(id).position == Position::Fixed {
            self.abs_stack[0].push((id, static_y));
        } else if let Some(top) = self.abs_stack.last_mut() {
            top.push((id, static_y));
        }
    }

    // -----------------------------------------------------------------------------------------
    // Block flow
    // -----------------------------------------------------------------------------------------

    /// Lays out children in normal flow; returns (content height, last baseline).
    fn layout_flow(&mut self, children: &[NodeId], parent: NodeId, x: f32, y: f32, w: f32, cb_h: Option<f32>) -> (f32, Option<f32>) {
        let mut cursor = 0.0f32;
        let mut prev_margin = 0.0f32;
        let mut baseline = None;
        let mut run: Vec<NodeId> = Vec::new();
        let mut first = true;

        let flush_run = |eng: &mut Self, run: &mut Vec<NodeId>, cursor: &mut f32, prev_margin: &mut f32, baseline: &mut Option<f32>| {
            if run.is_empty() {
                return;
            }
            let has_content = run.iter().any(|n| match &eng.doc.node(*n).kind {
                NodeKind::Text(t) => !t.trim().is_empty() || eng.style(parent).white_space == WhiteSpace::Pre,
                NodeKind::Element(_) => true,
                _ => false,
            });
            if has_content {
                *cursor += *prev_margin;
                *prev_margin = 0.0;
                let r = eng.layout_inline(run, parent, x, y + *cursor, w);
                if r.height > 0.0 {
                    *baseline = r.baseline.map(|b| *cursor + b);
                }
                *cursor += r.height;
            }
            run.clear();
        };

        for &c in children {
            let Some(display) = self.display(c) else { continue };
            if display == Display::None {
                continue;
            }
            if self.is_out_of_flow(c) {
                self.defer_absolute(c, y + cursor + prev_margin);
                continue;
            }
            if display == Display::Contents {
                flush_run(self, &mut run, &mut cursor, &mut prev_margin, &mut baseline);
                let kids = self.doc.children(c).to_vec();
                let (h, bl) = self.layout_flow(&kids, c, x, y + cursor + prev_margin, w, cb_h);
                if h > 0.0 {
                    cursor += prev_margin + h;
                    prev_margin = 0.0;
                    baseline = bl.or(baseline);
                }
                continue;
            }
            if display.is_inline_level() {
                run.push(c);
                continue;
            }
            flush_run(self, &mut run, &mut cursor, &mut prev_margin, &mut baseline);
            // Block-level child with sibling margin collapsing.
            let m = self.mark();
            let r = self.layout_box(c, x, y + cursor, w, cb_h, Forced::default());
            let collapsed = if first { r.margin_top } else { prev_margin.max(r.margin_top) };
            let shift = collapsed - r.margin_top - if first { 0.0 } else { 0.0 };
            // Box was placed with its top margin at cursor; account for previous margin.
            let dy = if first { 0.0 } else { collapsed - r.margin_top };
            let _ = shift;
            self.translate_since(m, vec2(0.0, dy));
            cursor += dy + r.outer.y - r.margin_bottom;
            prev_margin = r.margin_bottom;
            if let Some(bl) = r.baseline {
                baseline = Some(cursor - (r.outer.y - r.margin_bottom) + bl);
            }
            first = false;
            let _ = c;
        }
        flush_run(self, &mut run, &mut cursor, &mut prev_margin, &mut baseline);
        cursor += prev_margin;
        (cursor, baseline)
    }

    // -----------------------------------------------------------------------------------------
    // Intrinsic sizes
    // -----------------------------------------------------------------------------------------

    /// Max-content width of the element's border box plus horizontal margins.
    fn intrinsic_width(&mut self, id: NodeId, avail: f32) -> f32 {
        let s = self.style(id);
        if s.display == Display::None {
            return 0.0;
        }
        let m = self.resolve4(&s.margin, avail);
        let p = self.resolve4(&s.padding, avail);
        let b = s.borders();
        let hx = p[1] + p[3] + b[1] + b[3];
        if let Some(w) = s.width.resolve(Some(avail)) {
            let w = if s.border_box { w } else { w + hx };
            return w + m[1] + m[3];
        }
        let content = if self.is_replaced(id) {
            self.replaced_size(id, None, None).x
        } else if s.display.is_flex() && s.flex_direction.is_row() {
            let gap = s.column_gap.resolve_or(avail, 0.0);
            let kids: Vec<NodeId> = self.flex_items(id);
            let n = kids.len();
            let sum: f32 = kids.iter().map(|k| self.item_intrinsic(*k, avail)).sum();
            sum + gap * n.saturating_sub(1) as f32
        } else if s.display.is_grid() {
            let cols = s.grid_columns.len().max(1);
            let gap = s.column_gap.resolve_or(avail, 0.0);
            let kids: Vec<NodeId> = self.doc.element_children(id).filter(|k| self.style(*k).display != Display::None).collect();
            let widest = kids.iter().map(|k| self.intrinsic_width(*k, avail)).fold(0.0, f32::max);
            widest * cols.min(kids.len().max(1)) as f32 + gap * (cols.min(kids.len().max(1)) - 1) as f32
        } else {
            self.flow_intrinsic(id, avail)
        };
        let mut w = content + hx;
        if let Some(max) = s.max_width.resolve(Some(avail)) {
            w = w.min(if s.border_box { max } else { max + hx });
        }
        if let Some(min) = s.min_width.resolve(Some(avail)) {
            w = w.max(if s.border_box { min } else { min + hx });
        }
        w + m[1] + m[3]
    }

    fn item_intrinsic(&mut self, id: NodeId, avail: f32) -> f32 {
        if self.doc.is_element(id) {
            self.intrinsic_width(id, avail)
        } else {
            let m = self.mark();
            let r = self.layout_inline(&[id], self.doc.parent(id).unwrap_or(id), 0.0, 0.0, f32::INFINITY);
            self.truncate(m);
            r.max_line
        }
    }

    fn flow_intrinsic(&mut self, id: NodeId, avail: f32) -> f32 {
        let mut widest = 0.0f32;
        let mut run = Vec::new();
        let kids = self.doc.children(id).to_vec();
        for c in kids.into_iter().chain(std::iter::once(NodeId(u32::MAX))) {
            let is_end = c.0 == u32::MAX;
            let inline = !is_end && self.display(c).map_or(false, |d| d.is_inline_level()) && !self.is_out_of_flow(c);
            if inline {
                run.push(c);
                continue;
            }
            if !run.is_empty() {
                let m = self.mark();
                let r = self.layout_inline(&run, id, 0.0, 0.0, f32::INFINITY);
                self.truncate(m);
                widest = widest.max(r.max_line);
                run.clear();
            }
            if is_end {
                break;
            }
            if self.display(c).map_or(false, |d| d != Display::None) && self.doc.is_element(c) && !self.is_out_of_flow(c) {
                widest = widest.max(self.intrinsic_width(c, avail));
            }
        }
        widest
    }

    // -----------------------------------------------------------------------------------------
    // Flexbox
    // -----------------------------------------------------------------------------------------

    fn flex_items(&self, id: NodeId) -> Vec<NodeId> {
        let mut items: Vec<NodeId> = self
            .doc
            .children(id)
            .iter()
            .copied()
            .filter(|c| match &self.doc.node(*c).kind {
                NodeKind::Element(_) => self.style(*c).display != Display::None && !self.is_out_of_flow(*c),
                NodeKind::Text(t) => !t.trim().is_empty(),
                _ => false,
            })
            .collect();
        items.sort_by_key(|c| if self.doc.is_element(*c) { self.style(*c).order } else { 0 });
        items
    }

    fn layout_flex(&mut self, id: NodeId, x: f32, y: f32, w: f32, h: Option<f32>) -> (f32, Option<f32>) {
        let s = self.style(id);
        for c in self.doc.children(id).to_vec() {
            if self.doc.is_element(c) && self.is_out_of_flow(c) {
                self.defer_absolute(c, y);
            }
        }
        let mut items = self.flex_items(id);
        if s.flex_direction.is_reverse() {
            items.reverse();
        }
        if items.is_empty() {
            return (0.0, None);
        }
        if s.flex_direction.is_row() {
            self.flex_row(id, s, &items, x, y, w, h)
        } else {
            self.flex_column(s, &items, x, y, w, h)
        }
    }

    fn flex_row(&mut self, parent: NodeId, s: &ComputedStyle, items: &[NodeId], x: f32, y: f32, w: f32, h: Option<f32>) -> (f32, Option<f32>) {
        let gap = s.column_gap.resolve_or(w, 0.0);
        let row_gap = s.row_gap.resolve_or(w, 0.0);
        struct It {
            id: NodeId,
            base: f32,
            margin_h: f32,
            grow: f32,
            shrink: f32,
            min: f32,
            max: f32,
            auto_left: bool,
            auto_right: bool,
            size: f32,
        }
        let mut its: Vec<It> = items
            .iter()
            .map(|&c| {
                if !self.doc.is_element(c) {
                    let iw = self.item_intrinsic(c, w);
                    return It { id: c, base: iw, margin_h: 0.0, grow: 0.0, shrink: 1.0, min: 0.0, max: f32::INFINITY, auto_left: false, auto_right: false, size: iw };
                }
                let cs = self.style(c);
                let m = self.resolve4(&cs.margin, w);
                let p = self.resolve4(&cs.padding, w);
                let b = cs.borders();
                let hx = p[1] + p[3] + b[1] + b[3];
                let to_border = |v: f32| if cs.border_box { v } else { v + hx };
                let base = match cs.flex_basis.resolve(Some(w)) {
                    Some(bv) if !cs.flex_basis.is_auto() => to_border(bv).max(hx),
                    _ => match cs.width.resolve(Some(w)) {
                        Some(wv) => to_border(wv),
                        None => self.intrinsic_width(c, w) - m[1] - m[3],
                    },
                };
                let min = cs.min_width.resolve(Some(w)).map(to_border).unwrap_or(if self.is_replaced(c) { base } else { hx });
                let max = cs.max_width.resolve(Some(w)).map(to_border).unwrap_or(f32::INFINITY);
                It {
                    id: c,
                    base,
                    margin_h: m[1] + m[3],
                    grow: cs.flex_grow,
                    shrink: cs.flex_shrink,
                    min,
                    max,
                    auto_left: cs.margin[3].is_auto(),
                    auto_right: cs.margin[1].is_auto(),
                    size: base.clamp(min, max.max(min)),
                }
            })
            .collect();

        // Break into lines.
        let mut lines: Vec<std::ops::Range<usize>> = Vec::new();
        let mut start = 0;
        let mut used = 0.0;
        for (i, it) in its.iter().enumerate() {
            let outer = it.size + it.margin_h;
            if s.flex_wrap && i > start && used + gap + outer > w + 0.5 {
                lines.push(start..i);
                start = i;
                used = 0.0;
            }
            used += if i > start { gap } else { 0.0 } + outer;
        }
        lines.push(start..its.len());

        let mut cursor_y = 0.0;
        let mut baseline = None;
        let definite_single = lines.len() == 1 && h.is_some();
        for (li, line) in lines.iter().enumerate() {
            let n = line.len();
            // Resolve flexible lengths (a couple of passes for min/max clamping).
            let mut frozen = vec![false; n];
            for _ in 0..3 {
                let used: f32 = its[line.clone()].iter().map(|it| it.size + it.margin_h).sum::<f32>() + gap * (n.saturating_sub(1)) as f32;
                let free = w - used;
                if free.abs() < 0.01 {
                    break;
                }
                if free > 0.0 {
                    let total: f32 = its[line.clone()].iter().zip(&frozen).filter(|(_, f)| !**f).map(|(it, _)| it.grow).sum();
                    if total <= 0.0 {
                        break;
                    }
                    for (k, it) in its[line.clone()].iter_mut().enumerate() {
                        if frozen[k] {
                            continue;
                        }
                        let target = it.size + free * it.grow / total;
                        if target > it.max {
                            it.size = it.max;
                            frozen[k] = true;
                        } else {
                            it.size = target;
                        }
                    }
                } else {
                    let total: f32 = its[line.clone()].iter().zip(&frozen).filter(|(_, f)| !**f).map(|(it, _)| it.shrink * it.base).sum();
                    if total <= 0.0 {
                        break;
                    }
                    for (k, it) in its[line.clone()].iter_mut().enumerate() {
                        if frozen[k] {
                            continue;
                        }
                        let target = it.size + free * it.shrink * it.base / total;
                        if target < it.min {
                            it.size = it.min;
                            frozen[k] = true;
                        } else {
                            it.size = target;
                        }
                    }
                }
            }
            // Lay out each item at its main size to get cross sizes.
            let mut marks = Vec::new();
            let mut cross = 0.0f32;
            let mut line_baseline = 0.0f32;
            for it in &its[line.clone()] {
                let m = self.mark();
                let r = if self.doc.is_element(it.id) {
                    self.layout_box(it.id, 0.0, 0.0, w, h, Forced { width: Some(it.size), ..Default::default() })
                } else {
                    let ir = self.layout_inline(&[it.id], parent, 0.0, 0.0, it.size);
                    BoxResult { outer: vec2(it.size, ir.height), baseline: ir.baseline, ..Default::default() }
                };
                cross = cross.max(r.outer.y);
                line_baseline = line_baseline.max(r.baseline.unwrap_or(r.outer.y));
                let sp = self.span_since(m);
                marks.push((sp, r));
            }
            if definite_single {
                cross = cross.max(h.unwrap());
            }
            // Stretch: re-layout items with auto height.
            for (k, it) in its[line.clone()].iter().enumerate() {
                if !self.doc.is_element(it.id) {
                    continue;
                }
                let cs = self.style(it.id);
                let align = if cs.align_self == Align::Auto { s.align_items } else { cs.align_self };
                if align == Align::Stretch && cs.height.is_auto() && (marks[k].1.outer.y - cross).abs() > 0.5 {
                    let r = marks[k].1;
                    let mh = r.margin_top + r.margin_bottom;
                    self.truncate_items_of(&mut marks, k);
                    let nm = self.mark();
                    let nr = self.layout_box(it.id, 0.0, 0.0, w, h, Forced { width: Some(it.size), height: Some((cross - mh).max(0.0)), shrink: false });
                    marks[k] = (self.span_since(nm), nr);
                }
            }
            // Main axis distribution.
            let used: f32 = its[line.clone()].iter().map(|it| it.size + it.margin_h).sum::<f32>() + gap * (n.saturating_sub(1)) as f32;
            let free = (w - used).max(0.0);
            let auto_count: usize = its[line.clone()].iter().map(|it| it.auto_left as usize + it.auto_right as usize).sum();
            let (mut offset, between) = if auto_count > 0 {
                (0.0, 0.0)
            } else {
                match s.justify_content {
                    Justify::Start => (0.0, 0.0),
                    Justify::End => (free, 0.0),
                    Justify::Center => (free / 2.0, 0.0),
                    Justify::SpaceBetween => (0.0, if n > 1 { free / (n - 1) as f32 } else { 0.0 }),
                    Justify::SpaceAround => (free / n as f32 / 2.0, free / n as f32),
                    Justify::SpaceEvenly => (free / (n + 1) as f32, free / (n + 1) as f32),
                }
            };
            let auto_share = if auto_count > 0 { free / auto_count as f32 } else { 0.0 };
            for (k, it) in its[line.clone()].iter().enumerate() {
                if it.auto_left {
                    offset += auto_share;
                }
                let (sp, r) = marks[k];
                let align = if self.doc.is_element(it.id) {
                    let cs = self.style(it.id);
                    if cs.align_self == Align::Auto { s.align_items } else { cs.align_self }
                } else {
                    s.align_items
                };
                let dy = match align {
                    Align::End => cross - r.outer.y,
                    Align::Center => (cross - r.outer.y) / 2.0,
                    Align::Baseline => line_baseline - r.baseline.unwrap_or(r.outer.y),
                    _ => 0.0,
                };
                self.translate_span(sp, vec2(x + offset, y + cursor_y + dy));
                if li == 0 && baseline.is_none() {
                    baseline = Some(cursor_y + dy + r.baseline.unwrap_or(r.outer.y));
                }
                offset += r.outer.x.max(it.size + it.margin_h) + gap + between;
                if it.auto_right {
                    offset += auto_share;
                }
            }
            cursor_y += cross;
            if li + 1 < lines.len() {
                cursor_y += row_gap;
            }
        }
        let _ = &mut its;
        (cursor_y, baseline)
    }

    /// Removes the paint items/boxes of flex item `k` and fixes up the later spans.
    fn truncate_items_of(&mut self, marks: &mut [(Span, BoxResult)], k: usize) {
        let (a, b) = marks[k].0;
        let items_removed = b.items - a.items;
        let boxes_removed = b.boxes - a.boxes;
        self.out.items.drain(a.items..b.items);
        self.out.boxes.drain(a.boxes..b.boxes);
        for ((s0, s1), _) in marks.iter_mut() {
            if s0.items >= b.items {
                s0.items -= items_removed;
                s1.items -= items_removed;
            }
            if s0.boxes >= b.boxes {
                s0.boxes -= boxes_removed;
                s1.boxes -= boxes_removed;
            }
        }
    }

    fn flex_column(&mut self, s: &ComputedStyle, items: &[NodeId], x: f32, y: f32, w: f32, h: Option<f32>) -> (f32, Option<f32>) {
        let gap = s.row_gap.resolve_or(w, 0.0);
        let mut placed = Vec::new();
        let mut total = 0.0;
        for (i, &c) in items.iter().enumerate() {
            let m = self.mark();
            let r = if self.doc.is_element(c) {
                let cs = self.style(c);
                let align = if cs.align_self == Align::Auto { s.align_items } else { cs.align_self };
                let shrink = align != Align::Stretch && cs.width.is_auto();
                self.layout_box(c, 0.0, 0.0, w, h, Forced { shrink, ..Default::default() })
            } else {
                let ir = self.layout_inline(&[c], self.doc.parent(c).unwrap_or(c), 0.0, 0.0, w);
                BoxResult { outer: vec2(ir.max_line, ir.height), baseline: ir.baseline, ..Default::default() }
            };
            total += r.outer.y + if i > 0 { gap } else { 0.0 };
            let sp = self.span_since(m);
            placed.push((c, sp, r));
        }
        // Grow items when the container has a definite height.
        let mut extra_grow = vec![0.0; placed.len()];
        if let Some(hh) = h {
            let free = hh - total;
            let grow: f32 = placed.iter().map(|(c, _, _)| if self.doc.is_element(*c) { self.style(*c).flex_grow } else { 0.0 }).sum();
            if free > 0.0 && grow > 0.0 {
                for (k, (c, _, _)) in placed.iter().enumerate() {
                    extra_grow[k] = free * self.style(*c).flex_grow / grow;
                }
            }
        }
        if extra_grow.iter().any(|g| *g > 0.0) {
            // Re-layout everything with the grown heights.
            let first = placed[0].1 .0;
            self.truncate(first);
            let mut again = Vec::new();
            total = 0.0;
            for (k, (c, _, r)) in placed.iter().enumerate() {
                let m = self.mark();
                let nr = if extra_grow[k] > 0.0 {
                    let mh = r.margin_top + r.margin_bottom;
                    self.layout_box(*c, 0.0, 0.0, w, h, Forced { height: Some(r.outer.y - mh + extra_grow[k]), ..Default::default() })
                } else if self.doc.is_element(*c) {
                    self.layout_box(*c, 0.0, 0.0, w, h, Forced::default())
                } else {
                    let ir = self.layout_inline(&[*c], self.doc.parent(*c).unwrap_or(*c), 0.0, 0.0, w);
                    BoxResult { outer: vec2(ir.max_line, ir.height), baseline: ir.baseline, ..Default::default() }
                };
                total += nr.outer.y + if k > 0 { gap } else { 0.0 };
                let sp = self.span_since(m);
                again.push((*c, sp, nr));
            }
            placed = again;
        }
        let free = h.map_or(0.0, |hh| (hh - total).max(0.0));
        let n = placed.len();
        let (mut offset, between) = match s.justify_content {
            Justify::Start => (0.0, 0.0),
            Justify::End => (free, 0.0),
            Justify::Center => (free / 2.0, 0.0),
            Justify::SpaceBetween => (0.0, if n > 1 { free / (n - 1) as f32 } else { 0.0 }),
            Justify::SpaceAround => (free / n as f32 / 2.0, free / n as f32),
            Justify::SpaceEvenly => (free / (n + 1) as f32, free / (n + 1) as f32),
        };
        let mut baseline = None;
        for (c, m, r) in &placed {
            let align = if self.doc.is_element(*c) {
                let cs = self.style(*c);
                if cs.align_self == Align::Auto { s.align_items } else { cs.align_self }
            } else {
                s.align_items
            };
            let dx = match align {
                Align::End => w - r.outer.x,
                Align::Center => (w - r.outer.x) / 2.0,
                _ => 0.0,
            };
            self.translate_span(*m, vec2(x + dx, y + offset));
            if baseline.is_none() {
                baseline = r.baseline.map(|b| offset + b);
            }
            offset += r.outer.y + gap + between;
        }
        (h.map_or(total, |hh| hh.max(total)).max(offset - gap - between).max(total), baseline)
    }

    // -----------------------------------------------------------------------------------------
    // Grid (column tracks + auto rows)
    // -----------------------------------------------------------------------------------------

    fn layout_grid(&mut self, id: NodeId, x: f32, y: f32, w: f32, _h: Option<f32>) -> (f32, Option<f32>) {
        let s = self.style(id);
        let col_gap = s.column_gap.resolve_or(w, 0.0);
        let row_gap = s.row_gap.resolve_or(w, 0.0);
        let tracks = if s.grid_columns.is_empty() { vec![Track::Fr(1.0)] } else { s.grid_columns.clone() };
        let n = tracks.len();
        let fixed: f32 = tracks.iter().map(|t| if let Track::Fixed(l) = t { l.resolve_or(w, 0.0) } else { 0.0 }).sum();
        let fr_total: f32 = tracks.iter().map(|t| match t { Track::Fr(f) => *f, Track::Auto => 1.0, _ => 0.0 }).sum();
        let free = (w - fixed - col_gap * (n - 1) as f32).max(0.0);
        let widths: Vec<f32> = tracks
            .iter()
            .map(|t| match t {
                Track::Fixed(l) => l.resolve_or(w, 0.0),
                Track::Fr(f) => free * f / fr_total.max(0.0001),
                Track::Auto => free / fr_total.max(0.0001),
            })
            .collect();
        let mut col_x = Vec::with_capacity(n);
        let mut acc = 0.0;
        for cw in &widths {
            col_x.push(acc);
            acc += cw + col_gap;
        }
        for c in self.doc.children(id).to_vec() {
            if self.doc.is_element(c) && self.is_out_of_flow(c) {
                self.defer_absolute(c, y);
            }
        }
        let items = self.flex_items(id);
        let mut cursor_y = 0.0;
        let mut col = 0;
        let mut row: Vec<(NodeId, Span, BoxResult, usize, f32)> = Vec::new();
        let mut baseline = None;
        let mut rows: Vec<(f32, f32)> = Vec::new();
        let mut flush_row = |eng: &mut Self, row: &mut Vec<(NodeId, Span, BoxResult, usize, f32)>, cursor_y: &mut f32, last: bool| {
            if row.is_empty() {
                return;
            }
            let height = row.iter().map(|r| r.2.outer.y).fold(0.0, f32::max);
            // Stretch items to the row height.
            let mut final_row = Vec::new();
            let first_mark = row[0].1 .0;
            let needs_stretch = row.iter().any(|(c, _, r, _, _)| {
                eng.doc.is_element(*c) && eng.style(*c).height.is_auto() && (r.outer.y - height).abs() > 0.5 && matches!(eng.style(id).align_items, Align::Stretch)
            });
            if needs_stretch {
                eng.truncate(first_mark);
                for (c, _, r, cx, cw) in row.iter() {
                    let m = eng.mark();
                    let nr = if eng.doc.is_element(*c) {
                        let mh = r.margin_top + r.margin_bottom;
                        let cs = eng.style(*c);
                        let mm = eng.resolve4(&cs.margin, *cw);
                        eng.layout_box(*c, 0.0, 0.0, *cw, None, Forced { width: Some(*cw - mm[1] - mm[3]), height: Some(height - mh), shrink: false })
                    } else {
                        let ir = eng.layout_inline(&[*c], id, 0.0, 0.0, *cw);
                        BoxResult { outer: vec2(*cw, ir.height), baseline: ir.baseline, ..Default::default() }
                    };
                    final_row.push((*c, eng.span_since(m), nr, *cx, *cw));
                }
            } else {
                final_row = row.clone();
            }
            for (_, m, r, cx, _) in &final_row {
                let dy = match eng.style(id).align_items {
                    Align::Center => (height - r.outer.y) / 2.0,
                    Align::End => height - r.outer.y,
                    _ => 0.0,
                };
                eng.translate_span(*m, vec2(x + col_x[*cx], y + *cursor_y + dy));
            }
            if baseline.is_none() {
                baseline = final_row[0].2.baseline.map(|b| *cursor_y + b);
            }
            rows.push((y + *cursor_y, height));
            *cursor_y += height + if last { 0.0 } else { row_gap };
            row.clear();
        };
        for (i, &c) in items.iter().enumerate() {
            let span = if self.doc.is_element(c) { self.style(c).grid_column_span.min(n).max(1) } else { 1 };
            if col + span > n {
                flush_row(self, &mut row, &mut cursor_y, false);
                col = 0;
            }
            let cw: f32 = widths[col..col + span].iter().sum::<f32>() + col_gap * (span - 1) as f32;
            let m = self.mark();
            let r = if self.doc.is_element(c) {
                let cs = self.style(c);
                let shrink = !cs.width.is_auto() || matches!(cs.align_self, Align::Center | Align::Start | Align::End);
                self.layout_box(c, 0.0, 0.0, cw, None, Forced { width: if shrink { None } else { Some(cw - { let mm = self.resolve4(&cs.margin, cw); mm[1] + mm[3] }) }, ..Default::default() })
            } else {
                let ir = self.layout_inline(&[c], id, 0.0, 0.0, cw);
                BoxResult { outer: vec2(cw, ir.height), baseline: ir.baseline, ..Default::default() }
            };
            let sp = self.span_since(m);
            row.push((c, sp, r, col, cw));
            col += span;
            if col >= n {
                let last = i + 1 == items.len();
                flush_row(self, &mut row, &mut cursor_y, last);
                col = 0;
            }
        }
        flush_row(self, &mut row, &mut cursor_y, true);
        let cols = col_x.iter().zip(&widths).map(|(cx, cw)| (x + cx, *cw)).collect();
        if let Some(bx) = self.out.boxes.iter_mut().rev().find(|b| b.node == id) {
            bx.grid = Some(GridLines { cols, rows });
        }
        (cursor_y, baseline)
    }

    // -----------------------------------------------------------------------------------------
    // Replaced elements
    // -----------------------------------------------------------------------------------------

    fn attr_px(&self, id: NodeId, name: &str) -> Option<f32> {
        self.doc.element(id)?.attr(name)?.trim().trim_end_matches("px").parse::<f32>().ok().map(|v| v * self.zoom)
    }

    /// Content size of a replaced element, given optional used width/height.
    fn replaced_size(&mut self, id: NodeId, width: Option<f32>, height: Option<f32>) -> Vec2 {
        let s = self.style(id);
        let el = self.doc.element(id).unwrap();
        let z = self.zoom;
        let tag = el.tag.as_str();
        let intrinsic: Vec2 = match tag {
            "img" => {
                let src = el.attr("src").unwrap_or("").to_string();
                match self.images.image_size(&src) {
                    Some(sz) => sz * z,
                    None => vec2(self.attr_px(id, "width").unwrap_or(160.0 * z), self.attr_px(id, "height").unwrap_or(100.0 * z)),
                }
            }
            "input" => {
                let ty = el.attr("type").unwrap_or("text").to_ascii_lowercase();
                match ty.as_str() {
                    "checkbox" | "radio" => vec2(13.0 * z, 13.0 * z),
                    "submit" | "button" | "reset" => {
                        let label = el.attr("value").unwrap_or(if ty == "submit" { "Submit" } else if ty == "reset" { "Reset" } else { "" }).to_string();
                        let g = self.text_galley(&label, s, Color32::BLACK, false);
                        vec2(g.size().x, s.line_height)
                    }
                    "range" => vec2(130.0 * z, 16.0 * z),
                    "color" => vec2(50.0 * z, 27.0 * z),
                    _ => vec2(160.0 * z, s.line_height),
                }
            }
            "select" => {
                let label = self.select_label(id);
                let g = self.text_galley(&label, s, Color32::BLACK, false);
                vec2(g.size().x + 24.0 * z, s.line_height)
            }
            "textarea" => vec2(180.0 * z, s.line_height * 2.0),
            "svg" => vec2(self.attr_px(id, "width").unwrap_or(24.0 * z), self.attr_px(id, "height").unwrap_or(24.0 * z)),
            "audio" => vec2(300.0 * z, 54.0 * z),
            _ => vec2(self.attr_px(id, "width").unwrap_or(300.0 * z), self.attr_px(id, "height").unwrap_or(150.0 * z)),
        };
        let ratio = if intrinsic.y > 0.0 { intrinsic.x / intrinsic.y } else { 1.0 };
        let ratio = s.aspect_ratio.unwrap_or(ratio);
        let css_w = s.width.resolve(None).map(|w| if s.border_box { w - self.h_extra(s) } else { w });
        let css_h = s.height.resolve(None).map(|h| if s.border_box { h - self.v_extra(s) } else { h });
        let w = width.or(css_w);
        let h = height.or(css_h);
        match (w, h) {
            (Some(w), Some(h)) => vec2(w, h),
            (Some(w), None) if tag == "img" || tag == "video" || tag == "svg" => vec2(w, w / ratio),
            (Some(w), None) => vec2(w, intrinsic.y),
            (None, Some(h)) if tag == "img" || tag == "video" || tag == "svg" => vec2(h * ratio, h),
            (None, Some(h)) => vec2(intrinsic.x, h),
            (None, None) => intrinsic,
        }
    }

    fn h_extra(&self, s: &ComputedStyle) -> f32 {
        let b = s.borders();
        s.padding[1].resolve_or(0.0, 0.0) + s.padding[3].resolve_or(0.0, 0.0) + b[1] + b[3]
    }

    fn v_extra(&self, s: &ComputedStyle) -> f32 {
        let b = s.borders();
        s.padding[0].resolve_or(0.0, 0.0) + s.padding[2].resolve_or(0.0, 0.0) + b[0] + b[2]
    }

    fn select_label(&self, id: NodeId) -> String {
        let options = self.doc.find_all(id, "option");
        let chosen = options
            .iter()
            .find(|o| self.doc.element(**o).map_or(false, |e| e.attr("selected").is_some()))
            .or(options.first());
        chosen.map(|o| self.doc.text_content(*o).trim().to_string()).unwrap_or_default()
    }

    fn paint_replaced(&mut self, id: NodeId, rect: Rect) {
        let s = self.style(id);
        if !s.visible {
            return;
        }
        let el = self.doc.element(id).unwrap();
        let tag = el.tag.clone();
        let gray = self.color(Color([117, 117, 117, 255]));
        let text_color = self.color(s.color);
        match tag.as_str() {
            "img" => {
                let src = el.attr("src").unwrap_or("").to_string();
                if self.images.image_size(&src).is_some() {
                    let tint = Color32::from_white_alpha((255.0 * self.opacity) as u8);
                    self.out.items.push(Item::Image { rect, src, radius: s.border_radius[0], tint });
                } else {
                    let alt = el.attr("alt").unwrap_or("image").to_string();
                    self.out.items.push(Item::Placeholder { rect, label: alt });
                }
            }
            "input" => {
                let ty = el.attr("type").unwrap_or("text").to_ascii_lowercase();
                match ty.as_str() {
                    "checkbox" | "radio" => {
                        self.out.items.push(Item::Check { rect, round: ty == "radio", checked: el.attr("checked").is_some() });
                    }
                    "submit" | "button" | "reset" => {
                        let label = el.attr("value").unwrap_or(if ty == "submit" { "Submit" } else if ty == "reset" { "Reset" } else { "" }).to_string();
                        let g = self.text_galley(&label, s, text_color, false);
                        let pos = pos2(rect.center().x - g.size().x / 2.0, rect.center().y - g.size().y / 2.0);
                        self.out.items.push(Item::Text { pos, galley: g, node: None });
                    }
                    _ => {
                        let (txt, col) = match el.attr("value").filter(|v| !v.is_empty()) {
                            Some(v) => (if ty == "password" { "•".repeat(v.chars().count()) } else { v.to_string() }, text_color),
                            None => (el.attr("placeholder").unwrap_or("").to_string(), gray),
                        };
                        if !txt.is_empty() {
                            let g = self.text_galley(&txt, s, col, false);
                            self.out.items.push(Item::PushClip(rect));
                            self.out.items.push(Item::Text { pos: pos2(rect.min.x, rect.center().y - g.size().y / 2.0), galley: g, node: None });
                            self.out.items.push(Item::PopClip);
                        }
                    }
                }
            }
            "select" => {
                let label = self.select_label(id);
                let g = self.text_galley(&label, s, text_color, false);
                self.out.items.push(Item::Text { pos: pos2(rect.min.x, rect.center().y - g.size().y / 2.0), galley: g, node: None });
                let arrow = self.text_galley("▼", s, text_color, false);
                self.out.items.push(Item::Text { pos: pos2(rect.max.x - arrow.size().x - 2.0, rect.center().y - arrow.size().y / 2.0), galley: arrow, node: None });
            }
            "textarea" => {
                let content = self.doc.text_content(id);
                let (txt, col) = if content.is_empty() {
                    (el.attr("placeholder").unwrap_or("").to_string(), gray)
                } else {
                    (content, text_color)
                };
                if !txt.is_empty() {
                    let mut job = LayoutJob::single_section(txt, self.text_format(s, col));
                    job.wrap.max_width = rect.width();
                    let g = self.fonts.layout_job(job);
                    self.out.items.push(Item::PushClip(rect));
                    self.out.items.push(Item::Text { pos: rect.min, galley: g, node: None });
                    self.out.items.push(Item::PopClip);
                }
            }
            other => {
                let label = match other {
                    "video" => "► video".to_string(),
                    "audio" => "♪ audio".to_string(),
                    "iframe" => format!("iframe: {}", el.attr("src").unwrap_or("")),
                    "svg" => "svg".to_string(),
                    "canvas" => "canvas".to_string(),
                    o => o.to_string(),
                };
                self.out.items.push(Item::Placeholder { rect, label });
            }
        }
    }

    // -----------------------------------------------------------------------------------------
    // Text
    // -----------------------------------------------------------------------------------------

    fn text_format(&self, s: &ComputedStyle, color: Color32) -> TextFormat {
        let stroke = Stroke::new((s.font_size / 14.0).max(1.0), color);
        TextFormat {
            font_id: FontId::new(s.font_size.max(1.0), font_family(s)),
            extra_letter_spacing: s.letter_spacing,
            color,
            italics: s.italic,
            underline: if s.underline { stroke } else { Stroke::NONE },
            strikethrough: if s.line_through { stroke } else { Stroke::NONE },
            ..Default::default()
        }
    }

    fn text_galley(&self, text: &str, s: &ComputedStyle, color: Color32, _wrap: bool) -> Arc<Galley> {
        let job = LayoutJob::single_section(text.to_string(), self.text_format(s, color));
        self.fonts.layout_job(job)
    }

    fn space_width(&mut self, s: &ComputedStyle) -> f32 {
        let fam = font_family(s);
        let key = (fam.clone(), s.font_size.to_bits());
        if let Some(w) = self.space_cache.get(&key) {
            return *w + s.letter_spacing;
        }
        let a = self.fonts.layout_no_wrap("x x".into(), FontId::new(s.font_size.max(1.0), fam.clone()), Color32::BLACK).size().x;
        let b = self.fonts.layout_no_wrap("xx".into(), FontId::new(s.font_size.max(1.0), fam), Color32::BLACK).size().x;
        let w = (a - b).max(s.font_size * 0.2);
        self.space_cache.insert(key, w);
        w + s.letter_spacing
    }

    /// Collects inline pieces from `nodes`.
    fn collect_pieces(&mut self, nodes: &[NodeId], chain: &mut Vec<NodeId>, out: &mut Vec<Piece>) {
        for &n in nodes {
            match &self.doc.node(n).kind {
                NodeKind::Text(t) => {
                    let parent = self.doc.parent(n).unwrap_or(n);
                    let s = self.style(parent);
                    if !s.visible && false {
                        continue;
                    }
                    let mut text = t.clone();
                    match s.text_transform {
                        TextTransform::Uppercase => text = text.to_uppercase(),
                        TextTransform::Lowercase => text = text.to_lowercase(),
                        TextTransform::Capitalize => {
                            let mut cap = String::with_capacity(text.len());
                            let mut at_start = true;
                            for ch in text.chars() {
                                if at_start && ch.is_alphabetic() {
                                    cap.extend(ch.to_uppercase());
                                    at_start = false;
                                } else {
                                    if ch.is_whitespace() {
                                        at_start = true;
                                    }
                                    cap.push(ch);
                                }
                            }
                            text = cap;
                        }
                        TextTransform::None => {}
                    }
                    let preserve = matches!(s.white_space, WhiteSpace::Pre | WhiteSpace::PreWrap);
                    if preserve {
                        for (i, line) in text.split('\n').enumerate() {
                            if i > 0 {
                                out.push(Piece::Break { style_node: parent });
                            }
                            if !line.is_empty() {
                                let line = line.replace('\t', "    ");
                                if s.white_space == WhiteSpace::PreWrap {
                                    for (j, word) in line.split(' ').enumerate() {
                                        if j > 0 {
                                            out.push(Piece::Space { style_node: parent, chain: chain.clone(), forced: true });
                                        }
                                        if !word.is_empty() {
                                            out.push(Piece::Word { text: word.to_string(), style_node: parent, chain: chain.clone(), nowrap: false });
                                        }
                                    }
                                } else {
                                    out.push(Piece::Word { text: line, style_node: parent, chain: chain.clone(), nowrap: true });
                                }
                            }
                        }
                    } else {
                        let nowrap = s.white_space == WhiteSpace::NoWrap;
                        let mut word = String::new();
                        for ch in text.chars() {
                            if ch.is_ascii_whitespace() {
                                if !word.is_empty() {
                                    out.push(Piece::Word { text: std::mem::take(&mut word), style_node: parent, chain: chain.clone(), nowrap });
                                }
                                if !matches!(out.last(), Some(Piece::Space { .. })) {
                                    out.push(Piece::Space { style_node: parent, chain: chain.clone(), forced: false });
                                }
                            } else {
                                word.push(ch);
                            }
                        }
                        if !word.is_empty() {
                            out.push(Piece::Word { text: word, style_node: parent, chain: chain.clone(), nowrap });
                        }
                    }
                }
                NodeKind::Element(e) => {
                    let s = self.style(n);
                    if s.display == Display::None {
                        continue;
                    }
                    if self.is_out_of_flow(n) {
                        out.push(Piece::Absolute(n));
                        continue;
                    }
                    if e.tag == "br" {
                        out.push(Piece::Break { style_node: n });
                        continue;
                    }
                    if e.tag == "wbr" {
                        continue;
                    }
                    if s.display == Display::Inline && !self.is_replaced(n) {
                        out.push(Piece::Open(n));
                        chain.push(n);
                        let kids = self.doc.children(n).to_vec();
                        self.collect_pieces(&kids, chain, out);
                        chain.pop();
                        out.push(Piece::Close(n));
                    } else {
                        out.push(Piece::Atom { id: n, chain: chain.clone() });
                    }
                }
                _ => {}
            }
        }
    }

    /// Inline formatting context for `nodes` inside block `parent`.
    fn layout_inline(&mut self, nodes: &[NodeId], parent: NodeId, x: f32, y: f32, width: f32) -> InlineResult {
        let ps = self.style(parent);
        let mut pieces = Vec::new();
        self.collect_pieces(nodes, &mut Vec::new(), &mut pieces);
        // Trim leading/trailing collapsible spaces.
        while matches!(pieces.first(), Some(Piece::Space { forced: false, .. })) {
            pieces.remove(0);
        }
        while matches!(pieces.last(), Some(Piece::Space { forced: false, .. })) {
            pieces.pop();
        }
        let run_start = self.mark();

        // Measure & place pieces into lines.
        let mut lines: Vec<Line> = vec![Line::default()];
        let mut cursor = 0.0f32;
        let mut pending_space: Option<(f32, NodeId, Vec<NodeId>)> = None;
        for piece in pieces {
            match piece {
                Piece::Word { text, style_node, chain, nowrap } => {
                    let s = self.style(style_node);
                    let color = self.color(s.color);
                    let galley = self.text_galley(&text, s, color, false);
                    let w = galley.size().x;
                    let space_w = pending_space.as_ref().map_or(0.0, |p| p.0);
                    let line_empty = lines.last().unwrap().frags.is_empty();
                    let can_wrap = !(nowrap && s.white_space != WhiteSpace::Normal) || true;
                    if !line_empty && cursor + space_w + w > width + 0.5 && can_wrap && !matches!(ps.white_space, WhiteSpace::NoWrap | WhiteSpace::Pre) {
                        lines.push(Line::default());
                        cursor = 0.0;
                        pending_space = None;
                    } else if let Some((sw, sn, sc)) = pending_space.take() {
                        if !lines.last().unwrap().frags.is_empty() {
                            lines.last_mut().unwrap().frags.push(Frag::Space { x: cursor, w: sw, style_node: sn, chain: sc });
                            cursor += sw;
                        }
                    }
                    let lh = s.line_height;
                    let row_h = galley.size().y;
                    let half = (lh - row_h) / 2.0;
                    let above = half + row_h * ASCENT;
                    lines.last_mut().unwrap().push_metrics(above, lh - above);
                    lines.last_mut().unwrap().frags.push(Frag::Text { x: cursor, w, galley, text, style_node, chain, above_glyph: row_h * ASCENT });
                    cursor += w;
                }
                Piece::Space { style_node, chain, forced } => {
                    let s = self.style(style_node);
                    let sw = self.space_width(s);
                    if forced {
                        if let Some((psw, _, _)) = pending_space.take() {
                            cursor += psw;
                        }
                        lines.last_mut().unwrap().frags.push(Frag::Space { x: cursor, w: sw, style_node, chain });
                        cursor += sw;
                    } else if pending_space.is_none() {
                        pending_space = Some((sw, style_node, chain));
                    }
                }
                Piece::Break { style_node } => {
                    let s = self.style(style_node);
                    let lh = s.line_height;
                    let above = (lh - s.font_size) / 2.0 + s.font_size * ASCENT;
                    lines.last_mut().unwrap().push_metrics(above, lh - above);
                    lines.last_mut().unwrap().frags.push(Frag::Marker);
                    lines.push(Line::default());
                    cursor = 0.0;
                    pending_space = None;
                }
                Piece::Open(n) | Piece::Close(n) => {
                    let is_open = matches!(piece, Piece::Open(_));
                    let s = self.style(n);
                    let side = if is_open { 3 } else { 1 };
                    let extra = s.margin[side].resolve_or(width, 0.0)
                        + s.padding[side].resolve_or(width, 0.0)
                        + s.borders()[side];
                    if is_open {
                        if let Some((sw, sn, sc)) = pending_space.take() {
                            if !lines.last().unwrap().frags.is_empty() {
                                lines.last_mut().unwrap().frags.push(Frag::Space { x: cursor, w: sw, style_node: sn, chain: sc });
                                cursor += sw;
                            }
                        }
                    }
                    lines.last_mut().unwrap().frags.push(Frag::Edge { x: cursor, w: extra, node: n, open: is_open });
                    cursor += extra;
                }
                Piece::Atom { id, chain } => {
                    let m = self.mark();
                    let avail = if width.is_finite() { width } else { self.viewport.x };
                    let r = self.layout_box(id, 0.0, 0.0, avail, None, Forced { shrink: true, ..Default::default() });
                    let space_w = pending_space.as_ref().map_or(0.0, |p| p.0);
                    let line_empty = lines.last().unwrap().frags.is_empty();
                    if !line_empty && cursor + space_w + r.outer.x > width + 0.5 && ps.white_space != WhiteSpace::NoWrap {
                        lines.push(Line::default());
                        cursor = 0.0;
                        pending_space = None;
                    } else if let Some((sw, sn, sc)) = pending_space.take() {
                        if !line_empty {
                            lines.last_mut().unwrap().frags.push(Frag::Space { x: cursor, w: sw, style_node: sn, chain: sc });
                            cursor += sw;
                        }
                    }
                    let above = r.baseline.unwrap_or(r.outer.y);
                    lines.last_mut().unwrap().push_metrics(above, r.outer.y - above);
                    let sp = self.span_since(m);
                    lines.last_mut().unwrap().frags.push(Frag::Atom { x: cursor, mark: sp, size: r.outer, above, chain });
                    cursor += r.outer.x;
                }
                Piece::Absolute(n) => {
                    self.defer_absolute(n, y);
                }
            }
        }

        // Strut.
        let strut_above = (ps.line_height - ps.font_size) / 2.0 + ps.font_size * ASCENT;
        let strut_below = ps.line_height - strut_above;

        let mut top = 0.0f32;
        let mut max_line = 0.0f32;
        let mut last_baseline = None;
        let mut texts: Vec<Item> = Vec::new();
        let mut owner_rects: HashMap<NodeId, Rect> = HashMap::new();
        let mut owner_order: Vec<NodeId> = Vec::new();
        let add_owner = |owner_rects: &mut HashMap<NodeId, Rect>, owner_order: &mut Vec<NodeId>, n: NodeId, r: Rect| {
            owner_rects
                .entry(n)
                .and_modify(|e| *e = e.union(r))
                .or_insert_with(|| {
                    owner_order.push(n);
                    r
                });
        };
        let line_count = lines.len();
        for (li, line) in lines.into_iter().enumerate() {
            if line.frags.is_empty() && li + 1 == line_count && li > 0 {
                break;
            }
            let has_content = line.frags.iter().any(|f| !matches!(f, Frag::Space { .. }));
            let (above, below) = if has_content || li + 1 < line_count {
                (line.above.max(strut_above), line.below.max(strut_below))
            } else {
                (0.0, 0.0)
            };
            let line_w = line.frags.iter().filter(|f| !matches!(f, Frag::Space { .. }) || true).map(|f| f.right()).fold(0.0, f32::max);
            // Trailing space should not count for alignment.
            let line_w = match line.frags.last() {
                Some(Frag::Space { x, .. }) => *x,
                _ => line_w,
            };
            max_line = max_line.max(line_w);
            let shift = if width.is_finite() {
                match ps.text_align {
                    TextAlign::Center => ((width - line_w) / 2.0).max(0.0),
                    TextAlign::Right => (width - line_w).max(0.0),
                    _ => 0.0,
                }
            } else {
                0.0
            };
            let baseline_y = y + top + above;
            // Merge text frags with identical style into runs.
            let mut i = 0;
            let frags = line.frags;
            while i < frags.len() {
                match &frags[i] {
                    Frag::Text { x: fx, style_node, chain, above_glyph, .. } => {
                        let mut j = i;
                        let mut text = String::new();
                        let mut end_x = *fx;
                        while j < frags.len() {
                            match &frags[j] {
                                Frag::Text { style_node: sn, text: t, x, w, .. } if sn == style_node => {
                                    text.push_str(t);
                                    end_x = x + w;
                                }
                                Frag::Space { style_node: sn, .. } if sn == style_node && matches!(frags.get(j + 1), Some(Frag::Text { style_node: sn2, .. }) if sn2 == style_node) => {
                                    text.push(' ');
                                }
                                _ => break,
                            }
                            j += 1;
                        }
                        let s = self.style(*style_node);
                        let galley = if j == i + 1 {
                            if let Frag::Text { galley, .. } = &frags[i] { galley.clone() } else { unreachable!() }
                        } else {
                            self.text_galley(&text, s, self.color(s.color), false)
                        };
                        let gy = baseline_y - above_glyph;
                        let pos = pos2(x + shift + fx, gy);
                        let rect = Rect::from_min_size(pos2(pos.x, baseline_y - s.font_size * ASCENT - (s.line_height - s.font_size) / 2.0), vec2(end_x - fx, s.line_height));
                        for c in chain {
                            add_owner(&mut owner_rects, &mut owner_order, *c, rect);
                        }
                        if s.visible {
                            if !s.text_shadow.is_empty() {
                                texts.push(Item::Glow { pos, galley: galley.clone(), shadows: self.glows(&s.text_shadow) });
                            }
                            texts.push(Item::Text { pos, galley, node: Some(*style_node) });
                        }
                        i = j;
                    }
                    Frag::Space { x: fx, w, style_node, chain } => {
                        let s = self.style(*style_node);
                        let rect = Rect::from_min_size(pos2(x + shift + fx, baseline_y - s.font_size * ASCENT - (s.line_height - s.font_size) / 2.0), vec2(*w, s.line_height));
                        for c in chain {
                            add_owner(&mut owner_rects, &mut owner_order, *c, rect);
                        }
                        i += 1;
                    }
                    Frag::Edge { x: fx, w, node, open } => {
                        let s = self.style(*node);
                        let rect = Rect::from_min_size(pos2(x + shift + fx, baseline_y - s.font_size * ASCENT - (s.line_height - s.font_size) / 2.0), vec2(*w, s.line_height));
                        // Edges belong to the element itself and its ancestors in the chain.
                        add_owner(&mut owner_rects, &mut owner_order, *node, rect);
                        let _ = open;
                        i += 1;
                    }
                    Frag::Atom { x: fx, mark, size, above: a, chain } => {
                        let pos = vec2(x + shift + fx, baseline_y - a);
                        self.translate_span(*mark, pos);
                        let rect = Rect::from_min_size(pos.to_pos2(), *size);
                        for c in chain {
                            add_owner(&mut owner_rects, &mut owner_order, *c, rect);
                        }
                        i += 1;
                    }
                    Frag::Marker => i += 1,
                }
            }
            last_baseline = Some(top + above);
            top += above + below;
        }

        // Inline element backgrounds/borders, painted behind the run's text.
        let mut bgs = Vec::new();
        for n in &owner_order {
            let s = self.style(*n);
            let rect = owner_rects[n];
            // Expand vertically by padding (visual only).
            let pt = s.padding[0].resolve_or(width, 0.0) + s.borders()[0];
            let pb = s.padding[2].resolve_or(width, 0.0) + s.borders()[2];
            let ml = s.margin[3].resolve_or(width, 0.0);
            let mr = s.margin[1].resolve_or(width, 0.0);
            let border_rect = Rect::from_min_max(pos2(rect.min.x + ml, rect.min.y - pt + (s.line_height - s.font_size * 1.15) / 2.0), pos2(rect.max.x - mr, rect.max.y + pb - (s.line_height - s.font_size * 1.15) / 2.0));
            if (!s.background_color.is_transparent() || s.has_border() || !matches!(s.background, Background::None)) && s.visible {
                bgs.push(self.box_paint(s, border_rect));
            }
            let p = self.resolve4(&s.padding, width);
            self.out.boxes.push(HitBox {
                node: *n,
                rect: border_rect,
                margin: self.resolve4(&s.margin, width),
                padding: p,
                border: s.borders(),
                depth: self.depth(*n),
                inline: true,
                horizontal_children: true,
                grid: None,
            });
        }
        let insert_at = run_start.items;
        let n_bgs = bgs.len();
        self.out.items.splice(insert_at..insert_at, bgs);
        let _ = n_bgs;
        self.out.items.extend(texts);

        InlineResult { height: top, baseline: last_baseline, max_line }
    }
}

struct InlineResult {
    height: f32,
    baseline: Option<f32>,
    max_line: f32,
}

enum Piece {
    Word { text: String, style_node: NodeId, chain: Vec<NodeId>, nowrap: bool },
    Space { style_node: NodeId, chain: Vec<NodeId>, forced: bool },
    Break { style_node: NodeId },
    Open(NodeId),
    Close(NodeId),
    Atom { id: NodeId, chain: Vec<NodeId> },
    Absolute(NodeId),
}

enum Frag {
    Text { x: f32, w: f32, galley: Arc<Galley>, text: String, style_node: NodeId, chain: Vec<NodeId>, above_glyph: f32 },
    Space { x: f32, w: f32, style_node: NodeId, chain: Vec<NodeId> },
    Edge { x: f32, w: f32, node: NodeId, open: bool },
    Atom { x: f32, mark: Span, size: Vec2, above: f32, chain: Vec<NodeId> },
    Marker,
}

impl Frag {
    fn right(&self) -> f32 {
        match self {
            Frag::Text { x, w, .. } | Frag::Space { x, w, .. } | Frag::Edge { x, w, .. } => x + w,
            Frag::Atom { x, size, .. } => x + size.x,
            Frag::Marker => 0.0,
        }
    }
}

#[derive(Default)]
struct Line {
    frags: Vec<Frag>,
    above: f32,
    below: f32,
}

impl Line {
    fn push_metrics(&mut self, above: f32, below: f32) {
        self.above = self.above.max(above);
        self.below = self.below.max(below);
    }
}
