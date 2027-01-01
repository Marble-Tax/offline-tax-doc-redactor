//! Turns PDFium's character soup into reading-order text in which every
//! character still knows where it sits on the page.

use crate::pdfium::{Bitmap, RawPage, Rect};
use serde::Serialize;

#[derive(Clone, Debug)]
pub struct Word {
    /// Character range in `Page::chars`.
    pub start: usize,
    pub end: usize,
    pub rect: Rect,
    pub size: f32,
    pub line: usize,
    pub rotated: bool,
    /// Filled in by someone, as opposed to printed on the form.
    pub typed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Flag {
    /// Mostly an image: text on it cannot be trusted to be complete.
    Scan,
    /// Ink on the page but (almost) no text, e.g. text drawn as outlines.
    NoText,
    /// The font hides which characters are shown, so detection can't read it.
    Garbled,
    /// A filled form value did not show up in the page text.
    MissingField,
    /// A recognised form has a box that should hold personal data but doesn't
    /// seem to, or holds something we could not read.
    BoxCheck,
}

pub struct Page {
    pub width: f32,
    pub height: f32,
    pub chars: Vec<char>,
    /// None for the separators we inserted.
    pub rects: Vec<Option<Rect>>,
    pub words: Vec<Word>,
    /// Character ranges, one per visual line.
    pub lines: Vec<(usize, usize)>,
    /// `chars` with look-alike punctuation unified, for matching.
    pub hay: String,
    /// Byte offset in `hay` to character index.
    byte_to_char: Vec<u32>,
    pub flags: Vec<Flag>,
    pub form: Option<crate::classify::Classified>,
    /// Fillable fields that held a value.
    pub fields: Vec<Rect>,
    /// Font of each word.
    fonts: Vec<usize>,
}

fn canonical(c: char) -> char {
    match c {
        '\u{2010}'..='\u{2015}' | '\u{2212}' | '\u{FE63}' | '\u{FF0D}' => '-',
        '\u{2018}' | '\u{2019}' | '\u{02BC}' | '`' => '\'',
        '\u{201C}' | '\u{201D}' => '"',
        _ => c,
    }
}

fn ligature(c: char) -> Option<&'static str> {
    Some(match c {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        '\u{FB05}' | '\u{FB06}' => "st",
        _ => return None,
    })
}

fn zero_width(c: char) -> bool {
    matches!(c, '\u{00AD}' | '\u{200B}'..='\u{200F}' | '\u{2060}' | '\u{FEFF}')
}

/// Nothing visible inside the box: white-on-white, covered, or never painted.
fn blank(b: &Bitmap, scale: f32, r: &Rect) -> bool {
    let clamp = |v: f32, hi: usize| (v.max(0.0) as usize).min(hi);
    let (x0, x1) = (clamp((r.x0 * scale).floor(), b.width), clamp((r.x1 * scale).ceil(), b.width));
    let (y0, y1) = (clamp((r.y0 * scale).floor(), b.height), clamp((r.y1 * scale).ceil(), b.height));
    if x0 >= x1 || y0 >= y1 {
        return true;
    }
    let (mut lo, mut hi) = ([255u8; 3], [0u8; 3]);
    for y in y0..y1 {
        for px in b.rgb[(y * b.width + x0) * 3..(y * b.width + x1) * 3].chunks_exact(3) {
            for k in 0..3 {
                lo[k] = lo[k].min(px[k]);
                hi[k] = hi[k].max(px[k]);
            }
        }
    }
    (0..3).all(|k| hi[k] - lo[k] < 12)
}

struct Proto {
    chars: Vec<(char, Rect)>,
    rect: Rect,
    size: f32,
    rotated: bool,
    font: usize,
}

pub const PROBE_SCALE: f32 = 1.5;

