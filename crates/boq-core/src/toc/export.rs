//! Versioned ToC export: never overwrites the XLSX or its mapping JSON.
use super::{Mapping, TocReport, fill};
use crate::clean::write_new;
use crate::detect::Item;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

fn map_path(out: &Path) -> PathBuf {
    out.with_extension("map.json")
}

/// Write to `out`, or next to the template as `<stem>_filled_v<N>.xlsx` (first N where
/// neither the XLSX nor its `.map.json` exists). The used mapping goes to `<out stem>.map.json`.
pub fn export_toc(
    template: &Path,
    items: &[Item],
    mapping: &Mapping,
    out: Option<&Path>,
) -> Result<(PathBuf, TocReport)> {
    let (bytes, report) = fill(template, items, mapping)?;
    let path = match out {
        Some(p) => {
            if map_path(p).exists() {
                bail!("{} exists: not overwritten", map_path(p).display());
            }
            write_new(p, &bytes)?
                .with_context(|| format!("{} exists: not overwritten", p.display()))?;
            p.to_path_buf()
        }
        None => {
            let stem = template
                .file_stem()
                .context("template has no file name")?
                .to_string_lossy();
            let dir = template.parent().unwrap_or(Path::new("."));
            let free = (1..=999)
                .map(|n| dir.join(format!("{stem}_filled_v{n}.xlsx")))
                .find_map(|p| {
                    if map_path(&p).exists() {
                        return None;
                    }
                    match write_new(&p, &bytes) {
                        Ok(Some(())) => Some(Ok(p)),
                        Ok(None) => None,
                        Err(e) => Some(Err(e)),
                    }
                });
            free.with_context(|| {
                format!(
                    "999 filled versions already exist next to {}",
                    template.display()
                )
            })??
        }
    };
    if let Err(e) = mapping.save(&map_path(&path)) {
        let _ = std::fs::remove_file(&path); // our own new file
        return Err(e);
    }
    Ok((path, report))
}
