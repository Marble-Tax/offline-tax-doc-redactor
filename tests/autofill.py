"""Fill any blank form with invented people by reading its own box labels.

usage: autofill.py <dir with blank PDFs> <out dir> [seed]
Needs: pip install pypdf pypdfium2 cryptography

Every box whose label asks for a name, address, number or contact detail gets
a value used nowhere else in that file, so a miss points at one box. Labels
come from the field's tooltip, else the text printed above or to the left.
This deliberately shares nothing with the app's own rules. Beside each PDF go
x.truth.json for `redact-cli eval` and x.labels.json (value -> box label).
"""
import io, json, multiprocessing, pathlib, random, re, sys
import pypdf, pypdfium2
from fillpdf import draw, N, texts

FIRST = "Adaline Bertram Calista Dorian Elspeth Fabian Giselle Horatio Isolde Jasper Katya Leopold Mirabel Nestor Odette Percival Quintina Rufus Sabine Thaddeus Ursula Valentin Winifred Xavier Yolanda Zoltan Anneliese Boris Clementine Desmond".split()
LAST = "Ashgrove Brandvold Castellano Drummond Eisenhart Fairweather Grimaldi Hawthorne Ivanovich Jankowski Kirkbride Lindgren Montague Novakova Oyelaran Pemberton Quesnel Rasmussen Silverstein Tremaine Underhill Vasquez Whittaker Yamaguchi Zielinski Abernethy Blackwood Carrington Delacroix Ellsworth".split()
COA = "Cobalt Juniper Larkspur Meridian Nimbus Obsidian Pinecrest Quarry Redwood Saffron Tamarack Umbra Verdant Willowbend Zephyr Bluestem Copperline Driftwood Emberly Foxglove".split()
COB = "Fabrication Logistics Roofing Veterinary Ceramics Brewing Optics Apparel Dentistry Irrigation Cartage Millwork Aviation Bakery Textiles".split()
ST = "Alder Birchwood Cedarhurst Dunmore Elmira Foxhall Glenbrook Hollis Ironwood Jessamine Kestrel Lindenhurst Maplehurst Northgate Orchardview".split()
CITY = ["Altoona", "Beloit", "Chesapeake", "Duluth", "Elkhart", "Fargo", "Galveston", "Hoboken", "Ithaca", "Joplin", "Kalispell", "Laramie", "Muncie", "Nashua", "Oshkosh", "Pocatello", "Racine", "Sheboygan", "Topeka", "Yakima"]
CITYCA = ["Brandon", "Camrose", "Dauphin", "Estevan", "Fernie", "Gander", "Huntsville", "Iqaluit", "Joliette", "Kenora", "Lethbridge", "Moncton", "Nanaimo", "Orillia", "Penticton", "Rimouski", "Sudbury", "Timmins", "Victoriaville", "Wetaskiwin"]

KINDS = [(k, re.compile(p, re.I)) for k, p in [
    ("", r"number of|name of (?:the )?(?:foreign )?country|country|province|territor|principal (?:product|business)|description|name change|address change|change of (?:name|address)|check|date|amount|total|percent|\bcode\b(?! ?\()|title|state (?:of|where|or)|plan name|plan number|form number|product|occupation|relationship|type of|website|ownership|activity|functional|tax year|year|month|cusip|exchange|ticker|number and class|class of"),
    ("ptin", r"\bptin\b"), ("email", r"e-?mail"), ("phone", r"phone|\bfax\b|contact number"),
    ("routing", r"routing"), ("account", r"(?:bank|deposit|savings|checking)[^.]{0,30}account|^.{0,12}account (?:number|no)|depositor account"),
    ("bn", r"program account|business number|account number|payroll account|partnership account|trust account|filer.identification"),
    ("ein", r"employer(?:'s)? (?:identification|id)|\bein\b|federal id"), ("sin", r"social insurance|\bsin\b"), ("ssn", r"social security (?:n|\()|\bssn\b"),
    ("tin", r"identifying number|identification (?:number|no)|\btin\b|taxpayer id|\bitin\b"),
    ("nameaddr", r"name(?:\(s\))?,?(?: and)? (?:full )?(?:mailing )?address|name, (?:street )?address"),
    ("zip", r"^.{0,30}(?:zip|postal) (?:or foreign postal )?code"), ("citystzip", r"city.{0,40}(?:zip|postal)"), ("city", r"\bcity\b|\btown\b"),
    ("street", r"number,? (?:and )?street|street|address|p\.?o\.? box"),
    ("company", r"(?:firm|corporation|partnership|entity|employer|payer|payor|company|filer|organization|business|trust|estate|trade|agent|withholding|issuer|association|legal|lender|contractor|bank|institution)(?:'s|\(s\))?(?: \([^)]*\))? (?:legal |trade |full )?name|name of (?:the )?(?:\w+ ){0,3}(?:corporation|partnership|entity|firm|company|organization|business|trust|estate|employer|institution|bank|subsidiary|member|borrower|lender)|doing business|operating name"),
    ("last", r"(?:last|family) name|surname"), ("first", r"first name|given name"), ("person", r"\bname\b|names\b|care of|c/o|attention|signatory|contact person|officer$"),
]]

