# /// script
# requires-python = ">=3.9"
# dependencies = ["openpyxl==3.1.5", "python-docx==1.1.2", "reportlab==4.2.5", "pillow==11.0.0", "xlwt==1.3.0"]
# ///
"""Generate synthetic import fixtures + expected JSON for crates/boq-core/tests/import_fixtures.rs.

Run: uv run --script scripts/gen_fixtures.py
All part numbers, names and prices are invented. Never put real customer data here.
Expected output comes from the row annotations below (ground truth), not from the Rust code.
"""
import io, json, os, shutil
import openpyxl
from openpyxl.styles import Font

ROOT = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "boq-core", "tests", "fixtures")
EXP = os.path.join(ROOT, "expected")


def it(pn, qty, desc, conf="High", label=None):
    d = {"part_no": pn, "qty": qty, "description": desc, "confidence": conf}
    if label:
        d["group_label"] = label
    return d


def save_expected(name, items=(), hidden=(), dropped_min=None, tables=None, error=None, notes_min=0):
    exp = {"items": list(items), "hidden_sheets": list(hidden), "dropped_min": dropped_min or {}, "tables": tables,
           "error": error, "notes_min": notes_min}
    with open(os.path.join(EXP, name + ".json"), "w") as f:
        json.dump(exp, f, indent=2)
        f.write("\n")


def put(ws, r, c, values):
    for i, v in enumerate(values):
        if v is not None:
            ws.cell(row=r, column=c + i, value=v)


def wb_save(wb, name):
    wb.save(os.path.join(ROOT, name))


# ---------- 1. header row 1, Qty | Product Number | Description, `#` options ----------
def header_row1():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "BoQ"
    put(ws, 1, 1, ["Qty", "Product Number", "Description"])
    rows = [
        (1, "P10001-B21", "SYN DL380 Gen12 8SFF Server"),
        (1, "P10001-B21#ABA", "SYN DL380 Gen12 8SFF Server"),  # localisation option of parent
        (2, "P10002-B21", "SYN Xeon 2.4GHz 32-core Processor"),
        (2, "P10002-B21#0D1", "Factory Integrated"),
        (8, "123456-B21", "SYN 64GB DDR5 Memory Kit"),
        (8, "123456-B21#0D1", "Factory integrated"),
        (1, "R0Q70A", "SYN Storage Array Base"),
        (1, "#0D1", "Factory Integrated"),  # option code only
        (2, "JL663A", "SYN 48-port Switch"),
    ]
    for i, r in enumerate(rows):
        put(ws, 2 + i, 1, list(r))
    wb_save(wb, "header_row1.xlsx")
    save_expected("header_row1", [
        it("P10001-B21", 1, "SYN DL380 Gen12 8SFF Server"),
        it("P10002-B21", 2, "SYN Xeon 2.4GHz 32-core Processor"),
        it("123456-B21", 8, "SYN 64GB DDR5 Memory Kit"),
        it("R0Q70A", 1, "SYN Storage Array Base"),
        it("JL663A", 2, "SYN 48-port Switch"),
    ], tables=1, dropped_min={"option row (option of previous part)": 3, "option row (option code only)": 1})


# ---------- 2. header row 10, part col A, double-space options, labels, totals, zero-price support ----------
def header_row10():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Quote"
    put(ws, 1, 1, ["SYNTHETIC TRADING CO"])
    put(ws, 2, 1, ["Quotation", "Q-0001"])
    put(ws, 3, 1, ["Date", "2026-01-01"])
    put(ws, 5, 1, ["Customer", "Example Customer"])
    put(ws, 7, 1, ["Project", "Example Project"])
    put(ws, 10, 1, ["Product Number", "Qty", "Description", "Price (IDR)"])
    rows = [
        ("1_Server Compute", None, None, 315000000),
        ("P20001-B21", 1, "SYN Server Node", 150000000),
        ("P20001-B21  0D1", 1, "Factory Integrated", 0),
        ("P20002-B21", 2, "SYN 25Gb 2p NIC", 5000000),
        (None, 2, "Factory Integrated", 0),  # option row, blank part
        ("H00001", 1, "SYN 5Y Tech Care Essential", 0),  # zero-priced support: keep
        ("HX1A2B5", 1, "SYN 5Y Tech Care Critical", 0),
        ("HX1A2B5     SVN", 1, "SYN OneView Support", 0),
        ("HX1A2B50C4V", 1, "SYN DL380 Gen12 Support", 0),
        ("HA114A1", 1, "SYN Installation and Startup", 0),
        ("2_Storage", None, None, 40000000),
        ("P20003-B21", 4, "SYN 1.92TB NVMe SSD", 10000000),
        ("Subtotal", None, None, 355000000),
        ("Grand Total", None, None, 355000000),
    ]
    for i, r in enumerate(rows):
        put(ws, 11 + i, 1, list(r))
    put(ws, 11 + len(rows) + 3, 1, ["Notes: prices exclude VAT"])
    wb_save(wb, "header_row10.xlsx")
    s, st = "1_Server Compute", "2_Storage"
    save_expected("header_row10", [
        it("P20001-B21", 1, "SYN Server Node", label=s),
        it("P20002-B21", 2, "SYN 25Gb 2p NIC", label=s),
        it("H00001", 1, "SYN 5Y Tech Care Essential", label=s),
        it("HX1A2B5", 1, "SYN 5Y Tech Care Critical", label=s),
        it("HA114A1", 1, "SYN Installation and Startup", label=s),
        it("P20003-B21", 4, "SYN 1.92TB NVMe SSD", label=st),
    ], tables=1, dropped_min={"option row (option of previous part)": 3, "option row (no part number)": 1,
                              "total/subtotal row": 2})


# ---------- 3. column order variants, part col A/B/C, cross-check, text qty ----------
def col_variants():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "NoPartDescQty"
    put(ws, 1, 1, ["No", "Part Number", "Description", "Qty", "Unit Price", "Total Price"])
    put(ws, 2, 1, [1, "P30001-B21", "SYN Rack Server", 2, 1000000, 2000000])
    put(ws, 3, 1, [2, "P30002-B21", "SYN Power Supply", 4, 250000, 999000])  # mismatch -> Medium
    put(ws, 4, 1, [3, "Q1J09B", "SYN Fibre Cable", 10, 100000, 1000000])
    ws = wb.create_sheet("ItemQtyPart")
    put(ws, 3, 1, ["Item", "Qty", "Part#", "Description", "List Price", "Net Price"])
    put(ws, 4, 1, [1, 1, "S2A41AAE", "SYN Management License", 500, 400])
    put(ws, 5, 1, [2, "2 ea", "P30003-B21", "SYN Rail Kit", 50, 40])
    put(ws, 6, 1, [3, 3.0, "P30004-B21", "SYN Bezel", 10, 8])
    ws = wb.create_sheet("HPQty")
    put(ws, 2, 1, ["Product #", "HP Qty", "Product Description"])
    put(ws, 3, 1, ["P30005-B21", 6, "SYN 2.4TB SAS HDD"])
    put(ws, 4, 1, ["P30005-B21 0D1", 6, "Factory Integrated"])
    ws = wb.create_sheet("MaterialModel")
    put(ws, 1, 1, ["PURCHASE ORDER (synthetic)"])
    put(ws, 7, 1, ["Item", "Material/Model", "Quantity", "UM", "Net Price", "Net Amount"])
    put(ws, 8, 1, [10, "P30006-B21", 2, "EA", 3000000, 6000000])
    put(ws, 9, 1, [None, "SYN Storage Controller", None, None, None, None])
    wb_save(wb, "col_variants.xlsx")
    save_expected("col_variants", [
        it("P30001-B21", 2, "SYN Rack Server"),
        it("P30002-B21", 4, "SYN Power Supply", "Medium"),
        it("Q1J09B", 10, "SYN Fibre Cable"),
        it("S2A41AAE", 1, "SYN Management License"),
        it("P30003-B21", 2, "SYN Rail Kit", "Medium"),
        it("P30004-B21", 3, "SYN Bezel"),
        it("P30005-B21", 6, "SYN 2.4TB SAS HDD"),
        # PO with description on its own line under the material: no desc column -> Medium
        it("P30006-B21", 2, "", "Medium"),
    ], tables=4)


