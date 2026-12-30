use crate::detect::{col_name, norm};
use crate::xlsx_inspect::sheet_image_count;
use anyhow::{Context, Result};
use calamine::{Data, Range, Reader, SheetType, Xlsx, open_workbook};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize)]
pub struct Template {
    pub toc_sheet: String,
    pub boq_sheet: String,
    /// 1-based row containing the side-by-side titles.
    pub header_row: u32,
    #[serde(skip)]
    pub boq_header_row: u32,
    pub cols: Columns,
    /// Column span, e.g. `G:H`. None for an unmerged offer.
    pub offer_merge: Option<String>,
    pub requirements: Vec<Requirement>,
    pub boq_cols: Vec<BoqColumn>,
    pub images: usize,
}

#[derive(Debug, Serialize)]
pub struct Columns {
    pub req_no: String,
    pub komponen: String,
    pub spec: Option<String>,
    pub offer_no: String,
    pub offer: String,
    pub jumlah: Option<String>,
    pub status: String,
}

#[derive(Debug, Serialize)]
pub struct Requirement {
    pub row: u32,
    pub no: String,
    pub komponen: String,
    pub spec: String,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct BoqColumn {
    pub col: String,
    pub role: BoqRole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum BoqRole {
    No,
    Qty,
    PerUnit,
    Part,
    Desc,
}

pub fn parse_template(path: &Path) -> Result<Template> {
    let mut book: Xlsx<_> =
        open_workbook(path).context("not a side-by-side ToC: cannot open XLSX")?;
    let mut toc = None;
    let mut boq = None;
    for sheet in book.sheets_metadata().to_vec() {
        if sheet.typ != SheetType::WorkSheet {
            continue;
        }
        let grid = book.worksheet_range(&sheet.name)?;
        if toc.is_none()
            && let Some(t) = toc_header(&grid)
        {
            toc = Some((sheet.name, grid, t));
        } else if let Some((row, cols)) = boq_header(&grid)
            && (boq.is_none() || sheet.name.eq_ignore_ascii_case("boq"))
        {
            boq = Some((sheet.name, row, cols));
        }
    }
    let (toc_sheet, grid, h) =
        toc.context("not a side-by-side ToC: missing requirement and offer headers")?;
    let (boq_sheet, boq_header_row, boq_cols) =
        boq.context("not a side-by-side ToC: missing BoQ sheet columns")?;
    let offer_merge = book
        .merge_cells_by_sheet_name(&toc_sheet)?
        .into_iter()
        .find(|m| {
            m.start == (h.row, h.offer as u32 + grid.start().unwrap_or_default().1)
                && m.end.1 > m.start.1
        })
        .map(|m| {
            format!(
                "{}:{}",
                col_name(m.start.1 as usize),
                col_name(m.end.1 as usize)
            )
        });
    let (_, c0) = grid.start().unwrap_or_default();
    let letter = |col| col_name(c0 as usize + col);
    let offset = grid.start().unwrap_or_default().0;
    let requirements = grid
        .rows()
        .enumerate()
        .skip((h.data_row - offset) as usize)
        .filter_map(|(i, row)| {
            let no = text(&row[h.req_no]);
            let komponen = text(&row[h.komponen]);
            (!no.is_empty() && !is_no(&norm(&no)) && !komponen.is_empty()).then(|| Requirement {
                row: offset + i as u32 + 1,
                no,
                komponen,
                spec: h.spec.map(|c| text(&row[c])).unwrap_or_default(),
            })
        })
        .collect();
    let images = sheet_image_count(path, &toc_sheet)?;
    Ok(Template {
        toc_sheet,
        boq_sheet,
        header_row: h.row + 1,
        boq_header_row,
        cols: Columns {
            req_no: letter(h.req_no),
            komponen: letter(h.komponen),
            spec: h.spec.map(letter),
            offer_no: letter(h.offer_no),
            offer: letter(h.offer),
            jumlah: h.jumlah.map(letter),
            status: letter(h.status),
        },
        offer_merge,
        requirements,
        boq_cols,
        images,
    })
}

struct Header {
    row: u32,
    data_row: u32,
    req_no: usize,
    komponen: usize,
    spec: Option<usize>,
    offer_no: usize,
    offer: usize,
    jumlah: Option<usize>,
    status: usize,
}

fn text(cell: &Data) -> String {
    cell.to_string().trim().to_owned()
}

fn is_no(s: &str) -> bool {
    matches!(s, "no" | "no." | "nomor")
}

fn headers(cells: &[Data]) -> Vec<String> {
    cells.iter().map(|c| norm(&text(c))).collect()
}

fn toc_header(grid: &Range<Data>) -> Option<Header> {
    let (r0, _) = grid.start()?;
    let mut rows = grid.rows().enumerate().peekable();
    while let Some((i, row)) = rows.next() {
        let cells = headers(row);
        let Some(req) = cells
            .iter()
            .position(|s| s == "spesifikasi yang dibutuhkan")
        else {
            continue;
        };
        let Some(offer) = cells.iter().position(|s| {
            matches!(
                s.as_str(),
                "spesifikasi yang diberikan" | "spesifikasi yang ditawarkan"
            )
        }) else {
            continue;
        };
        let Some(req_no) = (0..req).rev().find(|&c| is_no(&cells[c])) else {
            continue;
        };
        let Some(offer_no) = (req + 1..offer).rev().find(|&c| is_no(&cells[c])) else {
            continue;
        };
        let Some(status) = (offer + 1..cells.len())
            .find(|&c| matches!(cells[c].as_str(), "keterangan" | "status"))
        else {
            continue;
        };
        let sub = rows.peek().map(|(_, row)| headers(row)).unwrap_or_default();
        let spec_label = |s: &str| matches!(s, "spesifikasi minimum" | "spesifikasi minimun");
        let has_sub = sub.get(req).is_some_and(|s| s == "komponen")
            || sub
                .get(req + 1..offer_no)
                .is_some_and(|s| s.iter().any(|s| spec_label(s)));
        let spec =
            (req + 1..offer_no).find(|&c| spec_label(&cells[c]) || has_sub && spec_label(&sub[c]));
        let jumlah =
            (offer + 1..cells.len()).find(|&c| matches!(cells[c].as_str(), "jumlah" | "jumblah"));
        let row = r0 + i as u32;
        return Some(Header {
            row,
            data_row: row + 1 + u32::from(has_sub),
            req_no,
            komponen: req,
            spec,
            offer_no,
            offer,
            jumlah,
            status,
        });
    }
    None
}

fn boq_header(grid: &Range<Data>) -> Option<(u32, Vec<BoqColumn>)> {
    let (r0, c0) = grid.start()?;
    grid.rows().enumerate().find_map(|(i, row)| {
        use BoqRole::*;
        let cols: Vec<_> = headers(row)
            .iter()
            .enumerate()
            .filter_map(|(c, label)| {
                let role = match label.as_str() {
                    s if is_no(s) => No,
                    "qty" | "jumlah" | "quantity" => Qty,
                    "qty per-unit" | "qty per unit" | "qty/server" => PerUnit,
                    "product #" | "product number" | "part #" | "part number" => Part,
                    "product description" | "description" => Desc,
                    _ => return None,
                };
                Some(BoqColumn {
                    col: col_name(c0 as usize + c),
                    role,
                })
            })
            .collect();
        ([No, Qty, Part, Desc]
            .iter()
            .all(|r| cols.iter().any(|c| c.role == *r)))
        .then_some((r0 + i as u32 + 1, cols))
    })
}