def labels(page):
    tp = page.get_textpage(); H = page.get_height(); out = []
    for i in range(tp.count_rects()):
        r = tp.get_rect(i); t = " ".join(tp.get_text_bounded(*r).split())
        if t: out.append((*r, t))
    # Join pieces of one caption: same line, small gap.
    out.sort(key=lambda r: (round(-r[1] / 2), r[0])); joined = []
    for r in out:
        p = joined[-1] if joined else None
        if p and abs(p[1] - r[1]) < 2.5 and -2 < r[0] - p[2] < 5: joined[-1] = (p[0], min(p[1], r[1]), r[2], max(p[3], r[3]), p[4] + " " + r[4])
        else: joined.append(r)
    return joined

def kind(label):
    label = label.replace("\u2019", "'")
    for k, p in KINDS:
        if p.search(label): return k
    return None

def label_of(rect, segs, tip):
    x0, y0, x1, y1 = rect
    if tip and kind(re.sub(r"^.*?[Ll]ine \w+\. |^Slip \d\. ", "", tip)) is not None: return tip
    above = [s for s in segs if s[1] > y1 - 4 and s[1] - y1 < 13 and s[0] < x1 - 2 and s[2] > x0 and s[0] > x0 - 30]
    left = [s for s in segs if abs((s[1] + s[3]) / 2 - (y0 + y1) / 2) < 6 and s[2] <= x0 + 4 and x0 - s[2] < 60]
    inside = [s for s in segs if s[0] >= x0 - 3 and s[2] <= x1 + 3 and s[1] > y0 + 4 and s[3] < y1 + 2]
    for group in (inside, sorted(left, key=lambda s: x0 - s[2])[:1], sorted(above, key=lambda s: (round(s[1] - y1), abs(s[0] - x0)))[:2]):
        for s in group:
            if kind(s[4]) is not None: return s[4]
    return ""

def blanks(segs):
    """Boxes on a print-only form: the clear space under, or right of, a label."""
    clear = lambda b: all(s[2] <= b[0] or s[0] >= b[2] or s[3] <= b[1] + 1 or s[1] >= b[3] - 1 for s in segs)
    out = []
    for s in segs:
        if len(s[4]) > 90 or not kind(s[4]): continue
        for x, y in ((s[0], s[1] - 15), (s[2] + 8, (s[1] + s[3]) / 2 - 6)):
            w = next((w for w in (240, 190, 140, 110, 80) if clear((x, y, x + w, y + 12))), 0)
            if w and not any(x < b[2] and b[0] < x + w and abs(y - b[1]) < 12 for b, _ in out): out.append(([x, y, x + w, y + 12], s[4])); break
    return out

