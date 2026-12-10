//! Minimal syntax highlighting for HTML and CSS in the code editor.

use egui::text::{LayoutJob, TextFormat};
use egui::{Color32, FontId};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Lang {
    Html,
    Css,
}

struct Palette {
    text: Color32,
    tag: Color32,
    attr: Color32,
    string: Color32,
    comment: Color32,
    punct: Color32,
    number: Color32,
}

fn palette(dark: bool) -> Palette {
    if dark {
        Palette {
            text: Color32::from_rgb(212, 214, 220),
            tag: Color32::from_rgb(110, 170, 255),
            attr: Color32::from_rgb(160, 210, 255),
            string: Color32::from_rgb(230, 180, 120),
            comment: Color32::from_rgb(110, 130, 110),
            punct: Color32::from_rgb(140, 145, 160),
            number: Color32::from_rgb(180, 220, 150),
        }
    } else {
        Palette {
            text: Color32::from_rgb(30, 30, 30),
            tag: Color32::from_rgb(20, 80, 180),
            attr: Color32::from_rgb(140, 40, 140),
            string: Color32::from_rgb(170, 60, 20),
            comment: Color32::from_rgb(100, 130, 100),
            punct: Color32::from_rgb(110, 110, 120),
            number: Color32::from_rgb(20, 120, 60),
        }
    }
}

pub fn highlight(text: &str, lang: Lang, dark: bool, font_size: f32) -> LayoutJob {
    let pal = palette(dark);
    let font = FontId::monospace(font_size);
    let mut job = LayoutJob::default();
    let mut push = |job: &mut LayoutJob, s: &str, c: Color32| {
        if !s.is_empty() {
            job.append(s, 0.0, TextFormat::simple(font.clone(), c));
        }
    };
    match lang {
        Lang::Html => {
            let mut rest = text;
            while !rest.is_empty() {
                if rest.starts_with("<!--") {
                    let end = rest.find("-->").map_or(rest.len(), |i| i + 3);
                    push(&mut job, &rest[..end], pal.comment);
                    rest = &rest[end..];
                } else if rest.starts_with('<') {
                    let end = rest.find('>').map_or(rest.len(), |i| i + 1);
                    let tag = &rest[..end];
                    highlight_tag(&mut job, tag, &pal, &mut push);
                    let name = tag.trim_start_matches('<').split(|c: char| c.is_whitespace() || c == '>').next().unwrap_or("").to_ascii_lowercase();
                    rest = &rest[end..];
                    if name == "style" || name == "script" {
                        let close = format!("</{name}");
                        let body_end = rest.to_ascii_lowercase().find(&close).unwrap_or(rest.len());
                        if name == "style" {
                            css_into(&mut job, &rest[..body_end], &pal, &mut push);
                        } else {
                            push(&mut job, &rest[..body_end], pal.text);
                        }
                        rest = &rest[body_end..];
                    }
                } else {
                    let end = rest.find('<').unwrap_or(rest.len());
                    push(&mut job, &rest[..end], pal.text);
                    rest = &rest[end..];
                }
            }
        }
        Lang::Css => css_into(&mut job, text, &pal, &mut push),
    }
    job
}

fn highlight_tag(job: &mut LayoutJob, tag: &str, pal: &Palette, push: &mut impl FnMut(&mut LayoutJob, &str, Color32)) {
    let mut chars = tag.char_indices().peekable();
    let mut state = 0; // 0 = name, 1 = attrs
    let mut start = 0;
    while let Some((i, c)) = chars.next() {
        match c {
            '<' | '>' | '/' | '=' => {
                if i > start {
                    push(job, &tag[start..i], if state == 0 { pal.tag } else { pal.attr });
                }
                push(job, &tag[i..i + 1], pal.punct);
                start = i + 1;
            }
            '"' | '\'' => {
                if i > start {
                    push(job, &tag[start..i], pal.attr);
                }
                let end = tag[i + 1..].find(c).map_or(tag.len(), |e| i + 1 + e + 1);
                push(job, &tag[i..end], pal.string);
                while chars.peek().map_or(false, |(j, _)| *j < end) {
                    chars.next();
                }
                start = end;
            }
            c if c.is_whitespace() => {
                if i > start {
                    push(job, &tag[start..i], if state == 0 { pal.tag } else { pal.attr });
                }
                push(job, &tag[i..i + c.len_utf8()], pal.text);
                start = i + c.len_utf8();
                state = 1;
            }
            _ => {}
        }
    }
    if start < tag.len() {
        push(job, &tag[start..], if state == 0 { pal.tag } else { pal.attr });
    }
}

fn css_into(job: &mut LayoutJob, text: &str, pal: &Palette, push: &mut impl FnMut(&mut LayoutJob, &str, Color32)) {
    let mut rest = text;
    let mut depth = 0;
    let mut in_value = false;
    while !rest.is_empty() {
        if rest.starts_with("/*") {
            let end = rest.find("*/").map_or(rest.len(), |i| i + 2);
            push(job, &rest[..end], pal.comment);
            rest = &rest[end..];
            continue;
        }
        let c = rest.chars().next().unwrap();
        let len = c.len_utf8();
        match c {
            '{' => {
                depth += 1;
                in_value = false;
                push(job, &rest[..len], pal.punct);
                rest = &rest[len..];
            }
            '}' => {
                depth -= 1;
                in_value = false;
                push(job, &rest[..len], pal.punct);
                rest = &rest[len..];
            }
            ':' if depth > 0 && !in_value => {
                in_value = true;
                push(job, &rest[..len], pal.punct);
                rest = &rest[len..];
            }
            ';' => {
                in_value = false;
                push(job, &rest[..len], pal.punct);
                rest = &rest[len..];
            }
            '"' | '\'' => {
                let end = rest[1..].find(c).map_or(rest.len(), |e| e + 2);
                push(job, &rest[..end], pal.string);
                rest = &rest[end..];
            }
            _ => {
                let end = rest
                    .find(|ch: char| matches!(ch, '{' | '}' | ':' | ';' | '"' | '\'') || (ch == '/' && false))
                    .unwrap_or(rest.len())
                    .max(len);
                let end = match rest[..end].find("/*") {
                    Some(0) => 2,
                    Some(i) => i,
                    None => end,
                };
                let piece = &rest[..end];
                let color = if depth == 0 || (depth > 0 && !in_value && piece.contains('{')) {
                    pal.tag
                } else if in_value {
                    if piece.trim_start().starts_with(|ch: char| ch.is_ascii_digit() || ch == '#' || ch == '-') { pal.number } else { pal.string }
                } else if depth > 1 && !in_value && !piece.trim().is_empty() && rest[end..].starts_with('{') {
                    pal.tag
                } else {
                    pal.attr
                };
                // Selectors inside @media blocks (depth 1 followed by '{').
                let color = if depth >= 1 && !in_value && rest[end..].starts_with('{') { pal.tag } else { color };
                push(job, piece, color);
                rest = &rest[end..];
            }
        }
    }
}
