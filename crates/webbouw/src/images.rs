//! Loads images referenced by the page (relative to the page's folder) for the design view.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use egui::{ColorImage, TextureHandle, TextureOptions, Vec2};

use crate::layout::ImageSizer;

enum Entry {
    Missing,
    Decoded { image: Option<ColorImage>, size: Vec2, texture: Option<TextureHandle> },
}

#[derive(Default)]
pub struct ImageCache {
    base: Option<PathBuf>,
    entries: HashMap<PathBuf, Entry>,
    /// Bumped whenever an image finished loading; part of the layout cache key.
    pub generation: u64,
}

impl ImageCache {
    pub fn set_base(&mut self, base: Option<PathBuf>) {
        if self.base != base {
            self.base = base;
        }
    }

    pub fn resolve(&self, src: &str) -> Option<PathBuf> {
        let src = src.trim();
        if src.is_empty() || src.starts_with("data:") || src.contains("://") || src.starts_with("//") {
            return None;
        }
        let clean = src.split(['?', '#']).next().unwrap_or(src);
        let clean = percent_decode(clean);
        let p = Path::new(&clean);
        if p.is_absolute() {
            if p.exists() {
                return Some(p.to_path_buf());
            }
            // Root relative to the site folder.
            return self.base.as_ref().map(|b| b.join(clean.trim_start_matches('/')));
        }
        Some(self.base.clone().unwrap_or_default().join(p))
    }

    fn load(&mut self, path: &Path) -> &mut Entry {
        if !self.entries.contains_key(path) {
            let entry = match image::open(path) {
                Ok(img) => {
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let ci = ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    self.generation += 1;
                    Entry::Decoded { image: Some(ci), size: Vec2::new(size[0] as f32, size[1] as f32), texture: None }
                }
                Err(_) => Entry::Missing,
            };
            self.entries.insert(path.to_path_buf(), entry);
        }
        self.entries.get_mut(path).unwrap()
    }

    /// Texture for painting (uploads on first use).
    pub fn texture(&mut self, ctx: &egui::Context, src: &str) -> Option<(egui::TextureId, Vec2)> {
        let path = self.resolve(src)?;
        match self.load(&path) {
            Entry::Missing => None,
            Entry::Decoded { image, size, texture } => {
                if texture.is_none() {
                    let img = image.take()?;
                    *texture = Some(ctx.load_texture(path.to_string_lossy(), img, TextureOptions::LINEAR));
                }
                texture.as_ref().map(|t| (t.id(), *size))
            }
        }
    }

    /// Forget everything (e.g. after files changed on disk).
    pub fn clear(&mut self) {
        self.entries.clear();
        self.generation += 1;
    }
}

impl ImageSizer for ImageCache {
    fn image_size(&mut self, src: &str) -> Option<Vec2> {
        let path = self.resolve(src)?;
        match self.load(&path) {
            Entry::Missing => None,
            Entry::Decoded { size, .. } => Some(*size),
        }
    }
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}
