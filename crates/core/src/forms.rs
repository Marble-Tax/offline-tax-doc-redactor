//! Tax-form rules: find the printed label, then take whatever was typed into
//! the space that label describes. Anchoring on labels instead of fixed
//! coordinates keeps this working across years and tax-software layouts.

use crate::classify::Seen;
use crate::page::{Page, Word};
use crate::pdfium::Rect;
use crate::rules::{self, has_company_suffix, is_generic, Category, Source, Span};
use regex::Regex;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    First,
    Last,
    /// A person unless it is recognisably a business.
    Name,
    Company,
    /// Name on the first line, address on the rest.
    NameBlock,
    CompanyBlock,
    Address,
    Ssn,
    Ein,
    Sin,
    Bn,
    Birthdate,
    Phone,
    Account,
    Id,
    Email,
    /// Columns of dependents.
    FirstRow,
    LastRow,
    SsnRow,
    /// Dependents as a table with headings on top, one person per line.
    DependentColumn,
    /// May have unrelated printed text to its right.
    Zip,
    /// Not sensitive; only marks where a neighbouring value ends.
    Stop,
    /// More printed text belonging to a label; not a boundary either.
    Printed,
}

#[derive(Clone, Copy)]
enum Place {
    /// Height and width of the space under the label.
    Below(f32, f32),
    Right(f32),
    /// W-2 box f: the label may be printed above or below the address.
    Around,
}

struct Anchor {
    re: Regex,
    kind: Kind,
    place: Place,
}

