//! Spec Translator commands. Like the deal flow, paths stay here: the UI gets labels only.

use crate::{label, read_recent, remember, worker};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use spec_match::{Library, Matches};
use std::{
    collections::BTreeSet,
    hash::{Hash, Hasher},
    io::Write,
    path::PathBuf,
    process::{Command, Stdio},
    sync::{Arc, Mutex},
};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use tauri_plugin_dialog::DialogExt;

const RECENT_LIBS: &str = "recent-spec-libraries.json";
const TOP_N: usize = 3;
const MAX_INPUT: u64 = 100 << 20;

#[derive(Default)]
pub struct SpecState(Mutex<SpecSession>);

#[derive(Default)]
struct SpecSession {
    folder: Option<PathBuf>,
    library: Option<Arc<Library>>,
    matches: Option<Matches>,
}

fn with_spec<T>(app: &AppHandle, f: impl FnOnce(&mut SpecSession) -> Result<T>) -> Result<T> {
    let shared = app.state::<SpecState>();
    let mut s = shared
        .0
        .lock()
        .map_err(|_| anyhow::anyhow!("session unavailable"))?;
    f(&mut s)
}

#[derive(Serialize)]
pub struct IndexStatus {
    folder: String,
    files: usize,
    pages: usize,
    rows: usize,
    unreadable_pages: Vec<String>,
    ms: u64,
    reindexed: usize,
    platforms: Vec<String>,
    file_errors: Vec<String>,
    warning: Option<String>,
}

#[derive(Serialize, Clone)]
struct Progress {
    done: usize,
    total: usize,
}

#[tauri::command]
pub async fn spec_recent(app: AppHandle) -> Result<Vec<String>, String> {
    worker(move || {
        Ok(read_recent(&app, RECENT_LIBS)
            .iter()
            .map(|p| label(p))
            .collect())
    })
    .await
}

#[tauri::command]
pub async fn spec_index(
    app: AppHandle,
    window: WebviewWindow,
    source: String,
    index: Option<usize>,
) -> Result<Option<IndexStatus>, String> {
    worker(move || {
        let folder = match source.as_str() {
            "picker" => match app
                .dialog()
                .file()
                .set_parent(&window)
                .blocking_pick_folder()
            {
                Some(p) => p.into_path()?,
                None => return Ok(None),
            },
            "recent" => read_recent(&app, RECENT_LIBS)
                .get(index.context("no recent library selected")?)
                .cloned()
                .context("recent library no longer listed")?,
            "current" => with_spec(&app, |s| {
                s.folder.clone().context("choose a library folder")
            })?,
            _ => anyhow::bail!("invalid library source"),
        };
        let folder = folder.canonicalize().context("folder no longer exists")?;
        ensure!(folder.is_dir(), "choose a folder, not a file");
        // One cache per library folder, so switching libraries does not re-read every PDF.
        // ponytail: DefaultHasher may change across Rust releases; the cost is one full re-index.
        let mut h = std::hash::DefaultHasher::new();
        folder.hash(&mut h);
        let cache = app
            .path()
            .app_data_dir()?
            .join("spec-index")
            .join(format!("{:016x}", h.finish()));
        let lib = spec_match::index_library_with(&folder, &cache, |done, total| {
            let _ = app.emit("spec-progress", Progress { done, total });
        })
        .context("cannot index the library")?;
        let r = &lib.report;
        let status = IndexStatus {
            folder: label(&folder),
            files: r.files,
            pages: r.pages,
            rows: r.rows,
            unreadable_pages: r
                .unreadable_pages
                .iter()
                .map(|p| format!("{} p.{}", p.file, p.page))
                .collect(),
            ms: r.ms,
            reindexed: r.reindexed,
            platforms: r
                .file_info
                .iter()
                .filter(|f| f.error.is_none())
                .map(|f| f.platform.clone())
                .collect::<BTreeSet<_>>()
                .into_iter()
                .collect(),
            file_errors: r
                .file_info
                .iter()
                .filter_map(|f| Some(format!("{}: {}", f.file, f.error.as_ref()?)))
                .collect(),
            warning: remember(&app, RECENT_LIBS, &folder)
                .err()
                .map(|_| "Could not save recent library.".into()),
        };
        with_spec(&app, |s| {
            *s = SpecSession {
                folder: Some(folder),
                library: Some(Arc::new(lib)),
                matches: None,
            };
            Ok(())
        })?;
        Ok(Some(status))
    })
    .await
}