# ---------- 4. side-by-side tables (B-D and G-I) ----------
def side_by_side():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Compare"
    put(ws, 2, 2, ["Option A"])
    put(ws, 2, 7, ["Option B"])
    put(ws, 5, 2, ["Product Number", "Qty", "Description"])
    put(ws, 5, 7, ["Product Number", "Qty", "Description"])
    left = [("P40001-B21", 2, "SYN Gen12 Server"), ("P40001-B21#0D1", 2, "Factory Integrated"), ("P40002-B21", 4, "SYN 32GB DIMM")]
    right = [("P40011-B21", 3, "SYN Gen11 Server"), ("P40012-B21", 6, "SYN 16GB DIMM"), ("P40013-B21", 1, "SYN Rail Kit")]
    for i, r in enumerate(left):
        put(ws, 6 + i, 2, list(r))
    for i, r in enumerate(right):
        put(ws, 6 + i, 7, list(r))
    wb_save(wb, "side_by_side.xlsx")
    save_expected("side_by_side", [
        it("P40001-B21", 2, "SYN Gen12 Server"),
        it("P40002-B21", 4, "SYN 32GB DIMM"),
        it("P40011-B21", 3, "SYN Gen11 Server"),
        it("P40012-B21", 6, "SYN 16GB DIMM"),
        it("P40013-B21", 1, "SYN Rail Kit"),
    ], tables=2)


# ---------- 5. 9 visible sheets + hidden + very hidden ----------
def nine_sheets():
    wb = openpyxl.Workbook()
    exp = []
    for n in range(1, 10):
        ws = wb.active if n == 1 else wb.create_sheet()
        ws.title = f"Config {n}"
        put(ws, 5, 2, ["Product Number", "Qty", "Description"])
        for k in range(1, 3):
            pn = f"P5{n:02d}{k:02d}-B21"
            put(ws, 5 + k, 2, [pn, n * k, f"SYN config {n} part {k}"])
            exp.append(it(pn, n * k, f"SYN config {n} part {k}"))
    for title, state in (("Hidden calc", "hidden"), ("Very hidden", "veryHidden")):
        ws = wb.create_sheet(title)
        ws.sheet_state = state
        put(ws, 1, 1, ["Product Number", "Qty", "Description"])
        put(ws, 2, 1, ["P59999-B21", 1, "SYN must not import"])
    wb_save(wb, "nine_sheets.xlsx")
    save_expected("nine_sheets", exp, hidden=["Hidden calc", "Very hidden"], tables=9)


# ---------- 6. merged section labels (vertical iconid merge + horizontal merge in part col) ----------
def merged_labels():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Icon"
    put(ws, 5, 2, ["IconID", "Product Number", "Qty", "Description", "Price"])
    put(ws, 6, 2, ["1_Compute"])
    ws.merge_cells("B6:B8")
    put(ws, 6, 3, ["P60001-B21", 2, "SYN Compute Node", 1000])
    put(ws, 7, 3, ["P60002-B21", 4, "SYN Compute CPU", 500])
    put(ws, 8, 3, ["P60002-B21  0D1", 4, "Factory Integrated", 0])
    put(ws, 9, 2, ["2_Network"])
    ws.merge_cells("B9:B10")
    put(ws, 9, 3, ["JL700A", 2, "SYN ToR Switch", 800])
    put(ws, 10, 3, ["JL701A", 8, "SYN Transceiver", 50])
    ws = wb.create_sheet("Rows")
    put(ws, 3, 1, ["Product Number", "Qty", "Description"])
    put(ws, 4, 1, ["Section: Storage"])
    ws.merge_cells("A4:C4")
    ws["A4"].font = Font(bold=True)
    put(ws, 5, 1, ["P60011-B21", 1, "SYN Storage Shelf"])
    put(ws, 6, 1, ["Section: Backup"])
    ws.merge_cells("A6:C6")
    put(ws, 7, 1, ["P60012-B21", 2, "SYN Tape Drive"])
    wb_save(wb, "merged_labels.xlsx")
    save_expected("merged_labels", [
        it("P60001-B21", 2, "SYN Compute Node", label="1_Compute"),
        it("P60002-B21", 4, "SYN Compute CPU", label="1_Compute"),
        it("JL700A", 2, "SYN ToR Switch", label="2_Network"),
        it("JL701A", 8, "SYN Transceiver", label="2_Network"),
        it("P60011-B21", 1, "SYN Storage Shelf", label="Section: Storage"),
        it("P60012-B21", 2, "SYN Tape Drive", label="Section: Backup"),
    ], tables=2, dropped_min={"option row (option of previous part)": 1})


# ---------- 7. xlsx bytes named .xls; real BIFF .xls ----------
def xls_files():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "BoQ"
    put(ws, 4, 1, ["Product #", "Qty", "Product Description"])
    put(ws, 5, 1, ["P70001-B21", 3, "SYN Mislabelled Workbook Server"])
    put(ws, 6, 1, ["P70002-B21", 6, "SYN Mislabelled Workbook Disk"])
    wb_save(wb, "really_xlsx.xls")
    save_expected("really_xlsx", [
        it("P70001-B21", 3, "SYN Mislabelled Workbook Server"),
        it("P70002-B21", 6, "SYN Mislabelled Workbook Disk"),
    ], tables=1)

    import xlwt
    book = xlwt.Workbook()
    sh = book.add_sheet("Legacy")
    for c, v in enumerate(["Part Number", "Qty", "Description"]):
        sh.write(2, c, v)
    for r, row in enumerate([("P70011-B21", 2, "SYN Legacy Server"), ("P70012-B21", 1, "SYN Legacy PSU")]):
        for c, v in enumerate(row):
            sh.write(3 + r, c, v)
    book.save(os.path.join(ROOT, "legacy_biff.xls"))
    save_expected("legacy_biff", [it("P70011-B21", 2, "SYN Legacy Server"), it("P70012-B21", 1, "SYN Legacy PSU")], tables=1)


