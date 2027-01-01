//! Decides which spans are the same real-world thing, gives each thing one
//! stable label, and spreads every known value across all documents.

use crate::page::Page;
use crate::rules::{self, Category, Source, Span};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};

/// Label numbers survive edits and newly added files.
#[derive(Default, Clone, Serialize, Deserialize)]
pub struct Labels {
    by_key: HashMap<String, String>,
    next: HashMap<String, usize>,
}

impl Labels {
    fn get(&mut self, cat: Category, aliases: &[String]) -> String {
        let found = aliases.iter().filter_map(|a| self.by_key.get(a)).min_by_key(|l| (l.len(), l.to_string())).cloned();
        let label = found.unwrap_or_else(|| {
            let n = self.next.entry(cat.tag().into()).or_insert(0);
            *n += 1;
            format!("{}_{}", cat.tag(), n)
        });
        for a in aliases {
            self.by_key.insert(a.clone(), label.clone());
        }
        label
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Entity {
    pub label: String,
    pub category: Category,
    /// Most complete form seen; this is what a label is restored to.
    pub value: String,
}

const TITLES: &[&str] = &["mr", "mrs", "ms", "dr", "miss", "prof", "jr", "sr", "ii", "iii", "iv", "cpa", "esq", "md", "dds", "phd", "ea"];

/// Surnames that are also everyday bookkeeping words: never spread on their own.
const COMMON: &[&str] = &[
    "price", "sale", "sales", "cash", "grant", "banks", "bank", "bill", "bills", "rich", "small", "long", "short", "young", "white",
    "black", "brown", "green", "gray", "grey", "gold", "silver", "stone", "wood", "woods", "field", "fields", "hill", "lake", "rivers",
    "park", "parks", "street", "north", "south", "east", "west", "day", "may", "june", "august", "march", "april", "summer", "winter",
    "king", "page", "case", "cost", "love", "best", "good", "close", "cook", "baker", "farmer", "carpenter", "mason", "miller", "house",
    "church", "school", "college", "major", "minor", "new", "power", "powers", "waters", "ford", "chase", "wells", "fargo", "rent",
    "will", "mark", "art", "gene", "bond", "bonds", "stock", "share", "rate", "tax", "check", "total", "other", "general", "state",
    "home", "office", "service", "services", "interest", "supplies", "equipment", "owner", "member", "partner", "spouse", "dependent",
];

#[derive(Clone, Debug)]
struct Person {
    first: Vec<String>,
    last: String,
    value: String,
    aliases: Vec<String>,
}

fn words(s: &str) -> Vec<String> {
    s.split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '-' || c == '’'))
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()).replace('’', "'").to_lowercase())
        .filter(|w| !w.is_empty() && !TITLES.contains(&w.as_str()))
        .collect()
}

/// (given names, surname), turning "SMITH, JOHN Q" around.
fn split_name(s: &str) -> (Vec<String>, String) {
    if let Some((a, b)) = s.split_once(',') {
        let (a, b) = (words(a), words(b));
        if !a.is_empty() && !b.is_empty() {
            return (b, a.join(" "));
        }
    }
    let mut w = words(s);
    let last = w.pop().unwrap_or_default();
    (w, last)
}

fn given_match(a: &[String], b: &[String]) -> bool {
    let (Some(x), Some(y)) = (a.first(), b.first()) else { return true };
    let initial = |x: &str, y: &str| x.chars().count() == 1 && y.starts_with(x);
    if !(x == y || initial(x, y) || initial(y, x)) {
        return false;
    }
    match (a.get(1), b.get(1)) {
        (Some(x), Some(y)) => x == y || initial(x, y) || initial(y, x),
        _ => true,
    }
}

#[derive(Default)]
struct People(Vec<Person>);

impl People {
    fn find(&self, s: &str) -> Option<usize> {
        let (first, last) = split_name(s);
        if first.is_empty() {
            // One word: a surname, else a given name.
            return self.0.iter().position(|p| p.last == last).or_else(|| self.0.iter().position(|p| p.first.first() == Some(&last)));
        }
        self.0.iter().position(|p| p.last == last && !p.first.is_empty() && given_match(&first, &p.first))
    }

