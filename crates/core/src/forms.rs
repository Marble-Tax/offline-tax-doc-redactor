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
    /// First column of the row below.
    City,
    /// Numbered lines of the T2, which only mean this on a T2.
    T2Name,
    T2Address,
    T2City,
    T2Phone,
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
        (r"than your mailing address above", Printed, Right(0.0)),
        (r"city +(?:prov\./terr\.|province, territory,? or state)", City, Below(20.0, 200.0)),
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
        (r"street address \(including apt\. no\.\)", Address, Below(28.0, 240.0)),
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
        (r"business number \(bn\)(?: *\.){3,}(?: +001)?", Bn, Right(300.0)),
        (r"recipient account number", Account, Below(34.0, 200.0)),
        (r"(?:employer|payer|recipient|filer|trust|partnership)(?:'s)? (?:program )?account number(?: ?[-/] ?numéro[^\n]*?(?:   |(?m:$)))?|business number(?: \(bn\))?|numéro d'entreprise", Bn, Below(30.0, 215.0)),
        (r"(?:their |your )?social insurance number(?: \(sin\))?(?: ?[-/] ?numéro d'assurance sociale)?", Sin, Below(42.0, 170.0)),
        (r"recipient identification number(?: ?[-/] ?numéro[^\n]*?(?:   |(?m:$)))?|partner(?:'s)? identification (?:number|code)", Sin, Below(34.0, 200.0)),
        (r"date of birth(?: \(?year,? month,? day\)?)?", Birthdate, Below(24.0, 130.0)),
        (r"mailing address(?:[:( ][^\n]{0,60}?(?:street(?: name)?|address)\)?)?", Address, Below(20.0, 300.0)),
        (r"prov\./terr\.|province or territory(?: of residence)?|province of employment|province d'emploi", Stop, Right(0.0)),
        (r"corporation's name(?: +002)?", Company, Below(20.0, 330.0)),
        (r"address of head office(?: +01\d)?", Address, Below(34.0, 300.0)),
        (r"name of (?:tax professional|firm)|individual/firm name", Company, Below(20.0, 260.0)),
        (r"nom de famille|numéro d'assurance sociale|nom(?:, prénom)? et adresse d[^\n]{3,30}?(?:   |(?m:$))|nom de l'employeur|nom du payeur|numéro de compte d[^\n]{3,30}?(?:   |(?m:$))|numéro d'identification du bénéficiaire", Printed, Right(0.0)),
        (r"year\b|année\b|statement of [a-z]+ [a-z]+(?: paid)?|état d[^\n]{3,40}?(?:   |(?m:$))|employment income|revenus d'emploi|income tax deducted|impôt sur le revenu|employment code|code d'emploi|(?:employee's )?(?:cpp|qpp|ei|ppip)(?:/qpp)? (?:contributions|premiums|pensionable|insurable)|cotisations|ei insurable|exempt ?- ?exemption|cpp/qpp|rpc/rrq|union dues|pension adjustment|facteur d'équivalence|rpp (?:or dpsp )?(?:registration|contributions)|charitable donations|dons de bienfaisance|box ?- ?case|amount ?- ?montant|other information|autres renseignements|see over|gains (?:assurables|ouvrant)|report code|code du feuillet|recipient type|type de bénéficiaire|interest from canadian|actual amount of|taxable amount of|foreign income|other income from|capital gains dividends", Stop, Right(0.0)),
        (r"efile number(?: \(if applicable\))?", Id, Below(20.0, 110.0)),
        // Printed text that would otherwise fall inside a box
        (r"form 1099-[a-z]+ \(rev\. [\w-]+\)(?: +cat\. no\. \w+)?|amount allocable to irr|1st year of desig|accounting method|currency and identification codes|codes de devise|foreign currency|beneficiary code|code du bénéficiaire", Stop, Right(0.0)),
        // T2 and T5013
        (r"has this address changed since the|has there been an?\b|last time the cra was notified|partner code|country code|code de l'associé|code du pays", Stop, Right(0.0)),
        (r"their sin, ttn,? or itn", Sin, Below(24.0, 170.0)),
        (r"(?m:^)0(?:11|12|22|23|31|32) {2}", T2Address, Right(250.0)),
        (r"(?m:^)021 {2}", T2Name, Right(250.0)),
        (r"(?m:^)0[123]5 {2}", T2City, Right(250.0)),
        (r"\b95[018] {2}", T2Name, Right(380.0)),
        (r"\b95[69] {2}", T2Phone, Right(120.0)),
        (r"\b95[45] {2}", Stop, Right(0.0)),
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
        (r"state identification no\.?|state/payer's state no\.?", Id, Below(28.0, 95.0)),
        (r"state tax withheld|state distribution|state income\b", Stop, Right(0.0)),
        // K-1
        (r"(?:partnership|corporation|s corporation)'s name, address, city, state,? and zip code", CompanyBlock, Below(46.0, 275.0)),
        (r"(?:estate's or trust|fiduciary)'s name(?:, address, city, state,? and zip code)?", CompanyBlock, Below(46.0, 275.0)),
        (r"(?:partner|shareholder|beneficiary)'s (?:ssn or tin|identifying number)(?: \(do not use tin[^\n)]*\))?", Ssn, Below(18.0, 270.0)),
        (r"(?:shareholder|beneficiary|partner)'s name, address, city, state,? and zip code", NameBlock, Below(46.0, 275.0)),
        (r"name, address, city, state,? and zip code for partner entered in e(?:\. see instructions\.?)?", NameBlock, Below(46.0, 275.0)),
        // 1099 and 1098
        (r"(?:payer|filer|lender|recipient's/lender|trustee)'s (?:or [a-z/' ]+)?name, street address,[^\n]*?(?:telephone no\.?|code|country|   |(?m:$))", CompanyBlock, Below(92.0, 245.0)),
        (r"(?:payer|filer|lender|trustee|recipient's/lender)'s (?:tin|federal identification number)", Ein, Below(40.0, 118.0)),
        (r"(?:recipient|payee|payer's/borrower|borrower|participant|student)'s (?:tin|identification number)", Ssn, Below(40.0, 118.0)),
        (r"(?:recipient|payee|payer's/borrower|borrower|participant|student)'s name", NameBlock, Below(28.0, 240.0)),
        (r"city or town, state or province, country,? and zip or foreign postal code", Address, Below(28.0, 240.0)),
        (r"account number \(see instructions\)", Account, Below(28.0, 195.0)),
        (r"payer's rtn(?: \(optional\))?", Account, Below(14.0, 95.0)),
        // Business returns
        (r"number,? (?:and )?street,? and room or suite no\.[^\n]{0,60}?instructions\.?|number and street(?: \(or p\.o\. box[^\n)]*\))?\. if a p\.o\. box, see instructions\.?", Address, Below(18.0, 250.0)),
        (r"city or town, state(?: or province)?, country,? and zip(?: or foreign postal)? code", Address, Below(18.0, 340.0)),
        (r"zip or foreign postal code", Zip, Below(18.0, 80.0)),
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
        (r"last name", Last, Below(19.0, 190.0)),
        (r"zip code", Zip, Below(17.0, 135.0)),
        (r"your occupation|spouse's occupation|your signature|suff\.|date incorporated|selection effective date|foreign country name|foreign province/state/county|foreign postal code|locality name|state income tax|state wages, tips, etc\.|wages, tips, other comp(?:ensation|\.)?|federal income tax withheld|2nd tin not\.|irs center where partnership filed return:?|check if this is a publicly traded|presidential election campaign|see instructions for box 12|void|for official use only|omb no\. \d{4}-\d{4}|personal identification|what type of entity", Stop, Right(0.0)),
        (r"(?:their )?first name(?: and (?:middle )?initials?(?:\(s\))?)?", First, Below(18.0, 170.0)),
        (r"postal code|code postal", Zip, Below(20.0, 80.0)),
        (r"\bstate\b", Stop, Right(0.0)),
    ];
    table
        .iter()
        .map(|(p, k, pl)| Anchor { re: Regex::new(&format!("(?i){}", p.replace("   ", "\u{1}").replace(" ?", "\u{2}").replace(' ', " +").replace('\u{2}', " *").replace('\u{1}', " {3}"))).unwrap(), kind: *k, place: *pl })
        .collect()
});

