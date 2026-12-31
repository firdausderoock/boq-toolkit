//! Matcher + export on the synthetic library from `scripts/gen_fixtures.py spec_library`.

use calamine::{Data, Reader, Xlsx, open_workbook};
use spec_match::export::{HEADERS, table};
use spec_match::{
    Attr, Citation, Component, Library, MatchResult, Matches, Row, Unit, Verdict, index_library,
    match_lines, parse, to_tsv, to_xlsx,
};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("spec-match-tests").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn lib() -> &'static Library {
    static L: OnceLock<Library> = OnceLock::new();
    L.get_or_init(|| {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/library");
        index_library(&dir, &tmp("match-cache")).unwrap()
    })
}

fn run(spec: &str, platforms: &[&str]) -> Matches {
    match_lines(&parse(spec), lib(), platforms, 3)
}

fn on<'a>(m: &'a Matches, platform: &str) -> &'a MatchResult {
    m.results
        .iter()
        .find(|r| r.platform.as_deref() == Some(platform))
        .unwrap_or_else(|| panic!("no result for {platform}: {:#?}", m.results))
}

fn skus(v: &Verdict) -> Vec<&str> {
    match v {
        Verdict::Meets { best, more } => std::iter::once(best)
            .chain(more)
            .map(|c| c.sku.as_str())
            .collect(),
        _ => panic!("not Meets: {v:?}"),
    }
}

#[test]
fn meets_is_cited_and_ranked_by_smallest_overshoot_per_platform() {
    let m = run("Prosesor minimal 2,4 GHz", &[]);
    assert_eq!(m.searched_files.len(), 3);
    let dl = on(&m, "DL901 Gen13");
    assert_eq!(
        skus(&dl.verdict),
        ["P90101-B21", "P90102-B21"],
        "exact fit first"
    );
    let Verdict::Meets { best, .. } = &dl.verdict else {
        unreachable!()
    };
    let c = &best.citation;
    assert_eq!((c.file(), c.page()), ("syn_dl901_gen13.pdf", 2));
    assert_eq!(
        c.raw_line(),
        "SYN Xeon-Gold 9001 2.4GHz 32-core 250W Processor Kit P90101-B21"
    );
    // no vendor named: AMD is not excluded
    assert_eq!(skus(&on(&m, "XD905").verdict), ["R9B01A"]);
    // ML907 only has a 2.0 GHz part
    let Verdict::CannotMeet { near_miss } = &on(&m, "ML907 Gen12").verdict else {
        panic!("ML907 should be Cannot meet")
    };
    assert_eq!(
        (near_miss.sku.as_str(), near_miss.value),
        ("P90301-B21", 2.0)
    );

    assert!(Citation::new("", 1, "x").is_none());
    assert!(Citation::new("a.pdf", 0, "x").is_none());
    assert!(Citation::new("a.pdf", 1, "  ").is_none());
}

#[test]
fn thousands_separators_never_meet_a_smaller_part() {
    // DL901 tops out at 1600 W: `1,000 W` Meets with a >=1000 W part, `2,000W` cannot meet
    let m = run("Power supply minimal 1,000 W", &[]);
    assert_eq!(skus(&on(&m, "DL901 Gen13").verdict)[0], "P90106-B21");
    for r in &m.results {
        if let Verdict::Meets { best, more } = &r.verdict {
            assert!(
                std::iter::once(best).chain(more).all(|c| c.value >= 1000.0),
                "{r:?}"
            );
        }
    }
    assert!(matches!(
        on(&run("Power supply minimal 2,000W", &[]), "DL901 Gen13").verdict,
        Verdict::CannotMeet { .. }
    ));
    let m = run("Power supply minimal 1 000 W", &[]);
    assert_eq!(m.results.len(), 1);
    assert_eq!(
        m.results[0].verdict,
        Verdict::Unverified {
            reason: spec_match::AMBIGUOUS.into()
        }
    );
}

#[test]
fn cannot_meet_shows_the_nearest_row() {
    let m = run("Hot-plug redundant power supply min. 2000W", &[]);
    let Verdict::CannotMeet { near_miss } = &on(&m, "DL901 Gen13").verdict else {
        panic!("DL901 has 1600W at most")
    };
    assert_eq!(near_miss.sku, "P90106-B21");
    assert_eq!(near_miss.citation.page(), 3);
    assert_eq!(skus(&on(&m, "XD905").verdict), ["P90203-B21"]);
}