static ANCHORS: LazyLock<Vec<Anchor>> = LazyLock::new(|| {
    use Kind::*;
    use Place::*;
    // Earlier entries win when two labels overlap.
    let table: &[(&str, Kind, Place)] = &[
        // 1040
        (r"(?:if (?:a )?joint return, )?(?:your|spouse's) first name and (?:middle )?initial", First, Below(17.0, 220.0)),
        // Up to 2024 dependents are listed downwards; the 2025 form lists them
        // across, with "(2) Last name" as its second row (see `find`).
        (r"\(1\) *first name +last name", DependentColumn, Below(52.0, 185.0)),
        (r"\(2\) *social security(?: number)?", Ssn, Below(62.0, 125.0)),
        (r"\(3\) *relationship(?: to you)?", Stop, Right(0.0)),
        (r"\(1\) *first name", FirstRow, Right(440.0)),
        (r"\(2\) *last name", LastRow, Right(440.0)),
        (r"\(3\) *ssn", SsnRow, Right(440.0)),
        (r"social security number \(ssn\)", Ssn, Below(18.0, 130.0)),
        (r"(?:your|spouse's) social security number", Ssn, Below(18.0, 135.0)),
        (r"home address \(number and street\)(?:\. if you have a p\.o\. box, see instructions\.?)?", Address, Below(17.0, 385.0)),
        (r"apt\. no\.", Address, Below(17.0, 50.0)),
        (r"city, town,? or post office(?:\. if you have a foreign address, also complete spaces below\.?)?", Address, Below(17.0, 295.0)),
        (r"(?:and )?full name here:|enter the child's name|enter their name \(attach statement if required\):", Name, Right(230.0)),
        (r"name\(s\) shown on (?:return|form [\w-]+)(?:[^\n]{0,40}?tax return)?|name of (?:proprietor|taxpayer|person with self-employment income)[^\n ]*", Name, Below(18.0, 380.0)),
        (r"business name\. if no separate business name, leave blank\.?", Company, Below(18.0, 380.0)),
        (r"business address \(including suite or room no\.\)", Address, Right(400.0)),
        (r"city, town or post office, state, and zip code", Address, Right(400.0)),
        // Canada. Slips are bilingual; either language may come first or alone.
        (r"last name \(in capital letters\)[^\n]*?(?:   |(?m:$))|nom de famille \(en lettres moulées\)|last name \(print\)|surname|first name ?- ?prénom|initials? ?- ?initiales?", Printed, Right(0.0)),
        (r"(?:employee|recipient|beneficiary|partner|student|particulier)(?:'s)? name(?: \(last name first\))?,? and (?:full )?address(?: ?[-/] ?nom[^\n]*?(?:   |(?m:$)))?", NameBlock, Below(100.0, 345.0)),
        (r"(?:employer|payer|trust|filer|partnership|issuer|trader)(?:'s)? name(?: and (?:full )?address)?(?: ?[-/] ?nom[^\n]*?(?:   |(?m:$)))(?: *t[345]a?(?m:$))?|(?:payer|trust|filer|issuer|partnership)(?:'s)? name and address", CompanyBlock, Below(70.0, 285.0)),
        (r"(?:employer|payer|filer|trust|partnership)(?:'s)? account number(?: ?[-/] ?numéro[^\n]*?(?:   |(?m:$)))?|business number(?: \(bn\))?|numéro d'entreprise", Bn, Below(30.0, 215.0)),
        (r"(?:their |your )?social insurance number(?: \(sin\))?(?: ?[-/] ?numéro d'assurance sociale)?", Sin, Below(42.0, 170.0)),
        (r"recipient identification number(?: ?[-/] ?numéro[^\n]*?(?:   |(?m:$)))?|partner identification (?:number|code)", Sin, Below(34.0, 200.0)),
        (r"date of birth(?: \(?year,? month,? day\)?)?", Birthdate, Below(24.0, 130.0)),
        (r"mailing address(?:[:( ][^\n]{0,60}?(?:street(?: name)?|address)\)?)?", Address, Below(20.0, 300.0)),
        (r"prov\./terr\.|province or territory(?: of residence)?|province of employment|province d'emploi", Stop, Right(0.0)),
        (r"corporation's name(?: +002)?", Company, Below(20.0, 330.0)),
        (r"address of head office(?: +01\d)?", Address, Below(34.0, 300.0)),
        (r"name of (?:tax professional|firm)|individual/firm name", Company, Below(20.0, 260.0)),
        (r"nom de famille|numéro d'assurance sociale|nom(?:, prénom)? et adresse d[^\n]{3,30}?(?:   |(?m:$))|nom de l'employeur|nom du payeur|numéro de compte d[^\n]{3,30}?(?:   |(?m:$))|numéro d'identification du bénéficiaire", Printed, Right(0.0)),
        (r"year\b|année\b|statement of [a-z]+ [a-z]+(?: paid)?|état d[^\n]{3,40}?(?:   |(?m:$))|employment income|revenus d'emploi|income tax deducted|impôt sur le revenu|employment code|code d'emploi|(?:employee's )?(?:cpp|qpp|ei|ppip)(?:/qpp)? (?:contributions|premiums|pensionable|insurable)|cotisations|ei insurable|exempt ?- ?exemption|cpp/qpp|rpc/rrq|union dues|pension adjustment|facteur d'équivalence|rpp (?:or dpsp )?(?:registration|contributions)|charitable donations|dons de bienfaisance|box ?- ?case|amount ?- ?montant|other information|autres renseignements|see over|gains (?:assurables|ouvrant)|report code|code du feuillet|recipient type|type de bénéficiaire|interest from canadian|actual amount of|taxable amount of|foreign income|other income from|capital gains dividends", Stop, Right(0.0)),
        (r"efile number(?: \(if applicable\))?", Id, Below(20.0, 110.0)),
        // W-2
        (r"(?:partnership|corporation|estate's or trust)'s employer identification number", Ein, Below(18.0, 270.0)),
        (r"employee's (?:social security (?:number|no\.?)|ssn)", Ssn, Below(18.0, 130.0)),
        (r"employer(?:'s)? (?:identification|id) number(?: \(ein\))?", Ein, Below(18.0, 285.0)),
        (r"employer's name, address,? and zip code", CompanyBlock, Below(74.0, 285.0)),
        (r"control number", Id, Below(17.0, 285.0)),
        (r"employee's first name and initial", First, Below(17.0, 130.0)),
        (r"employee's name, address,? and zip code", NameBlock, Below(74.0, 285.0)),
        (r"employee's address,? and zip code", Address, Around),
        (r"employer's state id (?:number|no\.?)", Id, Below(30.0, 130.0)),
        // K-1
        (r"(?:partnership|corporation|s corporation)'s name, address, city, state,? and zip code", CompanyBlock, Below(46.0, 275.0)),
        (r"(?:estate's or trust|fiduciary)'s name(?:, address, city, state,? and zip code)?", CompanyBlock, Below(46.0, 275.0)),
        (r"(?:partner|shareholder|beneficiary)'s (?:ssn or tin|identifying number)(?: \(do not use tin[^\n)]*\))?", Ssn, Below(18.0, 270.0)),
        (r"(?:shareholder|beneficiary|partner)'s name, address, city, state,? and zip code", NameBlock, Below(46.0, 275.0)),
        (r"name, address, city, state,? and zip code for partner entered in e(?:\. see instructions\.?)?", NameBlock, Below(46.0, 275.0)),
        // 1099 and 1098
        (r"(?:payer|filer|lender|recipient's/lender|trustee)'s (?:or [a-z/' ]+)?name, street address,[^\n]*?(?:telephone no\.?|code|country|   |(?m:$))", CompanyBlock, Below(92.0, 245.0)),
        (r"(?:payer|filer|lender|trustee|recipient's/lender)'s (?:tin|federal identification number)", Ein, Below(40.0, 118.0)),
        (r"(?:recipient|payer's/borrower|borrower|participant|student)'s (?:tin|identification number)", Ssn, Below(40.0, 118.0)),
        (r"(?:recipient|payer's/borrower|borrower|participant|student)'s name", NameBlock, Below(28.0, 240.0)),
        (r"street address \(including apt\. no\.\)", Address, Below(28.0, 240.0)),
        (r"city or town, state or province, country,? and zip or foreign postal code", Address, Below(28.0, 240.0)),
        (r"account number \(see instructions\)", Account, Below(28.0, 195.0)),
        (r"payer's rtn(?: \(optional\))?", Account, Below(14.0, 95.0)),
        // Business returns
        (r"number,? (?:and )?street,? and room or suite no\.[^\n]{0,60}?instructions\.?|number and street(?: \(or p\.o\. box[^\n)]*\))?\. if a p\.o\. box, see instructions\.?", Address, Below(18.0, 250.0)),
        (r"city or town, state(?: or province)?, country,? and zip(?: or foreign postal)? code", Address, Below(18.0, 340.0)),
        (r"city or town", Address, Below(18.0, 130.0)),
        (r"name of (?:corporation|partnership|estate or trust)[^\n ]*", Company, Below(18.0, 340.0)),
        // Payments, designee and preparer
        (r"routing number(?: \(9 digits\))?", Account, Right(160.0)),
        (r"account number(?: \(up to 17 digits\))?", Account, Right(240.0)),
        (r"designee's(?: name)?", Name, Right(190.0)),
        (r"preparer's name", Name, Below(18.0, 133.0)),
        (r"print/type preparer's name", Name, Below(18.0, 133.0)),
        (r"preparer's signature", Name, Below(18.0, 150.0)),
        (r"ptin", Id, Below(18.0, 60.0)),
        (r"firm's name", Company, Right(330.0)),
        (r"firm's address", Address, Right(330.0)),
        (r"firm's ein", Ein, Right(100.0)),
        (r"zip or foreign code", Zip, Below(18.0, 70.0)),
        (r"province, country, zip or foreign postal code,? and telephone no\.?", Printed, Right(0.0)),
        (r"(?:taxpayer|spouse)'s name", Name, Below(18.0, 390.0)),
        (r"i authorize(?: \(ero firm\))?|ero firm name", Company, Right(190.0)),
        (r"state or province|to enter or generate my pin|room or suite no\.", Stop, Right(0.0)),
        (r"or foreign postal code,? and telephone no\.?|(?:zip )?or foreign postal code|general partner or llc|limited partner or other llc|member-manager|domestic partner|foreign partner", Printed, Right(0.0)),
        (r"phone no\.?|telephone (?:no\.?|number)|\bphone\b", Phone, Right(165.0)),
        (r"email address", Email, Right(270.0)),
        // Generic fragments, last
        (r"last name", Last, Below(17.0, 190.0)),
        (r"zip code", Zip, Below(17.0, 135.0)),
        (r"your occupation|spouse's occupation|your signature|suff\.|date incorporated|selection effective date|foreign country name|foreign province/state/county|foreign postal code|locality name|state income tax|state wages, tips, etc\.|wages, tips, other comp(?:ensation|\.)?|federal income tax withheld|2nd tin not\.|irs center where partnership filed return:?|check if this is a publicly traded|presidential election campaign|see instructions for box 12|void|for official use only|omb no\. \d{4}-\d{4}|personal identification|what type of entity", Stop, Right(0.0)),
        (r"(?:their )?first name(?: and (?:middle )?initials?(?:\(s\))?)?", First, Below(18.0, 170.0)),
        (r"postal code|code postal", Address, Below(20.0, 80.0)),
        (r"\bstate\b", Stop, Right(0.0)),
    ];
    table
        .iter()
        .map(|(p, k, pl)| Anchor { re: Regex::new(&format!("(?i){}", p.replace("   ", "\u{1}").replace(' ', " +").replace('\u{1}', " {3}"))).unwrap(), kind: *k, place: *pl })
        .collect()
});

