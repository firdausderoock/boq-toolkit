mod deal;
mod preview;
mod spec;
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, ensure};
use boq_core::toc::Mapping;
use deal::{FileRow, Options, Output, Work};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
};
use tauri::{
    AppHandle, DragDropEvent, Emitter, Manager, WebviewWindow, WindowEvent,
    async_runtime::spawn_blocking,
};
use tauri_plugin_dialog::DialogExt;

#[derive(Default)]
struct State(Mutex<Session>);

#[derive(Default)]
struct Session {
    dropped: Option<PathBuf>,
    root: Option<PathBuf>,
    files: Vec<Option<PathBuf>>,
    work: Option<Prepared>,
    outputs: Vec<PathBuf>,
}

#[derive(Clone)]
struct Prepared {
    data: Arc<Work>,
    boq: PathBuf,
    template: Option<PathBuf>,
    template_stamp: Option<(u64, std::time::SystemTime)>,
}

fn stamp(path: &Path) -> Result<(u64, std::time::SystemTime)> {
    let m = path.metadata()?;
    Ok((m.len(), m.modified()?))
}

fn with_state<T>(app: &AppHandle, f: impl FnOnce(&mut Session) -> Result<T>) -> Result<T> {
    let shared = app.state::<State>();
    let mut state = shared
        .0
        .lock()
        .map_err(|_| anyhow::anyhow!("session unavailable"))?;
    f(&mut state)
}

async fn worker<T: Send + 'static>(
    f: impl FnOnce() -> Result<T> + Send + 'static,
) -> Result<T, String> {
    spawn_blocking(f)
        .await
        .map_err(|_| "background task stopped".to_owned())?
        .map_err(|e| format!("{e:#}"))
}

const RECENT: &str = "recent-folders.json";

fn data_file(app: &AppHandle, name: &str) -> Result<PathBuf> {
    Ok(app.path().app_data_dir()?.join(name))
}

fn read_recent(app: &AppHandle, name: &str) -> Vec<PathBuf> {
    data_file(app, name)
        .ok()
        .and_then(|p| fs::read(p).ok())
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn label(p: &Path) -> String {
    p.file_name()
        .unwrap_or(p.as_os_str())
        .to_string_lossy()
        .into_owned()
}

fn remember(app: &AppHandle, name: &str, folder: &Path) -> Result<()> {
    let p = data_file(app, name)?;
    // Selecting the app data directory must not turn preferences into a deal-folder write.
    let dir = p.parent().context("app data directory missing")?;
    if dir.starts_with(folder) {
        return Ok(());
    }
    let mut recent = read_recent(app, name);
    recent.retain(|r| r != folder);
    recent.insert(0, folder.to_owned());
    recent.truncate(5);
    fs::create_dir_all(dir)?;
    let tmp = p.with_extension("tmp");
    fs::write(&tmp, serde_json::to_vec(&recent)?)?;
    fs::rename(tmp, p)?;
    Ok(())
}

#[tauri::command]
async fn recent(app: AppHandle) -> Result<Vec<String>, String> {
    worker(move || Ok(read_recent(&app, RECENT).iter().map(|p| label(p)).collect())).await
}

#[derive(Serialize)]
struct Scanned {
    folder: String,
    files: Vec<FileRow>,
    warning: Option<String>,
}

#[tauri::command]
async fn scan_folder(
    app: AppHandle,
    window: WebviewWindow,
    source: String,
    index: Option<usize>,
    deep: bool,
) -> Result<Option<Scanned>, String> {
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
            "recent" => read_recent(&app, RECENT)
                .get(index.context("no recent folder selected")?)
                .cloned()
                .context("recent folder no longer listed")?,
            "drop" => with_state(&app, |state| {
                state.dropped.take().context("drop one folder")
            })?,
            "current" => with_state(&app, |state| state.root.clone().context("choose a folder"))?,
            _ => anyhow::bail!("invalid folder source"),
        };
        let folder = folder.canonicalize().context("folder no longer exists")?;
        ensure!(folder.is_dir(), "choose a folder, not a file");
        let files = deal::scan(&folder, deep)?;
        let paths = files
            .iter()
            .map(|f| (!f.unreadable).then(|| folder.join(&f.name)))
            .collect();
        with_state(&app, |state| {
            *state = Session {
                root: Some(folder.clone()),
                files: paths,
                ..Session::default()
            };
            Ok(())
        })?;
        let warning = remember(&app, RECENT, &folder)
            .err()
            .map(|_| "Could not save recent folder.".into());
        Ok(Some(Scanned {
            folder: label(&folder),
            files,
            warning,
        }))
    })
    .await
}

