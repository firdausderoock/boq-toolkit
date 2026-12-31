//! QuickSpecs library index: SKU rows with citations, cached per file by mtime + size.
//! Model-agnostic: rows are found by part-number shape and cell structure, never by page layout.

use crate::parse::{Component, Unit};
use crate::pdf_text;
use crate::rows::{platform, rows_in};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, UNIX_EPOCH};

pub const CACHE_FILE: &str = "quickspecs-index.json";
const CACHE_VERSION: u32 = 1;

/// One attribute read from a row description with the spec parser's units.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Attr {
    pub component: Component,
    pub attr: String,
    pub value: f64,
    pub unit: Unit,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    pub sku: String,
    pub description: String,
    /// Path relative to the library folder, `/`-separated.
    pub file: String,
    /// 1-based.
    pub page: u32,
    pub raw_line: String,
    /// Model + generation from the first page title, e.g. `DL385 Gen11`; the file stem when none is found.
    pub platform: String,
    pub attrs: Vec<Attr>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PageRef {
    pub file: String,
    pub page: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileInfo {
    pub file: String,
    pub platform: String,
    pub pages: u32,
    pub rows: usize,
    /// Whole-file failure (bad PDF, password); its pages are not counted.
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IndexReport {
    pub files: usize,
    pub pages: usize,
    pub rows: usize,
    pub unreadable_pages: Vec<PageRef>,
    pub ms: u64,
    /// Files read this run; the rest came from the cache.
    pub reindexed: usize,
    pub file_info: Vec<FileInfo>,
}

pub struct Library {
    pub rows: Vec<Row>,
    pub report: IndexReport,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    mtime_ns: u64,
    size: u64,
    platform: String,
    pages: u32,
    unreadable: Vec<u32>,
    error: Option<String>,
    rows: Vec<Row>,
}

#[derive(Serialize, Deserialize, Default)]
struct Cache {
    version: u32,
    files: BTreeMap<String, Entry>,
}

/// Indexes every `*.pdf` under `dir` (recursive). Reads only files whose mtime or size changed since the
/// cache in `cache_dir` was written; drops entries for files that are gone. Source files are never written.
pub fn index_library(dir: &Path, cache_dir: &Path) -> std::io::Result<Library> {
    index_library_with(dir, cache_dir, |_, _| {})
}

/// `index_library` that calls `progress(done, total)` before each file and once at the end.
pub fn index_library_with(
    dir: &Path,
    cache_dir: &Path,
    mut progress: impl FnMut(usize, usize),
) -> std::io::Result<Library> {
    let t0 = Instant::now();
    let mut pdfs = Vec::new();
    find_pdfs(dir, &mut pdfs)?;
    pdfs.sort();
    let cache_path = cache_dir.join(CACHE_FILE);
    // a missing, corrupt or older-format cache means a full re-index
    let mut old = std::fs::read(&cache_path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Cache>(&b).ok())
        .filter(|c| c.version == CACHE_VERSION)
        .unwrap_or_default()
        .files;
    let mut cache = Cache {
        version: CACHE_VERSION,
        files: BTreeMap::new(),
    };
    let mut reindexed = 0;
    let total = pdfs.len();
    for (done, p) in pdfs.into_iter().enumerate() {
        progress(done, total);
        let meta = std::fs::metadata(&p)?;
        let ns = meta
            .modified()?
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let mtime_ns = u64::try_from(ns).unwrap_or(u64::MAX);
        let key = rel(dir, &p);
        let e = match old.remove(&key) {
            Some(e) if e.mtime_ns == mtime_ns && e.size == meta.len() => e,
            _ => {
                reindexed += 1;
                index_file(&p, &key, mtime_ns, meta.len())
            }
        };
        cache.files.insert(key, e);
    }
    progress(total, total);
    std::fs::create_dir_all(cache_dir)?;
    let tmp = cache_path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec(&cache)?)?;
    std::fs::rename(&tmp, &cache_path)?;

    let mut rows = Vec::new();
    let (mut pages, mut unreadable_pages, mut file_info) = (0, Vec::new(), Vec::new());
    for (file, e) in cache.files {
        pages += e.pages as usize;
        unreadable_pages.extend(e.unreadable.iter().map(|&page| PageRef {
            file: file.clone(),
            page,
        }));
        file_info.push(FileInfo {
            file,
            platform: e.platform,
            pages: e.pages,
            rows: e.rows.len(),
            error: e.error,
        });
        rows.extend(e.rows);
    }
    let report = IndexReport {
        files: file_info.len(),
        pages,
        rows: rows.len(),
        unreadable_pages,
        ms: u64::try_from(t0.elapsed().as_millis()).unwrap_or(u64::MAX),
        reindexed,
        file_info,
    };
    Ok(Library { rows, report })
}

fn find_pdfs(dir: &Path, out: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let p = e?.path();
        let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            find_pdfs(&p, out)?;
        } else if p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pdf")) {
            out.push(p);
        }
    }
    Ok(())
}

fn rel(dir: &Path, p: &Path) -> String {
    let r = p.strip_prefix(dir).unwrap_or(p);
    r.iter()
        .map(|s| s.to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn index_file(path: &Path, key: &str, mtime_ns: u64, size: u64) -> Entry {
    let stem = path
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();
    let mut e = Entry {
        mtime_ns,
        size,
        platform: stem,
        pages: 0,
        unreadable: vec![],
        error: None,
        rows: vec![],
    };
    let pages = match pdf_text::pages(path) {
        Ok(p) => p,
        Err(err) => {
            e.error = Some(err);
            return e;
        }
    };
    e.pages = u32::try_from(pages.len()).unwrap_or(u32::MAX);
    if let Some(p) = pages.iter().flatten().next().and_then(|l| platform(l)) {
        e.platform = p;
    }
    for (n, page) in (1..).zip(&pages) {
        match page {
            None => e.unreadable.push(n),
            Some(lines) => {
                for cells in lines {
                    rows_in(cells, key, n, &e.platform, &mut e.rows);
                }
            }
        }
    }
    e
}
