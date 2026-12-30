use super::write::{Edits, Tag, elements, escaped};
use crate::detect::col_name;
use anyhow::{Context, Result, ensure};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

pub(super) type Coord = (u32, u32); // row (1-based), column (0-based)

pub(super) fn coord(s: &str) -> Result<Coord> {
    let i = s
        .find(|c: char| c == '$' || c.is_ascii_digit())
        .context("invalid cell reference")?;
    let col = s[..i]
        .bytes()
        .try_fold(0_u32, |n, c| {
            c.is_ascii_uppercase()
                .then(|| n.checked_mul(26)?.checked_add(u32::from(c - b'A' + 1)))
                .flatten()
        })
        .context("invalid column reference")?;
    let row = s[i..].trim_start_matches('$').parse()?;
    ensure!(
        (1..=16_384).contains(&col) && (1..=1_048_576).contains(&row),
        "cell outside Excel grid"
    );
    Ok((row, col - 1))
}

pub(super) fn address((row, col): Coord) -> String {
    format!("{}{row}", col_name(col as usize))
}

pub(super) fn bounds(s: &str) -> Result<(Coord, Coord)> {
    let (a, b) = s.split_once(':').unwrap_or((s, s));
    let pair = (
        coord(a.trim_start_matches('$'))?,
        coord(b.trim_start_matches('$'))?,
    );
    ensure!(
        pair.0.0 <= pair.1.0 && pair.0.1 <= pair.1.1,
        "inverted Excel range"
    );
    Ok(pair)
}

#[derive(Clone)]
pub(super) enum Value {
    Empty,
    Number(u32),
    Text(String),
}

#[derive(Default)]
pub(super) struct SheetEdit {
    pub cells: BTreeMap<Coord, Value>,
    pub sources: BTreeSet<Coord>,
    pub template_row: Option<u32>,
}

#[derive(Default)]
pub(super) struct SheetChanges {
    pub cells: BTreeSet<String>,
    pub dropped_links: Vec<String>,
    pub new_rows: Vec<u32>,
}

fn cell_xml(
    addr: &str,
    value: &Value,
    cell: Option<&Tag>,
    style: Option<&str>,
    row: &Tag,
) -> Result<String> {
    let name = cell.map_or_else(|| row.qualify("c"), |c| c.name.clone());
    let mut xml = match cell {
        Some(c) => c.opening(&name, &[("t", None), ("vm", None), ("cm", None)]),
        None => {
            let mut xml = format!("<{name} r=\"{addr}\"");
            if let Some(s) = style {
                super::write::attr(&mut xml, "s", s);
            }
            xml
        }
    };
    let v = row.qualify("v");
    match value {
        Value::Empty => xml.push_str("/>"),
        Value::Number(n) => write!(xml, "><{v}>{n}</{v}></{name}>")?,
        Value::Text(s) => {
            ensure!(s.encode_utf16().count() <= 32767 && !s.chars().any(|c| matches!(c, '\0'..='\x08' | '\x0b'..='\x0c' | '\x0e'..='\x1f' | '\u{fffe}' | '\u{ffff}')), "invalid Excel text at {addr}");
            let (inline, text) = (row.qualify("is"), row.qualify("t"));
            write!(
                xml,
                " t=\"inlineStr\"><{inline}><{text} xml:space=\"preserve\">{}</{text}></{inline}></{name}>",
                escaped(s)
            )?;
        }
    }
    Ok(xml)
}