#[test]
fn sampai_is_a_range_not_expandable_to() {
    let m = run("Prosesor 16 sampai 32 core", &[]);
    // DL901 has a 32-core and a 64-core part: only the 32-core one Meets
    assert_eq!(skus(&on(&m, "DL901 Gen13").verdict), ["P90101-B21"]);
    // XD905 has only 96 cores: above the range
    let Verdict::CannotMeet { near_miss } = &on(&m, "XD905").verdict else {
        panic!("96 cores is outside 16–32")
    };
    assert_eq!(near_miss.value, 96.0);
    for r in &m.results {
        if let Verdict::Meets { best, more } = &r.verdict {
            assert!(
                std::iter::once(best).chain(more).all(|c| c.value <= 32.0),
                "{r:?}"
            );
        }
    }
}

#[test]
fn unknown_attribute_or_unparsed_line_is_unverified() {
    let m = run(
        "Garansi 3 tahun\nAkselerator dengan 4 port\nSistem operasi terbaru\nMemori minimal 512 GB",
        &[],
    );
    let reasons: Vec<(&str, &str)> = m
        .results
        .iter()
        .map(|r| match &r.verdict {
            Verdict::Unverified { reason } => (r.line.as_str(), reason.as_str()),
            v => panic!("{}: {v:?}", r.line),
        })
        .collect();
    assert_eq!(reasons[0].1, "no warranty rows in the searched files");
    assert_eq!(reasons[1].1, "no gpu ports value found");
    assert_eq!(reasons[2].1, "not parsed");
    assert!(reasons[3].1.contains("depends on the module count"));
}

#[test]
fn vendor_rule_setara_and_platform_filter() {
    let strict = run("Prosesor Intel Xeon minimal 90 core", &[]);
    let Verdict::Unverified { reason } = &on(&strict, "XD905").verdict else {
        panic!("EPYC under an Intel-only line is a vendor question")
    };
    assert!(reason.contains("R9B01A"), "{reason}");
    assert!(matches!(
        on(&strict, "DL901 Gen13").verdict,
        Verdict::CannotMeet { .. }
    ));
    assert!(!on(&strict, "XD905").equivalent_ok);

    let setara = run("Prosesor Intel Xeon minimal 90 core atau setara", &[]);
    assert_eq!(skus(&on(&setara, "XD905").verdict), ["R9B01A"]);
    assert!(on(&setara, "XD905").equivalent_ok);

    let one = run("Prosesor minimal 16 core", &["dl901 gen13", "nope"]);
    assert_eq!(one.searched_files, ["syn_dl901_gen13.pdf"]);
    assert!(
        one.results
            .iter()
            .all(|r| r.platform.as_deref() == Some("DL901 Gen13"))
    );
}

#[test]
fn one_part_must_meet_the_whole_line() {
    // DL901 has only a 25Gb 2-port card: its 2 ports do not make a 100 GbE line Meets
    let m = run("NIC minimal 2 port 100 GbE", &["DL901 Gen13"]);
    for r in &m.results {
        let Verdict::CannotMeet { near_miss } = &r.verdict else {
            panic!("{:?}: {:?}", r.constraint, r.verdict)
        };
        assert_eq!(near_miss.sku, "P90105-B21");
    }
    // XD905's 400Gb card has 1 port: speed alone fits, the card does not
    let m = run("NIC minimal 2 port 100 GbE", &["XD905"]);
    assert!(
        m.results
            .iter()
            .all(|r| matches!(r.verdict, Verdict::CannotMeet { .. })),
        "{:#?}",
        m.results
    );
    // a named interface must be on the row
    let sata = run("SSD SATA minimal 1 TB", &["DL901 Gen13"]);
    assert!(matches!(
        sata.results[0].verdict,
        Verdict::CannotMeet { .. }
    ));
    let nvme = run("SSD NVMe minimal 1 TB", &["DL901 Gen13"]);
    assert_eq!(skus(&nvme.results[0].verdict), ["P90104-B21"]);
}

