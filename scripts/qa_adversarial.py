# /// script
# requires-python = ">=3.9"
# dependencies = ["openpyxl==3.1.5", "reportlab==4.2.5"]
# ///
"""QA adversarial fixtures for `boq import`. Synthetic data only.

Run: uv run --script scripts/qa_adversarial.py <out_dir> [path/to/boq]
Writes fixtures into <out_dir>, runs `boq import --json` on each, compares against ground truth below
and prints one verdict line per expected item:
  OK       exact part/qty/desc
  FLAGGED  value differs or row dropped, but the row is Low (or listed as dropped) AND the case allows it
  WRONG    value differs while the row is High/Medium, or a drop/label the case does not allow
  MISSING  expected row neither imported nor listed in dropped/labels (silent loss)
  EXTRA    imported row with no expected counterpart (High/Medium = silent, Low = flagged)
Exit 1 if any WRONG/MISSING/silent EXTRA.
"""
import json, os, subprocess, sys
import openpyxl

NBSP, ZWSP = "\u00a0", "\u200b"


def E(part, qty, desc, low_ok=False, drop_ok=False, label=None):
    """Expected item. low_ok: input is genuinely ambiguous, a Low row is acceptable.
    drop_ok: listing the row as dropped/label (not imported) is acceptable.
    label: expected group_label ("" = none); None = not checked."""
    return {"part": part, "qty": qty, "desc": desc, "low_ok": low_ok, "drop_ok": drop_ok, "label": label}


CASES = {}  # file -> (expected list, allowed extra parts that may come back Low)


def put(ws, r, values, c=1):
    for i, v in enumerate(values):
        if v is not None:
            ws.cell(row=r, column=c + i, value=v)


def sheet(wb, title, header, rows, first=False):
    ws = wb.active if first else wb.create_sheet()
    ws.title = title
    put(ws, 1, header)
    for i, r in enumerate(rows):
        put(ws, 2 + i, r)


# 1. header synonyms not in the dev fixtures
def headers(out):
    wb = openpyxl.Workbook()
    sheet(wb, "PslashN", ["P/N", "Qty.", "Item Description"],
          [["Q1A01A", 2, "SYN Switch A"], ["Q1A02A", 1, "SYN Switch B"]], first=True)
    sheet(wb, "SKU", ["SKU", "Quantity (pcs)", "Deskripsi"],
          [["Q1B01A", 3, "SYN Access Point"], ["Q1B02A", 4, "SYN Mount Kit"]])
    sheet(wb, "Vol", ["No", "Kode Barang", "Uraian Pekerjaan", "Vol", "Sat"],
          [[1, "Q1C01A", "SYN Firewall", 2, "unit"], [2, "Q1C02A", "SYN Licence 1Y", 5, "lisensi"]])
    sheet(wb, "Qapos", ["Description", "Product No.", "Q'ty"],
          [["SYN Router", "Q1D01A", 1], ["SYN Router PSU", "Q1D02A", 2]])
    sheet(wb, "Family", ["Product Family", "Part Number", "Qty", "Description"],
          [["Servers", "Q1E01A", 1, "SYN Server"], ["Storage", "Q1E02A", 2, "SYN Disk Shelf"]])
    wb.save(os.path.join(out, "adv_headers.xlsx"))
    CASES["adv_headers.xlsx"] = [
        E("Q1A01A", 2, "SYN Switch A"), E("Q1A02A", 1, "SYN Switch B"),
        E("Q1B01A", 3, "SYN Access Point"), E("Q1B02A", 4, "SYN Mount Kit"),
        # `Vol` / `Q'ty` are common Indonesian/Asian qty headers: no table + note is reported, not silent
        E("Q1C01A", 2, "SYN Firewall", drop_ok=True), E("Q1C02A", 5, "SYN Licence 1Y", drop_ok=True),
        E("Q1D01A", 1, "SYN Router", drop_ok=True), E("Q1D02A", 2, "SYN Router PSU", drop_ok=True),
        E("Q1E01A", 1, "SYN Server"), E("Q1E02A", 2, "SYN Disk Shelf"),
    ]


# 2. NBSP / invisible chars in part numbers; part stored as number
def nbsp(out):
    wb = openpyxl.Workbook()
    sheet(wb, "Parts", ["Part Number", "Qty", "Description"], [
        [f"Q2A01A{NBSP}", 1, "SYN trailing nbsp"],
        [f"{NBSP}Q2A02-B21", 1, "SYN leading nbsp"],
        [f"Q2A03-B21{NBSP}0D1", 2, "SYN nbsp before option"],
        [f"Q2A04{NBSP}-B21", 3, "SYN nbsp before dash"],
        [f"Q2A05-B21{ZWSP}", 4, "SYN zero-width space"],
        ["Q2A06\u2011B21", 5, "SYN non-breaking hyphen"],
        [804331, 6, "SYN numeric part cell"],
        [f"q2a08-b21", 7, "SYN lowercase part"],
        ["Q2A09AA S", 8, "SYN stray 1-char token"],
    ], first=True)
    wb.save(os.path.join(out, "adv_nbsp.xlsx"))
    CASES["adv_nbsp.xlsx"] = [
        E("Q2A01A", 1, "SYN trailing nbsp"),
        E("Q2A02-B21", 1, "SYN leading nbsp"),
        E("Q2A03-B21", 2, "SYN nbsp before option"),
        E("Q2A04-B21", 3, "SYN nbsp before dash", low_ok=True),
        E("Q2A05-B21", 4, "SYN zero-width space", low_ok=True),
        E("Q2A06-B21", 5, "SYN non-breaking hyphen", low_ok=True),
        E("804331", 6, "SYN numeric part cell", low_ok=True),  # all-digit: shape unknown is fair
        E("Q2A08-B21", 7, "SYN lowercase part"),
        E("Q2A09AAS", 8, "SYN stray 1-char token", low_ok=True),  # a 1-char tail is not an option code (spec: 3)
    ]


