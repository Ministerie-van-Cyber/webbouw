//! WebCraft – a visual HTML & CSS page editor written in Rust.
//!
//! Usage: `webcraft [page.html | site-folder]`

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod highlight;
mod images;
mod layout;
mod paint;
mod preview;
mod ui_canvas;
mod ui_code;
mod ui_css;
mod ui_element;
mod ui_side;
mod ui_style;
mod ui_tree;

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

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("WebCraft")
            .with_app_id("webcraft")
            .with_inner_size([1500.0, 920.0])
            .with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native("WebCraft", options, Box::new(move |cc| Ok(Box::new(app::WebCraftApp::new(cc, args)))))
}
