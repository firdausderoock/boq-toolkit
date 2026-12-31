# boq-core backend notes

No server: `boq-core` is a pure Rust library and `boq` is its CLI. The desktop UI calls the library directly.

## Run

```sh
source ~/.cargo/env
cargo build --release
./target/release/boq import <files…>          # human report; exit 2 on any error or Low row
./target/release/boq import <files…> --json   # items + report, one object per file
./target/release/boq scan <folder> [--no-subfolders] [--json]   # classify deal folder files (read-only)
./target/release/boq clean <file> [--out <path>]   # clean BoQ; default <stem>_clean_v<N>.xlsx next to file
./target/release/boq toc-map-init --template <xlsx> --boq <file> [--out map.json]   # suggested ToC mapping
./target/release/boq toc --template <xlsx> --boq <file> --map <json> [--out <xlsx>]  # filled ToC _filled_vN
```

## ToC template + mapping (`crates/boq-core/src/toc/`)

```rust
boq_core::toc::parse_template(path: &Path) -> Result<Template>
boq_core::toc::Mapping::init(&Template, &[Item], nodes: Option<u32>, old: Option<Mapping>) -> Mapping
boq_core::toc::suggest(komponen: &str, spec: &str, items: &[Item]) -> Vec<u32>   // 1-based BoQ No
```

- Header found by text: `No`, `Spesifikasi yang dibutuhkan`, `No`, `Spesifikasi yang diberikan|ditawarkan`, optional
  `Jumlah|Jumblah`, `Keterangan`. Letters come from the file. Requirement rows = non-empty No + Komponen below the
  header (and below the `Komponen` sub-header when present).
- BoQ sheet = a sheet with No, Qty, Product #/Number and Description headers; `Qty Per-Unit`/`Qty/Server` = `per_unit`.
- Not side-by-side: error starts with `not a side-by-side ToC: `.
- Mapping JSON: `{nodes, requirements:[{row, no, komponen, boq_items, url, text, status, suggested}]}`.
  `status` is `Comply|Unverified` only (`Not Comply` fails to load). No items/url/text = `Unverified` on read and write.
  `suggested` is a hint, never evidence. Re-run keeps rows whose `row` + `komponen` still match; suggestions refresh.
- `toc-map-init` refuses a BoQ with Low rows, writes via temp file + rename (old map survives a failed write).

## ToC fill + export (`toc/fill.rs`, `toc/sheet.rs`, `toc/book.rs`, `toc/write.rs`, `toc/images.rs`, `toc/place.rs`, `toc/export.rs`)

```rust
boq_core::toc::fill(template: &Path, items: &[Item], mapping: &Mapping) -> Result<(Vec<u8>, TocReport)>
boq_core::toc::export_toc(template, items, mapping, out: Option<&Path>) -> Result<(PathBuf, TocReport)>
```
```sh
./target/release/boq toc --template <xlsx> --boq <file> --map <json> [--out <xlsx>] [--json]   # exit 2 on structure diff
```
- Zip patch: every part `raw_copy_file`d; only the ToC sheet, BoQ sheet, `xl/workbook.xml` (`_xlnm._FilterDatabase`),
  table parts and the image parts below are rewritten, by byte span; untouched XML bytes stay as they were. Cells
  become `inlineStr`, keep `s=`. Merged cells written at the top-left anchor. Comments and VML are never touched.
