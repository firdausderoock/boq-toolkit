# Spike: ToC template round-trip with `umya-spreadsheet`

Question: can `umya-spreadsheet` 3.1.1 open a real ToC workbook, write a few cells and save, without losing anything?

## Method

- Inputs: the 8 `.xlsx` files in `toc-template/`, copied to `$TMPDIR/boq-spike/` (originals read-only, never opened for write). Labelled F1–F8 below. Copies deleted after the run.
- Edit per file (`boq spike-roundtrip`):
  - ToC sheet: text into the first 3 empty, unmerged cells in the used range.
  - BoQ sheet: 3 new rows under the last used row (part / qty / description in the header's first 3 columns).
- Read-back: the saved file was reopened with `calamine`. All 12 edited cells per file came back with the right values (8/8 files).
- Compare: both packages were unzipped and every part parsed (`crates/boq-core/src/xlsx_inspect.rs`). Edited cells/rows were excluded from the diff. Style indices were resolved to their full content (font, fill, border, numFmt, alignment) and dxf ids to their dxf content, so renumbering alone does not count as a diff. Float formatting differences (`-9.99E-2` vs `-0.0999`) are ignored.
- Sample coverage: 2–5 sheets, 0–21 images, 0–39 merged ranges, 4 Excel tables (F4), data validation and conditional formatting (F5), comments with VML (F8), hyperlinks, autofilters, page setup and printer settings. **No sample has a print area**, so print area is covered by a synthetic test instead (`roundtrip_of_own_output_is_lossless_except_edits`: print area, zoom, merge; passes).

## Results (structure only)

`PASS (n)` = identical, n items compared. `n/a` = feature not in that file. `FAIL -m +a` = m items missing from output, a items added.

| Feature | F1 | F2 | F3 | F4 | F5 | F6 | F7 | F8 |
|---|---|---|---|---|---|---|---|---|
| Sheet names + order + state | PASS (2) | PASS (2) | PASS (2) | PASS (2) | PASS (5) | PASS (2) | PASS (2) | PASS (2) |
| Defined names | PASS (1) | PASS (1) | n/a | n/a | n/a | PASS (1) | PASS (1) | PASS (1) |
| Print area | n/a | n/a | n/a | n/a | n/a | n/a | n/a | n/a |
| Merged ranges | PASS (13) | PASS (17) | PASS (39) | PASS (17) | n/a | PASS (21) | PASS (21) | PASS (21) |
| Column widths ¹ | PASS (12) | PASS (13) | FAIL -1 +1 | PASS (12) | PASS (24) | FAIL -1 +1 | FAIL -1 +1 | PASS (12) |
| Row heights | PASS (12) | PASS (12) | PASS (144) | PASS (58) | PASS (308) | PASS (17) | PASS (17) | PASS (17) |
| Images (`xl/media`, by hash) | PASS (9) | PASS (12) | n/a | PASS (12) | n/a | PASS (20) | PASS (21) | PASS (21) |
| Image anchors (`xl/drawings`) | PASS (9) | PASS (12) | n/a | PASS (12) | n/a | PASS (20) | PASS (21) | PASS (21) |
| Cell values (unedited) | PASS (97) | PASS (387) | PASS (349) | PASS (302) | PASS (997) | PASS (300) | PASS (300) | PASS (299) |
| Cell styles (resolved) ² | PASS (127) | PASS (417) | PASS (889) | PASS (343) | PASS (1326) | PASS (322) | PASS (322) | **FAIL -108 +108** |
| Styles count | PASS (8) | PASS (8) | PASS (8) | PASS (8) | PASS (8) | PASS (8) | PASS (8) | PASS (8) |
| Data validation | n/a | n/a | n/a | n/a | PASS (4) | n/a | n/a | n/a |
| Conditional formatting | n/a | n/a | n/a | n/a | PASS (4) | n/a | n/a | n/a |
| Zoom | PASS (2) | PASS (2) | PASS (2) | PASS (2) | PASS (5) | PASS (2) | PASS (2) | PASS (2) |
| Sheet view (freeze panes, selection) | PASS (2) | PASS (2) | PASS (2) | PASS (2) | PASS (5) | PASS (2) | PASS (2) | PASS (2) |
| Page setup / margins | PASS (2) | PASS (3) | PASS (3) | PASS (2) | PASS (6) | PASS (4) | PASS (4) | PASS (4) |
| Autofilter | PASS (1) | PASS (1) | n/a | n/a | n/a | PASS (1) | PASS (1) | PASS (1) |
| Excel tables ³ | n/a | n/a | n/a | **FAIL -4 +4** | n/a | n/a | n/a | n/a |
| Hyperlinks | n/a | PASS (2) | n/a | PASS (2) | n/a | PASS (2) | PASS (2) | PASS (3) |
| Comments (ref + text hash) | n/a | n/a | n/a | n/a | n/a | n/a | n/a | PASS (19) |
| Package parts ⁴ | PASS (23) | PASS (27) | PASS (13) | **FAIL -5** | FAIL -1 | PASS (37) | PASS (38) | PASS (40) |
| Workbook props ⁵ | FAIL -2 +2 | FAIL -2 +2 | FAIL -2 +2 | FAIL -2 +2 | FAIL -2 +2 | FAIL -2 +2 | FAIL -2 +2 | FAIL -2 +2 |
| Sheet elements ⁵ | +2 | +2 | +1 | +2 | +5 | +2 | +2 | +2 |
| Workbook extLst ⁵ | FAIL -2 | FAIL -2 | FAIL -3 | FAIL -2 | n/a | FAIL -3 | FAIL -3 | n/a |

Formulas: none of the 8 files has formulas, so formula preservation was not tested on real files.

### What breaks and why (checked against the umya 3.1.1 source)

1. **`shrinkToFit` alignment is dropped** (F8: 108 cells). umya's `Alignment` struct only models horizontal, vertical, wrapText, textRotation and indent. Cells set to "shrink to fit" lose it, so long text overflows or clips. **Visible change.**
2. **Excel table formatting is dropped** (F4: 4 tables). On every table, the `headerRowDxfId`, `dataDxfId` and `*BorderDxfId` references are removed, and `showRowStripes` goes from 1 to 0. Ranges, names and columns survive. **Visible change** (header and body formatting fall back to the table style).
3. **Power Query / data connections are dropped** (F4). `customXml/*` (DataMashup) and `xl/connections.xml` are not written. The data shown in cells survives, but the queries are gone. `xl/persons/person.xml` (threaded-comment authors) is dropped in F4 and F5; neither file has threaded comments, so nothing visible is lost.
4. **Phantom column widths** (worked around in the spike). `Worksheet::cell_mut()` creates a `<col width="8.38" customWidth="1">` for every column it touches that had no `<col>` entry. The reader does the same for hyperlink cells. Unless removed, this changes the width of untouched columns. The spike drops them after editing (`phantom_cols` counter, 1–3 per file). Any production writer must do the same.
5. ¹ The remaining column diff only forces `customWidth="1"` on one column with an unchanged width. Not visible.
6. ⁵ Harmless rewrites: `calcId` is reset (Excel recalculates on open and may ask to save on close), `defaultThemeVersion` is dropped, `filterPrivacy="1"` and `<phoneticPr>` are added, and the workbook `extLst` is dropped (chart-tracking flag, calc-feature list, compat version). No visible effect.

### Clean BoQ export (fresh file)

`boq clean <file>` / `clean::clean_bytes` (moved out of the spike) passes (test `clean_export_layout_and_versions`):
- one sheet `BoQ`, headers `Product # | Qty | Product Description` at B5, data from B6, nothing above or left of B5
- no tables, autofilter, conditional formatting, data validation, merges or images
- no cell styles (every cell uses default xf 0); `fills=2` (only the 2 mandatory defaults)
- read back with `calamine`: strings and numbers as written

## Verdict

**Use umya for fresh exports. Do not use it as the general editor for customer templates.**

- **Clean BoQ export:** umya is fine. Use it.
- **ToC template fill:** 5 of 8 files round-trip without visible loss (F1, F2, F3, F6, F7), as long as the phantom `<col>` workaround is applied. 3 of 8 lose something real: shrink-to-fit (F8), table formatting (F4), Power Query (F4). A template tool that silently changes how a customer's file looks is not acceptable, so umya fails as the general template writer.

**Recommended fallback for template fill: patch the zip directly.** Copy every part of the package byte-for-byte. Only rewrite the `<c>` elements being filled in the target `xl/worksheets/sheetN.xml`, using `t="inlineStr"` so `sharedStrings.xml` stays untouched, and keep the existing `s=` style index of each cell. If new rows are appended, update `<dimension>` and any autofilter/table `ref`. This needs only the `zip` crate (already a dependency) plus the small XML reader in `boq-core::xml`, and the comparison harness in this spike can prove it lossless. Estimated at 300–400 lines. Before building it, confirm with the owner which ToC cells the app writes, since that sets the scope.

Not verified here: opening the outputs in Excel itself (repair prompts). That needs a manual QA check on the final writer.

## Reproduce

```sh
source ~/.cargo/env
cargo build
mkdir -p "$TMPDIR/boq-spike/in" && cp toc-template/*.xlsx "$TMPDIR/boq-spike/in/"
./target/debug/boq spike-roundtrip "$TMPDIR/boq-spike/out" "$TMPDIR/boq-spike/in/"*.xlsx          # counts only
./target/debug/boq spike-roundtrip "$TMPDIR/boq-spike/out" "$TMPDIR/boq-spike/in/"*.xlsx --json   # full diff: contains cell values, keep out of repo
./target/debug/boq clean-export "$TMPDIR/boq-spike/clean.xlsx"
# then delete $TMPDIR/boq-spike
```
