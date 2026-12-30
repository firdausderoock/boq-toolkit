//! Synthetic fixtures (scripts/gen_fixtures.py) vs committed expected JSON.
//! Asserts exact part/qty/desc/label/confidence, dropped-row reasons, and that Low rows are never silent.

use boq_core::detect::Confidence;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

fn run(stem: &str) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let file = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok().map(|e| e.path()))
        .find(|p| p.file_stem().is_some_and(|s| s == stem) && p.is_file())
        .unwrap_or_else(|| panic!("fixture {stem} missing: run scripts/gen_fixtures.py"));
    let exp: Value = serde_json::from_str(
        &std::fs::read_to_string(dir.join(format!("expected/{stem}.json"))).unwrap(),
    )
    .unwrap();

    let res = boq_core::import(&file);
    if let Some(err) = exp["error"].as_str() {
        let e = format!(
            "{:#}",
            res.err()
                .unwrap_or_else(|| panic!("{stem}: expected error `{err}`"))
        );
        assert!(e.contains(err), "{stem}: error `{e}` lacks `{err}`");
        return;
    }
    let res = res.unwrap_or_else(|e| panic!("{stem}: {e:#}"));
    let got: Vec<Value> = res
        .items
        .iter()
        .map(|i| {
            let mut v = serde_json::json!({
                "part_no": i.part_no, "qty": i.qty, "description": i.description,
                "confidence": format!("{:?}", i.confidence),
            });
            if let Some(l) = &i.group_label {
                v["group_label"] = l.clone().into();
            }
            v
        })
        .collect();
    let want = exp["items"].as_array().unwrap();
    for (k, (g, w)) in got.iter().zip(want).enumerate() {
        assert_eq!(g, w, "{stem}: item {k} differs");
    }
    assert_eq!(got.len(), want.len(), "{stem}: item count\n got {got:#?}");

    // never silent: every Low row carries a reason and is counted in the report
    let lows = res
        .items
        .iter()
        .filter(|i| i.confidence == Confidence::Low)
        .count();
    assert_eq!(res.report.low, lows, "{stem}: Low count in report");
    assert!(
        res.items
            .iter()
            .filter(|i| i.confidence != Confidence::High)
            .all(|i| !i.reasons.is_empty()),
        "{stem}: non-High row without reason"
    );
    assert_eq!(res.report.kept, res.items.len());

    let hidden: Vec<&str> = exp["hidden_sheets"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(res.report.hidden_sheets, hidden, "{stem}: hidden sheets");
    if let Some(n) = exp["tables"].as_u64() {
        assert_eq!(
            res.report.tables.len() as u64,
            n,
            "{stem}: tables {:#?}",
            res.report.tables
        );
    }
    let mut reasons: BTreeMap<&str, u64> = BTreeMap::new();
    for d in res.report.tables.iter().flat_map(|t| &t.dropped) {
        *reasons.entry(d.reason.as_str()).or_default() += 1;
    }
    for (reason, min) in exp["dropped_min"].as_object().unwrap() {
        let have = reasons.get(reason.as_str()).copied().unwrap_or(0);
        assert!(
            have >= min.as_u64().unwrap(),
            "{stem}: dropped `{reason}` {have} < {min}; all: {reasons:?}"
        );
    }
    assert!(
        res.report.notes.len() as u64 >= exp["notes_min"].as_u64().unwrap_or(0),
        "{stem}: notes {:?}",
        res.report.notes
    );
}

macro_rules! fixtures {
    ($($name:ident),* $(,)?) => { $( #[test] fn $name() { run(stringify!($name)); } )* };
}

fixtures!(
    header_row1,
    header_row10,
    col_variants,
    side_by_side,
    nine_sheets,
    merged_labels,
    really_xlsx,
    legacy_biff,
    quote,
    quote_multipage,
    po,
    po_jumlah,
    items,
    scanned,
    encrypted,
    nq_wrapped,
    short_tail,
    qty_text,
    desc_continued,
    prev_dash,
    qty_synonyms,
    part_unicode,
    vol_capacity,
    letterhead_wrap,
    nq_pn_desc,
    letterhead_vary,
);

#[test]
fn every_fixture_has_a_test() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/expected");
    assert_eq!(std::fs::read_dir(dir).unwrap().count(), 26);
}
