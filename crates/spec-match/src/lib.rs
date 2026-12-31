//! Spec Translator core: Bahasa tender spec lines to constraints, and a QuickSpecs PDF index. No UI.

pub mod index;
mod num;
pub mod parse;
mod pdf_text;
mod rows;

pub use index::{Attr, FileInfo, IndexReport, Library, PageRef, Row, index_library};
pub use parse::{Component, Constraint, NOT_PARSED, Op, Parsed, SpecLine, Unit, parse, parse_line};