#[test]
fn raid_level_missing_from_sku_rows_is_unverified_not_cannot_meet() {
    let row = |sku: &str, desc: &str, attrs: Vec<Attr>| Row {
        sku: sku.into(),
        description: desc.into(),
        file: "a.pdf".into(),
        page: 1,
        raw_line: format!("{desc} {sku}"),
        platform: "DL901 Gen13".into(),
        attrs,
    };
    let raid = |attr: &str, value, unit| Attr {
        component: Component::Raid,
        attr: attr.into(),
        value,
        unit,
    };
    let lib = Library {
        rows: vec![
            row(
                "S9Q19A",
                "SYN Virtual RAID on CPU RAID 1",
                vec![raid("level", 1.0, Unit::Level)],
            ),
            row(
                "P90401-B21",
                "SYN 8GB Cache Storage Controller",
                vec![raid("cache", 8.0, Unit::Gb)],
            ),
        ],
        report: lib().report.clone(),
    };
    let m = match_lines(
        &parse("RAID controller mendukung RAID 1, 5 dengan cache min. 4 GB"),
        &lib,
        &[],
        3,
    );
    let v: Vec<&Verdict> = m.results.iter().map(|r| &r.verdict).collect();
    assert_eq!(skus(v[0]), ["S9Q19A"]);
    let Verdict::Unverified { reason } = v[1] else {
        panic!("RAID 5: {:?}", v[1])
    };
    assert!(reason.contains("RAID 5"), "{reason}");
    assert_eq!(skus(v[2]), ["P90401-B21"]);
}

/// `dan` splits the line: the 4 GB is RAID cache, so a 12 GB storage row cannot meet a storage ≥ 4 GB.
#[test]
fn ssd_and_raid_cache_line_gives_no_storage_4gb_meets() {
    let row = |sku: &str, desc: &str, attrs: Vec<Attr>| Row {
        sku: sku.into(),
        description: desc.into(),
        file: "a.pdf".into(),
        page: 1,
        raw_line: format!("{desc} {sku}"),
        platform: "DL901 Gen13".into(),
        attrs,
    };
    let at = |component, attr: &str, value| Attr {
        component,
        attr: attr.into(),
        value,
        unit: Unit::Gb,
    };
    let lib = Library {
        rows: vec![
            // how the NVMe adapter was indexed before the row fix: a 12 GB "drive"
            row(
                "P25527-B21",
                "SYN 12Gb NVMe 2-port Adapter",
                vec![at(Component::Storage, "capacity", 12.0)],
            ),
            row(
                "P90401-B21",
                "SYN 4GB Cache Storage Controller",
                vec![at(Component::Raid, "cache", 4.0)],
            ),
        ],
        report: lib().report.clone(),
    };
    let m = match_lines(
        &parse("SSD minimal 960 GB dan RAID cache minimal 4 GB"),
        &lib,
        &[],
        3,
    );
    let got: Vec<(Component, &str, f64)> = m
        .results
        .iter()
        .filter_map(|r| r.constraint.as_ref())
        .map(|c| (c.component, c.attr, c.value))
        .collect();
    assert_eq!(
        got,
        [
            (Component::Storage, "capacity", 960.0),
            (Component::Raid, "cache", 4.0)
        ]
    );
    assert!(matches!(m.results[0].verdict, Verdict::CannotMeet { .. }));
    assert_eq!(skus(&m.results[1].verdict), ["P90401-B21"]);
}

