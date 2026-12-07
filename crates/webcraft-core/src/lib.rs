//! WebCraft core: everything that does not need a GUI.
//!
//! * [`dom`]: arena based document tree with stable node ids
//! * [`html`]: forgiving HTML parser and pretty printer
//! * [`css`]: stylesheet model, selector matching, media queries
//! * [`style`]: the cascade, computing a style per element
//! * [`page`]: a page being edited, with undo/redo and stylesheet sources
//! * [`library`]: insertable building blocks and page templates

pub mod css;
pub mod dom;
pub mod html;
pub mod library;
pub mod page;
pub mod style;

pub use dom::{Document, NodeId, NodeKind};
pub use page::{InsertPosition, Page, SheetSource};