- Images: every picture anchor on the ToC sheet drawing is removed (`twoCellAnchor`, `oneCellAnchor`,
  `absoluteAnchor`), with its drawing rel, the media part when no other rel uses it, and `[Content_Types]` entries that
  become unused. Then one price-free `toc::png` table (No, Qty, Product #, Description of the mapped BoQ rows) per
  source cell with `boq_items` is added as `xl/media/boq-evidence-N.png` in a two-cell anchor (`editAs="oneCell"`)
  inside that row's merged offer area, scaled to fit. It sits in the free band of the cell: under the text for
  top/centre-aligned cells, above it for bottom-aligned cells (Excel default; all 6 real templates). A sheet with no
  drawing gets a new `xl/drawings/boq-evidence-N.xml`.
  ponytail: text height is estimated at 16 px per line; long wrapped source text can be overlapped. Measure text when QA hits it.
- ToC: offer header (row under header, offer col) = BoQ No. 1 description; `Jumlah` = nodes; offer No = requirement
  No; source = `Sheet BoQ No. 2 & 41`, url, text (one per line; empty when none); status `Comply|Unverified`.
  The row-under-header cells are written only when no header merge reaches down into them (e.g. Jumlah `I4:I5`);
  otherwise left alone and listed in `header_skipped`.
  Old values are always overwritten or cleared. The `<hyperlink>` on a rewritten source cell is dropped.
- BoQ sheet: rows from header+1, template columns only. New cells take the style of the first data row's cell
  in that column. Old-deal rows below the new BoQ are cleared (role columns only). Range growth (`<dimension>`,
  sheet autoFilter, `_FilterDatabase`, each table `ref` + autoFilter) only when it starts at the header row; never shrinks.
- Qty Per-Unit = qty / nodes when divisible; else empty + `per_unit_flags`. Never rounded.
- Refuses: Low rows, empty BoQ, mapping row/komponen not in template, `boq_items` outside 1..=len, missing/zero
  `nodes` when the template has Jumlah or Qty Per-Unit.
- `TocReport.structure`: `xlsx_inspect::compare` of template vs output, excluding touched cells/new rows; the
  hyperlinks/autofilter/tables/defined-names features are allowed to differ only when this fill changed them. When
  images changed, `media` and `anchors` may differ, `parts` only for `xl/media/*`, `xl/drawings/*` (not `.vml`) and
  `xl/worksheets/_rels/*`, and `sheet_elements` only for the ToC `<drawing>`. Comments and VML must match exactly.
- `TocReport.images` = generated pictures; `screenshots_needed` = requirements with url/text but no BoQ items (the
  owner pastes those screenshots in Excel).
- Picture legibility: target 8 px glyph height on screen at 100% zoom (7 font dots x 4 px x placed/PNG width), floor
  7 px. The Description column wraps so the PNG fits the offer cell width at that scale (min 12 chars). If the cell's
  free band is too short, the ToC row's `ht` is raised (`customHeight="1"`, max 409 pt) and listed in `rows_raised`;
  the structure check excludes those rows' `row_heights` entries. Anything still under 7 px is in `image_too_small`.
- Export: `<template stem>_filled_v<N>.xlsx` next to the template (first N where neither the xlsx nor
  `.map.json` exists), or `--out`; mapping saved as `<out stem>.map.json`. Nothing is overwritten.

Real-image smoke check: 6/6 templates passed structure check. Removed 95 old pictures, inserted 59 PNGs, and
flagged 6 URL-only rows. Comments/VML payloads matched byte-for-byte. Originals were unchanged; scratch copies
and thumbnails were deleted. Quick Look showed two aligned, bordered tables with gray evidence images on the offer
side. Preview shifted pictures left across a column border, including in the input workbook; verify final placement
in Excel. Preserving existing bottom alignment places images above the text in those cells, not below.
Legibility re-run: before 55 pictures at min 1.3 / median 7.5 px
glyphs, 24 under 7 px; after min 7.7 / median 8.0 px, 0 under 7 px, 32 rows raised, 0 `image_too_small`, 6/6 structure pass.

## Scan API (`crates/boq-core/src/scan.rs`, app flow steps 1–3)

```rust
boq_core::scan_folder(dir: &Path, include_subfolders: bool) -> Result<Vec<FoundFile>>  // read-only
boq_core::scan::node_count(items: &[Item]) -> Option<u32>
```

`FoundFile { path, name (relative, `sub/x.pdf`), kind, reason, unreadable, error?, default_selected, summary? }`,
`kind` = `boq | nq | po | toc | tender_spec | other` (snake_case JSON).
`Summary { format, units (sheets / DOCX tables / PDF pages), items, high, medium, low, nodes? }`.

- Skipped: `~$*` lock files, dot files/folders. Subfolders: one level only.
- Own outputs (`*_clean_v<N>.xlsx`, `*_filled_v<N>.xlsx`, `*.map.json`, by name) are listed as `other`, unticked, not read,
  reason `previous output of this app (not read)`.
- Read: xlsx/xlsm/xls/xlsb/ods/csv/docx/pdf up to 100 MB. Other types are listed as `other` (or by filename), not read.
- Classification, first hit wins: ToC header text `Spesifikasi yang dibutuhkan|diberikan|ditawarkan` → NQ header
  `Item, Qty, Part#` (in order) + `Description` → `Purchase Order` / `Pesanan Pembelian` above the first table →
  filename (`NQ<digits>`, `toc`, `PO`/`PO<digits>` word, `rks|kak|tor|spesifikasi|spec|spek`) → any line-item table = BoQ →
  filename `boq|cf|bom|config` → other. `reason` says which rule fired.
- `unreadable` = the reader failed (scanned PDF, password, corrupt); `error` holds the sentence. Kind still comes from the filename.
- `default_selected`: readable BoQ / NQ / ToC. PO is reference only (unticked), spec and other unticked.
- `nodes`: qty of the first non-Low `configure-to-order` / `CTO` line, else item 1 if it mentions server/node; `None` = ask.
  The UI shows it as an editable default.

## Clean export (`crates/boq-core/src/clean.rs`)

```rust
boq_core::export_clean(items: &[Item], src: &Path, out: Option<&Path>) -> Result<PathBuf>
boq_core::clean::clean_bytes(items: &[Item]) -> Result<Vec<u8>>
```

One sheet `BoQ`: `Product # | Qty | Product Description` at B5, data from B6, no styles/tables/filters/merges
(umya fresh file). `part_no` already has option codes stripped by the detector. Refuses any Low row or an empty list.
Files are created with `create_new`: the next free `_clean_v<N>` is used, and an existing `--out` is an error, never overwritten.

## Import API (`crates/boq-core/src/import.rs`)

```rust
boq_core::import(path: &Path) -> anyhow::Result<ImportResult>   // reads only, never writes
boq_core::import::import_bytes(bytes: &[u8], name: &str) -> Result<ImportResult>
boq_core::import::text_lines(path: &Path) -> Result<Vec<String>>   // free text for spec lines
```

`text_lines` gives one line per sheet row, PDF line, DOCX paragraph or DOCX table row (cells joined by a space), blank
lines dropped. Same format sniffing and errors as `import` (scanned PDF, password).

Both are pure and `Send`, so the UI can run them on a worker thread.

`ImportResult { file, format, items: Vec<Item>, report: Report }`

- `Item { part_no, qty, description, group_label?, source { file, sheet? | page?, row }, confidence: High|Medium|Low, reasons[] }`
- `Report { tables[], hidden_sheets[], notes[], kept, dropped, high, medium, low }`
- `TableReport { location, part_col, qty_col, desc_col, items, high, medium, low, blank_rows, labels[], dropped[{at, reason, text}] }`

**UI contract:** a Low row must block export until the user confirms or edits it. `qty` is 0 only on Low rows; `part_no` is empty only on Low rows (`qty but no readable part number`). Every non-High row has at least one reason. Errors are plain sentences, e.g. `scanned PDF (no text layer, 2 page(s)): not supported…`, `password-protected PDF: not supported`, `unsupported file type…`.

## Data flow

1. `sniff`: the format comes from magic bytes, never the extension. `PK` zips are told apart by their parts (`word/document.xml` = DOCX, `xl/workbook.xml` = xlsx, `xl/workbook.bin` = xlsb, `content.xml` = ods). CFB (`D0CF11E0`) is xls, or an encrypted OOXML file when it holds `EncryptedPackage`. Then `%PDF-`, then UTF-8 text = CSV.
2. A reader turns the file into a `Grid` of string rows:
   - Excel (calamine): cached values. Hidden and very-hidden sheets are skipped and listed.
   - CSV: quotes; the delimiter (`,` `;` or tab) is guessed from the first line.
   - DOCX: top-level `w:tbl` → rows. `gridSpan` is padded and `vMerge` continuation cells are blanked. A table that does not open with a header ends the previous table.
   - PDF (`pdf-extract` + `lopdf`): glyph positions are grouped into lines, runs (gap > 0.8 em) and words. Column bands come from the x-ranges of item lines and are mapped to the nearest header. Words are placed by band. Lines closer than 0.9 em with no new part number merge into one row (multi-line cells). Lines above the first header on each page are marked as letterhead.
3. `detect::detect` (format-neutral, all rules in `detect.rs`):
   - Header row = ≥2 of part/qty/desc by synonym. A repeated core field starts a side-by-side table.
   - A table ends after 3 blank rows, at a different header, or at the sheet edge. Identical headers in PDF/DOCX are dropped as repeats (pages joined).
   - Part column = the part-like header with the most part numbers. Fallback: the column holding part numbers on ≥ half of the rows with a qty (Medium).
   - Qty column must not look like money (`jumlah` resolved by values). qty × unit = total is checked when one unit and one total column exist.
   - Rows: total/subtotal and page footers are dropped. Text in the part column (or a second part-like column such as `iconid`, or a merged label row) becomes `group_label`. Option rows are dropped: blank part + `Factory …` desc, an option code alone, or the previous part plus an option suffix (3 chars separated, 3–4 glued, never containing `-`). A row with a qty but no readable part is a Low item, never dropped. Standalone `PN OPT` (3-char `OPT`) is stripped to `PN`; other short tails stay and make the row Low. Qty text with `,` or a 3-digit group (`1.000`) is Low `qty ambiguous`. Wrapped PDF Part# is joined (Medium); PDF description continuation lines are appended (Medium), also across a page break.

## Choice of PDF crate

`pdf-extract 0.12` (pure Rust, on `lopdf 0.42`) was chosen because:

- its `OutputDev` trait exposes every glyph with a transform matrix, width and font size, which is what column detection needs;
- it adds no native library, so the build stays one `cargo build` on macOS and Windows;
- it is MIT-licensed;
- `lopdf` gives a clean error for encrypted files.

Pdfium would extract better from odd PDFs, but it means shipping a 5–10 MB native binary per platform. That is not worth it while PO import is best effort (owner decision 4). Panics inside pdf-extract (bad fonts) are caught and turned into errors.

## Tests

- `cargo test --locked`: unit tests plus `crates/boq-core/tests/import_fixtures.rs` and `tests/scan_folder.rs`
  (synthetic deal folder `tests/fixtures/deal/`: classification, counts, node count, clean layout, versioning,
  and source bytes + mtime unchanged).
- Fixtures are generated by `uv run --script scripts/gen_fixtures.py` (synthetic data only) into `crates/boq-core/tests/fixtures/`. Expected JSON comes from the generator's own annotations, not from Rust output. Re-run the script after changing a layout and commit both fixtures and expected JSON.
- Real-sample smoke runs stay local (counts only). Real files are never committed.

## Spec parser (`crates/spec-match`, pure, no I/O)

```rust
spec_match::parse(input: &str) -> Vec<SpecLine { text, parsed }>   // one per non-empty trimmed line
spec_match::parse_line(line: &str) -> Parsed::Constraints(Vec<Constraint>) | Parsed::Unparsed { reason }   // NOT_PARSED | AMBIGUOUS
```

- `Constraint { component, attr, op, value, value_hi, unit, equivalent_ok, note, raw }`; `raw` = source clause.
- Clauses split on `;` and `, ` (bare `2,4` stays a decimal). Component carries over to later clauses in the line.
- Ops: `min.`/`minimal`/`minimum`/`sekurang-kurangnya`/`atau lebih` = `ge`; `maks.`/`maksimal`/`tidak lebih dari` = `le`;
  `antara X–Y` = `range` (`value_hi`); none = `eq`. `hingga`/`sampai` = `ge` on `max_capacity`. `setara` anywhere sets
  `equivalent_ok` for the whole line.
- Units: `gb`/`tb` (decimal, `note` says so), `ghz`, `core`, `w`, `gbps` (GbE, Gb/s, Gbps; `Gb` on NIC/HBA), `u`, `port`,
  `year` (tahun), `count` (`x`, buah, unit), `level` (RAID levels 0/1/5/6/10/50/60).
- Numbers: `2,4` = `2.4` = 2.4. One `.`/`,` kind with exactly 3-digit groups (`1.000`, `1,600`) = thousands before
  `w`/`gb`/`count`, decimal before `ghz`, else `AMBIGUOUS`. Both marks: the last is the decimal (`1.000,5` = `1,000.5`
  = 1000.5). Digit groups split by a space (`1 000 W`) = `AMBIGUOUS`. NBSP / narrow NBSP = space. Any `AMBIGUOUS`
  value makes the whole line `Unparsed { reason: AMBIGUOUS }`.
- Component words also include `accelerator`/`akselerator` (GPU) and `adapter` (NIC), for QuickSpecs descriptions.

## QuickSpecs index (`spec_match::index_library`)

```rust
spec_match::index_library(dir: &Path, cache_dir: &Path) -> io::Result<Library { rows: Vec<Row>, report: IndexReport }>
spec_match::index_library_with(dir, cache_dir, progress: FnMut(done, total))   // same, reports before each file and at the end
```

- Reads every `*.pdf` under `dir` (recursive, dot-files skipped) with `pdf-extract`, page by page. Never writes there.
- `Row { sku, description, file, page, raw_line, platform, attrs }`. `file` is relative to `dir`; `page` is 1-based;
  `attrs` = `{component, attr, value, unit}`, same units and attribute names as the spec parser. The component is the
  row's product kind (first match: HBA, GPU, RAID/controller, CPU, memory, storage, power supply, NIC/adapter,
  Tech Care/warranty), not the nearest keyword, so `8GB Cache ... Storage Controller` is RAID cache and
  `3-year Warranty ... HDD` is storage. Accessory rows (cable, cord, lug, battery, capacitor, bracket, blank,
  enablement, transceiver) and rows with no kind keep only `U` (always chassis height); a no-kind row with a link
  speed is a NIC (speed and ports). Compact tables' `2p`/`4p` are ports. A bare `2x` is never a count. `RAID 1` on a
  RAID row is a level.
