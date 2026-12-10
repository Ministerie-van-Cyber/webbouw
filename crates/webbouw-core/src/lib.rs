//! Webbouw core: everything that does not need a GUI.
//!
//! * [`dom`]: arena based document tree with stable node ids
//! * [`html`]: forgiving HTML parser and pretty printer
//! * [`css`]: stylesheet model, selector matching, media queries
//! * [`style`]: the cascade, computing a style per element
//! * [`page`]: a page being edited, with undo/redo and stylesheet sources
//! * [`library`]: insertable building blocks and page templates
//! * [`frameworks`], [`tailwind`]: Bootstrap and Tailwind support

#[macro_use]
mod snippets;

pub mod check;
pub mod components;
pub mod css;
pub mod export;
pub mod dom;
pub mod frameworks;
pub mod html;
pub mod library;
pub mod presets;
pub mod screen_fx;
pub mod page;
pub mod style;
pub mod tailwind;
pub mod tailwind_colors;
pub mod text_fx;

pub use dom::{Document, NodeId, NodeKind};
pub use page::{InsertPosition, Page, SheetSource};
