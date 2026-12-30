use boq_core::detect::{Confidence, Item, Source};
use boq_core::toc::{BoqRole, Mapping, Status, parse_template, suggest};
use std::path::{Path, PathBuf};

fn item(part_no: &str, description: &str) -> Item {
    Item {
        part_no: part_no.into(),
        qty: 2,
        description: description.into(),
        group_label: None,
        source: Source {
            file: "syn.xlsx".into(),
            sheet: None,
            page: None,
            row: 1,
        },
        confidence: Confidence::High,
        reasons: Vec::new(),
    }
}

fn items() -> Vec<Item> {
    [
        ("P00001-B21", "SYN DL380 Gen12 CTO Server"),
        ("P00002-B21", "SYN Xeon 32-core Processor Kit"),
        ("P00003-B21", "SYN 64GB DDR5 RDIMM"),
        ("P00004-B21", "SYN 1.92TB NVMe SSD"),
        ("P00005-B21", "SYN 1000W Power Supply Kit"),
        ("HU4A6A5", "SYN 5Y Tech Care Essential"),
        ("P00006-B21", "SYN Easy Install Rail Kit"),
        ("P00007-B21", "SYN 25Gb 2-port NIC Adapter"),
        ("P00008-B21", "SYN iLO Advanced License"),
        ("P00009-B21", "SYN 32Gb Fibre Channel HBA"),
        ("P00010-B21", "SYN H100 GPU"),
    ]
    .into_iter()
    .map(|(p, d)| item(p, d))
    .collect()
}

#[test]
fn suggests_by_keyword() {
    let items = items();
    for (komponen, want) in [
        ("Processor", &[2][..]),
        ("Memory ", &[3]),
        ("Penyimpanan Boot", &[4]),
        ("Power Supply", &[5]),
        ("Garansi & Dukungan", &[6]),
        ("Kelengkapan", &[7]),
        ("Adapter Jaringan", &[8]),
        ("Management Sistem", &[9]),
        ("Fibre Channel", &[10]),
        ("GPU", &[11]),
        ("Pendinginan", &[]),
    ] {
        assert_eq!(suggest(komponen, "", &items), want, "{komponen}");
    }
    assert_eq!(suggest("Lainnya", "Redundant power supply", &items), [5]);
}

#[test]
fn mapping_keeps_choices_and_never_comply_without_source() {
    let t = parse_template(&fixture("toc_template.xlsx")).unwrap();
    let mut m = Mapping::init(&t, &items(), Some(2), None);
    assert_eq!(m.requirements[0].suggested, [2]);
    assert!(
        m.requirements
            .iter()
            .all(|r| r.boq_items.is_empty() && r.status() == Status::Unverified)
    );
    m.requirements[0].set_status(Status::Comply);
    assert_eq!(m.requirements[0].status(), Status::Unverified);
    m.requirements[0].boq_items = vec![2];
    let json = serde_json::to_value(&m).unwrap();
    assert_eq!(json["requirements"][0]["status"], "Comply");
    let mut raw = json.clone();
    raw["requirements"][1]["status"] = "Comply".into();
    let back: Mapping = serde_json::from_value(raw.clone()).unwrap();
    assert_eq!(back.requirements[1].status(), Status::Unverified);
    assert_eq!(
        serde_json::to_value(&back).unwrap()["requirements"][1]["status"],
        "Unverified"
    );
    raw["requirements"][1]["status"] = "Not Comply".into();
    assert!(serde_json::from_value::<Mapping>(raw).is_err());
    let again = Mapping::init(&t, &[], None, Some(back));
    assert_eq!(
        (again.nodes, again.requirements[0].boq_items.as_slice()),
        (Some(2), &[2][..])
    );
    assert!(again.requirements[0].suggested.is_empty());
}

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

#[test]
fn parses_side_by_side_variants() {
    use BoqRole::*;
    for (name, header, status, jumlah, roles) in [
        (
            "toc_template.xlsx",
            5,
            "I",
            None,
            &[No, Part, Qty, Desc][..],
        ),
        (
            "toc_template_j.xlsx",
            3,
            "J",
            Some("I"),
            &[No, Qty, PerUnit, Part, Desc][..],
        ),
    ] {
        let t = parse_template(&fixture(name)).unwrap();
        assert_eq!((t.toc_sheet.as_str(), t.boq_sheet.as_str()), ("ToC", "BOQ"));
        assert_eq!((t.header_row, t.boq_header_row), (header, 5));
        assert_eq!(
            (&*t.cols.req_no, &*t.cols.komponen, t.cols.spec.as_deref()),
            ("B", "C", Some("D"))
        );
        assert_eq!(
            (&*t.cols.offer_no, &*t.cols.offer, &*t.cols.status),
            ("F", "G", status)
        );
        assert_eq!(t.cols.jumlah.as_deref(), jumlah);
        assert_eq!(t.offer_merge.as_deref(), Some("G:H"));
        assert_eq!(t.images, 1);
        let cols: Vec<_> = t
            .boq_cols
            .iter()
            .map(|c| (c.col.as_str(), c.role))
            .collect();
        assert_eq!(
            cols,
            ["B", "C", "D", "E", "F"]
                .into_iter()
                .zip(roles.iter().copied())
                .collect::<Vec<_>>()
        );
        let rows: Vec<_> = t
            .requirements
            .iter()
            .map(|r| (r.row, r.no.as_str(), r.komponen.as_str(), r.spec.as_str()))
            .collect();
        assert_eq!(
            rows,
            [
                (header + 2, "1", "Processor", "Min. 32 core"),
                (header + 3, "2", "Memory", "512 GB\nECC"),
                (header + 5, "3", "Pendinginan", "Redundant fans")
            ]
        );
    }
}

#[test]
fn rejects_non_side_by_side() {
    let e = parse_template(&fixture("header_row1.xlsx")).unwrap_err();
    assert!(e.to_string().starts_with("not a side-by-side ToC: "));
}
