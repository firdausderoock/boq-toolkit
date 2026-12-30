//! Side-by-side ToC templates and evidence mapping.

mod book;
mod export;
mod fill;
mod font;
mod images;
mod map;
mod parse;
mod place;
pub mod png;
mod sheet;
pub(crate) mod write;

pub use export::export_toc;
pub use fill::{PerUnitFlag, Shot, Structure, TocReport, fill};
pub use map::{MapRequirement, Mapping, Status, suggest};

pub use parse::{BoqColumn, BoqRole, Columns, Requirement, Template, parse_template};