pub(super) fn patch_sheet(src: &str, input: &SheetEdit) -> Result<(String, SheetChanges)> {
    let tags = elements(src)?;
    let data = tags
        .iter()
        .position(|t| t.local() == "sheetData")
        .context("missing sheetData")?;
    let mut rows = BTreeMap::new();
    let mut row_cells = BTreeMap::<u32, BTreeMap<u32, &Tag>>::new();
    let mut merges = Vec::new();
    for (i, t) in tags.iter().enumerate() {
        match t.local() {
            "row" if t.parent == Some(data) => {
                let r: u32 = t.attr("r").context("row missing r")?.parse()?;
                ensure!(rows.insert(r, t).is_none(), "duplicate worksheet row");
                row_cells.entry(r).or_default();
            }
            "c" if t.parent.is_some_and(|p| {
                p < i && tags[p].parent == Some(data) && tags[p].local() == "row"
            }) =>
            {
                let (r, c) = coord(t.attr("r").context("cell missing r")?)?;
                ensure!(
                    rows.get(&r)
                        .is_some_and(|row| row.start == tags[t.parent.unwrap()].start),
                    "cell in wrong row"
                );
                ensure!(
                    row_cells.entry(r).or_default().insert(c, t).is_none(),
                    "duplicate worksheet cell"
                );
            }
            "mergeCell" => merges.push(bounds(t.attr("ref").context("missing merge ref")?)?),
            _ => {}
        }
    }
    let anchor = |p: Coord| {
        merges
            .iter()
            .find(|(a, b)| a.0 <= p.0 && p.0 <= b.0 && a.1 <= p.1 && p.1 <= b.1)
            .map_or(p, |(a, _)| *a)
    };
    let mut by_row = BTreeMap::<u32, BTreeMap<u32, &Value>>::new();
    for (&p, value) in &input.cells {
        let (r, c) = anchor(p);
        ensure!(
            (1..=1_048_576).contains(&r) && c < 16_384,
            "write outside Excel grid"
        );
        ensure!(
            by_row.entry(r).or_default().insert(c, value).is_none(),
            "multiple writes to merged anchor {}",
            address((r, c))
        );
    }
    let sources: BTreeSet<_> = input
        .sources
        .iter()
        .copied()
        .flat_map(|p| [p, anchor(p)])
        .collect();
    let mut edits = Edits::default();
    let mut changes = SheetChanges::default();
    let mut extent: Option<(Coord, Coord)> = None;
    let styles = input.template_row.and_then(|r| row_cells.get(&r));
    let data_tag = &tags[data];
    let mut new_data = String::new();
    for (r, values) in by_row {
        let existing = rows.get(&r).copied();
        let row = existing
            .or_else(|| input.template_row.and_then(|r| rows.get(&r).copied()))
            .unwrap_or(data_tag);
        let cells = row_cells.get(&r);
        let mut new_cells = String::new();
        for (c, value) in values {
            let cell = cells.and_then(|cs| cs.get(&c).copied());
            if cell.is_none() && matches!(value, Value::Empty) {
                continue;
            }
            let addr = address((r, c));
            let style = styles.and_then(|cs| cs.get(&c)).and_then(|c| c.attr("s"));
            let replacement = cell_xml(&addr, value, cell, style, row)?;
            changes.cells.insert(addr);
            include(&mut extent, (r, c));
            if let Some(cell) = cell {
                edits.put(cell.start..cell.end, replacement);
            } else if let Some(row) = existing.filter(|row| row.open_end < row.end) {
                let pos = cells
                    .and_then(|cs| cs.range(c..).next())
                    .map_or(row.close, |(_, tag)| tag.start);
                edits.put(pos..pos, replacement);
            } else {
                new_cells.push_str(&replacement);
            }
        }
        if new_cells.is_empty() {
            continue;
        }
        let name = data_tag.qualify("row");
        let mut xml = if existing.is_some() || row.start != data_tag.start {
            row.opening(&name, &[("r", Some(&r.to_string()))])
        } else {
            format!("<{name} r=\"{r}\"")
        };
        write!(xml, ">{new_cells}</{name}>")?;
        if let Some(row) = existing {
            edits.put(row.start..row.end, xml);
        } else {
            changes.new_rows.push(r);
            if data_tag.open_end == data_tag.end {
                new_data.push_str(&xml);
            } else {
                let pos = rows
                    .range(r..)
                    .next()
                    .map_or(data_tag.close, |(_, tag)| tag.start);
                edits.put(pos..pos, xml);
            }
        }
    }
    if !new_data.is_empty() {
        let name = &data_tag.name;
        let open = data_tag.opening(name, &[]);
        edits.put(
            data_tag.start..data_tag.end,
            format!("{open}>{new_data}</{name}>"),
        );
    }
    if let Some(dim) = tags.iter().find(|t| t.local() == "dimension")
        && extent.is_some()
    {
        let (a, b) = bounds(dim.attr("ref").context("missing dimension ref")?)?;
        include(&mut extent, a);
        include(&mut extent, b);
        let (a, b) = extent.unwrap();
        let s = if a == b {
            address(a)
        } else {
            format!("{}:{}", address(a), address(b))
        };
        edits.set_attr(dim, "ref", &s);
    }
    for (i, h) in tags
        .iter()
        .enumerate()
        .filter(|(_, t)| t.local() == "hyperlinks")
    {
        let mut keep = 0;
        let mut drop = Vec::new();
        for t in tags
            .iter()
            .filter(|t| t.parent == Some(i) && t.local() == "hyperlink")
        {
            let rf = t.attr("ref").context("missing hyperlink ref")?;
            let (a, b) = bounds(rf)?;
            if sources.contains(&a) && (a == b || (anchor(a) == a && anchor(b) == a)) {
                drop.push(t);
                changes.dropped_links.push(rf.into());
            } else {
                keep += 1;
            }
        }
        if keep == 0 && !drop.is_empty() {
            edits.put(h.start..h.end, String::new());
        } else {
            for t in drop {
                edits.put(t.start..t.end, String::new());
            }
        }
    }
    Ok((edits.apply(src)?, changes))
}

fn include(extent: &mut Option<(Coord, Coord)>, (r, c): Coord) {
    *extent = Some(match *extent {
        Some(((r0, c0), (r1, c1))) => ((r.min(r0), c.min(c0)), (r.max(r1), c.max(c1))),
        None => ((r, c), (r, c)),
    });
}

#[cfg(test)]
#[path = "sheet_tests.rs"]
mod tests;
