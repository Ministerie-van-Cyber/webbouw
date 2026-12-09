//! Exporting a site: collecting its files (optionally without WebCraft's own markers),
//! writing them to a folder, or packing them into a ZIP archive.

use std::collections::{BTreeMap, VecDeque};
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::components::{COMPONENTS_DIR, COMPONENT_ATTR, EDITABLE_ATTR, MASTER_ATTR};
use crate::dom::Document;
use crate::html::{self, WriteOptions};

/// A file to export, with its path relative to the site folder (forward slashes).
#[derive(Clone, Debug)]
pub struct ExportFile {
    pub rel: String,
    pub data: Vec<u8>,
}

/// The result of collecting a site.
#[derive(Default, Debug)]
pub struct Collected {
    pub files: Vec<ExportFile>,
    /// Things that were left out, for the user to check.
    pub warnings: Vec<String>,
}

impl Collected {
    pub fn total_bytes(&self) -> u64 {
        self.files.iter().map(|f| f.data.len() as u64).sum()
    }
}

fn skip_name(name: &str) -> bool {
    name.starts_with('.') || matches!(name, "node_modules" | "target" | COMPONENTS_DIR | "Thumbs.db" | "desktop.ini") || name.ends_with('~')
}

fn is_html(p: &Path) -> bool {
    matches!(p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref(), Some("html" | "htm"))
}

fn rel_string(root: &Path, p: &Path) -> Option<String> {
    let r = p.strip_prefix(root).ok()?;
    Some(r.components().map(|c| c.as_os_str().to_string_lossy().to_string()).collect::<Vec<_>>().join("/"))
}

/// Removes WebCraft's component and master page markers. Returns whether anything changed.
pub fn strip_editor_attrs(doc: &mut Document) -> bool {
    let mut changed = false;
    for n in doc.descendants(doc.root()) {
        if let Some(el) = doc.element_mut(n) {
            for a in [COMPONENT_ATTR, EDITABLE_ATTR, MASTER_ATTR] {
                if el.attr(a).is_some() {
                    el.remove_attr(a);
                    changed = true;
                }
            }
        }
    }
    changed
}

/// Reads a file for export; HTML loses the editor's markers when `clean` is set.
fn export_bytes(path: &Path, clean: bool) -> io::Result<Vec<u8>> {
    let data = std::fs::read(path)?;
    if clean && is_html(path) {
        if let Ok(src) = std::str::from_utf8(&data) {
            if src.contains("data-wc-") {
                let mut doc = html::parse_document(src);
                if strip_editor_attrs(&mut doc) {
                    return Ok(html::write_document(&doc, &WriteOptions::default()).into_bytes());
                }
            }
        }
    }
    Ok(data)
}

