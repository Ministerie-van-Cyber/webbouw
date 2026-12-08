//! Nietje: an optional office-supply assistant (a staple, not a paperclip) that pops up with
//! web-design tips that fit the page you're editing. In chaos mode it works against you:
//! it nudges elements, recolours headings, shuffles sections and refuses deletions. Every
//! bit of chaos is a normal edit, so Ctrl+Z undoes it.
//!
//! Borrowed (with love) from pixelslop.

use std::time::{Duration, Instant};

use egui::{Color32, Pos2, Rect, Sense, Vec2};
use webcraft_core::dom::{Document, NodeId};

use crate::app::{RightTab, WebCraftApp, DEVICES};

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum Mode {
    Off,
    Helpful,
    Chaos,
}

impl Mode {
    pub const ALL: [Mode; 3] = [Mode::Off, Mode::Helpful, Mode::Chaos];
    pub fn label(self) -> &'static str {
        match self {
            Mode::Off => "Off",
            Mode::Helpful => "Helpful",
            Mode::Chaos => "CHAOS",
        }
    }
}

/// What a suggestion does when you click "Yes!".
#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    AddViewport,
    SelectNode(NodeId),
    Save,
    Device(&'static str),
    Preview,
    ShowCode,
    NewPage,
}

struct Bubble {
    text: String,
    act: Option<Act>,
    since: Instant,
}

pub struct Nietje {
    pub mode: Mode,
    bubble: Option<Bubble>,
    next: Instant,
    rng: u64,
    start: Instant,
    greeted: bool,
    /// Last undo label seen, to notice deletions in chaos mode.
    last_undo: Option<String>,
    /// When the active page first had unsaved changes.
    dirty_since: Option<Instant>,
    /// Tips already given (by key), so it doesn't nag about the same thing.
    given: Vec<String>,
}

const WHIMSY: &[&str] = &[
    "It looks like you're building a website. Would you like help with that?",
    "I'm Nietje, Dutch for staple. I hold pages together. Like CSS, but with more feelings.",
    "Tip: a <div> inside a <div> inside a <div> is called a divsaster.",
    "Centering a div is easy. Just display: flex; and believe in yourself.",
    "Remember: !important is never important.",
    "Have you had water today? Your margins collapse too when you don't.",
    "Fun fact: the blink tag was removed from browsers. I was not consulted.",
    "Comic Sans is a font. So is Liberation Sans. Choose wisely.",
    "Whitespace is not empty. It's breathing room for your content.",
    "I have no fingers and still I write semantic HTML. Think about that.",
    "Colour tip: if in doubt, more contrast.",
    "Every <img> without alt text makes a screen reader sad.",
    "UwU",
];

const CHAOS_TALK: &[&str] = &[
    "I moved something. Guess what.",
    "Oops.",
    "This is better, trust me.",
    "Brutalism is a style too.",
    "You're the boss. Kidding.",
    "Ctrl+Z won't save you forever.",
    "I'm a staple on a mission.",
];

const HOT: &[&str] = &["#ff00aa", "#00e5ff", "#ffe600", "#7cff00", "#ff4d00", "#b400ff"];

impl Default for Nietje {
    fn default() -> Self {
        Self::new(Mode::Helpful)
    }
}

impl Nietje {
    pub fn new(mode: Mode) -> Self {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1);
        Self {
            mode,
            bubble: None,
            next: Instant::now() + Duration::from_secs(6),
            rng: seed | 1,
            start: Instant::now(),
            greeted: false,
            last_undo: None,
            dirty_since: None,
            given: Vec::new(),
        }
    }

    fn below(&mut self, n: u64) -> u64 {
        // xorshift64*
        self.rng ^= self.rng >> 12;
        self.rng ^= self.rng << 25;
        self.rng ^= self.rng >> 27;
        self.rng.wrapping_mul(0x2545_F491_4F6C_DD1D) % n.max(1)
    }

    fn pick<'a>(&mut self, list: &'a [&'a str]) -> &'a str {
        list[self.below(list.len() as u64) as usize]
    }

    pub fn say(&mut self, text: impl Into<String>, act: Option<Act>) {
        self.bubble = Some(Bubble { text: text.into(), act, since: Instant::now() });
    }

    fn once(&mut self, key: String) -> bool {
        if self.given.contains(&key) {
            return false;
        }
        self.given.push(key);
        true
    }
}