static BN_TAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?:\d{5,9})?R[CMPRTZ](?:\d{4})?$").unwrap());
/// Slips that print "Last name / First name / Initial" above one wide box.
static SURNAME_FIRST: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)last name +\((?:in +capital|print|first)|nom de famille").unwrap());

static IS_T2: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\bT2 +(?:corporation|E \(\d\d\))|authorized signing officer").unwrap());
/// K-1: "TIN ____ Name ____" for a disregarded entity, printed on one line.
static DISREGARDED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?im)^(?:\S{1,2} +)?(tin)\b.{0,40}?\b(name) ").unwrap());

static DEPENDENTS_ACROSS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\(2\) *last name").unwrap());

static IS_TAX_FORM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\bform +(?:\d{3,4}|w-\d|ss-\d)|\bschedule +(?:[a-z]|[k1-8]-?\d?)\b|wage and tax statement|omb +no\.|internal revenue service|protected b when completed|canada\.ca/|\b[a-z]{1,3}\d{1,4}(?:[ -][a-z0-9]+)? e \(\d\d\)|canada revenue agency|agence du revenu|statement of remuneration|statement of investment income|revenu québec|relevé|\bt(?:1|2|3|4|4a|4e|5|5013|5008|2125|2202|183|1135)\b|\bw-2\b|\b1099-|\b1098\b").unwrap()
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
    if p.hay.to_lowercase().contains("disregarded entity") {
        for c in DISREGARDED.captures_iter(&p.hay) {
            for (g, kind, width) in [(1, Kind::Ssn, 90.0), (2, Kind::Name, 145.0)] {
                let m = c.get(g).unwrap();
                let (start, end) = (p.char_at(m.start()), p.char_at(m.end()));
                if let Some(rect) = p.boxes(start, end).into_iter().reduce(Rect::union) {
                    hits.push(Hit { kind, place: Place::Right(width), start, end, rect });
                }
            }
        }
    }
    let t2 = IS_T2.is_match(&p.hay);
    for a in ANCHORS.iter() {
        if !t2 && matches!(a.kind, Kind::T2Name | Kind::T2Address | Kind::T2City | Kind::T2Phone) {
            continue;
        }
        // A T2 prints "Last name" under the officer's numbered boxes.
        if t2 && matches!(a.kind, Kind::First | Kind::Last) {
            continue;
        }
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
        let mut area = region(i, &hits);
        // Canadian slips centre two block labels over neighbouring boxes, so
        // the labels' edges say little. Each run of words goes to the nearer.
        let block = |k: Kind| matches!(k, Kind::NameBlock | Kind::CompanyBlock);
        let rivals: Vec<&Hit> = hits.iter().enumerate().filter(|(j, o)| *j != i && block(h.kind) && block(o.kind) && (o.rect.cy() - h.rect.cy()).abs() < 7.0).map(|(_, o)| o).collect();
        for o in &rivals {
            (area.x0, area.x1) = (area.x0.min(o.rect.x0).min(h.rect.x0) - 60.0, area.x1.max(o.rect.x1));
        }
        let mine = |w: &Word| {
            let run = run_of(p, w);
            let far = |r: &Rect| (r.cx() - run).abs();
            rivals.iter().all(|o| far(&h.rect) < far(&o.rect))
        };
        let words: Vec<&Word> = p
            .words
            .iter()
            .filter(|w| !w.rotated && area.x0 <= w.rect.cx() && w.rect.cx() <= area.x1 && area.y0 <= w.rect.cy() && w.rect.cy() <= area.y1)
            .filter(|w| !hits.iter().any(|h| w.start < h.end && h.start < w.end))
            .filter(|w| rivals.is_empty() || mine(w))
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
            // A tall block runs past labels in the column beside it, which
            // limit its width instead.
            let tall = height > 24.0;
            let y1 = others()
                .filter(|o| o.y0 > r.y1 + 3.0 && o.x0 < x1 && o.x1 > x0 && !(tall && o.x0 > r.x0 + 100.0))
                .map(|o| o.y0)
                .fold(r.y1 + height, f32::min);
            let x1 = if tall {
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

/// Words on forms that are also names of people.
const ALSO_NAMES: &[&str] = &[
    "april", "art", "august", "austin", "baker", "bill", "black", "bond", "brown", "case", "cash", "charlotte", "church", "day", "field", "fields", "frank", "good", "grant", "green", "hill", "home",
    "house", "jackson", "jane", "john", "june", "king", "lake", "land", "lane", "lee", "long", "major", "mark", "martin", "mary", "may", "minor", "north", "page", "park", "power", "price", "rich",
    "robert", "rose", "sale", "short", "small", "smith", "stone", "summer", "ward", "wells", "west", "white", "will", "wood", "young",
];

static FORM_WORDS: LazyLock<std::collections::HashSet<&str>> = LazyLock::new(|| include_str!("form_words.txt").lines().collect());

/// On a page where typed text can be told apart: nothing in this range was
/// typed, and all of it is wording that forms print.
pub fn is_wording(p: &Page, s: &Span) -> bool {
    let inside = || p.words.iter().filter(|w| w.start < s.end && s.start < w.end);
    if !p.words.iter().any(|w| w.typed) || inside().any(|w| w.typed) {
        return false;
    }
    // People and banks are named with everyday words too: Grant Long, First
    // National Bank. When in doubt it stays hidden.
    let t = p.slice(s.start, s.end);
    let words: Vec<&str> = t.split_whitespace().filter(|w| w.chars().any(char::is_alphabetic)).collect();
    let titled = words.iter().all(|w| w.starts_with(|c: char| !c.is_lowercase()));
    if titled && (has_company_suffix(&t) || words.len() <= 3 && words.iter().any(|w| ALSO_NAMES.contains(&w.to_lowercase().trim_matches(|c: char| !c.is_alphabetic())))) {
        return false;
    }
    // A sentence gives itself away even with an unusual word in it.
    let (form, all) = form_words(&p.slice(s.start, s.end));
    form == all || all >= 4 && form * 5 >= all * 3
}

/// A line number and an amount, e.g. "1   948,205".
pub fn is_figure(p: &Page, s: &Span) -> bool {
    let t = p.slice(s.start, s.end);
    let amount = |w: &str| rules::is_amount(w) && w.contains([',', '.', '$']);
    // Dot leaders run up to the amount.
    let words = || t.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric));
    words().any(amount) && words().all(|w| amount(w) || rules::box_number(w) || w.len() == 3 && w.bytes().all(|b| b.is_ascii_digit()))
}