# ---------- 8. DOCX quote: label rows (gridSpan), repeated-header 2nd table, total row, T&C table ----------
def quote_docx():
    import docx
    d = docx.Document()
    d.add_paragraph("SYNTHETIC TRADING CO - Price Quotation")
    hdr = ["Qty", "Product #", "Product Description", "Price (IDR)"]

    def table(rows):
        t = d.add_table(rows=1 + len(rows), cols=4)
        for c, v in enumerate(hdr):
            t.cell(0, c).text = v
        for r, row in enumerate(rows, start=1):
            if isinstance(row, str):
                a = t.cell(r, 0).merge(t.cell(r, 2))
                a.text = row
                t.cell(r, 3).text = "IDR 1,000,000"
            elif row[0] == "TOTAL":
                a = t.cell(r, 0).merge(t.cell(r, 2))
                a.text = "Total Price"
                t.cell(r, 3).text = row[1]
            else:
                for c, v in enumerate(row):
                    t.cell(r, c).text = v
        return t

    table([
        "Worker BM Hybrid",
        ("3", "P80001-B21", "SYN Worker Server", "IDR 300,000,000"),
        ("3", "P80001-B21  B19", "SYN Worker Server localisation", "IDR 0"),
        ("6", "P80002-B21", "SYN Worker CPU", "IDR 60,000,000"),
        ("6", "P80002-B21  0D1", "Factory Integrated", "IDR 0"),
    ])
    d.add_page_break()
    table([
        ("12", "P80003-B21", "SYN Worker 64GB DIMM\nwith heat spreader", "IDR 48,000,000"),
        "Master Node",
        ("1", "H80001", "SYN 3Y Tech Care Basic", "IDR 0"),
        ("TOTAL", "IDR 408,000,000"),
    ])
    t = d.add_table(rows=3, cols=1)
    for r, v in enumerate(["Terms & Conditions", "Price excludes VAT", "Price valid 2 weeks"]):
        t.cell(r, 0).text = v
    d.save(os.path.join(ROOT, "quote.docx"))
    w, m = "Worker BM Hybrid", "Master Node"
    save_expected("quote", [
        it("P80001-B21", 3, "SYN Worker Server", label=w),
        it("P80002-B21", 6, "SYN Worker CPU", label=w),
        it("P80003-B21", 12, "SYN Worker 64GB DIMM with heat spreader", label=w),
        it("H80001", 1, "SYN 3Y Tech Care Basic", label=m),
    ], tables=1, dropped_min={"repeated header": 1, "option row (option of previous part)": 2, "total/subtotal row": 1})


# ---------- 9. PDFs ----------
def pdf_table(path, header, xs, pages, footer=True, letterhead=True):
    """pages: list of rows; row = list of cell strings, or ("wrap", text, col) continuation line."""
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    c = canvas.Canvas(path, pagesize=A4)
    c.setTitle("synthetic")
    for pi, rows in enumerate(pages, start=1):
        y = 800
        if letterhead:
            c.setFont("Helvetica-Bold", 12)
            c.drawString(40, y, "SYNTHETIC TRADING CO")
            y -= 16
            c.setFont("Helvetica", 9)
            c.drawString(40, y, "Jl. Contoh No. 1, Jakarta")
            y -= 30
        c.setFont("Helvetica-Bold", 9)
        for x, h in zip(xs, header):
            c.drawString(x, y, h)
        y -= 16
        c.setFont("Helvetica", 9)
        for row in rows:
            if isinstance(row, tuple) and row[0] == "wrap":
                y += 4  # wrapped line sits tight under its row
                c.drawString(xs[row[2]], y, row[1])
            else:
                for x, v in zip(xs, row):
                    if v:
                        c.drawString(x, y, v)
            y -= 14
        if footer:
            c.drawString(270, 40, f"Page {pi} of {len(pages)}")
        c.showPage()
    c.save()


def pdfs():
    hdr = ["Qty", "Product #", "Product Description", "Price (IDR)"]
    xs = [40, 80, 170, 470]
    p1 = [
        ["2", "P90001-B21", "SYN Gen12 Server Chassis", "200.000.000"],
        ["2", "P90001-B21 0D1", "Factory Integrated", "0"],
        ["4", "P90002-B21", "SYN Xeon 32-core Processor for Gen12 servers", "80.000.000"],
        ("wrap", "with high performance heatsink kit", 2),
    ]
    p1 += [[str(k), f"P9{k:04d}-B21", f"SYN filler part {k}", "1.000.000"] for k in range(10, 40)]
    p2 = [
        ["16", "P90003-B21", "SYN 64GB DDR5 RDIMM", "64.000.000"],
        ("wrap", "dual rank x4", 2),
        ("wrap", "registered smart memory kit", 2),
        ["1", "H90001", "SYN 5Y Tech Care Essential Service", "0"],
        ["", "", "Total", "345.000.000"],
    ]
    pdf_table(os.path.join(ROOT, "quote_multipage.pdf"), hdr, xs, [p1, p2])
    exp = [
        it("P90001-B21", 2, "SYN Gen12 Server Chassis"),
        it("P90002-B21", 4, "SYN Xeon 32-core Processor for Gen12 servers with high performance heatsink kit", "Medium"),
    ]
    exp += [it(f"P9{k:04d}-B21", k, f"SYN filler part {k}") for k in range(10, 40)]
    exp += [
        it("P90003-B21", 16, "SYN 64GB DDR5 RDIMM dual rank x4 registered smart memory kit", "Medium"),
        it("H90001", 1, "SYN 5Y Tech Care Essential Service"),
    ]
    save_expected("quote_multipage", exp, tables=1,
                  dropped_min={"repeated header": 1, "option row (option of previous part)": 1, "total/subtotal row": 1,
                               "page footer": 2})

    # PO: PN | Qty | Product Description | Price, zero-priced service lines kept
    hdr = ["PN", "Qty", "Product Description", "Price"]
    xs = [40, 130, 170, 480]
    rows = [
        ["P91001-B21", "1", "SYN Edge Server", "45.000.000"],
        ["HA114A1", "1", "SYN Installation and Startup Service", "0"],
        ["HA114A1 5A6", "1", "SYN Startup option", "0"],
        ["HZ2B3C5", "1", "SYN 3Y Tech Care Critical", "0"],
        ["", "", "Grand Total", "45.000.000"],
    ]
    pdf_table(os.path.join(ROOT, "po.pdf"), hdr, xs, [rows], footer=False)
    save_expected("po", [
        it("P91001-B21", 1, "SYN Edge Server"),
        it("HA114A1", 1, "SYN Installation and Startup Service"),
        it("HZ2B3C5", 1, "SYN 3Y Tech Care Critical"),
    ], tables=1, dropped_min={"option row (option of previous part)": 1, "total/subtotal row": 1})

    # scanned: image only, no text layer
    from PIL import Image, ImageDraw
    from reportlab.lib.utils import ImageReader
    from reportlab.pdfgen import canvas
    img = Image.new("L", (600, 300), 255)
    dr = ImageDraw.Draw(img)
    for k in range(8):
        dr.rectangle([20, 20 + k * 30, 580, 40 + k * 30], outline=0)
    buf = io.BytesIO()
    img.save(buf, "PNG")
    c = canvas.Canvas(os.path.join(ROOT, "scanned.pdf"))
    c.drawImage(ImageReader(io.BytesIO(buf.getvalue())), 40, 400, 500, 250)
    c.showPage()
    c.save()
    save_expected("scanned", error="scanned PDF")

    c = canvas.Canvas(os.path.join(ROOT, "encrypted.pdf"), encrypt="synthetic-pw")
    c.drawString(40, 800, "PN Qty Description")
    c.showPage()
    c.save()
    save_expected("encrypted", error="password-protected")


