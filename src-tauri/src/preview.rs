//! Read-only preview grids built from the same bytes export would write (nothing touches disk).
use crate::deal::Work;
use anyhow::{Context, Result};
use boq_core::detect::col_name;
use boq_core::toc::{self, Mapping};
use calamine::{Reader, Xlsx};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::Cursor;
use std::path::Path;

const MAX_ROWS: u32 = 400;

#[derive(Serialize)]
pub struct Sheet {
    tab: String,
    cols: Vec<String>,
    rows: Vec<Row>,
    truncated: bool,
}

#[derive(Serialize)]
struct Row {
    n: u32,
    cells: Vec<Cell>,
}

#[derive(Serialize, Default)]
struct Cell {
    v: String,
    /// `h` header, `w` filled from BoQ, `rv` status, `e` empty template cell
    cls: &'static str,
    colspan: u32,
    rowspan: u32,
    /// image slot label
    shot: Option<&'static str>,
}

fn col(letter: &str) -> u32 {
    letter.bytes().fold(0, |n, b| {
        n * 26 + u32::from(b.to_ascii_uppercase() - b'A' + 1)
    }) - 1
}

/// `kind(row, col)` returns the cell class and an optional slot label (0-based coordinates).
fn grid(
    bytes: &[u8],
    sheet: &str,
    tab: &str,
    rows: (u32, u32),
    cols: (u32, u32),
    kind: impl Fn(u32, u32, bool) -> (&'static str, Option<&'static str>),
) -> Result<Sheet> {
    let mut book = Xlsx::new(Cursor::new(bytes)).context("preview: cannot reopen workbook")?;
    let range = book.worksheet_range(sheet)?;
    let merges = book.merge_cells_by_sheet_name(sheet)?;
    let last = rows.1.min(rows.0 + MAX_ROWS - 1);
    let mut starts = HashMap::new();
    let mut covered = HashSet::new();
    for m in merges.iter().filter(|m| {
        m.start.0 <= last && m.end.0 >= rows.0 && m.start.1 <= cols.1 && m.end.1 >= cols.0
    }) {
        let (r0, c0) = (m.start.0.max(rows.0), m.start.1.max(cols.0));
        let (r1, c1) = (m.end.0.min(last), m.end.1.min(cols.1));
        starts.insert((r0, c0), (c1 + 1 - c0, r1 + 1 - r0));
        for r in r0..=r1 {
            for c in c0..=c1 {
                if (r, c) != (r0, c0) {
                    covered.insert((r, c));
                }
            }
        }
    }
    let rows_out = (rows.0..=last)
        .map(|r| Row {
            n: r + 1,
            cells: (cols.0..=cols.1)
                .filter(|&c| !covered.contains(&(r, c)))
                .map(|c| {
                    let v = range
                        .get_value((r, c))
                        .map(ToString::to_string)
                        .unwrap_or_default();
                    let (cls, shot) = kind(r, c, v.trim().is_empty());
                    let (colspan, rowspan) = starts.get(&(r, c)).copied().unwrap_or((1, 1));
                    Cell {
                        v,
                        cls,
                        colspan,
                        rowspan,
                        shot,
                    }
                })
                .collect(),
        })
        .collect();
    Ok(Sheet {
        tab: tab.into(),
        cols: (cols.0..=cols.1).map(|c| col_name(c as usize)).collect(),
        rows: rows_out,
        truncated: last < rows.1,
    })
}

pub fn render(work: &Work, template: Option<&Path>, mapping: &Mapping) -> Result<Vec<Sheet>> {
    let mut out = Vec::new();
    if let (Some(path), Some(t)) = (template, &work.template) {
        let (bytes, _) = toc::fill(path, &work.items, mapping)?;
        let c = &t.cols;
        let (offer, status, offer_no) = (col(&c.offer), col(&c.status), col(&c.offer_no));
        let jumlah = c.jumlah.as_deref().map(col);
        let lo = col(&c.req_no).min(offer_no);
        let hi = [status, offer, jumlah.unwrap_or(0)]
            .into_iter()
            .max()
            .unwrap_or(status);
        let head = t.header_row - 1;
        let last = t
            .requirements
            .iter()
            .map(|r| r.row - 1)
            .max()
            .unwrap_or(head + 1);
        let req: HashMap<u32, _> = mapping
            .requirements
            .iter()
            .map(|m| (m.row - 1, m))
            .collect();
        let toc_sheet = grid(
            &bytes,
            &t.toc_sheet,
            "ToC",
            (head, last),
            (lo, hi),
            |r, col, empty| {
                if r == head + 1 && (col == offer || Some(col) == jumlah) {
                    return ("w", None);
                }
                if r <= head + 1 {
                    return (if empty { "e" } else { "h" }, None);
                }
                let Some(m) = req.get(&r) else {
                    return (if empty { "e" } else { "" }, None);
                };
                match col {
                    c if c == status => ("rv", None),
                    c if c == offer => {
                        let shot = if !m.boq_items.is_empty() {
                            Some("BoQ row image")
                        } else if m.has_source() {
                            Some("screenshot needed: paste in Excel")
                        } else {
                            None
                        };
                        ("w", shot)
                    }
                    c if c == offer_no => ("w", None),
                    _ => (if empty { "e" } else { "" }, None),
                }
            },
        )?;
        out.push(toc_sheet);
        let cols: Vec<u32> = t.boq_cols.iter().map(|b| col(&b.col)).collect();
        let (lo, hi) = (
            cols.iter().min().copied().unwrap_or(1),
            cols.iter().max().copied().unwrap_or(1),
        );
        let h = t.boq_header_row - 1;
        let n = work.items.len() as u32;
        out.push(grid(
            &bytes,
            &t.boq_sheet,
            &t.boq_sheet,
            (h, h + n),
            (lo, hi),
            |r, c, _| match (r == h, cols.contains(&c)) {
                (true, _) => ("h", None),
                (false, true) => ("w", None),
                _ => ("", None),
            },
        )?);
    }
    if work.clean {
        let bytes = boq_core::clean::clean_bytes(&work.items)?;
        let n = work.items.len() as u32;
        out.push(grid(
            &bytes,
            "BoQ",
            "Clean BoQ",
            (4, 4 + n),
            (1, 3),
            |r, _, _| (if r == 4 { "h" } else { "w" }, None),
        )?);
    }
    Ok(out)
}