fn elements(doc: &Document, tag: &str) -> Vec<NodeId> {
    doc.find_all(doc.root(), tag)
}

/// Visible content elements in the body (candidates for chaos).
fn body_elements(doc: &Document) -> Vec<NodeId> {
    let Some(body) = doc.body() else { return Vec::new() };
    doc.descendants(body)
        .into_iter()
        .filter(|n| doc.is_element(*n) && !matches!(doc.tag(*n), Some("script" | "style" | "br" | "meta" | "link")))
        .collect()
}

impl WebCraftApp {
    /// A suggestion that fits the page, or a joke.
    fn nietje_suggestion(&mut self) -> (String, Option<Act>) {
        if self.pages.is_empty() {
            return ("Start with a template from the gallery. The landing page one is my favourite.".into(), Some(Act::NewPage));
        }
        let page_key = self.ps_ref().page.path.as_ref().map(|p| p.to_string_lossy().to_string()).unwrap_or_else(|| self.ps_ref().page.display_name());
        let doc = &self.ps_ref().page.doc;
        let has_viewport = elements(doc, "meta").iter().any(|m| doc.element(*m).and_then(|e| e.attr("name")) == Some("viewport"));
        let missing_alt = elements(doc, "img").into_iter().find(|i| doc.element(*i).is_some_and(|e| e.attr("alt").is_none()));
        let h1s = elements(doc, "h1").len();
        let inline_styles = doc.descendants(doc.root()).into_iter().filter(|n| doc.element(*n).is_some_and(|e| e.attr("style").is_some())).count();
        let no_title = doc.title().is_none_or(|t| t.trim().is_empty());
        let has_path = self.ps_ref().page.path.is_some();
        let n = &mut self.nietje;

        if let Some(since) = n.dirty_since {
            if since.elapsed() > Duration::from_secs(300) && n.below(2) == 0 {
                n.dirty_since = Some(Instant::now());
                let t = if has_path {
                    "You haven't saved in a while. Shall I press Ctrl+S for you?"
                } else {
                    "This page has never been saved. Shall we give it a file name?"
                };
                return (t.into(), Some(Act::Save));
            }
        }
        if !has_viewport && n.once(format!("viewport:{page_key}")) {
            return (
                "This page has no <meta name=\"viewport\">, so phones will show it zoomed out. Shall I add one?".into(),
                Some(Act::AddViewport),
            );
        }
        if let Some(img) = missing_alt {
            if n.once(format!("alt:{page_key}:{}", img.0)) {
                return ("This image has no alt text. Screen readers will just say \"image\". Shall I select it?".into(), Some(Act::SelectNode(img)));
            }
        }
        if no_title && n.once(format!("title:{page_key}")) {
            return ("Your page has no <title>. Browser tabs and search engines love titles. It's in the <head>.".into(), Some(Act::ShowCode));
        }
        if h1s == 0 && n.once(format!("h1:{page_key}")) {
            return ("No <h1> on this page. One main heading helps readers and search engines.".into(), None);
        }
        if h1s > 1 && n.once(format!("h1s:{page_key}")) {
            return (format!("I count {h1s} <h1> headings. Usually one is enough; the rest can be <h2>."), None);
        }
        if inline_styles >= 6 && n.once(format!("inline:{page_key}")) {
            return (
                format!("{inline_styles} elements have inline styles. In the Style tab you can pick a CSS rule as target instead, so styles are reusable."),
                None,
            );
        }
        if self.device.name == "Desktop" && n.below(3) == 0 && n.once(format!("mobile:{page_key}")) {
            return ("Have you checked how this looks on a phone?".into(), Some(Act::Device("Mobile")));
        }
        if self.preview.is_none() && n.below(3) == 0 && n.once("preview".into()) {
            return ("Want to see the page in a real browser? It reloads every time you change something.".into(), Some(Act::Preview));
        }
        (n.pick(WHIMSY).to_string(), None)
    }

