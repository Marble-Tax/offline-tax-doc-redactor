"""Lists the words official forms print, for crates/core/src/form_words.txt.

usage: form_words.py <dir of blank PDFs>... > crates/core/src/form_words.txt     Needs: pip install pypdfium2
A word counts once it is printed on at least four different forms.
"""
import collections, pathlib, re, sys
import pypdfium2

seen = collections.defaultdict(set)
for d in sys.argv[1:]:
    for f in pathlib.Path(d).glob("*.pdf"):
        form = f.stem.rsplit("-", 1)[0]  # years of one form count once
        for page in pypdfium2.PdfDocument(str(f)):
            for w in re.findall(r"[^\W\d_]+(?:'s)?", page.get_textpage().get_text_range().replace("\u2019", "'")):
                if len(w) > 1: seen[w.lower()].add(form)
print("\n".join(sorted(w for w, s in seen.items() if len(s) >= 4)))
