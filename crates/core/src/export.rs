//! Writes redacted files from scratch. Nothing is copied from the source PDF:
//! each page becomes an image with the boxes burned in, plus a fresh text
//! layer holding only the words that were kept. Metadata, attachments,
//! bookmarks, scripts and hidden layers therefore cannot come along.

use crate::page::{Page, Word};
use crate::pdfium::{self, Bitmap, Rect};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::fmt::Write as _;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// `[PERSON_1]` in place of each value.
    Labels,
    /// Solid black.
    Bars,
}

/// One thing to hide on a page.
pub struct Mark {
    /// Empty for a hand-drawn box.
    pub chars: Option<(usize, usize)>,
    pub rects: Vec<Rect>,
    pub label: String,
}

struct Token {
    text: String,
    rect: Rect,
    line: usize,
    label: bool,
    /// Position in reading order.
    order: usize,
    sideways: bool,
}

const DPI: f32 = 200.0;
/// Glyphs can lean slightly outside their reported box.
const PAD: f32 = 1.2;

fn tokens(p: &Page, marks: &[Mark], style: Style) -> Vec<Token> {
    let mut hidden = vec![false; p.chars.len()];
    for m in marks {
        if let Some((s, e)) = m.chars {
            hidden[s..e].fill(true);
        }
    }
    // Whatever the burned boxes touch is unreadable, so it must leave the
    // text layer as well.
    for m in marks {
        for (i, r) in p.rects.iter().enumerate() {
            if let Some(r) = r {
                if m.rects.iter().any(|b| b.intersection(r) > 0.35 * r.area()) {
                    hidden[i] = true;
                }
            }
        }
    }
    let mut out = vec![];
    for w in &p.words {
        let mut i = w.start;
        while i < w.end {
            if hidden[i] {
                i += 1;
                continue;
            }
            let s = i;
            let mut rect = p.rects[i].unwrap();
            while i < w.end && !hidden[i] {
                rect = rect.union(p.rects[i].unwrap());
                i += 1;
            }
            out.push(Token { text: p.slice(s, i), rect, line: w.line, label: false, order: s, sideways: w.rotated });
        }
    }
    for m in marks {
        let Some(first) = m.rects.first() else { continue };
        let near = match m.chars {
            Some((s, _)) => p.words.iter().find(|w| s < w.end),
            None => p.words.iter().min_by(|a, b| {
                let d = |w: &Word| (w.rect.cy() - first.cy()).abs() * 50.0 + (w.rect.cx() - first.cx()).abs();
                d(a).total_cmp(&d(b))
            }),
        };
        let line = near.map_or(0, |w| w.line);
        let order = m.chars.map_or(near.map_or(0, |w| w.start), |c| c.0);
        let text = if style == Style::Labels { format!("[{}]", m.label) } else { "█████".into() };
        out.push(Token { text, rect: *first, line, label: true, order, sideways: near.is_some_and(|w| w.rotated) });
    }
    out.sort_by(|a, b| (a.line, a.order).cmp(&(b.line, b.order)));
    out
}

fn burn(b: &mut Bitmap, scale: f32, marks: &[Mark], style: Style) {
    let (fill, edge) = match style {
        Style::Labels => ([238u8; 3], [90u8; 3]),
        Style::Bars => ([0; 3], [0; 3]),
    };
    for r in marks.iter().flat_map(|m| &m.rects) {
        let c = |v: f32, hi: usize| (v.max(0.0) as usize).min(hi);
        let (x0, x1) = (c(((r.x0 - PAD) * scale).floor(), b.width), c(((r.x1 + PAD) * scale).ceil(), b.width));
        let (y0, y1) = (c(((r.y0 - PAD * 0.5) * scale).floor(), b.height), c(((r.y1 + PAD * 0.5) * scale).ceil(), b.height));
        for y in y0..y1 {
            for x in x0..x1 {
                let border = y == y0 || y + 1 == y1 || x == x0 || x + 1 == x1;
                let i = (y * b.width + x) * 3;
                b.rgb[i..i + 3].copy_from_slice(if border { &edge } else { &fill });
            }
        }
    }
}

