"""Official 2021, 2022 and 2024 Form 1040s filled with invented people.

usage: make_1040_years.py <dir with f1040-<year>.pdf> <out dir>     Needs: pip install pypdf
Blanks: irs.gov/pub/irs-prior/f1040--<year>.pdf
"""
import json, pathlib, sys
from fillpdf import fill

src, out = map(pathlib.Path, sys.argv[1:3]); out.mkdir(parents=True, exist_ok=True)
# Field numbers of the first name box, first dependent, and designee.
for year, you, dep, des, prep in [(2021, 2, 16, 32, 39), (2022, 2, 16, 30, 37), (2024, 4, 20, 30, 37)]:
    row = lambda page, at, vals: {(page, f"f{page + 1}_{at + i:02}"): v for i, v in enumerate(vals) if v}
    fill(src / f"f1040-{year}.pdf", out / f"f1040-{year}.pdf", {
        **row(0, you, ["Rosalind K", "Achterberg", "347620918", "Tavish", "Achterberg", "347620919", "55 Millrace Ct", "3", "Dover", "DE", "19901"]),
        **row(0, dep, ["Juniper Achterberg", "347620920", "Daughter", "Callum Reyes", "347620921", "Nephew"]),
        **row(1, des, ["Hestia Morrow", "302-555-0116"]),
        **row(1, prep, ["302-555-0139", "rosalind.a@example.com", "Ulrich Penhaligon", "P03318824", "Penhaligon Tax LLP", "302-555-0150", "9 Loockerman St, Dover, DE 19904", "510093377"])})
    (out / f"f1040-{year}.truth.json").write_text(json.dumps({
        "hide": ["Rosalind", "Achterberg", "347620918", "Tavish", "347620919", "55 Millrace Ct", "Dover", "19901", "Juniper", "347620920", "Callum", "Reyes", "347620921", "Hestia", "Morrow", "302-555-0116",
                 "302-555-0139", "rosalind.a@example.com", "Ulrich", "Penhaligon", "P03318824", "302-555-0150", "9 Loockerman St", "510093377"],
        "keep": ["Daughter", "Nephew", "Filing Status", "Dependents", "Child tax credit"]}, indent=1))
