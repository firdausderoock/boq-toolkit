//! Format-neutral line-item detector: grid of cell strings in, items + report out.
//! Readers (Excel/CSV/DOCX/PDF) only build `Grid`s; every detection rule lives here.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Source {
    pub file: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub sheet: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub page: Option<u32>,
    pub row: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub part_no: String,
    /// 0 only on Low rows (qty missing/invalid)
    pub qty: u32,
    pub description: String,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub group_label: Option<String>,
    pub source: Source,
    pub confidence: Confidence,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Dropped {
    pub at: String,
    pub reason: String,
    /// part-column text (or first non-empty cell) so the user can check
    pub text: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct TableReport {
    pub location: String,
    pub part_col: String,
    pub qty_col: String,
    pub desc_col: String,
    pub items: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub blank_rows: usize,
    pub labels: Vec<String>,
    pub dropped: Vec<Dropped>,
}

#[derive(Debug, Clone, Default)]
pub struct GridRow {
    pub sheet: Option<String>,
    pub page: Option<u32>,
    /// 1-based: Excel row, DOCX table row, PDF line on page
    pub row: u32,
    pub cells: Vec<String>,
    /// PDF: single text run sitting right under the previous line, inside a description column
    pub cont: bool,
    /// PDF: letterhead line above a page's repeated header; dropped as "page header"
    pub noise: bool,
}

impl GridRow {
    fn at(&self) -> String {
        match (&self.sheet, self.page) {
            (Some(s), _) => format!("{s} row {}", self.row),
            (None, Some(p)) => format!("page {p} line {}", self.row),
            _ => format!("row {}", self.row),
        }
    }
    fn cell(&self, c: usize) -> &str {
        self.cells.get(c).map_or("", String::as_str)
    }
}

pub struct Grid {
    pub rows: Vec<GridRow>,
    /// PDF/DOCX: an identical header row continues the table (dropped as repeated header)
    pub join_pages: bool,
    /// visible sheets (Excel), tables (DOCX), pages (PDF), 1 (CSV)
    pub units: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Part,
    Qty,
    Desc,
    Unit,
    Total,
}

/// NBSP to space, collapse whitespace (incl. newlines), keep case
pub fn clean(s: &str) -> String {
    s.replace('\u{a0}', " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// clean + lowercase + strip trailing `:`
pub fn norm(s: &str) -> String {
    clean(s).trim_end_matches(':').trim().to_lowercase()
}

/// Part cells: `clean`, drop zero-width chars, map Unicode hyphens/minus to `-`,
/// and close `Q2A04 -B21` / `Q2A04 - B21` when the joined token is a valid part.
pub fn clean_part(s: &str) -> String {
    let s: String = s
        .chars()
        .filter(|c| !matches!(c, '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}'))
        .map(|c| match c {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            c => c,
        })
        .collect();
    let s = clean(&s);
    if let Some((l, r)) = s.split_once('-')
        && (l.ends_with(' ') || r.starts_with(' '))
    {
        let (l, r) = (l.trim_end(), r.trim_start());
        let head = l.rsplit(' ').next().unwrap_or("");
        let tail = r.split(' ').next().unwrap_or("");
        if base_ok(&format!("{head}-{tail}").to_uppercase()) {
            return format!("{l}-{r}");
        }
    }
    s
}

/// Tender BoQ `Vol` / `Volume` = qty, but only as the exact header: `Vol (TB)`,
/// `Volume Size`, `Raw Vol` are capacity. Loses to an explicit qty header in the same row.
fn weak_qty(s: &str) -> bool {
    matches!(s, "vol" | "vol." | "volume")
}

/// Header cell -> field. Spec §2 synonyms; `ignore` words return None.
pub fn classify(raw: &str) -> Option<Field> {
    let s = norm(raw);
    if s.is_empty() || s.len() > 30 || split_pn(raw).is_some() {
        return None;
    }
    const IGNORE: &[&str] = &[
        "product line",
        "serial number",
        "serial",
        "deal number",
        "item",
        "no",
        "no.",
        "um",
        "satuan",
        "unit",
        "disc",
        "discount",
    ];
    if IGNORE.contains(&s.as_str()) {
        return None;
    }
    let has = |w: &str| s.contains(w);
    let word = |w: &str| s.split(|c: char| !c.is_alphanumeric()).any(|t| t == w);
    if has("desc") || has("uraian") || has("nama barang") {
        Some(Field::Desc)
    } else if word("qty")
        || has("quantity")
        || word("jml")
        || s == "jumlah"
        || weak_qty(&s)
        || has("q'ty")
        || has("q\u{2019}ty")
    {
        Some(Field::Qty) // `jumlah` may be money: column values decide
    } else if has("total") || has("amount") || has("jumlah") {
        Some(Field::Total)
    } else if has("price") || has("harga") {
        Some(Field::Unit)
    } else if has("part")
        || has("product")
        || word("pn")
        || s == "p/n"
        || has("material")
        || word("iconid")
        || word("sku")
        || has("kode")
    {
        Some(Field::Part)
    } else {
        None
    }
}

fn alnum(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

fn base_ok(s: &str) -> bool {
    match s.split_once('-') {
        Some((l, r)) => (5..=7).contains(&l.len()) && alnum(l) && r.len() == 3 && alnum(r),
        None => {
            (5..=10).contains(&s.len())
                && alnum(s)
                && s.bytes().any(|b| b.is_ascii_digit())
                && s.bytes().any(|b| b.is_ascii_alphabetic())
        }
    }
}

/// `P12345-B21`, `P12345-B21 0D1`, `P12345-B21#0D1`, `P12345-B210D1` -> (base, option)
pub fn split_pn(raw: &str) -> Option<(String, Option<String>)> {
    let s = clean_part(raw).to_uppercase();
    let toks: Vec<&str> = s
        .split(|c: char| c == '#' || c.is_whitespace())
        .filter(|t| !t.is_empty() && *t != "-") // `-` = empty neighbour cell in PDFs
        .collect();
    match toks.as_slice() {
        [b] if base_ok(b) => Some((b.to_string(), None)),
        [b] => {
            // option glued to dash form: P12345-B210D1
            let (l, r) = b.split_once('-')?;
            if r.len() != 6 || !alnum(r) {
                return None;
            }
            let base = &b[..l.len() + 4];
            base_ok(base).then(|| (base.to_string(), Some(r[3..].to_string())))
        }
        // separate option token: exactly 3 chars (spec §5, owner); 1-2 char tails are not options
        [b, o] if base_ok(b) && o.len() == 3 && alnum(o) => {
            Some((b.to_string(), Some(o.to_string())))
        }
        _ => None,
    }
}

fn option_only(raw: &str) -> bool {
    let s = clean(raw).to_uppercase();
    let s = s.trim_start_matches('#').trim();
    s.len() == 3 && alnum(s) && s.bytes().any(|b| b.is_ascii_digit())
}

/// qty -> (n, parsed_from_text). Err = Low reason.
/// Separators in qty text are never parsed silently: `1.000` / `1,000` / `2,0`
/// could be 1 or 1000 (en vs id-ID) = Low; `2.0` / `2.00` has one reading = Medium.
/// Excel numeric cells reach here as `2` (f64 Display), so they stay High.
pub fn parse_qty(raw: &str) -> Result<(u32, bool), &'static str> {
    let t = norm(raw);
    if t.is_empty() {
        return Err("qty missing");
    }
    let thousands = t
        .split(['.', ','])
        .skip(1)
        .any(|g| g.bytes().take_while(u8::is_ascii_digit).count() == 3);
    if t.starts_with(|c: char| c.is_ascii_digit()) && (t.contains(',') || thousands) {
        return Err("qty ambiguous");
    }
    if let Ok(f) = t.parse::<f64>() {
        return if f.fract() != 0.0 {
            Err("qty not an integer")
        } else if f <= 0.0 {
            Err("qty zero or negative")
        } else if f > 1e7 {
            Err("qty implausibly large")
        } else {
            Ok((f as u32, t.contains('.')))
        };
    }
    const UNITS: &[&str] = &[
        "ea", "each", "unit", "units", "unit(s)", "pc", "pcs", "set", "sets", "lot", "buah",
        "lisensi", "license", "licenses", "nos", "pack", "ls",
    ];
    let digits: String = t.chars().take_while(char::is_ascii_digit).collect();
    let rest = t[digits.len()..].trim();
    match digits.parse::<u32>() {
        Ok(0) => Err("qty zero or negative"),
        Ok(n) if UNITS.contains(&rest) => Ok((n, true)),
        _ => Err("qty not numeric"),
    }
}

/// The qty cell holds a qty, even one we refuse to parse (`1.000`): row is an item, not a label.
fn has_qty(raw: &str) -> bool {
    matches!(parse_qty(raw), Ok(_) | Err("qty ambiguous"))
}

/// Money text (`Rp 1.500.000`, `1,500,000.50`, `12,5`) -> number.
pub fn parse_money(raw: &str) -> Option<f64> {
    let s: String = raw
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == ',')
        .collect();
    let s = s.trim_matches(['.', ',']);
    if !s.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let (dots, commas) = (s.matches('.').count(), s.matches(',').count());
    let thousands =
        |sep: char, n: usize| n > 1 || s.rsplit(sep).next().is_some_and(|t| t.len() == 3);
    let num = if dots > 0 && commas > 0 {
        let dec = if s.rfind('.') > s.rfind(',') {
            '.'
        } else {
            ','
        };
        let th = if dec == '.' { ',' } else { '.' };
        s.replace(th, "").replace(dec, ".")
    } else if dots > 0 && thousands('.', dots) {
        s.replace('.', "")
    } else if commas > 0 && thousands(',', commas) {
        s.replace(',', "")
    } else {
        s.replace(',', ".")
    };
    num.parse().ok()
}

/// Spec §6: currency marker, or >= 1,000 with thousands separators / multiple of 100.
fn money_like(v: &str) -> bool {
    let n = norm(v);
    ["rp", "idr", "$", "usd"].iter().any(|m| n.contains(m))
        || parse_money(v)
            .is_some_and(|m| m >= 1000.0 && (m % 100.0 == 0.0 || n.contains([',', '.'])))
}

pub fn col_name(c: usize) -> String {
    let mut n = c + 1;
    let mut s = String::new();
    while n > 0 {
        s.insert(0, (b'A' + ((n - 1) % 26) as u8) as char);
        n = (n - 1) / 26;
    }
    s
}

#[derive(Debug, Clone, PartialEq)]
struct Group {
    start: usize,
    end: usize,
    cols: Vec<(usize, Field)>,
}

fn distinct_core(cols: &[(usize, Field)]) -> usize {
    [Field::Part, Field::Qty, Field::Desc]
        .iter()
        .filter(|f| cols.iter().any(|(_, g)| g == *f))
        .count()
}

/// Header groups in one row (spec §4: side-by-side tables). A core field repeating once the
/// group already has 2 distinct core fields starts a new table.
fn header_groups(row: &GridRow) -> Vec<Group> {
    // `jumlah` = qty only when no other qty header is in the row; otherwise it is the amount
    let other_qty = row
        .cells
        .iter()
        .any(|c| classify(c) == Some(Field::Qty) && norm(c) != "jumlah");
    // ponytail: row-wide, so side-by-side `Vol` table + `Qty` table loses the `Vol` one; go
    // per group if a real file ever does that
    let strong_qty = row.cells.iter().any(|c| {
        let n = norm(c);
        classify(c) == Some(Field::Qty) && n != "jumlah" && !weak_qty(&n)
    });
    let mut groups: Vec<Group> = Vec::new();
    for (c, cell) in row.cells.iter().enumerate() {
        let Some(mut f) = classify(cell) else {
            continue;
        };
        if f == Field::Qty && other_qty && norm(cell) == "jumlah" {
            f = Field::Total;
        }
        if f == Field::Qty && strong_qty && weak_qty(&norm(cell)) {
            continue;
        }
        let split = groups.last().is_none_or(|g| {
            matches!(f, Field::Part | Field::Qty | Field::Desc)
                && g.cols.iter().any(|(_, x)| *x == f)
                && distinct_core(&g.cols) >= 2
        });
        if split {
            groups.push(Group {
                start: c,
                end: usize::MAX,
                cols: Vec::new(),
            });
        }
        if let Some(g) = groups.last_mut() {
            g.cols.push((c, f));
        }
    }
    for i in 1..groups.len() {
        groups[i - 1].end = groups[i].start;
    }
    groups.retain(|g| distinct_core(&g.cols) >= 2);
    groups
}

/// True when the row reads as a table header (used by the PDF reader to set columns).
pub fn is_header(row: &GridRow) -> bool {
    !header_groups(row).is_empty()
}

fn overlaps(a: &Group, b: &Group) -> bool {
    a.start < b.end && b.start < a.end
}

#[derive(Default)]
pub struct Detected {
    pub items: Vec<Item>,
    pub tables: Vec<TableReport>,
    pub notes: Vec<String>,
}

pub fn detect(grid: &Grid, file: &str) -> Detected {
    let headers: Vec<Vec<Group>> = grid.rows.iter().map(header_groups).collect();
    let mut consumed: HashSet<(usize, usize)> = HashSet::new();
    let mut out = Detected::default();
    for (h, groups) in headers.iter().enumerate() {
        for (gi, g) in groups.iter().enumerate() {
            if consumed.contains(&(h, gi)) {
                continue;
            }
            // body: rows until 3 blank rows or a different overlapping header (spec §4)
            let (mut body, mut repeats, mut blanks) = (Vec::new(), Vec::new(), 0);
            for r in h + 1..grid.rows.len() {
                let row = &grid.rows[r];
                if !grid.join_pages && row.sheet != grid.rows[h].sheet {
                    break;
                }
                let blank =
                    (g.start..g.end.min(row.cells.len())).all(|c| row.cell(c).trim().is_empty());
                blanks = if blank { blanks + 1 } else { 0 };
                if blanks == 3 {
                    break;
                }
                match headers[r].iter().position(|o| overlaps(o, g)) {
                    Some(oi) if grid.join_pages && headers[r][oi].cols == g.cols => {
                        consumed.insert((r, oi));
                        repeats.push(r);
                    }
                    Some(_) => break,
                    None => body.push(r),
                }
            }
            table(grid, file, h, g, &body, &repeats, &mut out);
        }
    }
    out
}

fn table(
    grid: &Grid,
    file: &str,
    h: usize,
    g: &Group,
    body: &[usize],
    repeats: &[usize],
    out: &mut Detected,
) {
    let rows = &grid.rows;
    let width = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    let end = g.end.min(width).max(g.start + 1);
    let loc = format!(
        "{} cols {}-{}",
        rows[h].at(),
        col_name(g.start),
        col_name(end - 1)
    );
    let vals = |c: usize| {
        body.iter()
            .map(move |&r| rows[r].cell(c))
            .filter(|v| !v.trim().is_empty())
    };
    let of = |f: Field| g.cols.iter().filter(move |(_, x)| *x == f).map(|(c, _)| *c);
    let pn_score = |c: usize| vals(c).filter(|v| split_pn(v).is_some()).count();

    let mut tbl_reason: Option<&str> = None;
    let part = match of(Field::Part).max_by_key(|&c| (pn_score(c), std::cmp::Reverse(c))) {
        Some(c) if pn_score(c) > 0 => Some(c),
        _ => {
            // part numbers under another header (e.g. PO `description product`): must hold a
            // part number on at least half the rows that have a valid qty
            let qtys: Vec<usize> = of(Field::Qty).collect();
            let qty_rows: Vec<usize> = body
                .iter()
                .copied()
                .filter(|&r| qtys.iter().any(|&q| has_qty(rows[r].cell(q))))
                .collect();
            let hits = |c: usize| {
                qty_rows
                    .iter()
                    .filter(|&&r| split_pn(rows[r].cell(c)).is_some())
                    .count()
            };
            tbl_reason = Some("part column found by content, not header");
            (g.start..end)
                .filter(|c| !qtys.contains(c))
                .max_by_key(|&c| hits(c))
                .filter(|&c| hits(c) > 0 && hits(c) * 2 >= qty_rows.len())
        }
    };
    let is_money = |c: usize| {
        let v: Vec<&str> = vals(c).collect();
        !v.is_empty() && v.iter().filter(|x| money_like(x)).count() * 2 > v.len()
    };
    let qty = of(Field::Qty).find(|&c| !is_money(c));
    // bare `Vol` whose cells hold decimals or units (`1.5`, `100 TB`) may be capacity: Low
    let capacity = qty.is_some_and(|c| {
        weak_qty(&norm(rows[h].cell(c)))
            && vals(c).any(|v| match parse_qty(v) {
                Err("qty not an integer") => true,
                Err("qty not numeric") => v.trim().starts_with(|x: char| x.is_ascii_digit()),
                _ => false,
            })
    });
    let money_qty: Vec<usize> = of(Field::Qty).filter(|&c| is_money(c)).collect();
    let (Some(pc), Some(qc)) = (part, qty) else {
        let why = if part.is_none() {
            "no part numbers in any column"
        } else if !money_qty.is_empty() {
            "qty column holds money amounts"
        } else {
            "no qty column"
        };
        out.notes.push(format!(
            "{loc}: header found but not a line-item table ({why})"
        ));
        return;
    };
    let money_cols: Vec<usize> = of(Field::Unit)
        .chain(of(Field::Total))
        .chain(money_qty.iter().copied())
        .collect();
    let dc = of(Field::Desc).find(|&c| c != pc).or_else(|| {
        // no desc header: the column with the most real text (letters, > 3 chars)
        let text = |c: usize| {
            vals(c)
                .filter(|v| v.len() > 3 && v.chars().any(char::is_alphabetic))
                .map(str::len)
                .sum::<usize>()
        };
        (g.start..end)
            .filter(|&c| c != pc && c != qc && !money_cols.contains(&c))
            .max_by_key(|&c| text(c))
            .filter(|&c| text(c) > 0)
    });
    let label_cols: Vec<usize> = of(Field::Part).filter(|&c| c != pc).collect();
    let units: Vec<usize> = of(Field::Unit).collect();
    let totals: Vec<usize> = of(Field::Total).chain(money_qty).collect();
    let check = match (units.as_slice(), totals.as_slice()) {
        ([u], [t]) => Some((*u, *t)),
        _ => None,
    };

    let mut rep = TableReport {
        location: loc,
        part_col: col_name(pc),
        qty_col: col_name(qc),
        desc_col: dc.map_or_else(|| "-".into(), col_name),
        ..TableReport::default()
    };
    for &r in repeats {
        rep.dropped.push(Dropped {
            at: rows[r].at(),
            reason: "repeated header".into(),
            text: String::new(),
        });
    }
    let start_items = out.items.len();
    let src = |row: &GridRow| Source {
        file: file.into(),
        sheet: row.sheet.clone(),
        page: row.page,
        row: row.row,
    };
    let mut label: Option<String> = None;
    let mut last_was_item = false;
    // PDF page with no repeated header: until its first new item, `carry` = the
    // item that ended the previous page. Lines at the very top (before any content) are never a
    // group label, and a desc-band line dropped before the first item downgrades `carry`.
    let (mut cur_page, mut carry, mut page_top) = (rows[h].page, None::<usize>, false);
    // PDF letterhead text (lines above a page's header): repeated on a page without the header
    // it is still letterhead, not a section label
    let line_text = |row: &GridRow| norm(&row.cells.join(" "));
    let letterheads: HashSet<String> = rows
        .iter()
        .filter(|r| r.noise)
        .map(line_text)
        .filter(|t| !t.is_empty())
        .collect();
    for &r in body {
        let row = &rows[r];
        let was_item = std::mem::replace(&mut last_was_item, false);
        if row.page.is_some() && row.page != cur_page {
            cur_page = row.page;
            let headed = repeats.iter().any(|&r| rows[r].page == row.page);
            page_top = !headed;
            carry =
                (!headed && was_item && out.items.len() > start_items).then(|| out.items.len() - 1);
        }
        let at_top = std::mem::replace(&mut page_top, false);
        if row.page.is_some() && !row.noise && letterheads.contains(&line_text(row)) {
            rep.dropped.push(Dropped {
                at: row.at(),
                reason: "page header".into(),
                text: clean(&row.cells.join(" ")),
            });
            last_was_item = was_item;
            page_top = at_top;
            continue;
        }
        let span: Vec<&str> = (g.start..end).map(|c| row.cell(c)).collect();
        // price cells do not count: DOCX/Excel section-label rows often carry a subtotal
        let filled = (g.start..end)
            .filter(|c| !money_cols.contains(c) && !row.cell(*c).trim().is_empty())
            .count();
        let Some(first) = span.iter().map(|s| clean(s)).find(|s| !s.is_empty()) else {
            rep.blank_rows += 1;
            continue;
        };
        // header-less page, previous page ended in an item, nothing read on this page yet
        let carried = carry.is_some() && carry == out.items.len().checked_sub(1);
        let top_label = carried && at_top;
        // second part-like column (e.g. `iconid`) holding text = section label
        if let Some(l) = label_cols
            .iter()
            .map(|&c| clean(row.cell(c)))
            .find(|l| !l.is_empty() && split_pn(l).is_none() && !top_label)
        {
            if label.as_ref() != Some(&l) {
                rep.labels.push(l.clone());
            }
            label = Some(l);
        }
        let raw_p = row.cell(pc);
        // PDF: `\n` = the Part# wrapped onto a lower baseline of the same row: join head + tail
        let wrapped = row.page.is_some() && raw_p.trim().contains('\n');
        let p = if wrapped {
            clean_part(&raw_p.replace('\n', ""))
        } else {
            clean_part(raw_p)
        };
        let q = row.cell(qc);
        let d = dc.map(|c| clean(row.cell(c))).unwrap_or_default();
        let shown = if p.is_empty() {
            first.clone()
        } else {
            p.clone()
        };
        let drop = |rep: &mut TableReport, why: &str| {
            rep.dropped.push(Dropped {
                at: row.at(),
                reason: why.into(),
                text: shown.clone(),
            });
        };
        if row.noise {
            drop(&mut rep, "page header");
            last_was_item = was_item; // a page break does not end the item above
            continue;
        }
        let pn = split_pn(&p);
        let starts = |ws: &[&str]| {
            span.iter()
                .any(|s| ws.iter().any(|w| norm(s).starts_with(w)))
        };
        if pn.is_none() && starts(&["total", "subtotal", "sub total", "grand total", "jumlah"]) {
            drop(&mut rep, "total/subtotal row");
            continue;
        }
        // `Page 2 of 2` may straddle two columns
        let footer = (filled == 1 || !has_qty(q)) && starts(&["page ", "halaman "]);
        if pn.is_none() && p.is_empty() && footer {
            drop(&mut rep, "page footer");
            last_was_item = was_item;
            continue;
        }
        let prev = out.items[start_items..].last_mut();
        if p.is_empty() {
            match (has_qty(q), prev) {
                // owner decision 1: blank part + `Factory Integrated` = option row
                (true, _) if norm(&d).contains("factory") => {
                    drop(&mut rep, "option row (no part number)")
                }
                (true, _) => {
                    let mut reasons = vec!["qty but no readable part number".to_string()];
                    let n = parse_qty(q).map_or_else(
                        |e| {
                            reasons.push(e.into());
                            0
                        },
                        |(n, _)| n,
                    );
                    last_was_item = true;
                    out.items.push(Item {
                        part_no: String::new(),
                        qty: n,
                        description: d.clone(),
                        group_label: label.clone(),
                        source: src(row),
                        confidence: Confidence::Low,
                        reasons,
                    });
                }
                // PDF: a desc-only line right under an item continues its description (QA
                // also at full row pitch and on the next page; letterhead
                // lines in between are skipped above, so `was_item` survives the page break)
                (false, Some(it))
                    if was_item && row.page.is_some() && filled == 1 && !d.is_empty() =>
                {
                    it.description = format!("{} {d}", it.description);
                    let why = if row.cont && it.source.page == row.page {
                        "description wrapped"
                    } else {
                        "description continued on next line (check)"
                    };
                    if !it.reasons.iter().any(|x| x == why) {
                        it.reasons.push(why.into());
                    }
                    it.confidence = it.confidence.min(Confidence::Medium);
                    last_was_item = true;
                }
                // merged section label starting outside the part column
                _ if filled == 1 && d.is_empty() && first.len() <= 80 && row.page.is_none() => {
                    rep.labels.push(first.clone());
                    label = Some(first.clone());
                }
                (_, prev) => {
                    // never High while a desc-band line under it is dropped, also
                    // after other lines on a header-less next page
                    if let Some(it) = prev
                        .filter(|_| (was_item || carried) && row.page.is_some() && !d.is_empty())
                    {
                        let why = "possible description continuation dropped";
                        if !it.reasons.iter().any(|x| x == why) {
                            it.reasons.push(why.into());
                        }
                        it.confidence = it.confidence.min(Confidence::Medium);
                    }
                    drop(&mut rep, "note / no part number")
                }
            }
            continue;
        }
        if option_only(&p) {
            drop(&mut rep, "option row (option code only)");
            continue;
        }
        let prev_part = prev.map(|it| it.part_no.clone());
        // `HU4A6A5` then `HU4A6A5 SVN` / `HU4A6A50C4V` / `P1-B21 0D1`: option of the line above.
        // Separated suffix must be exactly 3 chars (`SVN`, `0D1`); glued 3-4 (`0D1`, `0C4V`) so
        // `JL663A` then `JL663AB` stays an item.
        let up = p.to_uppercase();
        let sep = up.contains([' ', '#']);
        let up = up.replace([' ', '#'], "");
        if prev_part.as_ref().is_some_and(|pp| {
            let n = up.len().saturating_sub(pp.len());
            // a full dash-form PN (`Q5A04A-B21` after `Q5A04A`) is always an item
            let suffix_dash = up.get(pp.len()..).is_some_and(|s| s.contains('-'));
            up.starts_with(pp.as_str())
                && !suffix_dash
                && if sep { n == 3 } else { (3..=4).contains(&n) }
        }) {
            drop(&mut rep, "option row (option of previous part)");
            continue;
        }
        let mut reasons: Vec<String> = tbl_reason.iter().map(|s| s.to_string()).collect();
        let mut lvl = if tbl_reason.is_some() {
            Confidence::Medium
        } else {
            Confidence::High
        };
        if wrapped {
            // both readings parse to different parts (e.g. `HU4A6A3` + `SVN` on the next line)
            let spaced = split_pn(raw_p).map(|x| x.0);
            if pn.is_some() && spaced.is_some() && spaced != pn.as_ref().map(|x| x.0.clone()) {
                reasons.push("part number wrapped, ambiguous".into());
                lvl = Confidence::Low;
            } else {
                reasons.push("part number wrapped (joined)".into());
                lvl = lvl.min(Confidence::Medium);
            }
        }
        let part_no = match &pn {
            Some((base, opt)) => {
                if opt.is_some() {
                    reasons.push("option code stripped".into());
                }
                base.clone()
            }
            None if !has_qty(q) && top_label => {
                // top of a header-less page after an item: running header, not a section
                drop(&mut rep, "page header");
                last_was_item = was_item;
                page_top = true;
                continue;
            }
            None if !has_qty(q) => {
                rep.labels.push(p.clone());
                label = Some(p.clone());
                continue;
            }
            None => {
                reasons.push("part number shape unknown".into());
                lvl = Confidence::Low;
                p.to_uppercase()
            }
        };
        let qty = match parse_qty(q) {
            Ok((n, text)) => {
                if text {
                    reasons.push("qty parsed from text".into());
                    lvl = lvl.min(Confidence::Medium);
                }
                n
            }
            Err(e) => {
                reasons.push(e.into());
                lvl = Confidence::Low;
                0
            }
        };
        if d.is_empty() {
            reasons.push("no description".into());
            lvl = lvl.min(Confidence::Medium);
        }
        if capacity {
            reasons.push("`Vol` column may be capacity (decimals or units in cells)".into());
            lvl = Confidence::Low;
        }
        if let Some((u, t)) = check
            && let (Some(u), Some(t)) = (parse_money(row.cell(u)), parse_money(row.cell(t)))
            && qty > 0
        {
            if (qty as f64 * u - t).abs() <= (t * 0.0005).max(1.0) {
                reasons.push("qty x unit = total".into());
            } else {
                reasons.push("qty x unit != total".into());
                lvl = lvl.min(Confidence::Medium);
            }
        }
        last_was_item = true;
        out.items.push(Item {
            part_no,
            qty,
            description: d,
            group_label: label.clone(),
            source: src(row),
            confidence: lvl,
            reasons,
        });
    }
    for it in &out.items[start_items..] {
        match it.confidence {
            Confidence::High => rep.high += 1,
            Confidence::Medium => rep.medium += 1,
            Confidence::Low => rep.low += 1,
        }
    }
    rep.items = out.items.len() - start_items;
    out.tables.push(rep);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn part_numbers() {
        let s = |x: &str| split_pn(x).map(|(b, o)| format!("{b}|{}", o.unwrap_or_default()));
        assert_eq!(s("P12345-B21").as_deref(), Some("P12345-B21|"));
        assert_eq!(s("p12345-b21  0D1").as_deref(), Some("P12345-B21|0D1"));
        assert_eq!(s("P12345-B21#0D1").as_deref(), Some("P12345-B21|0D1"));
        assert_eq!(s("P12345-B210D1").as_deref(), Some("P12345-B21|0D1"));
        assert_eq!(s("123456-B21").as_deref(), Some("123456-B21|"));
        assert_eq!(s("HU4A6A5\u{a0}R4Q").as_deref(), Some("HU4A6A5|R4Q"));
        assert_eq!(s("HX1A2B5  SVN").as_deref(), Some("HX1A2B5|SVN"));
        // 1-2 or 4 char separate tails are not option codes
        assert_eq!(s("Q2A09AA S"), None);
        assert_eq!(s("Q2A09AA 0D"), None);
        assert_eq!(s("P12345-B21 0C4V"), None);
        assert_eq!(s("1_Server Rack"), None);
        assert_eq!(s("SERVER"), None);
        assert_eq!(s("X-1"), None);
        // invisible chars, Unicode hyphens, space around the dash
        assert_eq!(s("Q2A04\u{a0}-B21").as_deref(), Some("Q2A04-B21|"));
        assert_eq!(s("Q2A04 - B21 0D1").as_deref(), Some("Q2A04-B21|0D1"));
        assert_eq!(s("Q2A05-B21\u{200b}").as_deref(), Some("Q2A05-B21|"));
        assert_eq!(s("\u{feff}Q2A06\u{2011}B21").as_deref(), Some("Q2A06-B21|"));
        assert_eq!(s("Q2A07\u{2212}B21").as_deref(), Some("Q2A07-B21|"));
        assert_eq!(clean_part("SYN 1 - 2"), "SYN 1 - 2");
    }

    #[test]
    fn qty_and_money() {
        assert_eq!(parse_qty("2"), Ok((2, false)));
        assert_eq!(parse_qty("2 ea"), Ok((2, true)));
        assert!(parse_qty("0").is_err() && parse_qty("1.5").is_err() && parse_qty("x").is_err());
        // thousands-shaped or comma qty text is never parsed
        for q in ["1.000", "1,000", "2,0", "1.000.000", "10.000 pcs"] {
            assert_eq!(parse_qty(q), Err("qty ambiguous"), "{q}");
        }
        assert_eq!(parse_qty("2.0"), Ok((2, true)));
        assert_eq!(parse_qty("2"), Ok((2, false))); // Excel numeric 2.0 arrives as "2"
        assert_eq!(parse_money("Rp 1.500.000"), Some(1_500_000.0));
        assert_eq!(parse_money("1,500,000.50"), Some(1_500_000.5));
        assert_eq!(parse_money("12,5"), Some(12.5));
        assert!(money_like("2500000") && !money_like("12"));
    }

    #[test]
    fn side_by_side_and_jumlah_headers() {
        let row = |c: &[&str]| GridRow {
            cells: c.iter().map(|s| s.to_string()).collect(),
            ..GridRow::default()
        };
        let g = header_groups(&row(&[
            "",
            "Product #",
            "Qty",
            "Description",
            "",
            "",
            "Product #",
            "Qty",
            "Description",
        ]));
        assert_eq!(
            g.iter().map(|g| (g.start, g.end)).collect::<Vec<_>>(),
            [(1, 6), (6, usize::MAX)]
        );
        let g = header_groups(&row(&["No", "PN", "Uraian", "Jumlah", "Qty"]));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].cols[2], (3, Field::Total));
        let g = header_groups(&row(&["No", "PN", "Qty", "Uraian", "Harga", "Jumlah"]));
        assert_eq!(g.len(), 1);
        assert_eq!(g[0].cols.last(), Some(&(5, Field::Total)));
    }
}
