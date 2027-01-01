"""Fill a blank fillable PDF by drawing each value into its box."""
import pypdf
from pypdf.generic import *
N=NameObject
def texts(page):
    seen={}
    for a in page.get("/Annots") or []:
        a=a.get_object(); par=a.get("/Parent"); par=par.get_object() if par else {}
        if a.get("/Subtype")!="/Widget" or (a.get("/FT") or par.get("/FT"))!="/Tx": continue
        n=str(a.get("/T") or par.get("/T")).split("[")[0]; i=seen.get(n,0); seen[n]=i+1
        yield n,i,a,par
def draw(w,a,par,v,size=9):
    x0,y0,x1,y1=[float(k) for k in a["/Rect"]]; W,H=x1-x0,y1-y0
    get=lambda k: a.get(k,par.get(k))
    ff=int(get("/Ff") or 0); mx=int(get("/MaxLen") or 0)
    esc=lambda s:s.replace("\\","\\\\").replace("(","\\(").replace(")","\\)")
    size=min(size,H*.8); out=[]
    if ff&(1<<24) and mx:
        for i,c in enumerate(v): out.append(f"1 0 0 1 {W/mx*(i+.5)-size*.28:.2f} {(H-size)/2+size*.2:.2f} Tm ({esc(c)}) Tj")
    else:
        L=v.split("\n"); lead=size*1.2
        for i,l in enumerate(L):
            y=(H-size)/2+size*.2 if len(L)==1 and not ff&4096 else H-size-1-i*lead
            out.append(f"1 0 0 1 2 {y:.2f} Tm ({esc(l)}) Tj")
    s=StreamObject(); s.set_data((f"/Tx BMC q BT /Helv {size:.1f} Tf 0 0 .5 rg "+" ".join(out)+" ET Q EMC").encode("cp1252"))
    font=DictionaryObject({N("/Type"):N("/Font"),N("/Subtype"):N("/Type1"),N("/BaseFont"):N("/Helvetica"),N("/Encoding"):N("/WinAnsiEncoding")})
    s.update({N("/Type"):N("/XObject"),N("/Subtype"):N("/Form"),N("/BBox"):ArrayObject([FloatObject(k) for k in (0,0,W,H)]),
      N("/Resources"):DictionaryObject({N("/Font"):DictionaryObject({N("/Helv"):font})})})
    a[N("/AP")]=DictionaryObject({N("/N"):w._add_object(s)}); a[N("/V")]=TextStringObject(v)
    if "/MK" in a: del a["/MK"]
def fill(src,dst,values,pages=None,size=9):
    """values: {(page, field) or (page, field, occurrence): text}"""
    r=pypdf.PdfReader(src)
    if r.is_encrypted: r.decrypt("")
    w=pypdf.PdfWriter(); w.append(r); af=w._root_object.get("/AcroForm")
    if af and "/XFA" in af.get_object(): del af.get_object()["/XFA"]
    todo={(k+(0,))[:3]:v for k,v in values.items()}
    for pi,p in enumerate(w.pages):
        for n,i,a,par in texts(p):
            v=todo.pop((pi,n,i),None)
            if v is not None: draw(w,a,par,v,size)
    assert not todo, f"{src}: no such field {list(todo)}"
    if pages is not None:
        for i in reversed(range(len(w.pages))):
            if i not in pages: w.remove_page(i)
    w.write(dst)