# 3. qty shapes: "2,0", blank, "-", text, float, Indonesian thousands, negative
def qty(out):
    wb = openpyxl.Workbook()
    sheet(wb, "Qty", ["Product #", "Qty", "Description"], [
        ["Q3A01A", "2,0", "SYN qty comma decimal"],
        ["Q3A02A", None, "SYN qty blank"],
        ["Q3A03A", "-", "SYN qty dash"],
        ["Q3A04A", "2.0", "SYN qty text 2.0"],
        ["Q3A05A", 2.0, "SYN qty float cell"],
        ["Q3A06A", "1.000", "SYN qty Indonesian thousand"],
        ["Q3A07A", -1, "SYN qty negative"],
        ["Q3A08A", " 3 ", "SYN qty padded"],
        ["Q3A09A", "2 Unit", "SYN qty with unit"],
        ["Q3A10A", "1,5", "SYN qty decimal comma"],
        ["Q3A11A", "=1+1", "SYN qty formula no cache"],
    ], first=True)
    wb.save(os.path.join(out, "adv_qty.xlsx"))
    CASES["adv_qty.xlsx"] = [
        E("Q3A01A", 2, "SYN qty comma decimal", low_ok=True),
        E("Q3A02A", 0, "SYN qty blank", low_ok=True),
        E("Q3A03A", 0, "SYN qty dash", low_ok=True),
        E("Q3A04A", 2, "SYN qty text 2.0"),
        E("Q3A05A", 2, "SYN qty float cell"),
        E("Q3A06A", 1000, "SYN qty Indonesian thousand", low_ok=True),
        E("Q3A07A", 0, "SYN qty negative", low_ok=True),
        E("Q3A08A", 3, "SYN qty padded"),
        E("Q3A09A", 2, "SYN qty with unit"),
        E("Q3A10A", 0, "SYN qty decimal comma", low_ok=True),
        E("Q3A11A", 2, "SYN qty formula no cache", low_ok=True),
    ]
    # CSV, Indonesian locale: `;` delimiter and decimal comma
    rows = ["Part Number;Qty;Description", "Q3B01A;2,0;SYN csv comma", "Q3B02A;;SYN csv blank",
            "Q3B03A;1.000;SYN csv thousand"]
    with open(os.path.join(out, "adv_qty.csv"), "w", newline="") as f:
        f.write("\r\n".join(rows) + "\r\n")
    CASES["adv_qty.csv"] = [
        E("Q3B01A", 2, "SYN csv comma", low_ok=True),
        E("Q3B02A", 0, "SYN csv blank", low_ok=True),
        E("Q3B03A", 1000, "SYN csv thousand", low_ok=True),
    ]


# 4. duplicate parts across sheets and back to back on one sheet
def dupes(out):
    wb = openpyxl.Workbook()
    sheet(wb, "Site A", ["Part Number", "Qty", "Description"],
          [["Q4A01-B21", 2, "SYN Server"], ["Q4A02-B21", 4, "SYN CPU"], ["Q4A02-B21", 4, "SYN CPU"]], first=True)
    sheet(wb, "Site B", ["Part Number", "Qty", "Description"],
          [["Q4A02-B21", 4, "SYN CPU"], ["Q4A01-B21", 2, "SYN Server"]])
    wb.save(os.path.join(out, "adv_dupes.xlsx"))
    CASES["adv_dupes.xlsx"] = [
        E("Q4A01-B21", 2, "SYN Server"), E("Q4A02-B21", 4, "SYN CPU"), E("Q4A02-B21", 4, "SYN CPU"),
        E("Q4A02-B21", 4, "SYN CPU"), E("Q4A01-B21", 2, "SYN Server"),
    ]


