//! Anchor generated BoQ-row PNGs inside the offer cells of the ToC sheet.
use super::images::Parts;
use super::write::{Edits, elements, part};
use crate::xlsx_inspect::{rels_path, resolve};
use anyhow::{Context, Result};
use std::io::{Read, Seek};
use zip::ZipArchive;

const NS: &str = r#"xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing" xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main" xmlns:r="http://schemas.openxmlformats.org/officeDocument/2006/relationships""#;
const REL: &str = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";
const EMU: u64 = 9525;
const PAD: u64 = 4;
/// Preferred on-screen scale at 100% zoom: 8 px glyphs (7 dots x `png::SCALE` px in the PNG).
const TARGET: f64 = 8.0 / GLYPH;
/// Below this many on-screen px a glyph is reported as too small.
pub(super) const MIN_GLYPH: f64 = 7.0;
const GLYPH: f64 = (super::font::H * super::png::SCALE) as f64;
/// Excel's maximum row height, 409 pt.
const MAX_ROW: u64 = 545;

pub(super) struct Pic<'a> {
    pub row: u32,
    pub lines: usize,
    pub rows: Vec<(u32, &'a crate::detect::Item)>,
}

/// What placement changed or could not fix: ToC rows given a taller `ht`, rows whose image stays under `MIN_GLYPH`.
#[derive(Default)]
pub(super) struct Placement {
    pub raised: Vec<u32>,
    pub too_small: Vec<u32>,
}

fn current<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    parts: &Parts,
    name: &str,
) -> Result<Option<String>> {
    match parts.get(name) {
        Some(Some(b)) => Ok(Some(String::from_utf8(b.clone())?)),
        Some(None) => Ok(None),
        None if zip.index_for_name(name).is_some() => part(zip, name).map(Some),
        None => Ok(None),
    }
}

fn free<R: Read + Seek>(
    zip: &ZipArchive<R>,
    parts: &Parts,
    name: impl Fn(usize) -> String,
) -> String {
    (1..)
        .map(name)
        .find(|n| !parts.contains_key(n) && zip.index_for_name(n).is_none())
        .expect("unbounded range")
}