static BN_TAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\d{5,9})?R[CMPRTZ](?:\d{4})?$").unwrap());
/// Slips that print "Last name / First name / Initial" above one wide box.
static SURNAME_FIRST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)last name +\((?:in +capital|print|first)|nom de famille").unwrap());

static DEPENDENTS_ACROSS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\(2\) *last name").unwrap());

static IS_TAX_FORM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bform +(?:\d{3,4}|w-\d|ss-\d)|\bschedule +(?:[a-z]|[k1-8]-?\d?)\b|wage and tax statement|omb +no\.|internal revenue service|canada revenue agency|agence du revenu|statement of remuneration|statement of investment income|revenu québec|relevé|\bt(?:1|2|3|4|4a|4e|5|5013|5008|2125|2202|183|1135)\b|\bw-2\b|\b1099-|\b1098\b").unwrap()
});

struct Hit {
    kind: Kind,
    place: Place,
    start: usize,
    end: usize,
    rect: Rect,
}

pub fn is_tax_form(p: &Page) -> bool {
    IS_TAX_FORM.is_match(&p.hay)
}

pub fn find(p: &Page) -> (Vec<Span>, Vec<Seen>) {
    if !is_tax_form(p) {
        return (vec![], vec![]);
    }
    let mut hits: Vec<Hit> = vec![];
    for a in ANCHORS.iter() {
        for m in a.re.find_iter(&p.hay) {
            let (s, e) = (p.char_at(m.start()), p.char_at(m.end()));
            if hits.iter().any(|h| s < h.end && h.start < e) {
                continue;
            }
            if let Some(rect) = p.boxes(s, e).into_iter().reduce(Rect::union) {
                hits.push(Hit { kind: a.kind, place: a.place, start: s, end: e, rect });
            }
        }
    }

    if DEPENDENTS_ACROSS.is_match(&p.hay) {
        for h in hits.iter_mut().filter(|h| h.kind == Kind::DependentColumn) {
            (h.kind, h.place) = (Kind::FirstRow, Place::Right(440.0));
        }
    }

    let mut seen = vec![];
    let mut out: Vec<Span> = vec![];
    let mut firsts: Vec<(Rect, usize, usize)> = vec![];
    let mut lasts: Vec<(Rect, usize, usize)> = vec![];
    // Box f has no fixed side, so it only gets what the other labels left.
    let (around, fixed): (Vec<usize>, Vec<usize>) = (0..hits.len()).partition(|i| matches!(hits[*i].place, Place::Around));
    for i in fixed.into_iter().chain(around) {
        let h = &hits[i];
        if matches!(h.kind, Kind::Stop | Kind::Printed) {
            continue;
        }
        let area = region(i, &hits);
        let words: Vec<&Word> = p
            .words
            .iter()
            .filter(|w| !w.rotated && area.x0 <= w.rect.cx() && w.rect.cx() <= area.x1 && area.y0 <= w.rect.cy() && w.rect.cy() <= area.y1)
            .filter(|w| !hits.iter().any(|h| w.start < h.end && h.start < w.end))
            .filter(|w| {
                let free = |s: usize, e: usize| w.end <= s || e <= w.start;
                !matches!(h.place, Place::Around)
                    || out.iter().all(|s| free(s.start, s.end)) && firsts.iter().chain(&lasts).all(|(_, s, e)| free(*s, *e))
            })
            .collect();
        let before = out.len() + firsts.len() + lasts.len();
        take(p, h.kind, &words, h.rect, &mut out, &mut firsts, &mut lasts);
        seen.push(Seen {
            label: p.slice(h.start, h.end).replace('\u{2019}', "'"),
            words: words.iter().filter(|w| !rules::box_number(&p.slice(w.start, w.end))).count(),
            taken: out.len() + firsts.len() + lasts.len() > before,
        });
    }
    pair_names(p, firsts, lasts, &mut out);
    (out, seen)
}

