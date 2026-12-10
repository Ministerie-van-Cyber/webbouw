//! Webbouw – a visual HTML & CSS page editor written in Rust.
//!
//! Usage: `webbouw [options] [page.html | site-folder]…` (see `webbouw --help`).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![recursion_limit = "512"]

mod ai;
mod app;
mod assets;
mod buttons88;
mod components_ui;
mod highlight;
mod icon;
mod images;
mod layout;
mod mcp;
mod mcp_tools;
mod nietje;
mod paint;
mod preview;
mod publish;
mod sftp;
mod text_fx_ui;
mod tools;
mod ui_canvas;
mod ui_code;
mod ui_css;
mod ui_element;
mod ui_framework;
mod ui_side;
mod ui_style;
mod ui_tree;
mod welcome;

use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily};

/// Registers the page rendering fonts (Liberation, SIL OFL) next to egui's UI fonts.
pub fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let add = |fonts: &mut FontDefinitions, name: &str, bytes: &'static [u8]| {
        fonts.font_data.insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
        let mut list = vec![name.to_owned()];
        // Fall back to egui's fonts for symbols and emoji.
        list.extend(fonts.families.get(&FontFamily::Proportional).cloned().unwrap_or_default());
        fonts.families.insert(FontFamily::Name(name.into()), list);
    };
    add(&mut fonts, "wc-sans", include_bytes!("../../../assets/fonts/LiberationSans-Regular.ttf"));
    add(&mut fonts, "wc-sans-bold", include_bytes!("../../../assets/fonts/LiberationSans-Bold.ttf"));
    add(&mut fonts, "wc-serif", include_bytes!("../../../assets/fonts/LiberationSerif-Regular.ttf"));
    add(&mut fonts, "wc-serif-bold", include_bytes!("../../../assets/fonts/LiberationSerif-Bold.ttf"));
    add(&mut fonts, "wc-mono", include_bytes!("../../../assets/fonts/LiberationMono-Regular.ttf"));
    // Liberation Sans also covers symbols (arrows, triangles, ×) for the UI itself.
    for fam in [FontFamily::Proportional, FontFamily::Monospace] {
        if let Some(list) = fonts.families.get_mut(&fam) {
            list.push("wc-sans".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

const HELP: &str = "Webbouw – a visual HTML & CSS editor

Usage: webbouw [options] [page.html | site-folder]…

Without arguments Webbouw opens its start screen.

Options:
  --mcp                  start the MCP server for AI assistants (remembered)
  --no-mcp               don't start the MCP server (remembered)
  --mcp-bridge [url]     run as a stdio MCP server that forwards to a running
                         Webbouw (default http://127.0.0.1:7879/mcp); no window
  --write-icon <file>    write the app icon (.png 512×512 or .ico) and exit
  -h, --help             show this help
  -V, --version          show the version
";

/// Webbouw used to be called WebCraft: move its settings, keys and upload queue over once.
fn migrate_old_data_dir() {
    let (Some(new), Some(old)) = (eframe::storage_dir("webbouw"), eframe::storage_dir("webcraft")) else { return };
    if new.exists() || !old.is_dir() {
        return;
    }
    if std::fs::rename(&old, &new).is_ok() {
        return;
    }
    // Different file systems: copy instead (the old folder stays as a backup).
    fn copy(from: &std::path::Path, to: &std::path::Path) -> std::io::Result<()> {
        std::fs::create_dir_all(to)?;
        for e in std::fs::read_dir(from)? {
            let e = e?;
            let target = to.join(e.file_name());
            if e.file_type()?.is_dir() {
                copy(&e.path(), &target)?;
            } else {
                std::fs::copy(e.path(), &target)?;
            }
        }
        Ok(())
    }
    if let Err(e) = copy(&old, &new) {
        eprintln!("webbouw: could not move the old WebCraft settings from {}: {e}", old.display());
    }
}

fn main() -> eframe::Result<()> {
    migrate_old_data_dir();
    let mut opts = app::StartOptions::default();
    let mut args = std::env::args().skip(1).peekable();
    while let Some(a) = args.next() {
        match a.as_str() {
            "-h" | "--help" => {
                print!("{HELP}");
                return Ok(());
            }
            "-V" | "--version" => {
                println!("webbouw {}", env!("CARGO_PKG_VERSION"));
                return Ok(());
            }
            "--mcp" => opts.mcp = Some(true),
            "--no-mcp" => opts.mcp = Some(false),
            "--mcp-bridge" => {
                let url = match args.peek() {
                    Some(u) if u.starts_with("http") => args.next().unwrap(),
                    _ => format!("http://127.0.0.1:{}/mcp", mcp::DEFAULT_PORT),
                };
                if let Err(e) = mcp::run_bridge(&url) {
                    eprintln!("webbouw: {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
            "--write-icon" => {
                let Some(path) = args.next() else {
                    eprintln!("webbouw: --write-icon needs a file name");
                    std::process::exit(2);
                };
                // ICO files (Windows shortcuts) can be at most 256×256.
                let size = if path.to_ascii_lowercase().ends_with(".ico") { 256 } else { 512 };
                if let Err(e) = icon::write_png(std::path::Path::new(&path), size) {
                    eprintln!("webbouw: {e}");
                    std::process::exit(1);
                }
                return Ok(());
            }
            // macOS adds this when an app is started from Finder.
            s if s.starts_with("-psn_") => {}
            s if s.starts_with("--") => {
                eprintln!("webbouw: unknown option {s} (see --help)");
                std::process::exit(2);
            }
            _ => opts.paths.push(a),
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Webbouw")
            .with_app_id("webbouw")
            .with_icon(Arc::new(icon::egui_icon(256)))
            .with_inner_size([1500.0, 920.0])
            .with_min_inner_size([900.0, 560.0])
            .with_drag_and_drop(true),
        ..Default::default()
    };
    eframe::run_native("Webbouw", options, Box::new(move |cc| Ok(Box::new(app::WebbouwApp::new(cc, opts)))))
}