/// Every file of a site folder, except hidden files, `_components` and build folders.
pub fn collect_site(site: &Path, clean: bool) -> io::Result<Collected> {
    let mut out = Collected::default();
    let mut stack = vec![site.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let mut entries: Vec<_> = std::fs::read_dir(&dir)?.flatten().collect();
        entries.sort_by_key(|e| e.file_name());
        for e in entries {
            let name = e.file_name().to_string_lossy().to_string();
            if skip_name(&name) {
                continue;
            }
            let p = e.path();
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() {
                out.warnings.push(format!("Skipped link {}", p.display()));
            } else if ft.is_dir() {
                stack.push(p);
            } else if let Some(rel) = rel_string(site, &p) {
                match export_bytes(&p, clean) {
                    Ok(data) => out.files.push(ExportFile { rel, data }),
                    Err(e) => out.warnings.push(format!("Could not read {rel}: {e}")),
                }
            }
        }
    }
    out.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

/// A page and every local file it uses (stylesheets, scripts, images, fonts, linked pages
/// and what they use), as long as they are inside `root`.
pub fn collect_page(root: &Path, page: &Path, clean: bool) -> Collected {
    let mut out = Collected::default();
    let mut seen: BTreeMap<String, ()> = BTreeMap::new();
    let mut queue: VecDeque<PathBuf> = VecDeque::from([page.to_path_buf()]);
    while let Some(p) = queue.pop_front() {
        let Some(rel) = rel_string(root, &p) else {
            out.warnings.push(format!("Left out {} (outside the page's folder)", p.display()));
            continue;
        };
        if seen.insert(rel.clone(), ()).is_some() {
            continue;
        }
        let data = match export_bytes(&p, clean) {
            Ok(d) => d,
            Err(e) => {
                out.warnings.push(format!("Missing {rel}: {e}"));
                continue;
            }
        };
        let dir = p.parent().map(Path::to_path_buf).unwrap_or_default();
        let refs = match p.extension().and_then(|x| x.to_str()).map(|x| x.to_ascii_lowercase()).as_deref() {
            Some("html" | "htm") => html_refs(&String::from_utf8_lossy(&data)),
            Some("css") => css_refs(&String::from_utf8_lossy(&data)),
            _ => Vec::new(),
        };
        for r in refs {
            if let Some(path) = resolve_local(&dir, &r) {
                queue.push_back(path);
            }
        }
        out.files.push(ExportFile { rel, data });
    }
    out.files.sort_by(|a, b| a.rel.cmp(&b.rel));
    out
}

/// A local file path for a reference, or None for external URLs and anchors.
fn resolve_local(dir: &Path, r: &str) -> Option<PathBuf> {
    let r = r.trim();
    if r.is_empty() || r.starts_with('#') || r.starts_with("//") || r.starts_with('/') || r.contains(':') {
        return None;
    }
    let path = r.split(['?', '#']).next()?;
    if path.is_empty() {
        return None;
    }
    let decoded = path.replace("%20", " ");
    let mut out = dir.to_path_buf();
    for c in Path::new(&decoded).components() {
        match c {
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(n) => out.push(n),
            _ => {}
        }
    }
    Some(out)
}

/// References in an HTML file: src, href, poster, srcset and url() in style attributes and
/// <style> elements.
pub fn html_refs(src: &str) -> Vec<String> {
    let doc = html::parse_document(src);
    let mut out = Vec::new();
    for n in doc.descendants(doc.root()) {
        if let Some(el) = doc.element(n) {
            for (name, value) in &el.attrs {
                match name.as_str() {
                    "src" | "poster" | "data" => out.push(value.clone()),
                    "href" => {
                        // Pages linked with <a>, stylesheets/icons with <link>.
                        if el.tag != "link" || !el.attr("rel").unwrap_or("").contains("preconnect") {
                            out.push(value.clone());
                        }
                    }
                    "srcset" => out.extend(value.split(',').filter_map(|c| c.split_whitespace().next()).map(str::to_string)),
                    "style" => out.extend(css_refs(value)),
                    _ => {}
                }
            }
            if el.tag == "style" {
                out.extend(css_refs(&doc.text_content(n)));
            }
        }
    }
    out
}

/// `url(...)` and `@import` references in CSS.
pub fn css_refs(css: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = css;
    while let Some(i) = rest.find("url(") {
        rest = &rest[i + 4..];
        let end = rest.find(')').unwrap_or(rest.len());
        let v = rest[..end].trim().trim_matches(['"', '\'']);
        if !v.starts_with("data:") {
            out.push(v.to_string());
        }
        rest = &rest[end..];
    }
    let mut rest = css;
    while let Some(i) = rest.find("@import") {
        rest = &rest[i + 7..];
        let t = rest.trim_start();
        if let Some(q) = t.chars().next().filter(|c| *c == '"' || *c == '\'') {
            if let Some(end) = t[1..].find(q) {
                out.push(t[1..1 + end].to_string());
            }
        }
    }
    out
}

/// Writes the files below `dest`. Returns the number written.
pub fn write_folder(files: &[ExportFile], dest: &Path) -> io::Result<usize> {
    for f in files {
        let path = dest.join(&f.rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&path, &f.data)?;
    }
    Ok(files.len())
}

// ---------------------------------------------------------------------------------------------
// ZIP (stored, no compression: images are compressed already and pages are small)

fn crc32(data: &[u8]) -> u32 {
    static TABLE: std::sync::OnceLock<[u32; 256]> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = [0u32; 256];
        for (i, slot) in t.iter_mut().enumerate() {
            let mut c = i as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
            *slot = c;
        }
        t
    });
    let mut c = 0xFFFF_FFFFu32;
    for b in data {
        c = table[((c ^ *b as u32) & 0xFF) as usize] ^ (c >> 8);
    }
    c ^ 0xFFFF_FFFF
}

/// MS-DOS date and time for "now" (UTC).
fn dos_time() -> (u16, u16) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let days = (secs / 86_400) as i64;
    let rem = secs % 86_400;
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    let date = (((y - 1980).max(0) as u16) << 9) | ((m as u16) << 5) | d as u16;
    let time = (((rem / 3600) as u16) << 11) | ((((rem % 3600) / 60) as u16) << 5) | ((rem % 60) / 2) as u16;
    (time, date)
}

