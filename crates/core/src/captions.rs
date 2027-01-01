//! Works backwards from what was typed: find each typed value, read the
//! printed caption that describes it, and hide it if that caption asks for a
//! name, address, number or contact detail.
//!
//! `forms` knows particular boxes on particular forms. This covers the long
//! tail, such as schedules and business returns, where the captions vary but
//! the words "name of", "address" and "identifying number" do not.

use crate::page::{Page, Word};
use crate::pdfium::Rect;
use crate::rules::{self, Category, Source, Span};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Ask {
    Person,
    Company,
    /// Name, then the address on the same or later lines.
    NameAddress,
    Address,
    Number(Category),
    Email,
    /// Plainly something else, whatever other words surround it.
    Never,
    /// Probably an amount, a date or the like, unless a fuller reading of
    /// the caption says otherwise.
    Harmless,
}

/// What a printed caption asks for. Earlier entries win.
static ASKS: LazyLock<Vec<(Ask, Regex)>> = LazyLock::new(|| {
    use Ask::*;
    use Category as C;
    let table: &[(Ask, &str)] = &[
        (Never, r"irs cent(?:er|re)|service cent(?:er|re)|^(?:\(?[a-z0-9]{1,3}[.)]? )?(?:enter |if [^.]{0,40})?(?:the )?(?:code\b|number of|name of (?:the )?(?:foreign )?(?:country|possession|state|product|drug)|country|title|date|amount|type of|class of|description|percent|business activity|principal (?:business|product)|relationship)|name change|address change|\bweb ?site\b|name and (?:number|title) of (?:form|act)|(?:exchange|class) name"),
        (Email, r"e-?mail"),
        (Number(C::Id), r"\bptin\b|\bgiin\b|\b(?:efin|erin|rep id|caf no|license|licence|permit|registration number|policy number|docket|control number|reference (?:id )?number|parcel|vehicle identification|\bvins?\b|efile(?:r)? number|electronic filer number|filer identification|transmitter|web access code|tax shelter (?:id|number|registration))\b"),
        (Number(C::Account), r"routing|\btransit\b|institution number|(?:bank|deposit|savings|checking|financial|brokerage)[^.]{0,40}account|^(?:\(?[a-z0-9]{1,3}[.)]? )?account (?:number|no)|\bcusip\b"),
        (Number(C::Bn), r"business number|program account|(?:partnership|payroll|payer'?s?|employer'?s?|recipient'?s?|trust|non-resident|corporation|filer|nr|gst/hst|rp|rc|rt|rz|your) account (?:number|no)|\bbn\b"),
        (Number(C::Ein), r"employer (?:identification|id)|\bw?p?q?i?-?ein\b|federal (?:id|tax)"),
        (Number(C::Sin), r"social insurance|\bsin\b|\bitn\b|\bttn\b"),
        (Number(C::Ssn), r"social security (?:number|no)|\bssn\b|identifying (?:no|number)|identification (?:number|no|code)|\bi?tin\b|taxpayer id|tax id|\bid (?:number|no)\b"),
        (Number(C::Account), r"account numbers?\b"),
        (NameAddress, r"names?(?:\(s\))?(?:,| and| or|/)* (?:title,? |tin,? |telephone (?:number )?)?(?:and )?(?:the )?(?:full |complete |mailing |business |street |present |current |usual )*address(?:es)?|name, (?:street|number|title)|name or other designation"),
        (Number(C::Phone), r"^(?:[^a-z]|\w{1,3} )*(?:(?:and|or|your|best|daytime|business|contact|work|home|cell|designee'?s?|employer'?s?|preparer'?s?|firm'?s?|yes|paid) )*(?:phone|telephone|fax|facsimile)|(?:telephone|phone|fax) (?:number|no\b)"),
        (Address, r"\baddress|\bcity\b|\btown\b|\bstreet\b|\bzip\b|postal code|p\.? ?o\.? ?box|apartment|\bapt\b|suite|room no|location of (?:the )?(?:property|books|records)|physical location"),
        (Company, r"(?:firm|corporation|partnership|entity|employer|payer|payor|company|organization|business|trust|estate|trade|agent|issuer|association|legal|lender|contractor|bank|institution|plan|foundation|fund|farm|subsidiary|affiliate|cooperative|operating|trading|registrant|group|charity|member)(?:'s|\(s\)|s')?(?:,? \([^)]*\))? (?:\w+ or \w+ |legal |trade |full |operating )?names?\b|names? of (?:the |each |any |your )?(?:[\w'.-]+ ){0,4}(?:corporation|partnership|entity|firm|company|organization|business|trust|estate|employer|institution|bank|subsidiary|borrower|lender|affiliate|foundation|plan|fund|qdd|pfic|school|charity|association)|doing business|\bdba\b|^(?:\w{1,3} )?(?:corporation|partnership|payer|lender)$|name of (?:distributing|sponsoring)"),
        (Person, r"\bnames?\b|in care of|\bc/o\b|^attention|\battn\b|care of|contact person|signatory|^(?:\w{1,3} )?(?:proprietor|partner|shareholder|trustee|executor|preparer|designee)s?$|designee's$|surname|^print$|type or print|landlord|previous owner"),
        (Harmless, r"date|title|amount|total|percent|country|\bcode\b|\bstate\b|province|territory|description|occupation|signature|\byears?\b|month|balance|income|expense|cost|value|number|\btax\b|activity|product|inventory|method|reason|explain|type|class|kind|election|deduct|credit|shares?|interest|yes|\bif\b"),
    ];
    table.iter().map(|(a, p)| (*a, Regex::new(&format!("(?i){p}")).unwrap())).collect()
});