impl Page {
    /// `probe` is the page rendered at `PROBE_SCALE`.
    pub fn build(raw: &RawPage, probe: &Bitmap, field_values: &[(Rect, String)]) -> Page {
        let mut flags = vec![];
        if raw.image_cover > 0.5 {
            flags.push(Flag::Scan);
        }

        let mut protos: Vec<Proto> = vec![];
        let mut open = false;
        let (mut solid, mut bad) = (0usize, 0usize);
        for rc in &raw.chars {
            let c = if rc.c == '\u{2}' { '-' } else { rc.c };
            if zero_width(c) {
                continue;
            }
            if rc.generated || c.is_whitespace() || c.is_control() {
                open = false;
                continue;
            }
            solid += 1;
            if rc.map_error || c == '\u{FFFD}' || ('\u{E000}'..='\u{F8FF}').contains(&c) {
                bad += 1;
            }
            let joins = open
                && protos.last().is_some_and(|p| {
                    let prev = p.chars.last().unwrap().1;
                    let near = prev.height().max(4.0);
                    p.rotated == rc.rotated
                        && if rc.rotated {
                            (prev.cx() - rc.rect.cx()).abs() < 1.5 * near && (prev.cy() - rc.rect.cy()).abs() < 1.5 * near
                        } else {
                            let gap = rc.rect.x0 - prev.x1;
                            (prev.cy() - rc.rect.cy()).abs() < 0.5 * near && gap < 0.3 * near && gap > -0.8 * near
                        }
                });
            if !joins {
                protos.push(Proto { chars: vec![], rect: rc.rect, size: 0.0, rotated: rc.rotated, font: rc.font });
                open = true;
            }
            let p = protos.last_mut().unwrap();
            p.rect = p.rect.union(rc.rect);
            // The font's nominal size ignores scaling, so go by what is drawn.
            p.size = p.size.max(rc.rect.height() * 0.8).max(1.0);
            match ligature(c) {
                Some(s) => p.chars.extend(s.chars().map(|k| (k, rc.rect))),
                None => p.chars.push((c, rc.rect)),
            }
        }
        // Text nobody can see must not slip into the output's text layer. OCR
        // layers on scans are legitimately invisible but have ink beneath.
        protos.retain(|p| !blank(probe, PROBE_SCALE, &p.rect));

        let text_size: f32 = protos.iter().map(|p| p.chars.len()).sum::<usize>() as f32;
        if text_size < 12.0 && !flags.contains(&Flag::Scan) {
            let full = Rect { x0: 0.0, y0: 0.0, x1: raw.width, y1: raw.height };
            if !blank(probe, PROBE_SCALE, &full) {
                flags.push(Flag::NoText);
            }
        }
        if solid > 0 && bad * 20 > solid {
            flags.push(Flag::Garbled);
        }

        let mut page = Page {
            width: raw.width,
            height: raw.height,
            chars: vec![],
            rects: vec![],
            words: vec![],
            lines: vec![],
            hay: String::new(),
            byte_to_char: vec![],
            flags,
            form: None,
            fields: field_values.iter().map(|f| f.0).collect(),
            fonts: vec![],
        };
        page.layout(protos);
        page.index();
        page.tell_typed(&raw.fonts);

        let squash = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect::<String>();
        let all = squash(&page.hay);
        if field_values.iter().any(|(_, v)| v.split_whitespace().map(squash).any(|w| !all.contains(&w))) {
            page.flags.push(Flag::MissingField);
        }
        page
    }