#[tauri::command]
pub async fn spec_query(
    app: AppHandle,
    text: String,
    platforms: Vec<String>,
) -> Result<Matches, String> {
    worker(move || {
        ensure!(text.len() as u64 <= MAX_INPUT, "spec text is too long");
        let lib = with_spec(&app, |s| {
            s.library
                .clone()
                .context("index a QuickSpecs library first")
        })?;
        let lines = spec_match::parse(&text);
        let filter: Vec<&str> = platforms.iter().map(String::as_str).collect();
        let m = spec_match::match_lines(&lines, &lib, &filter, TOP_N);
        with_spec(&app, |s| {
            // a re-index while this query ran makes it stale
            ensure!(
                s.library.as_ref().is_some_and(|l| Arc::ptr_eq(l, &lib)),
                "library changed: run the query again"
            );
            s.matches = Some(m.clone());
            Ok(())
        })?;
        Ok(m)
    })
    .await
}

#[derive(Serialize)]
pub struct Loaded {
    name: String,
    text: String,
}

#[tauri::command]
pub async fn spec_load_file(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<Loaded>, String> {
    worker(move || {
        let Some(p) = app
            .dialog()
            .file()
            .set_parent(&window)
            .add_filter(
                "Spec document",
                &["docx", "pdf", "xlsx", "xls", "xlsb", "ods", "csv"],
            )
            .blocking_pick_file()
        else {
            return Ok(None);
        };
        let p = p.into_path()?;
        ensure!(
            p.metadata()?.len() <= MAX_INPUT,
            "file is larger than 100 MB"
        );
        let lines = boq_core::import::text_lines(&p)?;
        ensure!(!lines.is_empty(), "no text found in {}", label(&p));
        Ok(Some(Loaded {
            name: label(&p),
            text: lines.join("\n"),
        }))
    })
    .await
}

fn pbcopy(text: &str) -> Result<()> {
    let mut child = Command::new("/usr/bin/pbcopy")
        .stdin(Stdio::piped())
        .spawn()?;
    child
        .stdin
        .take()
        .context("clipboard unavailable")?
        .write_all(text.as_bytes())?;
    ensure!(child.wait()?.success(), "could not copy to the clipboard");
    Ok(())
}

#[tauri::command]
pub async fn copy_text(text: String) -> Result<(), String> {
    worker(move || pbcopy(&text)).await
}

#[tauri::command]
pub async fn spec_copy_tsv(app: AppHandle) -> Result<usize, String> {
    worker(move || {
        let tsv = with_spec(&app, |s| {
            Ok(spec_match::to_tsv(
                s.matches.as_ref().context("run a query first")?,
            ))
        })?;
        pbcopy(&tsv)?;
        Ok(tsv.lines().count().saturating_sub(1))
    })
    .await
}

/// Returns the written file name (`<name>_vN.xlsx`), or `None` when the dialog was cancelled.
#[tauri::command]
pub async fn spec_save_xlsx(
    app: AppHandle,
    window: WebviewWindow,
) -> Result<Option<String>, String> {
    worker(move || {
        let m = with_spec(&app, |s| s.matches.clone().context("run a query first"))?;
        let Some(p) = app
            .dialog()
            .file()
            .set_parent(&window)
            .set_file_name("spec-match.xlsx")
            .add_filter("Excel workbook", &["xlsx"])
            .blocking_save_file()
        else {
            return Ok(None);
        };
        let written = spec_match::to_xlsx(&m, &p.into_path()?)?;
        Ok(Some(label(&written)))
    })
    .await
}