fn ask(caption: &str) -> Option<Ask> {
    let c = caption.replace('\u{2019}', "'").split_whitespace().collect::<Vec<_>>().join(" ");
    ASKS.iter().find(|(_, r)| r.is_match(&c)).map(|(a, _)| *a)
}

/// Neighbouring words, either all typed or all printed.
struct Run<'a> {
    words: Vec<&'a Word>,
    rect: Rect,
    /// The fillable field it was typed into, when the PDF still has one.
    field: Option<usize>,
}

fn text(p: &Page, words: &[&Word]) -> String {
    p.slice(words[0].start, words[words.len() - 1].end)
}

/// Words on one line with no column gap between them.
fn runs<'a>(p: &'a Page, typed: bool) -> Vec<Run<'a>> {
    let field_of = |w: &Word| p.fields.iter().position(|f| f.x0 - 2.0 <= w.rect.cx() && w.rect.cx() <= f.x1 + 2.0 && f.y0 - 2.0 <= w.rect.cy() && w.rect.cy() <= f.y1 + 2.0);
    let mut out: Vec<Run> = vec![];
    let mut before: Option<&Word> = None;
    for w in p.words.iter().filter(|w| !w.rotated) {
        if w.typed == typed {
            let field = if typed { field_of(w) } else { None };
            let near = before.is_some_and(|b| {
                let gap = w.rect.x0 - b.rect.x1;
                let cell = |w: &Word| w.end - w.start == 1;
                b.typed == typed && b.line == w.line && gap < match (typed && cell(b), cell(w)) {
                    (true, true) => 16.0,
                    // One digit per box, then the next column: not "John Q Lee".
                    (true, false) if p.chars[b.start].is_ascii_digit() => 0.4 * w.size,
                    _ => 1.1 * w.size.max(b.size),
                }
            });
            let same_field = field.is_some() && out.last().is_some_and(|r| r.field == field && r.words[0].line == w.line);
            match out.last_mut() {
                Some(r) if same_field || near && r.field == field => {
                    r.words.push(w);
                    r.rect = r.rect.union(w.rect);
                }
                _ => out.push(Run { words: vec![w], rect: w.rect, field }),
            }
        }
        before = Some(w);
    }
    out
}

/// A caption may run over several lines; `r` is the one nearest the value.
fn whole_caption(p: &Page, printed: &[Run], i: usize) -> String {
    let mut lines = vec![i];
    let mut top = printed[i].rect;
    while lines.len() < 4 {
        let next = printed.iter().position(|o| {
            let lead = top.y0 - o.rect.y1;
            lead > -4.0 && lead < 3.5 && o.rect.cy() < top.cy() - 3.0 && o.rect.x0 < top.x1 && ((o.rect.x0 - top.x0).abs() < 14.0 || (o.rect.cx() - top.cx()).abs() < 12.0)
        });
        match next {
            Some(j) => {
                lines.push(j);
                top = printed[j].rect;
            }
            None => break,
        }
    }
    lines.iter().rev().map(|j| text(p, &printed[*j].words)).collect::<Vec<_>>().join(" ")
}

