# Line-item detection spec (v0.1, draft for owner review)

Goal: extract `part_no`, `option`, `qty`, `description` from BoQ/CF/quote/PO/NQ files.
Rule: never silent. Every row is High / Medium / Low; Low blocks export.

Derived from 60 local samples (structure only, no values recorded):
21 xlsx + 1 mislabelled `.xls`, 8 quote DOCX, 8 quote PDF, 10 PO PDF, 4 NQ PDF, 8 ToC xlsx.

## 1. File open
- Detect format by magic bytes, not extension (`PK` zip = xlsx/docx, `D0CF` = real xls, `%PDF`).
  Sample: one `.xls` is really xlsx.
- Excel: `calamine`, cached values. Word: DOCX table XML. PDF: text layer with word positions.
- PDF with no text layer = "scanned, not supported" (3/10 POs). No guessing.

## 2. Header synonyms (seen in samples)
| Field | Synonyms |
|---|---|
| part | `product #`, `product number`, `part number`, `part#`, `pn`, `product`, `material/model`, `iconid`, `nama barang` (PO) |
| qty | `qty`, `quantity`, `hp qty`, `jumlah` (only if not money), `jml`, `vol` / `vol.` / `volume` (exact header only, and only when the row has no other qty header; `Vol (TB)`, `Volume Size` are never qty; cells with decimals or units make every row Low), `q'ty` / `q’ty` |
| desc | `description`, `product description`, `desc`, `uraian`, `nama barang` |
| ignore | `price`, `list price`, `net price`, `unit price`, `total price`, `disc`, `item`, `no`, `serial number`, `deal number`, `product line`, `um`, `satuan` |

Match = normalise (lowercase, collapse spaces incl. NBSP, strip `:`), then exact or contains.
Header row = first row in top 80 with ≥2 fields. Header row may be row 1 to row 10.

## 3. Column order varies, never assume position
Seen: `Qty | Product # | Desc`, `Product # | Qty | Desc`, `Product Number | Qty | Desc | Price`,
`No | Part Number | Desc | Qty | Unit | Total`, `Item | Qty | Part# | Desc | List | Net`.
Part column may be col A, B or C.

## 4. Multiple tables
- Multiple tables per sheet: two side-by-side tables on one sheet (gen12 sample, cols B–D and G–I).
  Scan headers across full row; each header group = own table.
- Multiple tables per workbook: one config per sheet (up to 9 sheets). Hidden sheets skipped by default, listed in report.
- PDF/DOCX: tables repeat header on every page; join pages into one table, drop repeated headers.
- End of table: 3 blank rows, `total`/`subtotal`/`grand total` row, or next header.

## 5. Part number parsing
Normalise: uppercase, NBSP to space, trim. Part cells also drop zero-width chars (U+200B–U+200D,
U+2060, U+FEFF), map U+2010–U+2015 / U+2212 to `-`, and close spaces around `-` when the joined
token is a valid part (`Q2A04 -B21` → `Q2A04-B21`).
Split one cell into `part_no` + `option`:
| Cell shape | part_no | option |
|---|---|---|
| `P12345-B21` | P12345-B21 | |
| `P12345-B21 0D1` / `P12345-B21#0D1` / `P12345-B21  0D1` | P12345-B21 | 0D1 |
| `R0Q70A`, `S2A41AAE`, `HU4A6A5`, `HU4A6A5 R4Q` | base | trailing 3-char code |
| `HU4A6A50C4V`, `P12345-B210D1` (glued) | base | glued 3–4 char code |
| `Q2A09AA S`, `P1-B21 0D`, `P1-B21 0C4V` | as-is, **Low** `part number shape unknown` | never stripped |
| `123456-B21` (all-digit prefix, older HPE) | as-is | |

Regex (to tune in tests):
`^([A-Z0-9]{5,7}-[A-Z0-9]{3}|[A-Z0-9]{5,10})(?:\s*#?\s*([A-Z0-9]{3}))?$`
Covers 2,162 of 2,228 part-column cells in Excel samples. The 66 misses are
section labels (`1_Server ...`, model names), which become group labels, not items.

