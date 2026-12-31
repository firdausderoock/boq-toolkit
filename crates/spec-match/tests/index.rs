//! QuickSpecs index on the synthetic library from `scripts/gen_fixtures.py spec_library`.

use spec_match::{Component, IndexReport, PageRef, Row, Unit, index_library};
use std::path::{Path, PathBuf};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library")
}

/// Fresh copy of the library + an empty cache dir, so tests can change files.
fn setup(name: &str) -> (PathBuf, PathBuf) {
    let root = std::env::temp_dir().join("spec-match-tests").join(name);
    let _ = std::fs::remove_dir_all(&root);
    let (lib, cache) = (root.join("lib"), root.join("cache"));
    std::fs::create_dir_all(&lib).unwrap();
    for e in std::fs::read_dir(fixtures()).unwrap() {
        let p = e.unwrap().path();
        std::fs::copy(&p, lib.join(p.file_name().unwrap())).unwrap();
    }
    (lib, cache)
}

fn row<'a>(rows: &'a [Row], sku: &str) -> &'a Row {
    rows.iter()
        .find(|r| r.sku == sku)
        .unwrap_or_else(|| panic!("{sku} not indexed"))
}

fn has(r: &Row, c: Component, attr: &str, v: f64, u: Unit) -> bool {
    r.attrs
        .iter()
        .any(|a| a.component == c && a.attr == attr && a.value == v && a.unit == u)
}

#[test]
fn sku_rows_with_citation_platform_and_attrs() {
    let (lib, cache) = setup("rows");
    let l = index_library(&lib, &cache).unwrap();
    let mut skus: Vec<&str> = l.rows.iter().map(|r| r.sku.as_str()).collect();
    skus.sort();
    assert_eq!(
        skus,
        [
            "P90101-B21",
            "P90102-B21",
            "P90103-B21",
            "P90104-B21",
            "P90105-B21",
            "P90106-B21",
            "P90201-B21",
            "P90202-B21",
            "P90203-B21",
            "P90204-B21",
            "P90301-B21",
            "P90302-B21",
            "R9A01A",
            "R9B01A",
            "S9C01AAE",
        ],
        "notes, headings and titles are not rows"
    );
    let cpu = row(&l.rows, "P90101-B21");
    assert_eq!(cpu.file, "syn_dl901_gen13.pdf");
    assert_eq!((cpu.page, cpu.platform.as_str()), (2, "DL901 Gen13"));
    assert_eq!(
        cpu.description,
        "SYN Xeon-Gold 9001 2.4GHz 32-core 250W Processor Kit"
    );
    assert_eq!(cpu.raw_line, format!("{} P90101-B21", cpu.description));
    assert!(has(cpu, Component::Cpu, "clock", 2.4, Unit::Ghz));
    assert!(has(cpu, Component::Cpu, "cores", 32.0, Unit::Core));
    assert!(has(cpu, Component::Cpu, "power", 250.0, Unit::W));
    assert!(has(
        row(&l.rows, "P90104-B21"),
        Component::Storage,
        "capacity",
        1.92,
        Unit::Tb
    ));
    assert!(has(
        row(&l.rows, "P90105-B21"),
        Component::Nic,
        "ports",
        2.0,
        Unit::Port
    ));
    assert!(has(
        row(&l.rows, "P90106-B21"),
        Component::Psu,
        "power",
        1600.0,
        Unit::W
    ));
    assert!(has(
        row(&l.rows, "R9A01A"),
        Component::Rack,
        "height",
        2.0,
        Unit::U
    ));

    // SKU-first layout, platform without a generation, AMD + accelerator names
    let gpu = row(&l.rows, "P90201-B21");
    assert_eq!(
        (gpu.file.as_str(), gpu.page, gpu.platform.as_str()),
        ("syn_xd905.pdf", 2, "XD905")
    );
    assert_eq!(gpu.description, "SYN MI300X class 192GB OAM Accelerator");
    assert!(has(gpu, Component::Gpu, "memory", 192.0, Unit::Gb));
    let epyc = row(&l.rows, "R9B01A");
    assert!(has(epyc, Component::Cpu, "cores", 96.0, Unit::Core));
    assert!(has(
        row(&l.rows, "P90204-B21"),
        Component::Nic,
        "speed",
        400.0,
        Unit::Gbps
    ));
    assert_eq!(
        row(&l.rows, "S9C01AAE").description,
        "SYN Fleet Management E-LTU"
    );
    assert_eq!(row(&l.rows, "P90302-B21").platform, "ML907 Gen12");
}

#[test]
fn report_counts_and_unreadable_page() {
    let (lib, cache) = setup("report");
    let r: IndexReport = index_library(&lib, &cache).unwrap().report;
    assert_eq!((r.files, r.pages, r.rows, r.reindexed), (3, 9, 15, 3));
    assert_eq!(
        r.unreadable_pages,
        [PageRef {
            file: "syn_ml907_gen12.pdf".into(),
            page: 3
        }]
    );
    let platforms: Vec<&str> = r.file_info.iter().map(|f| f.platform.as_str()).collect();
    assert_eq!(platforms, ["DL901 Gen13", "ML907 Gen12", "XD905"]);
    assert!(r.file_info.iter().all(|f| f.error.is_none()));
}

#[test]
fn cache_reuse_change_and_delete() {
    let (lib, cache) = setup("cache");
    let first = index_library(&lib, &cache).unwrap();
    assert!(cache.join(spec_match::index::CACHE_FILE).is_file());

    let second = index_library(&lib, &cache).unwrap();
    let mut ticks = vec![];
    spec_match::index_library_with(&lib, &cache, |d, t| ticks.push((d, t))).unwrap();
    assert_eq!(ticks, [(0, 3), (1, 3), (2, 3), (3, 3)]);
    assert_eq!(
        second.report.reindexed, 0,
        "unchanged files come from the cache"
    );
    assert_eq!(second.rows, first.rows);

    // replace one file with other content: size + mtime change, only that file is read again
    std::fs::copy(lib.join("syn_ml907_gen12.pdf"), lib.join("syn_xd905.pdf")).unwrap();
    let third = index_library(&lib, &cache).unwrap();
    assert_eq!(third.report.reindexed, 1);
    let xd: Vec<&str> = third
        .rows
        .iter()
        .filter(|r| r.file == "syn_xd905.pdf")
        .map(|r| r.sku.as_str())
        .collect();
    assert_eq!(xd, ["P90301-B21", "P90302-B21"]);

    std::fs::remove_file(lib.join("syn_xd905.pdf")).unwrap();
    let fourth = index_library(&lib, &cache).unwrap();
    assert_eq!((fourth.report.files, fourth.report.reindexed), (2, 0));
    assert!(
        fourth.rows.iter().all(|r| r.file != "syn_xd905.pdf"),
        "deleted file leaves the index"
    );
}

#[test]
fn corrupt_cache_and_bad_pdf_do_not_fail_the_library() {
    let (lib, cache) = setup("bad");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join(spec_match::index::CACHE_FILE), b"{not json").unwrap();
    std::fs::write(lib.join("broken.pdf"), b"not a pdf").unwrap();
    let r = index_library(&lib, &cache).unwrap().report;
    assert_eq!((r.files, r.rows, r.reindexed), (4, 15, 4));
    let bad = r.file_info.iter().find(|f| f.file == "broken.pdf").unwrap();
    assert!(
        bad.error
            .as_deref()
            .unwrap()
            .starts_with("cannot parse PDF")
    );
}