    /// Fillable forms say where values were typed. Printed copies don't, but
    /// their values are nearly always set in a font the form itself doesn't
    /// use, and a form's own fonts are full of form wording.
    fn tell_typed(&mut self, fonts: &[String]) {
        const WORDING: &[&str] = &[
            "the", "of", "or", "if", "see", "for", "to", "in", "is", "from", "your", "this", "enter", "name", "address", "number", "date", "total", "form", "income", "line", "amount", "tax", "check",
            "instructions", "schedule", "attach", "employer", "identification", "city", "signature", "return", "box", "du", "de", "le", "la", "des", "ou",
        ];
        if !self.fields.is_empty() {
            for w in &mut self.words {
                let (x, y) = (w.rect.cx(), w.rect.cy());
                w.typed = self.fields.iter().any(|f| f.x0 - 2.0 <= x && x <= f.x1 + 2.0 && f.y0 - 2.0 <= y && y <= f.y1 + 2.0);
            }
            return;
        }
        // (form wording, all words) per font
        let mut tally = vec![(0usize, 0usize); fonts.len()];
        let mut vocabulary = tally.clone();
        let mut total = vec![0usize; fonts.len()];
        for (w, f) in self.words.iter().zip(&self.fonts) {
            let t: String = self.chars[w.start..w.end].iter().filter(|c| c.is_alphanumeric()).flat_map(|c| c.to_lowercase()).collect();
            let (form, all) = crate::forms::form_words(&self.chars[w.start..w.end].iter().collect::<String>());
            vocabulary[*f] = (vocabulary[*f].0 + form, vocabulary[*f].1 + all);
            // Box numbers are printed in every font.
            total[*f] += !crate::rules::box_number(&t) as usize;
            tally[*f].0 += WORDING.contains(&t.as_str()) as usize;
            tally[*f].1 += t.chars().any(char::is_alphabetic) as usize;
        }
        // Without one clearly printed font there is nothing to compare with.
        let clear = |(form, all): &(usize, usize)| *all >= 20 && form * 10 >= all * 8;
        if !vocabulary.iter().any(clear) && !tally.iter().any(|(form, all)| *form >= 15 && form * 8 >= *all) {
            return;
        }
        let symbols = |f: &str| ["dingbat", "symbol", "wingding", "universal"].iter().any(|s| f.to_lowercase().contains(s));
        for (w, f) in self.words.iter_mut().zip(&self.fonts) {
            let (form, all) = tally[*f];
            // Headings set in a font of their own are form wording throughout.
            let heading = vocabulary[*f].1 > 0 && vocabulary[*f].1 * 5 >= total[*f] * 4 && vocabulary[*f].0 * 10 >= vocabulary[*f].1 * 8;
            w.typed = form * 12 <= all && !heading && !symbols(&fonts[*f]);
        }
    }

