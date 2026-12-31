//! Match results as a plain table: Excel-pasteable TSV, or an XLSX with headers at B5.
//! No prices: rows carry none, and no column is added for them.

use crate::matcher::{Candidate, MatchResult, Matches, Verdict, name, unit};
use crate::parse::{Constraint, Op};
use anyhow::{Context, Result, anyhow, bail};
use boq_core::clean::write_new;
use std::path::{Path, PathBuf};
use umya_spreadsheet::writer;

pub const HEADERS: [&str; 8] = [
    "Spec line",
    "Parsed constraint",
    "Platform",
    "SKU",
    "Description",
    "Verdict",
    "Source (file p.N)",
    "Source line",
];

/// One row per Meets candidate, one per near-miss or Unverified result. Tabs and line breaks become spaces.
pub fn table(m: &Matches) -> Vec<[String; 8]> {
    let mut out = Vec::new();
    for r in &m.results {
        let row = |cand: Option<&Candidate>, verdict: String| {
            let c = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
            let (sku, desc, src, line) = cand.map_or_else(Default::default, |k| {
                let ct = &k.citation;
                (
                    k.sku.clone(),
                    k.description.clone(),
                    format!("{} p.{}", ct.file(), ct.page()),
                    ct.raw_line().to_string(),
                )
            });
            [
                c(&r.line),
                c(&constraint(r)),
                c(r.platform.as_deref().unwrap_or("")),
                c(&sku),
                c(&desc),
                c(&verdict),
                c(&src),
                c(&line),
            ]
        };
        match &r.verdict {
            Verdict::Meets { best, more } => out.extend(
                std::iter::once(best)
                    .chain(more)
                    .map(|k| row(Some(k), "Meets".into())),
            ),
            Verdict::CannotMeet { near_miss } => {
                out.push(row(Some(near_miss), "Cannot meet (nearest shown)".into()))
            }
            Verdict::Unverified { reason } => out.push(row(None, format!("Unverified: {reason}"))),
        }
    }
    out
}

/// `memory capacity >= 512 GB (setara OK)`; empty when the line was not parsed.
fn constraint(r: &MatchResult) -> String {
    let Some(c) = &r.constraint else {
        return String::new();
    };
    let Constraint { value: v, .. } = c;
    let rel = match c.op {
        Op::Ge => format!(">= {v}"),
        Op::Le => format!("<= {v}"),
        Op::Eq => format!("= {v}"),
        Op::Range => format!("{v}-{}", c.value_hi.unwrap_or(*v)),
    };
    let setara = if r.equivalent_ok { " (setara OK)" } else { "" };
    format!(
        "{} {} {rel} {}{setara}",
        name(c.component),
        c.attr,
        unit(c.unit)
    )
}

/// Header line + rows, tab-separated, `\n` line ends. A cell starting with `= + - @` gets a leading `'`
/// so Excel pastes it as text, not a formula.
pub fn to_tsv(m: &Matches) -> String {
    let guard = |s: &str| {
        if s.starts_with(['=', '+', '-', '@']) {
            format!("'{s}")
        } else {
            s.to_string()
        }
    };
    let mut out = HEADERS.join("\t");
    for r in table(m) {
        out.push('\n');
        out.push_str(&r.iter().map(|s| guard(s)).collect::<Vec<_>>().join("\t"));
    }
    out.push('\n');
    out
}

/// Writes `<stem>_v<N>.xlsx` next to `path` (first free N; `path` itself is never written) and returns it.
/// Sheet `Spec match`: searched files at B2, headers at B5, data from B6, plain cells.
/// The bytes go to a temp file first, then a hard link claims the name, which fails if it exists:
/// no partial file under the final name, and no overwrite.
pub fn to_xlsx(m: &Matches, path: &Path) -> Result<PathBuf> {
    let mut wb = umya_spreadsheet::new_file();
    let ws = wb.sheet_mut(0).map_err(|e| anyhow!("{e}"))?;
    ws.set_name("Spec match");
    ws.cell_mut((2, 2))
        .set_value_string(format!("Searched files: {}", m.searched_files.join(", ")));
    for (r, cells) in (5u32..).zip(std::iter::once(HEADERS.map(String::from)).chain(table(m))) {
        for (c, v) in (2u32..).zip(cells) {
            ws.cell_mut((c, r)).set_value_string(v);
        }
    }
    for (col, w) in [
        ("B", 50.0),
        ("C", 36.0),
        ("D", 14.0),
        ("E", 14.0),
        ("F", 50.0),
        ("G", 30.0),
        ("H", 24.0),
        ("I", 60.0),
    ] {
        ws.column_dimension_mut(col).set_width(w);
    }
    let mut buf = Vec::new();
    writer::xlsx::write_writer(&wb, &mut buf).map_err(|e| anyhow!("umya write: {e}"))?;

    let stem = path
        .file_stem()
        .ok_or_else(|| anyhow!("{} has no file name", path.display()))?
        .to_string_lossy();
    let dir = path
        .parent()
        .filter(|d| !d.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let tmp = dir.join(format!(".{stem}.{}.tmp", std::process::id()));
    let _ = std::fs::remove_file(&tmp);
    write_new(&tmp, &buf)?.ok_or_else(|| anyhow!("{} exists", tmp.display()))?;
    let res = (1..=999)
        .map(|n| dir.join(format!("{stem}_v{n}.xlsx")))
        .find_map(|p| match std::fs::hard_link(&tmp, &p) {
            Ok(()) => Some(Ok(p)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => None,
            Err(e) => Some(Err(e).with_context(|| format!("cannot create {}", p.display()))),
        });
    let _ = std::fs::remove_file(&tmp);
    match res {
        Some(r) => r,
        None => bail!("999 versions of {stem} already exist in {}", dir.display()),
    }
}
