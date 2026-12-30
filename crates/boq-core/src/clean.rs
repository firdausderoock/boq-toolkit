//! Clean BoQ export (app flow step 6): fresh workbook, `Product # | Qty | Product Description`
//! at B5, plain cells (umya fresh-file path, see docs/spike-template-roundtrip.md).
//! Option codes are already stripped by the detector (`Item::part_no` never holds one).

use crate::detect::{Confidence, Item};
use anyhow::{Context, Result, anyhow, bail};
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use umya_spreadsheet::writer;

/// One sheet `BoQ`, headers at B5, data from B6; no styles, tables, filters or merges.
pub fn clean_bytes(items: &[Item]) -> Result<Vec<u8>> {
    if let Some(i) = items.iter().find(|i| i.confidence == Confidence::Low) {
        bail!(
            "Low row at {}: confirm or fix it before export",
            i.source.sheet.as_ref().map_or_else(
                || format!("page {} line {}", i.source.page.unwrap_or(0), i.source.row),
                |s| format!("{s} row {}", i.source.row)
            )
        );
    }
    if items.is_empty() {
        bail!("no line items to export");
    }
    let mut wb = umya_spreadsheet::new_file();
    let ws = wb.sheet_mut(0).map_err(|e| anyhow!("{e}"))?;
    ws.set_name("BoQ");
    for (c, h) in [(2u32, "Product #"), (3, "Qty"), (4, "Product Description")] {
        ws.cell_mut((c, 5)).set_value_string(h);
    }
    for (i, it) in items.iter().enumerate() {
        let r = 6 + i as u32;
        ws.cell_mut((2, r)).set_value_string(&it.part_no);
        ws.cell_mut((3, r)).set_value_number(it.qty);
        ws.cell_mut((4, r)).set_value_string(&it.description);
    }
    ws.column_dimension_mut("B").set_width(18.0);
    ws.column_dimension_mut("C").set_width(6.0);
    ws.column_dimension_mut("D").set_width(70.0);
    let mut buf = Vec::new();
    writer::xlsx::write_writer(&wb, &mut buf).map_err(|e| anyhow!("umya write: {e}"))?;
    Ok(buf)
}

/// Write the clean BoQ to `out`, or next to `src` as `<stem>_clean_v<N>.xlsx` (first free N).
/// Never overwrites: files are created with `create_new`, so an existing `out` is an error.
pub fn export_clean(items: &[Item], src: &Path, out: Option<&Path>) -> Result<PathBuf> {
    let bytes = clean_bytes(items)?;
    if let Some(p) = out {
        write_new(p, &bytes)?.ok_or_else(|| anyhow!("{} exists: not overwritten", p.display()))?;
        return Ok(p.to_path_buf());
    }
    let stem = src
        .file_stem()
        .ok_or_else(|| anyhow!("source has no file name"))?
        .to_string_lossy();
    let dir = src.parent().unwrap_or(Path::new("."));
    for n in 1..=999 {
        let p = dir.join(format!("{stem}_clean_v{n}.xlsx"));
        if write_new(&p, &bytes)?.is_some() {
            return Ok(p);
        }
    }
    bail!("999 clean versions already exist next to {}", src.display())
}

/// `Ok(None)` when the file already exists.
pub(crate) fn write_new(p: &Path, bytes: &[u8]) -> Result<Option<()>> {
    let mut f = match OpenOptions::new().write(true).create_new(true).open(p) {
        Ok(f) => f,
        Err(e) if e.kind() == ErrorKind::AlreadyExists => return Ok(None),
        Err(e) => return Err(e).with_context(|| format!("cannot create {}", p.display())),
    };
    if let Err(e) = f.write_all(bytes).and_then(|()| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(p); // our own partial file, never a pre-existing one
        return Err(e).with_context(|| format!("cannot write {}", p.display()));
    }
    Ok(Some(()))
}
