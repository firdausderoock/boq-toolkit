//! scan_folder + clean export on the synthetic deal folder (scripts/gen_fixtures.py `deal_folder`).

use boq_core::scan::{FileKind, Summary};
use boq_core::xlsx_inspect;
use calamine::{Data, Reader, Xlsx, open_workbook};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

fn deal() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/deal")
}

/// bytes + mtime of every file under `dir` (recursive)
fn state(dir: &Path) -> BTreeMap<PathBuf, (Vec<u8>, SystemTime)> {
    let mut out = BTreeMap::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            out.extend(state(&p));
        } else {
            let m = std::fs::metadata(&p).unwrap().modified().unwrap();
            out.insert(p.clone(), (std::fs::read(&p).unwrap(), m));
        }
    }
    out
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join("boq-core-tests").join(name);
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn classifies_deal_folder_read_only() {
    let before = state(&deal());
    assert!(before.keys().any(|p| p.ends_with("~$BoQ_SYN-server.xlsx")));
    let files = boq_core::scan_folder(&deal(), true).unwrap();
    assert_eq!(state(&deal()), before, "scan changed a source file");

    let got: Vec<(&str, FileKind, bool, bool)> = files
        .iter()
        .map(|f| (f.name.as_str(), f.kind, f.unreadable, f.default_selected))
        .collect();
    use FileKind::*;
    assert_eq!(
        got,
        [
            ("BoQ_SYN-server.xlsx", Boq, false, true),
            ("Compliance_SYN_rev1.xlsx", Toc, false, true),
            ("PO_scan_signed.pdf", Po, true, false),
            ("Quote_SYN_01.pdf", Nq, false, true),
            ("RKS_Spesifikasi.pdf", TenderSpec, false, false),
            ("SYN_order_001.pdf", Po, false, false),
            ("notes.txt", Other, false, false),
            ("sub/Penawaran_SYN.xlsx", Boq, false, true),
        ]
    );
    let by = |n: &str| files.iter().find(|f| f.name == n).unwrap();
    // content wins over a neutral name
    for n in [
        "Compliance_SYN_rev1.xlsx",
        "Quote_SYN_01.pdf",
        "SYN_order_001.pdf",
    ] {
        assert!(by(n).reason.starts_with("content"), "{n}: {}", by(n).reason);
    }
    assert!(
        by("PO_scan_signed.pdf")
            .error
            .as_ref()
            .unwrap()
            .contains("scanned PDF")
    );

    let s = |n: &str| by(n).summary.clone().unwrap();
    let sum = |units, items, high, medium, low, nodes| (units, items, high, medium, low, nodes);
    let t = |x: Summary| (x.units, x.items, x.high, x.medium, x.low, x.nodes);
    assert_eq!(t(s("BoQ_SYN-server.xlsx")), sum(1, 4, 4, 0, 0, Some(2)));
    assert_eq!(t(s("Compliance_SYN_rev1.xlsx")).0, 2, "ToC + BoQ sheets");
    assert_eq!(t(s("Quote_SYN_01.pdf")), sum(1, 3, 3, 0, 0, Some(2)));
    assert_eq!(t(s("SYN_order_001.pdf")).1, 2);
    assert_eq!(t(s("sub/Penawaran_SYN.xlsx")), sum(1, 1, 1, 0, 0, None));

    let top = boq_core::scan_folder(&deal(), false).unwrap();
    assert_eq!(top.len(), files.len() - 1, "subfolder skipped");
    // serialisable for the UI
    let json = serde_json::to_string(&files).unwrap();
    assert!(json.contains("\"kind\":\"tender_spec\""));
}

