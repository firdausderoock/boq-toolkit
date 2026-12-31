//! File readers: sniff format by magic bytes, turn each file into a `detect::Grid`.

use crate::detect::{self, Confidence, Grid, GridRow, Item, TableReport};
use crate::xml::{self, Node};
use anyhow::{Context, Result, anyhow, bail};
use calamine::{Data, Ods, Reader, SheetType, SheetVisible, Xls, Xlsb, Xlsx};
use serde::Serialize;
use std::io::{Cursor, Read};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Xlsx,
    Xlsb,
    Xls,
    Ods,
    Csv,
    Docx,
    Pdf,
}

#[derive(Debug, Default, Serialize)]
pub struct Report {
    pub tables: Vec<TableReport>,
    pub hidden_sheets: Vec<String>,
    /// file-level findings: rejected header rows, sheets without tables, etc.
    pub notes: Vec<String>,
    /// visible sheets (Excel), tables (DOCX), pages (PDF), 1 (CSV)
    pub units: usize,
    pub kept: usize,
    pub dropped: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
}

#[derive(Debug, Serialize)]
pub struct ImportResult {
    pub file: String,
    pub format: Format,
    pub items: Vec<Item>,
    pub report: Report,
}

/// Pure: reads the file, never writes. Safe to call from a worker thread.
pub fn import(path: &Path) -> Result<ImportResult> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    import_bytes(&bytes, &name)
}

pub fn import_bytes(bytes: &[u8], file: &str) -> Result<ImportResult> {
    read(bytes, file).map(|(r, _)| r)
}

/// Import plus the raw grid (folder scan classifies files from the grid text).
pub(crate) fn read(bytes: &[u8], file: &str) -> Result<(ImportResult, Grid)> {
    let format = sniff(bytes)?;
    let mut hidden = Vec::new();
    let grid = match format {
        Format::Xlsx => excel(Xlsx::new(Cursor::new(bytes))?, &mut hidden)?,
        Format::Xlsb => excel(Xlsb::new(Cursor::new(bytes))?, &mut hidden)?,
        Format::Ods => excel(Ods::new(Cursor::new(bytes))?, &mut hidden)?,
        Format::Xls => match Xls::new(Cursor::new(bytes)) {
            Ok(wb) => excel(wb, &mut hidden)?,
            Err(calamine::XlsError::Password) => {
                bail!("password-protected workbook: not supported")
            }
            Err(e) => return Err(e).context("cannot open .xls workbook"),
        },
        Format::Csv => csv(bytes),
        Format::Docx => docx(bytes)?,
        Format::Pdf => pdf(bytes)?,
    };
    let found = detect::detect(&grid, file);
    let mut report = Report {
        hidden_sheets: hidden,
        notes: found.notes,
        units: grid.units,
        ..Report::default()
    };
    if found.tables.is_empty() {
        report.notes.push("no line-item table found (need a header row with at least 2 of part / qty / description)".into());
    }
    for t in &found.tables {
        report.dropped += t.dropped.len();
    }
    for it in &found.items {
        match it.confidence {
            Confidence::High => report.high += 1,
            Confidence::Medium => report.medium += 1,
            Confidence::Low => report.low += 1,
        }
    }
    report.kept = found.items.len();
    report.tables = found.tables;
    let res = ImportResult {
        file: file.into(),
        format,
        items: found.items,
        report,
    };
    Ok((res, grid))
}

fn sniff(b: &[u8]) -> Result<Format> {
    if b.starts_with(b"PK\x03\x04") {
        let zip = zip::ZipArchive::new(Cursor::new(b)).context("corrupt zip container")?;
        let has = |n: &str| zip.index_for_name(n).is_some();
        return if has("word/document.xml") {
            Ok(Format::Docx)
        } else if has("xl/workbook.xml") {
            Ok(Format::Xlsx)
        } else if has("xl/workbook.bin") {
            Ok(Format::Xlsb)
        } else if has("content.xml") {
            Ok(Format::Ods)
        } else {
            bail!("zip file is not xlsx/xlsb/ods/docx")
        };
    }
    if b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
        // encrypted OOXML is a CFB container holding `EncryptedPackage`
        let needle: Vec<u8> = "EncryptedPackage"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect();
        if b.windows(needle.len()).any(|w| w == needle) {
            bail!("password-protected (encrypted) Office file: not supported");
        }
        return Ok(Format::Xls);
    }
    if b[..b.len().min(1024)].windows(5).any(|w| w == b"%PDF-") {
        return Ok(Format::Pdf);
    }
    if std::str::from_utf8(b).is_ok() {
        return Ok(Format::Csv);
    }
    bail!("unsupported file type (expected xlsx, xls, xlsb, ods, csv, docx or pdf)")
}