class People:
    def __init__(self, seed, ca):
        self.r = random.Random(seed); self.ca = ca; self.n = 0; self.pool = {}; self.last = None
    def pick(self, key, items):
        if not self.pool.get(key): self.pool[key] = self.r.sample(items, len(items))
        return self.pool[key].pop()
    def digits(self, n): return str(self.r.randint(1, 8)) + "".join(str(self.r.randint(0, 9)) for _ in range(n - 1))
    def sin(self):
        while True:
            d = self.digits(9)
            s = sum(int(c) if i % 2 == 0 else sum(divmod(int(c) * 2, 10)) for i, c in enumerate(d))
            if s % 10 == 0: return d
    def name(self): return f"{self.pick('f', FIRST)} {self.pick('l', LAST)}"
    def company(self): return f"{self.pick('a', COA)} {self.pick('b', COB)} {self.r.choice(['Ltd.', 'Inc.'] if self.ca else ['LLC', 'Inc', 'LP'])}"
    def street(self): return f"{self.r.randint(11, 9899)} {self.pick('s', ST)} {self.r.choice(['Street', 'Avenue', 'Road', 'Drive', 'Lane'])}"
    def city(self): return self.pick("c", CITYCA if self.ca else CITY)
    def zip(self):
        if not self.ca: return self.digits(5)
        L = lambda: self.r.choice("ABCEGHJKLMNPRSTVXY"); return f"{L()}{self.r.randint(0,9)}{L()}{self.r.randint(0,9)}{L()}{self.r.randint(0,9)}"
    def make(self, k, room, fit):
        """-> (text typed, pieces that must be hidden)"""
        s = self.r
        if k == "tin": k = ("bn" if self.ca else s.choice(["ein", "ssn"])) if fit != 11 else ("sin" if self.ca else "ssn")
        if k == "ein":
            d = self.digits(9); return (d if fit == 9 else f"{d[:2]}-{d[2:]}",) * 2
        if k == "ssn":
            d = self.digits(9); return (d if fit in (9, 10) else f"{d[:3]}-{d[3:5]}-{d[5:]}",) * 2
        if k == "sin": return (self.sin(),) * 2
        if k == "bn":
            d = self.sin(); return (d if fit and fit < 15 else d + s.choice(["RC", "RP", "RT"]) + "0001", d)
        if k == "ptin": v = "P0" + self.digits(7)
        elif k == "phone": v = f"{s.randint(212, 989)}-555-01{s.randint(10, 99)}"; v = v.replace("-", "") if fit == 10 else v
        elif k == "email": v = f"{self.pick('f', FIRST).lower()}{s.randint(10, 99)}@example.com"
        elif k == "routing": v = self.digits(9)
        elif k == "account": v = self.digits(11)
        elif k == "person": v = self.name()
        elif k == "last": v = self.pick("l", LAST)
        elif k == "first": v = self.pick("f", FIRST)
        elif k == "company": v = self.company(); return v, v.rsplit(" ", 1)[0]
        elif k == "street": v = self.street()
        elif k == "city": v = self.city()
        elif k == "zip": v = self.zip()
        elif k == "citystzip": c, z = self.city(), self.zip(); return f"{c}, {'ON' if self.ca else 'OH'} {z}", [c, z]
        elif k == "nameaddr":
            n, a, c, z = self.name(), self.street(), self.city(), self.zip()
            return ("\n" if room > 24 else ", ").join([n, a, f"{c}, {'ON' if self.ca else 'OH'} {z}"]), [n, a, z]
        return v, v

def overlay(w, p, ops):
    from pypdf.generic import ArrayObject, DictionaryObject, StreamObject
    res = p["/Resources"].get_object(); fonts = res.setdefault(N("/Font"), DictionaryObject()).get_object()
    fonts[N("/AutoF")] = DictionaryObject({N("/Type"): N("/Font"), N("/Subtype"): N("/Type1"), N("/BaseFont"): N("/Helvetica"), N("/Encoding"): N("/WinAnsiEncoding")})
    old = p["/Contents"].get_object(); old = list(old) if isinstance(old, ArrayObject) else [p.raw_get("/Contents")]
    q, e = StreamObject(), StreamObject(); q.set_data(b"q\n"); e.set_data(("\nQ\n" + "\n".join(ops)).encode("cp1252"))
    p[N("/Contents")] = ArrayObject([w._add_object(q), *old, w._add_object(e)])

