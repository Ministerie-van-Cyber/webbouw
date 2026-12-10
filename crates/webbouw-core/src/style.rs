//! The cascade: turns stylesheets + inline styles into a computed style per element.

pub mod anim;

use std::collections::HashMap;

use crate::css::{self, Declaration, Selector, Stylesheet};
use crate::dom::{Document, NodeId, NodeKind};

pub const UA_CSS: &str = r#"
html, address, blockquote, body, dd, div, dl, dt, fieldset, form, frame, frameset, h1, h2, h3, h4, h5, h6,
noframes, ol, p, ul, center, dir, hr, menu, pre, article, aside, footer, header, hgroup, main, nav, section,
figure, figcaption, details, summary, legend, table, thead, tbody, tfoot, tr, caption { display: block }
head, script, style, title, meta, link, template, noscript, datalist { display: none }
li { display: list-item }
body { margin: 8px; line-height: normal }
h1 { font-size: 2em; margin: 0.67em 0; font-weight: bold }
h2 { font-size: 1.5em; margin: 0.83em 0; font-weight: bold }
h3 { font-size: 1.17em; margin: 1em 0; font-weight: bold }
h4 { margin: 1.33em 0; font-weight: bold }
h5 { font-size: 0.83em; margin: 1.67em 0; font-weight: bold }
h6 { font-size: 0.67em; margin: 2.33em 0; font-weight: bold }
p, dl, blockquote, figure, pre { margin: 1em 0 }
blockquote, figure { margin-left: 40px; margin-right: 40px }
ul, ol, menu { margin: 1em 0; padding-left: 40px }
ul ul, ol ul, ul ol, ol ol { margin-top: 0; margin-bottom: 0 }
ol { list-style-type: decimal }
dd { margin-left: 40px }
b, strong, th { font-weight: bold }
i, em, cite, var, dfn, address { font-style: italic }
code, kbd, samp, pre, tt { font-family: monospace; font-size: 0.875em }
pre { white-space: pre }
a { color: #0645ad; text-decoration: underline }
u, ins { text-decoration: underline }
s, del, strike { text-decoration: line-through }
small { font-size: 0.83em }
mark { background-color: yellow; color: black }
sub, sup { font-size: 0.75em }
hr { border: 1px solid #c0c0c0; margin: 0.5em 0 }
img, video, canvas, iframe, svg, picture { display: inline-block }
button, input, select, textarea { display: inline-block; font-size: 13.33px; font-family: sans-serif }
button { padding: 2px 8px; border: 1px solid #767676; background-color: #efefef; border-radius: 3px; text-align: center }
input, select { padding: 2px 4px; border: 1px solid #767676; background-color: #ffffff; width: 160px }
input[type=checkbox], input[type=radio] { width: 13px; height: 13px; padding: 0; margin: 3px 4px }
input[type=submit], input[type=button], input[type=reset] { background-color: #efefef; width: auto; padding: 2px 8px }
input[type=hidden] { display: none }
textarea { padding: 2px; border: 1px solid #767676; width: 180px; height: 40px; background-color: #ffffff }
fieldset { margin: 0 2px; padding: 0.35em 0.75em 0.625em; border: 2px groove #c0c0c0 }
table { border-spacing: 2px }
td, th { padding: 1px }
th { text-align: center }
caption { text-align: center }
summary { display: block }
iframe { border: 2px inset #c0c0c0; width: 300px; height: 150px }
video, canvas { width: 300px; height: 150px }
"#;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Color(pub [u8; 4]);

impl Color {
    pub const TRANSPARENT: Color = Color([0, 0, 0, 0]);
    pub const BLACK: Color = Color([0, 0, 0, 255]);
    pub const WHITE: Color = Color([255, 255, 255, 255]);

    pub fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color([r, g, b, a])
    }

    pub fn is_transparent(self) -> bool {
        self.0[3] == 0
    }

    pub fn to_hex(self) -> String {
        let [r, g, b, a] = self.0;
        if a == 255 {
            format!("#{r:02x}{g:02x}{b:02x}")
        } else {
            format!("rgba({r}, {g}, {b}, {:.2})", a as f32 / 255.0)
        }
    }

    pub fn with_alpha_mul(self, f: f32) -> Self {
        let [r, g, b, a] = self.0;
        Color([r, g, b, (a as f32 * f).round().clamp(0.0, 255.0) as u8])
    }
}

/// A length that may depend on the containing block: `px + pct% * base`.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Len {
    #[default]
    Auto,
    Lin { px: f32, pct: f32 },
}

impl Len {
    pub const ZERO: Len = Len::Lin { px: 0.0, pct: 0.0 };

    pub fn px(v: f32) -> Self {
        Len::Lin { px: v, pct: 0.0 }
    }

    pub fn is_auto(self) -> bool {
        matches!(self, Len::Auto)
    }

    /// Resolves against `base`; `None` for `auto` (or a percentage of an unknown base).
    pub fn resolve(self, base: Option<f32>) -> Option<f32> {
        match self {
            Len::Auto => None,
            Len::Lin { px, pct } if pct == 0.0 => Some(px),
            Len::Lin { px, pct } => base.map(|b| px + pct / 100.0 * b),
        }
    }

    pub fn resolve_or(self, base: f32, auto: f32) -> f32 {
        self.resolve(Some(base)).unwrap_or(auto)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Display {
    #[default]
    Inline,
    Block,
    InlineBlock,
    ListItem,
    Flex,
    InlineFlex,
    Grid,
    InlineGrid,
    None,
    Contents,
}

impl Display {
    pub fn is_inline_level(self) -> bool {
        matches!(self, Display::Inline | Display::InlineBlock | Display::InlineFlex | Display::InlineGrid)
    }
    pub fn is_flex(self) -> bool {
        matches!(self, Display::Flex | Display::InlineFlex)
    }
    pub fn is_grid(self) -> bool {
        matches!(self, Display::Grid | Display::InlineGrid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FontFamily {
    #[default]
    Serif,
    Sans,
    Mono,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Right,
    Center,
    Justify,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum TextTransform {
    #[default]
    None,
    Uppercase,
    Lowercase,
    Capitalize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Position {
    #[default]
    Static,
    Relative,
    Absolute,
    Fixed,
    Sticky,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum FlexDirection {
    #[default]
    Row,
    RowReverse,
    Column,
    ColumnReverse,
}

impl FlexDirection {
    pub fn is_row(self) -> bool {
        matches!(self, FlexDirection::Row | FlexDirection::RowReverse)
    }
    pub fn is_reverse(self) -> bool {
        matches!(self, FlexDirection::RowReverse | FlexDirection::ColumnReverse)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Justify {
    #[default]
    Start,
    End,
    Center,
    SpaceBetween,
    SpaceAround,
    SpaceEvenly,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Stretch,
    Start,
    End,
    Center,
    Baseline,
    Auto,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum ListStyle {
    #[default]
    Disc,
    Circle,
    Square,
    Decimal,
    None,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum WhiteSpace {
    #[default]
    Normal,
    Pre,
    NoWrap,
    PreWrap,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BorderStyle {
    #[default]
    None,
    Solid,
    Dashed,
    Dotted,
    Double,
    Other,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Track {
    Fr(f32),
    Fixed(Len),
    Auto,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
    pub inset: bool,
}

/// A CSS animation (the first one of `animation`). Times in seconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Animation {
    pub name: String,
    pub duration: f32,
    pub delay: f32,
    /// `f32::INFINITY` for `infinite`.
    pub iterations: f32,
    pub direction: AnimDirection,
    /// `steps(n)` timing; other timing functions are treated as linear.
    pub steps: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum AnimDirection {
    #[default]
    Normal,
    Reverse,
    Alternate,
    AlternateReverse,
}

/// A generated `::before` / `::after` box with its own style and text.
#[derive(Clone, Debug, PartialEq)]
pub struct PseudoLayer {
    pub after: bool,
    pub text: String,
    pub style: Box<ComputedStyle>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Background {
    None,
    Image(String),
    Gradient { stops: Vec<Color>, angle_deg: f32 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum BackgroundSize {
    #[default]
    Auto,
    Cover,
    Contain,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComputedStyle {
    pub display: Display,
    pub position: Position,
    pub inset: [Len; 4], // top right bottom left
    pub color: Color,
    pub background_color: Color,
    pub background: Background,
    pub background_size: BackgroundSize,
    pub font_family: FontFamily,
    pub font_size: f32,
    pub font_weight: u16,
    pub italic: bool,
    pub line_height: f32,
    pub text_align: TextAlign,
    pub underline: bool,
    pub line_through: bool,
    pub text_transform: TextTransform,
    pub letter_spacing: f32,
    pub white_space: WhiteSpace,
    pub margin: [Len; 4],
    pub padding: [Len; 4],
    pub border_width: [f32; 4],
    pub border_style: [BorderStyle; 4],
    pub border_color: [Color; 4],
    pub border_radius: [f32; 4],
    pub width: Len,
    pub height: Len,
    pub min_width: Len,
    pub min_height: Len,
    pub max_width: Len,
    pub max_height: Len,
    pub border_box: bool,
    pub flex_direction: FlexDirection,
    pub flex_wrap: bool,
    pub justify_content: Justify,
    pub align_items: Align,
    pub align_self: Align,
    pub row_gap: Len,
    pub column_gap: Len,
    pub flex_grow: f32,
    pub flex_shrink: f32,
    pub flex_basis: Len,
    pub order: i32,
    pub grid_columns: Vec<Track>,
    pub grid_column_span: usize,
    pub list_style: ListStyle,
    pub opacity: f32,
    pub visible: bool,
    pub overflow_hidden: bool,
    pub box_shadow: Option<Shadow>,
    /// `text-shadow` layers, top first (inherited).
    pub text_shadow: Vec<Shadow>,
    /// `translate()` from `transform` / `translate`.
    pub translate: [Len; 2],
    /// `clip-path: inset(top right bottom left)`.
    pub clip_inset: Option<[Len; 4]>,
    pub animation: Option<Animation>,
    /// `content` of a pseudo element, unresolved.
    pub content: Option<String>,
    /// Generated `::before` / `::after` boxes that have content.
    pub pseudo: Vec<PseudoLayer>,
    pub aspect_ratio: Option<f32>,
    /// `margin: 0 auto` centering etc. needs to know which sides were auto.
    pub vars: HashMap<String, String>,
}

impl Default for ComputedStyle {
    fn default() -> Self {
        Self {
            display: Display::Inline,
            position: Position::Static,
            inset: [Len::Auto; 4],
            color: Color::BLACK,
            background_color: Color::TRANSPARENT,
            background: Background::None,
            background_size: BackgroundSize::Auto,
            font_family: FontFamily::Serif,
            font_size: 16.0,
            font_weight: 400,
            italic: false,
            line_height: 16.0 * 1.2,
            text_align: TextAlign::Left,
            underline: false,
            line_through: false,
            text_transform: TextTransform::None,
            letter_spacing: 0.0,
            white_space: WhiteSpace::Normal,
            margin: [Len::ZERO; 4],
            padding: [Len::ZERO; 4],
            border_width: [0.0; 4],
            border_style: [BorderStyle::None; 4],
            border_color: [Color::BLACK; 4],
            border_radius: [0.0; 4],
            width: Len::Auto,
            height: Len::Auto,
            min_width: Len::Auto,
            min_height: Len::Auto,
            max_width: Len::Auto,
            max_height: Len::Auto,
            border_box: false,
            flex_direction: FlexDirection::Row,
            flex_wrap: false,
            justify_content: Justify::Start,
            align_items: Align::Stretch,
            align_self: Align::Auto,
            row_gap: Len::ZERO,
            column_gap: Len::ZERO,
            flex_grow: 0.0,
            flex_shrink: 1.0,
            flex_basis: Len::Auto,
            order: 0,
            grid_columns: Vec::new(),
            grid_column_span: 1,
            list_style: ListStyle::Disc,
            opacity: 1.0,
            visible: true,
            overflow_hidden: false,
            box_shadow: None,
            text_shadow: Vec::new(),
            translate: [Len::ZERO; 2],
            clip_inset: None,
            animation: None,
            content: None,
            pseudo: Vec::new(),
            aspect_ratio: None,
            vars: HashMap::new(),
        }
    }
}

impl ComputedStyle {
    /// Style for a child: inherited properties copied, the rest reset.
    pub fn inherit_from(parent: &ComputedStyle) -> Self {
        Self {
            color: parent.color,
            font_family: parent.font_family,
            font_size: parent.font_size,
            font_weight: parent.font_weight,
            italic: parent.italic,
            line_height: parent.line_height,
            text_align: parent.text_align,
            text_transform: parent.text_transform,
            letter_spacing: parent.letter_spacing,
            white_space: parent.white_space,
            list_style: parent.list_style,
            visible: parent.visible,
            text_shadow: parent.text_shadow.clone(),
            vars: parent.vars.clone(),
            ..Default::default()
        }
    }

    pub fn has_border(&self) -> bool {
        (0..4).any(|i| self.border_width[i] > 0.0 && self.border_style[i] != BorderStyle::None)
    }

    /// Effective border widths (0 for `none` style).
    pub fn borders(&self) -> [f32; 4] {
        let mut b = [0.0; 4];
        for i in 0..4 {
            if self.border_style[i] != BorderStyle::None {
                b[i] = self.border_width[i];
            }
        }
        b
    }
}

// ---------------------------------------------------------------------------------------------
// Value parsing helpers
// ---------------------------------------------------------------------------------------------

struct Ctx {
    font_size: f32,
    root_font_size: f32,
    vw: f32,
    vh: f32,
}

/// Splits a value on whitespace, keeping parenthesised groups together.
pub fn split_value(v: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut start: Option<usize> = None;
    for (i, c) in v.char_indices() {
        match c {
            '(' => {
                depth += 1;
                start.get_or_insert(i);
            }
            ')' => depth -= 1,
            c if c.is_whitespace() && depth == 0 => {
                if let Some(s) = start.take() {
                    out.push(&v[s..i]);
                }
            }
            _ => {
                start.get_or_insert(i);
            }
        }
    }
    if let Some(s) = start {
        out.push(&v[s..]);
    }
    out
}

fn parse_len(v: &str, ctx: &Ctx) -> Option<Len> {
    let v = v.trim();
    if v.eq_ignore_ascii_case("auto") {
        return Some(Len::Auto);
    }
    if let Some(inner) = v.strip_prefix("calc(").and_then(|s| s.strip_suffix(')')) {
        return parse_calc(inner, ctx);
    }
    for f in ["min(", "max(", "clamp("] {
        if let Some(inner) = v.strip_prefix(f).and_then(|s| s.strip_suffix(')')) {
            // Approximate: pick the middle/first argument that resolves to an absolute length.
            let args: Vec<&str> = inner.split(',').collect();
            let pick = if f == "clamp(" && args.len() == 3 { args[1] } else { args[0] };
            return parse_len(pick, ctx).or_else(|| args.iter().find_map(|a| parse_len(a, ctx)));
        }
    }
    let num_end = v
        .char_indices()
        .find(|(i, c)| !(c.is_ascii_digit() || *c == '.' || ((*c == '-' || *c == '+') && *i == 0)))
        .map_or(v.len(), |(i, _)| i);
    let n: f32 = v[..num_end].parse().ok()?;
    let unit = v[num_end..].to_ascii_lowercase();
    Some(match unit.as_str() {
        "px" | "" => Len::px(n),
        "%" => Len::Lin { px: 0.0, pct: n },
        "em" => Len::px(n * ctx.font_size),
        "rem" => Len::px(n * ctx.root_font_size),
        "vw" => Len::px(n * ctx.vw / 100.0),
        "vh" | "dvh" | "svh" | "lvh" => Len::px(n * ctx.vh / 100.0),
        "vmin" => Len::px(n * ctx.vw.min(ctx.vh) / 100.0),
        "vmax" => Len::px(n * ctx.vw.max(ctx.vh) / 100.0),
        "pt" => Len::px(n * 96.0 / 72.0),
        "pc" => Len::px(n * 16.0),
        "in" => Len::px(n * 96.0),
        "cm" => Len::px(n * 96.0 / 2.54),
        "mm" => Len::px(n * 96.0 / 25.4),
        "ch" | "ex" => Len::px(n * ctx.font_size * 0.5),
        "fr" => return None,
        _ => return None,
    })
}

/// Very small `calc()`: sums/differences of lengths, and multiplication/division by numbers.
fn parse_calc(inner: &str, ctx: &Ctx) -> Option<Len> {
    let tokens = split_value(inner);
    let mut px = 0.0;
    let mut pct = 0.0;
    let mut sign = 1.0;
    let mut i = 0;
    while i < tokens.len() {
        let t = tokens[i];
        match t {
            "+" => sign = 1.0,
            "-" => sign = -1.0,
            "*" | "/" => {
                let n: f32 = tokens.get(i + 1)?.parse().ok()?;
                let f = if t == "*" { n } else { 1.0 / n };
                px *= f;
                pct *= f;
                i += 1;
            }
            t => {
                let t = t.trim_start_matches('(').trim_end_matches(')');
                match parse_len(t, ctx)? {
                    Len::Lin { px: a, pct: b } => {
                        px += sign * a;
                        pct += sign * b;
                    }
                    Len::Auto => return None,
                }
            }
        }
        i += 1;
    }
    Some(Len::Lin { px, pct })
}

fn parse_px(v: &str, ctx: &Ctx) -> Option<f32> {
    parse_len(v, ctx)?.resolve(None)
}

pub fn parse_color(v: &str) -> Option<Color> {
    let v = v.trim();
    let lower = v.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix('#') {
        let h = |s: &str| u8::from_str_radix(s, 16).ok();
        let d = |c: char| u8::from_str_radix(&c.to_string(), 16).ok().map(|x| x * 17);
        let cs: Vec<char> = hex.chars().collect();
        return match cs.len() {
            3 => Some(Color([d(cs[0])?, d(cs[1])?, d(cs[2])?, 255])),
            4 => Some(Color([d(cs[0])?, d(cs[1])?, d(cs[2])?, d(cs[3])?])),
            6 => Some(Color([h(&hex[0..2])?, h(&hex[2..4])?, h(&hex[4..6])?, 255])),
            8 => Some(Color([h(&hex[0..2])?, h(&hex[2..4])?, h(&hex[4..6])?, h(&hex[6..8])?])),
            _ => None,
        };
    }
    let func = |name: &str| -> Option<Vec<String>> {
        let inner = lower.strip_prefix(name)?.trim_start().strip_prefix('(')?.strip_suffix(')')?;
        Some(
            inner
                .replace(',', " ")
                .replace('/', " ")
                .split_whitespace()
                .map(str::to_string)
                .collect(),
        )
    };
    let num = |s: &str, scale: f32| -> Option<f32> {
        if let Some(p) = s.strip_suffix('%') {
            p.parse::<f32>().ok().map(|x| x / 100.0 * scale)
        } else {
            s.parse::<f32>().ok()
        }
    };
    let alpha = |a: Option<&String>| -> Option<u8> {
        match a {
            None => Some(255),
            Some(s) => num(s, 1.0).map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8),
        }
    };
    if let Some(args) = func("rgba").or_else(|| func("rgb")) {
        if args.len() < 3 {
            return None;
        }
        let c = |s: &str| num(s, 255.0).map(|x| x.clamp(0.0, 255.0).round() as u8);
        return Some(Color([c(&args[0])?, c(&args[1])?, c(&args[2])?, alpha(args.get(3))?]));
    }
    if let Some(args) = func("hsla").or_else(|| func("hsl")) {
        if args.len() < 3 {
            return None;
        }
        let h = args[0].trim_end_matches("deg").parse::<f32>().ok()?;
        let s = num(&args[1], 1.0)?;
        let l = num(&args[2], 1.0)?;
        let [r, g, b] = hsl_to_rgb(h, s, l);
        return Some(Color([r, g, b, alpha(args.get(3))?]));
    }
    named_color(&lower)
}

fn hsl_to_rgb(h: f32, s: f32, l: f32) -> [u8; 3] {
    let h = ((h % 360.0) + 360.0) % 360.0 / 360.0;
    let q = if l < 0.5 { l * (1.0 + s) } else { l + s - l * s };
    let p = 2.0 * l - q;
    let conv = |mut t: f32| {
        if t < 0.0 {
            t += 1.0;
        }
        if t > 1.0 {
            t -= 1.0;
        }
        let v = if t < 1.0 / 6.0 {
            p + (q - p) * 6.0 * t
        } else if t < 0.5 {
            q
        } else if t < 2.0 / 3.0 {
            p + (q - p) * (2.0 / 3.0 - t) * 6.0
        } else {
            p
        };
        (v * 255.0).round().clamp(0.0, 255.0) as u8
    };
    [conv(h + 1.0 / 3.0), conv(h), conv(h - 1.0 / 3.0)]
}

pub const NAMED_COLORS: &[(&str, u32)] = &[
    ("black", 0x000000), ("white", 0xffffff), ("red", 0xff0000), ("green", 0x008000),
    ("blue", 0x0000ff), ("yellow", 0xffff00), ("orange", 0xffa500), ("purple", 0x800080),
    ("gray", 0x808080), ("grey", 0x808080), ("silver", 0xc0c0c0), ("maroon", 0x800000),
    ("olive", 0x808000), ("lime", 0x00ff00), ("aqua", 0x00ffff), ("cyan", 0x00ffff),
    ("teal", 0x008080), ("navy", 0x000080), ("fuchsia", 0xff00ff), ("magenta", 0xff00ff),
    ("pink", 0xffc0cb), ("brown", 0xa52a2a), ("gold", 0xffd700), ("indigo", 0x4b0082),
    ("violet", 0xee82ee), ("coral", 0xff7f50), ("salmon", 0xfa8072), ("tomato", 0xff6347),
    ("crimson", 0xdc143c), ("khaki", 0xf0e68c), ("beige", 0xf5f5dc), ("ivory", 0xfffff0),
    ("lavender", 0xe6e6fa), ("plum", 0xdda0dd), ("orchid", 0xda70d6), ("tan", 0xd2b48c),
    ("chocolate", 0xd2691e), ("sienna", 0xa0522d), ("turquoise", 0x40e0d0), ("skyblue", 0x87ceeb),
    ("steelblue", 0x4682b4), ("royalblue", 0x4169e1), ("dodgerblue", 0x1e90ff), ("slategray", 0x708090),
    ("darkgray", 0xa9a9a9), ("darkgrey", 0xa9a9a9), ("lightgray", 0xd3d3d3), ("lightgrey", 0xd3d3d3),
    ("gainsboro", 0xdcdcdc), ("whitesmoke", 0xf5f5f5), ("dimgray", 0x696969), ("darkblue", 0x00008b),
    ("darkred", 0x8b0000), ("darkgreen", 0x006400), ("lightblue", 0xadd8e6), ("lightgreen", 0x90ee90),
    ("forestgreen", 0x228b22), ("seagreen", 0x2e8b57), ("firebrick", 0xb22222), ("hotpink", 0xff69b4),
    ("deeppink", 0xff1493), ("midnightblue", 0x191970), ("rebeccapurple", 0x663399), ("aliceblue", 0xf0f8ff),
    ("ghostwhite", 0xf8f8ff), ("honeydew", 0xf0fff0), ("mintcream", 0xf5fffa), ("linen", 0xfaf0e6),
    ("snow", 0xfffafa), ("wheat", 0xf5deb3), ("goldenrod", 0xdaa520), ("darkorange", 0xff8c00),
    ("darkslategray", 0x2f4f4f), ("cornflowerblue", 0x6495ed), ("mediumseagreen", 0x3cb371),
    ("lightyellow", 0xffffe0), ("lightpink", 0xffb6c1), ("lightcyan", 0xe0ffff), ("peachpuff", 0xffdab9),
];

fn named_color(name: &str) -> Option<Color> {
    if name == "transparent" {
        return Some(Color::TRANSPARENT);
    }
    NAMED_COLORS.iter().find(|(n, _)| *n == name).map(|(_, v)| {
        Color([(v >> 16) as u8, (v >> 8) as u8, *v as u8, 255])
    })
}

fn parse_shadow(v: &str, current: Color) -> Option<Shadow> {
    let first = v.split(',').next()?.trim();
    if first == "none" {
        return None;
    }
    let ctx = Ctx { font_size: 16.0, root_font_size: 16.0, vw: 0.0, vh: 0.0 };
    let mut nums = Vec::new();
    let mut color = Color([0, 0, 0, 80]);
    let mut inset = false;
    for p in split_value(first) {
        if p == "inset" {
            inset = true;
        } else if let Some(n) = parse_px(p, &ctx) {
            nums.push(n);
        } else if let Some(c) = parse_color(p) {
            color = c;
        } else if p == "currentcolor" {
            color = current;
        }
    }
    if nums.len() < 2 {
        return None;
    }
    Some(Shadow {
        x: nums[0],
        y: nums[1],
        blur: nums.get(2).copied().unwrap_or(0.0),
        spread: nums.get(3).copied().unwrap_or(0.0),
        color,
        inset,
    })
}

fn parse_text_shadow(v: &str, current: Color, ctx: &Ctx) -> Option<Shadow> {
    let mut nums = Vec::new();
    let mut color = current;
    for p in split_value(v.trim()) {
        if let Some(n) = parse_px(p, ctx) {
            nums.push(n);
        } else if let Some(c) = parse_color(p) {
            color = c;
        }
    }
    if nums.len() < 2 {
        return None;
    }
    Some(Shadow { x: nums[0], y: nums[1], blur: nums.get(2).copied().unwrap_or(0.0).max(0.0), spread: 0.0, color, inset: false })
}

/// `inset(t r b l)` (one to four lengths, like `margin`).
fn parse_inset(lv: &str, ctx: &Ctx) -> Option<[Len; 4]> {
    let inner = lv.trim().strip_prefix("inset(")?.strip_suffix(')')?;
    // `round …` corner radii are ignored.
    let inner = inner.split(" round ").next().unwrap_or(inner);
    let v: Vec<Len> = split_value(inner).into_iter().map(|x| parse_len(x, ctx)).collect::<Option<_>>()?;
    match v.len() {
        1 => Some([v[0]; 4]),
        2 => Some([v[0], v[1], v[0], v[1]]),
        3 => Some([v[0], v[1], v[2], v[1]]),
        4 => Some([v[0], v[1], v[2], v[3]]),
        _ => None,
    }
}

fn parse_time(v: &str) -> Option<f32> {
    let v = v.trim();
    if let Some(ms) = v.strip_suffix("ms") {
        return ms.trim().parse::<f32>().ok().map(|x| x / 1000.0);
    }
    v.strip_suffix('s')?.trim().parse().ok()
}

fn parse_direction(v: &str) -> Option<AnimDirection> {
    Some(match v {
        "normal" => AnimDirection::Normal,
        "reverse" => AnimDirection::Reverse,
        "alternate" => AnimDirection::Alternate,
        "alternate-reverse" => AnimDirection::AlternateReverse,
        _ => return None,
    })
}

fn parse_steps(v: &str) -> Option<u32> {
    match v {
        "step-start" | "step-end" => return Some(1),
        _ => {}
    }
    let n = v.strip_prefix("steps(")?.split(|c| c == ',' || c == ')').next()?.trim();
    n.parse().ok().filter(|n: &u32| *n > 0)
}

/// The first animation of an `animation` shorthand.
fn parse_animation(v: &str, _ctx: &Ctx) -> Option<Animation> {
    let first = split_commas(v).first().copied()?.trim().to_string();
    let mut a = Animation { name: String::new(), duration: 0.0, delay: 0.0, iterations: 1.0, direction: AnimDirection::Normal, steps: None };
    let mut times = 0;
    for p in split_value(&first) {
        let lp = p.to_ascii_lowercase();
        if let Some(t) = parse_time(&lp) {
            if times == 0 {
                a.duration = t;
            } else {
                a.delay = t;
            }
            times += 1;
        } else if lp == "infinite" {
            a.iterations = f32::INFINITY;
        } else if let Ok(n) = lp.parse::<f32>() {
            a.iterations = n;
        } else if let Some(d) = parse_direction(&lp) {
            a.direction = d;
        } else if lp.starts_with("steps(") || lp == "step-start" || lp == "step-end" {
            a.steps = parse_steps(&lp);
        } else if lp.starts_with("cubic-bezier(") || matches!(lp.as_str(), "linear" | "ease" | "ease-in" | "ease-out" | "ease-in-out" | "forwards" | "backwards" | "both" | "none" | "running" | "paused") {
        } else {
            a.name = p.to_string();
        }
    }
    (!a.name.is_empty()).then_some(a)
}

fn parse_gradient(v: &str) -> Option<Background> {
    let lower = v.to_ascii_lowercase();
    let start = lower.find("gradient(")?;
    let inner = &v[start + 9..v.rfind(')')?];
    let mut stops = Vec::new();
    let mut angle = 180.0;
    for (i, part) in split_commas(inner).into_iter().enumerate() {
        let part = part.trim();
        if i == 0 {
            if let Some(d) = part.strip_suffix("deg") {
                angle = d.trim().parse().unwrap_or(180.0);
                continue;
            }
            if part.starts_with("to ") {
                angle = match part {
                    "to right" => 90.0,
                    "to left" => 270.0,
                    "to top" => 0.0,
                    "to bottom right" => 135.0,
                    "to top right" => 45.0,
                    _ => 180.0,
                };
                continue;
            }
            if part.starts_with("circle") || part.starts_with("ellipse") || part.contains(" at ") {
                continue;
            }
        }
        let color_part = split_value(part).into_iter().next().unwrap_or(part);
        if let Some(c) = parse_color(color_part) {
            stops.push(c);
        }
    }
    if stops.is_empty() {
        return None;
    }
    Some(Background::Gradient { stops, angle_deg: angle })
}

fn split_commas(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut depth = 0;
    let mut start = 0;
    for (i, c) in s.char_indices() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' if depth == 0 => {
                out.push(&s[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&s[start..]);
    out
}

fn parse_url(v: &str) -> Option<String> {
    let start = v.find("url(")? + 4;
    let end = start + v[start..].find(')')?;
    Some(v[start..end].trim().trim_matches(['"', '\'']).to_string())
}

/// Expands 1-4 box values (`margin: 1px 2px`) into `[top, right, bottom, left]`.
fn four<T: Copy>(vals: &[T]) -> Option<[T; 4]> {
    Some(match vals.len() {
        1 => [vals[0]; 4],
        2 => [vals[0], vals[1], vals[0], vals[1]],
        3 => [vals[0], vals[1], vals[2], vals[1]],
        4 => [vals[0], vals[1], vals[2], vals[3]],
        _ => return None,
    })
}

fn parse_border_style(v: &str) -> Option<BorderStyle> {
    Some(match v {
        "none" | "hidden" => BorderStyle::None,
        "solid" => BorderStyle::Solid,
        "dashed" => BorderStyle::Dashed,
        "dotted" => BorderStyle::Dotted,
        "double" => BorderStyle::Double,
        "groove" | "ridge" | "inset" | "outset" => BorderStyle::Other,
        _ => return None,
    })
}

fn parse_tracks(v: &str, ctx: &Ctx) -> Vec<Track> {
    let mut out = Vec::new();
    for t in split_value(v) {
        if let Some(inner) = t.strip_prefix("repeat(").and_then(|s| s.strip_suffix(')')) {
            let (count, track) = inner.split_once(',').unwrap_or(("1", "1fr"));
            let n: usize = match count.trim() {
                // auto-fit/auto-fill: guess a sensible column count from the min size.
                "auto-fit" | "auto-fill" => {
                    let min = track
                        .trim()
                        .strip_prefix("minmax(")
                        .and_then(|m| m.split(',').next())
                        .and_then(|m| parse_px(m, ctx))
                        .unwrap_or(200.0);
                    ((ctx.vw - 40.0) / (min + 16.0)).floor().clamp(1.0, 12.0) as usize
                }
                c => c.parse().unwrap_or(1),
            };
            let inner_tracks = parse_tracks(track.trim(), ctx);
            for _ in 0..n.min(24) {
                out.extend(inner_tracks.iter().cloned());
            }
        } else if let Some(fr) = t.strip_suffix("fr") {
            out.push(Track::Fr(fr.parse().unwrap_or(1.0)));
        } else if t.starts_with("minmax(") {
            let max = t.trim_end_matches(')').rsplit(',').next().unwrap_or("1fr").trim();
            if let Some(fr) = max.strip_suffix("fr") {
                out.push(Track::Fr(fr.parse().unwrap_or(1.0)));
            } else {
                out.push(parse_len(max, ctx).map_or(Track::Auto, Track::Fixed));
            }
        } else if t == "auto" || t == "min-content" || t == "max-content" {
            out.push(Track::Auto);
        } else if let Some(l) = parse_len(t, ctx) {
            out.push(Track::Fixed(l));
        }
    }
    out
}

fn parse_font_family(v: &str) -> FontFamily {
    let v = v.to_ascii_lowercase();
    for f in v.split(',') {
        let f = f.trim().trim_matches(['"', '\'']);
        if f.contains("mono") || f.contains("courier") || f.contains("consol") || f == "menlo" {
            return FontFamily::Mono;
        }
        if f == "serif" || f.contains("times") || f.contains("georgia") || f.contains("garamond") || f.contains("playfair") || f.contains("merriweather") || f.contains("serif display") || f == "lora" {
            return FontFamily::Serif;
        }
        if f.contains("sans") || f.contains("arial") || f.contains("helvetica") || f.contains("system-ui") || f.contains("-apple-system") || f.contains("inter") || f.contains("roboto") || f.contains("segoe") || f.contains("verdana") || f.contains("lato") || f.contains("poppins") || f.contains("montserrat") {
            return FontFamily::Sans;
        }
    }
    FontFamily::Sans
}

fn parse_weight(v: &str, parent: u16) -> Option<u16> {
    Some(match v {
        "normal" => 400,
        "bold" => 700,
        "bolder" => (parent + 300).min(900),
        "lighter" => parent.saturating_sub(300).max(100),
        n => n.parse().ok()?,
    })
}

fn parse_justify(v: &str) -> Option<Justify> {
    Some(match v {
        "flex-start" | "start" | "left" | "normal" | "stretch" => Justify::Start,
        "flex-end" | "end" | "right" => Justify::End,
        "center" => Justify::Center,
        "space-between" => Justify::SpaceBetween,
        "space-around" => Justify::SpaceAround,
        "space-evenly" => Justify::SpaceEvenly,
        _ => return None,
    })
}

fn parse_align(v: &str) -> Option<Align> {
    Some(match v {
        "stretch" | "normal" => Align::Stretch,
        "flex-start" | "start" | "self-start" => Align::Start,
        "flex-end" | "end" | "self-end" => Align::End,
        "center" => Align::Center,
        "baseline" | "first baseline" => Align::Baseline,
        "auto" => Align::Auto,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------------------------
// Applying declarations
// ---------------------------------------------------------------------------------------------

fn apply(s: &mut ComputedStyle, parent: &ComputedStyle, prop: &str, value: &str, ctx: &Ctx) {
    let v = value.trim();
    let lv = v.to_ascii_lowercase();
    let lv = lv.as_str();
    if lv == "inherit" {
        apply_inherit(s, parent, prop);
        return;
    }
    if lv == "initial" || lv == "unset" || lv == "revert" {
        let d = ComputedStyle::default();
        if lv == "unset" {
            apply_inherit(s, parent, prop);
        } else {
            apply_inherit(s, &d, prop);
        }
        return;
    }
    let len = |x: &str| parse_len(x, ctx);
    let side = |p: &str| -> Option<usize> {
        Some(match p {
            "top" => 0,
            "right" => 1,
            "bottom" => 2,
            "left" => 3,
            _ => return None,
        })
    };
    match prop {
        "display" => {
            s.display = match lv.split_whitespace().last().unwrap_or("") {
                "block" | "flow-root" | "table" | "table-row-group" | "table-header-group" | "table-footer-group" | "table-caption" => {
                    if lv.starts_with("inline") { Display::InlineBlock } else { Display::Block }
                }
                "inline" => Display::Inline,
                "inline-block" | "inline-table" => Display::InlineBlock,
                "list-item" => Display::ListItem,
                "flex" => if lv.starts_with("inline") { Display::InlineFlex } else { Display::Flex },
                "inline-flex" => Display::InlineFlex,
                "grid" => if lv.starts_with("inline") { Display::InlineGrid } else { Display::Grid },
                "inline-grid" => Display::InlineGrid,
                "table-row" => Display::Flex,
                "table-cell" => Display::Block,
                "none" => Display::None,
                "contents" => Display::Contents,
                _ => s.display,
            }
        }
        "position" => {
            s.position = match lv {
                "relative" => Position::Relative,
                "absolute" => Position::Absolute,
                "fixed" => Position::Fixed,
                "sticky" => Position::Sticky,
                _ => Position::Static,
            }
        }
        "top" | "right" | "bottom" | "left" => {
            if let Some(l) = len(v) {
                s.inset[side(prop).unwrap()] = l;
            }
        }
        "inset" => {
            let vals: Vec<Len> = split_value(v).into_iter().filter_map(len).collect();
            if let Some(f) = four(&vals) {
                s.inset = f;
            }
        }
        "color" => {
            if lv == "currentcolor" {
                s.color = parent.color;
            } else if let Some(c) = parse_color(v) {
                s.color = c;
            }
        }
        "background-color" => {
            if let Some(c) = parse_color(v) {
                s.background_color = c;
            } else if lv == "currentcolor" {
                s.background_color = s.color;
            }
        }
        "background" | "background-image" => {
            if prop == "background" {
                s.background_color = Color::TRANSPARENT;
                s.background = Background::None;
            }
            if lv.contains("gradient(") {
                if let Some(g) = parse_gradient(v) {
                    s.background = g;
                }
            } else if let Some(u) = parse_url(v) {
                s.background = Background::Image(u);
            } else if prop == "background-image" && lv == "none" {
                s.background = Background::None;
            }
            if prop == "background" {
                for p in split_value(v) {
                    if !p.contains('(') {
                        if let Some(c) = parse_color(p) {
                            s.background_color = c;
                        }
                    } else if p.starts_with("rgb") || p.starts_with("hsl") {
                        if let Some(c) = parse_color(p) {
                            s.background_color = c;
                        }
                    }
                }
                if lv.contains("cover") {
                    s.background_size = BackgroundSize::Cover;
                } else if lv.contains("contain") {
                    s.background_size = BackgroundSize::Contain;
                }
            }
        }
        "background-size" => {
            s.background_size = match lv {
                "cover" => BackgroundSize::Cover,
                "contain" => BackgroundSize::Contain,
                _ => BackgroundSize::Auto,
            }
        }
        "font-family" => s.font_family = parse_font_family(v),
        "font-size" => {
            // Handled in a pre-pass (affects em units); keep for safety.
            if let Some(fs) = font_size_value(v, parent.font_size, ctx) {
                s.font_size = fs;
            }
        }
        "font-weight" => {
            if let Some(w) = parse_weight(lv, parent.font_weight) {
                s.font_weight = w;
            }
        }
        "font-style" => s.italic = lv == "italic" || lv == "oblique",
        "font" => {
            // [style] [weight] size[/line-height] family
            let parts = split_value(v);
            let mut i = 0;
            while i < parts.len() {
                let p = parts[i].to_ascii_lowercase();
                if p == "italic" || p == "oblique" {
                    s.italic = true;
                } else if let Some(w) = parse_weight(&p, parent.font_weight).filter(|_| p != "normal" || true) {
                    if p.chars().all(|c| c.is_ascii_digit()) || p == "bold" || p == "bolder" || p == "lighter" {
                        s.font_weight = w;
                    }
                } else if let Some((size, lh)) = p.split_once('/') {
                    if let Some(fs) = font_size_value(size, parent.font_size, ctx) {
                        s.font_size = fs;
                    }
                    apply(s, parent, "line-height", lh, ctx);
                    s.font_family = parse_font_family(&parts[i + 1..].join(" "));
                    break;
                } else if let Some(fs) = font_size_value(&p, parent.font_size, ctx) {
                    s.font_size = fs;
                    s.font_family = parse_font_family(&parts[i + 1..].join(" "));
                    break;
                }
                i += 1;
            }
        }
        "line-height" => {
            s.line_height = if lv == "normal" {
                s.font_size * 1.2
            } else if let Ok(n) = lv.parse::<f32>() {
                n * s.font_size
            } else if let Some(p) = lv.strip_suffix('%').and_then(|p| p.parse::<f32>().ok()) {
                p / 100.0 * s.font_size
            } else {
                let c = Ctx { font_size: s.font_size, ..*ctx };
                parse_px(v, &c).unwrap_or(s.line_height)
            }
        }
        "text-align" => {
            s.text_align = match lv {
                "right" | "end" => TextAlign::Right,
                "center" => TextAlign::Center,
                "justify" => TextAlign::Justify,
                _ => TextAlign::Left,
            }
        }
        "text-decoration" | "text-decoration-line" => {
            s.underline = lv.contains("underline");
            s.line_through = lv.contains("line-through");
        }
        "text-transform" => {
            s.text_transform = match lv {
                "uppercase" => TextTransform::Uppercase,
                "lowercase" => TextTransform::Lowercase,
                "capitalize" => TextTransform::Capitalize,
                _ => TextTransform::None,
            }
        }
        "letter-spacing" => s.letter_spacing = if lv == "normal" { 0.0 } else { parse_px(v, ctx).unwrap_or(0.0) },
        "white-space" => {
            s.white_space = match lv {
                "pre" => WhiteSpace::Pre,
                "nowrap" => WhiteSpace::NoWrap,
                "pre-wrap" | "pre-line" | "break-spaces" => WhiteSpace::PreWrap,
                _ => WhiteSpace::Normal,
            }
        }
        "margin" | "padding" => {
            let vals: Vec<Len> = split_value(v).into_iter().filter_map(len).collect();
            if let Some(f) = four(&vals) {
                if prop == "margin" {
                    s.margin = f;
                } else {
                    s.padding = f;
                }
            }
        }
        "margin-inline" | "padding-inline" | "margin-block" | "padding-block" => {
            let vals: Vec<Len> = split_value(v).into_iter().filter_map(len).collect();
            if vals.is_empty() {
                return;
            }
            let (a, b) = (vals[0], *vals.get(1).unwrap_or(&vals[0]));
            let target = if prop.starts_with("margin") { &mut s.margin } else { &mut s.padding };
            if prop.ends_with("inline") {
                target[3] = a;
                target[1] = b;
            } else {
                target[0] = a;
                target[2] = b;
            }
        }
        p if p.starts_with("margin-") || p.starts_with("padding-") => {
            let (kind, side_name) = p.split_once('-').unwrap();
            let idx = match side_name {
                "inline-start" => Some(3),
                "inline-end" => Some(1),
                "block-start" => Some(0),
                "block-end" => Some(2),
                s => side(s),
            };
            if let (Some(i), Some(l)) = (idx, len(v)) {
                if kind == "margin" {
                    s.margin[i] = l;
                } else {
                    s.padding[i] = l;
                }
            }
        }
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let sides: Vec<usize> = match prop.strip_prefix("border-") {
                Some(sd) => vec![side(sd).unwrap()],
                None => vec![0, 1, 2, 3],
            };
            let mut width = 3.0;
            let mut style = BorderStyle::None;
            let mut color = s.color;
            for part in split_value(v) {
                let lp = part.to_ascii_lowercase();
                if let Some(st) = parse_border_style(&lp) {
                    style = st;
                } else if let Some(w) = parse_px(part, ctx) {
                    width = w;
                } else if lp == "thin" {
                    width = 1.0;
                } else if lp == "medium" {
                    width = 3.0;
                } else if lp == "thick" {
                    width = 5.0;
                } else if let Some(c) = parse_color(part) {
                    color = c;
                }
            }
            for i in sides {
                s.border_width[i] = width;
                s.border_style[i] = style;
                s.border_color[i] = color;
            }
        }
        "border-width" | "border-style" | "border-color" => {
            let parts = split_value(v);
            match prop {
                "border-width" => {
                    let vals: Vec<f32> = parts.iter().filter_map(|p| parse_px(p, ctx)).collect();
                    if let Some(f) = four(&vals) {
                        s.border_width = f;
                    }
                }
                "border-style" => {
                    let vals: Vec<BorderStyle> = parts.iter().filter_map(|p| parse_border_style(&p.to_ascii_lowercase())).collect();
                    if let Some(f) = four(&vals) {
                        s.border_style = f;
                    }
                }
                _ => {
                    let vals: Vec<Color> = parts.iter().filter_map(|p| parse_color(p)).collect();
                    if let Some(f) = four(&vals) {
                        s.border_color = f;
                    }
                }
            }
        }
        p if p.starts_with("border-") && (p.ends_with("-width") || p.ends_with("-style") || p.ends_with("-color")) && !p.contains("radius") => {
            let mid = &p[7..p.rfind('-').unwrap()];
            if let Some(i) = side(mid) {
                if p.ends_with("-width") {
                    if let Some(w) = parse_px(v, ctx) {
                        s.border_width[i] = w;
                    }
                } else if p.ends_with("-style") {
                    if let Some(st) = parse_border_style(lv) {
                        s.border_style[i] = st;
                    }
                } else if let Some(c) = parse_color(v) {
                    s.border_color[i] = c;
                }
            }
        }
        "border-radius" => {
            let first = v.split('/').next().unwrap_or(v);
            let vals: Vec<f32> = split_value(first)
                .into_iter()
                .filter_map(|p| match len(p) {
                    // Percent radius: approximate 50% as "pill/circle".
                    Some(Len::Lin { px, pct }) => Some(px + pct * 20.0),
                    _ => None,
                })
                .collect();
            if let Some(f) = four(&vals) {
                s.border_radius = f;
            }
        }
        "border-top-left-radius" | "border-top-right-radius" | "border-bottom-right-radius" | "border-bottom-left-radius" => {
            let i = match prop {
                "border-top-left-radius" => 0,
                "border-top-right-radius" => 1,
                "border-bottom-right-radius" => 2,
                _ => 3,
            };
            if let Some(Len::Lin { px, pct }) = len(split_value(v).first().copied().unwrap_or("0")) {
                s.border_radius[i] = px + pct * 20.0;
            }
        }
        "width" | "height" | "min-width" | "min-height" | "max-width" | "max-height" => {
            let l = if lv == "none" || lv == "fit-content" || lv == "max-content" || lv == "min-content" {
                Some(Len::Auto)
            } else {
                len(v)
            };
            if let Some(l) = l {
                match prop {
                    "width" => s.width = l,
                    "height" => s.height = l,
                    "min-width" => s.min_width = l,
                    "min-height" => s.min_height = l,
                    "max-width" => s.max_width = l,
                    _ => s.max_height = l,
                }
            }
        }
        "box-sizing" => s.border_box = lv == "border-box",
        "flex-direction" => {
            s.flex_direction = match lv {
                "row-reverse" => FlexDirection::RowReverse,
                "column" => FlexDirection::Column,
                "column-reverse" => FlexDirection::ColumnReverse,
                _ => FlexDirection::Row,
            }
        }
        "flex-wrap" => s.flex_wrap = lv.starts_with("wrap"),
        "flex-flow" => {
            for p in split_value(lv) {
                if p.starts_with("wrap") || p == "nowrap" {
                    apply(s, parent, "flex-wrap", p, ctx);
                } else {
                    apply(s, parent, "flex-direction", p, ctx);
                }
            }
        }
        "justify-content" => {
            if let Some(j) = parse_justify(lv) {
                s.justify_content = j;
            }
        }
        "align-items" => {
            if let Some(a) = parse_align(lv) {
                s.align_items = a;
            }
        }
        "place-items" => {
            if let Some(a) = parse_align(split_value(lv).first().copied().unwrap_or("")) {
                s.align_items = a;
            }
        }
        "place-content" => {
            let parts = split_value(lv);
            if let Some(j) = parse_justify(parts.last().copied().unwrap_or("")) {
                s.justify_content = j;
            }
        }
        "align-self" => {
            if let Some(a) = parse_align(lv) {
                s.align_self = a;
            }
        }
        "gap" | "grid-gap" => {
            let vals: Vec<Len> = split_value(v).into_iter().filter_map(len).collect();
            if let Some(r) = vals.first() {
                s.row_gap = *r;
                s.column_gap = *vals.get(1).unwrap_or(r);
            }
        }
        "row-gap" | "grid-row-gap" => {
            if let Some(l) = len(v) {
                s.row_gap = l;
            }
        }
        "column-gap" | "grid-column-gap" => {
            if let Some(l) = len(v) {
                s.column_gap = l;
            }
        }
        "flex" => {
            let parts = split_value(lv);
            match parts.as_slice() {
                ["none"] => {
                    s.flex_grow = 0.0;
                    s.flex_shrink = 0.0;
                    s.flex_basis = Len::Auto;
                }
                ["auto"] => {
                    s.flex_grow = 1.0;
                    s.flex_shrink = 1.0;
                    s.flex_basis = Len::Auto;
                }
                [g] if g.parse::<f32>().is_ok() => {
                    s.flex_grow = g.parse().unwrap();
                    s.flex_shrink = 1.0;
                    s.flex_basis = Len::ZERO;
                }
                [b] => {
                    if let Some(l) = len(b) {
                        s.flex_grow = 1.0;
                        s.flex_basis = l;
                    }
                }
                [g, rest @ ..] => {
                    s.flex_grow = g.parse().unwrap_or(0.0);
                    let mut basis = Len::ZERO;
                    for r in rest {
                        if let Ok(n) = r.parse::<f32>() {
                            s.flex_shrink = n;
                        } else if let Some(l) = len(r) {
                            basis = l;
                        }
                    }
                    s.flex_basis = basis;
                }
                _ => {}
            }
        }
        "flex-grow" => s.flex_grow = lv.parse().unwrap_or(0.0),
        "flex-shrink" => s.flex_shrink = lv.parse().unwrap_or(1.0),
        "flex-basis" => {
            if let Some(l) = len(v) {
                s.flex_basis = l;
            }
        }
        "order" => s.order = lv.parse().unwrap_or(0),
        "grid-template-columns" => s.grid_columns = parse_tracks(v, ctx),
        "grid-column" => {
            if let Some(n) = lv.split("span").nth(1).and_then(|n| n.trim().split(|c: char| !c.is_ascii_digit()).next()).and_then(|n| n.parse().ok()) {
                s.grid_column_span = n;
            } else if lv.contains("1 / -1") || lv.contains("1/-1") {
                s.grid_column_span = 99;
            }
        }
        "list-style" | "list-style-type" => {
            for p in split_value(lv) {
                s.list_style = match p {
                    "none" => ListStyle::None,
                    "disc" => ListStyle::Disc,
                    "circle" => ListStyle::Circle,
                    "square" => ListStyle::Square,
                    "decimal" | "decimal-leading-zero" | "lower-alpha" | "upper-alpha" | "lower-roman" | "upper-roman" | "lower-latin" | "upper-latin" => ListStyle::Decimal,
                    _ => continue,
                };
            }
        }
        "opacity" => s.opacity = lv.parse::<f32>().map(|o| o.clamp(0.0, 1.0)).unwrap_or(1.0),
        "visibility" => s.visible = lv != "hidden" && lv != "collapse",
        "overflow" | "overflow-x" | "overflow-y" => s.overflow_hidden = lv != "visible",
        "box-shadow" => s.box_shadow = parse_shadow(v, s.color),
        "text-shadow" => {
            s.text_shadow = if lv == "none" { Vec::new() } else { split_commas(v).into_iter().filter_map(|l| parse_text_shadow(l, s.color, ctx)).collect() };
        }
        "transform" | "translate" => {
            let mut t = [Len::ZERO; 2];
            if prop == "translate" {
                let parts: Vec<Len> = split_value(v).into_iter().filter_map(|x| parse_len(x, ctx)).collect();
                t = [parts.first().copied().unwrap_or(Len::ZERO), parts.get(1).copied().unwrap_or(Len::ZERO)];
            } else {
                for f in split_value(&lv) {
                    let Some((name, args)) = f.split_once('(') else { continue };
                    let args: Vec<Len> = args.trim_end_matches(')').split(',').filter_map(|x| parse_len(x.trim(), ctx)).collect();
                    match name {
                        "translate" | "translate3d" => {
                            t[0] = args.first().copied().unwrap_or(Len::ZERO);
                            t[1] = args.get(1).copied().unwrap_or(Len::ZERO);
                        }
                        "translatex" => t[0] = args.first().copied().unwrap_or(Len::ZERO),
                        "translatey" => t[1] = args.first().copied().unwrap_or(Len::ZERO),
                        _ => {}
                    }
                }
            }
            s.translate = t;
        }
        "clip-path" => s.clip_inset = parse_inset(&lv, ctx),
        "content" => s.content = Some(v.to_string()),
        "animation" => s.animation = parse_animation(v, ctx),
        "animation-name" | "animation-duration" | "animation-delay" | "animation-iteration-count" | "animation-direction" | "animation-timing-function" => {
            let first = split_commas(v).first().copied().unwrap_or("").trim().to_string();
            let a = s.animation.get_or_insert(Animation { name: String::new(), duration: 0.0, delay: 0.0, iterations: 1.0, direction: AnimDirection::Normal, steps: None });
            match prop {
                "animation-name" => a.name = if first == "none" { String::new() } else { first },
                "animation-duration" => a.duration = parse_time(&first).unwrap_or(0.0),
                "animation-delay" => a.delay = parse_time(&first).unwrap_or(0.0),
                "animation-iteration-count" => a.iterations = if first == "infinite" { f32::INFINITY } else { first.parse().unwrap_or(1.0) },
                "animation-direction" => a.direction = parse_direction(&first).unwrap_or_default(),
                _ => a.steps = parse_steps(&first.to_ascii_lowercase()),
            }
        }
        "aspect-ratio" => {
            let r = match lv.split_once('/') {
                Some((a, b)) => a.trim().parse::<f32>().ok().zip(b.trim().parse::<f32>().ok()).map(|(a, b)| a / b),
                None => lv.parse().ok(),
            };
            s.aspect_ratio = r.filter(|r| *r > 0.0);
        }
        _ => {}
    }
}

fn font_size_value(v: &str, parent_fs: f32, ctx: &Ctx) -> Option<f32> {
    let lv = v.trim().to_ascii_lowercase();
    let kw = match lv.as_str() {
        "xx-small" => Some(9.0),
        "x-small" => Some(10.0),
        "small" => Some(13.0),
        "medium" => Some(16.0),
        "large" => Some(18.0),
        "x-large" => Some(24.0),
        "xx-large" => Some(32.0),
        "xxx-large" => Some(48.0),
        "smaller" => Some(parent_fs / 1.2),
        "larger" => Some(parent_fs * 1.2),
        _ => None,
    };
    if kw.is_some() {
        return kw;
    }
    let c = Ctx { font_size: parent_fs, ..*ctx };
    parse_len(&lv, &c)?.resolve(Some(parent_fs))
}

fn apply_inherit(s: &mut ComputedStyle, p: &ComputedStyle, prop: &str) {
    match prop {
        "color" => s.color = p.color,
        "font-size" => s.font_size = p.font_size,
        "font-weight" => s.font_weight = p.font_weight,
        "font-family" => s.font_family = p.font_family,
        "font-style" => s.italic = p.italic,
        "line-height" => s.line_height = p.line_height,
        "text-align" => s.text_align = p.text_align,
        "background-color" | "background" => {
            s.background_color = p.background_color;
            s.background = p.background.clone();
        }
        "display" => s.display = p.display,
        "margin" => s.margin = p.margin,
        "padding" => s.padding = p.padding,
        "width" => s.width = p.width,
        "height" => s.height = p.height,
        "max-width" => s.max_width = p.max_width,
        "border-color" => s.border_color = p.border_color,
        "text-decoration" => {
            s.underline = p.underline;
            s.line_through = p.line_through;
        }
        "opacity" => s.opacity = p.opacity,
        _ => {}
    }
}

// ---------------------------------------------------------------------------------------------
// The cascade
// ---------------------------------------------------------------------------------------------

/// One compiled rule, ready for matching.
struct CompiledRule<'a> {
    selectors: Vec<Selector>,
    /// 0: the element itself, 1: `::before`, 2: `::after` (selectors stripped of it).
    pseudo: u8,
    decls: &'a [Declaration],
    order: usize,
    origin: u8, // 0 = UA, 1 = author
}

/// A stylesheet with an identifier, in document order.
pub struct SheetRef<'a> {
    pub sheet: &'a Stylesheet,
}

#[derive(Clone, Debug, Default)]
pub struct Styles {
    pub map: HashMap<NodeId, ComputedStyle>,
}

impl Styles {
    pub fn get(&self, id: NodeId) -> Option<&ComputedStyle> {
        self.map.get(&id)
    }
}

thread_local! {
    static UA_SHEET: Stylesheet = css::parse_stylesheet(UA_CSS);
}

/// Computes styles for every element in the document.
pub fn compute_styles(doc: &Document, sheets: &[&Stylesheet], viewport: (f32, f32)) -> Styles {
    UA_SHEET.with(|ua| compute_with_ua(doc, ua, sheets, viewport))
}

fn compile<'a>(sheet: &'a Stylesheet, origin: u8, order: &mut usize, viewport: (f32, f32), out: &mut Vec<CompiledRule<'a>>) {
    for (_, media, rule) in sheet.rules() {
        if let Some(q) = media {
            if !css::media_matches(q, viewport.0, viewport.1) {
                continue;
            }
        }
        let selectors = css::parse_selector_list(&rule.selector);
        if selectors.is_empty() {
            continue;
        }
        // `x::before` / `x::after` selectors get a rule of their own that matches `x`.
        for which in [1u8, 2] {
            let name = if which == 1 { "before" } else { "after" };
            let pseudo: Vec<Selector> = selectors
                .iter()
                .filter(|s| s.parts.last().and_then(|(c, _)| c.pseudo_name.as_deref()) == Some(name))
                .map(|s| {
                    let mut s = s.clone();
                    if let Some((c, _)) = s.parts.last_mut() {
                        c.pseudo_element = false;
                        c.pseudo_name = None;
                    }
                    s
                })
                .collect();
            if !pseudo.is_empty() {
                out.push(CompiledRule { selectors: pseudo, pseudo: which, decls: &rule.declarations, order: *order, origin });
            }
        }
        out.push(CompiledRule { selectors, pseudo: 0, decls: &rule.declarations, order: *order, origin });
        *order += 1;
    }
}

fn compute_with_ua(doc: &Document, ua: &Stylesheet, sheets: &[&Stylesheet], viewport: (f32, f32)) -> Styles {
    let mut rules = Vec::new();
    let mut order = 0;
    compile(ua, 0, &mut order, viewport, &mut rules);
    for s in sheets {
        compile(s, 1, &mut order, viewport, &mut rules);
    }
    let mut styles = Styles::default();
    let mut root_style = ComputedStyle { font_family: FontFamily::Serif, ..Default::default() };
    root_style.display = Display::Block;
    let mut root_font = 16.0;
    // Pre-compute html font size for rem.
    if let Some(html) = doc.html_element() {
        let decls = matched_declarations(doc, html, &rules);
        if let Some(fs) = decls.iter().rev().find(|d| d.property == "font-size") {
            let ctx = Ctx { font_size: 16.0, root_font_size: 16.0, vw: viewport.0, vh: viewport.1 };
            if let Some(f) = font_size_value(&fs.value, 16.0, &ctx) {
                root_font = f;
            }
        }
    }
    let mut stack: Vec<(NodeId, ComputedStyle)> = Vec::new();
    for c in doc.children(doc.root()) {
        stack.push((*c, root_style.clone()));
    }
    while let Some((id, parent)) = stack.pop() {
        if !matches!(doc.node(id).kind, NodeKind::Element(_)) {
            continue;
        }
        let mut style = compute_element(doc, id, &parent, &rules, root_font, viewport);
        style.pseudo = pseudo_layers(doc, id, &style, &rules, root_font, viewport);
        for c in doc.children(id).iter().rev() {
            stack.push((*c, style.clone()));
        }
        styles.map.insert(id, style);
    }
    styles
}

/// The element's `::before` / `::after` boxes that have content.
fn pseudo_layers(doc: &Document, id: NodeId, style: &ComputedStyle, rules: &[CompiledRule], root_font: f32, viewport: (f32, f32)) -> Vec<PseudoLayer> {
    let mut out = Vec::new();
    for which in [1u8, 2] {
        let mut matched: Vec<((u32, u32, u32), usize, u8, &[Declaration])> = Vec::new();
        for r in rules.iter().filter(|r| r.pseudo == which) {
            if let Some(spec) = css::match_list(doc, id, &r.selectors) {
                matched.push((spec, r.order, r.origin, r.decls));
            }
        }
        if matched.is_empty() {
            continue;
        }
        matched.sort_by(|a, b| (a.2, a.0, a.1).cmp(&(b.2, b.0, b.1)));
        let mut decls: Vec<Declaration> = matched.iter().flat_map(|m| m.3.iter().filter(|d| !d.important).cloned()).collect();
        decls.extend(matched.iter().flat_map(|m| m.3.iter().filter(|d| d.important).cloned()));
        if !decls.iter().any(|d| d.property == "content") {
            continue;
        }
        let mut s = compute_from(doc, id, decls, style, root_font, viewport);
        // Pseudo boxes are inline by default and have no boxes of their own.
        s.pseudo.clear();
        let Some(text) = s.content.as_deref().and_then(|c| content_text(doc, id, c)) else { continue };
        if text.trim().is_empty() || s.display == Display::None {
            continue;
        }
        out.push(PseudoLayer { after: which == 2, text, style: Box::new(s) });
    }
    out
}

/// The text of a `content` value: strings and `attr(x)`; `none`/`normal` give nothing.
fn content_text(doc: &Document, id: NodeId, v: &str) -> Option<String> {
    let mut out = String::new();
    for p in split_value(v.trim()) {
        let lp = p.to_ascii_lowercase();
        if lp == "none" || lp == "normal" {
            return None;
        }
        if let Some(name) = lp.strip_prefix("attr(").and_then(|x| x.strip_suffix(')')) {
            out.push_str(doc.element(id).and_then(|e| e.attr(name.trim())).unwrap_or(""));
        } else if (p.starts_with('"') && p.ends_with('"') || p.starts_with('\'') && p.ends_with('\'')) && p.len() >= 2 {
            out.push_str(&p[1..p.len() - 1]);
        }
    }
    Some(out)
}

/// Matched declarations for an element in cascade order (lowest priority first).
fn matched_declarations<'a>(doc: &Document, id: NodeId, rules: &'a [CompiledRule<'a>]) -> Vec<Declaration> {
    let mut matched: Vec<((u32, u32, u32), usize, u8, &'a [Declaration])> = Vec::new();
    for r in rules.iter().filter(|r| r.pseudo == 0) {
        if let Some(spec) = css::match_list(doc, id, &r.selectors) {
            matched.push((spec, r.order, r.origin, r.decls));
        }
    }
    matched.sort_by(|a, b| (a.2, a.0, a.1).cmp(&(b.2, b.0, b.1)));
    let mut normal = Vec::new();
    let mut important = Vec::new();
    for (_, _, _, decls) in &matched {
        for d in decls.iter() {
            if d.important {
                important.push(d.clone());
            } else {
                normal.push(d.clone());
            }
        }
    }
    if let Some(inline) = doc.element(id).and_then(|e| e.attr("style")) {
        for d in css::parse_declarations(inline) {
            if d.important {
                important.push(d);
            } else {
                normal.push(d);
            }
        }
    }
    // Presentational attributes (lowest author priority).
    let mut presentational = Vec::new();
    if let Some(el) = doc.element(id) {
        for (attr, prop) in [("width", "width"), ("height", "height"), ("bgcolor", "background-color"), ("align", "text-align"), ("color", "color")] {
            if let Some(v) = el.attr(attr) {
                if el.tag == "img" || el.tag == "video" || el.tag == "canvas" || el.tag == "iframe" || attr == "bgcolor" || attr == "color" || (attr == "align" && el.tag != "img") || el.tag == "td" || el.tag == "table" {
                    let v = if (attr == "width" || attr == "height") && v.chars().all(|c| c.is_ascii_digit()) { format!("{v}px") } else { v.to_string() };
                    presentational.push(Declaration::new(prop, &v));
                }
            }
        }
        if el.attr("hidden").is_some() {
            presentational.push(Declaration::new("display", "none"));
        }
    }
    // UA declarations are first in `normal` because of origin sorting; presentational hints
    // go right after UA but before author rules.
    let ua_count: usize = matched.iter().filter(|m| m.2 == 0).map(|m| m.3.iter().filter(|d| !d.important).count()).sum();
    let mut out: Vec<Declaration> = normal[..ua_count].to_vec();
    out.extend(presentational);
    out.extend_from_slice(&normal[ua_count..]);
    out.extend(important);
    out
}

pub fn substitute_vars(value: &str, vars: &HashMap<String, String>, depth: u32) -> String {
    if !value.contains("var(") || depth > 8 {
        return value.to_string();
    }
    let mut out = String::new();
    let mut rest = value;
    while let Some(i) = rest.find("var(") {
        out.push_str(&rest[..i]);
        let after = &rest[i + 4..];
        // Find matching paren.
        let mut depth_p = 1;
        let mut end = after.len();
        for (j, c) in after.char_indices() {
            match c {
                '(' => depth_p += 1,
                ')' => {
                    depth_p -= 1;
                    if depth_p == 0 {
                        end = j;
                        break;
                    }
                }
                _ => {}
            }
        }
        let inner = &after[..end];
        let (name, fallback) = match inner.find(',') {
            Some(c) => (inner[..c].trim(), Some(inner[c + 1..].trim())),
            None => (inner.trim(), None),
        };
        let resolved = vars.get(name).cloned().or_else(|| fallback.map(str::to_string)).unwrap_or_default();
        out.push_str(&substitute_vars(&resolved, vars, depth + 1));
        rest = &after[(end + 1).min(after.len())..];
    }
    out.push_str(rest);
    out
}

fn compute_element(doc: &Document, id: NodeId, parent: &ComputedStyle, rules: &[CompiledRule], root_font: f32, viewport: (f32, f32)) -> ComputedStyle {
    compute_from(doc, id, matched_declarations(doc, id, rules), parent, root_font, viewport)
}

fn compute_from(doc: &Document, id: NodeId, decls: Vec<Declaration>, parent: &ComputedStyle, root_font: f32, viewport: (f32, f32)) -> ComputedStyle {
    let mut s = ComputedStyle::inherit_from(parent);
    // Custom properties first. Collect them all, then resolve, so a variable can use one that
    // is set by a later rule on the same element (as Tailwind's gradients do).
    let own: Vec<&String> = decls.iter().filter(|d| d.property.starts_with("--")).map(|d| &d.property).collect();
    for d in &decls {
        if d.property.starts_with("--") {
            s.vars.insert(d.property.clone(), d.value.clone());
        }
    }
    let raw = s.vars.clone();
    for name in own {
        let Some(v) = raw.get(name) else { continue };
        if !v.contains("var(") {
            continue;
        }
        let resolved = if v.contains(name.as_str()) {
            // A self-reference falls back to the inherited value.
            let mut scope = raw.clone();
            match parent.vars.get(name) {
                Some(pv) => scope.insert(name.clone(), pv.clone()),
                None => scope.remove(name),
            };
            substitute_vars(v, &scope, 0)
        } else {
            substitute_vars(v, &raw, 0)
        };
        s.vars.insert(name.clone(), resolved);
    }
    let resolved: Vec<(String, String)> = decls
        .iter()
        .filter(|d| !d.property.starts_with("--"))
        .map(|d| (d.property.clone(), substitute_vars(&d.value, &s.vars, 0)))
        .collect();
    let mut ctx = Ctx { font_size: parent.font_size, root_font_size: root_font, vw: viewport.0, vh: viewport.1 };
    // Font size first (em units depend on it).
    for (p, v) in &resolved {
        if p == "font-size" {
            if v.trim() == "inherit" {
                s.font_size = parent.font_size;
            } else if let Some(fs) = font_size_value(v, parent.font_size, &ctx) {
                s.font_size = fs;
            }
        } else if p == "font" {
            apply(&mut s, parent, p, v, &ctx);
        }
    }
    if doc.tag(id) == Some("html") {
        ctx.root_font_size = s.font_size;
    }
    // Line height inherits as a computed value in px; if the parent used `normal` or a number
    // the proportion should follow our font size.
    if (parent.line_height / parent.font_size - 1.2).abs() < 0.01 {
        s.line_height = s.font_size * 1.2;
    } else if s.font_size != parent.font_size {
        s.line_height = parent.line_height / parent.font_size * s.font_size;
    }
    ctx.font_size = s.font_size;
    for (p, v) in &resolved {
        if p != "font-size" {
            apply(&mut s, parent, p, v, &ctx);
        }
    }
    // `text-shadow` without a colour uses the final `color`.
    if let Some((p, v)) = resolved.iter().rev().find(|(p, _)| p == "text-shadow") {
        apply(&mut s, parent, p, v, &ctx);
    }
    // Borders default to the element's color when not given explicitly.
    if !resolved.iter().any(|(p, _)| p.contains("border") && p.contains("color")) {
        let explicit: Vec<usize> = (0..4).collect();
        for i in explicit {
            let mentioned = resolved.iter().any(|(p, v)| {
                (p == "border" || p == &format!("border-{}", ["top", "right", "bottom", "left"][i])) && split_value(v).iter().any(|x| parse_color(x).is_some())
            });
            if !mentioned {
                s.border_color[i] = s.color;
            }
        }
    }
    s
}

/// Info about an author rule that matches an element (for the style inspector).
#[derive(Clone, Debug)]
pub struct MatchedRule {
    pub sheet: usize,
    pub rule: css::RuleRef,
    pub selector: String,
    pub media: Option<String>,
    pub media_active: bool,
    pub specificity: (u32, u32, u32),
}

/// Lists author rules that match `id`, most specific / latest first.
pub fn matching_rules(doc: &Document, sheets: &[&Stylesheet], id: NodeId, viewport: (f32, f32)) -> Vec<MatchedRule> {
    let mut out = Vec::new();
    let mut order = 0usize;
    let mut with_order = Vec::new();
    for (si, sheet) in sheets.iter().enumerate() {
        for (rref, media, rule) in sheet.rules() {
            order += 1;
            let selectors = css::parse_selector_list(&rule.selector);
            if let Some(spec) = css::match_list(doc, id, &selectors) {
                let active = media.map_or(true, |q| css::media_matches(q, viewport.0, viewport.1));
                with_order.push((
                    order,
                    MatchedRule {
                        sheet: si,
                        rule: rref,
                        selector: rule.selector.clone(),
                        media: media.map(str::to_string),
                        media_active: active,
                        specificity: spec,
                    },
                ));
            }
        }
    }
    with_order.sort_by(|a, b| (b.1.specificity, b.0).cmp(&(a.1.specificity, a.0)));
    out.extend(with_order.into_iter().map(|(_, m)| m));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::html::parse_document;

    fn style_of(html: &str, css: &str, tag: &str) -> ComputedStyle {
        let doc = parse_document(html);
        let sheet = css::parse_stylesheet(css);
        let styles = compute_styles(&doc, &[&sheet], (1000.0, 800.0));
        let id = doc.find_first(doc.root(), tag).unwrap();
        styles.get(id).unwrap().clone()
    }

    #[test]
    fn cascade_basics() {
        let s = style_of(
            r#"<html><body><div class="a" id="x" style="padding: 4px"><p>hi</p></div></body></html>"#,
            ":root { --brand: #ff0000 } .a { color: var(--brand); margin: 10px auto; font-size: 20px } #x { color: blue } div { color: green !important }",
            "div",
        );
        assert_eq!(s.color, Color([0, 128, 0, 255]));
        assert_eq!(s.margin[0], Len::px(10.0));
        assert!(s.margin[1].is_auto());
        assert_eq!(s.padding[3], Len::px(4.0));
        assert_eq!(s.display, Display::Block);
        assert_eq!(s.font_size, 20.0);
        let p = style_of(r#"<html><body><div class="a"><p>hi</p></div></body></html>"#, ".a { font-size: 20px; color: var(--c, rgb(1,2,3)) } p { margin: 1em }", "p");
        assert_eq!(p.font_size, 20.0);
        assert_eq!(p.color, Color([1, 2, 3, 255]));
        assert_eq!(p.margin[0], Len::px(20.0));
    }

    #[test]
    fn media_and_flex() {
        let css = ".row { display: flex; gap: 1rem; justify-content: space-between } @media (max-width: 600px) { .row { flex-direction: column } }";
        let s = style_of(r#"<div class="row"></div>"#, css, "div");
        assert!(s.display.is_flex());
        assert_eq!(s.flex_direction, FlexDirection::Row);
        assert_eq!(s.column_gap, Len::px(16.0));
        assert_eq!(s.justify_content, Justify::SpaceBetween);
    }

    #[test]
    fn colors() {
        assert_eq!(parse_color("#fff"), Some(Color::WHITE));
        assert_eq!(parse_color("rgba(0, 0, 0, .5)"), Some(Color([0, 0, 0, 128])));
        assert_eq!(parse_color("rgb(10 20 30 / 50%)"), Some(Color([10, 20, 30, 128])));
        assert_eq!(parse_color("hsl(0, 100%, 50%)"), Some(Color([255, 0, 0, 255])));
        assert_eq!(parse_color("teal"), Some(Color([0, 128, 128, 255])));
    }

    #[test]
    fn calc_and_units() {
        let ctx = Ctx { font_size: 16.0, root_font_size: 16.0, vw: 1000.0, vh: 800.0 };
        assert_eq!(parse_len("calc(100% - 40px)", &ctx), Some(Len::Lin { px: -40.0, pct: 100.0 }));
        assert_eq!(parse_len("50vw", &ctx), Some(Len::px(500.0)));
        assert_eq!(parse_len("clamp(1rem, 2vw, 3rem)", &ctx), Some(Len::px(20.0)));
    }

    #[test]
    fn matched_rules_listing() {
        let doc = parse_document(r#"<p class="lead">x</p>"#);
        let sheet = css::parse_stylesheet("p { color: red } .lead { color: blue } @media (max-width: 100px) { p.lead { margin: 0 } }");
        let m = matching_rules(&doc, &[&sheet], doc.find_first(doc.root(), "p").unwrap(), (1000.0, 800.0));
        assert_eq!(m.len(), 3);
        assert_eq!(m[0].selector, "p.lead");
        assert!(!m[0].media_active);
    }
}