# ---------- 10. PO jumlah: qty vs money ----------
def po_jumlah():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "JumlahIsQty"
    put(ws, 2, 1, ["No", "PN", "Uraian", "Jumlah", "Satuan", "Harga Satuan", "Total"])
    put(ws, 3, 1, [1, "P92001-B21", "SYN Server Lokal", 2, "unit", 50000000, 100000000])
    put(ws, 4, 1, [2, "P92002-B21", "SYN Disk Lokal", 8, "pcs", 2000000, 16000000])
    ws = wb.create_sheet("JumlahIsMoneyOnly")
    put(ws, 2, 1, ["PN", "Uraian", "Harga", "Jumlah"])
    put(ws, 3, 1, ["P92011-B21", "SYN Amount only", 1500000, 3000000])
    put(ws, 4, 1, ["P92012-B21", "SYN Amount only 2", 2500000, 2500000])
    ws = wb.create_sheet("QtyAndJumlah")
    put(ws, 2, 1, ["PN", "Qty", "Uraian", "Harga", "Jumlah"])
    put(ws, 3, 1, ["P92021-B21", 3, "SYN Switch", 1000000, 3000000])
    put(ws, 4, 1, ["P92022-B21", 2, "SYN Cable", 50000, 100000])
    wb_save(wb, "po_jumlah.xlsx")
    save_expected("po_jumlah", [
        it("P92001-B21", 2, "SYN Server Lokal"),
        it("P92002-B21", 8, "SYN Disk Lokal"),
        it("P92021-B21", 3, "SYN Switch"),
        it("P92022-B21", 2, "SYN Cable"),
    ], tables=2, notes_min=1)


# ---------- 11. CSV: text qty, standalone option strip, Low rows that must be flagged ----------
def csv_file():
    rows = [
        "Part Number;Qty;Description",
        "P93001-B21  0D1;1;SYN Standalone with option",
        "P93002-B21;2 ea;SYN Text qty",
        'P93003-B21;3 pcs;"SYN Quoted; with delimiter"',
        "P93004-B21;;SYN Missing qty",
        "P93005-B21;0;SYN Zero qty",
        "X-1;1;SYN Unknown shape",
    ]
    with open(os.path.join(ROOT, "items.csv"), "w", newline="") as f:
        f.write("\r\n".join(rows) + "\r\n")
    save_expected("items", [
        it("P93001-B21", 1, "SYN Standalone with option"),
        it("P93002-B21", 2, "SYN Text qty", "Medium"),
        it("P93003-B21", 3, "SYN Quoted; with delimiter", "Medium"),
        it("P93004-B21", 0, "SYN Missing qty", "Low"),
        it("P93005-B21", 0, "SYN Zero qty", "Low"),
        it("X-1", 1, "SYN Unknown shape", "Low"),
    ], tables=1)


# ---------- 12. NQ PDF: Part# wrapped onto the baseline below, wide head next to the deal no ----------
def nq_wrapped():
    from reportlab.lib.pagesizes import landscape, A4
    from reportlab.pdfbase.pdfmetrics import stringWidth
    from reportlab.pdfgen import canvas
    H = 595
    c = canvas.Canvas(os.path.join(ROOT, "nq_wrapped.pdf"), pagesize=landscape(A4))
    c.setFont("Helvetica-Bold", 12)
    c.drawString(355, H - 20, "Legal Quotation")
    c.setFont("Helvetica", 8)
    for h, x in [("Item", 33), ("Qty", 74), ("Part#", 101), ("Description", 205), ("Net Price", 743)]:
        c.drawString(x, H - 86, h)
    c.drawString(156, H - 80, "Deal")
    c.drawString(156, H - 91, "Number")
    rows = [  # (qty, part, desc, kind)
        (2, "P95001-B21", "SYN NQ server", None),
        (3, "P95002-B21", "SYN NQ wide wrapped part", "wide"),  # head fills the cell, `1` on the line below
        (4, "", "SYN NQ row without part", None),  # qty, no part: Low, never an option row
        (4, "", "Factory Integrated", None),  # owner decision 1: option row
        (5, "P95003-B21", "SYN NQ after wrap", None),
    ]
    top = H - 130
    for n, (q, pn, desc, kind) in enumerate(rows, start=1):
        a, m, b = top, top - 5.4, top - 10.8
        c.setFont("Helvetica", 8)
        c.drawString(156, a, "51000001-")
        c.drawString(205, a, desc)
        c.drawString(33, m, str(n))
        c.drawString(74, m, str(q))
        if kind == "wide":
            c.setFont("Helvetica", 8 * 49 / stringWidth(pn[:-1], "Helvetica", 8))
            c.drawString(101, a, pn[:-1])
            c.setFont("Helvetica", 8)
            c.drawString(101, b, pn[-1])
        elif pn:
            c.drawString(101, m, pn)
        c.drawRightString(775, m, "1.000.000")
        c.drawString(156, b, "8")
        top -= 40
    c.showPage()
    c.save()
    save_expected("nq_wrapped", [
        it("P95001-B21", 2, "SYN NQ server"),
        it("P95002-B21", 3, "SYN NQ wide wrapped part", "Medium"),
        it("", 4, "SYN NQ row without part", "Low"),
        it("P95003-B21", 5, "SYN NQ after wrap"),
    ], tables=1, dropped_min={"option row (no part number)": 1})


# ---------- 13. short trailing tokens: only a 3-char separate token is an option ----------
def short_tail():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Tails"
    put(ws, 1, 1, ["Part Number", "Qty", "Description"])
    rows = [
        ("Q96001AA S", 1, "SYN stray 1-char tail"),  # not an option: Low, never stripped
        ("P96002-B21", 2, "SYN parent"),
        ("P96002-B21 0D", 2, "SYN 2-char tail after parent"),  # not an option of the previous part
        ("HX1A2B5  SVN", 1, "SYN care pack with option"),  # 3 chars: option stripped
        ("P96003-B21 0C4V", 1, "SYN 4-char separate tail"),  # 4 only when glued: Low
    ]
    for i, r in enumerate(rows):
        put(ws, 2 + i, 1, list(r))
    wb_save(wb, "short_tail.xlsx")
    save_expected("short_tail", [
        it("Q96001AA S", 1, "SYN stray 1-char tail", "Low"),
        it("P96002-B21", 2, "SYN parent"),
        it("P96002-B21 0D", 2, "SYN 2-char tail after parent", "Low"),
        it("HX1A2B5", 1, "SYN care pack with option"),
        it("P96003-B21 0C4V", 1, "SYN 4-char separate tail", "Low"),
    ], tables=1)