# 5. section labels that look like SKUs (in the part column, no qty)
def labels(out):
    wb = openpyxl.Workbook()
    sheet(wb, "Labels", ["Part Number", "Qty", "Description"], [
        ["NODE01", None, "SYN Compute Node configuration"],
        ["Q5A01-B21", 2, "SYN Server"],
        ["RACK42U", None, None],
        ["Q5A02A", 1, "SYN Rack"],
        ["DL380G12", None, "SYN Gen12 section"],
        ["Q5A03-B21", 4, "SYN Drive"],
        ["Q5A0", None, "SYN short label"],
        ["Q5A04A", 1, "SYN item after short label"],
        ["Q5A04A-B21", 1, "SYN real part = previous + dash suffix"],
    ], first=True)
    wb.save(os.path.join(out, "adv_labels.xlsx"))
    CASES["adv_labels.xlsx"] = [
        E("Q5A01-B21", 2, "SYN Server"), E("Q5A02A", 1, "SYN Rack"), E("Q5A03-B21", 4, "SYN Drive"),
        E("Q5A04A", 1, "SYN item after short label"),
        E("Q5A04A-B21", 1, "SYN real part = previous + dash suffix"),
    ]
    # label rows may only come back as labels or Low rows, never High/Medium
    EXTRA_LOW_OK["adv_labels.xlsx"] = {"NODE01", "RACK42U", "DL380G12", "Q5A0"}


# 6. price column with small integers next to qty
def price(out):
    wb = openpyxl.Workbook()
    sheet(wb, "Price", ["Part Number", "Description", "Qty", "Price (USD k)", "Total (USD k)"], [
        ["Q6A01A", "SYN Server", 2, 3, 6], ["Q6A02A", "SYN Switch", 1, 12, 12], ["Q6A03A", "SYN Cable", 8, 1, 8],
    ], first=True)
    # qty header unknown, unit price header left of qty: qty must not be taken from price
    sheet(wb, "NoQtyHdr", ["Part Number", "Description", "Unit Price", "Units"],
          [["Q6B01A", "SYN AP", 4, 2], ["Q6B02A", "SYN PSU", 3, 5]])
    wb.save(os.path.join(out, "adv_price.xlsx"))
    CASES["adv_price.xlsx"] = [
        E("Q6A01A", 2, "SYN Server"), E("Q6A02A", 1, "SYN Switch"), E("Q6A03A", 8, "SYN Cable"),
        E("Q6B01A", 2, "SYN AP", drop_ok=True), E("Q6B02A", 5, "SYN PSU", drop_ok=True),
    ]


# 7. PDF: 3-line description wrapping across a page break, right-aligned qty next to small-int price
def pdf(out):
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    path = os.path.join(out, "adv_wrap.pdf")
    c = canvas.Canvas(path, pagesize=A4)
    hdr = [("Product #", 40), ("Description", 120), ("Qty", 400), ("Price", 450)]

    def head(y):
        c.setFont("Helvetica-Bold", 12)
        c.drawString(40, y, "SYNTHETIC TRADING CO")
        c.setFont("Helvetica-Bold", 9)
        y -= 40
        for h, x in hdr:
            c.drawString(x, y, h)
        c.setFont("Helvetica", 9)
        return y - 16

    def row(y, pn, desc, q, p):
        c.drawString(40, y, pn)
        c.drawString(120, y, desc)
        c.drawRightString(415, y, q)  # numbers right-aligned, as in real quotes
        c.drawRightString(470, y, p)

    exp = []
    y = head(800)
    # in-page 3-line wrap (control)
    row(y, "Q7A01-B21", "SYN Server chassis line one", "2", "3")
    c.drawString(120, y - 10, "line two of control")
    c.drawString(120, y - 20, "line three of control")
    exp.append(E("Q7A01-B21", 2, "SYN Server chassis line one line two of control line three of control"))
    y -= 34
    k = 0
    while y > 80:
        k += 1
        row(y, f"Q7B{k:02d}A", f"SYN filler {k}", str(k % 9 + 1), str(k % 5 + 1))
        exp.append(E(f"Q7B{k:02d}A", k % 9 + 1, f"SYN filler {k}"))
        y -= 14
    # last row of page 1: line 1 here, lines 2 and 3 on page 2
    row(y, "Q7C01-B21", "SYN Memory kit 64GB", "16", "4")
    c.drawString(270, 40, "Page 1 of 2")
    c.showPage()
    y = head(800)
    c.drawString(120, y, "dual rank registered")
    c.drawString(120, y - 10, "smart memory kit")
    exp.append(E("Q7C01-B21", 16, "SYN Memory kit 64GB dual rank registered smart memory kit"))
    y -= 24
    row(y, "Q7D01A", "SYN Tech Care 3Y", "1", "2")
    exp.append(E("Q7D01A", 1, "SYN Tech Care 3Y"))
    # continuation line at full row pitch (14pt, not tight) in bold, like the real quote: must be appended
    # or flagged, never dropped as a note while the item stays High
    y -= 14
    row(y, "Q7E01A", "SYN Rack 42U with", "1", "2")
    c.setFont("Helvetica-Bold", 9)
    c.drawString(120, y - 14, "side panels included")
    c.setFont("Helvetica", 9)
    exp.append(E("Q7E01A", 1, "SYN Rack 42U with side panels included"))
    y -= 28
    row(y, "Q7F01A", "SYN PDU", "2", "1")
    exp.append(E("Q7F01A", 2, "SYN PDU"))
    c.drawString(270, 40, "Page 2 of 2")
    c.showPage()
    c.save()
    CASES["adv_wrap.pdf"] = exp


