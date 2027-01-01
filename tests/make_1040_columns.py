"""Draws the top of a 2024-or-earlier Form 1040, where dependents are a table
with headings across the top (2025 turned it on its side). Everyone is invented.

usage: make_1040_columns.py <out dir>      Needs nothing but Python.
"""
import json, pathlib, sys

out = pathlib.Path(sys.argv[1])
# Positions were measured on a picture of the form: (x, baseline, text, size).
X = lambda px: 36 + (px - 85) * 540 / 1222
Y = lambda px: 792 - (40 + (px - 100) * 540 / 1222)
text = []
def put(x, y, s, size=7): text.append((X(x), Y(y), s, size))
def comb(x, y, digits, step=24): [put(x + i * step, y, d, 9) for i, d in enumerate(digits)]

put(104, 138, "1040", 20); put(85, 138, "Form", 6)
put(224, 115, "Department of the Treasury\u2014Internal Revenue Service", 6); put(613, 115, "(99)", 6)
put(224, 143, "U.S. Individual Income Tax Return", 12); put(679, 138, "2022", 18)
put(810, 143, "OMB No. 1545-0074", 6.5); put(981, 143, "IRS Use Only\u2014Do not write or staple in this space.", 6)
put(85, 183, "Filing Status", 9); put(248, 186, "Single"); put(346, 186, "Married filing jointly"); put(557, 186, "Married filing separately (MFS)")
put(850, 186, "Head of household (HOH)"); put(1095, 186, "Qualifying widow(er) (QW)")
put(85, 208, "Check only"); put(85, 228, "one box.")
put(220, 214, "If you checked the MFS box, enter the name of your spouse. If you checked the HOH or QW box, enter the child's name if the qualifying", 7.5)
put(220, 238, "person is a child but not your dependent", 7.5)
put(94, 267, "Your first name and middle initial"); put(550, 267, "Last name"); put(1072, 267, "Your social security number")
put(85, 298, "Robin", 9); put(543, 298, "Brook", 9); comb(1073, 298, "222222222")
put(94, 321, "If joint return, spouse's first name and middle initial"); put(550, 321, "Last name"); put(1072, 321, "Spouse's social security number")
put(85, 352, "Sam", 9); put(543, 352, "Brook", 9); comb(1073, 352, "333333333")
put(94, 375, "Home address (number and street). If you have a P.O. box, see instructions."); put(957, 375, "Apt. no."); put(1072, 378, "Presidential Election Campaign")
put(1072, 400, "Check here if you, or your"); put(1072, 420, "spouse if filing jointly, want $3"); put(1072, 441, "to go to this fund. Checking a")
put(1072, 461, "box below will not change"); put(1072, 482, "your tax or refund."); put(1168, 507, "You"); put(1250, 507, "Spouse")
put(85, 407, "1519 Denson Ave", 9)
put(94, 430, "City, town, or post office. If you have a foreign address, also complete spaces below."); put(778, 430, "State"); put(925, 430, "ZIP code")
put(85, 461, "Sunnyside", 9); put(831, 461, "wa", 9); put(964, 461, "98944", 9)
put(94, 484, "Foreign country name"); put(599, 484, "Foreign province/state/county"); put(925, 484, "Foreign postal code")
put(85, 546, "At any time during 2022, did you receive, sell, exchange, or otherwise dispose of any financial interest in any virtual currency?"); put(1168, 546, "Yes"); put(1250, 546, "No")
put(85, 584, "Standard", 9); put(85, 607, "Deduction", 9)
put(215, 581, "Someone can claim:"); put(443, 581, "You as a dependent"); put(671, 581, "Your spouse as a dependent")
put(248, 608, "Spouse itemizes on a separate return or you were a dual-status alien")
put(85, 647, "Age/Blindness"); put(215, 647, "You:"); put(297, 647, "Were born before January 2, 1957"); put(623, 647, "Are blind"); put(737, 647, "Spouse:")
put(851, 647, "Was born before January 2, 1957"); put(1177, 647, "Is blind")
put(85, 680, "Dependents", 9); put(215, 678, "(see instructions):"); put(641, 678, "(2) Social security"); put(820, 678, "(3) Relationship"); put(993, 678, "(4)"); put(1039, 678, "if qualifies for (see instructions):")
put(85, 708, "If more"); put(219, 702, "(1) First name"); put(408, 702, "Last name"); put(677, 698, "number"); put(853, 698, "to you"); put(984, 702, "Child tax credit", 6.5); put(1132, 702, "Credit for other dependents", 6.3)
for y, s in [(728, "than four"), (748, "dependents,"), (768, "see instructions"), (788, "and check"), (807, "here")]: put(85, y, s)
put(215, 733, "Ariel Noble", 9); comb(614, 733, "444444444", 20.6); put(805, 733, "Daughter", 9)
put(215, 760, "Theo James", 9); put(408, 760, "Vance", 9); comb(614, 760, "555555555", 20.6); put(805, 760, "Nephew", 9)
for y, n, label, amt in [(841, "1", "Wages, salaries, tips, etc. Attach Form(s) W-2", "42,000"), (868, "2a", "Tax-exempt interest", ""), (895, "3a", "Qualified dividends", "1,310"), (922, "4a", "IRA distributions", "")]:
    put(222, y, n); put(264, y, label); put(1252, y, amt, 9)

esc = lambda s: s.replace("\\", r"\\").replace("(", r"\(").replace(")", r"\)")
body = "\n".join(f"BT /F1 {z} Tf {x:.2f} {y:.2f} Td ({esc(s)}) Tj ET" for x, y, s, z in text if s).encode("cp1252")
objs = [b"<</Type/Catalog/Pages 2 0 R>>", b"<</Type/Pages/Kids[3 0 R]/Count 1>>",
        b"<</Type/Page/Parent 2 0 R/MediaBox[0 0 612 792]/Contents 4 0 R/Resources<</Font<</F1 5 0 R>>>>>>",
        b"<</Length %d>>stream\n" % len(body) + body + b"\nendstream",
        b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>"]
pdf, at = b"%PDF-1.4\n", []
for i, o in enumerate(objs, 1):
    at.append(len(pdf)); pdf += b"%d 0 obj\n" % i + o + b"\nendobj\n"
xref = len(pdf)
pdf += b"xref\n0 %d\n0000000000 65535 f \n" % (len(objs) + 1) + b"".join(b"%010d 00000 n \n" % a for a in at)
pdf += b"trailer<</Size %d/Root 1 0 R>>\nstartxref\n%d\n%%%%EOF\n" % (len(objs) + 1, xref)
out.mkdir(parents=True, exist_ok=True)
(out / "1040-columns.pdf").write_bytes(pdf)
(out / "1040-columns.truth.json").write_text(json.dumps({
    "hide": ["Robin", "Sam", "Brook", "2 2 2 2 2 2 2 2 2", "3 3 3 3 3 3 3 3 3", "4 4 4 4 4 4 4 4 4", "5 5 5 5 5 5 5 5 5", "1519 Denson Ave", "Sunnyside", "98944",
             "Ariel", "Noble", "Theo", "Vance"],
    "keep": ["(2) Social security", "number", "to you", "You as a dependent", "Child tax credit", "Credit for other dependents", "Dependents",
             "box below will not change", "Daughter", "Nephew", "wa", "42,000", "1,310", "Qualified dividends"]}, indent=1) + "\n")