# ---------- 14. qty text with separators: never parsed silently ----------
def qty_text():
    rows = [
        "Part Number;Qty;Description",
        "P97001-B21;1.000;SYN id-ID thousand",  # 1 or 1000: Low
        "P97002-B21;1,000;SYN en thousand",  # Low
        "P97003-B21;2,0;SYN decimal comma",  # Low
        "P97004-B21;2.0;SYN dot zero",  # one reading: 2, Medium
        "P97005-B21;3;SYN plain",
    ]
    with open(os.path.join(ROOT, "qty_text.csv"), "w", newline="") as f:
        f.write("\r\n".join(rows) + "\r\n")
    save_expected("qty_text", [
        it("P97001-B21", 0, "SYN id-ID thousand", "Low"),
        it("P97002-B21", 0, "SYN en thousand", "Low"),
        it("P97003-B21", 0, "SYN decimal comma", "Low"),
        it("P97004-B21", 2, "SYN dot zero", "Medium"),
        it("P97005-B21", 3, "SYN plain"),
    ], tables=1)


# ---------- 15. PDF desc continuation: next page under repeated header, full row pitch ----------
def desc_continued():
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    c = canvas.Canvas(os.path.join(ROOT, "desc_continued.pdf"), pagesize=A4)
    xs = [40, 120, 400]

    def head():
        c.setFont("Helvetica-Bold", 12)
        c.drawString(40, 800, "SYNTHETIC TRADING CO")
        c.setFont("Helvetica-Bold", 9)
        for x, h in zip(xs, ["Product #", "Description", "Qty"]):
            c.drawString(x, 760, h)
        c.setFont("Helvetica", 9)
        return 744

    def row(y, pn, desc, q):
        c.drawString(40, y, pn)
        c.drawString(120, y, desc)
        c.drawRightString(410, y, q)

    y = head()
    row(y, "P98001-B21", "SYN Rack 42U with", "1")
    c.setFont("Helvetica-Bold", 9)
    c.drawString(120, y - 14, "side panels included")  # full 14pt pitch, bold
    c.setFont("Helvetica", 9)
    y -= 28
    fill = []
    while y > 100:
        k = (744 - y) // 14
        row(y, f"P980{k:02d}-B21", f"SYN filler {k}", "2")
        fill.append(it(f"P980{k:02d}-B21", 2, f"SYN filler {k}"))
        y -= 14
    row(y, "P98099-B21", "SYN Memory kit 64GB", "16")  # last line of page 1
    c.drawString(270, 40, "Page 1")
    c.drawString(400, 40, "of 2")  # footer straddles two columns
    c.showPage()
    y = head()
    c.drawString(120, y, "dual rank registered")  # continues on page 2 under the repeated header
    row(y - 14, "P98100-B21", "SYN PDU", "2")
    c.showPage()
    c.save()
    save_expected("desc_continued", [
        it("P98001-B21", 1, "SYN Rack 42U with side panels included", "Medium"),
        *fill,
        it("P98099-B21", 16, "SYN Memory kit 64GB dual rank registered", "Medium"),
        it("P98100-B21", 2, "SYN PDU"),
    ], tables=1, dropped_min={"repeated header": 1, "page footer": 1})


# ---------- 16. previous part + `-B21`: a full PN shape is an item, not an option ----------
def prev_dash():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "PrevDash"
    put(ws, 1, 1, ["Part Number", "Qty", "Description"])
    rows = [
        ("Q99001A", 1, "SYN base part"),
        ("Q99001A-B21", 1, "SYN real part = previous + dash suffix"),  # item
        ("HU9A6A5", 1, "SYN care pack"),
        ("HU9A6A50C4V", 1, "SYN glued 4-char option"),  # option of previous: dropped
        ("JL999A", 2, "SYN switch"),
        ("JL999AB", 2, "SYN switch variant"),  # 1-char glued: item
    ]
    for i, r in enumerate(rows):
        put(ws, 2 + i, 1, list(r))
    wb_save(wb, "prev_dash.xlsx")
    save_expected("prev_dash", [
        it("Q99001A", 1, "SYN base part"),
        it("Q99001A-B21", 1, "SYN real part = previous + dash suffix"),
        it("HU9A6A5", 1, "SYN care pack"),
        it("JL999A", 2, "SYN switch"),
        it("JL999AB", 2, "SYN switch variant"),
    ], tables=1, dropped_min={"option row (option of previous part)": 1})


# ---------- 17. qty header synonyms: Vol / Volume / Q'ty / Q’ty ----------
def qty_synonyms():
    wb = openpyxl.Workbook()
    heads = [
        ("Vol", ["No", "Kode Barang", "Uraian Pekerjaan", "Vol", "Sat"]),
        ("Volume", ["Kode Barang", "Uraian", "Volume"]),
        ("Qapos", ["Description", "Product No.", "Q'ty"]),
        ("Qcurly", ["Part Number", "Description", "Q\u2019ty"]),
    ]
    exp = []
    for n, (title, hdr) in enumerate(heads, start=1):
        ws = wb.active if n == 1 else wb.create_sheet()
        ws.title = title
        put(ws, 1, 1, hdr)
        pn, desc = f"P9A{n:03d}-B21", f"SYN {title} item"
        row = {"No": 1, "Sat": "unit"}
        for c, h in enumerate(hdr, start=1):
            v = row.get(h, pn if h in ("Kode Barang", "Product No.", "Part Number")
                        else desc if h in ("Uraian Pekerjaan", "Uraian", "Description") else n + 1)
            ws.cell(row=2, column=c, value=v)
        exp.append(it(pn, n + 1, desc))
    wb_save(wb, "qty_synonyms.xlsx")
    save_expected("qty_synonyms", exp, tables=4)


# ---------- 18. part cell normalisation: ZWSP, Unicode hyphens, NBSP before dash ----------
def part_unicode():
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Unicode"
    put(ws, 1, 1, ["Part Number", "Qty", "Description"])
    rows = [
        ("P9B001\u00a0-B21", 1, "SYN nbsp before dash"),
        ("P9B002-B21\u200b", 2, "SYN zero-width space"),
        ("\ufeffP9B003\u2011B21", 3, "SYN bom + non-breaking hyphen"),
        ("P9B004\u2010B21", 4, "SYN hyphen"),
        ("P9B005\u2212B21", 5, "SYN minus sign"),
        ("P9B006 - B21 0D1", 6, "SYN spaced dash with option"),
    ]
    for i, r in enumerate(rows):
        put(ws, 2 + i, 1, list(r))
    wb_save(wb, "part_unicode.xlsx")
    save_expected("part_unicode", [
        it("P9B001-B21", 1, "SYN nbsp before dash"),
        it("P9B002-B21", 2, "SYN zero-width space"),
        it("P9B003-B21", 3, "SYN bom + non-breaking hyphen"),
        it("P9B004-B21", 4, "SYN hyphen"),
        it("P9B005-B21", 5, "SYN minus sign"),
        it("P9B006-B21", 6, "SYN spaced dash with option"),
    ], tables=1)


