//! Deal folder scan (app flow steps 1–2): list files, classify each one, summarise what the
//! detector reads. Read-only: files are only opened with `fs::read`.

use crate::detect::{self, Confidence, Grid, Item, norm};
use crate::import::{self, Format, ImportResult};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// BoQ / configuration file / distributor quote: any file with a line-item table
    Boq,
    /// HPE NQ (legal quotation): header `Item | Qty | Part# | … Description`
    Nq,
    Po,
    /// ToC template: header `Spesifikasi yang dibutuhkan` / `diberikan`
    Toc,
    /// Tender spec (RKS / KAK / TOR): listed, not read in v1
    TenderSpec,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Summary {
    pub format: Format,
    /// visible sheets (Excel), tables (DOCX), pages (PDF), 1 (CSV)
    pub units: usize,
    pub items: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    /// identical servers: qty of the first CTO / base server line (UI default, editable)
    pub nodes: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundFile {
    pub path: String,
    /// path relative to the scanned folder (`sub/file.pdf` for subfolder files)
    pub name: String,
    pub kind: FileKind,
    /// why this kind was picked (content signature, filename, item table)
    pub reason: String,
    /// scanned PDF, password-protected or corrupt: greyed out, cannot be ticked
    pub unreadable: bool,
    pub error: Option<String>,
    /// app flow: BoQ / NQ / ToC ticked; PO is reference only; spec / other unticked
    pub default_selected: bool,
    pub summary: Option<Summary>,
}

const READ_EXT: [&str; 8] = ["xlsx", "xlsm", "xls", "xlsb", "ods", "csv", "docx", "pdf"];
// ponytail: a 100 MB cap keeps a stray video/ISO from being read; raise if real BoQs get bigger
const MAX_BYTES: u64 = 100 << 20;

/// List and classify the files in `dir` (plus one level of subfolders if asked), sorted by name.
/// Skips `~$*` Office lock files and hidden files/folders. Never writes.
pub fn scan_folder(dir: &Path, include_subfolders: bool) -> Result<Vec<FoundFile>> {
    let mut paths = Vec::new();
    for e in read_dir(dir)? {
        if e.is_dir() {
            if include_subfolders {
                paths.extend(read_dir(&e)?.into_iter().filter(|p| p.is_file()));
            }
        } else if e.is_file() {
            paths.push(e);
        }
    }
    let mut out: Vec<FoundFile> = paths.iter().map(|p| scan_file(dir, p)).collect();
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn read_dir(dir: &Path) -> Result<Vec<std::path::PathBuf>> {
    let rd =
        std::fs::read_dir(dir).with_context(|| format!("cannot open folder {}", dir.display()))?;
    Ok(rd
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| !n.starts_with("~$") && !n.starts_with('.'))
        })
        .collect())
}

/// Classify one file already enumerated by the caller. Never writes.
pub fn scan_file(root: &Path, p: &Path) -> FoundFile {
    let name = p
        .strip_prefix(root)
        .unwrap_or(p)
        .to_string_lossy()
        .replace('\\', "/");
    let base = p
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let mut f = FoundFile {
        path: p.display().to_string(),
        name,
        kind: FileKind::Other,
        reason: String::new(),
        unreadable: false,
        error: None,
        default_selected: false,
        summary: None,
    };
    let ext = p
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if is_own_output(&base) {
        f.reason = "previous output of this app (not read)".into();
        return f;
    }
    let by_name = kind_from_name(&base);
    let size = std::fs::metadata(p).map(|m| m.len()).unwrap_or(0);
    if !READ_EXT.contains(&ext.as_str()) || size > MAX_BYTES {
        (f.kind, f.reason) = by_name.unwrap_or((FileKind::Other, "file type not read".into()));
        return f;
    }
    let read = std::fs::read(p)
        .map_err(anyhow::Error::from)
        .and_then(|b| import::read(&b, &base));
    match read {
        Ok((res, grid)) => {
            (f.kind, f.reason) = classify(&res, &grid, by_name);
            f.summary = Some(summary(&res));
        }
        Err(e) => {
            let msg = format!("{e:#}");
            (f.kind, f.reason) = by_name.unwrap_or((FileKind::Other, "cannot read".into()));
            f.unreadable = true;
            f.error = Some(msg);
        }
    }
    f.default_selected =
        !f.unreadable && matches!(f.kind, FileKind::Boq | FileKind::Nq | FileKind::Toc);
    f
}

/// Content first (ToC header, NQ header, `purchase order` title), then the filename, then
/// "has a line-item table" = BoQ/CF.
fn classify(
    res: &ImportResult,
    grid: &Grid,
    by_name: Option<(FileKind, String)>,
) -> (FileKind, String) {
    let rows = || {
        grid.rows
            .iter()
            .map(|r| r.cells.iter().map(|c| norm(c)).collect::<Vec<_>>())
    };
    if rows().flatten().any(|c| {
        c.contains("spesifikasi yang dibutuhkan")
            || c.contains("spesifikasi yang diberikan")
            || c.contains("spesifikasi yang ditawarkan")
    }) {
        return (
            FileKind::Toc,
            "content: ToC header `Spesifikasi yang …`".into(),
        );
    }
    if rows().any(|r| is_nq_header(&r)) {
        return (
            FileKind::Nq,
            "content: NQ header `Item Qty Part# Description`".into(),
        );
    }
    // the title sits above the first table; terms text further down may mention a purchase order
    let top = grid
        .rows
        .iter()
        .position(detect::is_header)
        .unwrap_or(40)
        .min(40);
    if rows()
        .take(top)
        .flatten()
        .any(|c| c.contains("purchase order") || c.contains("pesanan pembelian"))
    {
        return (FileKind::Po, "content: `Purchase Order` title".into());
    }
    match by_name {
        // PO / spec / NQ / ToC names beat a generic table (POs and NQs hold tables too)
        Some(k) if k.0 != FileKind::Boq => k,
        _ if res.report.kept > 0 => (FileKind::Boq, "content: line-item table".into()),
        Some(k) => k,
        None => (FileKind::Other, "no line items".into()),
    }
}

