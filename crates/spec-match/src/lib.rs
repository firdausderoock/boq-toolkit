//! Spec Translator core: Bahasa tender spec lines to constraints. Pure functions, no UI, no I/O.

mod num;
pub mod parse;

pub use parse::{Component, Constraint, NOT_PARSED, Op, Parsed, SpecLine, Unit, parse, parse_line};