- Model-agnostic. A row is a text line with one cell that is wholly an HPE part number (boq-core `split_pn` shape,
  upper case, 3+ digits, not a model name like `DL380`) plus a text cell beside it. Cells split on gaps wider than 1 em.
  If the SKU is the first cell, the description follows it; otherwise the description comes before it. A description
  wrapped onto a 2nd line keeps only its 1st line.
- `platform` = first `<model> GenN` on the first of the first 3 readable pages that names a model (`DL385 Gen11`,
  `DL380a Gen12`; a title split over cover lines still counts); else the first bare model (`XD685`); else the file stem.
- `IndexReport { files, pages, rows, unreadable_pages: [{file, page}], ms, reindexed, file_info: [{file, platform,
  pages, rows, error}] }`. A page with no text (scanned) or one that pdf-extract fails on is listed in
  `unreadable_pages`, with no OCR. A file that will not open (corrupt, password) gets `error` and counts 0 pages.
- Cache: `cache_dir/quickspecs-index.json`, keyed by relative path with mtime (ns) + size. Only changed files are read
  again, entries for deleted files are dropped, and a missing, corrupt or old-version cache triggers a full re-index.
  The file is written to a `.tmp` first and then renamed.
- Fixtures: `uv run --script scripts/gen_fixtures.py spec_library` writes 3 synthetic PDFs to
  `crates/spec-match/tests/fixtures/library/`: an Intel-style file with the SKU on the right, an AMD/GPU-style file with
  the SKU first and no generation, and one file with an image-only page.