def one(job):
    src, out, seed = job; ca = "/ca/" in str(src)
    r = pypdf.PdfReader(src)
    if r.is_encrypted: r.decrypt("")
    w = pypdf.PdfWriter(); w.append(r); af = w._root_object.get("/AcroForm")
    if af and "/XFA" in af.get_object(): del af.get_object()["/XFA"]
    fillable = any(True for p in w.pages for _ in texts(p))
    if not fillable:  # stand sideways pages up before writing on them
        for p in w.pages: p.transfer_rotation_to_content()
        buf = io.BytesIO(); w.write(buf)
    pdf = pypdfium2.PdfDocument(str(src) if fillable else buf.getvalue()); who = People(f"{seed}{src.stem}", ca); hide, keep, lab, used = [], [], {}, []
    for pi, p in enumerate(w.pages):
        if len(used) >= 10: break
        segs = None; column = {}; amounts = 0; filled = 0; kept = len(keep)
        ox, oy = float(p.mediabox[0]), float(p.mediabox[1])
        locked = all(int(a.get("/Ff", par.get("/Ff")) or 0) & 1 for _, _, a, par in texts(p))  # W-3, 1096
        todo = [(n, i, a, par, [float(v) for v in a["/Rect"]]) for n, i, a, par in texts(p)]
        for n, i, a, par, R in sorted(todo, key=lambda t: (-t[4][3], t[4][0])):
            get = lambda k: a.get(k, par.get(k))
            if int(get("/Ff") or 0) & 1 and not locked: continue  # read-only
            if segs is None: segs = labels(pdf[pi])
            tip = str(get("/TU") or ""); W = R[2] - R[0]; mx = int(get("/MaxLen") or 0)
            box = [R[0] - ox, R[1] - oy, R[2] - ox, R[3] - oy]; l = label_of(box, segs, tip)
            col = (round(R[0] / 4), round(R[2] / 4)); k = kind(l) if l else None
            if l: column[col] = (l, k)
            elif col in column: l, k = column[col]; k = k if W > 45 else None  # further rows of a table
            need = {"person": 75, "company": 110, "nameaddr": 190, "street": 90, "citystzip": 130, "email": 110}.get(k, 42)
            if k and W >= need and not (0 < mx < 9 and k not in ("zip",)) and sum(v[1] == k and v[2] == l for v in lab.values()) < 3 and len(hide) < 90:
                text, h = who.make(k, R[3] - R[1], mx)
                if mx and len(text) > mx: continue
                size = min(9, W / max(len(t) for t in text.split("\n")) / .52)
                if size < 5: continue
                draw(w, a, par, text, size); filled += 1
                for v in h if isinstance(h, list) else [h]: hide.append(v); lab[v] = (pi + 1, k, l[:90])
            elif (k in ("", None)) and 50 < W < 110 and not mx and amounts < 3 and (not l or re.search(r"amount|total", l, re.I)) and R[0] > 300:
                v = f"{who.r.randint(1, 989)},{who.r.randint(100, 999)}"; draw(w, a, par, v); keep.append(v); amounts += 1
        if not todo and not fillable:
            segs = labels(pdf[pi]); ops = []
            for box, l in blanks(segs):
                k = kind(l); W = box[2] - box[0]
                if W < {"person": 75, "company": 110, "nameaddr": 190, "street": 90, "citystzip": 130, "email": 110}.get(k, 60) or len(hide) >= 90: continue
                text, h = who.make(k, 12, 0); size = min(9, W / len(text) / .5)
                ops.append(f"BT /AutoF {size:.1f} Tf 0 g 1 0 0 1 {box[0] + ox + 1:.1f} {box[1] + oy + 2:.1f} Tm ({text}) Tj ET"); filled += 1
                for v in h if isinstance(h, list) else [h]: hide.append(v); lab[v] = (pi + 1, k, l[:90])
            if ops: overlay(w, p, ops)
        if filled: used.append(pi)
        else: del keep[kept:]
    if not hide: return src.stem, 0
    for i in reversed(range(len(w.pages))):
        if i not in used: w.remove_page(i)
    w.write(out / f"{src.stem}.pdf")
    (out / f"{src.stem}.truth.json").write_text(json.dumps({"hide": hide, "keep": keep}))
    (out / f"{src.stem}.labels.json").write_text(json.dumps({v: [used.index(l[0] - 1) + 1, *l[1:]] for v, l in lab.items()}, ensure_ascii=False, indent=0))
    return src.stem, len(hide)

if __name__ == "__main__":
    src, out = map(pathlib.Path, sys.argv[1:3]); out.mkdir(parents=True, exist_ok=True); seed = sys.argv[3] if len(sys.argv) > 3 else ""
    with multiprocessing.Pool(8) as pool:
        res = pool.map(one, [(f.resolve(), out, seed) for f in sorted(src.glob("*.pdf"))], chunksize=2)
    print(len(res), "forms,", sum(n for _, n in res), "values; nothing to fill in:", *[s for s, n in res if not n])
