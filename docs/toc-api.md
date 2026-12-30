# ToC export contract

Local Rust library and CLI only. No HTTP server, credentials, or database.

- `boq_core::toc::fill(template: &Path, items: &[Item], mapping: &Mapping)` returns XLSX bytes and `TocReport`.
- `boq_core::toc::export_toc(template: &Path, items: &[Item], mapping: &Mapping, out: Option<&Path>)` returns output path and `TocReport`. Default `<template stem>_filled_vN.xlsx`. Writes mapping to `<output stem>.map.json`. Neither file is overwritten.
- `boq toc --template <xlsx> --boq <file> --map <json> [--out <xlsx>]` imports BoQ, fills and exports.
- Export refuses Low-confidence items, invalid mapping references, and missing/zero node count when template needs it. Missing requirement mappings are Unverified. Source text, including URLs, is written as text, not formulas.
- `TocReport`: `requirements`, `comply`, `unverified`, `screenshots_needed` (row, no, komponen), `images` (generated BoQ-row PNGs, one per source cell with BoQ items), `boq_rows`, `per_unit_flags` (BoQ no, qty, nodes), `header_skipped` (row-under-header cells not written because a header merge covers them, e.g. `"I5 (Jumlah) not written: part of merged header I4:I5"`), `rows_raised` (ToC row numbers whose `ht` was raised so the evidence picture reaches 8 px glyphs at 100% zoom), `image_too_small` (ToC rows whose picture stays under 7 px even at Excel's 409 pt row cap; tell the user to split the BoQ items), `rows_grown` (new BoQ row numbers), `structure` (pass, unexpected diffs).
- All template pictures on the ToC sheet are removed; comments and VML are kept byte-for-byte. Rows in `screenshots_needed` have no picture: the owner pastes vendor screenshots in Excel.
