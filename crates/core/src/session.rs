//! Everything one redaction job knows: documents, findings, the reviewer's
//! decisions, and the gate that refuses to write a file that still leaks.

use crate::export::{self, Mark, Style};
use crate::model::Model;
use crate::page::{Flag, Page, PROBE_SCALE};
use crate::pdfium::{self, Rect};
use crate::resolve::{self, Labels, Outcome};
use crate::rules::{self, Category, Source, Span};
use crate::vault::Record;
use crate::{captions, classify, forms};
use anyhow::{bail, Context, Result};
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub file: String,
    pub page: usize,
    pub pages: usize,
}

pub struct Doc {
    pub id: u32,
    pub name: String,
    pub pages: Vec<Page>,
    pdf: Vec<u8>,
    raw: Vec<Vec<Span>>,
    boxes: Vec<(u32, usize, Rect)>,
    reviewed: BTreeSet<usize>,
}

pub struct Session {
    pub docs: Vec<Doc>,
    custom: Vec<(String, Category)>,
    /// Categories that are not redacted at all.
    off: HashSet<Category>,
    off_labels: HashSet<String>,
    off_spans: HashSet<String>,
    labels: Labels,
    outcome: Outcome,
    next: u32,
}

#[derive(Serialize)]
pub struct MarkView {
    pub id: String,
    pub rects: Vec<Rect>,
    pub label: String,
    pub category: Category,
    pub source: Source,
    pub text: String,
    pub on: bool,
}
#[derive(Serialize)]
pub struct BoxView {
    pub id: u32,
    pub rect: Rect,
}
#[derive(Serialize)]
pub struct PageView {
    pub width: f32,
    pub height: f32,
    pub flags: Vec<Flag>,
    pub form: Option<classify::Classified>,
    pub reviewed: bool,
    pub marks: Vec<MarkView>,
    pub boxes: Vec<BoxView>,
}
#[derive(Serialize)]
pub struct DocView {
    pub id: u32,
    pub name: String,
    pub pages: Vec<PageView>,
}
#[derive(Serialize)]
pub struct EntityView {
    pub label: String,
    pub category: Category,
    pub value: String,
    pub count: usize,
    pub on: bool,
}
#[derive(Serialize)]
pub struct View {
    pub docs: Vec<DocView>,
    pub entities: Vec<EntityView>,
    pub off: Vec<Category>,
    pub custom: Vec<String>,
}

#[derive(Serialize)]
pub struct Exported {
    pub files: Vec<PathBuf>,
    pub record: Option<String>,
}

fn span_id(doc: u32, page: usize, s: &Span) -> String {
    format!("{doc}:{page}:{}:{}", s.start, s.end)
}

impl Default for Session {
    fn default() -> Self {
        Session {
            docs: vec![],
            custom: vec![],
            // Period and transaction dates are what tax work runs on; birth
            // dates have their own category and stay on.
            off: HashSet::from([Category::Date]),
            off_labels: HashSet::new(),
            off_spans: HashSet::new(),
            labels: Labels::default(),
            outcome: Outcome { entities: vec![], found: vec![] },
            next: 1,
        }
    }
}