/// (words that forms print, all words)
pub fn form_words(s: &str) -> (usize, usize) {
    let s = s.replace('\u{2019}', "'").to_lowercase();
    let words = || s.split(|c: char| !c.is_alphabetic() && c != '\'').filter(|w| w.chars().count() > 1);
    (words().filter(|w| FORM_WORDS.contains(w)).count(), words().count())
}

/// Wording printed in and around name boxes. Inside one, anything else is a
/// name, even if it is also an everyday word: people are called Long or Case.
fn is_label(s: &str) -> bool {
    const LABEL: &[&str] = &[
        "name", "names", "first", "last", "middle", "initial", "and", "or", "your", "you", "spouse", "spouse's", "suff", "if", "a", "the", "of", "joint", "return", "social", "security", "number",
        "ssn", "ein", "tin", "form", "see", "instructions", "address", "date", "title", "signature", "occupation", "phone", "no", "code", "state", "city", "zip", "apt", "check", "box", "self-employed",
    ];
    s.split_whitespace().all(|w| {
        let w = w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().replace('\u{2019}', "'");
        w.chars().count() == 1 && !w.chars().all(char::is_alphabetic) || w.is_empty() || LABEL.contains(&w.as_str())
    })
}

/// A typed name such as "First National Bank" is all everyday words too, but
/// unlike printed captions every word is capitalised.
fn captioned(s: &str) -> bool {
    is_label(s) || rules::is_generic(s) && (s.split_whitespace().count() < 2 || s.split_whitespace().any(|w| w.starts_with(char::is_lowercase)))
}

