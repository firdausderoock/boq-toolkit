use super::*;
use std::collections::BTreeMap;

const SHEET: &str = concat!(
    r#"<worksheet xmlns="m" xmlns:r="r"><dimension ref="B2:H3"/><sheetData>"#,
    r#"<row r="2" spans="2:8"><c r="B2" s="3" t="s"><v>0</v></c><c r="G2" s="7" t="s" vm="1"><v>1</v></c><c r="H2" s="7"/></row>"#,
    r#"<row r="3" ht="20" customHeight="1"><c r="B3" s="4"><v>9</v></c><c r="E3" s="5"/></row>"#,
    r#"</sheetData><mergeCells count="1"><mergeCell ref="G2:H2"/></mergeCells>"#,
    r#"<hyperlinks><hyperlink ref="G2" r:id="rId1"/></hyperlinks><!--keep--><legacyDrawing r:id="rId2"/></worksheet>"#
);

fn edit(cells: &[((u32, u32), Value)], template_row: Option<u32>) -> SheetEdit {
    SheetEdit {
        cells: cells.iter().cloned().collect::<BTreeMap<_, _>>(),
        template_row,
        sources: cells.iter().map(|(coord, _)| *coord).collect(),
    }
}

#[test]
fn rewrites_cells_inline_keeping_style() -> anyhow::Result<()> {
    let e = edit(
        &[
            ((2, 7), Value::Text("A & <b>\n2".into())),
            ((3, 1), Value::Number(12)),
            ((3, 4), Value::Empty),
            ((3, 2), Value::Text("new".into())),
        ],
        None,
    );
    let (xml, out) = patch_sheet(SHEET, &e)?;
    assert!(xml.contains(
        r#"<c r="G2" s="7" t="inlineStr"><is><t xml:space="preserve">A &amp; &lt;b&gt;"#
    ));
    assert!(
        xml.contains(r#"<c r="B3" s="4"><v>12</v></c><c r="C3"><is>"#)
            || xml.contains(r#"<c r="B3" s="4"><v>12</v></c><c r="C3" t="inlineStr">"#)
    );
    assert!(xml.contains(r#"<c r="E3" s="5"/>"#));
    assert!(xml.contains(r#"<c r="B2" s="3" t="s"><v>0</v></c>"#));
    assert!(!xml.contains("hyperlink"), "dropped link to rewritten G2");
    assert!(xml.contains(r#"<!--keep--><legacyDrawing r:id="rId2"/>"#));
    assert_eq!(out.dropped_links, ["G2"]);
    Ok(())
}

#[test]
fn merged_cell_writes_go_to_anchor() -> anyhow::Result<()> {
    let (xml, _) = patch_sheet(SHEET, &edit(&[((2, 7), Value::Text("x".into()))], None))?;
    assert!(xml.contains(r#"<c r="G2" s="7" t="inlineStr"><is><t xml:space="preserve">x</t></is></c><c r="H2" s="7"/>"#));
    let both = edit(
        &[
            ((2, 6), Value::Text("a".into())),
            ((2, 7), Value::Text("b".into())),
        ],
        None,
    );
    assert!(patch_sheet(SHEET, &both).is_err());
    Ok(())
}

#[test]
fn new_rows_copy_template_row_and_grow_dimension() -> anyhow::Result<()> {
    let e = edit(
        &[
            ((5, 1), Value::Number(1)),
            ((5, 4), Value::Text("d".into())),
            ((4, 1), Value::Empty),
        ],
        Some(3),
    );
    let (xml, out) = patch_sheet(SHEET, &e)?;
    assert!(xml.contains(r#"</row><row r="5" ht="20" customHeight="1"><c r="B5" s="4"><v>1</v></c><c r="E5" s="5" t="inlineStr">"#));
    assert!(xml.contains(r#"<dimension ref="B2:H5"/>"#));
    assert_eq!(out.new_rows, [5]);
    Ok(())
}

#[test]
fn untouched_sheet_is_byte_identical() -> anyhow::Result<()> {
    assert_eq!(
        patch_sheet(SHEET, &edit(&[((3, 6), Value::Empty)], None))?.0,
        SHEET
    );
    Ok(())
}