/// "Same", "N/A" and the like say nothing about anybody, and nor do the
/// relationships typed beside dependents.
static FILLER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:same(?: as above)?|n/?a|none|nil|various|unknown|yes|no|x|see (?:attached|statement|schedule)\b.*|statement \d+|stmt \d+|applied for|foreign ?us|(?:(?:step|grand|foster|half)[ -]?)?(?:son|daughter|child|parent|mother|father|brother|sister)|nephew|niece|uncle|aunt|cousin|spouse|other)$").unwrap());

static HEADING: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)^(?:part|section|schedule|form|page|line) [ivx0-9a-z-]{1,6}\b|^(?:19|20)\d\d$|^(?:yes|no)(?: +(?:yes|no))*$|\b(?:general|additional) information\b|status code").unwrap());

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

/// The part of `r` to hide, given what its caption asked for.
fn answer(p: &Page, r: &Run, a: Ask, names: bool, first_line: bool) -> Option<Span> {
    // Commas and dots printed around the box are not part of the answer.
    let solid = |w: &&&Word| p.slice(w.start, w.end).chars().any(char::is_alphanumeric);
    let (a0, a1) = (r.words.iter().find(solid)?, r.words.iter().rev().find(solid)?);
    let (s, e) = (a0.start, a1.end);
    let t = p.slice(s, e);
    if HEADING.is_match(&t) {
        return None;
    }
    // Told apart by font alone, a stray caption can pass for an answer.
    if r.field.is_none() {
        let (form, all) = crate::forms::form_words(&t);
        if all > 0 && form == all && ask(&t).is_some_and(|a| a != Ask::Harmless) && !has_digit(&t) {
            return None;
        }
    }
    let (letters, digits) = (t.chars().filter(|c| c.is_alphabetic()).count(), t.chars().filter(char::is_ascii_digit).count());
    if FILLER.is_match(t.trim()) || rules::is_amount(&t) && (digits < 8 || t.contains([',', '.', '$'])) {
        return None;
    }
    let name = |cat: Category| (letters > 1).then_some(if cat == Category::Company || rules::has_company_suffix(&t) { Category::Company } else { Category::Person });
    let address = || (letters > 2 || digits > 2 || has_digit(&t) && letters > 0).then_some(Category::Address);
    let cat = match a {
        Ask::Harmless | Ask::Never => None,
        Ask::Person => name(Category::Person),
        Ask::Company => name(Category::Company),
        Ask::NameAddress if first_line || !has_digit(&t) => name(Category::Person),
        Ask::NameAddress | Ask::Address => address(),
        Ask::Email => t.contains('@').then_some(Category::Email),
        // A name typed on a "name and identifying number" line.
        Ask::Number(_) if digits < 4 => names.then(|| name(Category::Person)).flatten(),
        Ask::Number(Category::Ssn) if rules::EIN.is_match(&t) => Some(Category::Ein),
        Ask::Number(Category::Sin) if digits > 9 => Some(Category::Bn),
        Ask::Number(c) => (digits >= 4).then_some(c),
    };
    cat.map(|c| Span::new(s, e, c, Source::Form))
}

/// Nine digits in nine separate boxes are an identification number whatever
/// the caption, which on crowded tables can be far away.
fn cells(p: &Page, r: &Run) -> Option<Span> {
    let single = r.words.iter().all(|w| w.end - w.start == 1);
    let t = text(p, &r.words);
    let digits = t.chars().filter(char::is_ascii_digit).count();
    let cat = if t.contains('R') { Category::Bn } else if rules::CANADIAN.is_match(&p.hay) { Category::Sin } else { Category::Ssn };
    (single && matches!(digits, 9 | 13)).then(|| Span::new(r.words[0].start, r.words[r.words.len() - 1].end, cat, Source::Form))
}

/// "7", "16", "4b", "(1)", "I,": points at a caption without being one.
fn is_marker(s: &str) -> bool {
    let s = s.trim();
    s.chars().filter(|c| c.is_alphabetic()).count() < 2 || s.chars().count() <= 4 && s.chars().any(|c| c.is_ascii_digit())
}

/// What is asked for, and whether the caption also mentions a name.
type Asked = Option<(Ask, bool)>;

