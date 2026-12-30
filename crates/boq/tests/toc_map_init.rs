use std::path::Path;
use std::process::Command;

#[test]
fn toc_map_init_writes_then_keeps_choices() {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../boq-core/tests/fixtures");
    let dir = std::env::temp_dir().join("boq-cli-tests/toc-map-init");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("map.json");
    let run = || {
        let o = Command::new(env!("CARGO_BIN_EXE_boq"))
            .args(["toc-map-init", "--template"])
            .arg(fixtures.join("toc_template.xlsx"))
            .arg("--boq")
            .arg(fixtures.join("deal/BoQ_SYN-server.xlsx"))
            .arg("--out")
            .arg(&out)
            .output()
            .unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        serde_json::from_slice::<serde_json::Value>(&std::fs::read(&out).unwrap()).unwrap()
    };
    let mut m = run();
    assert_eq!(m["nodes"], 2);
    assert_eq!(m["requirements"][0]["suggested"], serde_json::json!([2]));
    assert_eq!(m["requirements"][1]["suggested"], serde_json::json!([3]));
    assert!(
        m["requirements"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["status"] == "Unverified")
    );
    m["requirements"][0]["boq_items"] = serde_json::json!([2]);
    m["requirements"][0]["status"] = "Comply".into();
    std::fs::write(&out, serde_json::to_vec(&m).unwrap()).unwrap();
    let again = run();
    assert_eq!(
        again["requirements"][0]["boq_items"],
        serde_json::json!([2])
    );
    assert_eq!(again["requirements"][0]["status"], "Comply");
}
