//! Fill a side-by-side ToC template from the final BoQ and an evidence mapping.
use super::book::{grow_filter_db, grow_sheet_filter, grow_tables, sheet_part};
use super::sheet::{SheetEdit, Value, address, bounds, coord, patch_sheet};
use super::write::{elements, part, repack};
use super::{BoqRole, Mapping, Status, parse_template};
use crate::detect::{Confidence, Item};
use crate::xlsx_inspect::{compare, snapshot, snapshot_bytes};
use anyhow::{Context, Result, bail, ensure};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use zip::ZipArchive;

#[derive(Debug, Serialize)]
pub struct TocReport {
    pub requirements: usize,
    pub comply: usize,
    pub unverified: usize,
    pub screenshots_needed: Vec<Shot>,
    /// Generated BoQ-row pictures, one per source cell with BoQ items.
    pub images: usize,
    pub boq_rows: usize,
    pub per_unit_flags: Vec<PerUnitFlag>,
    /// Cells under the header left alone because a header merge covers them (e.g. Jumlah `I4:I5`).
    pub header_skipped: Vec<String>,
    /// ToC rows whose height was raised so the evidence picture renders with glyphs of at least 8 px at 100%.
    pub rows_raised: Vec<u32>,
    /// ToC rows whose picture is still under 7 px glyphs at 100% (row already at Excel's 409 pt cap).
    pub image_too_small: Vec<u32>,
    pub rows_grown: Vec<u32>,
    pub structure: Structure,
}

#[derive(Debug, Serialize)]
pub struct Shot {
    pub row: u32,
    pub no: String,
    pub komponen: String,
}

/// Qty not divisible by nodes: Qty Per-Unit left empty, never rounded.
#[derive(Debug, Serialize)]
pub struct PerUnitFlag {
    pub boq_no: u32,
    pub qty: u32,
    pub nodes: u32,
}

#[derive(Debug, Serialize)]
pub struct Structure {
    pub pass: bool,
    /// Unexpected differences outside the touched cells and rows.
    pub diffs: Vec<String>,
}

fn col(letter: &str) -> Result<u32> {
    Ok(coord(&format!("{letter}1"))?.1)
}

fn number_or_text(s: &str) -> Value {
    s.parse()
        .map_or_else(|_| Value::Text(s.into()), Value::Number)
}

