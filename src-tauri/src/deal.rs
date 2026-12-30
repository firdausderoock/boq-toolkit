use anyhow::{Context, Result, bail, ensure};
use boq_core::{
    FileKind,
    detect::Item,
    scan::{Summary, node_count, scan_file},
    toc::{self, Mapping, Template, TocReport},
};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
};

pub const MAX_BYTES: u64 = 100 << 20;

#[derive(Serialize)]
pub struct FileRow {
    pub name: String,
    kind: FileKind,
    reason: String,
    pub unreadable: bool,
    error: Option<String>,
    default_selected: bool,
    summary: Option<Summary>,
    requirements: Option<usize>,
    lock: bool,
}

fn relative(root: &Path, file: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .display()
        .to_string()
}

pub fn checked_path(root: &Path, file: &Path) -> Result<PathBuf> {
    let actual = file.canonicalize().context("source no longer exists")?;
    ensure!(
        actual == file && actual.starts_with(root) && actual.is_file(),
        "source moved or is not a regular file in the deal folder"
    );
    ensure!(actual.metadata()?.len() <= MAX_BYTES, "file exceeds 100 MB");
    Ok(actual)
}

fn scan_entry(root: &Path, path: &Path) -> FileRow {
    let base = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or_default();
    let lock = base.starts_with("~$");
    let tender_pdf = path
        .extension()
        .is_some_and(|s| s.eq_ignore_ascii_case("pdf"))
        && base
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .any(|word| {
                ["rks", "kak", "tor", "spesifikasi", "spec", "spek"]
                    .iter()
                    .any(|kind| word.eq_ignore_ascii_case(kind))
            });
    let mut result = FileRow {
        name: relative(root, path),
        kind: FileKind::Other,
        reason: "ignored".into(),
        unreadable: lock,
        error: None,
        default_selected: false,
        summary: None,
        requirements: None,
        lock,
    };
    if lock {
        return result;
    }
    if tender_pdf {
        result.kind = FileKind::TenderSpec;
        result.reason = "not read in v1".into();
        return result;
    }
    if let Err(e) = checked_path(root, path) {
        result.unreadable = true;
        result.error = Some(e.to_string());
        return result;
    }
    let found = scan_file(root, path);
    result.kind = found.kind;
    result.reason = found.reason;
    result.unreadable = found.unreadable;
    result.error = found.error;
    result.default_selected = found.default_selected;
    result.summary = found.summary;
    if result.kind == FileKind::Toc && !result.unreadable {
        match toc::parse_template(path) {
            Ok(t) => result.requirements = Some(t.requirements.len()),
            Err(e) => {
                result.error = Some(e.to_string());
                result.unreadable = true;
                result.default_selected = false;
            }
        }
    }
    result
}

pub fn scan(folder: &Path, include_subfolders: bool) -> Result<Vec<FileRow>> {
    fn list(root: &Path, dir: &Path, deep: bool, out: &mut Vec<FileRow>) -> Result<()> {
        for entry in fs::read_dir(dir)
            .with_context(|| format!("can't read folder {}", relative(root, dir)))?
        {
            let entry = entry?;
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() && deep && !entry.file_name().to_string_lossy().starts_with("~$") {
                list(root, &entry.path(), false, out)?;
            } else if kind.is_file() {
                out.push(scan_entry(root, &entry.path()));
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    list(folder, folder, include_subfolders, &mut out)?;
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

#[derive(Deserialize, Clone, Copy)]
pub struct Options {
    pub boq: usize,
    pub clean: bool,
    pub toc: Option<usize>,
    pub nodes: Option<u32>,
}

#[derive(Serialize)]
pub struct Work {
    pub items: Vec<Item>,
    pub template: Option<Template>,
    pub mapping: Mapping,
    pub clean: bool,
}

pub fn prepare(boq: &Path, template: Option<&Path>, options: Options) -> Result<Work> {
    ensure!(options.clean || template.is_some(), "choose an output");
    if let Some(t) = template {
        ensure!(t != boq, "choose different files for BoQ and ToC");
    }
    let result = boq_core::import(boq)?;
    ensure!(!result.items.is_empty(), "no line items in source BoQ");
    if let Some(i) = result
        .items
        .iter()
        .find(|i| i.confidence == boq_core::detect::Confidence::Low)
    {
        bail!(
            "Low row at {} row {}: fix the source before export",
            i.source.file,
            i.source.row
        );
    }
    let template = template.map(toc::parse_template).transpose()?;
    let nodes = options.nodes.or_else(|| node_count(&result.items));
    if let Some(t) = &template {
        let needs_nodes =
            t.cols.jumlah.is_some() || t.boq_cols.iter().any(|c| c.role == toc::BoqRole::PerUnit);
        ensure!(
            !needs_nodes || nodes.is_some_and(|n| n > 0),
            "enter a positive node count for Jumlah / Qty Per-Unit"
        );
    }
    let mapping = template.as_ref().map_or(
        Mapping {
            nodes,
            requirements: Vec::new(),
        },
        |t| Mapping::init(t, &result.items, nodes, None),
    );
    Ok(Work {
        items: result.items,
        template,
        mapping,
        clean: options.clean,
    })
}

#[derive(Serialize)]
pub struct Output {
    kind: &'static str,
    file: Option<String>,
    rows: usize,
    report: Option<TocReport>,
    error: Option<String>,
}

pub fn export(
    boq: &Path,
    template: Option<&Path>,
    work: &Work,
    mapping: &Mapping,
) -> (Vec<Output>, Vec<PathBuf>) {
    let mut outputs = Vec::new();
    let mut paths = Vec::new();
    let mut add = |kind, result: Result<(PathBuf, Option<TocReport>)>| {
        let mut output = Output {
            kind,
            file: None,
            rows: work.items.len(),
            report: None,
            error: None,
        };
        match result {
            Ok((path, report)) => {
                output.file = path.file_name().map(|n| n.to_string_lossy().into_owned());
                output.report = report;
                paths.push(path);
            }
            Err(e) => output.error = Some(format!("{e:#}")),
        }
        outputs.push(output);
    };
    if work.clean {
        add(
            "Clean BoQ",
            boq_core::export_clean(&work.items, boq, None).map(|path| (path, None)),
        );
    }
    if let Some(t) = template {
        add(
            "ToC",
            toc::export_toc(t, &work.items, mapping, None)
                .map(|(path, report)| (path, Some(report))),
        );
    }
    (outputs, paths)
}