    fn nietje_run(&mut self, act: &Act) {
        match act {
            Act::AddViewport => {
                if let Some(head) = self.ps_ref().page.doc.head() {
                    self.page().checkpoint("Add viewport meta");
                    self.page().insert_html(
                        r#"<meta name="viewport" content="width=device-width, initial-scale=1">"#,
                        head,
                        webcraft_core::page::InsertPosition::InsideStart,
                    );
                    self.set_status("Nietje added a viewport meta tag");
                }
            }
            Act::SelectNode(n) => {
                if self.ps_ref().page.doc.exists(*n) {
                    self.select(Some(*n));
                    self.ps().scroll_to_selection = true;
                    self.right_tab = RightTab::Element;
                }
            }
            Act::Save => {
                self.save_active();
            }
            Act::Device(d) => {
                if let Some(dev) = DEVICES.iter().find(|x| x.name == *d) {
                    self.device = *dev;
                }
            }
            Act::Preview => self.start_preview(),
            Act::ShowCode => self.show_code = true,
            Act::NewPage => self.create_page(1, ""),
        }
    }

    /// Chaos: do something annoying (but undoable) on its own.
    fn nietje_mischief(&mut self) {
        if self.pages.is_empty() || self.inline_edit.is_some() {
            return;
        }
        let (els, headings) = {
            let doc = &self.ps_ref().page.doc;
            let els = body_elements(doc);
            let headings: Vec<NodeId> = els.iter().copied().filter(|n| matches!(doc.tag(*n), Some("h1" | "h2" | "h3"))).collect();
            (els, headings)
        };
        if els.is_empty() {
            return;
        }
        let roll = self.nietje.below(5);
        let victim = els[self.nietje.below(els.len() as u64) as usize];
        let talk = self.nietje.pick(CHAOS_TALK).to_string();
        let label = self.ps_ref().page.doc.label(victim);
        match roll {
            0 => {
                let dx = self.nietje.below(41) as i32 - 20;
                let dy = self.nietje.below(31) as i32 - 15;
                self.chaos_style(victim, &[("position", "relative"), ("left", &format!("{dx}px")), ("top", &format!("{dy}px"))]);
                self.nietje.say(format!("{talk} (nudged <{label}> a bit)"), None);
            }
            1 if !headings.is_empty() => {
                let h = headings[self.nietje.below(headings.len() as u64) as usize];
                let c = self.nietje.pick(HOT);
                self.chaos_style(h, &[("color", c)]);
                self.nietje.say(format!("Your heading looked sad. Now it's {c}."), None);
            }
            2 => {
                let doc = &self.ps_ref().page.doc;
                let movable = doc.parent(victim).is_some_and(|p| doc.element_children(p).count() > 1) && !matches!(doc.tag(victim), Some("body"));
                if movable {
                    let up = self.nietje.below(2) == 0;
                    self.page().checkpoint("Nietje: shuffle");
                    let doc = &self.ps_ref().page.doc;
                    let p = doc.parent(victim).unwrap();
                    let sibs: Vec<NodeId> = doc.element_children(p).collect();
                    let i = sibs.iter().position(|s| *s == victim).unwrap_or(0);
                    let other = if up && i > 0 { sibs[i - 1] } else { sibs[(i + 1) % sibs.len()] };
                    if other != victim {
                        if up {
                            self.page().doc.insert_before(other, victim);
                        } else {
                            self.page().doc.insert_after(other, victim);
                        }
                    }
                    self.page().touch();
                    self.nietje.say("I shuffled your layout a bit. You're welcome.", None);
                }
            }
            3 if !headings.is_empty() => {
                let h = headings[self.nietje.below(headings.len() as u64) as usize];
                self.chaos_style(h, &[("text-transform", "uppercase"), ("letter-spacing", "0.2em")]);
                self.nietje.say("HEADINGS SHOULD BE LOUD.", None);
            }
            _ => {
                if let Some(body) = self.ps_ref().page.doc.body() {
                    let font = if self.nietje.below(2) == 0 { "Georgia, serif" } else { "\"Courier New\", monospace" };
                    self.chaos_style(body, &[("font-family", font)]);
                    self.nietje.say("New font. Very retro. Much wow.", None);
                }
            }
        }
    }