    fn add(&mut self, s: &str) {
        let key = words(s).join(" ");
        if key.is_empty() {
            return;
        }
        match self.find(s) {
            Some(i) => {
                if !self.0[i].aliases.contains(&key) {
                    self.0[i].aliases.push(key);
                }
                // "Anya Petrov" says more than "A. Petrov".
                let (first, _) = split_name(s);
                let len = |f: &[String]| f.first().map_or(0, |w| w.chars().count());
                if len(&first) > len(&self.0[i].first) && len(&self.0[i].first) <= 1 {
                    self.0[i].first = first;
                    self.0[i].value = tidy(s);
                }
            }
            None => {
                let (first, last) = split_name(s);
                self.0.push(Person { first, last, value: tidy(s), aliases: vec![key] });
            }
        }
    }
}

fn tidy(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ").trim_matches(|c: char| ",;:".contains(c)).to_string()
}

fn digits(s: &str) -> String {
    s.chars().filter(char::is_ascii_digit).collect()
}

fn masked(s: &str) -> bool {
    s.chars().any(|c| "xX*•#".contains(c))
}

fn strip_suffix(s: &str) -> String {
    let t = tidy(s);
    let re = regex_suffix();
    re.replace(&t, "").trim_matches(|c: char| " ,.".contains(c)).to_string()
}

fn regex_suffix() -> &'static Regex {
    static R: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| {
        Regex::new(r"(?i),? (?:l\.?l\.?c\.?|l\.?l\.?p\.?|p\.?l\.?l\.?c\.?|inc\.?|l\.?p\.?|ltd\.?|corp\.?|corporation|co\.?|company|p\.?c\.?|p\.?a\.?|n\.?a\.?)$").unwrap()
    });
    &R
}

/// The way a number is normally written, whatever boxes it was typed into.
fn standard(cat: Category, s: &str) -> String {
    let d = digits(s);
    match cat {
        _ if d.len() != 9 || s.chars().any(char::is_alphabetic) => tidy(s),
        Category::Ssn => format!("{}-{}-{}", &d[..3], &d[3..5], &d[5..]),
        Category::Ein => format!("{}-{}", &d[..2], &d[2..]),
        Category::Sin => format!("{} {} {}", &d[..3], &d[3..6], &d[6..]),
        _ => tidy(s),
    }
}

/// Identity of a non-person value, independent of how it is written.
fn key(cat: Category, s: &str) -> String {
    use Category::*;
    let body = match cat {
        Bn if digits(s).len() == 13 => digits(s)[..9].to_string(),
        Ssn | Ein | Sin | Bn | Phone | Account if digits(s).len() >= 3 => digits(s),
        Company => strip_suffix(s).to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect(),
        _ => s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect(),
    };
    // SSN and EIN boxes get mixed up on forms; the digits settle it.
    let tag = if cat.is_tin() { "TIN" } else { cat.tag() };
    format!("{tag}:{body}")
}

/// A detection attached to its entity.
#[derive(Clone, Debug)]
pub struct Found {
    pub page: (usize, usize),
    pub span: Span,
    pub entity: usize,
}

pub struct Outcome {
    pub entities: Vec<Entity>,
    pub found: Vec<Found>,
}

/// Joint filers: "John Q & Mary A Smith" is two people.
fn split_joint(p: &Page, s: Span) -> Vec<Span> {
    let t = p.slice(s.start, s.end);
    if s.cat != Category::Person || s.full.is_some() {
        return vec![s];
    }
    let Some((a, b, skip)) = [" & ", " and ", " AND "].iter().find_map(|k| t.split_once(k).map(|(a, b)| (a, b, k.chars().count()))) else {
        return vec![s];
    };
    let (_, last) = split_name(b);
    let first_words = words(a);
    if first_words.is_empty() || last.is_empty() {
        return vec![s];
    }
    let lacks_surname = first_words.len() == 1 || first_words.len() == 2 && first_words[1].chars().count() == 1;
    let cut = s.start + a.chars().count();
    let mut left = Span::new(s.start, cut, s.cat, s.src);
    if lacks_surname && !a.contains(',') {
        let surname = b.split_whitespace().last().unwrap_or("");
        left.full = Some(format!("{} {}", a.trim(), surname));
    }
    vec![left, Span::new(cut + skip, s.end, s.cat, s.src)]
}

