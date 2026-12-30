//! BoQ Toolkit core: pure functions, no UI.

pub mod clean;
pub mod detect;
pub mod import;
pub mod scan;
pub mod spike;
pub mod toc;
pub mod xlsx_inspect;
pub mod xml;

pub use clean::export_clean;
pub use import::{ImportResult, import};
pub use scan::{FileKind, FoundFile, scan_folder};