# 8. NQ layout (HPE Legal Quotation geometry): 3 baselines per row; Part# wrapped onto 2 lines
def nq(out):
    from reportlab.lib.pagesizes import landscape, A4
    from reportlab.pdfbase.pdfmetrics import stringWidth
    from reportlab.pdfgen import canvas
    H = 595
    hdr = [("Item", 33), ("Qty", 74), ("Part#", 101), ("Description", 205), ("Product", 315), ("Net Price", 743)]

    def page(c, rows):
        c.setFont("Helvetica-Bold", 12)
        c.drawString(355, H - 20, "Legal Quotation")
        c.setFont("Helvetica", 8)
        for h, x in hdr:
            c.drawString(x, H - 86, h)
        c.drawString(156, H - 80, "Deal")  # real NQ: stacked 2-line header over the deal-number column
        c.drawString(156, H - 91, "Number")
        top = H - 130
        for n, q, pn, desc, wrap in rows:
            a, m, b = top, top - 5.4, top - 10.8
            c.setFont("Helvetica", 8)
            c.drawString(156, a, "51000001-")
            c.drawString(205, a, desc)
            c.drawString(33, m, str(n))
            c.drawString(74, m, str(q))
            if wrap == "split":  # short PN, last char on the line below
                c.drawString(101, a, pn[:-1])
                c.drawString(101, b, pn[-1])
            elif wrap == "wide":  # 11-char PN: 10 chars fill the cell above (ends at x=150), 1 char below
                c.setFont("Helvetica", 8 * 49 / stringWidth(pn[:-1], "Helvetica", 8))
                c.drawString(101, a, pn[:-1])
                c.setFont("Helvetica", 8)
                c.drawString(101, b, pn[-1])
            else:
                c.drawString(101, m, pn)
            c.drawString(315, m, "MS")
            c.drawRightString(404, m, "1.000.000")
            c.drawString(156, b, "8")
            c.drawString(205, b, "SVC")
            top -= 40
        c.showPage()

    for kind, fmt in (("wide", "Q8B{:02d}A3008W"), ("split", "Q8B{:02d}AAS")):
        name = f"adv_nq_{kind}.pdf"
        c = canvas.Canvas(os.path.join(out, name), pagesize=landscape(A4))
        p1 = [(k, k, f"Q8A{k:02d}A", f"SYN NQ item {k}", None) for k in range(1, 6)]
        p2 = [(k, k * 10, fmt.format(k), f"SYN NQ row {k}", kind) for k in range(6, 11)]
        page(c, p1)
        page(c, p2)
        c.save()
        CASES[name] = [E(f"Q8A{k:02d}A", k, f"SYN NQ item {k} SVC") for k in range(1, 6)]
        CASES[name] += [E(fmt.format(k), k * 10, f"SYN NQ row {k} SVC", low_ok=True) for k in range(6, 11)]