/// Centre of the unbroken run of words on a line that `w` is part of.
fn run_of(p: &Page, w: &Word) -> f32 {
    let Some(i) = p.words.iter().position(|o| o.start == w.start) else { return w.rect.cx() };
    let joined = |a: &Word, b: &Word| a.line == b.line && b.rect.x0 - a.rect.x1 < 12.0;
    let (mut a, mut b) = (i, i);
    while a > 0 && joined(&p.words[a - 1], &p.words[a]) {
        a -= 1;
    }
    while b + 1 < p.words.len() && joined(&p.words[b], &p.words[b + 1]) {
        b += 1;
    }
    (p.words[a].rect.x0 + p.words[b].rect.x1) / 2.0
}

/// "002   Spruce Harbour": drop the printed line number before a typed value.
fn strip_code<'a>(p: &Page, r: &mut Vec<&'a Word>) {
    if r.len() > 1 && r[1].rect.x0 - r[0].rect.x1 > 5.0 {
        let t = p.slice(r[0].start, r[0].end);
        if t.chars().count() == 3 && t.bytes().all(|b| b.is_ascii_digit()) {
            r.remove(0);
        }
    }
}

/// The same at the end of a row, where the next box's number intrudes.
fn strip_next_code(p: &Page, r: &mut Vec<&Word>) {
    while r.len() > 1 && r[r.len() - 1].rect.x0 - r[r.len() - 2].rect.x1 > 9.0 {
        let t = p.slice(r[r.len() - 1].start, r[r.len() - 1].end);
        if !(rules::box_number(&t) || t.len() == 3 && t.bytes().all(|b| b.is_ascii_digit())) {
            break;
        }
        r.pop();
    }
}