## Matcher (`spec_match::match_lines`)

```rust
spec_match::match_lines(lines: &[SpecLine], lib: &Library, platforms: &[&str], top_n: usize)
    -> Matches { results: Vec<MatchResult>, searched_files: Vec<String> }
MatchResult { line, constraint: Option<Constraint>, platform: Option<String>, equivalent_ok, verdict }
Verdict = Meets { best, more } | CannotMeet { near_miss } | Unverified { reason }   // serde tag "verdict"
Candidate { sku, description, platform, value, citation: Citation { file, page, raw_line } }
```

- One result per constraint per platform (platforms sorted by name). `platforms` filters by exact name, case-insensitive (empty = all);
  `searched_files` lists the files searched after the filter (files with a whole-file error excluded), so a Cannot meet
  reads as "not in these files".
- Candidates: rows of the same component with the same attribute (TB and GB convert). Ranked by overshoot over the
  bound (exact fit first), then by the shorter source line, then SKU. `Meets` holds up to `top_n` (min 1).
- `Citation` has private fields and `Citation::new` refuses an empty file, page 0 or a blank line, so a Meets cannot
  exist without a citation.
- Cannot meet = rows have the attribute but none fits; `near_miss` is the closest. Unverified reasons: `not parsed`, `ambiguous number: …`,
  `no <component> rows in the searched files`, `no <component> <attr> value found`, a memory total above the largest
  module (total depends on module count), a RAID level no SKU row names (levels sit in controller text), and the CPU
  vendor rule.
