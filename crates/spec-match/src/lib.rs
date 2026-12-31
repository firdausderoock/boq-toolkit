//! Spec Translator core: Bahasa tender spec lines to constraints, a QuickSpecs PDF index, a cited matcher
//! and TSV/XLSX export. No UI.

pub mod export;
pub mod index;
pub mod matcher;
mod num;
pub mod parse;
mod pdf_text;
mod rows;

pub use export::{to_tsv, to_xlsx};
pub use index::{
    Attr, FileInfo, IndexReport, Library, PageRef, Row, index_library, index_library_with,
};
pub use matcher::{Candidate, Citation, MatchResult, Matches, Verdict, match_lines};
pub use parse::{
    AMBIGUOUS, Component, Constraint, NOT_PARSED, Op, Parsed, SpecLine, Unit, parse, parse_line,
};