fn region(i: usize, hits: &[Hit]) -> Rect {
    let h = &hits[i];
    let r = h.rect;
    let others = || hits.iter().enumerate().filter(move |(j, o)| *j != i && o.kind != Kind::Printed).map(|(_, o)| &o.rect);
    let same_row = |o: &Rect| (o.cy() - r.cy()).abs() < 7.0;
    match h.place {
        Place::Below(height, width) => {
            // Typed text often starts a little left of its label.
            let x0 = r.x0 - 14.0;
            let x1 = others().filter(|o| same_row(o) && o.x0 > r.x0 + 5.0).map(|o| o.x0 - 8.0).fold(x0 + width.max(r.width()), f32::min);
            let y1 = others()
                .filter(|o| o.y0 > r.y1 + 3.0 && o.x0 < x1 && o.x1 > x0)
                .map(|o| o.y0)
                .fold(r.y1 + height, f32::min);
            // A tall block ends where a labelled column starts beside it.
            let x1 = if height > 24.0 {
                others().filter(|o| o.x0 > r.x0 + 100.0 && o.y0 < y1 && o.y1 > r.y1).map(|o| o.x0 - 8.0).fold(x1, f32::min)
            } else {
                x1
            };
            Rect { x0, y0: r.y1 - 1.5, x1, y1 }
        }
        Place::Right(width) => {
            let x1 = others().filter(|o| same_row(o) && o.x0 > r.x1).map(|o| o.x0 - 1.0).fold(r.x1 + width, f32::min);
            Rect { x0: r.x1, y0: r.cy() - 8.5, x1, y1: r.cy() + 7.0 }
        }
        Place::Around => {
            let (x0, x1) = (r.x0 - 14.0, r.x0 + 285.0);
            let over = |o: &&Rect| o.x0 < x1 && o.x1 > x0;
            let y0 = others().filter(over).filter(|o| o.y1 < r.y0).map(|o| o.y1).fold(r.y0 - 92.0, f32::max);
            let y1 = others().filter(over).filter(|o| o.y0 > r.y1).map(|o| o.y0).fold(r.y1 + 50.0, f32::min);
            Rect { x0, y0, x1, y1 }
        }
    }
}