/// Packs the files into a ZIP archive.
pub fn zip(files: &[ExportFile]) -> Vec<u8> {
    let (time, date) = dos_time();
    let mut out = Vec::new();
    let mut central = Vec::new();
    for f in files {
        let name = f.rel.as_bytes();
        let crc = crc32(&f.data);
        let size = f.data.len() as u32;
        let offset = out.len() as u32;
        let le16 = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
        let le32 = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
        // Local file header. Flag bit 11: names are UTF-8.
        le32(&mut out, 0x0403_4b50);
        le16(&mut out, 10);
        le16(&mut out, 1 << 11);
        le16(&mut out, 0);
        le16(&mut out, time);
        le16(&mut out, date);
        le32(&mut out, crc);
        le32(&mut out, size);
        le32(&mut out, size);
        le16(&mut out, name.len() as u16);
        le16(&mut out, 0);
        out.extend_from_slice(name);
        out.extend_from_slice(&f.data);
        // Central directory entry.
        le32(&mut central, 0x0201_4b50);
        le16(&mut central, 20);
        le16(&mut central, 10);
        le16(&mut central, 1 << 11);
        le16(&mut central, 0);
        le16(&mut central, time);
        le16(&mut central, date);
        le32(&mut central, crc);
        le32(&mut central, size);
        le32(&mut central, size);
        le16(&mut central, name.len() as u16);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le16(&mut central, 0);
        le32(&mut central, 0);
        le32(&mut central, offset);
        central.extend_from_slice(name);
    }
    let cd_offset = out.len() as u32;
    let cd_size = central.len() as u32;
    out.extend_from_slice(&central);
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0, 0]);
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&(files.len() as u16).to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&[0, 0]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("wc-export-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn crc_matches_known_value() {
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn collects_and_cleans_a_site() {
        let d = tmp("site");
        std::fs::create_dir_all(d.join("css")).unwrap();
        std::fs::create_dir_all(d.join("_components")).unwrap();
        std::fs::create_dir_all(d.join(".git")).unwrap();
        std::fs::write(d.join("index.html"), r#"<html data-wc-master="m.html"><body><div data-wc-component="card">x</div></body></html>"#).unwrap();
        std::fs::write(d.join("css/site.css"), "body{}").unwrap();
        std::fs::write(d.join("_components/card.html"), "<div></div>").unwrap();
        std::fs::write(d.join(".git/config"), "x").unwrap();
        let c = collect_site(&d, true).unwrap();
        let names: Vec<&str> = c.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(names, ["css/site.css", "index.html"]);
        let html = String::from_utf8(c.files[1].data.clone()).unwrap();
        assert!(!html.contains("data-wc-"), "{html}");
        let raw = collect_site(&d, false).unwrap();
        assert!(String::from_utf8_lossy(&raw.files[1].data).contains("data-wc-component"));
        let out = d.join("out");
        assert_eq!(write_folder(&c.files, &out).unwrap(), 2);
        assert!(out.join("css/site.css").exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn collects_what_a_page_uses() {
        let d = tmp("page");
        std::fs::create_dir_all(d.join("css")).unwrap();
        std::fs::create_dir_all(d.join("img")).unwrap();
        std::fs::write(
            d.join("index.html"),
            r##"<html><head><link rel="stylesheet" href="css/site.css"><link rel="stylesheet" href="https://cdn.x/y.css"></head><body style="background:url('img/bg.png')"><img src="img/a.png" srcset="img/a.png 1x, img/a2.png 2x"><a href="about.html#top">About</a><a href="#x">x</a><img src="../outside.png"></body></html>"##,
        )
        .unwrap();
        std::fs::write(d.join("about.html"), "<html><body><img src=img/b.png></body></html>").unwrap();
        std::fs::write(d.join("css/site.css"), "@import 'more.css'; h1{background:url(../img/h.png)} p{background:url(data:image/png;base64,AA)}").unwrap();
        std::fs::write(d.join("css/more.css"), "").unwrap();
        for f in ["a.png", "a2.png", "b.png", "bg.png", "h.png"] {
            std::fs::write(d.join("img").join(f), [1, 2, 3]).unwrap();
        }
        std::fs::write(d.join("unused.txt"), "x").unwrap();
        let c = collect_page(&d, &d.join("index.html"), true);
        let names: Vec<&str> = c.files.iter().map(|f| f.rel.as_str()).collect();
        assert_eq!(names, ["about.html", "css/more.css", "css/site.css", "img/a.png", "img/a2.png", "img/b.png", "img/bg.png", "img/h.png", "index.html"]);
        assert_eq!(c.warnings.len(), 1, "{:?}", c.warnings);
        let z = zip(&c.files);
        assert_eq!(&z[..4], b"PK\x03\x04");
        assert_eq!(&z[z.len() - 22..z.len() - 18], b"PK\x05\x06");
        let _ = std::fs::remove_dir_all(&d);
    }
}
