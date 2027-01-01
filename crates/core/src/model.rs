//! OpenAI Privacy Filter (Apache-2.0) through ONNX Runtime, on the CPU.

use crate::page::Page;
use crate::rules::{self, Category, Source, Span};
use anyhow::{anyhow, Context, Result};
use ndarray::Array2;
use ort::session::{builder::GraphOptimizationLevel, Session};
use ort::value::TensorRef;
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;
use tokenizers::Tokenizer;

/// Tokens per window and the overlap between neighbours. The network attends
/// 128 tokens either way per layer, so a token deep enough inside the overlap
/// sees practically everything it would in an unbroken run.
const WINDOW: usize = 512;
const OVERLAP: usize = 128;

pub struct Model {
    session: Session,
    tokenizer: Tokenizer,
    /// Label id to (category, position) where position is one of B I E S.
    labels: Vec<Option<(usize, u8)>>,
}

const NAMES: [(&str, Category); 8] = [
    ("account_number", Category::Account),
    ("private_address", Category::Address),
    ("private_date", Category::Date),
    ("private_email", Category::Email),
    ("private_person", Category::Person),
    ("private_phone", Category::Phone),
    ("private_url", Category::Url),
    ("secret", Category::Secret),
];

/// How readily a span starts. Missing something is worse than one extra box
/// for the reviewer to dismiss, so lean towards opening spans.
const START_BIAS: f32 = 1.0;

fn o<T, E: std::fmt::Display>(r: std::result::Result<T, E>) -> Result<T> {
    r.map_err(|e| anyhow!("{e}"))
}