#[tauri::command]
async fn prepare(app: AppHandle, options: Options) -> Result<ArcResponse, String> {
    worker(move || {
        let (root, boq, template) = with_state(&app, |state| {
            let root = state.root.clone().context("choose a folder first")?;
            let path = |id| {
                state
                    .files
                    .get(id)
                    .cloned()
                    .flatten()
                    .context("input was not found in this scan")
            };
            Ok((root, path(options.boq)?, options.toc.map(path).transpose()?))
        })?;
        let boq = deal::checked_path(&root, &boq)?;
        let template = template
            .as_deref()
            .map(|p| deal::checked_path(&root, p))
            .transpose()?;
        let template_stamp = template.as_deref().map(stamp).transpose()?;
        let data = Arc::new(deal::prepare(&boq, template.as_deref(), options)?);
        with_state(&app, |state| {
            ensure!(
                state.root.as_ref() == Some(&root),
                "folder changed: scan again"
            );
            state.work = Some(Prepared {
                data: data.clone(),
                boq,
                template,
                template_stamp,
            });
            state.outputs.clear();
            Ok(())
        })?;
        Ok(ArcResponse(data))
    })
    .await
}

struct ArcResponse(Arc<Work>);
impl Serialize for ArcResponse {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.0.as_ref().serialize(serializer)
    }
}

fn current(app: &AppHandle, mapping: &Mapping) -> Result<Prepared> {
    let (root, work) = with_state(app, |state| {
        Ok((
            state.root.clone().context("no deal folder")?,
            state.work.clone().context("choose outputs first")?,
        ))
    })?;
    deal::checked_path(&root, &work.boq)?;
    if let Some(t) = &work.template {
        deal::checked_path(&root, t)?;
        ensure!(
            Some(stamp(t)?) == work.template_stamp,
            "template changed: return to Choose outputs"
        );
    }
    ensure!(
        mapping.nodes == work.data.mapping.nodes,
        "node count changed: return to Choose outputs"
    );
    Ok(work)
}

#[tauri::command]
async fn preview_sheets(app: AppHandle, mapping: Mapping) -> Result<Vec<preview::Sheet>, String> {
    worker(move || {
        let w = current(&app, &mapping)?;
        preview::render(&w.data, w.template.as_deref(), &mapping)
    })
    .await
}

#[tauri::command]
async fn export_files(app: AppHandle, mapping: Mapping) -> Result<Vec<Output>, String> {
    worker(move || {
        let w = current(&app, &mapping)?;
        let (outputs, paths) = deal::export(&w.boq, w.template.as_deref(), &w.data, &mapping);
        with_state(&app, |state| {
            state.outputs = paths;
            Ok(())
        })?;
        Ok(outputs)
    })
    .await
}

#[tauri::command]
async fn show_in_finder(app: AppHandle) -> Result<(), String> {
    worker(move || {
        let path = with_state(&app, |state| {
            state.outputs.last().cloned().context("no exported file")
        })?;
        let status = std::process::Command::new("/usr/bin/open")
            .arg("-R")
            .arg(path)
            .status()?;
        ensure!(
            status.success(),
            "Finder could not reveal the exported file"
        );
        Ok(())
    })
    .await
}

fn main() {
    tauri::Builder::default()
        .manage(State::default())
        .manage(spec::SpecState::default())
        .plugin(tauri_plugin_dialog::init())
        .on_window_event(|window, event| {
            let app = window.app_handle();
            if let WindowEvent::DragDrop(DragDropEvent::Drop { paths, .. }) = event {
                let _ = with_state(app, |s| {
                    s.dropped = (paths.len() == 1).then(|| paths[0].clone());
                    Ok(())
                });
                let _ = window.emit("deal-dropped", ());
            }
        })
        .invoke_handler(tauri::generate_handler![
            recent,
            scan_folder,
            prepare,
            preview_sheets,
            export_files,
            show_in_finder,
            spec::spec_recent,
            spec::spec_index,
            spec::spec_query,
            spec::spec_load_file,
            spec::spec_copy_tsv,
            spec::copy_text,
            spec::spec_save_xlsx
        ])
        .run(tauri::generate_context!())
        .expect("BoQ Toolkit failed to start");
}