fn esc(s: &str) -> String {
    regex::escape(s)
}

/// `\b` needs a word character beside it, which values like "(512)..." lack.
fn fenced(body: &str, sample: &str) -> String {
    let w = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_');
    format!("{}{}{}", if w(sample.chars().next()) { r"\b" } else { "" }, body, if w(sample.chars().last()) { r"\b" } else { "" })
}

fn flexible(s: &str) -> String {
    fenced(&s.split_whitespace().map(esc).collect::<Vec<_>>().join(r"[,.]?\s+"), s)
}

struct Spread {
    re: Regex,
    entity: usize,
    cat: Category,
}

/// Same line only. A bare initial or reversed name that wraps is far more
/// likely to be two neighbouring people.
const SP: &str = r" {1,4}";

fn person_patterns(p: &Person) -> Vec<String> {
    let last = p.last.split(' ').map(esc).collect::<Vec<_>>().join(" +");
    let mut out = vec![];
    if p.last.chars().count() < 2 {
        return out;
    }
    if let Some(f) = p.first.first() {
        let initial = esc(&f.chars().take(1).collect::<String>());
        let mid = format!(r"(?:{SP}[a-z][a-z'-]*\.?)?");
        if f.chars().count() > 1 {
            let f = esc(f);
            out.push(format!(r"(?i)\b{f}(?:{mid}{SP}|\n){last}\b"));
            out.push(format!(r"(?i)\b{last},?{SP}{f}(?: [a-z]\b\.?)?"));
        }
        out.push(format!(r"(?i)\b{initial}\.?(?: ?[a-z]\.?)?{SP}{last}\b"));
        out.push(format!(r"(?i)\b{last},?{SP}{initial}\b\.?"));
    }
    if p.last.chars().count() >= 3 && !COMMON.contains(&p.last.as_str()) {
        // Alone, a surname must at least look like a name.
        let title: String = {
            let mut c = p.last.chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        };
        out.push(format!(r"\b(?:{}|{})\b", esc(&title), esc(&p.last.to_uppercase())));
    }
    out
}

