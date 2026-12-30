use boq_core::detect::{Confidence, Item, Source};
use boq_core::toc::{Mapping, Status, fill, parse_template};
use calamine::{Data, Reader, Xlsx, open_workbook_from_rs};
use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(name)
}

fn items(qtys: &[u32]) -> Vec<Item> {
    qtys.iter()
        .enumerate()
        .map(|(i, &qty)| Item {
            part_no: format!("P0000{i}-B21"),
            qty,
            description: format!("SYN item {i} & <x>"),
            group_label: None,
            source: Source {
                file: "syn.xlsx".into(),
                sheet: None,
                page: None,
                row: i as u32 + 1,
            },
            confidence: Confidence::High,
            reasons: Vec::new(),
        })
        .collect()
}

fn mapping(name: &str, its: &[Item]) -> Mapping {
    let t = parse_template(&fixture(name)).unwrap();
    let mut m = Mapping::init(&t, its, Some(2), None);
    m.requirements[0].boq_items = vec![2, 4];
    m.requirements[0].set_status(Status::Comply);
    m.requirements[1].url = Some("https://example.invalid/spec".into());
    m.requirements[1].set_status(Status::Comply);
    m
}

fn cell(bytes: &[u8], sheet: &str, a: &str) -> String {
    let mut wb: Xlsx<_> = open_workbook_from_rs(Cursor::new(bytes.to_vec())).unwrap();
    let r = wb.worksheet_range(sheet).unwrap();
    let col = a.as_bytes()[0] - b'A';
    let row: u32 = a[1..].parse().unwrap();
    r.get_value((row - 1, col as u32))
        .map_or_else(String::new, Data::to_string)
}

fn part(bytes: &[u8], name: &str) -> String {
    let mut zip = zip::ZipArchive::new(Cursor::new(bytes)).unwrap();
    let mut s = String::new();
    zip.by_name(name).unwrap().read_to_string(&mut s).unwrap();
    s
}