pub fn jpeg(b: &Bitmap, quality: u8) -> Result<Vec<u8>> {
    let mut out = vec![];
    let enc = jpeg_encoder::Encoder::new(&mut out, quality);
    enc.encode(&b.rgb, b.width as u16, b.height as u16, jpeg_encoder::ColorType::Rgb).context("page image could not be written")?;
    Ok(out)
}

pub fn png(b: &Bitmap) -> Result<Vec<u8>> {
    let mut out = vec![];
    let mut e = png::Encoder::new(&mut out, b.width as u32, b.height as u32);
    e.set_color(png::ColorType::Rgb);
    e.set_depth(png::BitDepth::Eight);
    e.set_compression(png::Compression::Fast);
    e.write_header()?.write_image_data(&b.rgb)?;
    Ok(out)
}

/// Helvetica advance widths for ASCII 32..=126, per 1000 em.
const WIDTHS: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556, 556, 556, 556, 556, 556, 556, 556, 278,
    278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667, 611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722,
    667, 944, 667, 667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500, 222, 833, 556, 556, 556,
    556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// WinAnsi byte for a character, where one exists.
fn ansi(c: char) -> u8 {
    match c {
        ' '..='~' | '\u{A0}'..='\u{FF}' => c as u32 as u8,
        '€' => 0x80,
        '…' => 0x85,
        '‘' => 0x91,
        '’' => 0x92,
        '“' => 0x93,
        '”' => 0x94,
        '•' => 0x95,
        '\u{2010}'..='\u{2013}' | '\u{2212}' => 0x96,
        '—' => 0x97,
        '™' => 0x99,
        _ => b'?',
    }
}

fn encode(s: &str) -> (String, f32) {
    let (mut lit, mut width) = (String::new(), 0.0);
    for c in s.chars() {
        let b = ansi(c);
        width += if (32..127).contains(&b) { WIDTHS[b as usize - 32] as f32 } else { 556.0 } / 1000.0;
        let _ = write!(lit, "{b:02X}");
    }
    (lit, width.max(0.1))
}

fn content(p: &Page, toks: &[Token], style: Style) -> String {
    let mut s = format!("q {:.2} 0 0 {:.2} 0 0 cm /Im Do Q\nBT\n", p.width, p.height);
    for (i, t) in toks.iter().enumerate() {
        if t.label && style == Style::Bars {
            continue;
        }
        let (hex, em) = encode(&t.text);
        let (mut w, mut h) = (t.rect.width().max(1.0), t.rect.height().max(2.0));
        let upended = t.sideways && h > w;
        if upended {
            std::mem::swap(&mut w, &mut h);
        }
        let (size, stretch) = if t.label {
            // A label may run past a small box into blank paper, not into text.
            let next = toks.get(i + 1).filter(|n| n.line == t.line && n.rect.x0 > t.rect.x0).map_or(p.width, |n| n.rect.x0);
            let room = if upended { w } else { w.max((next - t.rect.x0 - 2.0).min(7.0 * em)) };
            ((h * 0.82).min(room / em).clamp(3.5, 11.0), 100.0)
        } else {
            (h * 0.8, (100.0 * w / (em * h * 0.8)).clamp(10.0, 400.0))
        };
        let lift = (h - size) / 2.0 + size * 0.2;
        let (x, y) = (t.rect.x0, p.height - t.rect.y1);
        let at = if upended { format!("0 1 -1 0 {:.2} {y:.2}", t.rect.x1 - lift) } else { format!("1 0 0 1 {x:.2} {:.2}", y + lift) };
        // Mode 0 draws the label; mode 3 is invisible but selectable.
        let _ = writeln!(s, "{} Tr /F {size:.2} Tf {stretch:.1} Tz {at} Tm <{hex}20> Tj", if t.label { 0 } else { 3 });
    }
    s.push_str("ET\n");
    s
}

struct Writer {
    out: Vec<u8>,
    offsets: Vec<usize>,
}

impl Writer {
    fn obj(&mut self, id: usize, dict: &str, stream: Option<&[u8]>) {
        if self.offsets.len() <= id {
            self.offsets.resize(id + 1, 0);
        }
        self.offsets[id] = self.out.len();
        match stream {
            None => self.out.extend_from_slice(format!("{id} 0 obj\n{dict}\nendobj\n").as_bytes()),
            Some(s) => {
                let dict = dict.trim_end_matches(">>");
                self.out.extend_from_slice(format!("{id} 0 obj\n{dict} /Length {} >>\nstream\n", s.len()).as_bytes());
                self.out.extend_from_slice(s);
                self.out.extend_from_slice(b"\nendstream\nendobj\n");
            }
        }
    }
}