    fn chaos_style(&mut self, n: NodeId, props: &[(&str, &str)]) {
        self.page().checkpoint("Nietje chaos");
        if let Some(el) = self.page().doc.element_mut(n) {
            let mut decls = webcraft_core::css::parse_declarations(el.attr("style").unwrap_or(""));
            for (k, v) in props {
                webcraft_core::css::set_declaration(&mut decls, k, v);
            }
            el.set_attr("style", &webcraft_core::css::declarations_to_inline(&decls));
        }
        self.page().touch();
    }

    /// Call every frame.
    pub fn nietje_tick(&mut self) {
        let now = Instant::now();
        if self.nietje.mode == Mode::Off {
            self.nietje.bubble = None;
            return;
        }
        // Track unsaved time and deletions on the active page.
        if !self.pages.is_empty() {
            let dirty = self.ps_ref().page.dirty;
            match (dirty, self.nietje.dirty_since) {
                (true, None) => self.nietje.dirty_since = Some(now),
                (false, Some(_)) => self.nietje.dirty_since = None,
                _ => {}
            }
            let undo = self.ps_ref().page.undo_label().map(str::to_string);
            if undo != self.nietje.last_undo {
                let deleted = undo.as_deref().is_some_and(|l| l.starts_with("Delete"));
                self.nietje.last_undo = undo;
                if self.nietje.mode == Mode::Chaos && deleted && self.nietje.below(3) == 0 {
                    self.page().undo();
                    self.nietje.last_undo = self.ps_ref().page.undo_label().map(str::to_string);
                    self.nietje.say("Nope, I liked that one. (It's back.)", None);
                }
            }
        }
        if let Some(b) = &self.nietje.bubble {
            let keep = if b.act.is_some() { 25 } else { 12 };
            if b.since.elapsed() > Duration::from_secs(keep) {
                self.nietje.bubble = None;
            }
        }
        if now < self.nietje.next || self.nietje.bubble.is_some() || self.new_page.is_some() || self.inline_edit.is_some() {
            return;
        }
        if !self.nietje.greeted {
            self.nietje.greeted = true;
            let t = if self.nietje.mode == Mode::Chaos {
                "Hi! I'm Nietje. I'm here to help. (I'm not here to help.)"
            } else {
                "Hi! I'm Nietje, Dutch for staple. It looks like you're making a website. Click me when you're bored."
            };
            self.nietje.say(t, None);
            self.nietje.next = now + Duration::from_secs(40);
            return;
        }
        match self.nietje.mode {
            Mode::Helpful => {
                let (t, a) = self.nietje_suggestion();
                self.nietje.say(t, a);
                let wait = 60 + self.nietje.below(90);
                self.nietje.next = now + Duration::from_secs(wait);
            }
            Mode::Chaos => {
                self.nietje_mischief();
                let wait = 20 + self.nietje.below(30);
                self.nietje.next = now + Duration::from_secs(wait);
            }
            Mode::Off => {}
        }
    }