impl Session {
    /// Read and analyse one PDF. Kept separate from `insert` so the caller
    /// need not hold the session while the model runs.
    pub fn read(name: &str, bytes: &[u8], password: Option<&str>, mut model: Option<&mut Model>, progress: &dyn Fn(Progress)) -> Result<Doc> {
        let flat = pdfium::flatten(bytes, password)?;
        let raw_pages = pdfium::read_pages(&flat.pdf)?;
        if raw_pages.is_empty() {
            bail!("this PDF has no pages");
        }
        let total = raw_pages.len();
        let (mut pages, mut raw) = (vec![], vec![]);
        let mut tax = false;
        for (i, r) in raw_pages.iter().enumerate() {
            progress(Progress { file: name.into(), page: i + 1, pages: total });
            let probe = pdfium::render(&flat.pdf, i, PROBE_SCALE.min(6000.0 / r.width.max(r.height)))?;
            let mut page = Page::build(r, &probe, flat.field_values.get(i).map_or(&[][..], |v| v));
            let mut spans = rules::find(&page);
            let (typed, seen) = forms::find(&page);
            spans.extend(typed);
            // Later pages of a return don't always name the form.
            tax |= forms::is_tax_form(&page);
            if tax {
                let found = captions::find(&page);
                // A box rule that ran across two neighbouring answers says
                // less than the answers themselves.
                spans.retain(|s| {
                    let covered = |w: &crate::page::Word| found.iter().any(|f| f.start <= w.start && w.end <= f.end);
                    let inside = || page.words.iter().filter(|w| w.start < s.end && s.start < w.end);
                    !(s.src == Source::Form && s.full.is_none() && matches!(s.cat, Category::Address | Category::Company) && inside().count() > 0 && inside().all(covered))
                });
                spans.extend(found);
            }
            page.form = classify::classify(&page).map(|f| classify::check(f, &seen));
            if page.form.as_ref().is_some_and(|f| f.incomplete()) {
                page.flags.push(Flag::BoxCheck);
            }
            if let Some(m) = model.as_deref_mut() {
                spans.extend(m.find(&page)?);
            }
            let wordy = |s: &Span| matches!(s.cat, Category::Person | Category::Company | Category::Address);
            spans.retain(|s| !(tax && wordy(s) && (forms::is_wording(&page, s) || s.src != Source::Model && forms::is_figure(&page, s))));
            pages.push(page);
            raw.push(spans);
        }
        Ok(Doc { id: 0, name: name.into(), pages, pdf: flat.pdf, raw, boxes: vec![], reviewed: BTreeSet::new() })
    }

    pub fn insert(&mut self, mut doc: Doc) -> u32 {
        doc.id = self.bump();
        let id = doc.id;
        self.docs.push(doc);
        self.refresh();
        id
    }

    pub fn remove(&mut self, doc: u32) {
        self.docs.retain(|d| d.id != doc);
        self.refresh();
    }

    fn bump(&mut self) -> u32 {
        self.next += 1;
        self.next
    }

    fn doc(&mut self, id: u32, page: usize) -> Result<&mut Doc> {
        self.docs.iter_mut().find(|d| d.id == id && page < d.pages.len()).context("no such page")
    }

    fn refresh(&mut self) {
        let docs: Vec<_> = self.docs.iter().map(|d| (d.pages.as_slice(), d.raw.as_slice())).collect();
        let off = self.off.clone();
        self.outcome = resolve::resolve(&docs, &self.custom, &|c| off.contains(&c), &mut self.labels);
    }

    pub fn set_category(&mut self, c: Category, on: bool) {
        if on { self.off.remove(&c); } else { self.off.insert(c); }
        self.refresh();
    }

    pub fn set_label(&mut self, label: &str, on: bool) {
        if on { self.off_labels.remove(label); } else { self.off_labels.insert(label.into()); }
    }

    pub fn set_mark(&mut self, id: &str, on: bool) {
        if on { self.off_spans.remove(id); } else { self.off_spans.insert(id.into()); }
    }

    /// Hide a word or phrase everywhere, in every document.
    pub fn add_term(&mut self, text: &str, cat: Category) -> Result<()> {
        let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if t.chars().filter(|c| c.is_alphanumeric()).count() < 2 {
            bail!("enter at least two letters or digits");
        }
        if !self.custom.iter().any(|(c, _)| c.eq_ignore_ascii_case(&t)) {
            self.custom.push((t, cat));
            self.refresh();
        }
        Ok(())
    }

    pub fn remove_term(&mut self, text: &str) {
        self.custom.retain(|(c, _)| c != text);
        self.refresh();
    }

    /// A box drawn by hand. Text under it is treated as a value and hidden
    /// everywhere if `spread`; otherwise only this spot is covered.
    pub fn add_box(&mut self, doc: u32, page: usize, rect: Rect, cat: Category, spread: bool) -> Result<()> {
        let id = self.bump();
        let d = self.doc(doc, page)?;
        if rect.width() < 2.0 || rect.height() < 2.0 {
            return Ok(());
        }
        let ranges = d.pages[page].chars_in(&rect);
        if spread && !ranges.is_empty() {
            let words: Vec<String> = ranges.iter().map(|(s, e)| d.pages[page].slice(*s, *e)).collect();
            d.raw[page].extend(ranges.iter().map(|(s, e)| Span::new(*s, *e, cat, Source::User)));
            for w in words {
                // Too short to chase elsewhere is still hidden here.
                let _ = self.add_term(&w, cat);
            }
            self.refresh();
        } else {
            d.boxes.push((id, page, rect));
        }
        Ok(())
    }

