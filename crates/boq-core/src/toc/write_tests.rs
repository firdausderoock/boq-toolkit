use super::*;

#[test]
fn xml_splices_keep_untouched_bytes() -> Result<()> {
    let src = "<x xmlns:p='u'>\n<p:c r='A1' s='2'><v>old</v></p:c><!--keep--><p:c r='B1'/></x>";
    let tags = elements(src)?;
    let c = &tags[1];
    assert_eq!(c.attr("r"), Some("A1"));
    let mut edits = Edits::default();
    edits.put(c.start..c.end, "<p:c r='A1' s='2'/>".into());
    assert_eq!(
        edits.apply(src)?,
        "<x xmlns:p='u'>\n<p:c r='A1' s='2'/><!--keep--><p:c r='B1'/></x>"
    );
    Ok(())
}

#[test]
fn zip_patch_keeps_raw_member_data() -> Result<()> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in [
        ("changed.xml", "old"),
        ("xl/media/image.png", "image bytes"),
    ] {
        zip.start_file(name, options)?;
        zip.write_all(bytes.as_bytes())?;
    }
    let mut source = ZipArchive::new(zip.finish()?)?;
    let result = repack(
        &mut source,
        BTreeMap::from([("changed.xml".into(), Some(b"new".to_vec()))]),
    )?;
    let mut out = ZipArchive::new(Cursor::new(result))?;
    assert_eq!(part(&mut out, "changed.xml")?, "new");
    let raw = |zip: &mut ZipArchive<_>| -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        zip.by_index_raw(1)?.read_to_end(&mut bytes)?;
        Ok(bytes)
    };
    assert_eq!(raw(&mut out)?, raw(&mut source)?);
    Ok(())
}
