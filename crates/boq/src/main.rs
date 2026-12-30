use anyhow::Result;
use boq_core::spike;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "boq", version, about = "BoQ Toolkit CLI")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Edit a copy of each workbook with umya and diff structure vs the original.
    /// Inputs are only read; outputs go to OUT_DIR as out-<n>.xlsx.
    SpikeRoundtrip {
        out_dir: PathBuf,
        inputs: Vec<PathBuf>,
        /// Full JSON diff (contains cell refs/values: keep out of the repo)
        #[arg(long)]
        json: bool,
    },
    /// List and classify the files in a deal folder (read-only).
    Scan {
        folder: PathBuf,
        /// Do not read the first level of subfolders
        #[arg(long)]
        no_subfolders: bool,
        #[arg(long)]
        json: bool,
    },
    /// Write a clean BoQ (Product # | Qty | Product Description at B5) from FILE.
    /// Default output: <stem>_clean_v<N>.xlsx next to FILE (never overwrites).
    /// Refuses when any row is Low confidence.
    Clean {
        file: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Write suggested ToC evidence mapping JSON. Existing OUT keeps confirmed choices.
    TocMapInit {
        #[arg(long)]
        template: PathBuf,
        #[arg(long)]
        boq: PathBuf,
        #[arg(long, default_value = "map.json")]
        out: PathBuf,
    },
    /// Fill a side-by-side ToC template from a BoQ and a mapping JSON.
    /// Default output: <template stem>_filled_v<N>.xlsx next to the template (never overwrites),
    /// plus <output stem>.map.json. Refuses when any BoQ row is Low confidence.
    Toc {
        #[arg(long)]
        template: PathBuf,
        #[arg(long)]
        boq: PathBuf,
        #[arg(long)]
        map: PathBuf,
        #[arg(long)]
        out: Option<PathBuf>,
        /// Full report as JSON
        #[arg(long)]
        json: bool,
    },
    /// Debug: render chosen BoQ rows (1-based) as a price-free PNG table.
    TocPng {
        #[arg(long)]
        boq: PathBuf,
        #[arg(long, value_delimiter = ',', required = true)]
        rows: Vec<u32>,
        #[arg(long)]
        out: PathBuf,
    },
    /// Read line items (part no, qty, description) from xlsx/xls/xlsb/ods/csv/docx/pdf.
    /// Exit code 2 if any file failed or any row is Low confidence.
    Import {
        #[arg(required = true)]
        files: Vec<PathBuf>,
        /// Full JSON (items + report) on stdout
        #[arg(long)]
        json: bool,
    },
}

fn import_cmd(files: &[PathBuf], json: bool) -> Result<bool> {
    let mut ok = true;
    let mut all = Vec::new();
    for f in files {
        match boq_core::import(f) {
            Ok(r) => {
                ok &= r.report.low == 0;
                if !json {
                    let rep = &r.report;
                    println!(
                        "{}: {:?}, {} table(s), {} item(s) [High {} / Medium {} / Low {}], {} dropped",
                        r.file,
                        r.format,
                        rep.tables.len(),
                        rep.kept,
                        rep.high,
                        rep.medium,
                        rep.low,
                        rep.dropped
                    );
                    for s in &rep.hidden_sheets {
                        println!("  hidden sheet skipped: {s}");
                    }
                    for n in &rep.notes {
                        println!("  note: {n}");
                    }
                    for t in &rep.tables {
                        println!(
                            "  table {} (part {}, qty {}, desc {}): {} items, {} labels, {} dropped",
                            t.location,
                            t.part_col,
                            t.qty_col,
                            t.desc_col,
                            t.items,
                            t.labels.len(),
                            t.dropped.len()
                        );
                        for d in &t.dropped {
                            println!("    dropped {}: {} [{}]", d.at, d.reason, d.text);
                        }
                    }
                    for it in &r.items {
                        let src = it.source.sheet.clone().unwrap_or_else(|| {
                            it.source.page.map_or_else(String::new, |p| format!("p{p}"))
                        });
                        println!(
                            "  {:<6?} {:<14} {:>5}  {}  ({src}:{}){}",
                            it.confidence,
                            it.part_no,
                            it.qty,
                            it.description,
                            it.source.row,
                            if it.reasons.is_empty() {
                                String::new()
                            } else {
                                format!(" {}", it.reasons.join("; "))
                            }
                        );
                    }
                }
                all.push(serde_json::to_value(&r)?);
            }
            Err(e) => {
                ok = false;
                let name = f.display().to_string();
                if !json {
                    println!("{name}: ERROR {e:#}");
                }
                all.push(serde_json::json!({ "file": name, "error": format!("{e:#}") }));
            }
        }
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&all)?);
    }
    Ok(ok)
}