    fn layout(&mut self, protos: Vec<Proto>) {
        let (rotated, mut upright): (Vec<_>, Vec<_>) = protos.into_iter().partition(|p| p.rotated);
        upright.sort_by(|a, b| a.rect.cy().total_cmp(&b.rect.cy()));
        let mut rows: Vec<(f32, f32, Vec<Proto>)> = vec![]; // (mean cy, height, words)
        for p in upright {
            let (cy, h) = (p.rect.cy(), p.rect.height().max(1.0));
            // Rows close together in y; look back a little since sizes differ.
            let hit = rows.iter_mut().rev().take(4).find(|r| (r.0 - cy).abs() < 0.45 * r.1.min(h));
            match hit {
                Some(r) => {
                    let n = r.2.len() as f32;
                    r.0 = (r.0 * n + cy) / (n + 1.0);
                    r.1 = r.1.max(h);
                    r.2.push(p);
                }
                None => rows.push((cy, h, vec![p])),
            }
        }
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, _, mut words) in rows {
            words.sort_by(|a, b| a.rect.x0.total_cmp(&b.rect.x0));
            self.push_line(words);
        }
        // Rotated text keeps drawing order, which is its reading order.
        let mut run: Vec<Proto> = vec![];
        for p in rotated {
            if let Some(l) = run.last() {
                let d = (l.rect.cx() - p.rect.cx()).abs().min((l.rect.cy() - p.rect.cy()).abs());
                if d > l.size {
                    self.push_line(std::mem::take(&mut run));
                }
            }
            run.push(p);
        }
        if !run.is_empty() {
            self.push_line(run);
        }
    }

    fn push_line(&mut self, words: Vec<Proto>) {
        let line = self.lines.len();
        if line > 0 {
            self.sep("\n");
        }
        let begin = self.chars.len();
        let mut last: Option<(f32, f32)> = None;
        for w in words {
            if let Some((x1, size)) = last {
                let wide = !w.rotated && w.rect.x0 - x1 > 1.1 * size.max(w.size);
                self.sep(if wide { "   " } else { " " });
            }
            last = Some((w.rect.x1, w.size));
            let start = self.chars.len();
            for (c, r) in &w.chars {
                self.chars.push(*c);
                self.rects.push(Some(*r));
            }
            let end = self.chars.len();
            self.words.push(Word { start, end, rect: w.rect, size: w.size, line, rotated: w.rotated, typed: false });
            self.fonts.push(w.font);
        }
        self.lines.push((begin, self.chars.len()));
    }

    fn sep(&mut self, s: &str) {
        for c in s.chars() {
            self.chars.push(c);
            self.rects.push(None);
        }
    }

    fn index(&mut self) {
        self.hay = self.chars.iter().map(|c| canonical(*c)).collect();
        self.byte_to_char = vec![0; self.hay.len() + 1];
        let mut n = 0u32;
        for (b, c) in self.hay.char_indices() {
            for k in 0..c.len_utf8() {
                self.byte_to_char[b + k] = n;
            }
            n += 1;
        }
        self.byte_to_char[self.hay.len()] = n;
    }

    pub fn char_at(&self, byte: usize) -> usize {
        self.byte_to_char[byte.min(self.hay.len())] as usize
    }

    pub fn slice(&self, start: usize, end: usize) -> String {
        self.chars[start..end].iter().collect()
    }

    /// One box per line touched by the range.
    pub fn boxes(&self, start: usize, end: usize) -> Vec<Rect> {
        let mut out = vec![];
        let mut cur: Option<Rect> = None;
        for i in start..end {
            match self.rects[i] {
                Some(r) => {
                    cur = Some(match cur {
                        None => r,
                        Some(c) => c.union(r),
                    })
                }
                None if self.chars[i] == '\n' => out.extend(cur.take()),
                None => {}
            }
        }
        out.extend(cur);
        out
    }

    /// Smallest range of whole characters under a user-drawn box.
    pub fn chars_in(&self, b: &Rect) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = vec![];
        for w in &self.words {
            let hit = |i: &usize| self.rects[*i].is_some_and(|r| r.intersection(b) > 0.35 * r.area());
            let (first, last) = ((w.start..w.end).find(hit), (w.start..w.end).rev().find(hit));
            if let (Some(s), Some(e)) = (first, last) {
                match out.last_mut() {
                    Some(o) if self.chars[o.1..s].iter().all(|c| *c == ' ') => o.1 = e + 1,
                    _ => out.push((s, e + 1)),
                }
            }
        }
        out
    }

    #[cfg(test)]
    pub fn from_text(text: &str) -> Page {
        let mut p = Page {
            width: 612.0,
            height: 792.0,
            chars: vec![],
            rects: vec![],
            words: vec![],
            lines: vec![],
            hay: String::new(),
            byte_to_char: vec![],
            flags: vec![],
            form: None,
            fields: vec![],
            fonts: vec![],
        };
        let protos = text
            .lines()
            .enumerate()
            .flat_map(|(ln, l)| {
                let y = 20.0 + ln as f32 * 12.0;
                let cs: Vec<char> = l.chars().collect();
                let mut out = vec![];
                let mut i = 0;
                while i < cs.len() {
                    if cs[i] == ' ' {
                        i += 1;
                        continue;
                    }
                    let s = i;
                    while i < cs.len() && cs[i] != ' ' {
                        i += 1;
                    }
                    let bx = |k: usize| Rect { x0: k as f32 * 5.0, y0: y, x1: (k + 1) as f32 * 5.0, y1: y + 10.0 };
                    out.push(Proto {
                        chars: (s..i).map(|k| (cs[k], bx(k))).collect(),
                        rect: bx(s).union(bx(i - 1)),
                        size: 9.0,
                        rotated: false,
                        font: 0,
                    });
                }
                out
            })
            .collect();
        p.layout(protos);
        p.index();
        p
    }
}