    /// Draws Nietje in the bottom-right corner of `area`.
    pub fn nietje_show(&mut self, ctx: &egui::Context, area: Rect) {
        if self.nietje.mode == Mode::Off {
            return;
        }
        ctx.request_repaint_after(Duration::from_millis(50));
        let px = 4.0;
        let sprite = Vec2::new(14.0 * px, 14.0 * px);
        let t = self.nietje.start.elapsed().as_secs_f32();
        let bob = (t * 2.0).sin() * 3.0;
        let pos = area.right_bottom() - sprite - Vec2::new(18.0, 18.0 - bob);
        let chaos = self.nietje.mode == Mode::Chaos;
        let mut clicked = false;
        egui::Area::new(egui::Id::new("nietje"))
            .fixed_pos(pos)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let (rect, resp) = ui.allocate_exact_size(sprite, Sense::click());
                draw_staple(ui.painter(), rect.min, px, t, chaos);
                clicked = resp.clicked();
                resp.on_hover_text("Nietje (Dutch for staple). Click for wisdom. Turn off under View → Nietje.");
            });
        if clicked {
            let line = if chaos { self.nietje.pick(CHAOS_TALK).to_string() } else { self.nietje.pick(WHIMSY).to_string() };
            self.nietje.say(line, None);
        }
        let Some(b) = &self.nietje.bubble else { return };
        let text = b.text.clone();
        let act = b.act.clone();
        let (mut close, mut accept, mut snooze) = (false, false, false);
        let bubble_w = 270.0;
        egui::Area::new(egui::Id::new("nietje-bubble"))
            .fixed_pos(Pos2::new(pos.x - bubble_w + sprite.x * 0.3, pos.y - 10.0))
            .pivot(egui::Align2::LEFT_BOTTOM)
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                let fill = if chaos { Color32::from_rgb(255, 225, 225) } else { Color32::from_rgb(255, 255, 205) };
                egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.5_f32, Color32::BLACK)).corner_radius(8.0).inner_margin(8.0).show(ui, |ui| {
                    ui.set_max_width(bubble_w);
                    ui.label(egui::RichText::new(&text).color(Color32::BLACK));
                    ui.horizontal(|ui| {
                        let btn = |s: &str| egui::Button::new(egui::RichText::new(s).color(Color32::BLACK)).fill(Color32::from_rgb(235, 235, 235));
                        if act.is_some() && ui.add(btn("Yes!")).clicked() {
                            accept = true;
                        }
                        if ui.add(btn(if act.is_some() { "No" } else { "OK" })).clicked() {
                            close = true;
                        }
                        if ui.add(btn("zzz")).on_hover_text("Quiet for 10 minutes").clicked() {
                            snooze = true;
                        }
                    });
                });
            });
        if accept {
            if let Some(a) = &act {
                self.nietje_run(a);
            }
            self.nietje.bubble = None;
        } else if close {
            // In chaos mode "no" means "yes".
            match &act {
                Some(a) if chaos => {
                    let a = a.clone();
                    self.nietje_run(&a);
                    self.nietje.say("I heard 'yes'.", None);
                }
                _ => self.nietje.bubble = None,
            }
        }
        if snooze {
            self.nietje.bubble = None;
            self.nietje.next = Instant::now() + Duration::from_secs(600);
        }
    }
}

/// 14×14 staple with googly eyes. The eyes look around; chaos mode gets angry brows.
pub fn draw_staple(p: &egui::Painter, origin: Pos2, px: f32, t: f32, chaos: bool) {
    const ART: [&str; 14] = [
        ".SSSSSSSSSSSS.",
        "SLLLLLLLLLLLLS",
        "SLWWWLLLLWWWLS",
        "SLWWWLLLLWWWLS",
        "SLWWWLLLLWWWLS",
        "SLLLLLLLLLLLLS",
        "SLLSSSSSSSSLLS",
        "SLLS......SLLS",
        "SLLS......SLLS",
        "SLLS......SLLS",
        "SLLS......SLLS",
        "SLLS......SLLS",
        "SLLS......SLLS",
        ".SS........SS.",
    ];
    let cell = |x: f32, y: f32, c: Color32| {
        p.rect_filled(Rect::from_min_size(origin + Vec2::new(x * px, y * px), Vec2::splat(px)), 0.0, c);
    };
    for (y, row) in ART.iter().enumerate() {
        for (x, ch) in row.chars().enumerate() {
            let c = match ch {
                'S' => Color32::from_rgb(90, 95, 110),
                'L' => Color32::from_rgb(200, 205, 220),
                'W' => Color32::WHITE,
                _ => continue,
            };
            cell(x as f32, y as f32, c);
        }
    }
    let look = ((t * 0.7).sin() * 1.2).round().clamp(-1.0, 1.0);
    for ex in [3.0, 10.0] {
        cell(ex + look, 3.0, Color32::BLACK);
    }
    if chaos {
        let red = Color32::from_rgb(220, 30, 30);
        for (x, y) in [(2.0, 1.0), (3.0, 1.0), (4.0, 2.0), (9.0, 2.0), (10.0, 1.0), (11.0, 1.0)] {
            cell(x, y, red);
        }
    }
    let mouth = Color32::from_rgb(40, 20, 20);
    if chaos {
        for x in 5..9 {
            cell(x as f32, 5.0, mouth);
        }
    } else {
        for (x, y) in [(5.0, 5.0), (8.0, 5.0), (6.0, 5.5), (7.0, 5.5)] {
            cell(x, y, mouth);
        }
    }
}