/// `Item, Qty, Part#` in this order, then a cell holding `description`.
fn is_nq_header(cells: &[String]) -> bool {
    let mut want = ["item", "qty", "part#"].iter().peekable();
    let mut rest = cells.iter().filter(|c| !c.is_empty());
    for c in rest.by_ref() {
        if want.peek().is_some_and(|w| c == *w) {
            want.next();
            if want.peek().is_none() {
                break;
            }
        }
    }
    want.peek().is_none() && rest.any(|c| c.contains("description"))
}

/// Files this app writes: `<stem>_clean_v<N>.xlsx`, `<stem>_filled_v<N>.xlsx`, `*.map.json`.
/// ponytail: name-only; a renamed output is scanned like any other file.
fn is_own_output(name: &str) -> bool {
    let n = name.to_lowercase();
    if n == "map.json" || n.ends_with(".map.json") {
        return true;
    }
    let Some(stem) = n.strip_suffix(".xlsx") else {
        return false;
    };
    ["_clean_v", "_filled_v"].iter().any(|tag| {
        stem.rsplit_once(tag).is_some_and(|(head, v)| {
            !head.is_empty() && !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit())
        })
    })
}

fn kind_from_name(name: &str) -> Option<(FileKind, String)> {
    let stem = name
        .rsplit_once('.')
        .map_or(name, |(s, _)| s)
        .to_lowercase();
    let words: Vec<&str> = stem.split(|c: char| !c.is_ascii_alphanumeric()).collect();
    let has = |w: &str| words.contains(&w);
    let k = if stem.starts_with("nq") && stem[2..].starts_with(|c: char| c.is_ascii_digit()) {
        FileKind::Nq
    } else if has("toc") {
        FileKind::Toc
    } else if words
        .iter()
        .any(|w| w.starts_with("po") && w[2..].chars().all(|c| c.is_ascii_digit()))
    {
        FileKind::Po
    } else if ["rks", "kak", "tor", "spesifikasi", "spec", "spek"]
        .iter()
        .any(|w| has(w))
    {
        FileKind::TenderSpec
    } else if ["boq", "cf", "bom", "config"].iter().any(|w| has(w)) {
        FileKind::Boq
    } else {
        return None;
    };
    Some((k, "filename".into()))
}

fn summary(res: &ImportResult) -> Summary {
    let r = &res.report;
    Summary {
        format: res.format,
        units: r.units,
        items: r.kept,
        high: r.high,
        medium: r.medium,
        low: r.low,
        nodes: node_count(&res.items),
    }
}

/// Qty of the first configure-to-order server line, else of item 1 when it is a server/node
/// (the base model). `None` = ask the user.
pub fn node_count(items: &[Item]) -> Option<u32> {
    let lc = |i: &Item| i.description.to_lowercase();
    let cto = |d: &str| {
        d.contains("configure-to-order")
            || d.contains("configure to order")
            || d.split(|c: char| !c.is_ascii_alphanumeric())
                .any(|w| w == "cto")
    };
    let usable = |i: &&Item| i.confidence != Confidence::Low && i.qty > 0;
    items
        .iter()
        .filter(usable)
        .find(|i| cto(&lc(i)))
        .or_else(|| {
            items
                .first()
                .filter(usable)
                .filter(|i| ["server", "node"].iter().any(|w| lc(i).contains(w)))
        })
        .map(|i| i.qty)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nq_header_order() {
        let v = |s: &[&str]| s.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert!(is_nq_header(&v(&[
            "item",
            "qty",
            "part#",
            "",
            "description",
            "net price"
        ])));
        assert!(!is_nq_header(&v(&["qty", "item", "part#", "description"])));
        assert!(!is_nq_header(&v(&["item", "qty", "part#"])));
    }

    #[test]
    fn names() {
        let k = |n| kind_from_name(n).map(|x| x.0);
        assert_eq!(k("NQ10562611-01.pdf"), Some(FileKind::Nq));
        assert_eq!(k("ToC_Customer-GPU Server_rev3.xlsx"), Some(FileKind::Toc));
        assert_eq!(k("PO_021_vendor.pdf"), Some(FileKind::Po));
        assert_eq!(k("PO.494_signed.pdf"), Some(FileKind::Po));
        assert_eq!(k("RKS_Spesifikasi.pdf"), Some(FileKind::TenderSpec));
        assert_eq!(k("KPK_File_Storage_CF.xlsx"), Some(FileKind::Boq));
        assert_eq!(k("Power supply notes.xlsx"), None);
        assert_eq!(k("Report.pdf"), None);
    }

    #[test]
    fn own_outputs() {
        for n in [
            "BoQ_SYN-server_clean_v1.xlsx",
            "ToC_Customer-GPU Server_rev3_filled_v12.xlsx",
            "ToC_x_filled_v1.map.json",
            "map.json",
            "X_CLEAN_V2.XLSX",
        ] {
            assert!(is_own_output(n), "{n}");
        }
        for n in [
            "BoQ_clean.xlsx",
            "ToC_filled_vx.xlsx",
            "_clean_v1.xlsx",
            "BoQ_clean_v1.pdf",
            "ToC_rev3.xlsx",
            "notes.json",
        ] {
            assert!(!is_own_output(n), "{n}");
        }
    }
}