fn read(p: &Page, printed: &[Run], i: usize) -> Asked {
    let own = text(p, &printed[i].words);
    let names = |s: &str| s.to_lowercase().contains("name");
    match ask(&own) {
        Some(a) if a != Ask::Harmless => Some((a, names(&own))),
        weak => {
            let whole = whole_caption(p, printed, i);
            ask(&whole).or(weak).map(|a| (a, names(&whole)))
        }
    }
}

pub fn find(p: &Page) -> Vec<Span> {
    if !p.words.iter().any(|w| w.typed) {
        return vec![];
    }
    let typed = runs(p, true);
    let printed: Vec<Run> = runs(p, false).into_iter().filter(|r| !is_marker(&text(p, &r.words))).collect();
    let mut asked: Vec<Asked> = vec![None; typed.len()];
    let mut out = vec![];
    let sure = |a: &Asked| a.is_some_and(|(a, _)| a != Ask::Harmless);
    // Lines come top to bottom, so the row above is always settled first.
    for (i, r) in typed.iter().enumerate() {
        let line_y = r.rect.cy();
        let b = match r.field {
            Some(f) => p.fields[f].union(r.rect),
            // No field to go by: the space runs on to whatever comes next.
            None => {
                let next = typed.iter().chain(&printed).map(|o| o.rect).filter(|o| (o.cy() - line_y).abs() < 7.0 && o.x0 > r.rect.x1).map(|o| o.x0 - 4.0);
                Rect { x1: next.fold((r.rect.x0 + 260.0).min(p.width - 30.0), f32::min).max(r.rect.x1), ..r.rect }
            }
        };

        // Left on the same line, with nothing typed in between.
        let left = printed
            .iter()
            .enumerate()
            .filter(|(_, o)| (o.rect.cy() - line_y).abs() < 7.0 && o.rect.x1 <= b.x0 + 5.0)
            .max_by(|a, b| a.1.rect.x1.total_cmp(&b.1.rect.x1))
            .filter(|(_, o)| !typed.iter().any(|t| (t.rect.cy() - line_y).abs() < 7.0 && t.rect.x0 > o.rect.x1 - 2.0 && t.rect.x1 <= b.x0));
        let left_ask = |room: f32| left.filter(|(_, o)| b.x0 - o.rect.x1 < room).and_then(|(j, _)| read(p, &printed, j));

        // Printed at the top of the box itself, or above it: the nearest line
        // that asks for something, unless a clearer one is right behind it.
        let over = |o: &Rect| o.x0 < b.x1 - 2.0 && o.x1 > b.x0 + 1.0 && o.x0 > b.x0 - 60.0 || (o.x0 - b.x0).abs() < 12.0;
        let mut higher: Vec<(f32, usize)> = printed
            .iter()
            .enumerate()
            .filter(|(_, o)| o.rect.cy() < line_y - 3.0 && over(&o.rect))
            .map(|(j, o)| (r.rect.y0 - o.rect.y1 + (o.rect.x0 - b.x0).abs() * 0.05, j))
            .filter(|(d, _)| *d < 110.0)
            .collect();
        higher.sort_by(|a, b| a.0.total_cmp(&b.0));
        let above_ask = |reach: f32| {
            let mut weak: Asked = None;
            let mut limit = reach;
            for (d, j) in higher.iter().take(6).filter(|(d, _)| *d < reach) {
                if *d > limit {
                    break;
                }
                let a = read(p, &printed, *j);
                if sure(&a) {
                    return a;
                }
                if weak.is_none() && a.is_some() {
                    (weak, limit) = (a, d + 12.0);
                }
            }
            weak
        };
        let below_ask = || {
            let under = |o: &Rect| o.cy() > line_y + 3.0 && o.y0 - r.rect.y1 < 15.0 && o.x0 < b.x1 && o.x1 > b.x0 - 4.0;
            let near = printed.iter().enumerate().filter(|(_, o)| under(&o.rect)).min_by(|a, c| (a.1.rect.x0 - b.x0).abs().total_cmp(&(c.1.rect.x0 - b.x0).abs()));
            near.and_then(|(_, o)| ask(&text(p, &o.words)).map(|a| (a, true))).filter(|(a, _)| *a != Ask::Harmless)
        };

        // A further row of a table, or a further line of an address.
        let same_column = |o: &Rect| o.cy() < line_y - 3.0 && (o.x0 - r.rect.x0).abs() < 8.0 && r.rect.y0 - o.y1 < 40.0;
        let inherited = typed[..i]
            .iter()
            .enumerate()
            .rev()
            .find(|(_, o)| same_column(&o.rect))
            .filter(|(_, o)| !higher.iter().any(|(_, j)| printed[*j].rect.y0 > o.rect.y0 + 2.0))
            .and_then(|(j, _)| asked[j]);

        let own_field = typed[..i].iter().position(|o| r.field.is_some() && o.field == r.field);
        // "affiliate", left over from the line above, is no caption when
        // there is a whole one right on top of the value.
        let fragment = left.is_some_and(|(_, o)| text(p, &o.words).starts_with(char::is_lowercase)) && higher.first().is_some_and(|(d, _)| *d < 7.0) && sure(&above_ask(7.0));
        let near = if fragment { None } else { left_ask(40.0) };
        let (a, continued) = if let Some(j) = own_field {
            (asked[j], true)
        } else if sure(&near) {
            (near, false)
        } else if inherited.is_some() {
            (if sure(&inherited) { inherited } else { below_ask().or(inherited) }, inherited.is_some_and(|(a, _)| a == Ask::NameAddress))
        } else {
            let close = above_ask(14.0);
            let a = if sure(&close) { close } else { near.or(close) };
            // A table laid out sideways: the caption is further left, past
            // the answers for other people.
            let row = || {
                let lead = printed.iter().enumerate().filter(|(_, o)| (o.rect.cy() - line_y).abs() < 7.0 && o.rect.x1 < b.x0).max_by(|a, b| a.1.rect.x1.total_cmp(&b.1.rect.x1));
                lead.and_then(|(j, _)| read(p, &printed, j)).filter(|(a, _)| *a == Ask::Never || *a == Ask::Person)
            };
            let a = a.or_else(row);
            let a = if a.is_some() { a } else { left_ask(260.0) };
            let a = if a.is_some() { a } else { above_ask(110.0) };
            // Signature lines carry their caption underneath.
            (if sure(&a) { a } else { below_ask().or(a) }, false)
        };
        asked[i] = a;
        let hide = a.and_then(|(a, names)| answer(p, r, a, names, !continued));
        out.extend(hide.or_else(|| cells(p, r)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `typed` lists the answers; everything else is printed.
    fn found(text: &str, typed: &[&str]) -> Vec<(String, Category)> {
        let mut p = Page::from_text(text);
        let ranges: Vec<(usize, usize)> = typed.iter().map(|t| p.hay.find(t).map(|b| (p.char_at(b), p.char_at(b + t.len()))).unwrap()).collect();
        for w in &mut p.words {
            w.typed = ranges.iter().any(|(s, e)| *s <= w.start && w.end <= *e);
        }
        find(&p).iter().map(|s| (p.slice(s.start, s.end), s.cat)).collect()
    }

    #[test]
    fn captions_above_beside_and_below() {
        let got = found("7   Name of person to contact            8   Title\n    Ada Quill                                Controller", &["Ada Quill", "Controller"]);
        assert_eq!(got, [("Ada Quill".into(), Category::Person)]);
        let got = found("Designee's name   Omar Vale      Amount   12,000", &["Omar Vale", "12,000"]);
        assert_eq!(got, [("Omar Vale".into(), Category::Person)]);
        let got = found("I certify that this return is correct and complete if\n\n\nAda Quill\nPrint name of signing officer", &["Ada Quill"]);
        assert_eq!(got, [("Ada Quill".into(), Category::Person)]);
    }

    #[test]
    fn table_rows_follow_their_heading() {
        let got = found("(a) Name of partner       (b) Identifying number   (c) Percentage\nAda Quill                 12-3456789               40\nVale Roofing LLC          98-7654321               60", &["Ada Quill", "12-3456789", "40\n", "Vale Roofing LLC", "98-7654321", "60"]);
        let names: Vec<&str> = got.iter().map(|g| g.0.as_str()).collect();
        assert_eq!(names, ["Ada Quill", "12-3456789", "Vale Roofing LLC", "98-7654321"]);
    }

    #[test]
    fn leaves_what_names_nobody() {
        let got = found("Principal business activity   Name of foreign country   Enter code\nBoat restoration              Portugal                  336612", &["Boat restoration", "Portugal", "336612"]);
        assert!(got.is_empty(), "{got:?}");
    }
}