    pub fn remove_box(&mut self, id: u32) {
        self.docs.iter_mut().for_each(|d| d.boxes.retain(|b| b.0 != id));
    }

    pub fn set_reviewed(&mut self, doc: u32, page: usize, on: bool) -> Result<()> {
        let d = self.doc(doc, page)?;
        if on { d.reviewed.insert(page); } else { d.reviewed.remove(&page); }
        Ok(())
    }

    pub fn render(&mut self, doc: u32, page: usize, scale: f32) -> Result<Vec<u8>> {
        let d = self.doc(doc, page)?;
        export::png(&pdfium::render(&d.pdf, page, scale.clamp(0.1, 4.0))?)
    }

    fn is_on(&self, doc: u32, page: usize, s: &Span, label: &str) -> bool {
        !self.off_labels.contains(label) && !self.off_spans.contains(&span_id(doc, page, s))
    }

    pub fn view(&self) -> View {
        let mut counts: BTreeMap<usize, usize> = BTreeMap::new();
        let mut docs: Vec<DocView> = self
            .docs
            .iter()
            .map(|d| DocView {
                id: d.id,
                name: d.name.clone(),
                pages: d
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| PageView {
                        width: p.width,
                        height: p.height,
                        flags: p.flags.clone(),
                        form: p.form.clone(),
                        reviewed: d.reviewed.contains(&i),
                        marks: vec![],
                        boxes: d.boxes.iter().filter(|b| b.1 == i).map(|b| BoxView { id: b.0, rect: b.2 }).collect(),
                    })
                    .collect(),
            })
            .collect();
        for f in &self.outcome.found {
            let (d, i) = f.page;
            let (doc, e) = (&self.docs[d], &self.outcome.entities[f.entity]);
            *counts.entry(f.entity).or_default() += 1;
            docs[d].pages[i].marks.push(MarkView {
                id: span_id(doc.id, i, &f.span),
                rects: doc.pages[i].boxes(f.span.start, f.span.end),
                label: e.label.clone(),
                category: e.category,
                source: f.span.src,
                text: doc.pages[i].slice(f.span.start, f.span.end).replace('\n', " "),
                on: self.is_on(doc.id, i, &f.span, &e.label),
            });
        }
        let mut off: Vec<Category> = self.off.iter().copied().collect();
        off.sort();
        View {
            docs,
            entities: self
                .outcome
                .entities
                .iter()
                .enumerate()
                .filter_map(|(i, e)| {
                    let count = *counts.get(&i)?;
                    Some(EntityView { label: e.label.clone(), category: e.category, value: e.value.clone(), count, on: !self.off_labels.contains(&e.label) })
                })
                .collect(),
            off,
            custom: self.custom.iter().map(|c| c.0.clone()).collect(),
        }
    }

    /// Pages a person must look at before anything can be exported.
    pub fn blockers(&self) -> Vec<(u32, usize)> {
        self.docs
            .iter()
            .flat_map(|d| d.pages.iter().enumerate().filter(|(i, p)| !p.flags.is_empty() && !d.reviewed.contains(i)).map(|(i, _)| (d.id, i)))
            .collect()
    }

    fn marks(&self, d: usize) -> Vec<Vec<Mark>> {
        let doc = &self.docs[d];
        let mut out: Vec<Vec<Mark>> = doc.pages.iter().map(|_| vec![]).collect();
        for f in self.outcome.found.iter().filter(|f| f.page.0 == d) {
            let label = &self.outcome.entities[f.entity].label;
            if self.is_on(doc.id, f.page.1, &f.span, label) {
                out[f.page.1].push(Mark {
                    chars: Some((f.span.start, f.span.end)),
                    rects: doc.pages[f.page.1].boxes(f.span.start, f.span.end),
                    label: label.clone(),
                });
            }
        }
        for (_, i, r) in &doc.boxes {
            out[*i].push(Mark { chars: None, rects: vec![*r], label: "REDACTED".into() });
        }
        out
    }

    /// Read the finished file back and look for anything that should be gone.
    fn leaks(&self, d: usize, pdf: &[u8], text: &str) -> Result<Vec<String>> {
        let doc = &self.docs[d];
        let mut read_back = String::new();
        for p in pdfium::read_pages(pdf)? {
            read_back.extend(p.chars.iter().map(|c| if c.c.is_control() { ' ' } else { c.c }));
            read_back.push(' ');
        }
        // What was hidden, and how often each string was deliberately left in.
        let squeeze = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        let (mut gone, mut kept): (BTreeMap<String, String>, Vec<String>) = (BTreeMap::new(), vec![]);
        for f in self.outcome.found.iter().filter(|f| f.page.0 == d) {
            let label = &self.outcome.entities[f.entity].label;
            let t = squeeze(&doc.pages[f.page.1].slice(f.span.start, f.span.end));
            if self.is_on(doc.id, f.page.1, &f.span, label) {
                gone.insert(t, label.clone());
            } else {
                kept.push(t);
            }
        }
        let mut out = BTreeSet::new();
        let guarded: HashSet<String> = doc.pages.iter().flat_map(|p| rules::protected(p).into_iter().map(|(s, e)| p.slice(s, e)).collect::<Vec<_>>()).collect();
        for (t, label) in gone {
            let digits: String = t.chars().filter(char::is_ascii_digit).collect();
            let numeric = digits.len() >= 7 && !t.chars().any(char::is_alphabetic);
            // Short fragments ("J", "4821", "Smith" as a first-name box)
            // legitimately recur as other words; the long forms are checked.
            if !numeric && (t.chars().count() < 6 || guarded.contains(&t)) {
                continue;
            }
            let pat = if numeric {
                digits.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(r"[-. ()/]{0,3}")
            } else {
                t.split(' ').map(regex::escape).collect::<Vec<_>>().join(r"\s+")
            };
            let re = Regex::new(&format!(r"(?i)(?:^|[^\w]){pat}(?:[^\w]|$)"))?;
            let allowed = kept.iter().filter(|k| re.is_match(k)).count();
            if re.find_iter(&read_back).count() > allowed || re.find_iter(text).count() > allowed {
                out.insert(label);
            }
        }
        Ok(out.into_iter().collect())
    }

    pub fn export(&self, dir: &Path, style: Style, now: u64) -> Result<(Exported, Option<Record>)> {
        if self.docs.is_empty() {
            bail!("there is nothing to export");
        }
        if let Some((d, p)) = self.blockers().first() {
            let name = self.docs.iter().find(|x| x.id == *d).map_or("", |x| &x.name);
            bail!("{name}, page {} needs to be checked by hand first", p + 1);
        }
        // Build and verify everything before the first byte reaches the disk.
        let mut built = vec![];
        for d in 0..self.docs.len() {
            let doc = &self.docs[d];
            let out = export::build(&doc.pdf, &doc.pages, &self.marks(d), style)?;
            let leaks = self.leaks(d, &out.pdf, &out.text)?;
            if !leaks.is_empty() {
                bail!("{}: nothing was saved, because {} could still be read in the result. Cover the remaining spots and try again.", doc.name, leaks.join(", "));
            }
            built.push(out);
        }
        std::fs::create_dir_all(dir)?;
        let stamp = {
            // Original names often contain the client's, so use neutral ones.
            let mut n = 1;
            while (0..built.len()).any(|i| ["pdf", "txt"].iter().any(|x| dir.join(format!("redacted-{:03}.{x}", n + i)).exists())) {
                n += 1;
            }
            n
        };
        let (mut files, mut names) = (vec![], BTreeMap::new());
        for (i, out) in built.iter().enumerate() {
            let stem = format!("redacted-{:03}", stamp + i);
            for (ext, data) in [("pdf", out.pdf.as_slice()), ("txt", out.text.as_bytes())] {
                let path = dir.join(format!("{stem}.{ext}"));
                std::fs::write(&path, data).with_context(|| format!("could not write {}", path.display()))?;
                files.push(path);
            }
            names.insert(format!("{stem}.pdf"), self.docs[i].name.clone());
        }
        let record = if style == Style::Labels {
            let mut values = BTreeMap::new();
            for f in &self.outcome.found {
                let e = &self.outcome.entities[f.entity];
                values.insert(e.label.clone(), e.value.clone());
            }
            let suffix: [u8; 4] = crate::vault::random()?;
            let suffix: String = suffix.iter().map(|b| format!("{b:02x}")).collect();
            let name = match self.docs.as_slice() {
                [one] => one.name.clone(),
                [first, rest @ ..] => format!("{} and {} more", first.name, rest.len()),
                [] => String::new(),
            };
            Some(Record { id: format!("{now}-{suffix}"), name, created: now, values, files: names })
        } else {
            None
        };
        Ok((Exported { files, record: record.as_ref().map(|r| r.id.clone()) }, record))
    }
}