Rows with blank part but qty + desc (option rows under a parent) = Medium,
attach to previous part as option when desc looks like `Factory Integrated` etc.
Option of the previous part: previous PN + 3-char separate suffix or 3–4 char glued suffix. A suffix
containing `-` is never an option: `Q5A04A` then `Q5A04A-B21` = 2 items.
**Rule:** a row with a valid qty but no readable part is imported as **Low**
(`qty but no readable part number`), never dropped as an option row. Only blank part + `Factory …`
desc is dropped as `option row (no part number)`.

PDF wrapped Part#: a Part# whose tail sits on a lower baseline of the same row is joined without a
space (Medium, `part number wrapped (joined)`). If head and tail also read as part + option, the
row is Low (`part number wrapped, ambiguous`). PDF column bands are built from words and never merge
across the x where a header column starts.
A lower baseline (< 0.9 em) starts a new row only if it holds a PN-shaped run under the line
above's PN run (or the line above has none); a PN-shaped word under the description
(`H12345 Kit`) stays description text of the same row.

## 6. Qty
- Excel samples: 2,048 qty cells, all integers, 62 blank. Blank = Low unless row is a label.
- Must be integer > 0. Text like `2 ea`, `2 unit`, `2 pcs`: parse, Medium.
- Qty **text** with `,` or a 3-digit group after `.`/`,` (`1.000`, `1,000`, `2,0`) = **Low `qty ambiguous`**
  (en vs id-ID separators), never parsed. `2.0` text = 2, Medium. Excel numeric cells stay High.
- Reject columns where values look like money (≥ 1,000 and mostly multiples of 100, or currency format).
- PO `jumlah` is often money (amount). Header alone is not enough: value check decides.
- Cross-check when present: `qty × unit = total` confirms qty column (High).

## 7. Description
- Longest text column in table, usually next to part column.
- PDF/DOCX: description can wrap to next line; continuation line (no part, no qty) is appended.
- PDF: a desc-only line right after an item is appended at **Medium**, also at full
  row pitch and on the next page, with or without a repeated header (`description continued on next line (check)`).
  Page footers / letterheads in between do not break the chain. A line whose text matches a letterhead
  line (seen above a header on any page) is dropped as `page header` and never becomes a `group_label`.
  If a desc-band line after an item is
  still dropped as a note, the item drops to Medium (`possible description continuation dropped`).
- PDF page with no repeated header: leading lines set bigger than the page's median
  font are `page header`. If the previous page ended in an item, lines at the top of the page before
  any content are never a `group_label` (dropped as `page header`), and a desc-band line dropped
  before the first new item still downgrades that item to Medium.

## 8. Rows dropped (always listed in import report)
Total/subtotal rows, repeated headers, page footers, blank rows, notes.

## 9. Confidence
| Level | When | Action |
|---|---|---|
| High | part matches regex, qty int > 0, desc present, header matched | import |
| Medium | one soft issue (qty text, desc wrapped, no header but content match) | import, yellow |
| Low | part unknown shape, qty missing/zero/non-numeric, ambiguous column | block export until confirmed |

## 10. Acceptance gate (card 2)
- Synthetic fixtures generated from these shapes (committed); real files never committed.
- 100% correct part/option/qty/desc on fixtures; zero Low rows exported.
- Real-sample smoke run on scratch copies: report counts only (tables, rows, High/Med/Low).

## Owner decisions (2026-12-29)
1. **Option codes are not kept.** `P12345-B21 0D1` / `#0D1` imports as `P12345-B21`. Rows that are only an
   option code (blank or option-only part cell, e.g. `Factory Integrated`) are dropped and listed in the report.
2. **Zero price is not a drop rule.** Zero-priced option rows go (rule 1). Zero-priced support/service lines
   (care packs, Tech Care, install/startup, e.g. `H…` SKUs) are real items: keep them.
3. **Hidden sheets skipped**, listed in the import report.
4. **PO is secondary input.** Typical PO table: `PN | Qty | Product Description | Price`; add `pn` header synonym.
   Main input is Excel. PO support = best effort, same detector, no PO-specific layouts in v1.
5. **`Vol` / `Volume` = quantity** (tender BoQ format `Uraian | Volume | Satuan`). Exact header only, used when the table has no `Qty` header; a qualified header (`Vol (TB)`, `Volume Size`) is never qty.

## Out of scope v1
Scanned PDF (OCR), password-protected files.
