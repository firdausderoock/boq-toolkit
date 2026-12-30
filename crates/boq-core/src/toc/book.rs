//! Workbook-level lookups and range growth: sheet parts, autofilter, tables, `_FilterDatabase`.
use super::sheet::{address, bounds};
use super::write::{Edits, Tag, elements, part};
use crate::xlsx_inspect::{rels_path, resolve};
use anyhow::{Context, Result};
use std::collections::BTreeMap;
use std::io::{Read, Seek};
use zip::ZipArchive;

/// `(target, type suffix)` per relationship id of `src`.
fn rels<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    src: &str,
) -> Result<BTreeMap<String, (String, String)>> {
    let path = rels_path(src);
    if zip.by_name(&path).is_err() {
        return Ok(BTreeMap::new());
    }
    let xml = part(zip, &path)?;
    Ok(elements(&xml)?
        .iter()
        .filter(|t| t.local() == "Relationship" && t.attr("TargetMode") != Some("External"))
        .filter_map(|t| {
            let kind = t.attr("Type")?.rsplit('/').next()?.to_owned();
            Some((
                t.attr("Id")?.into(),
                (resolve(src, t.attr("Target")?), kind),
            ))
        })
        .collect())
}

/// Part path and 0-based position (= `localSheetId`) of a worksheet.
pub(super) fn sheet_part<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    name: &str,
) -> Result<(String, usize)> {
    let book = part(zip, "xl/workbook.xml")?;
    let tags = elements(&book)?;
    let (pos, id) = tags
        .iter()
        .filter(|t| t.local() == "sheet")
        .enumerate()
        .find(|(_, t)| t.attr("name") == Some(name))
        .and_then(|(i, t)| Some((i, t.attr("r:id")?.to_owned())))
        .with_context(|| format!("sheet {name} not in workbook"))?;
    let rels = rels(zip, "xl/workbook.xml")?;
    let (path, _) = rels.get(&id).context("missing worksheet relationship")?;
    Ok((path.clone(), pos))
}

/// Grow a range whose top row is `top` so it reaches `last`; keeps `$` style and sheet prefix.
fn grow(s: &str, top: u32, last: u32) -> Result<Option<String>> {
    let (prefix, range) = s.rsplit_once('!').map_or(("", s), |(p, r)| (p, r));
    let (a, b) = bounds(range)?;
    if a.0 != top || b.0 >= last {
        return Ok(None);
    }
    let abs = |p| {
        let s = address(p);
        if range.contains('$') {
            let i = s.find(|c: char| c.is_ascii_digit()).unwrap_or(0);
            format!("${}${}", &s[..i], &s[i..])
        } else {
            s
        }
    };
    let sep = if prefix.is_empty() { "" } else { "!" };
    Ok(Some(format!(
        "{prefix}{sep}{}:{}",
        abs(a),
        abs((last, b.1))
    )))
}

fn grow_attr(edits: &mut Edits, tag: &Tag, top: u32, last: u32) -> Result<bool> {
    let Some(new) = grow(tag.attr("ref").context("range missing ref")?, top, last)? else {
        return Ok(false);
    };
    edits.set_attr(tag, "ref", &new);
    Ok(true)
}

/// Sheet `<autoFilter>` (not table ones) starting at the header row.
pub(super) fn grow_sheet_filter(xml: &str, top: u32, last: u32) -> Result<(String, bool)> {
    let tags = elements(xml)?;
    let mut edits = Edits::default();
    let mut grown = false;
    if let Some(f) = tags
        .iter()
        .find(|t| t.local() == "autoFilter" && t.parent == Some(0))
    {
        grown = grow_attr(&mut edits, f, top, last)?;
    }
    Ok((edits.apply(xml)?, grown))
}

/// Excel tables on the sheet: table `ref` and its `autoFilter ref`.
pub(super) fn grow_tables<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    sheet: &str,
    top: u32,
    last: u32,
) -> Result<BTreeMap<String, String>> {
    let mut out = BTreeMap::new();
    for (path, kind) in rels(zip, sheet)?.into_values() {
        if kind != "table" {
            continue;
        }
        let xml = part(zip, &path)?;
        let tags = elements(&xml)?;
        let mut edits = Edits::default();
        let mut grown = false;
        for t in tags
            .iter()
            .filter(|t| t.local() == "table" || t.local() == "autoFilter" && t.parent == Some(0))
        {
            grown |= grow_attr(&mut edits, t, top, last)?;
        }
        if grown {
            out.insert(path, edits.apply(&xml)?);
        }
    }
    Ok(out)
}

/// `_xlnm._FilterDatabase` for the sheet at `local_id`.
pub(super) fn grow_filter_db(
    book: &str,
    local_id: usize,
    top: u32,
    last: u32,
) -> Result<Option<String>> {
    let tags = elements(book)?;
    let id = local_id.to_string();
    let mut edits = Edits::default();
    let mut grown = false;
    for t in tags.iter().filter(|t| {
        t.local() == "definedName"
            && t.attr("name") == Some("_xlnm._FilterDatabase")
            && t.attr("localSheetId") == Some(&id)
    }) {
        let text = &book[t.open_end..t.close];
        if let Some(new) = grow(text, top, last)? {
            edits.put(t.open_end..t.close, super::write::escaped(&new));
            grown = true;
        }
    }
    grown.then(|| edits.apply(book)).transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grows_only_matching_ranges() -> Result<()> {
        assert_eq!(
            grow("BoQ!$B$5:$E$53", 5, 60)?.as_deref(),
            Some("BoQ!$B$5:$E$60")
        );
        assert_eq!(grow("'B Q'!$B$5:$E$9", 5, 7)?, None, "never shrinks");
        assert_eq!(grow("B5:E48", 5, 50)?.as_deref(), Some("B5:E50"));
        assert_eq!(grow("B6:E48", 5, 50)?, None, "other top row untouched");
        let book = r#"<workbook><definedNames><definedName name="_xlnm._FilterDatabase" localSheetId="1" hidden="1">BOQ!$B$4:$E$14</definedName></definedNames></workbook>"#;
        let out = grow_filter_db(book, 1, 4, 20)?.unwrap();
        assert!(out.contains(">BOQ!$B$4:$E$20<"));
        assert_eq!(grow_filter_db(book, 0, 4, 20)?, None);
        Ok(())
    }
}