/// Two cards in one line: each clause is its own card, so ports need not meet both speeds on one row.
#[test]
fn two_nic_cards_in_one_line_are_two_parts() {
    let nic = |sku: &str, ports: f64, speed: f64| Row {
        sku: sku.into(),
        description: format!("SYN {speed}Gb {ports}-port Adapter"),
        file: "a.pdf".into(),
        page: 1,
        raw_line: format!("SYN {speed}Gb {ports}-port Adapter {sku}"),
        platform: "DL901 Gen13".into(),
        attrs: vec![
            Attr {
                component: Component::Nic,
                attr: "ports".into(),
                value: ports,
                unit: Unit::Port,
            },
            Attr {
                component: Component::Nic,
                attr: "speed".into(),
                value: speed,
                unit: Unit::Gbps,
            },
        ],
    };
    let with = |rows| Library {
        rows,
        report: lib().report.clone(),
    };
    let both = with(vec![
        nic("P10002-B21", 2.0, 10.0),
        nic("P25002-B21", 2.0, 25.0),
        nic("P01004-B21", 4.0, 1.0),
    ]);
    let one_port = with(vec![nic("R20001A", 1.0, 200.0)]);
    for (line, want) in [
        (
            "NIC 2 port 10GbE dan 2 port 25GbE",
            ["P10002-B21", "P10002-B21", "P25002-B21", "P25002-B21"],
        ),
        (
            "Network 4 port 1GbE, minimal 2 port 10GbE SFP+",
            ["P01004-B21", "P01004-B21", "P10002-B21", "P10002-B21"],
        ),
    ] {
        let m = match_lines(&parse(line), &both, &[], 3);
        let best: Vec<&str> = m.results.iter().map(|r| skus(&r.verdict)[0]).collect();
        assert_eq!(best, want, "{line}");
        let m = match_lines(&parse(line), &one_port, &[], 3);
        let ports: Vec<&Verdict> = m
            .results
            .iter()
            .filter(|r| r.constraint.as_ref().is_some_and(|c| c.attr == "ports"))
            .map(|r| &r.verdict)
            .collect();
        assert_eq!(ports.len(), 2, "{line}");
        assert!(
            ports
                .iter()
                .all(|v| matches!(v, Verdict::CannotMeet { .. })),
            "{line}: {ports:?}"
        );
    }
    // one clause is still one card: a 4-port 1Gb and a 2-port 25Gb do not make a 4-port 25Gb card
    let m = match_lines(
        &parse("Network adapter minimal 4 port 25 GbE SFP28"),
        &both,
        &[],
        3,
    );
    assert!(
        m.results
            .iter()
            .all(|r| matches!(r.verdict, Verdict::CannotMeet { .. })),
        "{:#?}",
        m.results
    );
}

fn sample() -> Matches {
    run(
        "Prosesor minimal 2,4 GHz atau setara\nPSU min. 2000W\nSistem operasi terbaru",
        &[],
    )
}

#[test]
fn tsv_round_trips() {
    let m = sample();
    let tsv = to_tsv(&m);
    let back: Vec<Vec<&str>> = tsv.lines().map(|l| l.split('\t').collect()).collect();
    assert_eq!(back[0], HEADERS);
    let rows = table(&m);
    assert_eq!(back.len(), rows.len() + 1);
    for (b, r) in back[1..].iter().zip(&rows) {
        assert_eq!(b, r);
    }
    assert!(tsv.contains("cpu clock >= 2.4 GHZ (setara OK)"));
    assert!(tsv.contains("Cannot meet (nearest shown)"));
    let lower = tsv.to_lowercase();
    assert!(
        ["price", "harga", "cost", "usd", "idr"]
            .iter()
            .all(|w| !lower.contains(w))
    );
}

#[test]
fn xlsx_headers_at_b5_versioned_never_overwritten() {
    let dir = tmp("xlsx");
    let m = sample();
    let target = dir.join("spec.xlsx");
    std::fs::write(dir.join("spec_v1.xlsx"), b"keep").unwrap();
    let a = to_xlsx(&m, &target).unwrap();
    let b = to_xlsx(&m, &target).unwrap();
    assert_eq!(a, dir.join("spec_v2.xlsx"));
    assert_eq!(b, dir.join("spec_v3.xlsx"));
    assert_eq!(std::fs::read(dir.join("spec_v1.xlsx")).unwrap(), b"keep");
    assert!(!target.exists(), "the given path itself is never written");
    let names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert_eq!(names.len(), 3, "no temp file left: {names:?}");

    let mut x: Xlsx<_> = open_workbook(&a).unwrap();
    let r = x.worksheet_range("Spec match").unwrap();
    let cell = |row: u32, col: u32| match r.get_value((row, col)) {
        Some(Data::String(s)) => s.clone(),
        _ => String::new(),
    };
    // calamine is 0-based: B5 = (4, 1)
    let head: Vec<String> = (1..=8).map(|c| cell(4, c)).collect();
    assert_eq!(head, HEADERS);
    assert_eq!(cell(4, 0), "", "nothing in column A");
    let rows = table(&m);
    for (i, row) in rows.iter().enumerate() {
        let got: Vec<String> = (1..=8).map(|c| cell(5 + i as u32, c)).collect();
        assert_eq!(&got, row);
    }
}