fn excel<RS, W>(mut wb: W, hidden: &mut Vec<String>) -> Result<Grid>
where
    RS: std::io::Read + std::io::Seek,
    W: Reader<RS>,
    W::Error: std::error::Error + Send + Sync + 'static,
{
    let mut rows = Vec::new();
    let mut units = 0;
    for sheet in wb.sheets_metadata().to_vec() {
        if sheet.visible != SheetVisible::Visible {
            hidden.push(sheet.name);
            continue;
        }
        if sheet.typ != SheetType::WorkSheet {
            continue;
        }
        units += 1;
        let range = wb
            .worksheet_range(&sheet.name)
            .with_context(|| format!("cannot read sheet {}", sheet.name))?;
        let (r0, c0) = range.start().unwrap_or((0, 0));
        for (i, r) in range.rows().enumerate() {
            let mut cells = vec![String::new(); c0 as usize];
            cells.extend(r.iter().map(|d| match d {
                Data::Empty => String::new(),
                d => d.to_string(),
            }));
            rows.push(GridRow {
                sheet: Some(sheet.name.clone()),
                row: r0 + i as u32 + 1,
                cells,
                ..GridRow::default()
            });
        }
    }
    Ok(Grid {
        rows,
        join_pages: false,
        units,
    })
}

/// RFC 4180-ish: quotes, doubled quotes, delimiter auto-picked from `, ; \t`.
fn csv(b: &[u8]) -> Grid {
    let text = String::from_utf8_lossy(b);
    let text = text.trim_start_matches('\u{feff}');
    let first = text.lines().next().unwrap_or("");
    let delim = [',', ';', '\t']
        .into_iter()
        .max_by_key(|d| first.matches(*d).count())
        .unwrap_or(',');
    let (mut rows, mut cells, mut cur, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = text.chars().peekable();
    let push_row = |cells: &mut Vec<String>, rows: &mut Vec<GridRow>| {
        let n = rows.len() as u32 + 1;
        rows.push(GridRow {
            sheet: None,
            row: n,
            cells: std::mem::take(cells),
            ..GridRow::default()
        });
    };
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            '"' => quoted = !quoted,
            c if c == delim && !quoted => cells.push(std::mem::take(&mut cur)),
            '\n' if !quoted => {
                cells.push(std::mem::take(&mut cur).trim_end_matches('\r').to_string());
                push_row(&mut cells, &mut rows);
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() || !cells.is_empty() {
        cells.push(cur);
        push_row(&mut cells, &mut rows);
    }
    Grid {
        rows,
        join_pages: false,
        units: 1,
    }
}

fn docx(b: &[u8]) -> Result<Grid> {
    let mut zip = zip::ZipArchive::new(Cursor::new(b))?;
    let mut src = String::new();
    zip.by_name("word/document.xml")?
        .read_to_string(&mut src)
        .context("word/document.xml unreadable")?;
    let doc = xml::parse(&src);
    let mut tables = Vec::new();
    top_tables(&doc, &mut tables);
    let mut rows: Vec<GridRow> = Vec::new();
    for (ti, tbl) in tables.iter().enumerate() {
        let sheet = Some(format!("table {}", ti + 1));
        let mut trows: Vec<GridRow> = Vec::new();
        for (ri, tr) in tbl.kids("tr").enumerate() {
            let mut cells = Vec::new();
            for tc in tr.kids("tc") {
                let pr = tc.child("tcPr");
                let span = pr
                    .and_then(|p| p.child("gridSpan"))
                    .and_then(|g| g.attr("val"))
                    .and_then(|v| v.parse().ok())
                    .unwrap_or(1usize);
                let vcont = pr
                    .and_then(|p| p.child("vMerge"))
                    .is_some_and(|v| v.attr("val").is_none_or(|x| x == "continue"));
                let text = if vcont { String::new() } else { cell_text(tc) };
                cells.push(text);
                cells.extend(std::iter::repeat_n(String::new(), span.saturating_sub(1)));
            }
            trows.push(GridRow {
                sheet: sheet.clone(),
                row: ri as u32 + 1,
                cells,
                ..GridRow::default()
            });
        }
        // a table that does not open with a header ends the previous one
        if ti > 0 && !trows.first().is_some_and(detect::is_header) {
            rows.extend(std::iter::repeat_n(GridRow::default(), 3));
        }
        rows.extend(trows);
    }
    Ok(Grid {
        rows,
        join_pages: true,
        units: tables.len(),
    })
}

fn top_tables<'a>(n: &'a Node, out: &mut Vec<&'a Node>) {
    for c in &n.children {
        if c.name == "tbl" {
            out.push(c);
        } else {
            top_tables(c, out);
        }
    }
}

fn cell_text(tc: &Node) -> String {
    tc.all("p")
        .iter()
        .map(|p| para_text(p))
        .collect::<Vec<_>>()
        .join(" ")
}

fn para_text(p: &Node) -> String {
    fn runs(n: &Node, s: &mut String) {
        for c in &n.children {
            match c.name.as_str() {
                "t" => s.push_str(&c.text),
                "tab" | "br" => s.push(' '),
                "tbl" => {}
                _ => runs(c, s),
            }
        }
    }
    let mut s = String::new();
    runs(p, &mut s);
    s
}

/// Free text for spec lines: one line per sheet row, PDF line, DOCX paragraph or DOCX table row
/// (cells joined by a space). Blank lines are dropped. Reads only.
pub fn text_lines(path: &Path) -> Result<Vec<String>> {
    let bytes = std::fs::read(path).with_context(|| format!("cannot read {}", path.display()))?;
    let join = |cells: &[String]| {
        let parts: Vec<&str> = cells
            .iter()
            .map(|c| c.trim())
            .filter(|c| !c.is_empty())
            .collect();
        parts.join(" ")
    };
    let mut out = Vec::new();
    if sniff(&bytes)? == Format::Docx {
        let mut src = String::new();
        zip::ZipArchive::new(Cursor::new(&bytes))?
            .by_name("word/document.xml")?
            .read_to_string(&mut src)
            .context("word/document.xml unreadable")?;
        fn walk(n: &Node, out: &mut Vec<Vec<String>>) {
            for c in &n.children {
                match c.name.as_str() {
                    "p" => out.push(vec![para_text(c)]),
                    "tbl" => out.extend(
                        c.kids("tr")
                            .map(|tr| tr.kids("tc").map(cell_text).collect()),
                    ),
                    _ => walk(c, out),
                }
            }
        }
        let mut rows = Vec::new();
        walk(&xml::parse(&src), &mut rows);
        out.extend(rows.iter().map(|r| join(r)));
    } else {
        let (_, grid) = read(&bytes, "")?;
        out.extend(grid.rows.iter().map(|r| join(&r.cells)));
    }
    out.retain(|l| !l.is_empty());
    Ok(out)
}

// ---------- PDF ----------

#[derive(Debug, Clone)]
struct Glyph {
    x: f64,
    y: f64,
    w: f64,
    size: f64,
    ch: String,
}

#[derive(Default)]
struct Collector {
    flip: pdf_extract::Transform,
    pages: Vec<Vec<Glyph>>,
}

impl pdf_extract::OutputDev for Collector {
    fn begin_page(
        &mut self,
        _: u32,
        mb: &pdf_extract::MediaBox,
        _: Option<(f64, f64, f64, f64)>,
    ) -> Result<(), pdf_extract::OutputError> {
        self.flip = pdf_extract::Transform::row_major(1., 0., 0., -1., 0., mb.ury - mb.lly);
        self.pages.push(Vec::new());
        Ok(())
    }
    fn end_page(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn output_character(
        &mut self,
        trm: &pdf_extract::Transform,
        width: f64,
        _: f64,
        font_size: f64,
        ch: &str,
    ) -> Result<(), pdf_extract::OutputError> {
        let pos = trm.post_transform(&self.flip);
        // same as pdf-extract's PlainTextOutput: transform (fs, fs), take sqrt of the area
        let (vx, vy) = (
            font_size * (trm.m11 + trm.m21),
            font_size * (trm.m12 + trm.m22),
        );
        let size = (vx * vy).abs().sqrt();
        if let Some(p) = self.pages.last_mut() {
            p.push(Glyph {
                x: pos.m31,
                y: pos.m32,
                w: width * size,
                size,
                ch: ch.to_string(),
            });
        }
        Ok(())
    }
    fn begin_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn end_word(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
    fn end_line(&mut self) -> Result<(), pdf_extract::OutputError> {
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Run {
    x0: f64,
    x1: f64,
    /// baseline (words only: tells wrapped cell lines apart after lines are merged)
    y: f64,
    text: String,
}

struct Line {
    y: f64,
    size: f64,
    runs: Vec<Run>,
    words: Vec<Run>,
}

/// Glyphs -> lines (by baseline) -> runs (split on gaps wider than 0.8 em) and words.
fn lines(mut g: Vec<Glyph>) -> Vec<Line> {
    g.retain(|c| c.size > 0.0);
    g.sort_by(|a, b| a.y.total_cmp(&b.y));
    let mut rows: Vec<Vec<Glyph>> = Vec::new();
    for c in g {
        match rows.last_mut() {
            Some(r) if (c.y - r[0].y).abs() <= r[0].size * 0.4 => r.push(c),
            _ => rows.push(vec![c]),
        }
    }
    let push = |v: &mut Vec<Run>, c: &Glyph, join: bool, space: bool| match v.last_mut() {
        Some(run) if join => {
            if space {
                run.text.push(' ');
            }
            run.text.push_str(&c.ch);
            run.x1 = c.x + c.w;
        }
        _ => v.push(Run {
            x0: c.x,
            x1: c.x + c.w,
            y: c.y,
            text: c.ch.clone(),
        }),
    };
    rows.into_iter()
        .filter_map(|mut r| {
            r.sort_by(|a, b| a.x.total_cmp(&b.x));
            r.dedup_by(|b, a| a.ch == b.ch && (a.x - b.x).abs() < 0.1); // fake-bold double strikes
            let (y, size) = (r[0].y, r.iter().map(|c| c.size).fold(0.0, f64::max));
            let (mut runs, mut words) = (Vec::new(), Vec::new());
            let mut end = f64::MIN;
            for c in r.iter().filter(|c| !c.ch.trim().is_empty()) {
                let gap = c.x - end;
                let space = gap > size * 0.15;
                push(&mut runs, c, gap <= size * 0.8, space);
                push(&mut words, c, !space, false);
                end = c.x + c.w;
            }
            (!runs.is_empty()).then_some(Line {
                y,
                size,
                runs,
                words,
            })
        })
        .fold(Vec::new(), |mut acc: Vec<Line>, l| {
            // multi-line cells: a line closer than 0.9 em belongs to the same table row when its
            // runs sit in columns the previous line left empty (part/qty centred beside a 2-line
            // desc) or it starts no new item (part number wrapped inside its cell)
            let collide = |p: &Line, l: &Line| {
                p.runs
                    .iter()
                    .any(|a| l.runs.iter().any(|b| a.x0 < b.x1 && b.x0 < a.x1))
            };
            // a new item = a PN under the previous line's PN column; with no PN above, any PN.
            // A PN-shaped word under the description (`H12345 Kit`) stays in the row
            let pns = |l: &Line| -> Vec<(f64, f64)> {
                l.runs
                    .iter()
                    .filter(|r| detect::split_pn(&r.text).is_some())
                    .map(|r| (r.x0, r.x1))
                    .collect()
            };
            let new_item = |p: &Line, l: &Line| {
                let above = pns(p);
                pns(l).iter().any(|&(a0, a1)| {
                    above.is_empty() || above.iter().any(|&(b0, b1)| a0 < b1 && b0 < a1)
                })
            };
            match acc.last_mut() {
                Some(p)
                    if l.y - p.y <= p.size.max(l.size) * 0.9
                        && (!collide(p, &l) || !new_item(p, &l)) =>
                {
                    p.runs.extend(l.runs);
                    p.runs.sort_by(|a, b| a.x0.total_cmp(&b.x0));
                    p.words.extend(l.words);
                    p.y = l.y;
                    p.size = p.size.max(l.size);
                }
                _ => acc.push(l),
            }
            acc
        })
}

fn pdf(b: &[u8]) -> Result<Grid> {
    let doc = pdf_extract::Document::load_mem(b).map_err(|e| match e {
        pdf_extract::Error::InvalidPassword | pdf_extract::Error::Decryption(_) => {
            anyhow!("password-protected PDF: not supported")
        }
        e => anyhow!("cannot parse PDF: {e}"),
    })?;
    if doc.is_encrypted() {
        bail!("password-protected PDF: not supported");
    }
    let mut col = Collector::default();
    // pdf-extract panics on some malformed fonts; turn that into an error, not a crash
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        pdf_extract::output_doc(&doc, &mut col)
    }))
    .map_err(|_| anyhow!("PDF text extraction failed (unsupported font or structure)"))?
    .map_err(|e| anyhow!("PDF text extraction failed: {e}"))?;
    let text_chars: usize = col
        .pages
        .iter()
        .flatten()
        .filter(|g| !g.ch.trim().is_empty())
        .count();
    if text_chars < 20 {
        bail!(
            "scanned PDF (no text layer, {} page(s)): not supported, OCR is out of scope",
            col.pages.len().max(1)
        );
    }
    let pages: Vec<Vec<Line>> = std::mem::take(&mut col.pages)
        .into_iter()
        .map(lines)
        .collect();
    let texts = |l: &Line| l.runs.iter().map(|r| r.text.clone()).collect::<Vec<_>>();
    let is_hdr = |l: &Line| {
        detect::is_header(&GridRow {
            cells: texts(l),
            ..GridRow::default()
        })
    };
    // (page, line) of every header, in reading order
    let hdrs: Vec<(usize, usize)> = pages
        .iter()
        .enumerate()
        .flat_map(|(p, ls)| {
            ls.iter()
                .enumerate()
                .filter(|(_, l)| is_hdr(l))
                .map(move |(i, _)| (p, i))
        })
        .collect();
    let first_hdr: Vec<Option<usize>> = pages.iter().map(|ls| ls.iter().position(is_hdr)).collect();
    // header-less page: the leading lines set bigger than the page's median font are a
    // letterhead too.
    // ponytail: size only, bold is not read (no font names here); a same-size letterhead is
    // caught in detect::table (no group label at the top of a header-less page).
    let top_big: Vec<usize> = pages
        .iter()
        .map(|ls| {
            let mut s: Vec<f64> = ls.iter().map(|l| l.size).collect();
            s.sort_by(f64::total_cmp);
            let median = s.get(s.len() / 2).copied().unwrap_or(0.0);
            ls.iter().take_while(|l| l.size > median * 1.15).count()
        })
        .collect();
    let noise = |p: usize, i: usize| i < first_hdr[p].unwrap_or(top_big[p]);
    let units = pages.len();
    let mut rows = Vec::new();
    // (header column count, column bands) of the current table
    let mut cols: Option<(usize, Vec<Band>)> = None;
    let mut next_hdr = 0;
    for (pi, page) in pages.iter().enumerate() {
        let mut prev: Option<(f64, f64)> = None;
        for (li, line) in page.iter().enumerate() {
            // wrapped text sits closer than a normal row pitch under the line above
            let cont = prev.is_some_and(|(y, s)| line.y - y <= s.max(line.size) * 1.3)
                && line.runs.len() == 1;
            prev = Some((line.y, line.size));
            let cells = if hdrs.get(next_hdr) == Some(&(pi, li)) {
                next_hdr += 1;
                // body = lines until the next header (across pages), minus page letterheads
                let until = hdrs.get(next_hdr).copied().unwrap_or((pages.len(), 0));
                let body = pages
                    .iter()
                    .enumerate()
                    .flat_map(|(p, ls)| ls.iter().enumerate().map(move |(i, l)| (p, i, l)));
                let body: Vec<&Line> = body
                    .filter(|&(p, i, _)| (p, i) > (pi, li) && (p, i) < until && !noise(p, i))
                    .map(|(_, _, l)| l)
                    .collect();
                cols = Some((line.runs.len(), bands(&line.runs, &body)));
                texts(line)
            } else if let Some((n, b)) = &cols {
                place(*n, b, &line.words)
            } else {
                texts(line)
            };
            rows.push(GridRow {
                sheet: None,
                page: Some(pi as u32 + 1),
                row: li as u32 + 1,
                cells,
                cont,
                noise: noise(pi, li),
            });
        }
    }
    Ok(Grid {
        rows,
        join_pages: true,
        units,
    })
}

/// Column bands from the item lines (lines holding a part number and 2+ runs): union of their
/// word x-ranges, merged across gaps up to 0.8 em (= runs) unless a header column starts in the
/// gap (a wide wrapped Part# can end closer than 0.8 em to the next column).
/// Each band maps to the header it overlaps most, else the nearest header.
/// Needed because header text is often centred over a wider column than it covers.
/// (x0, x1, header column index)
type Band = (f64, f64, usize);

fn bands(header: &[Run], body: &[&Line]) -> Vec<Band> {
    let mut iv: Vec<(f64, f64, f64)> = body
        .iter()
        .filter(|l| {
            l.runs.len() >= 2 && l.words.iter().any(|w| detect::split_pn(&w.text).is_some())
        })
        .flat_map(|l| l.words.iter().map(|w| (w.x0, w.x1, l.size * 0.8)))
        .collect();
    if iv.is_empty() {
        iv = header.iter().map(|r| (r.x0, r.x1, 0.0)).collect();
    }
    iv.sort_by(|a, b| a.0.total_cmp(&b.0));
    let col_start = |a: f64, b: f64| header.iter().any(|h| h.x0 >= a - 1.0 && h.x0 <= b + 1.0);
    let mut merged: Vec<(f64, f64)> = Vec::new();
    for (a, b, gap) in iv {
        match merged.last_mut() {
            Some(m) if a <= m.1 || (a <= m.1 + gap && !col_start(m.1, a)) => m.1 = m.1.max(b),
            _ => merged.push((a, b)),
        }
    }
    let dist = |(a, b): (f64, f64), h: &Run| (h.x0 - b).max(a - h.x1).max(0.0);
    let overlap = |(a, b): (f64, f64), h: &Run| (b.min(h.x1) - a.max(h.x0)).max(0.0);
    merged
        .into_iter()
        .map(|band| {
            let best = (0..header.len()).max_by(|&i, &j| {
                overlap(band, &header[i])
                    .total_cmp(&overlap(band, &header[j]))
                    .then(dist(band, &header[j]).total_cmp(&dist(band, &header[i])))
            });
            (band.0, band.1, best.unwrap_or(0))
        })
        .collect()
}

/// Word level, because part / option / description are often closer than one em apart.
/// Words on a lower baseline of the same table row are joined with `\n`, so the detector can
/// tell a Part# wrapped inside its cell from a space-separated option.
fn place(n: usize, bands: &[Band], words: &[Run]) -> Vec<String> {
    let mut cells = vec![String::new(); n];
    let mut last_y = vec![f64::NAN; n];
    for w in words {
        let mid = (w.x0 + w.x1) / 2.0;
        let gap = |b: &Band| (b.0 - mid).max(mid - b.1).max(0.0);
        let Some(&(_, _, i)) = bands.iter().min_by(|a, b| gap(a).total_cmp(&gap(b))) else {
            continue;
        };
        let c = &mut cells[i];
        if !c.is_empty() && !(c.ends_with('-') && !c.ends_with(" -") && !c.ends_with("\n-")) {
            c.push(if (w.y - last_y[i]).abs() > 2.0 {
                '\n'
            } else {
                ' '
            });
        }
        c.push_str(&w.text);
        last_y[i] = w.y;
    }
    cells
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sniffs_by_magic_not_extension() {
        assert_eq!(sniff(b"%PDF-1.7\n").ok(), Some(Format::Pdf));
        assert_eq!(sniff(b"PN,Qty\nX,1\n").ok(), Some(Format::Csv));
        assert!(sniff(&[0xff, 0xfe, 0x00, 0x81]).is_err());
    }

    #[test]
    fn csv_quotes_and_delimiters() {
        let g = csv(b"\xef\xbb\xbfPN;Qty;Desc\r\n\"P1-B21\";2;\"a; \"\"b\"\"\"\n");
        assert_eq!(g.rows[1].cells, ["P1-B21", "2", "a; \"b\""]);
    }

    #[test]
    fn text_lines_from_docx_csv_and_pdf() {
        let fx = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
        let docx = text_lines(&fx.join("quote.docx")).unwrap();
        assert!(
            docx.len() > 3
                && docx
                    .iter()
                    .all(|l| !l.trim().is_empty() && !l.contains('\t'))
        );
        let csv = text_lines(&fx.join("items.csv")).unwrap();
        assert!(!csv.is_empty());
        assert!(text_lines(&fx.join("quote_multipage.pdf")).unwrap().len() > 3);
        assert!(text_lines(&fx.join("scanned.pdf")).is_err());
    }
}