/// Split into visual rows, then report each as one contiguous range.
fn rows<'a>(words: &[&'a Word]) -> Vec<Vec<&'a Word>> {
    let mut out: Vec<Vec<&Word>> = vec![];
    for w in words {
        match out.last_mut() {
            Some(r) if r[0].line == w.line => r.push(w),
            _ => out.push(vec![w]),
        }
    }
    out
}

fn bounds(r: &[&Word]) -> (usize, usize) {
    (r[0].start, r[r.len() - 1].end)
}

fn has_digit(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_digit())
}

#[allow(clippy::too_many_arguments)]
fn take(
    p: &Page,
    kind: Kind,
    words: &[&Word],
    label: Rect,
    out: &mut Vec<Span>,
    firsts: &mut Vec<(Rect, usize, usize)>,
    lasts: &mut Vec<(Rect, usize, usize)>,
) {
    let txt = |w: &Word| p.slice(w.start, w.end);
    let push = |r: &[&Word], cat, out: &mut Vec<Span>| {
        if !r.is_empty() {
            let (s, e) = bounds(r);
            out.push(Span::new(s, e, cat, Source::Form));
        }
    };
    let namey = |w: &&Word| {
        let t = txt(w);
        t.chars().any(char::is_alphabetic) && !has_digit(&t) && !t.contains('@')
    };
    let named = |r: &[&Word], company: bool, out: &mut Vec<Span>| {
        if r.is_empty() {
            return;
        }
        let (s, e) = bounds(r);
        let t = p.slice(s, e);
        // Printed form text that strays into the space reads as lowercase prose.
        if is_generic(&t) || !t.chars().any(char::is_alphabetic) || t.chars().next().is_some_and(char::is_lowercase) {
            return;
        }
        let cat = if company || has_company_suffix(&t) { Category::Company } else { Category::Person };
        out.push(Span::new(s, e, cat, Source::Form));
    };
    match kind {
        Kind::Stop | Kind::Printed => {}
        Kind::First | Kind::Last => {
            let r: Vec<&Word> = words.iter().copied().filter(namey).collect();
            if let Some(r) = rows(&r).into_iter().next() {
                let (s, e) = bounds(&r);
                if !is_generic(&p.slice(s, e)) {
                    if kind == Kind::First { &mut *firsts } else { &mut *lasts }.push((label, s, e));
                }
            }
        }
        Kind::Name | Kind::Company => {
            let r: Vec<&Word> = words.iter().copied().filter(|w| kind == Kind::Company || namey(w)).collect();
            if let Some(r) = rows(&r).into_iter().next() {
                named(&r, kind == Kind::Company, out);
            }
        }
        Kind::NameBlock | Kind::CompanyBlock => {
            let mut seen_address = false;
            let surname_first = kind == Kind::NameBlock && SURNAME_FIRST.is_match(&p.hay);
            let typed: Vec<&Word> = words.iter().copied().filter(|w| !rules::box_number(&txt(w)) || words.iter().any(|o| o.line == w.line && o.start > w.start)).collect();
            for (i, r) in rows(&typed).iter().enumerate() {
                let (s, e) = bounds(r);
                let t = p.slice(s, e);
                // "123 Main St" style lines start the address; a phone number
                // is left for the phone rule.
                if rules::PHONE.is_match(&t) && !rules::STREET.is_match(&t) {
                    push(r, Category::Phone, out);
                } else if i == 0 || (!seen_address && !has_digit(&t)) {
                    let had = out.len();
                    named(r, kind == Kind::CompanyBlock, out);
                    if let Some(n) = out.get_mut(had).filter(|n| surname_first && n.cat == Category::Person && !t.contains(',')) {
                        if let Some((last, given)) = t.split_once("   ") {
                            n.full = Some(format!("{} {}", given.split_whitespace().collect::<Vec<_>>().join(" "), last.trim()));
                        }
                    }
                } else if !is_generic(&t) {
                    seen_address = true;
                    push(r, Category::Address, out);
                }
            }
        }
        Kind::DependentColumn => {
            let inside: Vec<&Word> = words.iter().copied().filter(|w| w.rect.x0 > label.x0 - 8.0).collect();
            for r in rows(&inside) {
                // "1a Total amount from...": the income lines have begun.
                if rules::box_number(&txt(r[0])) {
                    break;
                }
                let r: Vec<&Word> = r.into_iter().filter(namey).collect();
                if r.is_empty() {
                    continue;
                }
                let (s, e) = bounds(&r);
                let mut person = Span::new(s, e, Category::Person, Source::Form);
                person.full = Some(p.slice(s, e).split_whitespace().collect::<Vec<_>>().join(" "));
                out.push(person);
            }
        }
        Kind::Address | Kind::Zip => {
            for mut r in rows(words) {
                if kind == Kind::Zip {
                    let next_column = (1..r.len()).find(|i| r[*i].rect.x0 - r[i - 1].rect.x1 > 9.0 && r[..*i].iter().any(|w| has_digit(&txt(w))));
                    r.truncate(next_column.unwrap_or(r.len()));
                }
                let (s, e) = bounds(&r);
                let t = p.slice(s, e);
                let printed = r.iter().all(|w| rules::box_number(&txt(w))) && label.width() > 40.0;
                if !printed && !is_generic(&t) && t.chars().any(|c| c.is_ascii_digit() || c.is_uppercase()) {
                    push(&r, Category::Address, out);
                }
            }
        }
        Kind::Ssn | Kind::Ein | Kind::Sin | Kind::Bn | Kind::Phone | Kind::Account => {
            let r: Vec<&Word> =
                words.iter().copied().filter(|w| txt(w).chars().all(|c| c.is_ascii_digit() || "-()*•xX#+.–".contains(c)) || kind == Kind::Bn && BN_TAIL.is_match(&txt(w))
                        // Brokerage accounts often mix in letters.
                        || kind == Kind::Account && txt(w).chars().filter(char::is_ascii_digit).count() >= 4 && !txt(w).contains(['$', ',', '/'])).collect();
            for mut r in rows(&r) {
                // "12   046 454 286": drop the printed box number.
                while r.len() > 1 && matches!(kind, Kind::Sin | Kind::Bn) && rules::box_number(&txt(r[0])) {
                    r.remove(0);
                }
                let (s, e) = bounds(&r);
                let t = p.slice(s, e);
                let digits = t.chars().filter(char::is_ascii_digit).count();
                if matches!(kind, Kind::Sin | Kind::Bn) && digits < 7 {
                    continue; // a printed box number
                }
                if digits < 4 || rules::is_amount(&t) && digits != 9 {
                    continue;
                }
                let cat = match kind {
                    Kind::Phone => Category::Phone,
                    Kind::Account => Category::Account,
                    Kind::Bn => Category::Bn,
                    Kind::Sin if t.contains(['R', 'T']) || digits > 9 => Category::Bn,
                    Kind::Sin => Category::Sin,
                    _ if rules::EIN.is_match(&t) => Category::Ein,
                    _ if rules::SSN.is_match(&t) => Category::Ssn,
                    Kind::Ein => Category::Ein,
                    _ => Category::Ssn,
                };
                push(&r, cat, out);
            }
        }
        Kind::Birthdate => {
            let r: Vec<&Word> = words.iter().copied().filter(|w| has_digit(&txt(w))).collect();
            for r in rows(&r) {
                let (s, e) = bounds(&r);
                if (4..=8).contains(&p.slice(s, e).chars().filter(char::is_ascii_digit).count()) {
                    push(&r, Category::Birthdate, out);
                }
            }
        }
        Kind::Id => {
            for w in words.iter().filter(|w| {
                let t = txt(w);
                t.chars().filter(char::is_ascii_digit).count() >= 3 && !rules::is_amount(&t)
            }) {
                push(&[w], Category::Id, out);
            }
        }
        Kind::Email => {
            for w in words.iter().filter(|w| txt(w).contains('@')) {
                push(&[w], Category::Email, out);
            }
        }
        Kind::FirstRow | Kind::LastRow | Kind::SsnRow => {
            let mut groups: Vec<Vec<&Word>> = vec![];
            for w in words {
                match groups.last_mut() {
                    Some(g) if w.rect.x0 - g[g.len() - 1].rect.x1 < 9.0 && g[0].line == w.line => g.push(w),
                    _ => groups.push(vec![w]),
                }
            }
            for g in groups {
                let (s, e) = bounds(&g);
                let rect = g.iter().map(|w| w.rect).reduce(Rect::union).unwrap();
                let t = p.slice(s, e);
                match kind {
                    Kind::SsnRow if t.chars().filter(char::is_ascii_digit).count() >= 4 => push(&g, Category::Ssn, out),
                    Kind::SsnRow => {}
                    _ if has_digit(&t) || is_generic(&t) || !t.chars().any(char::is_alphabetic) => {}
                    Kind::FirstRow => firsts.push((rect, s, e)),
                    _ => lasts.push((rect, s, e)),
                }
            }
        }
    }
}