/// Append a relationship and return its new id.
fn add_rel(xml: Option<String>, kind: &str, target: &str) -> Result<(String, String)> {
    let xml = xml.unwrap_or_else(|| r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?><Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships"></Relationships>"#.to_owned());
    let tags = elements(&xml)?;
    let ids: Vec<_> = tags.iter().filter_map(|t| t.attr("Id")).collect();
    let id = (1..)
        .map(|n| format!("rIdBoq{n}"))
        .find(|i| !ids.contains(&i.as_str()))
        .expect("unbounded");
    let root = tags
        .iter()
        .find(|t| t.local() == "Relationships")
        .context("bad rels part")?;
    let name = root.qualify("Relationship");
    let rel = format!(r#"<{name} Id="{id}" Type="{REL}/{kind}" Target="{target}"/>"#);
    Ok((append(&xml, root, &rel)?, id))
}

fn append(xml: &str, root: &super::write::Tag, child: &str) -> Result<String> {
    let mut edits = Edits::default();
    if root.close == root.end {
        edits.put(
            root.open_end - 2..root.open_end,
            format!(">{child}</{}>", root.name),
        );
    } else {
        edits.put(root.close..root.close, child.into());
    }
    edits.apply(xml)
}

/// Vertical alignment of the cell at (row, 1-based col); Excel's default is bottom.
fn vertical<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    sheet: &[super::write::Tag],
    row: u32,
    col: u32,
) -> Result<String> {
    let at = super::sheet::address((row, col - 1));
    let Some(s) = sheet
        .iter()
        .find(|t| t.local() == "c" && t.attr("r") == Some(at.as_str()))
        .and_then(|c| c.attr("s"))
    else {
        return Ok("bottom".into());
    };
    let styles = part(zip, "xl/styles.xml")?;
    let tags = elements(&styles)?;
    let Some(xfs) = tags.iter().position(|t| t.local() == "cellXfs") else {
        return Ok("bottom".into());
    };
    let xf = tags
        .iter()
        .enumerate()
        .filter(|(_, t)| t.parent == Some(xfs))
        .nth(s.parse()?)
        .map(|(i, _)| i);
    Ok(xf
        .and_then(|i| {
            tags.iter()
                .find(|t| t.parent == Some(i) && t.local() == "alignment")
        })
        .and_then(|a| a.attr("vertical"))
        .unwrap_or("bottom")
        .to_owned())
}

/// Column widths and row heights in pixels, from the sheet XML.
fn geometry(sheet: &str) -> Result<(impl Fn(u32) -> u64 + use<>, impl Fn(u32) -> u64 + use<>)> {
    let tags = elements(sheet)?;
    let num = |t: &super::write::Tag, k: &str| t.attr(k).and_then(|v| v.parse::<f64>().ok());
    let fmt = tags.iter().find(|t| t.local() == "sheetFormatPr");
    let dw = fmt
        .and_then(|f| num(f, "defaultColWidth"))
        .map_or(64, |w| (w * 7.0 + 5.0) as u64);
    let dh = fmt.and_then(|f| num(f, "defaultRowHeight")).unwrap_or(15.0);
    let cols: Vec<_> = tags
        .iter()
        .filter(|t| t.local() == "col")
        .filter_map(|t| {
            Some((
                num(t, "min")? as u32,
                num(t, "max")? as u32,
                (num(t, "width")? * 7.0).round() as u64,
            ))
        })
        .collect();
    let rows: Vec<_> = tags
        .iter()
        .filter(|t| t.local() == "row")
        .filter_map(|t| Some((num(t, "r")? as u32, num(t, "ht")?)))
        .collect();
    let col = move |c: u32| {
        cols.iter()
            .find(|(a, b, _)| (*a..=*b).contains(&c))
            .map_or(dw, |x| x.2)
    };
    let row =
        move |r: u32| (rows.iter().find(|x| x.0 == r).map_or(dh, |x| x.1) * 96.0 / 72.0) as u64;
    Ok((col, row))
}

fn anchor(
    id: u32,
    rid: &str,
    (c0, x0): (u32, u64),
    (c1, x1): (u32, u64),
    row: u32,
    (y0, y1): (u64, u64),
    (x, y, cx, cy): (u64, u64, u64, u64),
) -> String {
    let at = |c: u32, x: u64, y: u64| {
        format!(
            "<xdr:col>{}</xdr:col><xdr:colOff>{}</xdr:colOff><xdr:row>{}</xdr:row><xdr:rowOff>{}</xdr:rowOff>",
            c - 1,
            x * EMU,
            row - 1,
            y * EMU
        )
    };
    format!(
        r#"<xdr:twoCellAnchor {NS} editAs="oneCell"><xdr:from>{}</xdr:from><xdr:to>{}</xdr:to><xdr:pic><xdr:nvPicPr><xdr:cNvPr id="{id}" name="BoQ rows {row}"/><xdr:cNvPicPr><a:picLocks noChangeAspect="1"/></xdr:cNvPicPr></xdr:nvPicPr><xdr:blipFill><a:blip r:embed="{rid}"/><a:stretch><a:fillRect/></a:stretch></xdr:blipFill><xdr:spPr><a:xfrm><a:off x="{}" y="{}"/><a:ext cx="{}" cy="{}"/></a:xfrm><a:prstGeom prst="rect"><a:avLst/></a:prstGeom></xdr:spPr></xdr:pic><xdr:clientData/></xdr:twoCellAnchor>"#,
        at(c0, x0, y0),
        at(c1, x1, y1),
        x * EMU,
        y * EMU,
        cx * EMU,
        cy * EMU
    )
}

pub(super) fn add<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    sheet_path: &str,
    parts: &mut Parts,
    offer: u32,
    pics: Vec<Pic>,
) -> Result<Placement> {
    if pics.is_empty() {
        return Ok(Placement::default());
    }
    let mut sheet = current(zip, parts, sheet_path)?.context("missing sheet")?;
    let sheet_rels = rels_path(sheet_path);
    let rels = current(zip, parts, &sheet_rels)?;
    let tags = elements(&sheet)?;
    let drawing = if let Some(d) = tags.iter().find(|t| t.local() == "drawing") {
        let id = d
            .attrs
            .iter()
            .find(|(k, _)| k.ends_with(":id"))
            .map(|(_, v)| v.as_str())
            .context("drawing missing relationship id")?;
        let rt = elements(rels.as_deref().context("missing sheet relationships")?)?;
        let target = rt
            .iter()
            .find(|t| t.local() == "Relationship" && t.attr("Id") == Some(id))
            .and_then(|t| t.attr("Target"))
            .context("missing drawing relationship target")?;
        resolve(sheet_path, target)
    } else {
        let drawing = free(zip, parts, |n| format!("xl/drawings/boq-evidence-{n}.xml"));
        let target = drawing.strip_prefix("xl/").context("drawing outside xl")?;
        let (rels, id) = add_rel(rels, "drawing", &format!("../{target}"))?;
        parts.insert(sheet_rels, Some(rels.into_bytes()));
        let root_index = tags
            .iter()
            .position(|t| t.local() == "worksheet")
            .context("missing worksheet")?;
        let root = &tags[root_index];
        let before = [
            "legacyDrawing",
            "legacyDrawingHF",
            "picture",
            "oleObjects",
            "controls",
            "webPublishItems",
            "tableParts",
            "extLst",
        ];
        let at = tags
            .iter()
            .find(|t| t.parent == Some(root_index) && before.contains(&t.local()))
            .map_or(root.close, |t| t.start);
        let mut e = Edits::default();
        let name = root.qualify("drawing");
        e.put(at..at, format!(r#"<{name} xmlns:r="{REL}" r:id="{id}"/>"#));
        sheet = e.apply(&sheet)?;
        parts.insert(sheet_path.into(), Some(sheet.as_bytes().to_vec()));
        drawing
    };
    let xml = current(zip, parts, &drawing)?;
    let rel_path = rels_path(&drawing);
    let mut rels = current(zip, parts, &rel_path)?;
    let merges: Vec<_> = tags
        .iter()
        .filter(|t| t.local() == "mergeCell")
        .map(|t| super::sheet::bounds(t.attr("ref").context("missing merge ref")?))
        .collect::<Result<_>>()?;
    let (col_width, base_height) = geometry(&sheet)?;
    // Pass 1: size every picture, raising its row when the free band is too short for TARGET.
    let mut placed = Vec::new();
    let mut raised = std::collections::BTreeMap::new();
    let mut report = Placement::default();
    for pic in pics {
        let row = pic.row;
        let (first, last) = merges
            .iter()
            .find(|(a, b)| a.0 <= row && row <= b.0 && a.1 <= offer && offer <= b.1)
            .map_or((offer + 1, offer + 1), |(a, b)| (a.1 + 1, b.1 + 1));
        let width: u64 = (first..=last).map(&col_width).sum();
        let max_w = width.saturating_sub(2 * PAD).max(1);
        let png = super::png::render(&pic.rows, (max_w as f64 / TARGET) as usize);
        let w = u32::from_be_bytes(png[16..20].try_into()?) as u64;
        let h = u32::from_be_bytes(png[20..24].try_into()?) as u64;
        let text = pic.lines as u64 * 16;
        let valign = vertical(zip, &tags, row, first)?;
        // Free band beside the text: below top/centred text, above bottom-aligned text.
        let band = |height: u64| match valign.as_str() {
            "top" | "justify" | "distributed" => {
                (text + PAD, height.saturating_sub(text + 3 * PAD))
            }
            "center" => (
                (height + text) / 2 + PAD,
                (height.saturating_sub(text) / 2).saturating_sub(PAD),
            ),
            _ => (PAD, height.saturating_sub(text + 4 * PAD)),
        };
        let want = max_w.min((w as f64 * TARGET) as u64).max(1) * h / w;
        let mut height = base_height(row);
        if band(height).1 < want {
            let need = (height..=MAX_ROW.max(height)).find(|&x| band(x).1 >= want);
            height = need.unwrap_or(MAX_ROW.max(height));
            raised.insert(row, height);
        }
        let (band_top, max_h) = band(height);
        let cx = max_w.min(max_h.max(1) * w / h).max(1);
        let cy = (cx * h / w).max(1);
        if (cx as f64 / w as f64) * GLYPH < MIN_GLYPH {
            report.too_small.push(row);
        }
        let y0 = band_top.min(height.saturating_sub(cy + 1));
        placed.push((row, first, last, cx, cy, y0, png));
    }
    if !raised.is_empty() {
        sheet = raise_rows(&sheet, &raised)?;
        parts.insert(sheet_path.into(), Some(sheet.as_bytes().to_vec()));
        report.raised = raised.keys().copied().collect();
    }
    let row_height = |r: u32| raised.get(&r).copied().unwrap_or_else(|| base_height(r));
    let mut added = String::new();
    let xml = xml.unwrap_or_else(|| format!(r#"<xdr:wsDr {NS}></xdr:wsDr>"#));
    let drawing_tags = elements(&xml)?;
    let root = drawing_tags
        .iter()
        .find(|t| t.local() == "wsDr")
        .context("bad drawing part")?;
    let mut id = drawing_tags
        .iter()
        .filter(|t| t.local() == "cNvPr")
        .filter_map(|t| t.attr("id")?.parse::<u32>().ok())
        .max()
        .unwrap_or(0);
    for (row, first, last, cx, cy, y0, png) in placed {
        let point = |mut x: u64| {
            let mut c = first;
            while c < last && x >= col_width(c) {
                x -= col_width(c);
                c += 1;
            }
            (c, x)
        };
        let media = free(zip, parts, |n| format!("xl/media/boq-evidence-{n}.png"));
        let target = media.strip_prefix("xl/").context("media outside xl")?;
        let (r, rid) = add_rel(rels, "image", &format!("../{target}"))?;
        rels = Some(r);
        id = id.checked_add(1).context("drawing id overflow")?;
        added.push_str(&anchor(
            id,
            &rid,
            point(PAD),
            point(PAD + cx),
            row,
            (y0, y0 + cy),
            (
                (1..first).map(&col_width).sum::<u64>() + PAD,
                (1..row).map(&row_height).sum::<u64>() + y0,
                cx,
                cy,
            ),
        ));
        parts.insert(media, Some(png));
    }
    parts.insert(
        drawing.clone(),
        Some(append(&xml, root, &added)?.into_bytes()),
    );
    parts.insert(rel_path, rels.map(String::into_bytes));
    add_content_types(zip, parts, &drawing)?;
    Ok(report)
}

/// Set `ht` (px to pt) and `customHeight="1"` on the given `<row>`s; nothing else in the sheet changes.
fn raise_rows(sheet: &str, rows: &std::collections::BTreeMap<u32, u64>) -> Result<String> {
    let tags = elements(sheet)?;
    let mut e = Edits::default();
    for (&r, &px) in rows {
        let at = r.to_string();
        let row = tags
            .iter()
            .find(|t| t.local() == "row" && t.attr("r") == Some(at.as_str()))
            .with_context(|| format!("ToC row {r} missing"))?;
        let ht = format!("{}", px as f64 * 0.75);
        let mut opening = row.opening(&row.name, &[("ht", Some(&ht)), ("customHeight", Some("1"))]);
        opening.push_str(if row.open_end == row.end { "/>" } else { ">" });
        e.put(row.start..row.open_end, opening);
    }
    e.apply(sheet)
}

fn add_content_types<R: Read + Seek>(
    zip: &mut ZipArchive<R>,
    parts: &mut Parts,
    drawing: &str,
) -> Result<()> {
    let path = "[Content_Types].xml";
    let mut xml = current(zip, parts, path)?.context("missing content types")?;
    let tags = elements(&xml)?;
    let root = tags
        .iter()
        .find(|t| t.local() == "Types")
        .context("bad content types")?;
    let mut add = String::new();
    if !tags.iter().any(|t| {
        t.local() == "Default"
            && t.attr("Extension")
                .is_some_and(|s| s.eq_ignore_ascii_case("png"))
    }) {
        let n = root.qualify("Default");
        add.push_str(&format!(
            r#"<{n} Extension="png" ContentType="image/png"/>"#
        ));
    }
    if zip.index_for_name(drawing).is_none() {
        let n = root.qualify("Override");
        add.push_str(&format!(r#"<{n} PartName="/{drawing}" ContentType="application/vnd.openxmlformats-officedocument.drawing+xml"/>"#));
    }
    if !add.is_empty() {
        xml = append(&xml, root, &add)?;
        parts.insert(path.into(), Some(xml.into_bytes()));
    }
    Ok(())
}