#[test]
fn clean_export_layout_and_versions() {
    let dir = scratch("clean-export");
    let src = dir.join("BoQ_SYN-server.xlsx");
    std::fs::copy(deal().join("BoQ_SYN-server.xlsx"), &src).unwrap();
    let before = state(&dir);
    let items = boq_core::import(&src).unwrap().items;

    let v1 = boq_core::export_clean(&items, &src, None).unwrap();
    assert_eq!(v1, dir.join("BoQ_SYN-server_clean_v1.xlsx"));
    let v1_bytes = std::fs::read(&v1).unwrap();
    let v2 = boq_core::export_clean(&items, &src, None).unwrap();
    assert_eq!(v2, dir.join("BoQ_SYN-server_clean_v2.xlsx"));
    assert_eq!(std::fs::read(&v1).unwrap(), v1_bytes, "v1 overwritten");
    let mut after = state(&dir);
    after.retain(|p, _| p == &src);
    assert_eq!(after, before, "source changed");
    let e = boq_core::export_clean(&items, &src, Some(&v1)).unwrap_err();
    assert!(format!("{e}").contains("not overwritten"));

    // a rescan lists own outputs as Other, unticked, unread
    std::fs::write(dir.join("ToC_x_filled_v1.map.json"), "{}").unwrap();
    let scanned = boq_core::scan_folder(&dir, false).unwrap();
    let got: Vec<_> = scanned
        .iter()
        .map(|f| (f.name.as_str(), f.kind, f.default_selected, f.unreadable))
        .collect();
    assert_eq!(
        got,
        [
            ("BoQ_SYN-server.xlsx", FileKind::Boq, true, false),
            (
                "BoQ_SYN-server_clean_v1.xlsx",
                FileKind::Other,
                false,
                false
            ),
            (
                "BoQ_SYN-server_clean_v2.xlsx",
                FileKind::Other,
                false,
                false
            ),
            ("ToC_x_filled_v1.map.json", FileKind::Other, false, false),
        ]
    );
    assert!(scanned[1..].iter().all(|f| f.summary.is_none()
        && f.error.is_none()
        && f.reason.starts_with("previous output")));

    let mut x: Xlsx<_> = open_workbook(&v1).unwrap();
    assert_eq!(x.sheet_names(), vec!["BoQ".to_string()]);
    let r = x.worksheet_range("BoQ").unwrap();
    assert_eq!(r.start(), Some((4, 1)), "nothing above/left of B5");
    let rows: Vec<Vec<Data>> = r.rows().map(<[Data]>::to_vec).collect();
    let s = |v: &str| Data::String(v.into());
    assert_eq!(
        rows,
        [
            vec![s("Product #"), s("Qty"), s("Product Description")],
            vec![
                s("P70001-B21"),
                Data::Float(2.0),
                s("SYN ProLiant Compute DL380 Gen12 8SFF Configure-to-order Server")
            ],
            vec![
                s("P70002-B21"),
                Data::Float(4.0),
                s("SYN Xeon 2.4GHz 32-core Processor Kit")
            ],
            vec![s("P70003-B21"), Data::Float(16.0), s("SYN 64GB DDR5 RDIMM")],
            vec![
                s("HU4A6A5"),
                Data::Float(2.0),
                s("SYN 5Y Tech Care Essential Service")
            ],
        ],
        "option rows dropped, option code R4Q stripped"
    );

    let snap = xlsx_inspect::snapshot(&v1).unwrap();
    for f in [
        "tables",
        "autofilter",
        "cond_format",
        "data_validation",
        "merged",
        "cell_styles",
        "anchors",
    ] {
        assert!(
            snap.get(f).is_none_or(|m| m.values().all(Vec::is_empty)),
            "{f} present"
        );
    }
    let fills = snap["styles_count"]["wb"]
        .iter()
        .find(|s| s.starts_with("fills="))
        .unwrap();
    assert_eq!(fills, "fills=2", "only the two mandatory default fills");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn clean_export_refuses_low_rows() {
    let dir = scratch("clean-low");
    let src = dir.join("in.xlsx");
    let mut items = boq_core::import(&deal().join("BoQ_SYN-server.xlsx"))
        .unwrap()
        .items;
    items[1].confidence = boq_core::detect::Confidence::Low;
    let e = boq_core::export_clean(&items, &src, None).unwrap_err();
    assert!(format!("{e}").contains("Low row"), "{e}");
    assert_eq!(
        std::fs::read_dir(&dir).unwrap().count(),
        0,
        "nothing written"
    );
    std::fs::remove_dir_all(dir).unwrap();
}