fn main() -> Result<()> {
    match Cli::parse().cmd {
        Cmd::SpikeRoundtrip {
            out_dir,
            inputs,
            json,
        } => {
            std::fs::create_dir_all(&out_dir)?;
            let mut all = Vec::new();
            for (i, src) in inputs.iter().enumerate() {
                let out = out_dir.join(format!("out-{i}.xlsx"));
                let res = spike::roundtrip(src, &out).map_err(|e| format!("{e:#}"));
                if !json {
                    // structure only: index + per-feature counts, no names/values
                    match &res {
                        Ok(rt) => {
                            println!(
                                "file {i}: edited {} cells, readable {}, phantom cols removed {}",
                                rt.edited_cells.len(),
                                rt.edits_readable,
                                rt.phantom_cols
                            );
                            for f in &rt.features {
                                println!(
                                    "  {:<16} {:<4} orig={} out={} missing={} added={}",
                                    f.feature,
                                    if f.pass() { "PASS" } else { "FAIL" },
                                    f.orig,
                                    f.out,
                                    f.missing.len(),
                                    f.added.len()
                                );
                            }
                        }
                        Err(e) => println!("file {i}: ERROR {e}"),
                    }
                }
                all.push(serde_json::json!({ "index": i, "result": res }));
            }
            if json {
                println!("{}", serde_json::to_string_pretty(&all)?);
            }
        }
        Cmd::Scan {
            folder,
            no_subfolders,
            json,
        } => {
            let files = boq_core::scan_folder(&folder, !no_subfolders)?;
            if json {
                println!("{}", serde_json::to_string_pretty(&files)?);
            }
            for f in files.iter().filter(|_| !json) {
                let detail = match (&f.summary, &f.error) {
                    (Some(s), _) => format!(
                        "{:?}, {} unit(s), {} item(s) [High {} / Medium {} / Low {}]{}",
                        s.format,
                        s.units,
                        s.items,
                        s.high,
                        s.medium,
                        s.low,
                        s.nodes.map_or_else(String::new, |n| format!(", nodes {n}"))
                    ),
                    (None, Some(e)) => format!("can't read: {e}"),
                    _ => "not read".into(),
                };
                println!(
                    "[{}] {:<11} {}  ({}; {detail})",
                    if f.default_selected { "x" } else { " " },
                    format!("{:?}", f.kind),
                    f.name,
                    f.reason
                );
            }
        }
        Cmd::Clean { file, out } => {
            let r = boq_core::import(&file)?;
            let p = boq_core::export_clean(&r.items, &file, out.as_deref())?;
            println!("wrote {} ({} rows)", p.display(), r.items.len());
        }
        Cmd::TocPng { boq, rows, out } => {
            let r = boq_core::import(&boq)?;
            let picked = rows
                .iter()
                .map(|&n| {
                    (n as usize)
                        .checked_sub(1)
                        .and_then(|i| r.items.get(i))
                        .map(|it| (n, it))
                        .ok_or_else(|| {
                            anyhow::anyhow!("row {n} out of range 1..={}", r.items.len())
                        })
                })
                .collect::<Result<Vec<_>>>()?;
            std::fs::write(&out, boq_core::toc::png::render(&picked, usize::MAX))?;
            println!("wrote {} ({} rows)", out.display(), picked.len());
        }
        Cmd::TocMapInit { template, boq, out } => {
            use boq_core::detect::Confidence;
            use boq_core::toc::{Mapping, Status, parse_template};
            let t = parse_template(&template)?;
            let r = boq_core::import(&boq)?;
            if let Some(i) = r.items.iter().find(|i| i.confidence == Confidence::Low) {
                anyhow::bail!(
                    "Low row at {} row {}: confirm or fix it before mapping",
                    i.source.file,
                    i.source.row
                );
            }
            let old = out.exists().then(|| Mapping::load(&out)).transpose()?;
            let m = Mapping::init(&t, &r.items, boq_core::scan::node_count(&r.items), old);
            m.save(&out)?;
            let unverified = m
                .requirements
                .iter()
                .filter(|r| r.status() == Status::Unverified)
                .count();
            let suggested = m
                .requirements
                .iter()
                .filter(|r| !r.suggested.is_empty())
                .count();
            println!(
                "wrote {}: {} requirement(s), {suggested} with suggestions, {unverified} Unverified",
                out.display(),
                m.requirements.len()
            );
        }
        Cmd::Toc {
            template,
            boq,
            map,
            out,
            json,
        } => {
            let r = boq_core::import(&boq)?;
            let m = boq_core::toc::Mapping::load(&map)?;
            let (p, rep) = boq_core::toc::export_toc(&template, &r.items, &m, out.as_deref())?;
            if json {
                println!("{}", serde_json::to_string_pretty(&rep)?);
            }
            eprintln!(
                "wrote {}: {} requirement(s), {} Comply, {} Unverified, {} screenshot(s) needed, \
                 {} BoQ row(s), {} per-unit flag(s), structure {}",
                p.display(),
                rep.requirements,
                rep.comply,
                rep.unverified,
                rep.screenshots_needed.len(),
                rep.boq_rows,
                rep.per_unit_flags.len(),
                if rep.structure.pass { "OK" } else { "CHANGED" }
            );
            for f in &rep.per_unit_flags {
                eprintln!(
                    "  BoQ No. {}: qty {} not divisible by {} nodes, Qty Per-Unit left empty",
                    f.boq_no, f.qty, f.nodes
                );
            }
            for s in &rep.header_skipped {
                eprintln!("  {s}");
            }
            if !rep.rows_raised.is_empty() {
                eprintln!(
                    "  ToC row(s) {:?} made taller so the BoQ picture is readable",
                    rep.rows_raised
                );
            }
            for r in &rep.image_too_small {
                eprintln!(
                    "  ToC row {r}: BoQ picture too small to read even at max row height; split the BoQ items"
                );
            }
            for d in &rep.structure.diffs {
                eprintln!("  unexpected change: {d}");
            }
            if !rep.structure.pass {
                std::process::exit(2);
            }
        }
        Cmd::Import { files, json } => {
            if !import_cmd(&files, json)? {
                std::process::exit(2);
            }
        }
    }
    Ok(())
}
