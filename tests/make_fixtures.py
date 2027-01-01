"""Builds test PDFs (all people and numbers are invented) with truth files.

usage: make_fixtures.py <dir with blank IRS forms> <out dir>
Needs: pip install pypdf reportlab
"""
import io, json, pathlib, sys
import pypdf
from reportlab.pdfgen import canvas
from reportlab.lib.pagesizes import letter

irs, out = map(pathlib.Path, sys.argv[1:3]); out.mkdir(parents=True, exist_ok=True)

def truth(name, hide, keep): (out / f"{name}.truth.json").write_text(json.dumps({"hide": hide, "keep": keep}, indent=1))

def fill(form, name, values, keep, hide=None, pages=None, flat=False):
    """values: {(page, field): text}"""
    r = pypdf.PdfReader(irs / f"{form}.pdf"); w = pypdf.PdfWriter(); w.append(r)
    for pi, p in enumerate(w.pages):
        v = {}
        for a in p.get("/Annots") or []:
            a = a.get_object(); t = a.get("/T")
            if t and (pi, t.split("[")[0]) in values: v[t] = values[(pi, t.split("[")[0])]
        if v: w.update_page_form_field_values(p, v, auto_regenerate=False)
    if pages:
        for i in reversed(range(len(w.pages))):
            if i not in pages: w.remove_page(i)
    w.write(out / f"{name}.pdf")
    truth(name, hide if hide is not None else [x for x in values.values() if x not in keep], keep)

P = lambda n, d: {(n, k): v for k, v in d.items()}
fill("f1040", "1040", {**P(0, {
    "f1_14": "John Q", "f1_15": "Smith", "f1_16": "412559081", "f1_17": "Mary A", "f1_18": "Smith", "f1_19": "523018877",
    "f1_20": "42 Maple Ave", "f1_21": "17K", "f1_22": "Austin", "f1_23": "TX", "f1_24": "78701",
    "f1_31": "Emma", "f1_32": "Liam", "f1_35": "Smith", "f1_36": "Smith-Ortiz"}), **P(1, {
    "f2_43": "512-555-0142", "f2_42": "Dana Whitfield", "f2_45": "Engineer", "f2_47": "Teacher", "f2_49": "512-555-0199", "f2_50": "jqsmith@example.com",
    "f2_51": "Priya Raman", "f2_52": "P01234567", "f2_53": "Blue Heron Tax Advisors LLC", "f2_54": "737-555-0100",
    "f2_55": "900 Congress Ave Suite 210, Austin, TX 78701", "f2_56": "471234567"})},
    keep=["Engineer", "Teacher", "TX", "Filing Status", "Internal Revenue Service"])
fill("fw2", "w2", P(1, {"f1_01": "412-55-9081", "f1_02": "46-7654321", "f1_03": "Harbor Point Dental LLC\n18 Dock Street\nGalveston, TX 77550",
    "f1_04": "HP-00417", "f1_05": "John Q", "f1_06": "Smith", "f1_08": "42 Maple Ave Apt 3B\nAustin, TX 78701", "f1_09": "98,450.00", "f1_10": "14,210.00",
    "f1_32": "TX", "f1_33": "32-0099887"}), keep=["98,450.00", "14,210.00", "Wages, tips, other compensation"],
    hide=["412-55-9081", "46-7654321", "Harbor Point Dental", "18 Dock Street", "Galveston", "77550", "HP-00417", "John Q", "Smith", "42 Maple Ave", "78701", "32-0099887"], pages=[1])
fill("f1065sk1", "k1", P(0, {"f1_6": "47-1234567", "f1_7": "Blue Heron Holdings LP\n900 Congress Ave\nAustin, TX 78701", "f1_8": "Ogden, UT", "f1_9": "523-01-8877",
    "f1_10": "Mary A Smith\n42 Maple Ave Apt 3B\nAustin, TX 78701", "f1_14": "33.3", "f1_34": "18,200", "f1_35": "4,100"}), keep=["18,200", "4,100", "33.3", "Ogden, UT"],
    hide=["47-1234567", "Blue Heron Holdings", "900 Congress Ave", "78701", "523-01-8877", "Mary A Smith", "42 Maple Ave"])
fill("f1099int", "1099int", P(1, {"f1_1": "First Coastal Credit Union\n77 Harbor Blvd\nGalveston, TX 77550\n409-555-0134", "f1_2": "74-9998887", "f1_3": "412-55-9081",
    "f1_4": "John Q Smith", "f1_5": "42 Maple Ave Apt 3B", "f1_6": "Austin, TX 78701", "f1_7": "0004459921", "f1_9": "1,204.55"}), keep=["1,204.55", "Interest income"],
    hide=["First Coastal Credit Union", "77 Harbor Blvd", "77550", "409-555-0134", "74-9998887", "412-55-9081", "John Q Smith", "42 Maple Ave", "78701", "0004459921"], pages=[1])
for f in ["f1040", "fw2", "f1065sk1", "f1099int", "f1099div", "f1120s"]:
    r = pypdf.PdfReader(irs / f"{f}.pdf"); w = pypdf.PdfWriter(); w.append(r)
    for i in reversed(range(len(w.pages))):
        if i > 2: w.remove_page(i)
    w.write(out / f"blank-{f}.pdf")