#[test]
fn fills_toc_and_grows_boq() {
    let its = items(&[2, 4, 6, 8, 2]);
    let (b, rep) = fill(
        &fixture("toc_template.xlsx"),
        &its,
        &mapping("toc_template.xlsx", &its),
    )
    .unwrap();
    assert!(rep.structure.pass, "{:?}", rep.structure.diffs);
    assert_eq!((rep.requirements, rep.comply, rep.unverified), (3, 2, 1));
    assert_eq!(rep.screenshots_needed.len(), 1);
    assert_eq!(rep.images, 1);
    let drawing = part(&b, "xl/drawings/drawing1.xml");
    assert_eq!(drawing.matches("<xdr:twoCellAnchor").count(), 1);
    assert!(!drawing.contains("oneCellAnchor"));
    assert!(drawing.contains("<xdr:col>6</xdr:col>"));
    assert!(drawing.contains("<xdr:row>6</xdr:row>"));
    assert!(
        !drawing.contains(r#"<a:off x="0" y="0"/>"#),
        "xfrm matches anchor"
    );
    let rel = part(&b, "xl/drawings/_rels/drawing1.xml.rels");
    assert!(rel.contains("../media/boq-evidence-1.png"));
    assert!(part(&b, "[Content_Types].xml").contains("image/png"));
    assert_eq!(
        (rep.boq_rows, rep.rows_grown.as_slice()),
        (5, &[9][..]),
        "row 10 already exists (H10 note)"
    );
    let c = |a| cell(&b, "ToC", a);
    assert_eq!(c("G6"), "SYN item 0 & <x>");
    assert_eq!(
        (c("F7"), c("G7"), c("I7")),
        ("1".into(), "Sheet BoQ No. 2 & 4".into(), "Comply".into())
    );
    assert_eq!(
        (c("G8"), c("I8")),
        ("https://example.invalid/spec".into(), "Comply".into())
    );
    assert_eq!((c("G10"), c("I10")), (String::new(), "Unverified".into()));
    assert_eq!(
        (c("C7"), c("D8")),
        ("Processor".into(), "512 GB\nECC".into())
    );
    let toc = part(&b, "xl/worksheets/sheet1.xml");
    assert!(!toc.contains("<hyperlink "), "old source link dropped");
    assert!(part(&b, "xl/comments/comment1.xml").contains("keep me"));
    let q = |a| cell(&b, "BOQ", a);
    assert_eq!(
        (q("B10"), q("C10"), q("D10"), q("E10")),
        (
            "5".into(),
            "P00004-B21".into(),
            "2".into(),
            "SYN item 4 & <x>".into()
        )
    );
    assert_eq!(q("H10"), "untouched note");
    let boq = part(&b, "xl/worksheets/sheet2.xml");
    assert!(boq.contains(r#"<autoFilter ref="B5:E10""#));
    assert!(
        boq.contains(r#"<c r="B10" s="#),
        "new row copies data-row style"
    );
}

#[test]
fn discards_template_images_without_touching_comments() {
    let template = fixture("toc_template.xlsx");
    let original = std::fs::read(&template).unwrap();
    let t = parse_template(&template).unwrap();
    assert_eq!(t.images, 1);
    let its = items(&[2]);
    let (out, report) = fill(&template, &its, &Mapping::init(&t, &its, None, None)).unwrap();
    let zip = zip::ZipArchive::new(Cursor::new(&out)).unwrap();
    assert!(!zip.file_names().any(|s| s.starts_with("xl/media/")));
    assert!(
        !zip.file_names()
            .any(|s| s == "xl/drawings/_rels/drawing1.xml.rels")
    );
    assert!(!part(&out, "[Content_Types].xml").contains("image/png"));
    assert!(report.structure.pass, "{:?}", report.structure.diffs);
    for name in [
        "xl/comments/comment1.xml",
        "xl/drawings/commentsDrawing1.vml",
    ] {
        assert_eq!(part(&original, name), part(&out, name));
    }
}

#[test]
fn fewer_items_clear_old_rows() {
    let its = items(&[2, 4, 6, 8]);
    let mut m = mapping("toc_template.xlsx", &its);
    m.requirements[0].boq_items = vec![1];
    let (b, rep) = fill(&fixture("toc_template.xlsx"), &its[..1], &m).unwrap();
    assert!(rep.structure.pass, "{:?}", rep.structure.diffs);
    assert!(rep.rows_grown.is_empty());
    for a in ["B7", "C7", "E8", "B8"] {
        assert_eq!(cell(&b, "BOQ", a), "", "{a}");
    }
    assert_eq!(cell(&b, "BOQ", "B6"), "1");
}

#[test]
fn per_unit_divides_or_flags_and_tables_grow() {
    let its = items(&[2, 3, 4, 6, 8]);
    let (b, rep) = fill(
        &fixture("toc_template_j.xlsx"),
        &its,
        &mapping("toc_template_j.xlsx", &its),
    )
    .unwrap();
    assert!(rep.structure.pass, "{:?}", rep.structure.diffs);
    let flags: Vec<_> = rep
        .per_unit_flags
        .iter()
        .map(|f| (f.boq_no, f.qty, f.nodes))
        .collect();
    assert_eq!(flags, [(2, 3, 2)]);
    let q = |a| cell(&b, "BOQ", a);
    assert_eq!(
        (q("C7"), q("D7"), q("D8"), q("D10")),
        ("3".into(), String::new(), "2".into(), "4".into())
    );
    assert_eq!(cell(&b, "ToC", "I4"), "2", "Jumlah = nodes");
    assert!(rep.header_skipped.is_empty());
    assert!(part(&b, "xl/tables/table1.xml").contains(r#"ref="B5:F10""#));
}

#[test]
fn merged_jumlah_header_keeps_label() {
    let its = items(&[2, 4, 6, 8, 2]);
    let t = fixture("toc_template_jm.xlsx");
    let (b, rep) = fill(&t, &its, &mapping("toc_template_jm.xlsx", &its)).unwrap();
    assert!(rep.structure.pass, "{:?}", rep.structure.diffs);
    assert_eq!(cell(&b, "ToC", "I3"), "Jumblah", "header label kept");
    assert_eq!(
        cell(&b, "ToC", "G4"),
        "SYN item 0 & <x>",
        "offer still filled"
    );
    assert_eq!(
        rep.header_skipped,
        ["I4 (Jumlah) not written: part of merged header I3:I4"]
    );
}

#[test]
fn short_narrow_rows_grow_until_images_are_readable() {
    // 35 pt bottom-aligned rows, G:H = 30 + 9; a 5-row table used to shrink to 1.3 px glyphs.
    let t = fixture("toc_template_short.xlsx");
    let its = items(&[2, 4, 6, 8, 2, 4]);
    let mut m = mapping("toc_template_short.xlsx", &its);
    m.requirements[0].boq_items = vec![2, 3, 4, 5, 6];
    m.requirements[1].boq_items = vec![1];
    let (b, rep) = fill(&t, &its, &m).unwrap();
    assert!(rep.structure.pass, "{:?}", rep.structure.diffs);
    assert_eq!(rep.images, 2);
    assert!(rep.image_too_small.is_empty(), "{:?}", rep.image_too_small);
    assert_eq!(rep.rows_raised, [7, 8]);
    let toc = part(&b, "xl/worksheets/sheet1.xml");
    let ht = |r: u32| -> f64 {
        let at = toc.find(&format!(r#"<row r="{r}""#)).unwrap();
        let tag = &toc[at..at + toc[at..].find('>').unwrap()];
        assert!(tag.contains(r#"customHeight="1""#), "{tag}");
        let v = &tag[tag.find(r#"ht=""#).unwrap() + 4..];
        v[..v.find('"').unwrap()].parse().unwrap()
    };
    assert!(
        ht(7) > 35.0 && ht(7) <= 409.0 && ht(8) > 35.0,
        "{} {}",
        ht(7),
        ht(8)
    );
    // Glyph height on screen at 100% = 7 dots * 4 px * placed_width / png_width (QA legib.py rule).
    let drawing = part(&b, "xl/drawings/drawing1.xml");
    let mut zip = zip::ZipArchive::new(Cursor::new(&b)).unwrap();
    for n in 1..=2 {
        let mut png = Vec::new();
        zip.by_name(&format!("xl/media/boq-evidence-{n}.png"))
            .unwrap()
            .read_to_end(&mut png)
            .unwrap();
        let w = u32::from_be_bytes(png[16..20].try_into().unwrap()) as f64;
        let at = drawing.find(&format!(r#"r:embed="rIdBoq{n}""#)).unwrap();
        let ext = &drawing[at..][drawing[at..].find(r#"<a:ext cx=""#).unwrap() + 11..];
        let cx: f64 = ext[..ext.find('"').unwrap()].parse().unwrap();
        let glyph = 28.0 * cx / 9525.0 / w;
        assert!(glyph >= 7.0, "image {n}: glyph {glyph:.1} px");
    }
}

#[test]
fn export_versions_and_never_overwrites() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("toc_export");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let t = dir.join("ToC.xlsx");
    std::fs::copy(fixture("toc_template.xlsx"), &t).unwrap();
    let before = std::fs::read(&t).unwrap();
    let its = items(&[2, 4, 6, 8]);
    let m = mapping("toc_template.xlsx", &its);
    let (p1, _) = boq_core::toc::export_toc(&t, &its, &m, None).unwrap();
    let (p2, _) = boq_core::toc::export_toc(&t, &its, &m, None).unwrap();
    assert_eq!(p1, dir.join("ToC_filled_v1.xlsx"));
    assert_eq!(p2, dir.join("ToC_filled_v2.xlsx"));
    assert_eq!(
        Mapping::load(&dir.join("ToC_filled_v1.map.json")).unwrap(),
        m
    );
    let err = boq_core::toc::export_toc(&t, &its, &m, Some(&p1)).unwrap_err();
    assert!(err.to_string().contains("not overwritten"), "{err}");
    let mut low = its.clone();
    low[0].confidence = Confidence::Low;
    assert!(boq_core::toc::export_toc(&t, &low, &m, None).is_err());
    assert!(!dir.join("ToC_filled_v3.xlsx").exists());
    assert_eq!(std::fs::read(&t).unwrap(), before, "template untouched");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn refuses_bad_input() {
    let its = items(&[2, 4]);
    let t = fixture("toc_template_j.xlsx");
    let mut low = its.clone();
    low[1].confidence = Confidence::Low;
    let m = mapping("toc_template_j.xlsx", &its);
    assert!(
        fill(&t, &low, &m)
            .unwrap_err()
            .to_string()
            .starts_with("Low row")
    );
    let mut no_nodes = m.clone();
    no_nodes.nodes = None;
    assert!(
        fill(&t, &its, &no_nodes)
            .unwrap_err()
            .to_string()
            .contains("node count")
    );
    let mut bad = m.clone();
    bad.requirements[0].boq_items = vec![9];
    assert!(
        fill(&t, &its, &bad)
            .unwrap_err()
            .to_string()
            .contains("BoQ No. 9")
    );
    let mut moved = m;
    moved.requirements[0].komponen = "Other".into();
    assert!(fill(&t, &its, &moved).is_err());
}