impl Model {
    pub fn load(dir: &Path) -> Result<Model> {
        let config: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("config.json")).context("model config is missing")?)?;
        let map = config["id2label"].as_object().context("model config has no labels")?;
        let mut labels = vec![None; map.len()];
        for (id, name) in map {
            let (id, name): (usize, &str) = (id.parse()?, name.as_str().unwrap_or("O"));
            if let Some((pos, kind)) = name.split_once('-') {
                let k = NAMES.iter().position(|(n, _)| *n == kind).with_context(|| format!("unknown model label {kind}"))?;
                labels[id] = Some((k, pos.as_bytes()[0]));
            }
        }
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
        // On Windows, ONNX Runtime can emit usage events; documents stay private.
        let env = o(ort::init().with_name("redactor").with_telemetry(false).build())?;
        let mut b = o(Session::builder(&env))?;
        b = o(b.with_optimization_level(GraphOptimizationLevel::Level3))?;
        b = o(b.with_intra_threads(threads))?;
        let session = o(b.commit_from_file(dir.join("model_q4.onnx"))).context("the detection model could not be loaded")?;
        let tokenizer = Tokenizer::from_file(dir.join("tokenizer.json")).map_err(|e| anyhow!("tokenizer: {e}"))?;
        Ok(Model { session, tokenizer, labels })
    }

    pub fn find(&mut self, p: &Page) -> Result<Vec<Span>> {
        if p.chars.is_empty() {
            return Ok(vec![]);
        }
        let raw = self.infer(&p.hay)?;
        let mut out = tidy(p, raw);
        // Names in capitals ("RENATA KOWALCZYK") are easy to miss, so read
        // those lines again in title case. Same length, so positions hold.
        let (lower, map) = decapitalise(p);
        if !map.is_empty() {
            let raw = self.infer(&lower)?.into_iter().map(|(k, s, e)| (k, map[s], map[e - 1] + 1)).collect();
            out.extend(tidy(p, raw));
        }
        Ok(out)
    }

    /// (label kind, first character, past-the-end character)
    fn infer(&mut self, text: &str) -> Result<Vec<(usize, usize, usize)>> {
        let enc = self.tokenizer.encode_char_offsets(text, false).map_err(|e| anyhow!("tokenizer: {e}"))?;
        let ids: Vec<i64> = enc.get_ids().iter().map(|i| *i as i64).collect();
        if ids.is_empty() {
            return Ok(vec![]);
        }
        let n = self.labels.len();
        let mut scores = vec![0f32; ids.len() * n];
        let mut at = 0;
        loop {
            let end = (at + WINDOW).min(ids.len());
            let logits = self.run(&ids[at..end])?;
            // Each side of a seam keeps the half of the overlap it sees best.
            let from = if at == 0 { 0 } else { OVERLAP / 2 };
            scores[(at + from) * n..end * n].copy_from_slice(&logits[from * n..]);
            if end == ids.len() {
                break;
            }
            at = end - OVERLAP;
        }
        let path = self.decode(&scores);
        let mut raw: Vec<(usize, usize, usize)> = vec![];
        for (l, (s, e)) in path.iter().zip(enc.get_offsets()) {
            match self.labels[*l] {
                Some((k, b'B' | b'S')) => raw.push((k, *s, *e)),
                Some(_) => {
                    if let Some(r) = raw.last_mut() {
                        r.2 = *e;
                    }
                }
                None => {}
            }
        }
        raw.retain(|(_, s, e)| s < e);
        Ok(raw)
    }

    fn run(&mut self, ids: &[i64]) -> Result<Vec<f32>> {
        let input = Array2::from_shape_vec((1, ids.len()), ids.to_vec())?;
        let mask = Array2::<i64>::ones((1, ids.len()));
        let out = o(self.session.run(ort::inputs![
            "input_ids" => o(TensorRef::from_array_view(&input))?,
            "attention_mask" => o(TensorRef::from_array_view(&mask))?,
        ]))?;
        let (_, data) = o(out["logits"].try_extract_tensor::<f32>())?;
        Ok(data.to_vec())
    }

    /// Best label path in which every span opens, continues and closes legally.
    fn decode(&self, scores: &[f32]) -> Vec<usize> {
        let n = self.labels.len();
        let t = scores.len() / n;
        let allowed = |a: usize, b: usize| match (self.labels[a], self.labels[b]) {
            (Some((k, b'B' | b'I')), Some((j, b'I' | b'E'))) => k == j,
            (Some((_, b'B' | b'I')), _) => false,
            (_, None) | (_, Some((_, b'B' | b'S'))) => true,
            _ => false,
        };
        let bias = |b: usize| if matches!(self.labels[b], Some((_, b'B' | b'S'))) { START_BIAS } else { 0.0 };
        let prev: Vec<Vec<usize>> = (0..n).map(|b| (0..n).filter(|a| allowed(*a, b)).collect()).collect();
        let start = |b: usize| matches!(self.labels[b], None | Some((_, b'B' | b'S')));
        let stop = |a: usize| matches!(self.labels[a], None | Some((_, b'E' | b'S')));

        let mut best: Vec<f32> = (0..n).map(|b| if start(b) { scores[b] + bias(b) } else { f32::NEG_INFINITY }).collect();
        let mut back = vec![0u8; t * n];
        for i in 1..t {
            let mut next = vec![f32::NEG_INFINITY; n];
            for b in 0..n {
                let (mut top, mut arg) = (f32::NEG_INFINITY, 0);
                for &a in &prev[b] {
                    if best[a] > top {
                        (top, arg) = (best[a], a);
                    }
                }
                next[b] = top + scores[i * n + b] + bias(b);
                back[i * n + b] = arg as u8;
            }
            best = next;
        }
        let mut cur = (0..n).filter(|a| stop(*a)).max_by(|a, b| best[*a].total_cmp(&best[*b])).unwrap_or(0);
        let mut path = vec![0; t];
        for i in (0..t).rev() {
            path[i] = cur;
            cur = back[i * n + cur] as usize;
        }
        path
    }
}

/// Lines with at least two capitalised words, in title case, and where each
/// of their characters came from.
fn decapitalise(p: &Page) -> (String, Vec<usize>) {
    let (mut text, mut map) = (String::new(), vec![]);
    let hay: Vec<char> = p.hay.chars().collect();
    for (ln, (s, e)) in p.lines.iter().enumerate() {
        let caps = |w: &&crate::page::Word| {
            let c = &hay[w.start..w.end];
            w.line == ln && c.iter().filter(|c| c.is_alphabetic()).count() >= 3 && !c.iter().any(|c| c.is_lowercase())
        };
        if p.words.iter().filter(caps).count() < 2 {
            continue;
        }
        let mut inside = false;
        for i in *s..*e {
            let c = hay[i];
            let low = c.to_lowercase().next().filter(|l| inside && l.len_utf8() == c.len_utf8()).unwrap_or(c);
            inside = c.is_alphabetic();
            text.push(low);
            map.push(i);
        }
        text.push('\n');
        map.push(*e - 1);
    }
    (text, map)
}

