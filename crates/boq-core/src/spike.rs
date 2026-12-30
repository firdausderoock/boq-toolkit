//! Template round-trip spike: edit a copy of a ToC workbook with umya, then diff structure.

use crate::xlsx_inspect::{self, FeatureDiff};
use anyhow::{Context, Result, anyhow, bail};
use calamine::{Reader, Xlsx, open_workbook};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;
use umya_spreadsheet::{Workbook, Worksheet, reader, writer};

#[derive(Debug, Serialize)]
pub struct RoundTrip {
    pub toc_sheet: String,
    pub boq_sheet: String,
    pub edited_cells: Vec<String>,
    /// edits found again when re-reading the saved file
    pub edits_readable: usize,
    /// auto-created `<col>` entries removed after editing
    pub phantom_cols: usize,
    pub features: Vec<FeatureDiff>,
}

fn find_sheet(wb: &Workbook, needle: &str) -> Option<usize> {
    wb.sheet_collection_no_check()
        .iter()
        .position(|s| s.name().to_lowercase().contains(needle))
}

fn col_letter(mut n: u32) -> String {
    let mut s = String::new();
    while n > 0 {
        let r = (n - 1) % 26;
        s.insert(0, (b'A' + r as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

fn in_merge(ws: &Worksheet, col: u32, row: u32) -> bool {
    ws.merge_cells().iter().any(|m| {
        let num = |c: Option<u32>| c.unwrap_or(0);
        let (c1, r1) = (
            num(m.coordinate_start_col().map(|c| c.num())),
            num(m.coordinate_start_row().map(|r| r.num())),
        );
        let c2 = m.coordinate_end_col().map_or(c1, |c| c.num());
        let r2 = m.coordinate_end_row().map_or(r1, |r| r.num());
        (c1..=c2).contains(&col) && (r1..=r2).contains(&row)
    })
}

fn is_empty(ws: &Worksheet, col: u32, row: u32) -> bool {
    ws.cell((col, row))
        .is_none_or(|c| c.value().is_empty() && !c.is_formula())
}

/// Write 3 strings into empty, unmerged cells inside the used range (like filling a compliance column).
fn edit_toc(ws: &mut Worksheet) -> Vec<(String, String)> {
    let (max_c, max_r) = ws.highest_column_and_row();
    let mut picked = Vec::new();
    'outer: for row in 1..=max_r {
        for col in 1..=max_c {
            if is_empty(ws, col, row) && !in_merge(ws, col, row) {
                picked.push((col, row));
                if picked.len() == 3 {
                    break 'outer;
                }
            }
        }
    }
    picked
        .into_iter()
        .enumerate()
        .map(|(i, (c, r))| {
            let v = format!("SPIKE-TOC-{i}");
            ws.cell_mut((c, r)).set_value_string(&v);
            (format!("{}{r}", col_letter(c)), v)
        })
        .collect()
}

/// Append 3 BoQ rows (part, qty, desc) under the last used row, in the header's first 3 columns.
fn edit_boq(ws: &mut Worksheet) -> Vec<(String, String)> {
    let (max_c, max_r) = ws.highest_column_and_row();
    let header_row = (1..=max_r.min(80)).find(|&r| {
        (1..=max_c).any(|c| {
            ws.cell((c, r))
                .is_some_and(|x| x.value().trim().eq_ignore_ascii_case("qty"))
        })
    });
    let cols: Vec<u32> = header_row
        .map(|r| {
            (1..=max_c)
                .filter(|&c| !is_empty(ws, c, r))
                .take(3)
                .collect()
        })
        .unwrap_or_else(|| vec![2, 3, 4]);
    let mut out = Vec::new();
    for i in 0..3u32 {
        let row = max_r + 1 + i;
        for (j, &c) in cols.iter().enumerate() {
            let cell = ws.cell_mut((c, row));
            let v = match j {
                1 => {
                    cell.set_value_number(i + 1);
                    (i + 1).to_string()
                }
                0 => format!("SPIKE-PN-{i}"),
                _ => format!("spike description {i}"),
            };
            if j != 1 {
                cell.set_value_string(&v);
            }
            out.push((format!("{}{row}", col_letter(c)), v));
        }
    }
    out
}

/// Copy `src` -> edit with umya -> save `out`, then diff structure of `src` vs `out`.
pub fn roundtrip(src: &Path, out: &Path) -> Result<RoundTrip> {
    let mut wb = reader::xlsx::read(src).map_err(|e| anyhow!("umya read: {e}"))?;
    let toc = find_sheet(&wb, "toc").unwrap_or(0);
    let boq = find_sheet(&wb, "boq").context("no BoQ sheet")?;
    if toc == boq {
        bail!("ToC and BoQ resolve to the same sheet");
    }
    let orig = xlsx_inspect::snapshot(src)?;
    let mut excl = BTreeSet::new();
    let mut edited = Vec::new();
    let mut names = Vec::new();
    let mut phantom_cols = 0;
    for (idx, is_toc) in [(toc, true), (boq, false)] {
        let ws = wb.sheet_mut(idx).map_err(|e| anyhow!("sheet {idx}: {e}"))?;
        let name = ws.name().to_string();
        // columns with a <col> entry in the source file (umya's reader already adds phantoms
        // for hyperlink cells, so the in-memory list is not a reliable baseline)
        let authored: BTreeSet<u32> = orig
            .get("col_widths")
            .and_then(|m| m.get(&name))
            .into_iter()
            .flatten()
            .filter_map(|i| i[1..].split(['|', '-']).next()?.parse().ok())
            .collect();
        let cells = if is_toc { edit_toc(ws) } else { edit_boq(ws) };
        // umya `cell_mut` creates a <col width=8.38 customWidth=1> for every touched column
        // that had none; drop them so untouched column layout stays as authored.
        let cols = ws.column_dimensions_mut();
        let n = cols.len();
        cols.retain(|c| authored.contains(&c.col_num()));
        phantom_cols += n - cols.len();
        for (c, _) in &cells {
            excl.insert((name.clone(), c.clone()));
            let row: String = c.chars().filter(char::is_ascii_digit).collect();
            if !is_toc {
                excl.insert((name.clone(), row));
            }
        }
        edited.extend(cells.into_iter().map(|(c, v)| (name.clone(), c, v)));
        names.push(name);
    }
    writer::xlsx::write(&wb, out).map_err(|e| anyhow!("umya write: {e}"))?;

    // independent read-back with calamine: every edit must come back with its value
    let mut x: Xlsx<_> = open_workbook(out).context("calamine reopen")?;
    let mut edits_readable = 0;
    for (sheet, cell, val) in &edited {
        let range = x.worksheet_range(sheet).context("calamine sheet")?;
        let (c, r) = parse_ref(cell);
        if range
            .get_value((r - 1, c - 1))
            .is_some_and(|d| d.to_string() == *val)
        {
            edits_readable += 1;
        }
    }
    let features = xlsx_inspect::compare(&orig, &xlsx_inspect::snapshot(out)?, &excl);
    Ok(RoundTrip {
        toc_sheet: names[0].clone(),
        boq_sheet: names[1].clone(),
        edited_cells: edited
            .into_iter()
            .map(|(s, c, _)| format!("{s}!{c}"))
            .collect(),
        edits_readable,
        phantom_cols,
        features,
    })
}

fn parse_ref(r: &str) -> (u32, u32) {
    let col = r
        .chars()
        .take_while(char::is_ascii_alphabetic)
        .fold(0, |n, ch| {
            n * 26 + (ch.to_ascii_uppercase() as u32 - 'A' as u32 + 1)
        });
    let row = r
        .trim_start_matches(|c: char| c.is_ascii_alphabetic())
        .parse()
        .unwrap_or(0);
    (col, row)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join("boq-core-tests");
        std::fs::create_dir_all(&d).unwrap();
        d.join(name)
    }

    #[test]
    fn col_letters() {
        assert_eq!(col_letter(1), "A");
        assert_eq!(col_letter(26), "Z");
        assert_eq!(col_letter(28), "AB");
    }

    #[test]
    fn roundtrip_of_own_output_is_lossless_except_edits() {
        let src = scratch("rt-src.xlsx");
        let out = scratch("rt-out.xlsx");
        let mut wb = umya_spreadsheet::new_file();
        wb.sheet_mut(0)
            .unwrap()
            .set_name("ToC")
            .cell_mut("B2")
            .set_value("x");
        let boq = wb.new_sheet("BoQ").unwrap();
        boq.cell_mut("B5").set_value("Product #");
        boq.cell_mut("C5").set_value("Qty");
        boq.add_merge_cells("B2:D2");
        boq.add_defined_name("_xlnm.Print_Area", "BoQ!$B$2:$D$10")
            .unwrap();
        let mut view = umya_spreadsheet::SheetView::default();
        view.set_zoom_scale(85);
        boq.sheet_views_mut().add_sheet_view_list_mut(view);
        writer::xlsx::write(&wb, &src).unwrap();

        let rt = roundtrip(&src, &out).unwrap();
        assert_eq!(rt.edited_cells.len(), 3 + 6);
        assert_eq!(rt.edits_readable, 9);
        let f = |n: &str| rt.features.iter().find(|f| f.feature == n).unwrap();
        assert_eq!(
            f("print_area").orig,
            1,
            "print area not covered by real samples: keep it here"
        );
        assert_eq!(f("merged").orig, 1);
        let failed: Vec<_> = rt.features.iter().filter(|f| !f.pass()).collect();
        assert!(failed.is_empty(), "{failed:#?}");
        std::fs::remove_file(src).unwrap();
        std::fs::remove_file(out).unwrap();
    }
}