fn value_patterns(cat: Category, value: &str) -> Vec<String> {
    use Category::*;
    let d = digits(value);
    let spaced = |d: &str| d.chars().map(|c| c.to_string()).collect::<Vec<_>>().join(r"[- ]{0,3}");
    match cat {
        // The same nine digits appear with and without RC0001 and the like.
        Bn if d.len() == 9 || d.len() == 13 => vec![format!(r"\b{}(?: ?[RT][A-Z] ?\d{{4}})?\b", spaced(&d[..9]))],
        Ssn | Ein | Sin if d.len() == 9 => vec![
            format!(r"\b{}\b", spaced(&d)),
            format!(r"(?i)(?:[x*•#]{{2,}}[- ]?)+{}\b", if cat == Sin { &d[6..] } else { &d[5..] }),
        ],
        Ssn | Ein | Sin if d.len() == 3 || d.len() == 4 => vec![format!(r"(?i)[x*•#]{{2,}}[- ]?{d}\b")],
        Phone if d.len() >= 10 => vec![format!(r"\(?\b{}\)?[-. /]{{0,2}}{}[-. ]?{}\b", &d[d.len() - 10..d.len() - 7], &d[d.len() - 7..d.len() - 4], &d[d.len() - 4..])],
        Account if d.len() >= 6 && !masked(value) => {
            vec![format!(r"\b{}\b", spaced(&d)), format!(r"(?i)[x*•#.]{{2,}}[- ]?{}\b", &d[d.len() - 4..])]
        }
        // Four loose digits are far too common to chase around.
        Account => vec![],
        Birthdate | Date => vec![flexible(value)],
        Company => {
            let core = strip_suffix(value);
            let w: Vec<&str> = core.split_whitespace().collect();
            let distinctive = w.len() >= 2 || core.chars().count() >= 6 && !COMMON.contains(&core.to_lowercase().as_str());
            if core.chars().count() < 3 || rules::is_generic(&core) || !distinctive {
                return vec![format!("(?i){}", flexible(value))];
            }
            // People shorten long names to the first two words.
            let plain = |w: &str| rules::is_generic(w) || COMMON.contains(&w.to_lowercase().as_str()) || w.chars().count() < 4;
            let short = (w.len() >= 3 && !plain(w[0]) && !plain(w[1])).then(|| {
                let title = |w: &str| w.chars().take(1).flat_map(char::to_uppercase).chain(w.chars().skip(1).flat_map(char::to_lowercase)).collect::<String>();
                format!(r"\b(?:{} +{}|{} +{})\b", esc(&title(w[0])), esc(&title(w[1])), esc(&w[0].to_uppercase()), esc(&w[1].to_uppercase()))
            });
            let full = vec![format!(r"(?i){}(?:,? (?:llc|l\.l\.c\.|inc\b\.?|llp|lp|pllc|corp\b\.?|corporation|co\b\.?|company|ltd\b\.?|p\.?c\b\.?))?", flexible(&core))];
            full.into_iter().chain(short).collect()
        }
        Address => {
            let mut v = vec![];
            if value.chars().count() >= 8 {
                v.push(format!("(?i){}", flexible(value)));
            }
            if let Some(m) = rules::STREET.find(value) {
                v.push(format!("(?i){}", flexible(m.as_str())));
            }
            v
        }
        Id if value.chars().count() < 5 => vec![],
        _ => vec![format!("(?i){}", flexible(value))],
    }
}

fn compile(v: Vec<String>, entity: usize, cat: Category, out: &mut Vec<Spread>) {
    // A pattern too large to compile would silently stop protecting a value,
    // so say so loudly in debug builds; lengths are bounded by page lines.
    for p in v {
        match Regex::new(&p) {
            Ok(re) => out.push(Spread { re, entity, cat }),
            Err(e) => debug_assert!(false, "{e}"),
        }
    }
}

/// Keep the highest-priority span whole; lower ones keep any part sticking
/// out, so that merging never uncovers text something wanted hidden.
fn settle(p: &Page, mut spans: Vec<(Span, usize)>) -> Vec<(Span, usize)> {
    spans.sort_by(|(a, _), (b, _)| b.src.cmp(&a.src).then((b.end - b.start).cmp(&(a.end - a.start))).then(a.start.cmp(&b.start)));
    let mut kept: Vec<(Span, usize)> = vec![];
    for (s, e) in spans {
        let mut parts = vec![(s.start, s.end)];
        for (k, _) in &kept {
            parts = parts
                .into_iter()
                .flat_map(|(a, b)| [(a, b.min(k.start)), (a.max(k.end), b)])
                .filter(|(a, b)| a < b)
                .collect();
            parts.dedup();
        }
        for (mut a, mut b) in parts {
            while a < b && !p.chars[a].is_alphanumeric() && !"(*•#+".contains(p.chars[a]) {
                a += 1;
            }
            while b > a && !p.chars[b - 1].is_alphanumeric() && !").*•".contains(p.chars[b - 1]) {
                b -= 1;
            }
            // What is left of a number match after the number itself went to a
            // better rule is just its neighbouring words.
            let whole = (a, b) == (s.start, s.end);
            let numeric = s.cat.is_tin() || matches!(s.cat, Category::Account | Category::Phone);
            let worth = |c: &char| if numeric && !whole { c.is_ascii_digit() } else { c.is_alphanumeric() };
            let printed = !whole && s.cat == Category::Address
                && p.slice(a, b).split_whitespace().all(|w| rules::box_number(&w.to_lowercase()));
            // The same for "14   T2771...   16": boxes either side of a value.
            let apart = (a == s.start || p.slice(a.saturating_sub(3), a) == "   ") && (b == s.end || p.slice(b, (b + 3).min(p.chars.len())) == "   ");
            let code = |w: &str| rules::box_number(w) || w.len() == 2 && w.bytes().all(|c| c.is_ascii_uppercase()) || w.len() == 3 && w.bytes().all(|c| c.is_ascii_digit());
            // "16c Payer's GIIN": the caption after an answer the model ran past.
            let caption = s.src == Source::Model && s.cat == Category::Address && !rules::STREET.is_match(&p.slice(a, b))
                && p.slice(a, b).split_whitespace().next().is_some_and(|w| rules::box_number(w) && w.ends_with(|c: char| c.is_ascii_lowercase()));
            // The model often runs on past an answer. Once the answer itself is
            // spoken for, an amount or the form's own wording is all that's left.
            let rest = Span { start: a, end: b, ..s.clone() };
            let spill = s.src <= Source::Propagated && (crate::forms::is_figure(p, &rest) || crate::forms::is_wording(p, &rest));
            let printed = printed || !whole && (caption || spill) || !whole && apart && p.slice(a, b).split_whitespace().all(code);
            if !printed && p.chars[a..b].iter().any(worth) {
                kept.push((Span { start: a, end: b, ..s.clone() }, e));
            }
        }
    }
    kept.sort_by_key(|(s, _)| s.start);
    kept
}

