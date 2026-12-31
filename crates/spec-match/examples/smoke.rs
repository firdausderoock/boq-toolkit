//! Smoke run on a real QuickSpecs folder: `cargo run --release -p spec-match --example smoke -- <pdf dir> <lines.txt>`.
//! Prints index and query timings, then one line per result as JSON (`SMOKE_ROWS=1` also dumps every row).
//! Writes the cache to a temp dir.

use spec_match::{index_library, match_lines, parse};
use std::time::Instant;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [dir, lines] = args.as_slice() else {
        anyhow::bail!("usage: smoke <pdf dir> <lines.txt>");
    };
    let cache = std::env::temp_dir().join("spec-match-smoke-cache");
    let _ = std::fs::remove_dir_all(&cache);
    let lib = index_library(dir.as_ref(), &cache)?;
    let warm = index_library(dir.as_ref(), &cache)?;
    let r = &lib.report;
    println!(
        "index: {} files, {} pages, {} rows, {} unreadable pages, {} ms cold, {} ms cached",
        r.files,
        r.pages,
        r.rows,
        r.unreadable_pages.len(),
        r.ms,
        warm.report.ms
    );
    for f in &r.file_info {
        println!(
            "file: {} | {} | {} p | {} rows | {:?}",
            f.file, f.platform, f.pages, f.rows, f.error
        );
    }
    if std::env::var_os("SMOKE_ROWS").is_some() {
        for row in &lib.rows {
            println!("row: {}", serde_json::to_string(row)?);
        }
    }
    let text = std::fs::read_to_string(lines)?;
    let t = Instant::now();
    let m = match_lines(&parse(&text), &lib, &[], 3);
    println!(
        "query: {} lines, {} results, {} ms",
        text.lines().count(),
        m.results.len(),
        t.elapsed().as_millis()
    );
    for x in &m.results {
        println!("{}", serde_json::to_string(x)?);
    }
    Ok(())
}