fn first_column(r: &mut Vec<&Word>, from: usize) {
    let cut = (from.max(1)..r.len()).find(|i| r[*i].rect.x0 - r[i - 1].rect.x1 > 9.0);
    r.truncate(cut.unwrap_or(r.len()));
}

/// One character per printed cell. Returns the row with exactly the evenly
/// spaced run around it: cells outside the label's space are picked up, and a
/// stray box number further off is left out.
fn comb<'a>(p: &'a Page, r: &[&'a Word]) -> Option<Vec<&'a Word>> {
    let single = |w: &Word| w.end - w.start == 1 && p.chars[w.start].is_ascii_alphanumeric();
    if r.len() < 5 || r.iter().filter(|w| single(w)).count() * 10 < r.len() * 9 {
        return None;
    }
    let mut steps: Vec<f32> = r.windows(2).map(|w| w[1].rect.cx() - w[0].rect.cx()).collect();
    steps.sort_by(f32::total_cmp);
    let pitch = steps[steps.len() / 2];
    let row: Vec<&Word> = p.words.iter().filter(|w| w.line == r[0].line && !w.rotated).collect();
    let near = |a: &Word, b: &Word| single(a) && single(b) && (b.rect.cx() - a.rect.cx()) < 1.35 * pitch;
    let mid = row.iter().position(|w| w.start == r[r.len() / 2].start)?;
    let (mut a, mut b) = (mid, mid);
    while a > 0 && near(row[a - 1], row[a]) {
        a -= 1;
    }
    while b + 1 < row.len() && near(row[b], row[b + 1]) {
        b += 1;
    }
    (b - a >= 4).then(|| row[a..=b].to_vec())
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
    let figure = |w: &&Word| rules::is_amount(&txt(w)) && txt(w).contains([',', '.', '$']);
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
        if captioned(&t) || !t.chars().any(char::is_alphabetic) || t.chars().next().is_some_and(char::is_lowercase) {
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
                if !is_label(&p.slice(s, e)) {
                    if kind == Kind::First { &mut *firsts } else { &mut *lasts }.push((label, s, e));
                }
            }
        }
        Kind::Name | Kind::Company | Kind::T2Name => {
            let r: Vec<&Word> = words.iter().copied().filter(|w| kind == Kind::Company || namey(w)).collect();
            if let Some(mut r) = rows(&r).into_iter().next() {
                strip_code(p, &mut r);
                named(&r, kind == Kind::Company, out);
            }
        }
        Kind::NameBlock | Kind::CompanyBlock => {
            let mut seen_address = false;
            let surname_first = kind == Kind::NameBlock && SURNAME_FIRST.is_match(&p.hay);
            let typed: Vec<&Word> = words.iter().copied().filter(|w| !rules::box_number(&txt(w)) || words.iter().any(|o| o.line == w.line && o.start > w.start)).collect();
            for (i, mut r) in rows(&typed).into_iter().enumerate() {
                strip_next_code(p, &mut r);
                let r = &r;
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
                } else if !is_generic(&t) && !r.iter().all(|w| rules::box_number(&txt(w)) || figure(w)) {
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
        Kind::City | Kind::T2City => {
            if let Some(mut r) = rows(words).into_iter().next() {
                strip_code(p, &mut r);
                first_column(&mut r, 1);
                let t = bounds(&r);
                let t = p.slice(t.0, t.1);
                if !has_digit(&t) && !is_generic(&t) && t.chars().next().is_some_and(char::is_alphabetic) {
                    push(&r, Category::Address, out);
                }
            }
        }
        Kind::Address | Kind::Zip | Kind::T2Address => {
            for mut r in rows(words) {
                strip_code(p, &mut r);
                if kind == Kind::Zip {
                    if let Some(c) = comb(p, &r) {
                        r = c;
                    } else if let Some(i) = r.iter().position(|w| has_digit(&txt(w))) {
                        first_column(&mut r, i + 1);
                    }
                    // "ZIP" boxes also take postal codes such as SW1A 1AA.
                    let t = p.slice(bounds(&r).0, bounds(&r).1);
                    let mixed = t.split_whitespace().any(|w| has_digit(w) && w.chars().any(char::is_alphabetic));
                    if t.chars().filter(char::is_ascii_digit).count() < 3 && !mixed {
                        continue;
                    }
                }
                let (s, e) = bounds(&r);
                let t = p.slice(s, e);
                let printed = r.iter().all(|w| rules::box_number(&txt(w)) || figure(w)) && (label.width() > 40.0 || r.iter().any(figure));
                if !printed && !is_generic(&t) && t.chars().any(|c| c.is_ascii_digit() || c.is_uppercase()) {
                    push(&r, Category::Address, out);
                }
            }
        }
        Kind::Ssn | Kind::Ein | Kind::Sin | Kind::Bn | Kind::Phone | Kind::T2Phone | Kind::Account => {
            let r: Vec<&Word> =
                words.iter().copied().filter(|w| txt(w).chars().all(|c| c.is_ascii_digit() || "-()*•xX#+.–".contains(c)) || kind == Kind::Bn && (BN_TAIL.is_match(&txt(w)) || matches!(txt(w).as_str(), "R" | "C" | "M" | "P" | "T" | "Z"))
                        // Brokerage accounts often mix in letters.
                        || kind == Kind::Account && txt(w).chars().filter(char::is_ascii_digit).count() >= 4 && !txt(w).contains(['$', ',', '/'])).collect();
            for mut r in rows(&r) {
                // "12   046 454 286": drop the printed box number.
                if let Some(c) = comb(p, &r) {
                    r = c;
                } else {
                    if matches!(kind, Kind::Sin | Kind::Bn) {
                        strip_code(p, &mut r);
                        strip_next_code(p, &mut r);
                    }
                    while r.len() > 1 && matches!(kind, Kind::Sin | Kind::Bn) && rules::box_number(&txt(r[0])) {
                        r.remove(0);
                    }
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
                    Kind::Phone | Kind::T2Phone => Category::Phone,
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
            for mut r in rows(&r) {
                if let Some(c) = comb(p, &r) {
                    r = c;
                }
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
            // Neighbouring comb boxes touch, so several numbers look like one.
            let cells = |g: &Vec<&Word>| kind == Kind::SsnRow && g.len() > 9 && g.len() % 9 == 0 && g.iter().all(|w| w.end - w.start == 1);
            let groups: Vec<Vec<&Word>> = groups.into_iter().flat_map(|g| if cells(&g) { g.chunks(9).map(<[_]>::to_vec).collect() } else { vec![g] }).collect();
            for g in groups {
                let (s, e) = bounds(&g);
                let rect = g.iter().map(|w| w.rect).reduce(Rect::union).unwrap();
                let t = p.slice(s, e);
                match kind {
                    Kind::SsnRow if t.chars().filter(char::is_ascii_digit).count() >= 4 => push(&g, Category::Ssn, out),
                    Kind::SsnRow => {}
                    _ if has_digit(&t) || is_label(&t) || !t.chars().any(char::is_alphabetic) => {}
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

    #[test]
    fn digits_in_separate_cells_keep_their_first_digit() {
        let got = found("T1 2025 Canada Revenue Agency\nSocial insurance number (SIN)\n1  3  0  6  9  2  5  4  4          2   Living common-law");
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!((got[0].0.replace(' ', ""), got[0].1), ("130692544".to_string(), Category::Sin));
    }

    #[test]
    fn next_column_does_not_end_a_name_block() {
        let got = found(
            "T4 Statement of Remuneration Paid\nEmployee's name and address\n\
             Last name (in capital letters)       First name -Prénom        Employee's EI premiums\n\n\
             LAVALLÉE                             Théodore                  18",
        );
        assert!(got.iter().any(|g| g.0.contains("LAVALLÉE")), "{got:?}");
        assert!(!got.iter().any(|g| g.0.contains("18")), "{got:?}");
    }

    #[test]
    fn t2_numbered_lines() {
        let t = "City        Province, territory, or state\n015   Halifax          016\n950   Farraday     951   Imogen      954   President";
        let got = found(&format!("T2 Corporation Income Tax Return Canada Revenue Agency\n{t}"));
        for n in ["Halifax", "Farraday", "Imogen"] {
            assert!(got.iter().any(|g| g.0 == n), "{n}: {got:?}");
        }
        assert!(!got.iter().any(|g| g.0.contains("President") || g.0.contains("95")), "{got:?}");
        assert!(found(&format!("Form 1040\n{}", t.lines().last().unwrap())).is_empty());
    }

    #[test]
    fn blocks_side_by_side_stay_apart() {
        let got = found(
            "T5 Statement of Investment Income\n      Recipient's name and address               Payer's name and address\n\
             LAVALLEE, Theo                   Fundy Shore Credit Union\n61 Citadel Crescent              200 Barrington Street",
        );
        for t in ["LAVALLEE, Theo", "Fundy Shore Credit Union", "61 Citadel Crescent", "200 Barrington Street"] {
            assert!(got.iter().any(|g| g.0 == t), "{t}: {got:?}");
        }
    }

    #[test]
    fn touching_ssn_cells_are_split_by_person() {
        let got = found("Form 1040\n(1) First name   Emma\n(2) Last name    Smith\n(3) SSN          4 1 2 5 5 9 0 8 1 5 2 3 0 1 8 8 7 7");
        assert_eq!(got.iter().filter(|g| g.1 == Category::Ssn).count(), 2, "{got:?}");
    }

    #[test]
    fn names_that_are_everyday_words() {
        let got = found("Form W-2 Wage and Tax Statement\nEmployee's first name and initial     Last name\nWill                                  Long\n\nEmployer's name, address, and ZIP code\nFirst National Bank");
        for n in ["Will", "Long", "First National Bank"] {
            assert!(got.iter().any(|g| g.0 == n), "{n}: {got:?}");
        }
    }

    #[test]
    fn only_form_wording_is_dropped() {
        let mut p = Page::from_text("Grant Long\nFirst National Bank\nGeneral Information\nschedules, statements, or any other\nAda Quill");
        for w in &mut p.words {
            w.typed = w.line == 4;
        }
        let dropped: Vec<bool> = p.lines.iter().map(|(s, e)| is_wording(&p, &Span::new(*s, *e, Category::Person, Source::Form))).collect();
        assert_eq!(dropped, [false, false, true, true, false]);
    }
}