# ---------- 19. vol is qty only as the exact header and only without a Qty header ----------
def vol_capacity():
    wb = openpyxl.Workbook()
    sheets = [
        # capacity columns left of the real Qty: never qty
        ("VolTB", ["Part Number", "Description", "Vol (TB)", "Qty"], [["P9B001A", "SYN storage shelf", 100, 4]]),
        ("VolSize", ["Part Number", "Description", "Volume Size", "Raw Vol", "Qty"], [["P9B002A", "SYN disk enclosure", 48, 96, 2]]),
        # bare Vol loses to an explicit Qty header
        ("VolQty", ["Part Number", "Description", "Vol", "Qty"], [["P9B003A", "SYN drive", 7, 3]]),
        # bare Vol is the only qty candidate but holds decimals / units: kept, Low
        ("VolDec", ["Kode Barang", "Uraian", "Vol"], [["P9B004A", "SYN array", 1.5], ["P9B005A", "SYN array", 2],
                                                     ["P9B006A", "SYN array", "100 TB"]]),
    ]
    for n, (title, hdr, rows) in enumerate(sheets):
        ws = wb.active if n == 0 else wb.create_sheet()
        ws.title = title
        put(ws, 1, 1, hdr)
        for r, row in enumerate(rows, start=2):
            put(ws, r, 1, row)
    wb_save(wb, "vol_capacity.xlsx")
    save_expected("vol_capacity", [
        it("P9B001A", 4, "SYN storage shelf"), it("P9B002A", 2, "SYN disk enclosure"), it("P9B003A", 3, "SYN drive"),
        it("P9B004A", 0, "SYN array", "Low"), it("P9B005A", 2, "SYN array", "Low"), it("P9B006A", 0, "SYN array", "Low"),
    ], tables=4)


# ---------- 20. letterhead repeated on page 2 without the table header ----------
def letterhead_wrap():
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    c = canvas.Canvas(os.path.join(ROOT, "letterhead_wrap.pdf"), pagesize=A4)

    def letterhead():
        c.setFont("Helvetica-Bold", 12)
        c.drawString(40, 800, "SYNTHETIC TRADING CO")
        c.setFont("Helvetica", 9)

    def row(y, pn, desc, q):
        c.drawString(40, y, pn)
        c.drawString(120, y, desc)
        c.drawRightString(410, y, q)

    letterhead()
    c.setFont("Helvetica-Bold", 9)
    for x, h in zip([40, 120, 400], ["Product #", "Description", "Qty"]):
        c.drawString(x, 760, h)
    c.setFont("Helvetica", 9)
    row(744, "P97001-B21", "SYN Server 1U", "2")
    row(730, "P97002-B21", "SYN Switch 48 port", "1")  # last line of page 1
    c.showPage()
    letterhead()  # page 2: letterhead only, no repeated header
    c.drawString(120, 760, "with stacking kit")
    row(746, "P97003-B21", "SYN PDU", "4")
    c.showPage()
    c.save()
    save_expected("letterhead_wrap", [
        it("P97001-B21", 2, "SYN Server 1U"),
        it("P97002-B21", 1, "SYN Switch 48 port with stacking kit", "Medium"),
        it("P97003-B21", 4, "SYN PDU"),  # no group_label from the letterhead
    ], tables=1, dropped_min={"page header": 1})  # the page-2 letterhead


# ---------- 21. NQ PDF: bottom desc line starts with a PN-shaped word ----------
def nq_pn_desc():
    from reportlab.lib.pagesizes import landscape, A4
    from reportlab.pdfgen import canvas
    H = 595
    c = canvas.Canvas(os.path.join(ROOT, "nq_pn_desc.pdf"), pagesize=landscape(A4))
    c.setFont("Helvetica-Bold", 12)
    c.drawString(355, H - 20, "Legal Quotation")
    c.setFont("Helvetica", 8)
    for h, x in [("Item", 33), ("Qty", 74), ("Part#", 101), ("Description", 205), ("Net Price", 743)]:
        c.drawString(x, H - 86, h)
    c.drawString(156, H - 80, "Deal")
    c.drawString(156, H - 91, "Number")
    rows = [("P96001-B21", "SYN NQ server", "SVC"), ("P96002-B21", "SYN NQ chassis", "H12345 Kit"),
            ("P96003-B21", "SYN NQ after", "SVC")]
    top = H - 130
    for n, (pn, desc, bot) in enumerate(rows, start=1):
        a, m, b = top, top - 5.4, top - 10.8
        c.drawString(156, a, "51000001-")
        c.drawString(205, a, desc)
        c.drawString(33, m, str(n))
        c.drawString(74, m, str(n))
        c.drawString(101, m, pn)
        c.drawRightString(775, m, "1.000.000")
        c.drawString(156, b, "8")
        c.drawString(205, b, bot)  # same cell, bottom baseline: description, not a new item
        top -= 40
    c.showPage()
    c.save()
    save_expected("nq_pn_desc", [
        it("P96001-B21", 1, "SYN NQ server SVC"),
        it("P96002-B21", 2, "SYN NQ chassis H12345 Kit"),
        it("P96003-B21", 3, "SYN NQ after SVC"),
    ], tables=1)


# ---------- 22. header-less pages, letterhead text differs per page ----------
def letterhead_vary():
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    c = canvas.Canvas(os.path.join(ROOT, "letterhead_vary.pdf"), pagesize=A4)

    def row(y, pn, desc, q):
        c.drawString(40, y, pn)
        c.drawString(120, y, desc)
        c.drawRightString(410, y, q)

    c.setFont("Helvetica-Bold", 12)
    c.drawString(40, 800, "SYNTHETIC TRADING CO")
    c.setFont("Helvetica-Bold", 9)
    for x, h in zip([40, 120, 400], ["Product #", "Description", "Qty"]):
        c.drawString(x, 760, h)
    c.setFont("Helvetica", 9)
    row(744, "P98001-B21", "SYN Server 1U", "2")
    row(730, "P98002-B21", "SYN Router 8 port", "1")
    c.showPage()
    # page 2: bigger letterhead with other text, continuation, a real section label
    c.setFont("Helvetica-Bold", 12)
    c.drawString(40, 800, "SYNTHETIC TRADING CO - continued")
    c.setFont("Helvetica", 9)
    c.drawString(120, 760, "with rack mount kit")
    c.setFont("Helvetica-Bold", 9)
    c.drawString(40, 746, "Storage")
    c.setFont("Helvetica", 9)
    row(732, "P98003-B21", "SYN Disk 2TB", "4")
    c.showPage()
    # page 3: running header in the body font (no size cue), then a continuation
    c.setFont("Helvetica", 9)
    c.drawString(40, 800, "Quotation SYN-001 (continued)")
    c.drawString(120, 780, "hot plug")
    row(766, "P98004-B21", "SYN PSU", "2")
    c.showPage()
    c.save()
    save_expected("letterhead_vary", [
        it("P98001-B21", 2, "SYN Server 1U"),
        it("P98002-B21", 1, "SYN Router 8 port with rack mount kit", "Medium"),
        it("P98003-B21", 4, "SYN Disk 2TB hot plug", "Medium", label="Storage"),
        it("P98004-B21", 2, "SYN PSU", label="Storage"),  # letterheads never become labels
    ], tables=1, dropped_min={"page header": 2})


