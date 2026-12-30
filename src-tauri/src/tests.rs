use super::*;
const FIXTURES: &str = "../crates/boq-core/tests/fixtures";

#[test]
fn scan_shows_locks_without_exposing_absolute_paths() {
    let folder = Path::new(FIXTURES).join("deal").canonicalize().unwrap();
    let files = deal::scan(&folder, true).unwrap();
    assert!(
        files
            .iter()
            .any(|f| f.name.starts_with("~$") && f.unreadable)
    );
    assert!(files.iter().any(|f| f.name.starts_with("sub/")));
    assert!(
        !serde_json::to_string(&files)
            .unwrap()
            .contains(folder.to_str().unwrap())
    );
}

#[test]
fn preview_and_versioned_export() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let fixtures = Path::new(FIXTURES);
    let b = root.join("BoQ.xlsx");
    let t = root.join("ToC.xlsx");
    fs::copy(fixtures.join("deal/BoQ_SYN-server.xlsx"), &b)?;
    fs::copy(fixtures.join("toc_template_j.xlsx"), &t)?;
    let opts = Options {
        boq: 0,
        clean: true,
        toc: Some(1),
        nodes: Some(3),
    };
    let work = deal::prepare(&b, Some(&t), opts)?;
    let mut mapping = work.mapping.clone();
    mapping.requirements[0].boq_items.push(2);
    let sheets = preview::render(&work, Some(&t), &mapping)?;
    assert_eq!(sheets.len(), 3);
    let json = serde_json::to_string(&sheets)?;
    assert!(json.contains("Sheet BoQ No. 2") && json.contains("Unverified"));
    assert_eq!(fs::read_dir(&root)?.count(), 2);
    for version in 1..=2 {
        let (_, paths) = deal::export(&b, Some(&t), &work, &mapping);
        assert_eq!(paths.len(), 2);
        assert!(paths.iter().all(|p| p.ends_with(p.file_name().unwrap())
            && p.to_string_lossy().ends_with(&format!("_v{version}.xlsx"))));
    }
    assert_eq!(
        fs::read(&t)?,
        fs::read(fixtures.join("toc_template_j.xlsx"))?
    );
    Ok(())
}