pub fn fill(template: &Path, items: &[Item], mapping: &Mapping) -> Result<(Vec<u8>, TocReport)> {
    if let Some(i) = items.iter().find(|i| i.confidence == Confidence::Low) {
        bail!(
            "Low row at {} row {}: confirm or fix it before export",
            i.source.file,
            i.source.row
        );
    }
    ensure!(!items.is_empty(), "no line items to export");
    let t = parse_template(template)?;
    let needs_nodes =
        t.cols.jumlah.is_some() || t.boq_cols.iter().any(|c| c.role == BoqRole::PerUnit);
    let nodes = mapping.nodes.filter(|&n| n > 0);
    ensure!(
        nodes.is_some() || !needs_nodes,
        "node count missing: template has Jumlah or Qty Per-Unit"
    );
    let by_row: BTreeMap<u32, _> = mapping.requirements.iter().map(|m| (m.row, m)).collect();
    ensure!(
        by_row.len() == mapping.requirements.len(),
        "mapping lists a row twice"
    );
    for m in &mapping.requirements {
        let r = t.requirements.iter().find(|r| r.row == m.row);
        ensure!(
            r.is_some_and(|r| r.komponen == m.komponen),
            "mapping row {} ({}) does not match the template: re-run toc-map-init",
            m.row,
            m.komponen
        );
        if let Some(&n) = m
            .boq_items
            .iter()
            .find(|&&n| n == 0 || n as usize > items.len())
        {
            bail!(
                "mapping row {} refers to BoQ No. {n}; the BoQ has {} rows",
                m.row,
                items.len()
            );
        }
    }

    // ToC sheet
    let file =
        std::fs::File::open(template).with_context(|| format!("open {}", template.display()))?;
    let mut zip = ZipArchive::new(file)?;
    let (toc_path, _) = sheet_part(&mut zip, &t.toc_sheet)?;
    let toc_src = part(&mut zip, &toc_path)?;
    let merges = elements(&toc_src)?
        .iter()
        .filter(|t| t.local() == "mergeCell")
        .map(|t| bounds(t.attr("ref").context("missing merge ref")?))
        .collect::<Result<Vec<_>>>()?;
    let mut toc = SheetEdit::default();
    let (offer, status, offer_no) = (
        col(&t.cols.offer)?,
        col(&t.cols.status)?,
        col(&t.cols.offer_no)?,
    );
    let mut under = vec![(offer, "offer", Value::Text(items[0].description.clone()))];
    if let (Some(j), Some(n)) = (&t.cols.jumlah, nodes) {
        under.push((col(j)?, "Jumlah", Value::Number(n)));
    }
    // The row under the header is ours only where no header merge reaches down into it.
    let mut header_skipped = Vec::new();
    for (c, what, v) in under {
        let p = (t.header_row + 1, c);
        match merges
            .iter()
            .find(|(a, b)| a.0 < p.0 && p.0 <= b.0 && a.1 <= c && c <= b.1)
        {
            Some(&(a, b)) => header_skipped.push(format!(
                "{} ({what}) not written: part of merged header {}:{}",
                address(p),
                address(a),
                address(b)
            )),
            None => {
                toc.cells.insert(p, v);
            }
        }
    }
    let (mut comply, mut shots, mut pics) = (0, Vec::new(), Vec::new());
    for r in &t.requirements {
        let m = by_row.get(&r.row);
        let mut parts = Vec::new();
        if let Some(m) = m.filter(|m| !m.boq_items.is_empty()) {
            let nos: Vec<_> = m.boq_items.iter().map(u32::to_string).collect();
            parts.push(format!("Sheet BoQ No. {}", nos.join(" & ")));
        }
        for s in m.into_iter().flat_map(|m| [&m.url, &m.text]).flatten() {
            if !s.trim().is_empty() {
                parts.push(s.trim().to_owned());
            }
        }
        let st = m.map_or(Status::Unverified, |m| m.status());
        comply += usize::from(st == Status::Comply);
        if m.is_some_and(|m| m.boq_items.is_empty() && !parts.is_empty()) {
            shots.push(Shot {
                row: r.row,
                no: r.no.clone(),
                komponen: r.komponen.clone(),
            });
        }
        let src = if parts.is_empty() {
            Value::Empty
        } else {
            Value::Text(parts.join("\n"))
        };
        if let Some(m) = m.filter(|m| !m.boq_items.is_empty()) {
            let rows: Vec<_> = m
                .boq_items
                .iter()
                .map(|&n| (n, &items[n as usize - 1]))
                .collect();
            pics.push(super::place::Pic {
                row: r.row,
                lines: parts.iter().map(|p| p.lines().count()).sum(),
                rows,
            });
        }
        toc.cells.insert((r.row, offer_no), number_or_text(&r.no));
        toc.cells.insert((r.row, offer), src);
        toc.sources.insert((r.row, offer));
        toc.cells
            .insert((r.row, status), Value::Text(format!("{st:?}")));
    }

    // BoQ sheet
    let mut boq = SheetEdit {
        template_row: Some(t.boq_header_row + 1),
        ..Default::default()
    };
    let mut flags = Vec::new();
    let cols: Vec<_> = t
        .boq_cols
        .iter()
        .map(|c| Ok((col(&c.col)?, c.role)))
        .collect::<Result<_>>()?;
    for (i, it) in items.iter().enumerate() {
        let (row, no) = (t.boq_header_row + 1 + i as u32, i as u32 + 1);
        for &(c, role) in &cols {
            let v = match role {
                BoqRole::No => Value::Number(no),
                BoqRole::Qty => Value::Number(it.qty),
                BoqRole::Part => Value::Text(it.part_no.clone()),
                BoqRole::Desc => Value::Text(it.description.clone()),
                BoqRole::PerUnit => {
                    let n = nodes.context("node count missing")?;
                    if it.qty % n == 0 {
                        Value::Number(it.qty / n)
                    } else {
                        flags.push(PerUnitFlag {
                            boq_no: no,
                            qty: it.qty,
                            nodes: n,
                        });
                        Value::Empty
                    }
                }
            };
            boq.cells.insert((row, c), v);
        }
    }
    let last = t.boq_header_row + items.len() as u32;

    let (boq_path, boq_id) = sheet_part(&mut zip, &t.boq_sheet)?;
    let boq_xml = part(&mut zip, &boq_path)?;
    // Previous deal's rows below the new BoQ: clear the role columns.
    let old_last = elements(&boq_xml)?
        .iter()
        .filter(|t| t.local() == "c")
        .filter_map(|t| coord(t.attr("r")?).ok())
        .filter(|(_, c)| cols.iter().any(|(k, _)| k == c))
        .map(|(r, _)| r)
        .max()
        .unwrap_or(0);
    for r in last + 1..=old_last {
        for &(c, _) in &cols {
            boq.cells.insert((r, c), Value::Empty);
        }
    }
    let (toc_xml, toc_ch) = patch_sheet(&toc_src, &toc)?;
    let (boq_xml, boq_ch) = patch_sheet(&boq_xml, &boq)?;
    let (boq_xml, filter_grown) = grow_sheet_filter(&boq_xml, t.boq_header_row, last)?;
    let mut parts = grow_tables(&mut zip, &boq_path, t.boq_header_row, last)?;
    let tables_grown = !parts.is_empty();
    let book = grow_filter_db(
        &part(&mut zip, "xl/workbook.xml")?,
        boq_id,
        t.boq_header_row,
        last,
    )?;
    let names_grown = book.is_some();
    parts.extend(book.map(|b| ("xl/workbook.xml".to_owned(), b)));
    parts.insert(toc_path.clone(), toc_xml);
    parts.insert(boq_path, boq_xml);
    let mut parts: super::images::Parts = parts
        .into_iter()
        .map(|(k, v)| (k, Some(v.into_bytes())))
        .collect();
    let images = pics.len();
    let images_changed = super::images::remove(&mut zip, &toc_path, &mut parts)? || images > 0;
    let placed = super::place::add(&mut zip, &toc_path, &mut parts, offer, pics)?;
    let bytes = repack(&mut zip, parts)?;

    // Structure: zero diff outside touched cells/rows, except features this fill changes on purpose.
    let mut exclude = BTreeSet::new();
    for (sheet, ch) in [(&t.toc_sheet, &toc_ch), (&t.boq_sheet, &boq_ch)] {
        exclude.extend(ch.cells.iter().map(|a| (sheet.clone(), a.clone())));
        exclude.extend(ch.new_rows.iter().map(|r| (sheet.clone(), r.to_string())));
    }
    // Raised ToC rows: only their `ht`/`customHeight` differ (row_heights is keyed by row number).
    exclude.extend(
        placed
            .raised
            .iter()
            .map(|r| (t.toc_sheet.clone(), r.to_string())),
    );
    let dropped = !toc_ch.dropped_links.is_empty() || !boq_ch.dropped_links.is_empty();
    // ponytail: feature-level allowance; tighten to item-level if a template shows a false pass.
    let allowed = |f: &str| match f {
        "hyperlinks" => dropped,
        "sheet_elements" => dropped,
        "autofilter" => filter_grown,
        "tables" => tables_grown,
        "defined_names" => names_grown,
        "media" | "anchors" => images_changed,
        _ => false,
    };
    // Image swap may add/remove only drawing, picture and sheet-rels parts plus the ToC `<drawing>`.
    let image_item = |f: &str, i: &str| {
        images_changed
            && match f {
                "parts" => {
                    (i.starts_with("pkg!xl/media/")
                        || i.starts_with("pkg!xl/drawings/")
                        || i.starts_with("pkg!xl/worksheets/_rels/"))
                        && !i.ends_with(".vml")
                }
                "sheet_elements" => i == format!("{}!drawing", t.toc_sheet),
                _ => false,
            }
    };
    let diffs: Vec<String> = compare(&snapshot(template)?, &snapshot_bytes(&bytes)?, &exclude)
        .into_iter()
        .filter(|d| !allowed(&d.feature))
        .map(|mut d| {
            d.missing.retain(|i| !image_item(&d.feature, i));
            d.added.retain(|i| !image_item(&d.feature, i));
            d
        })
        .filter(|d| !d.pass())
        .map(|d| {
            format!(
                "{}: {} missing, {} added",
                d.feature,
                d.missing.len(),
                d.added.len()
            )
        })
        .collect();
    let report = TocReport {
        requirements: t.requirements.len(),
        comply,
        unverified: t.requirements.len() - comply,
        screenshots_needed: shots,
        images,
        boq_rows: items.len(),
        per_unit_flags: flags,
        header_skipped,
        rows_raised: placed.raised,
        image_too_small: placed.too_small,
        rows_grown: boq_ch.new_rows,
        structure: Structure {
            pass: diffs.is_empty(),
            diffs,
        },
    };
    Ok((bytes, report))
}