# ---------- 23. deal folder for scan_folder / clean export ----------
# Ground truth lives in crates/boq-core/tests/scan_folder.rs. Names chosen so that NQ, PO and ToC are
# recognised from content only (no NQ/PO/ToC word in their file names).
def deal_folder():
    from reportlab.lib.pagesizes import landscape, A4
    from reportlab.pdfgen import canvas
    d = os.path.join(ROOT, "deal")
    os.makedirs(os.path.join(d, "sub"), exist_ok=True)

    # BoQ: CTO server qty 2 = node count; option rows dropped, `PN OPT` stripped
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "BoQ"
    put(ws, 1, 2, ["SYNTHETIC DEAL BOQ"])
    put(ws, 3, 2, ["No", "Qty", "Product #", "Product Description", "Unit Price"])
    rows = [
        (1, 2, "P70001-B21", "SYN ProLiant Compute DL380 Gen12 8SFF Configure-to-order Server", 100000000),
        (2, 4, "P70002-B21", "SYN Xeon 2.4GHz 32-core Processor Kit", 20000000),
        (None, 4, "P70002-B21 0D1", "Factory Integrated", 0),
        (3, 16, "P70003-B21", "SYN 64GB DDR5 RDIMM", 5000000),
        (None, 16, "P70003-B21#0D1", "Factory Integrated", 0),
        (4, 2, "HU4A6A5 R4Q", "SYN 5Y Tech Care Essential Service", 0),
    ]
    for i, r in enumerate(rows):
        put(ws, 4 + i, 2, list(r))
    wb.save(os.path.join(d, "BoQ_SYN-server.xlsx"))
    with open(os.path.join(d, "~$BoQ_SYN-server.xlsx"), "wb") as f:
        f.write(b"\x05synthetic-owner" + b"\x00" * 100)  # Office lock file: skipped

    # ToC template (content only: header `Spesifikasi yang dibutuhkan` / `diberikan`) + empty BoQ sheet
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "ToC"
    put(ws, 5, 2, ["No", "Komponen", "Spesifikasi yang dibutuhkan", None, None, "Spesifikasi Yang Diberikan", None,
                   "Keterangan", "Jumlah"])
    put(ws, 7, 2, [1, "Processor", "Min. 32 core"])
    put(ws, 8, 2, [2, "Memory", "Min. 512 GB"])
    bs = wb.create_sheet("BoQ")
    put(bs, 5, 2, ["No", "Qty", "Qty Per-Unit", "Product #", "Product Description"])
    wb.save(os.path.join(d, "Compliance_SYN_rev1.xlsx"))

    # NQ (content only: `Item Qty Part# … Description`)
    H = 595
    c = canvas.Canvas(os.path.join(d, "Quote_SYN_01.pdf"), pagesize=landscape(A4))
    c.setFont("Helvetica-Bold", 12)
    c.drawString(355, H - 20, "Legal Quotation")
    c.setFont("Helvetica", 8)
    for h, x in [("Item", 33), ("Qty", 74), ("Part#", 101), ("Description", 205), ("Net Price", 743)]:
        c.drawString(x, H - 86, h)
    for n, (q, pn, desc) in enumerate([(2, "P70001-B21", "SYN NQ server"), (4, "P70002-B21", "SYN NQ processor"),
                                        (16, "P70003-B21", "SYN NQ memory")], start=1):
        y = H - 110 - n * 16
        for x, v in [(33, str(n)), (74, str(q)), (101, pn), (205, desc)]:
            c.drawString(x, y, v)
        c.drawRightString(775, y, "1.000.000")
    c.showPage()
    c.save()

    # PO (content only: `PURCHASE ORDER` title above the table)
    c = canvas.Canvas(os.path.join(d, "SYN_order_001.pdf"), pagesize=A4)
    c.setFont("Helvetica-Bold", 14)
    c.drawString(40, 800, "PURCHASE ORDER")
    c.setFont("Helvetica", 9)
    c.drawString(40, 784, "No. SYN-001  Date 2026-01-01")
    for x, h in zip([40, 130, 170, 480], ["PN", "Qty", "Product Description", "Price"]):
        c.drawString(x, 750, h)
    for i, (pn, q, desc) in enumerate([("P70001-B21", "2", "SYN Server"), ("HU4A6A5", "2", "SYN Care Pack")]):
        for x, v in zip([40, 130, 170, 480], [pn, q, desc, "1.000.000"]):
            c.drawString(x, 734 - i * 14, v)
    c.showPage()
    c.save()

    # scanned PO: image only -> unreadable, kind from the file name
    shutil.copy(os.path.join(ROOT, "scanned.pdf"), os.path.join(d, "PO_scan_signed.pdf"))

    # tender spec: text, no line-item table
    c = canvas.Canvas(os.path.join(d, "RKS_Spesifikasi.pdf"), pagesize=A4)
    c.setFont("Helvetica", 10)
    for i, t in enumerate(["Rencana Kerja dan Syarat (synthetic)", "Bab 1. Ketentuan umum pengadaan server",
                           "Bab 2. Spesifikasi teknis minimum"]):
        c.drawString(40, 800 - i * 16, t)
    c.showPage()
    c.save()

    with open(os.path.join(d, "notes.txt"), "w") as f:
        f.write("synthetic meeting notes\n")

    # subfolder quote with a neutral name: BoQ from content (line-item table)
    wb = openpyxl.Workbook()
    ws = wb.active
    ws.title = "Quote"
    put(ws, 1, 1, ["Product Number", "Qty", "Description"])
    put(ws, 2, 1, ["JL663A", 2, "SYN 48-port Switch"])
    wb.save(os.path.join(d, "sub", "Penawaran_SYN.xlsx"))


def toc_template():
    from openpyxl.drawing.image import Image
    from PIL import Image as Pixels

    # "merged": Jumlah header spans header row + sub row (I3:I4), so there is no own cell for the node count
    for jumlah in (False, True, "merged"):
        wb = openpyxl.Workbook()
        ws = wb.active
        ws.title = "ToC"
        h = 3 if jumlah else 5
        put(ws, h, 2, ["No", " Spesifikasi yang\nDibutuhkan ", None, None, "No.",
                       "Spesifikasi Yang Diberikan", None,
                       "Jumblah" if jumlah else "Keterangan", "Keterangan" if jumlah else None])
        for ref in (f"B{h}:B{h+1}", f"C{h}:D{h}", f"F{h}:F{h+1}"):
            ws.merge_cells(ref)
        if jumlah == "merged":
            ws.merge_cells(f"I{h}:I{h+1}")
        for r in range(h, h + 6):
            ws.merge_cells(f"G{r}:H{r}")
        put(ws, h + 1, 3, ["Komponen", "Spesifikasi Minimun" if jumlah else "Spesifikasi Minimum"])
        put(ws, h + 2, 2, [1, "Processor", "Min. 32 core", None, 1, "Old offer"])
        put(ws, h + 3, 2, ["2", " Memory ", "512 GB\nECC"])
        put(ws, h + 5, 2, [3, "Pendinginan", "Redundant fans"])
        put(ws, h + 6, 3, ["Unnumbered footer"])
        png = io.BytesIO()
        Pixels.new("RGB", (10, 10), "white").save(png, format="PNG")
        ws.add_image(Image(png), f"G{h+2}")
        boq = wb.create_sheet("BOQ")
        put(boq, 5, 2, ["No", "Qty", "Qty Per-Unit", "Product #", "Product Description"] if jumlah
            else ["No", "Product Number", "Qty", "Description"])
        # previous deal: offer/source/status values, a link, a comment, 3 styled BoQ rows
        from openpyxl.comments import Comment
        from openpyxl.worksheet.table import Table
        ws.cell(row=h + 2, column=7).hyperlink = "https://example.invalid/old"
        put(ws, h + 2, 9 + bool(jumlah), ["Comply"])
        ws.cell(row=h + 2, column=9 + bool(jumlah)).comment = Comment("keep me", "syn")
        for r in range(6, 9):
            put(boq, r, 2, [r - 5, "OLD-PN", 4, "Old item"] + ([None] if jumlah else []))
            for c in range(2, 7 if jumlah else 6):
                boq.cell(row=r, column=c).font = Font(bold=True)
        if jumlah:
            boq.add_table(Table(displayName="BoqTable", ref="B5:F8"))
        else:
            boq.auto_filter.ref = "B5:E8"
        put(boq, 10, 8, ["untouched note"])
        wb_save(wb, {False: "toc_template.xlsx", True: "toc_template_j.xlsx", "merged": "toc_template_jm.xlsx"}[jumlah])