def page(name, lines, hide, keep, font="Helvetica", size=9, lead=13, rotate=0, extra=None):
    c = canvas.Canvas(str(out / f"{name}.pdf"), pagesize=letter, pageCompression=0); c.setTitle("SECRET TITLE John Q Smith"); c.setFont(font, size)
    y = 740
    for l in lines:
        for x, t, *al in ([(54, l)] if isinstance(l, str) else l): (c.drawRightString if al else c.drawString)(x, y, t)
        y -= lead
    if extra: extra(c)
    c.save(); truth(name, hide, keep)
    if rotate:
        w = pypdf.PdfWriter(); w.append(str(out / f"{name}.pdf")); w.pages[0].rotate(rotate); w.write(out / f"{name}.pdf")

rows = [("1010", "Chase Checking 4821", "45,210.33", ""), ("1020", "Savings - Wells Fargo x9907", "12,000.00", ""), ("1200", "Accounts Receivable", "88,140.10", ""),
    ("1500", "Equipment", "210,450.00", ""), ("2010", "Accounts Payable", "", "31,022.87"), ("2100", "Amex 1009", "", "4,880.12"), ("2150", "Due to shareholder - J Smith", "", "60,000.00"),
    ("2160", "Note payable - Blue Heron Holdings LP", "", "120,000.00"), ("3000", "Capital - Smith, Mary", "", "50,000.00"), ("4000", "Patient Revenue", "", "642,118.50"),
    ("6100", "Wages - Officer (John Smith)", "98,450.00", ""), ("6150", "Consulting - Priya Raman", "8,000.00", ""), ("6200", "Rent - 18 Dock Street", "24,000.00", ""),
    ("6300", "Price adjustments", "1,250.00", ""), ("6400", "Supplies 2024", "9,300.00", "")]
tb = ["Harbor Point Dental", "Trial Balance", "As of December 31, 2024", "", [(54, "Acct"), (110, "Description"), (440, "Debit", 1), (540, "Credit", 1)]]
tb += [[(54, a), (110, b), (440, c, 1), (540, d, 1)] for a, b, c, d in rows]
page("trial-balance", tb, ["Harbor Point Dental", "4821", "x9907", "9907", "1009", "J Smith", "Blue Heron Holdings", "Smith, Mary", "John Smith", "Priya Raman", "18 Dock Street"],
    ["1010", "1020", "2100", "6400", "45,210.33", "642,118.50", "Accounts Receivable", "Price adjustments", "Supplies 2024", "December 31, 2024", "Patient Revenue", "Equipment"])
page("letter", ["Dear Maria,", "", "Please wire the balance to account 000123456789, routing 021000021.", "Your spouse, Tom\u00e1s Garc\u00eda-L\u00f3pez (DOB 03/14/1979), can call 512-555-0199.",
    "SSN ending in 9081. Reach me at k.osei@example.com or 1600 Lakeview Terrace, Madison, WI 53703.", "We deducted $12,400 of mortgage interest for 2024 and $3,200 of charitable gifts.", "", "Regards,", "Kwame Osei, CPA"],
    ["Maria", "000123456789", "021000021", "Tom\u00e1s", "Garc\u00eda-L\u00f3pez", "03/14/1979", "512-555-0199", "9081", "k.osei@example.com", "1600 Lakeview Terrace", "53703", "Kwame", "Osei"],
    ["$12,400", "$3,200", "mortgage interest", "2024"], size=10, lead=16)
def tricks(c):
    c.setFillColorRGB(1, 1, 1); c.drawString(54, 500, "hidden white 999-88-7777"); c.setFillColorRGB(0, 0, 0)
    c.saveState(); c.translate(300, 300); c.rotate(90); c.drawString(0, 0, "Prepared for John Q Smith"); c.restoreState()
page("tricks", ["Client John Q Smith  SSN 412 55 9081", "Statement for Smith, John Q.", "SSN:412-55-9081 TOTAL 1,500.00"], ["John", "Smith", "412", "9081", "999-88-7777"], ["1,500.00", "TOTAL"], extra=tricks)
page("rotated", ["Client John Q Smith", "SSN 412-55-9081", "Net income 77,000"], ["John Q Smith", "412-55-9081"], ["77,000", "Net income"], rotate=90)
# Landscape as real software writes it: /Rotate 90 with content turned to match.
c = canvas.Canvas(str(out / "landscape.pdf"), pagesize=letter); c.setFont("Helvetica", 9); c.translate(612, 0); c.rotate(90)
for i, l in enumerate(["Client John Q Smith", "SSN 412-55-9081", "Net income 77,000"]): c.drawString(60, 540 - i * 14, l)
c.save(); w = pypdf.PdfWriter(); w.append(str(out / "landscape.pdf")); w.pages[0].rotate(90); w.write(out / "landscape.pdf")
truth("landscape", ["John Q Smith", "412-55-9081"], ["77,000", "Net income"])
# A scan: one full-page picture and nothing else.
import pypdfium2
im = pypdfium2.PdfDocument(str(out / "letter.pdf"))[0].render(scale=2).to_pil()
from reportlab.lib.utils import ImageReader
c = canvas.Canvas(str(out / "scan.pdf"), pagesize=letter); c.drawImage(ImageReader(im), 0, 0, 612, 792); c.save()
w = pypdf.PdfWriter(); w.append(str(out / "letter.pdf")); w.encrypt("pw"); w.write(out / "locked.pdf")