/// A first-name box and the surname box beside it (or, for dependents, below
/// it) describe one person.
fn pair_names(p: &Page, firsts: Vec<(Rect, usize, usize)>, lasts: Vec<(Rect, usize, usize)>, out: &mut Vec<Span>) {
    let mut used = vec![false; lasts.len()];
    for (r, s, e) in firsts {
        let beside = |o: &Rect| (o.cy() - r.cy()).abs() < 6.0 && o.x0 > r.x0;
        let below = |o: &Rect| (o.x0 - r.x0).abs() < 40.0 && o.y0 > r.y0 && o.y0 - r.y0 < 22.0;
        let pick = (0..lasts.len())
            .filter(|i| !used[*i] && (beside(&lasts[*i].0) || below(&lasts[*i].0)))
            .min_by(|a, b| {
                let d = |i: usize| (lasts[i].0.x0 - r.x0).abs() + (lasts[i].0.y0 - r.y0).abs();
                d(*a).total_cmp(&d(*b))
            });
        let mut first = Span::new(s, e, Category::Person, Source::Form);
        if let Some(i) = pick {
            used[i] = true;
            let (_, ls, le) = lasts[i];
            let full = format!("{} {}", p.slice(s, e), p.slice(ls, le));
            first.full = Some(full.clone());
            let mut last = Span::new(ls, le, Category::Person, Source::Form);
            last.full = Some(full);
            out.push(last);
        }
        out.push(first);
    }
    for (i, (_, s, e)) in lasts.iter().enumerate() {
        if !used[i] {
            out.push(Span::new(*s, *e, Category::Person, Source::Form));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(text: &str) -> Vec<(String, Category)> {
        let p = Page::from_text(text);
        find(&p).0.iter().map(|s| (p.slice(s.start, s.end), s.cat)).collect()
    }

    #[test]
    fn dependents_listed_down() {
        let got = found(
            "Form 1040\n(1) First name   Last name    (2) Social security number   (3) Relationship to you   Child tax credit\n\
             Ariel Noble                   444444444                    Daughter\n\
             Theo James       Vance        555-55-5555                  Nephew\n\
             1a  Total amount from Forms",
        );
        let want = [("Ariel Noble", Category::Person), ("Theo James       Vance", Category::Person), ("444444444", Category::Ssn), ("555-55-5555", Category::Ssn)];
        assert_eq!(got.len(), want.len(), "{got:?}");
        for (t, c) in want {
            assert!(got.iter().any(|(s, k)| *k == c && s.split_whitespace().eq(t.split_whitespace())), "{t}: {got:?}");
        }
    }

    #[test]
    fn dependents_listed_across() {
        let got = found("Form 1040\n(1) First name   Emma      Liam\n(2) Last name    Smith     Ortiz\n(3) SSN          412559081     523018877");
        for t in ["Emma", "Liam", "Smith", "Ortiz", "412559081", "523018877"] {
            assert!(got.iter().any(|g| g.0 == t), "{t}: {got:?}");
        }
    }

    #[test]
    fn zip_stops_at_the_next_column() {
        let got = found("Form 1040\nZIP code     to this fund. Checking a\n98944     box below will not");
        assert_eq!(got, [("98944".to_string(), Category::Address)]);
    }
}