def toc_template_short():
    # short 35 pt bottom-aligned rows, narrow offer G:H = 30 + 9
    from openpyxl.styles import Alignment
    wb = openpyxl.load_workbook(os.path.join(ROOT, "toc_template.xlsx"))
    ws = wb["ToC"]
    ws.column_dimensions["G"].width, ws.column_dimensions["H"].width = 30, 9
    for r in range(7, 12):
        ws.row_dimensions[r].height = 35
        ws.cell(row=r, column=7).alignment = Alignment(wrap_text=True, vertical="bottom")
    wb_save(wb, "toc_template_short.xlsx")


# ---------- spec-match: synthetic QuickSpecs-style library (invented models, SKUs and text) ----------
LIB = os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "crates", "spec-match", "tests", "fixtures",
                   "library")


def spec_library():
    from reportlab.lib.pagesizes import A4
    from reportlab.pdfgen import canvas
    shutil.rmtree(LIB, ignore_errors=True)
    os.makedirs(LIB)

    def doc(name, title, pages, sku_x, desc_x, size):
        """pages: list of (heading, lines); line = (sku, desc), or a plain str note; None = image-only page."""
        c = canvas.Canvas(os.path.join(LIB, name), pagesize=A4, invariant=1)
        c.setFont("Helvetica-Bold", 18)
        c.drawString(40, 800, title)
        c.setFont("Helvetica", 10)
        c.drawString(40, 780, "Synthetic QuickSpecs-style test document. All names and numbers are invented.")
        c.showPage()
        for page in pages:
            if page is None:
                from PIL import Image
                from reportlab.lib.utils import ImageReader
                img = Image.new("L", (400, 200), 200)
                buf = io.BytesIO()
                img.save(buf, "PNG")
                c.drawImage(ImageReader(io.BytesIO(buf.getvalue())), 40, 500, 400, 200)
                c.showPage()
                continue
            heading, lines = page
            c.setFont("Helvetica-Bold", 12)
            c.drawString(40, 800, heading)
            c.setFont("Helvetica", size)
            y = 776
            for ln in lines:
                if isinstance(ln, str):
                    c.drawString(40, y, ln)
                else:
                    c.drawString(sku_x, y, ln[0])
                    c.drawString(desc_x, y, ln[1])
                y -= size + 6
            c.showPage()
        c.save()

    # Intel-style: description left, SKU in a right-hand column
    doc("syn_dl901_gen13.pdf", "SYN ProLiant DL901 Gen13", [
        ("Processors and Memory", [
            ("P90101-B21", "SYN Xeon-Gold 9001 2.4GHz 32-core 250W Processor Kit"),
            ("P90102-B21", "SYN Xeon-Platinum 9002 2.8GHz 64-core 350W Processor Kit"),
            ("P90103-B21", "SYN 64GB (1x64GB) Dual Rank x4 DDR5-5600 Registered Memory Kit"),
            "Notes: DDR5-5600 memory runs at 4800 MT/s with 2 DIMMs per channel.",
            "DL901 Gen13 supports up to 32 DIMM slots.",
        ]),
        ("Storage, Networking and Power", [
            ("P90104-B21", "SYN 1.92TB NVMe Mixed Use SFF SSD"),
            ("P90105-B21", "SYN Ethernet 10/25Gb 2-port SFP28 Adapter"),
            ("P90106-B21", "SYN 1600W Flex Slot Titanium Power Supply Kit"),
            ("R9A01A", "SYN 2U Rack Rail Kit"),
        ]),
    ], sku_x=470, desc_x=40, size=9)

    # AMD/GPU-style: SKU first, description right; no generation in the title
    doc("syn_xd905.pdf", "SYN Compute XD905", [
        ("Accelerators", [
            ("R9B01A", "SYN EPYC 9905 2.5GHz 96-core 400W Processor"),
            ("P90201-B21", "SYN MI300X class 192GB OAM Accelerator"),
            ("P90202-B21", "SYN H200 class 141GB PCIe Accelerator"),
            "MI300X class accelerators need the 3000W power option.",
            ("P90203-B21", "SYN 3000W Titanium Power Supply"),
            ("P90204-B21", "SYN 400Gb 1-port OSFP Adapter"),
            ("S9C01AAE", "SYN Fleet Management E-LTU"),
        ]),
    ], sku_x=40, desc_x=130, size=10)

    # one text page, one image-only page, one more text page
    doc("syn_ml907_gen12.pdf", "SYN ProLiant ML907 Gen12", [
        ("Processors", [("P90301-B21", "SYN Xeon-Silver 9003 2.0GHz 16-core 150W Processor Kit")]),
        None,
        ("Power", [("P90302-B21", "SYN 800W Flex Slot Platinum Power Supply Kit")]),
    ], sku_x=470, desc_x=40, size=9)
    print("library:", sorted(os.listdir(LIB)))


ALL = [header_row1, header_row10, col_variants, side_by_side, nine_sheets, merged_labels, xls_files, quote_docx, pdfs,
       po_jumlah, csv_file, nq_wrapped, short_tail, qty_text, desc_continued, prev_dash, qty_synonyms, part_unicode,
       vol_capacity, letterhead_wrap, nq_pn_desc, letterhead_vary, deal_folder, toc_template, toc_template_short,
       spec_library]

if __name__ == "__main__":
    import sys
    # `gen_fixtures.py name…` regenerates only those (keeps the other committed files byte-identical)
    pick = [f for f in ALL if f.__name__ in sys.argv[1:]] if sys.argv[1:] else ALL
    if not sys.argv[1:]:
        shutil.rmtree(ROOT, ignore_errors=True)
    os.makedirs(EXP, exist_ok=True)
    for fn in pick:
        fn()
    print("fixtures:", sorted(f for f in os.listdir(ROOT) if f != "expected"))