- Whole-part rule: a row fits only if it also meets every other value the same line asks of that component and that
  the row states (`4 port 25 GbE` needs one 4-port 25Gb card, not a 4-port 1Gb card plus a 2-port 25Gb card). When
  the line asks one attribute of the component twice it names several parts (`2 port 10GbE dan 2 port 25GbE`), and
  only values from the same clause (split at `dan`, `, `, `;`, value `/` value) belong to one part. A
  storage line naming one interface (`NVMe`, `SAS`, `SATA`) only fits rows naming it. If only such partial rows fit,
  the verdict is Cannot meet with the best partial row as nearest.
- CPU vendor rule: a line that names Intel/Xeon (or AMD/EPYC) without `setara` restricts to that vendor; a fitting row
  of the other vendor gives Unverified with its SKU, not Cannot meet. With `setara`, or with no vendor named, both count.
  Row vendor comes from description words (Xeon/Intel, EPYC/AMD).

## Export (`spec_match::{to_tsv, to_xlsx}`)

- Columns: Spec line | Parsed constraint | Platform | SKU | Description | Verdict | Source (file p.N) | Source line.
  One row per Meets candidate, near-miss or Unverified result. No price column; rows carry no prices.
- `to_tsv`: header + rows, tab-separated, `\n` ends. Whitespace in cells collapses to one space; a cell starting with
  `= + - @` gets a leading `'` so Excel pastes it as text.
- `to_xlsx(m, path)`: writes `<stem>_v<N>.xlsx` next to `path`, first free N, and returns it; `path` itself is never
  written. Sheet `Spec match`: searched files at B2, headers at B5, data from B6, plain cells. Bytes go to a dot temp
  file (boq-core `clean::write_new`), then a hard link claims the final name, which fails if it exists. No overwrite
  and no partial file under the final name.