/// `pages[d][p]` with its raw spans, plus values the user typed in.
pub fn resolve(
    docs: &[(&[Page], &[Vec<Span>])],
    custom: &[(String, Category)],
    off: &dyn Fn(Category) -> bool,
    labels: &mut Labels,
) -> Outcome {
    let mut all: Vec<((usize, usize), Span)> = vec![];
    for (d, (pages, raw)) in docs.iter().enumerate() {
        for (i, (p, spans)) in pages.iter().zip(raw.iter()).enumerate() {
            for s in spans {
                all.extend(split_joint(p, s.clone()).into_iter().map(|s| ((d, i), s)));
            }
        }
    }
    all.retain(|(_, s)| !off(s.cat));
    // "Smith, Mary" beats a rule that only saw "Smith".
    let people_spans: Vec<((usize, usize), usize, usize)> = all.iter().filter(|(_, s)| s.cat == Category::Person).map(|(at, s)| (*at, s.start, s.end)).collect();
    all.retain(|(at, s)| {
        s.cat != Category::Person
            || s.src >= Source::Form
            || !people_spans.iter().any(|(a, b, e)| a == at && *b <= s.start && s.end <= *e && e - b > s.end - s.start)
    });
    let page = |at: (usize, usize)| &docs[at.0].0[at.1];
    let text = |at: (usize, usize), s: &Span| s.full.clone().unwrap_or_else(|| page(at).slice(s.start, s.end));

    // People: most complete spelling first, so short forms attach to it.
    let mut names: Vec<(usize, usize, String)> = all
        .iter()
        .filter(|(_, s)| s.cat == Category::Person)
        .map(|(at, s)| text(*at, s))
        .chain(custom.iter().filter(|c| c.1 == Category::Person).map(|c| c.0.clone()))
        .enumerate()
        .map(|(i, t)| (words(&t).len(), i, t))
        .collect();
    names.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    let mut people = People::default();
    names.iter().for_each(|n| people.add(&n.2));

    let mut entities: Vec<Entity> = vec![];
    let mut person_entity: BTreeMap<usize, usize> = BTreeMap::new();
    let mut value_entity: HashMap<String, usize> = HashMap::new();

    // A masked number is the same thing as the full one it abbreviates, when
    // only one candidate fits.
    let full_tins: Vec<String> = all
        .iter()
        .filter(|(_, s)| s.cat.is_tin())
        .map(|(at, s)| digits(&text(*at, s)))
        .filter(|d| d.len() == 9)
        .collect();
    let unmask = |cat: Category, t: &str| -> String {
        let d = digits(t);
        if cat.is_tin() && matches!(d.len(), 3 | 4) {
            let mut c: Vec<&String> = full_tins.iter().filter(|f| f.ends_with(&d)).collect();
            c.sort();
            c.dedup();
            if c.len() == 1 {
                return c[0].clone();
            }
        }
        t.to_string()
    };

    let mut assign = |cat: Category, t: &str, entities: &mut Vec<Entity>| -> usize {
        if cat == Category::Person {
            if let Some(i) = people.find(t) {
                return *person_entity.entry(i).or_insert_with(|| {
                    let p = &people.0[i];
                    let keys: Vec<String> = p.aliases.iter().filter(|a| a.contains(' ') || p.aliases.len() == 1).map(|a| format!("PERSON:{a}")).collect();
                    entities.push(Entity { label: labels.get(cat, &keys), category: cat, value: p.value.clone() });
                    entities.len() - 1
                });
            }
        }
        let k = key(cat, &unmask(cat, t));
        *value_entity.entry(k.clone()).or_insert_with(|| {
            entities.push(Entity { label: labels.get(cat, &[k]), category: cat, value: standard(cat, t) });
            entities.len() - 1
        })
    };

    // Full TINs before their masked forms, so the value restored is complete.
    let mut order: Vec<usize> = (0..all.len()).collect();
    order.sort_by_key(|i| all[*i].1.cat.is_tin() && digits(&text(all[*i].0, &all[*i].1)).len() < 9);
    let mut owner = vec![0; all.len()];
    for i in order {
        owner[i] = assign(all[i].1.cat, &text(all[i].0, &all[i].1), &mut entities);
    }
    let customs: Vec<usize> = custom.iter().map(|(v, c)| assign(*c, v, &mut entities)).collect();

    // Spread every value everywhere.
    let mut spreads = vec![];
    for (i, e) in &person_entity {
        compile(person_patterns(&people.0[*i]), *e, Category::Person, &mut spreads);
    }
    let mut seen: Vec<(usize, String)> = vec![];
    for (i, (at, s)) in all.iter().enumerate() {
        let t = tidy(&text(*at, s));
        if s.cat != Category::Person && !seen.contains(&(owner[i], t.clone())) {
            compile(value_patterns(s.cat, &t), owner[i], s.cat, &mut spreads);
            seen.push((owner[i], t));
        }
    }
    for ((v, c), e) in custom.iter().zip(&customs) {
        compile(vec![format!("(?i){}", flexible(v))], *e, *c, &mut spreads);
    }

    let mut per_page: HashMap<(usize, usize), Vec<(Span, usize)>> = HashMap::new();
    for ((at, s), e) in all.into_iter().zip(owner) {
        per_page.entry(at).or_default().push((s, e));
    }
    let mut found = vec![];
    for (d, (pages, _)) in docs.iter().enumerate() {
        for (i, p) in pages.iter().enumerate() {
            let mut spans = per_page.remove(&(d, i)).unwrap_or_default();
            let guard = rules::protected(p);
            for sp in &spreads {
                for m in sp.re.find_iter(&p.hay) {
                    let (s, e) = (p.char_at(m.start()), p.char_at(m.end()));
                    let numeric = sp.cat.is_tin() || matches!(sp.cat, Category::Account | Category::Phone);
                    if numeric && guard.iter().any(|(a, b)| *a <= s && e <= *b) {
                        continue;
                    }
                    spans.push((Span::new(s, e, sp.cat, Source::Propagated), sp.entity));
                }
            }
            found.extend(settle(p, spans).into_iter().map(|(span, entity)| Found { page: (d, i), span, entity }));
        }
    }
    Outcome { entities, found }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(text: &str, spans: &[(&str, Category)]) -> Vec<(String, String)> {
        let p = Page::from_text(text);
        let raw: Vec<Span> = spans
            .iter()
            .map(|(t, c)| {
                let b = p.hay.find(t).unwrap();
                Span::new(p.char_at(b), p.char_at(b + t.len()), *c, Source::Pattern)
            })
            .collect();
        let (pages, raw) = ([p], [raw]);
        let out = resolve(&[(&pages, &raw)], &[], &|_| false, &mut Labels::default());
        out.found.iter().map(|f| (pages[0].slice(f.span.start, f.span.end), out.entities[f.entity].label.clone())).collect()
    }

    #[test]
    fn name_variants_share_a_label() {
        let got = run(
            "John Q Smith\nSMITH, JOHN\nDue to shareholder - J Smith\nJ. Smith\nMr. Smith\nsmith tools\nJane Smithers",
            &[("John Q Smith", Category::Person)],
        );
        let texts: Vec<_> = got.iter().map(|g| g.0.as_str()).collect();
        assert_eq!(texts, ["John Q Smith", "SMITH, JOHN", "J Smith", "J. Smith", "Smith"]);
        assert!(got.iter().all(|g| g.1 == "PERSON_1"), "{got:?}");
    }

    #[test]
    fn spouses_stay_distinct() {
        let got = run("John Q & Mary A Smith\nMary Smith\nSmith, John", &[("John Q & Mary A Smith", Category::Person)]);
        let m: HashMap<_, _> = got.iter().cloned().collect();
        assert_eq!(m["Mary Smith"], m["Mary A Smith"]);
        assert_eq!(m["Smith, John"], m["John Q"]);
        assert_ne!(m["Mary Smith"], m["Smith, John"]);
    }

    #[test]
    fn longer_name_wins() {
        let got = run("Mary Smith\nJohn Smith\nCapital - Smith, Mary", &[("Mary Smith", Category::Person), ("John Smith", Category::Person), ("Smith, Mary", Category::Person)]);
        assert_eq!(got[2], ("Smith, Mary".into(), got[0].1.clone()), "{got:?}");
    }

    #[test]
    fn tins_match_in_any_format() {
        let got = run("SSN 412-55-9081\n412559081\nXXX-XX-9081\n***-**-9081", &[("412-55-9081", Category::Ssn)]);
        assert_eq!(got.len(), 4, "{got:?}");
        assert!(got.iter().all(|g| g.1 == "SSN_1"), "{got:?}");
    }

    #[test]
    fn bookkeeping_words_do_not_spread() {
        let got = run("Robert Price\nPrice adjustments\nSale Price", &[("Robert Price", Category::Person)]);
        assert_eq!(got.len(), 1, "{got:?}");
    }

    #[test]
    fn company_without_suffix() {
        let got = run("Harbor Point Dental LLC\nHARBOR POINT DENTAL\nharbor freight", &[("Harbor Point Dental LLC", Category::Company)]);
        assert_eq!(got.len(), 2, "{got:?}");
    }

    #[test]
    fn short_company_and_initials() {
        let got = run("Copper Kettle Roasters Ltd\nthe Copper Kettle ledger\ncopper kettle on stove", &[("Copper Kettle Roasters Ltd", Category::Company)]);
        assert_eq!(got.len(), 2, "{got:?}");
        let got = run("Anya\nA. Petrov\nAnya Petrov", &[("A. Petrov", Category::Person), ("Anya Petrov", Category::Person), ("Anya", Category::Person)]);
        assert_eq!(got.len(), 3, "{got:?}");
        assert!(got.iter().all(|g| g.1 == "PERSON_1"), "{got:?}");
    }

    #[test]
    fn overlap_never_uncovers() {
        let p = Page::from_text("John Smith 412-55-9081 x");
        let a = (Span::new(0, 22, Category::Person, Source::Model), 0);
        let b = (Span::new(11, 22, Category::Ssn, Source::Pattern), 1);
        let got: Vec<_> = settle(&p, vec![a, b]).iter().map(|(s, e)| (s.start, s.end, *e)).collect();
        assert_eq!(got, [(0, 10, 0), (11, 22, 1)]);
    }
}