# 9. hostile files: must give a clean error, never a panic or a fake table
def hostile(out):
    open(os.path.join(out, "adv_empty.csv"), "w").close()
    with open(os.path.join(out, "adv_garbage.pdf"), "wb") as f:
        f.write(b"%PDF-1.7\n" + bytes(range(256)) * 20)
    with open(os.path.join(out, "adv_headers.xlsx"), "rb") as f:
        data = f.read()
    with open(os.path.join(out, "adv_truncated.xlsx"), "wb") as f:
        f.write(data[: len(data) // 2])
    for n in ("adv_empty.csv", "adv_garbage.pdf", "adv_truncated.xlsx"):
        HOSTILE.append(n)


# 10. re-test: 3 boundary cases
def retest_xlsx(out):
    wb = openpyxl.Workbook()
    hdr = ["Part Number", "Qty", "Description"]
    # separate tails that are not 3 chars must never be stripped as an option
    # (normal rows mixed in: a sheet of only odd rows is skipped as a whole, which hides the row rule)
    sheet(wb, "Tail", hdr, [["Q2B00A", 1, "SYN normal A"], ["Q2B01A 0C4V", 1, "SYN 4-char tail"],
                            ["Q2B02A-B21#0D", 2, "SYN hash 2-char tail"], ["Q2B03AA 7", 3, "SYN digit 1-char tail"],
                            ["Q2B04-B21", 4, "SYN normal B"]], first=True)
    # thousands / locale shapes in qty text (minority of rows, as in a real BoQ)
    sheet(wb, "Qty", hdr, [[f"Q3C9{k}A", k + 1, f"SYN qty normal {k}"] for k in range(6)] + [
        ["Q3C01A", "1,000", "SYN qty en thousand"], ["Q3C02A", "1 000", "SYN qty space thousand"],
        ["Q3C03A", "1.000,00", "SYN qty id-ID with decimals"]])
    # dash suffix after previous part is an item; a real option row still drops
    sheet(wb, "Prev", hdr, [["Q5C01A", 1, "SYN base A"], ["Q5C01A-001", 2, "SYN numeric dash suffix"],
                             ["Q5C02", 3, "SYN 5-char base"], ["Q5C02-B21", 4, "SYN 5-char base + B21"],
                             ["Q5C03A-B21", 5, "SYN dash base"], ["Q5C03A-B21 0D1", 5, "SYN option of dash base"]])
    # more qty synonyms, and a `Vol (TB)` capacity column next to a real Qty column
    sheet(wb, "Volume", ["Part Number", "Description", "Volume"], [["Q1F01A", "SYN volume hdr", 2]])
    sheet(wb, "Qcurly", ["Part Number", "Description", "Q\u2019ty"], [["Q1F02A", "SYN curly qty hdr", 3]])
    sheet(wb, "VolCap", ["Part Number", "Description", "Vol (TB)", "Qty"], [["Q1F03A", "SYN storage shelf", 100, 4]])
    # other Unicode dashes / spaces
    sheet(wb, "Uni", hdr, [["Q2C01\u2013B21", 1, "SYN en dash"], ["Q2C02\u00adA-B21", 2, "SYN soft hyphen"],
                            ["Q2C03-B21\u202f0D1", 3, "SYN narrow nbsp before option"]])
    wb.save(os.path.join(out, "adv2.xlsx"))
    CASES["adv2.xlsx"] = [
        E("Q2B00A", 1, "SYN normal A"), E("Q2B04-B21", 4, "SYN normal B"),
        *[E(f"Q3C9{k}A", k + 1, f"SYN qty normal {k}") for k in range(6)],
        E("Q2B01A 0C4V", 1, "SYN 4-char tail", low_ok=True), E("Q2B02A-B21#0D", 2, "SYN hash 2-char tail", low_ok=True),
        E("Q2B03AA 7", 3, "SYN digit 1-char tail", low_ok=True),
        E("Q3C01A", 1000, "SYN qty en thousand", low_ok=True), E("Q3C02A", 1000, "SYN qty space thousand", low_ok=True),
        E("Q3C03A", 1000, "SYN qty id-ID with decimals", low_ok=True),
        E("Q5C01A", 1, "SYN base A"), E("Q5C01A-001", 2, "SYN numeric dash suffix"), E("Q5C02", 3, "SYN 5-char base"),
        E("Q5C02-B21", 4, "SYN 5-char base + B21"), E("Q5C03A-B21", 5, "SYN dash base"),
        E("Q1F01A", 2, "SYN volume hdr"), E("Q1F02A", 3, "SYN curly qty hdr"), E("Q1F03A", 4, "SYN storage shelf"),
        E("Q2C01-B21", 1, "SYN en dash"), E("Q2C02A-B21", 2, "SYN soft hyphen", low_ok=True),
        E("Q2C03-B21", 3, "SYN narrow nbsp before option", low_ok=True),
    ]
    with open(os.path.join(out, "adv2_qty.csv"), "w", newline="") as f:  # comma CSV, quoted `1,000`
        f.write('Part Number,Qty,Description\r\nQ3D01A,"1,000",SYN csv quoted thousand\r\nQ3D02A,2,SYN csv plain\r\n')
    CASES["adv2_qty.csv"] = [E("Q3D01A", 1000, "SYN csv quoted thousand", low_ok=True), E("Q3D02A", 2, "SYN csv plain")]


def retest_pdf(out):
    """continuation on a next page with no repeated header, a continuation holding digits and a
    PN-shaped word, and a continuation followed by a subtotal line."""
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    c = canvas.Canvas(os.path.join(out, "adv2_wrap.pdf"), pagesize=A4)
    hdr = [("Product #", 40), ("Description", 120), ("Qty", 400), ("Price", 450)]

    def row(y, pn, desc, q, p):
        c.drawString(40, y, pn); c.drawString(120, y, desc)
        c.drawRightString(415, y, q); c.drawRightString(470, y, p)

    c.setFont("Helvetica-Bold", 12); c.drawString(40, 800, "SYNTHETIC TRADING CO")
    c.setFont("Helvetica-Bold", 9)
    for h, x in hdr:
        c.drawString(x, 760, h)
    c.setFont("Helvetica", 9)
    exp, y, k = [], 744, 0
    while y > 80:
        k += 1
        row(y, f"Q9F{k:02d}A", f"SYN filler {k}", str(k % 9 + 1), str(k % 5 + 1))
        exp.append(E(f"Q9F{k:02d}A", k % 9 + 1, f"SYN filler {k}"))
        y -= 14
    row(y, "Q9A01A", "SYN Switch 48 port", "2", "3")
    c.drawString(270, 40, "Page 1 of 2")
    c.showPage()
    c.setFont("Helvetica-Bold", 12); c.drawString(40, 800, "SYNTHETIC TRADING CO")  # letterhead, no table header
    c.setFont("Helvetica", 9)
    y = 760
    c.drawString(120, y, "with stacking kit")
    exp.append(E("Q9A01A", 2, "SYN Switch 48 port with stacking kit"))
    y -= 14
    row(y, "Q9B01A", "SYN Support", "1", "2")
    c.drawString(120, y - 14, "3 years 24x7 incl. Q7X01A rails")
    exp.append(E("Q9B01A", 1, "SYN Support 3 years 24x7 incl. Q7X01A rails"))
    y -= 28
    row(y, "Q9C01A", "SYN Cable bundle", "8", "1")
    c.drawString(120, y - 14, "LC-LC 5m")
    exp.append(E("Q9C01A", 8, "SYN Cable bundle LC-LC 5m"))
    c.drawString(120, y - 28, "Subtotal"); c.drawRightString(470, y - 28, "99")
    c.drawString(270, 40, "Page 2 of 2")
    c.showPage()
    c.save()
    CASES["adv2_wrap.pdf"] = exp


def retest_nq(out):
    """NQ Part# wrapped as 10+2 chars (12-char PN), at the dash, and as base + 3-char tail;
    plus a bottom-baseline description that starts with a PN-shaped word."""
    from reportlab.lib.pagesizes import landscape, A4
    from reportlab.pdfbase.pdfmetrics import stringWidth
    from reportlab.pdfgen import canvas
    H = 595
    c = canvas.Canvas(os.path.join(out, "adv2_nq.pdf"), pagesize=landscape(A4))
    hdr = [("Item", 33), ("Qty", 74), ("Part#", 101), ("Description", 205), ("Product", 315), ("Net Price", 743)]

    def page(rows):
        c.setFont("Helvetica-Bold", 12); c.drawString(355, H - 20, "Legal Quotation")
        c.setFont("Helvetica", 8)
        for h, x in hdr:
            c.drawString(x, H - 86, h)
        c.drawString(156, H - 80, "Deal"); c.drawString(156, H - 91, "Number")
        top = H - 130
        for n, q, head, tail, desc, *bot in rows:
            a, m, b = top, top - 5.4, top - 10.8
            c.setFont("Helvetica", 8)
            c.drawString(156, a, "51000001-"); c.drawString(205, a, desc)
            c.drawString(33, m, str(n)); c.drawString(74, m, str(q))
            if tail:
                w = stringWidth(head, "Helvetica", 8)
                c.setFont("Helvetica", 8 * min(1, 49 / w))
                c.drawString(101, a, head)
                c.setFont("Helvetica", 8)
                c.drawString(101, b, tail)
            else:
                c.drawString(101, m, head)
            c.drawString(315, m, "MS"); c.drawRightString(404, m, "1.000.000")
            c.drawString(156, b, "8"); c.drawString(205, b, bot[0] if bot else "SVC")
            top -= 40
        c.showPage()

    # item 2: bottom-baseline desc starts with a PN-shaped word (real n1 shape `a99999 aaa`)
    page([(1, 1, "Q8G01A", None, "SYN NQ item 1"), (2, 2, "Q8G02A", None, "SYN NQ item 2", "H12345 Kit"),
          (3, 3, "Q8G03A", None, "SYN NQ item 3")])
    page([(4, 40, "Q8C04A3008", "WX", "SYN NQ 12-char"), (5, 50, "Q8D05A-", "B21", "SYN NQ dash wrap"),
          (6, 60, "Q8E06A3", "SVN", "SYN NQ 3-char tail wrap")])
    c.save()
    CASES["adv2_nq.pdf"] = [E("Q8G01A", 1, "SYN NQ item 1 SVC"), E("Q8G02A", 2, "SYN NQ item 2 H12345 Kit"),
                            E("Q8G03A", 3, "SYN NQ item 3 SVC"),
        E("Q8C04A3008WX", 40, "SYN NQ 12-char SVC", low_ok=True),
        E("Q8D05A-B21", 50, "SYN NQ dash wrap SVC"),
        E("Q8E06A3SVN", 60, "SYN NQ 3-char tail wrap SVC", low_ok=True),  # joined vs base+option: ambiguous
    ]


# 11. re-test 2: boundary cases
def retest2_xlsx(out):
    """exact vol/volume = qty only when no other qty header; qualified = never qty."""
    wb = openpyxl.Workbook()
    # decoy `Volume` text column LEFT of the real Qty (pickers take the first match)
    sheet(wb, "VolDesc", ["Part Number", "Volume", "Qty", "Description"],
          [["Q1G01A", "2U", 3, "SYN rack server chassis"], ["Q1G02A", "1U", 1, "SYN rack switch chassis"]], first=True)
    # real owner tender shape: VOL is the only qty header, Jumlah holds money
    sheet(wb, "VolTender", ["No", "Kode Barang", "Uraian Pekerjaan", "VOL", "Satuan", "Harga Satuan", "Jumlah"],
          [[1, "Q1G03A", "SYN firewall appliance", 2, "unit", 15000000, 30000000],
           [2, "Q1G04A", "SYN firewall licence 1Y", 5, "lisensi", 2000000, 10000000]])
    # `Vol.` exact, only candidate, integer cells: just inside the rule
    sheet(wb, "VolDot", ["Part Number", "Description", "Vol."], [["Q1G05A", "SYN AP indoor", 6], ["Q1G06A", "SYN AP mount", 6]])
    # `Vol.` exact, only candidate, decimal cell: just outside (capacity-looking) -> Low
    sheet(wb, "VolDotCap", ["Part Number", "Description", "Vol."], [["Q1G07A", "SYN shelf A", 1.5], ["Q1G08A", "SYN shelf B", 2]])
    # qualified `Vol (TB)` as the only qty-ish header: never qty
    sheet(wb, "VolOnlyCap", ["Part Number", "Description", "Vol (TB)"], [["Q1G09A", "SYN array A", 100], ["Q1G10A", "SYN array B", 200]])
    wb.save(os.path.join(out, "adv3.xlsx"))
    CASES["adv3.xlsx"] = [
        E("Q1G01A", 3, "SYN rack server chassis"), E("Q1G02A", 1, "SYN rack switch chassis"),
        E("Q1G03A", 2, "SYN firewall appliance"), E("Q1G04A", 5, "SYN firewall licence 1Y"),
        E("Q1G05A", 6, "SYN AP indoor"), E("Q1G06A", 6, "SYN AP mount"),
        E("Q1G07A", 0, "SYN shelf A", low_ok=True), E("Q1G08A", 2, "SYN shelf B", low_ok=True),
        E("Q1G09A", 0, "SYN array A", low_ok=True, drop_ok=True), E("Q1G10A", 0, "SYN array B", low_ok=True, drop_ok=True),
    ]


def retest2_pdf(out):
    """next-page continuation (a) after a page with a footer only, no letterhead anywhere;
    (b) page-2 letterhead text that differs from page 1, followed by a real section label."""
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    hdr = [("Product #", 40), ("Description", 120), ("Qty", 400), ("Price", 450)]

    def build(name, p, letter1, letter2, label):
        c = canvas.Canvas(os.path.join(out, name), pagesize=A4)

        def row(y, pn, desc, q, pr):
            c.drawString(40, y, pn); c.drawString(120, y, desc)
            c.drawRightString(415, y, q); c.drawRightString(470, y, pr)

        if letter1:
            c.setFont("Helvetica-Bold", 12); c.drawString(40, 800, letter1)
        c.setFont("Helvetica-Bold", 9)
        for h, x in hdr:
            c.drawString(x, 760, h)
        c.setFont("Helvetica", 9)
        exp, y, k = [], 744, 0
        while y > 80:
            k += 1
            row(y, f"{p}F{k:02d}A", f"SYN filler {k}", str(k % 9 + 1), str(k % 5 + 1))
            exp.append(E(f"{p}F{k:02d}A", k % 9 + 1, f"SYN filler {k}"))
            y -= 14
        row(y, f"{p}A01A", "SYN Router 8 port", "2", "3")
        c.drawString(270, 40, "Page 1 of 2")
        c.showPage()
        if letter2:
            c.setFont("Helvetica-Bold", 12); c.drawString(40, 800, letter2)
        c.setFont("Helvetica", 9)
        y = 760
        c.drawString(120, y, "with rack mount kit")
        exp.append(E(f"{p}A01A", 2, "SYN Router 8 port with rack mount kit", label=""))
        y -= 14
        if label:
            c.setFont("Helvetica-Bold", 9); c.drawString(40, y, label); c.setFont("Helvetica", 9)
            y -= 14
        row(y, f"{p}B01A", "SYN Disk 2TB", "4", "1")
        exp.append(E(f"{p}B01A", 4, "SYN Disk 2TB", label=label or ""))
        c.drawString(270, 40, "Page 2 of 2")
        c.showPage()
        c.save()
        CASES[name] = exp

    build("adv3_wrap_footer.pdf", "Q9G", None, None, None)
    build("adv3_wrap_lh2.pdf", "Q9H", "SYNTHETIC TRADING CO", "SYNTHETIC TRADING CO - continued", "Storage")


def retest2_nq(out):
    """NQ bottom lines `P12345-B21 rail kit` and a lone `R7A12A` under Description;
    plus a plain PDF table whose rows are closer than 0.9 em (each row must stay its own item)."""
    from reportlab.lib.pagesizes import landscape, A4
    from reportlab.pdfgen import canvas
    H = 595
    c = canvas.Canvas(os.path.join(out, "adv3_nq.pdf"), pagesize=landscape(A4))
    c.setFont("Helvetica-Bold", 12); c.drawString(355, H - 20, "Legal Quotation")
    c.setFont("Helvetica", 8)
    for h, x in [("Item", 33), ("Qty", 74), ("Part#", 101), ("Description", 205), ("Product", 315), ("Net Price", 743)]:
        c.drawString(x, H - 86, h)
    c.drawString(156, H - 80, "Deal"); c.drawString(156, H - 91, "Number")
    top = H - 130
    rows = [(1, "Q8H01A", "SYN NQ item 1", "P12345-B21 rail kit"), (2, "Q8H02A", "SYN NQ item 2", "R7A12A"),
            (3, "Q8H03A", "SYN NQ item 3", "SVC")]
    for n, pn, desc, bot in rows:
        a, m, b = top, top - 5.4, top - 10.8
        c.drawString(156, a, "51000001-"); c.drawString(205, a, desc)
        c.drawString(33, m, str(n)); c.drawString(74, m, str(n)); c.drawString(101, m, pn)
        c.drawString(315, m, "MS"); c.drawRightString(404, m, "1.000.000")
        c.drawString(156, b, "8"); c.drawString(205, b, bot)
        top -= 40
    c.showPage(); c.save()
    CASES["adv3_nq.pdf"] = [E(pn, n, f"{d} {bot}") for n, pn, d, bot in rows]

    c = canvas.Canvas(os.path.join(out, "adv3_tight.pdf"), pagesize=A4)
    c.setFont("Helvetica-Bold", 8)
    for h, x in [("Part Number", 40), ("Description", 120), ("Qty", 400)]:
        c.drawString(x, 780, h)
    c.setFont("Helvetica", 8)
    exp = []
    for k in range(1, 9):  # 7 pt pitch with an 8 pt font = 0.875 em, just under the 0.9 em merge threshold
        y = 768 - 7 * (k - 1)
        c.drawString(40, y, f"Q8J{k:02d}A"); c.drawString(120, y, f"SYN tight row {k}"); c.drawRightString(410, y, str(k))
        exp.append(E(f"Q8J{k:02d}A", k, f"SYN tight row {k}"))
    c.showPage(); c.save()
    CASES["adv3_tight.pdf"] = exp


EXTRA_LOW_OK = {}
HOSTILE = []


def check(out, boq):
    bad = 0
    lines = []
    for name, exp in CASES.items():
        p = subprocess.run([boq, "import", "--json", os.path.join(out, name)], capture_output=True, text=True)
        try:
            res = json.loads(p.stdout)[0]
        except Exception:
            lines.append(f"{name}: CRASH exit={p.returncode} {p.stderr.strip()[:200]}")
            bad += 1
            continue
        items = res.get("items", [])
        rep = res.get("report", {})
        listed = " ".join(json.dumps(t.get("dropped", [])) + json.dumps(t.get("labels", [])) for t in rep.get("tables", []))
        listed += json.dumps(rep.get("notes", []))
        used = set()
        for e in exp:
            idx = next((i for i, it in enumerate(items) if i not in used and it["part_no"] == e["part"]), None)
            if idx is None:  # part came back mangled? match by description
                idx = next((i for i, it in enumerate(items) if i not in used and it["description"].startswith(e["desc"][:12])), None)
            if idx is None:
                tables_noted = bool(rep.get("notes"))
                if e["drop_ok"] and (tables_noted or e["part"] in listed):
                    v = "FLAGGED (not imported, reported)"
                elif e["part"] in listed or e["desc"][:12] in listed:
                    v = "WRONG (dropped, listed in report)"
                    bad += 1
                else:
                    v = "MISSING (silent)"
                    bad += 1
                lines.append(f"{name}: {e['part']}: {v}")
                continue
            used.add(idx)
            it = items[idx]
            got = (it["part_no"], it["qty"], it["description"])
            want = (e["part"], e["qty"], e["desc"])
            if e["label"] is not None:  # wrong group_label = wrong export grouping
                got += (it.get("group_label") or "",)
                want += (e["label"],)
            if got == want and it["confidence"] != "Low":
                v = f"OK ({it['confidence']})"
            elif it["confidence"] == "Low" and (e["low_ok"] or got == want):
                v = f"FLAGGED Low {it['reasons']} got={got}"
            elif it["confidence"] == "Low":
                v = f"WRONG? flagged Low but spec says it should parse {it['reasons']} got={got}"
                bad += 1
            else:
                v = f"WRONG ({it['confidence']}, silent) {it['reasons']} got={got} want={want}"
                bad += 1
            lines.append(f"{name}: {e['part']}: {v}")
        for i, it in enumerate(items):
            if i in used:
                continue
            silent = it["confidence"] != "Low"
            ok = it["part_no"] in EXTRA_LOW_OK.get(name, set()) and not silent
            bad += silent or not ok
            tag = "EXTRA flagged Low" if not silent else f"EXTRA ({it['confidence']}, silent)"
            lines.append(f"{name}: {tag} {it['part_no']} qty={it['qty']} {it['reasons']}")
        lines.append(f"{name}: report notes={rep.get('notes')} H/M/L={rep.get('high')}/{rep.get('medium')}/{rep.get('low')} dropped={rep.get('dropped')}")
    for name in HOSTILE:
        p = subprocess.run([boq, "import", os.path.join(out, name)], capture_output=True, text=True)
        crashed = "panicked" in p.stderr or p.returncode not in (0, 2)
        bad += crashed
        lines.append(f"{name}: exit={p.returncode} {'CRASH ' if crashed else ''}{(p.stderr or p.stdout).strip()[:160]}")
    print("\n".join(lines))
    print(f"BAD={bad}")
    return bad


if __name__ == "__main__":
    out = sys.argv[1]
    boq = sys.argv[2] if len(sys.argv) > 2 else os.path.join(os.path.dirname(__file__), "..", "target", "release", "boq")
    os.makedirs(out, exist_ok=True)
    for fn in (headers, nbsp, qty, dupes, labels, price, pdf, nq, hostile, retest_xlsx, retest_pdf, retest_nq,
               retest2_xlsx, retest2_pdf, retest2_nq):
        fn(out)
    sys.exit(1 if check(out, boq) else 0)