pub struct Output {
    pub pdf: Vec<u8>,
    pub text: String,
}

pub fn build(source: &[u8], pages: &[Page], marks: &[Vec<Mark>], style: Style) -> Result<Output> {
    let mut w = Writer { out: b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec(), offsets: vec![] };
    let mut text = String::new();
    let kids: Vec<String> = (0..pages.len()).map(|i| format!("{} 0 R", 4 + i * 3)).collect();
    w.obj(1, "<< /Type /Catalog /Pages 2 0 R >>", None);
    w.obj(2, &format!("<< /Type /Pages /Count {} /Kids [{}] >>", pages.len(), kids.join(" ")), None);
    w.obj(3, "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>", None);
    for (i, (p, m)) in pages.iter().zip(marks).enumerate() {
        // Very large sheets drop resolution instead of exhausting memory.
        let scale = (DPI / 72.0).min(9000.0 / p.width.max(p.height));
        let mut bmp = pdfium::render(source, i, scale)?;
        let exact = bmp.width as f32 / p.width;
        burn(&mut bmp, exact, m, style);
        let toks = tokens(p, m, style);
        let id = 4 + i * 3;
        w.obj(
            id,
            &format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.2} {:.2}] /Contents {} 0 R /Resources << /Font << /F 3 0 R >> /XObject << /Im {} 0 R >> >> >>",
                p.width, p.height, id + 1, id + 2
            ),
            None,
        );
        let c = miniz_oxide::deflate::compress_to_vec_zlib(content(p, &toks, style).as_bytes(), 6);
        w.obj(id + 1, "<< /Filter /FlateDecode >>", Some(&c));
        let dict = format!("<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /DCTDecode >>", bmp.width, bmp.height);
        w.obj(id + 2, &dict, Some(&jpeg(&bmp, 85)?));
        if i > 0 {
            text.push('\n');
        }
        let _ = writeln!(text, "--- Page {} ---", i + 1);
        text.push_str(&layout(&toks));
    }
    let start = w.out.len();
    let mut tail = format!("xref\n0 {}\n0000000000 65535 f \n", w.offsets.len());
    for o in &w.offsets[1..] {
        let _ = write!(tail, "{o:010} 00000 n \n");
    }
    let _ = write!(tail, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n", w.offsets.len());
    w.out.extend_from_slice(tail.as_bytes());
    Ok(Output { pdf: w.out, text })
}

/// Plain text with columns lined up, so tables survive the trip to an AI tool.
fn layout(toks: &[Token]) -> String {
    let mut widths: Vec<f32> = toks.iter().filter(|t| !t.label && t.text.len() > 2).map(|t| t.rect.width() / t.text.chars().count() as f32).collect();
    widths.sort_by(f32::total_cmp);
    let unit = widths.get(widths.len() / 2).copied().unwrap_or(5.0).max(2.0);
    let left = toks.iter().map(|t| t.rect.x0).fold(f32::MAX, f32::min);
    let mut out = String::new();
    let (mut line, mut len, mut edge) = (usize::MAX, 0usize, f32::MIN);
    for t in toks {
        if t.line != line {
            if line != usize::MAX {
                out.push('\n');
            }
            (line, len, edge) = (t.line, 0, f32::MIN);
        }
        let col = ((t.rect.x0 - left) / unit).round().max(0.0) as usize;
        let gap = if t.sideways {
            (len > 0) as usize
        } else if len == 0 {
            col
        } else if t.rect.x0 - edge < unit * 0.25 {
            0 // pieces of one word
        } else if t.rect.x0 - edge < unit * 2.5 {
            1
        } else {
            col.saturating_sub(len).max(3)
        };
        out.extend(std::iter::repeat_n(' ', gap.min(200)));
        out.push_str(&t.text);
        len += gap + t.text.chars().count();
        edge = t.rect.x1;
    }
    out.push('\n');
    out
}