fn tidy(p: &Page, raw: Vec<(usize, usize, usize)>) -> Vec<Span> {
    let guard = rules::protected(p);
    let ledger = rules::is_ledger(p);
    raw.into_iter()
        .filter_map(|(k, mut s, mut e)| {
            let trim = |c: char| c.is_whitespace() || ",;:|".contains(c);
            while s < e && trim(p.chars[s]) {
                s += 1;
            }
            while e > s && trim(p.chars[e - 1]) {
                e -= 1;
            }
            let cat = NAMES[k].1;
            if cat == Category::Person {
                (s, e) = rules::trim_generic(p, s, e);
            }
            (e > s && plausible(p, s, e, cat, &guard, ledger)).then(|| Span::new(s, e, cat, Source::Model))
        })
        .collect()
}

static DATEISH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)^(?:(?:jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*\.? *)?[\d/., -]*$").unwrap());

/// Drop what the model reliably gets wrong on tax documents: amounts, account
/// codes, and the government's own printed details.
fn plausible(p: &Page, s: usize, e: usize, cat: Category, guard: &[(usize, usize)], ledger: bool) -> bool {
    let t = p.slice(s, e);
    if rules::PUBLIC.is_match(&t) || !t.chars().any(char::is_alphanumeric) {
        return false;
    }
    if crate::forms::is_tax_form(p) && rules::is_printed(&t) {
        return false;
    }
    let numeric = matches!(cat, Category::Account | Category::Phone | Category::Secret | Category::Date);
    if numeric {
        let digits = t.chars().filter(char::is_ascii_digit).count();
        // "379,421   564,428" is two boxes of money.
        // and "16+16A+27" is a sum the form explains.
        let money = t.contains('+') && !t.starts_with('+') || crate::forms::is_figure(p, &Span::new(s, e, cat, Source::Model));
        if money || digits < 4 && cat != Category::Secret || guard.iter().any(|(a, b)| *a <= s && e <= *b) {
            return false;
        }
        if cat == Category::Account && (DATEISH.is_match(&t) && t.contains('/') || (ledger || crate::forms::is_tax_form(p)) && digits < 7) {
            return false;
        }
    }
    if cat == Category::Address {
        // "12   Section 409A deferrals" is a box number and its caption.
        let caption = t.split_whitespace().next().is_some_and(rules::box_number) && t.split_whitespace().skip(1).any(|w| w.chars().count() > 3 && w.chars().all(char::is_lowercase));
        if caption && crate::forms::is_tax_form(p) && !rules::STREET.is_match(&t) && !rules::RUE.is_match(&t) {
            return false;
        }
        // "16c Payer's GIIN   16d Ch. 3": lettered boxes and their captions.
        let lettered = |w: &str| rules::box_number(w) && w.ends_with(|c: char| c.is_ascii_lowercase());
        let (form, all) = crate::forms::form_words(&t);
        let boxes = t.split_whitespace().filter(|w| lettered(w)).count();
        if t.split_whitespace().next().is_some_and(lettered) && (boxes > 1 || form == all) && crate::forms::is_tax_form(p) && !rules::STREET.is_match(&t) {
            return false;
        }
        // A street number is never a dollar amount.
        return t.chars().any(char::is_alphabetic) && !rules::is_generic(&t) && !p.words.iter().any(|w| w.start < e && s < w.end && p.slice(w.start, w.end).contains('$'));
    }
    if cat == Category::Person {
        return t.chars().any(char::is_alphabetic) && !rules::is_generic(&t) && t.chars().filter(|c| c.is_alphabetic()).count() >= 2;
    }
    true
}
